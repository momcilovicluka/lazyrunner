//! Requests (H): the HTTP requests the apps served, from their own request log lines - ASP.NET's "Request finished"
//! (lazyrunner turns it on for the .NET apps it starts), Serilog's "HTTP GET /x responded 200 in 12.3 ms", or a
//! command app's access lines ([`super::access_lines`]) - kept out of the columns and summed up per endpoint.

use std::collections::{HashMap, VecDeque};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use regex::Regex;

/// Requests kept, the newest.
pub const MAX_REQUESTS: usize = 5000;
/// Requests an app has in flight that are followed, the newest (one that never finishes is forgotten).
const MAX_IN_FLIGHT: usize = 256;
/// One request running the same query this many times looks like an N+1: a loop loading one row at a time.
pub const N_PLUS_ONE: usize = 10;
/// What `dotnet run` passes an app so ASP.NET logs each request it finished.
pub const LOG_REQUESTS: &str = "--Logging:LogLevel:Microsoft.AspNetCore.Hosting.Diagnostics=Information";
/// And so its console log writes each entry's scopes - a request's RequestId among them - for matching its lines
/// to their request exactly.
pub const LOG_SCOPES: &str = "--Logging:Console:IncludeScopes=true";

fn pattern(regex: &str) -> Regex {
    Regex::new(regex).expect("a valid pattern")
}

/// "Request finished HTTP/1.1 GET http://localhost:5000/api/x?y=1 - 200 52 application/json 12.3456ms" (.NET 8;
/// older ones put "- - -" before the status).
static FINISHED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"Request finished (?P<proto>\S+) (?P<method>[A-Z]+) (?P<url>\S+)(?: -)+ (?P<status>\d{3}) (?P<rest>.*?) ?(?P<ms>[\d.,]+)ms\s*$",
    )
});
/// "Request starting HTTP/1.1 POST http://localhost:5000/api/x - application/json 52" (.NET 8; older ones leave out
/// the "-" before the content type).
static STARTING: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"Request starting (?P<proto>\S+) (?P<method>[A-Z]+) (?P<url>\S+)(?P<rest>.*)$"));
/// Serilog's request logging: "HTTP GET /api/x responded 200 in 12.3456 ms".
static SERILOG: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"HTTP (?P<method>[A-Z]+) (?P<url>\S+) responded (?P<status>\d{3}) in (?P<ms>[\d.,]+) ms")
});
/// The console logger's line of an entry's scopes, after its header: "      => SpanId:1, TraceId:2 => RequestPath:/x
/// RequestId:0HN7:00000002".
static SCOPE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s+=> "));
static REQUEST_ID: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bRequestId:(\S+)"));
/// The console logger's header line of a request entry; its message is on the next line.
static HEADER: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^\s*\w+: Microsoft\.AspNetCore\.Hosting\.Diagnostics\[\d+\]\s*$"));
/// A path segment that is an id: a number, a GUID, a long hex string.
static ID: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(\d+|[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}|[0-9a-fA-F]{24,})$")
});
/// A path segment that is a user's name: `jo@contoso`, `jo%40contoso.com`.
static USER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^.+(@|%40).+$"));
/// An image at a scale, `logo@2x.png`: a file, not a user's name.
static SCALED: LazyLock<Regex> = LazyLock::new(|| pattern(r"@\d+(\.\d+)?x\.\w+$"));

/// A request as its start line says it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Started {
    pub method: String,
    pub path: String,
    pub proto: String,
    /// The request body's content type and length, when it has one.
    pub content: String,
    pub length: String,
}

/// A request as its log lines say it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Finished {
    pub method: String,
    pub path: String,
    pub status: u16,
    /// How long it took; `None` when its line doesn't say (uvicorn's), which is never counted as no time.
    pub ms: Option<f64>,
    /// The response's length and content type, when the line says them.
    pub length: String,
    pub content: String,
    pub proto: String,
    /// What its start line said: the request body's content type and length.
    pub sent_content: String,
    pub sent_length: String,
    /// The numbers of the app's output lines it logged while it ran (`first..=last`, none when `last < first`);
    /// `None` without a start line (Serilog's request log).
    pub logs: Option<(u64, u64)>,
    /// Other requests of the app ran at the same time, so some of those lines may be theirs.
    pub mixed: bool,
    /// The numbers of the lines the app logged in its scope (its RequestId), when the app logs scopes: exactly its
    /// own, with no guessing by time.
    pub exact: Option<Vec<u64>>,
    /// Its EF Core commands, from the lines it logged (summed up as it finishes: the lines may be gone later).
    pub db: Option<DbSummary>,
    /// When its finished line arrived: its waterfall (#38) places its lines from there back.
    pub ended: Option<std::time::Instant>,
    /// It came to another host than this machine: through a tunnel (#102).
    pub outside: bool,
    /// Where the app served it, when its line names this machine: it's sent again there.
    pub served: Option<Served>,
    /// Its RequestId, when its log says it.
    pub request_id: Option<String>,
    /// The trace it ran in, when its event says it.
    pub trace: Option<String>,
    /// Where it was read from: its app's console or its structured events.
    pub source: Source,
    /// When each of its `exact` lines was logged, in ms from its start, when its events said so.
    pub timed: Option<Vec<f64>>,
}

/// Where a request was read from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// Its app's console log lines.
    #[default]
    Console,
    /// Its app's structured events (`"logs": "lazyrunner"`): exact.
    Events,
    /// Its command app's access line: what was asked, its status and perhaps its time, nothing else.
    AccessLine,
}

impl Source {
    /// Its name in the agent tools' answers.
    pub fn name(self) -> &'static str {
        match self {
            Self::Console => "console",
            Self::Events => "events",
            Self::AccessLine => "access_line",
        }
    }
}

/// The address on this machine an app served a request on: https or http, and the port.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Served {
    pub secure: bool,
    pub port: u16,
}

/// What a request did in the database: its EF Core commands - how many, their total and the slowest - and the query
/// it ran over and over, when that looks like an N+1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DbSummary {
    pub commands: usize,
    pub total_ms: f64,
    pub slowest_ms: f64,
    pub repeated: Option<Repeated>,
}

/// One query run `count` times by a request (its parameters aside), `total_ms` in all.
#[derive(Clone, Debug, PartialEq)]
pub struct Repeated {
    pub sql: String,
    pub count: usize,
    pub total_ms: f64,
}

/// The EF Core commands among a request's log lines: each "Executed DbCommand (12ms) [Parameters=...]" and the SQL on
/// the indented lines after it, up to the next log entry. `None` without any.
pub fn db_summary<'a>(lines: impl IntoIterator<Item = &'a str>) -> Option<DbSummary> {
    let mut commands: Vec<(f64, String)> = Vec::new();
    let mut in_command = false;
    for line in lines {
        if let Some(ms) = db_command_ms(line) {
            commands.push((ms, String::new()));
            in_command = true;
        } else if in_command && line.starts_with(char::is_whitespace) {
            let sql = &mut commands.last_mut().expect("a command").1;
            if !sql.is_empty() {
                sql.push(' ');
            }
            sql.push_str(line.trim());
        } else {
            in_command = false;
        }
    }
    summarize(&commands)
}

/// A request's EF Core commands - how long each took and its SQL - summed up; `None` without any.
pub fn summarize(commands: &[(f64, String)]) -> Option<DbSummary> {
    if commands.is_empty() {
        return None;
    }
    let mut same: HashMap<&str, (usize, f64)> = HashMap::new();
    for (ms, sql) in commands.iter().filter(|(_, sql)| !sql.is_empty()) {
        let entry = same.entry(sql.as_str()).or_default();
        (entry.0, entry.1) = (entry.0 + 1, entry.1 + ms);
    }
    let repeated = same
        .into_iter()
        .filter(|(_, (count, _))| *count >= N_PLUS_ONE)
        .max_by(|a, b| a.1.0.cmp(&b.1.0).then(b.0.cmp(a.0)))
        .map(|(sql, (count, total_ms))| Repeated { sql: sql.to_string(), count, total_ms });
    Some(DbSummary {
        commands: commands.len(),
        total_ms: commands.iter().map(|(ms, _)| ms).sum(),
        slowest_ms: commands.iter().map(|(ms, _)| *ms).fold(0.0, f64::max),
        repeated,
    })
}

/// What an app's output line is to the requests view.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// Not part of a request log.
    Other,
    /// Part of one, nothing to record (the header of an entry).
    Hidden,
    /// A request started.
    Started(Started),
    /// A finished request.
    Finished(Box<Finished>),
}

/// An entry's scope line: `Some(the RequestId)` - `Some(None)` when its scopes have none (outside a request);
/// `None` when the line isn't one.
pub fn scope(text: &str) -> Option<Option<String>> {
    SCOPE.is_match(text).then(|| REQUEST_ID.captures(text).map(|found| found[1].trim_end_matches(',').to_string()))
}

/// Reads one output line of a .NET app; `header` is whether the line before was a request entry's header (it is
/// updated for the next line).
pub fn classify(text: &str, header: &mut bool) -> Line {
    if std::mem::take(header) {
        return finished(text)
            .map(|request| Line::Finished(Box::new(request)))
            .or_else(|| starting(text).map(Line::Started))
            .unwrap_or(Line::Hidden);
    }
    if !text.contains("Hosting.Diagnostics") && !text.contains("Request ") && !text.contains(" responded ") {
        return Line::Other;
    }
    if HEADER.is_match(text) {
        *header = true;
        return Line::Hidden;
    }
    if let Some(request) = finished(text) {
        return Line::Finished(Box::new(request));
    }
    starting(text).map_or(Line::Other, Line::Started)
}

fn starting(text: &str) -> Option<Started> {
    let found = STARTING.captures(text)?;
    let mut rest: Vec<&str> = found["rest"].split_whitespace().collect();
    if rest.len() >= 3 && rest[0] == "-" {
        rest.remove(0);
    }
    let length = rest.pop().unwrap_or_default();
    let dash = |text: &str| if text == "-" { String::new() } else { text.to_string() };
    Some(Started {
        method: found["method"].to_string(),
        path: path_of(&found["url"]),
        proto: found["proto"].to_string(),
        content: dash(&rest.join(" ")),
        length: dash(length),
    })
}

/// A logged url's path and query.
pub(crate) fn path_of(url: &str) -> String {
    let path = match url.find("://") {
        Some(at) => url[at + 3..].find('/').map_or("/", |slash| &url[at + 3 + slash..]),
        None => url,
    };
    if path.is_empty() { "/".into() } else { path.to_string() }
}

fn finished(text: &str) -> Option<Finished> {
    let (found, rest) = match FINISHED.captures(text) {
        Some(found) => {
            let rest = found.name("rest").map_or("", |rest| rest.as_str()).trim().to_string();
            (found, rest)
        }
        None => (SERILOG.captures(text)?, String::new()),
    };
    let (length, content) = rest.split_once(' ').unwrap_or((rest.as_str(), ""));
    Some(Finished {
        method: found["method"].to_string(),
        path: path_of(&found["url"]),
        status: found["status"].parse().ok()?,
        ms: Some(found["ms"].replace(',', ".").parse().ok()?),
        length: length.trim_matches('-').to_string(),
        content: content.trim_matches('-').trim().to_string(),
        proto: found.name("proto").map_or_else(String::new, |proto| proto.as_str().to_string()),
        outside: outside(&found["url"]),
        served: served(&found["url"]),
        ..Finished::default()
    })
}

/// The names of this machine a request is sent again to.
const LOCAL_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];
/// The schemes a request is sent again with.
const SCHEMES: [&str; 2] = ["http", "https"];

/// A URL's scheme and host (without its port), lowercased; `None` without a scheme.
fn scheme_host(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let numbered = |port: &str| port.chars().all(|c| c.is_ascii_digit());
    let host = host.rsplit_once(':').filter(|(_, port)| numbered(port)).map_or(host, |(host, _)| host);
    Some((scheme.to_ascii_lowercase(), host.to_ascii_lowercase()))
}

/// Whether a request's URL names another host than this machine (it came through a tunnel).
pub(crate) fn outside(url: &str) -> bool {
    scheme_host(url).is_some_and(|(_, host)| !host.is_empty() && !LOCAL_HOSTS.contains(&host.as_str()))
}

/// Whether a URL is an app's on this machine: http or https to localhost, 127.0.0.1 or [::1].
pub fn is_local(url: &str) -> bool {
    scheme_host(url)
        .is_some_and(|(scheme, host)| SCHEMES.contains(&scheme.as_str()) && LOCAL_HOSTS.contains(&host.as_str()))
}

/// Where a logged URL says its app served it, when that's this machine.
pub(crate) fn served(url: &str) -> Option<Served> {
    if !is_local(url) {
        return None;
    }
    let secure = scheme_host(url).is_some_and(|(scheme, _)| scheme == "https");
    crate::apptypes::url_port(url).map(|port| Served { secure, port })
}

/// Where a request is sent again: on its app's own `port`, over https when the app served it so there; `None` when
/// the app's port isn't known.
pub fn local_url(request: &Request, port: Option<u16>) -> Option<String> {
    let port = port?;
    let secure = request.served.is_some_and(|served| served.secure && served.port == port);
    Some(format!("{}://localhost:{port}{}", if secure { "https" } else { "http" }, request.path))
}

/// An app's requests started and not finished yet, the oldest first, each with the output line count at its start
/// and whether another one ran beside it.
#[derive(Debug, Default)]
pub struct InFlight {
    items: VecDeque<(Started, u64, bool, std::time::Instant)>,
}

impl InFlight {
    /// The requests running now: what each started as, the line count at its start, and when (#97's live timeline).
    pub fn running(&self) -> impl Iterator<Item = (&Started, u64, std::time::Instant)> {
        self.items.iter().map(|(started, lines, _, at)| (started, *lines, *at))
    }

    /// A request started when the app had printed `lines` lines, at `at`.
    pub fn start(&mut self, started: Started, lines: u64, at: std::time::Instant) {
        let mixed = !self.items.is_empty();
        for item in &mut self.items {
            item.2 = true;
        }
        self.items.push_back((started, lines, mixed, at));
        if self.items.len() > MAX_IN_FLIGHT {
            self.items.pop_front();
        }
    }

    /// The request finished when the app had printed `lines` lines: what its start line said, and which lines it
    /// logged meanwhile.
    pub fn finish(&mut self, request: &mut Finished, lines: u64) {
        let same = |(started, ..): &(Started, u64, bool, std::time::Instant)| {
            started.method == request.method && started.path == request.path
        };
        let Some((started, from, mixed, _)) = self.items.iter().position(same).and_then(|at| self.items.remove(at))
        else {
            return;
        };
        if request.proto.is_empty() {
            request.proto = started.proto;
        }
        (request.sent_content, request.sent_length) = (started.content, started.length);
        request.logs = Some((from + 1, lines));
        request.mixed = mixed;
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

/// How long a database command took, from EF Core's log line "Executed DbCommand (12ms)".
pub fn db_command_ms(text: &str) -> Option<f64> {
    let rest = text.split_once("Executed DbCommand (")?.1;
    rest.split_once("ms)")?.0.replace(',', "").trim().parse().ok()
}

/// The endpoint a path belongs to: without the query, ids (numbers, GUIDs, long hex, user names like `jo@contoso`)
/// as `{id}`.
pub fn endpoint(path: &str) -> String {
    let path = path.split('?').next().unwrap_or_default();
    path.split('/').map(|part| if is_id(part) { "{id}" } else { part }).collect::<Vec<_>>().join("/")
}

fn is_id(part: &str) -> bool {
    ID.is_match(part) || (USER.is_match(part) && !SCALED.is_match(part))
}

/// A request one of the apps served.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    /// Counts up: tells a request from the ones after it.
    pub seq: u64,
    pub at: jiff::ZonedDateTime,
    /// The app's key.
    pub app: String,
    pub method: String,
    pub path: String,
    pub endpoint: String,
    pub status: u16,
    /// See [`Finished::ms`].
    pub ms: Option<f64>,
    pub length: String,
    pub content: String,
    pub proto: String,
    pub sent_content: String,
    pub sent_length: String,
    /// See [`Finished::logs`].
    pub logs: Option<(u64, u64)>,
    pub mixed: bool,
    /// See [`Finished::exact`].
    pub exact: Option<Vec<u64>>,
    pub db: Option<DbSummary>,
    /// See [`Finished::ended`].
    pub ended: Option<std::time::Instant>,
    /// See [`Finished::outside`].
    pub outside: bool,
    /// See [`Finished::served`].
    pub served: Option<Served>,
    /// See [`Finished::request_id`].
    pub request_id: Option<String>,
    /// See [`Finished::trace`].
    pub trace: Option<String>,
    pub source: Source,
    /// See [`Finished::timed`].
    pub timed: Option<Vec<f64>>,
}

/// The requests served, oldest first.
#[derive(Debug, Default)]
pub struct Requests {
    pub items: VecDeque<Request>,
    pub seq: u64,
}

impl Requests {
    pub fn add(&mut self, app: &str, request: Finished, at: jiff::ZonedDateTime) {
        self.seq += 1;
        self.items.push_back(made(self.seq, app, request, at));
        while self.items.len() > MAX_REQUESTS {
            self.items.pop_front();
        }
    }
}

/// Request `seq` of app `app`, finished at `at`.
pub(crate) fn made(seq: u64, app: &str, request: Finished, at: jiff::ZonedDateTime) -> Request {
    let Finished {
        method,
        path,
        status,
        ms,
        length,
        content,
        proto,
        sent_content,
        sent_length,
        logs,
        mixed,
        exact,
        db,
        ended,
        outside,
        served,
        request_id,
        trace,
        source,
        timed,
    } = request;
    let endpoint = endpoint(&path);
    Request {
        seq,
        at,
        app: app.into(),
        method,
        path,
        endpoint,
        status,
        ms,
        length,
        content,
        proto,
        sent_content,
        sent_length,
        logs,
        mixed,
        exact,
        db,
        ended,
        outside,
        served,
        request_id,
        trace,
        source,
        timed,
    }
}

/// An endpoint's requests summed up.
#[derive(Clone, Debug, PartialEq)]
pub struct Endpoint {
    pub app: String,
    pub method: String,
    pub endpoint: String,
    pub count: usize,
    pub errors: usize,
    /// How long its requests took; `None` when none of their lines said.
    pub times: Option<Times>,
    /// Its requests that look like an N+1 (`DbSummary::repeated`).
    pub n_plus_one: usize,
}

impl Endpoint {
    /// The time 95% of its requests took at most, when a time is known.
    pub fn p95(&self) -> Option<f64> {
        self.times.map(|times| times.p95)
    }
}

/// How long an endpoint's requests took, in ms - those whose time is known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Times {
    pub avg: f64,
    pub p50: f64,
    pub p95: f64,
    pub max: f64,
    pub total: f64,
}

impl Times {
    pub fn of(mut times: Vec<f64>) -> Option<Self> {
        times.sort_by(f64::total_cmp);
        let max = *times.last()?;
        let total: f64 = times.iter().sum();
        let count = times.len();
        let percentile = |at: f64| times[((count as f64 * at).floor() as usize).min(count - 1)];
        Some(Self { avg: total / count as f64, p50: percentile(0.5), p95: percentile(0.95), max, total })
    }
}

/// The slowest first, for a sort; one whose time isn't known comes after all the others.
pub fn slowest_first(a: Option<f64>, b: Option<f64>) -> std::cmp::Ordering {
    let known = |ms: Option<f64>| ms.unwrap_or(f64::NEG_INFINITY);
    known(b).total_cmp(&known(a))
}

/// One endpoint's requests while they're summed up.
struct Group<'a> {
    app: &'a str,
    method: &'a str,
    endpoint: &'a str,
    count: usize,
    times: Vec<f64>,
    errors: usize,
    n_plus_one: usize,
}

/// The requests per app, method and endpoint, in the order they first appear.
pub fn endpoints<'a>(requests: impl Iterator<Item = &'a Request>) -> Vec<Endpoint> {
    let mut groups: Vec<Group> = Vec::new();
    let mut index: HashMap<(&str, &str, &str), usize> = HashMap::new();
    for request in requests {
        let key = (request.app.as_str(), request.method.as_str(), request.endpoint.as_str());
        let at = *index.entry(key).or_insert_with(|| {
            let (app, method, endpoint) = key;
            groups.push(Group { app, method, endpoint, count: 0, times: Vec::new(), errors: 0, n_plus_one: 0 });
            groups.len() - 1
        });
        let group = &mut groups[at];
        group.count += 1;
        group.times.extend(request.ms);
        group.errors += usize::from(request.status >= 400);
        group.n_plus_one += usize::from(request.db.as_ref().is_some_and(|db| db.repeated.is_some()));
    }
    groups
        .into_iter()
        .map(|Group { app, method, endpoint, count, times, errors, n_plus_one }| Endpoint {
            app: app.into(),
            method: method.into(),
            endpoint: endpoint.into(),
            count,
            errors,
            times: Times::of(times),
            n_plus_one,
        })
        .collect()
}

/// How long a request sent again may take.
const REPLAY_TIMEOUT: Duration = Duration::from_secs(30);

/// The methods lazyrunner sends again: they change nothing, and have no body (the log doesn't keep bodies).
pub const REPLAYABLE: [&str; 3] = ["GET", "HEAD", "OPTIONS"];

/// Sends a request again, `method` to `url` with no body: the status it got and how long it took (ms), or why not.
pub fn replay(method: &str, url: &str) -> Result<(u16, f64), String> {
    send(method, url, &[], None)
}

/// Sends a request to an app on this machine - nowhere else - with `headers` and `body`: the status it got and how
/// long it took (ms), or why not. A redirect isn't followed, no proxy is used, and since it's this machine's own
/// address, the dev certificate an https app has is taken as it is.
pub fn send(method: &str, url: &str, headers: &[(String, String)], body: Option<&str>) -> Result<(u16, f64), String> {
    let (response, started) = answered(method, url, headers, body)?;
    Ok((response.status().as_u16(), started.elapsed().as_secs_f64() * 1000.0))
}

/// The same, with the whole answer: its headers, and its body - the first `most` bytes of it - read in the time it took.
pub fn exchange(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<&str>,
    most: u64,
) -> Result<super::compare::Reply, String> {
    use std::io::Read as _;
    let (mut response, started) = answered(method, url, headers, body)?;
    let mut read = Vec::new();
    let answer = response.body_mut().as_reader();
    answer.take(most + 1).read_to_end(&mut read).map_err(|error| error.to_string())?;
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    let cut = read.len() as u64 > most;
    read.truncate(most as usize);
    let value = |value: &ureq::http::HeaderValue| String::from_utf8_lossy(value.as_bytes()).into_owned();
    let headers = response.headers().iter().map(|(name, each)| (name.to_string(), value(each))).collect();
    Ok(super::compare::Reply { status: response.status().as_u16(), ms, headers, body: read, cut })
}

/// Sends a request to an app on this machine: its answer, the body not read yet, and when it was sent.
fn answered(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<&str>,
) -> Result<(ureq::http::Response<ureq::Body>, Instant), String> {
    if !is_local(url) {
        return Err(format!("{url} isn't an app's on this machine (localhost, 127.0.0.1 or [::1])"));
    }
    let tls = ureq::tls::TlsConfig::builder().disable_verification(true).build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(REPLAY_TIMEOUT))
        .ip_family(super::local_address::family_of(url))
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .tls_config(tls)
        .build()
        .into();
    let mut request = ureq::http::Request::builder().method(method).uri(url);
    for (name, value) in headers {
        request = request.header(name, value);
    }
    let started = Instant::now();
    let sent = match body {
        Some(body) => request.body(body.to_string()).map(|request| agent.run(request)),
        None => request.body(()).map(|request| agent.run(request)),
    };
    let response = sent.map_err(|error| error.to_string())?.map_err(|error| error.to_string())?;
    Ok((response, started))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_to_another_host_than_this_machine_came_from_outside() {
        let tunnel = "Request finished HTTP/1.1 GET https://k3x9-47201.euw.devtunnels.ms/api/x - 200 2 - 1.2ms";
        let local = "Request finished HTTP/1.1 GET http://localhost:47201/api/x - 200 2 - 1.2ms";
        assert!(finished(tunnel).unwrap().outside);
        assert!(!finished(local).unwrap().outside);
        assert!(!finished("Request finished HTTP/1.1 GET http://127.0.0.1:5000/ - 200 0 - 0.5ms").unwrap().outside);
    }

    #[test]
    fn a_request_is_sent_again_and_its_status_comes_back() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = [0; 1024];
            let _ = stream.read(&mut asked);
            let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n");
        });
        let (status, ms) = replay("GET", &format!("http://127.0.0.1:{port}/api/orders/42")).unwrap();
        assert_eq!(status, 204);
        assert!(ms >= 0.0);
        let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let closed = dead.local_addr().unwrap().port();
        drop(dead);
        assert!(replay("GET", &format!("http://127.0.0.1:{closed}/")).is_err(), "nothing listens there");
    }

    #[test]
    fn a_request_is_sent_again_with_its_headers_and_body() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (told, heard) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut asked = Vec::new();
            let mut chunk = [0; 1024];
            while !String::from_utf8_lossy(&asked).ends_with("{\"qty\":2}") {
                let Ok(read) = stream.read(&mut chunk) else { break };
                if read == 0 {
                    break;
                }
                asked.extend_from_slice(&chunk[..read]);
            }
            let _ = stream.write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n");
            let _ = told.send(String::from_utf8_lossy(&asked).to_string());
        });
        let headers = [
            ("Authorization".to_string(), "Bearer abc".to_string()),
            ("Content-Type".to_string(), "application/json".to_string()),
        ];
        let url = format!("http://127.0.0.1:{port}/api/orders?shop=1");
        let (status, _) = send("POST", &url, &headers, Some("{\"qty\":2}")).unwrap();
        assert_eq!(status, 201);
        let asked = heard.recv_timeout(Duration::from_secs(5)).unwrap().to_lowercase();
        assert!(asked.starts_with("post /api/orders?shop=1 http/1.1\r\n"), "{asked}");
        assert!(asked.contains("authorization: bearer abc\r\n") && asked.contains("content-type: application/json"));
        assert!(asked.ends_with("\r\n\r\n{\"qty\":2}"), "{asked}");
    }

    #[test]
    fn a_request_goes_again_only_to_its_app_on_this_machine() {
        assert!(is_local("http://localhost:5000/x") && is_local("https://127.0.0.1/") && is_local("http://[::1]:80"));
        assert!(!is_local("http://example.test/") && !is_local("ftp://localhost/") && !is_local("/api/orders"));
        assert!(!is_local("http://localhost@example.test/"), "a user name isn't the host");
        assert!(
            send("GET", "https://example.test/api", &[], None).unwrap_err().contains("isn't an app's on this machine")
        );
        let logged = "Request finished HTTP/2 POST https://localhost:47211/api/orders?x=1 - 201 0 - 3.2ms";
        let mut requests = Requests::default();
        requests.add("orders", finished(logged).unwrap(), jiff::ZonedDateTime::now());
        let request = requests.items[0].clone();
        assert_eq!(request.served, Some(Served { secure: true, port: 47211 }));
        assert_eq!(local_url(&request, Some(47211)).unwrap(), "https://localhost:47211/api/orders?x=1");
        assert_eq!(local_url(&request, Some(47201)).unwrap(), "http://localhost:47201/api/orders?x=1", "its own port");
        assert_eq!(local_url(&request, None), None, "no port known");
        let tunnel = "Request finished HTTP/1.1 GET https://k3x9-47201.euw.devtunnels.ms/api/x - 200 2 - 1.2ms";
        assert_eq!(finished(tunnel).unwrap().served, None, "not this machine");
    }

    fn read(lines: &[&str]) -> Vec<Line> {
        let mut header = false;
        lines.iter().map(|line| classify(line, &mut header)).collect()
    }

    #[test]
    fn aspnet_and_serilog_request_lines_are_read() {
        let lines = read(&[
            "info: Microsoft.AspNetCore.Hosting.Diagnostics[1]",
            "      Request starting HTTP/1.1 GET http://localhost:47201/api/orders/42?full=1 - - -",
            "info: Microsoft.AspNetCore.Hosting.Diagnostics[2]",
            "      Request finished HTTP/1.1 GET http://localhost:47201/api/orders/42?full=1 - 200 512 application/json;+charset=utf-8 12,3456ms",
            "info: Orders.Api[0]",
            "[10:00:00 INF] HTTP POST /api/orders responded 500 in 1532.1 ms",
            "      Request finished HTTP/1.1 GET http://localhost:47201/ - - - 404 0 - 0.5ms",
        ]);
        assert_eq!(lines[0], Line::Hidden);
        let Line::Started(started) = &lines[1] else { panic!("{:?}", lines[1]) };
        assert_eq!((started.method.as_str(), started.path.as_str()), ("GET", "/api/orders/42?full=1"));
        assert_eq!((started.content.as_str(), started.length.as_str()), ("", ""));
        assert_eq!(lines[2], Line::Hidden);
        let Line::Finished(get) = &lines[3] else { panic!("{:?}", lines[3]) };
        assert_eq!((get.method.as_str(), get.path.as_str(), get.status), ("GET", "/api/orders/42?full=1", 200));
        assert_eq!(get.ms, Some(12.3456));
        assert_eq!((get.length.as_str(), get.content.as_str()), ("512", "application/json;+charset=utf-8"));
        assert_eq!(get.proto, "HTTP/1.1");
        assert_eq!(lines[4], Line::Other);
        let Line::Finished(post) = &lines[5] else { panic!("{:?}", lines[5]) };
        assert_eq!(
            (post.method.as_str(), post.path.as_str(), post.status, post.ms),
            ("POST", "/api/orders", 500, Some(1532.1))
        );
        let Line::Finished(old) = &lines[6] else { panic!("{:?}", lines[6]) };
        assert_eq!((old.path.as_str(), old.status), ("/", 404), "the older format");
    }

    #[test]
    fn endpoints_group_ids_and_sum_up() {
        let path = "/api/orders/42/lines/0f8fad5b-d9cb-469f-a165-70867728950e?x=1";
        assert_eq!(endpoint(path), "/api/orders/{id}/lines/{id}");
        assert_eq!(endpoint("/api/users/image/jo@contoso"), "/api/users/image/{id}");
        assert_eq!(endpoint("/api/users/image/jo%40contoso.com"), "/api/users/image/{id}");
        assert_eq!(endpoint("/api/users/@me"), "/api/users/@me", "not a user's name");
        assert_eq!(endpoint("/img/logo@2x.png"), "/img/logo@2x.png", "an image at a scale, not a user's name");
        let mut requests = Requests::default();
        let now = jiff::ZonedDateTime::now();
        for (path, status, ms) in [("/api/orders/1", 200, 10.0), ("/api/orders/2", 500, 30.0), ("/api/cart", 200, 5.0)]
        {
            requests.add(
                "orders",
                Finished { method: "GET".into(), path: path.into(), status, ms: Some(ms), ..Finished::default() },
                now.clone(),
            );
        }
        let summed = endpoints(requests.items.iter());
        assert_eq!(summed.len(), 2);
        assert_eq!((summed[0].endpoint.as_str(), summed[0].count, summed[0].errors), ("/api/orders/{id}", 2, 1));
        let times = Times { avg: 20.0, p50: 30.0, p95: 30.0, max: 30.0, total: 40.0 };
        assert_eq!(summed[0].times, Some(times));
        assert_eq!(requests.items.back().map(|request| request.seq), Some(3));
    }

    #[test]
    fn an_endpoints_times_are_of_the_requests_whose_time_is_known() {
        let mut requests = Requests::default();
        for (path, ms) in [("/cart", Some(40.0)), ("/cart", None), ("/cart", Some(20.0)), ("/orders", None)] {
            let request = Finished { method: "GET".into(), path: path.into(), status: 200, ms, ..Finished::default() };
            requests.add("shop", request, jiff::ZonedDateTime::now());
        }
        let summed = endpoints(requests.items.iter());
        assert_eq!((summed[0].endpoint.as_str(), summed[0].count), ("/cart", 3));
        assert_eq!(summed[0].times, Some(Times { avg: 30.0, p50: 40.0, p95: 40.0, max: 40.0, total: 60.0 }));
        assert_eq!((summed[1].count, summed[1].times), (1, None), "not 0 ms");
        let mut times = [Some(5.0), None, Some(0.0), Some(9.0)];
        times.sort_by(|a, b| slowest_first(*a, *b));
        assert_eq!(times, [Some(9.0), Some(5.0), Some(0.0), None]);
    }

    #[test]
    fn start_lines_say_what_was_sent() {
        let started = |line: &str| match read(&[line]).remove(0) {
            Line::Started(started) => started,
            other => panic!("{other:?}"),
        };
        let post =
            started("      Request starting HTTP/2 POST https://localhost:5001/api/orders - application/json 52");
        assert_eq!(
            (post.proto.as_str(), post.content.as_str(), post.length.as_str()),
            ("HTTP/2", "application/json", "52")
        );
        let old = started(
            "      Request starting HTTP/1.1 PUT http://localhost:5000/api/x application/json; charset=utf-8 7",
        );
        assert_eq!((old.content.as_str(), old.length.as_str()), ("application/json; charset=utf-8", "7"));
        assert_eq!(started("Request starting HTTP/1.1 GET http://localhost:5000/ - -").content, "");
    }

    #[test]
    fn a_finished_request_gets_the_lines_logged_while_it_ran() {
        let start = |path: &str| Started { method: "GET".into(), path: path.into(), ..Started::default() };
        let done = |path: &str| Finished { method: "GET".into(), path: path.into(), ..Finished::default() };
        let mut flights = InFlight::default();
        flights.start(start("/a"), 10, std::time::Instant::now());
        let mut a = done("/a");
        flights.finish(&mut a, 14);
        assert_eq!((a.logs, a.mixed), (Some((11, 14)), false));
        flights.start(start("/b"), 20, std::time::Instant::now());
        flights.start(start("/c"), 21, std::time::Instant::now());
        let (mut c, mut b) = (done("/c"), done("/b"));
        flights.finish(&mut c, 25);
        flights.finish(&mut b, 30);
        assert_eq!((b.logs, b.mixed, c.logs, c.mixed), (Some((21, 30)), true, Some((22, 25)), true));
        let mut unknown = done("/never-started");
        flights.finish(&mut unknown, 31);
        assert_eq!(unknown.logs, None, "Serilog logs no start line");
    }

    #[test]
    fn the_same_query_run_over_and_over_is_an_n_plus_one() {
        let mut lines: Vec<String> = [
            "info: Microsoft.AspNetCore.Routing.EndpointMiddleware[0]",
            "      Executing endpoint",
            "info: Microsoft.EntityFrameworkCore.Database.Command[20101]",
            "      Executed DbCommand (40ms) [Parameters=[], CommandType='Text', CommandTimeout='30']",
            "      SELECT [o].[Id] FROM [Orders] AS [o]",
        ]
        .map(String::from)
        .to_vec();
        for (id, ms) in ["2", "3", "1"].iter().cycle().take(12).enumerate() {
            lines.push("info: Microsoft.EntityFrameworkCore.Database.Command[20101]".into());
            lines.push(format!("      Executed DbCommand ({ms}ms) [Parameters=[@__id_0='{id}'], CommandType='Text']"));
            lines.push("      SELECT [l].[Id], [l].[Amount]".into());
            lines.push("      FROM [Lines] AS [l] WHERE [l].[OrderId] = @__id_0".into());
        }
        lines.push("info: Microsoft.AspNetCore.Routing.EndpointMiddleware[1]".into());
        let db = db_summary(lines.iter().map(String::as_str)).expect("commands");
        assert_eq!((db.commands, db.slowest_ms), (13, 40.0));
        assert_eq!(db.total_ms, 40.0 + 4.0 * (2.0 + 3.0 + 1.0));
        let repeated = db.repeated.expect("an N+1");
        assert_eq!(repeated.sql, "SELECT [l].[Id], [l].[Amount] FROM [Lines] AS [l] WHERE [l].[OrderId] = @__id_0");
        assert_eq!((repeated.count, repeated.total_ms), (12, 4.0 * (2.0 + 3.0 + 1.0)));
        let few = db_summary(lines[..25].iter().map(String::as_str)).expect("commands");
        assert_eq!(few.repeated, None, "five times isn't a loop");
        assert_eq!(db_summary(["info: nothing", "      else"]), None);
    }
}
