//! Requests from structured events (`"logs": "lazyrunner"`): Serilog's request log (`UseSerilogRequestLogging`, "HTTP
//! GET /x responded 200 in 12.3456 ms") or ASP.NET's own "Request finished", read from their properties - exact where
//! the console's lines are parsed - with the events their app logged while serving them (by RequestId, else by trace)
//! and the EF Core commands among those. A request its app's console printed too shows once.

use std::collections::{HashMap, VecDeque};

use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use serde_json::Value;

use super::log_events::LogEvent;
use super::requests::{self, Finished, Request, Requests, Source, Started};

/// The logger of Serilog's request log, `UseSerilogRequestLogging`'s middleware.
const SERILOG_REQUESTS: &str = "Serilog.AspNetCore.RequestLoggingMiddleware";
/// The logger of ASP.NET's own request log, and what its templates of a request's start and finish start with.
const HOSTING: &str = "Microsoft.AspNetCore.Hosting.Diagnostics";
const HOSTING_STARTING: &str = "Request starting ";
const HOSTING_FINISHED: &str = "Request finished ";
/// The logger of EF Core's commands, and what its template of one that ran starts with.
const EF_COMMANDS: &str = "Microsoft.EntityFrameworkCore.Database.Command";
const EXECUTED: &str = "Executed DbCommand";
const SOURCE_CONTEXT: &str = "SourceContext";
pub(crate) const REQUEST_ID: &str = "RequestId";
/// The events kept per app for the requests they were logged in, the newest (one whose request never finishes is
/// forgotten).
const MAX_PENDING: usize = 4096;
/// How far apart the same request's console line and event may be, and how many of the newest requests are looked
/// through for it.
const SAME_WITHIN: SignedDuration = SignedDuration::from_secs(5);
const LOOKBACK: usize = 256;

fn text<'a>(event: &'a LogEvent, name: &str) -> Option<&'a str> {
    event.properties.get(name)?.as_str()
}

/// A property's number: a JSON number, or text like EF Core's "1,234".
fn number(event: &LogEvent, name: &str) -> Option<f64> {
    match event.properties.get(name)? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.replace(',', "").trim().parse().ok(),
        _ => None,
    }
}

/// A property as the console would write it: text as it is, a number written out, nothing for null.
fn written(event: &LogEvent, name: &str) -> String {
    match event.properties.get(name) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

fn logged_by(event: &LogEvent, logger: &str) -> bool {
    text(event, SOURCE_CONTEXT) == Some(logger)
}

fn hosting(event: &LogEvent, template: &str) -> bool {
    logged_by(event, HOSTING) && event.template.starts_with(template)
}

/// Whether an event is a request's own log - its start or its finish - which stays out of the columns, as its
/// console line does.
pub fn is_request_log(event: &LogEvent) -> bool {
    logged_by(event, SERILOG_REQUESTS) || hosting(event, HOSTING_STARTING) || hosting(event, HOSTING_FINISHED)
}

/// The request an event says finished: Serilog's `RequestMethod`, `RequestPath`, `StatusCode` and `Elapsed`, or
/// ASP.NET's `Method`, its URL's parts, `StatusCode` and `ElapsedMilliseconds`.
fn finished(event: &LogEvent) -> Option<Finished> {
    let request = if logged_by(event, SERILOG_REQUESTS) {
        Finished {
            method: text(event, "RequestMethod")?.to_string(),
            path: requests::path_of(text(event, "RequestPath")?),
            status: number(event, "StatusCode")? as u16,
            ms: Some(number(event, "Elapsed")?),
            ..Finished::default()
        }
    } else if hosting(event, HOSTING_FINISHED) {
        let url = url(event);
        Finished {
            method: text(event, "Method")?.to_string(),
            path: requests::path_of(&url),
            status: number(event, "StatusCode")? as u16,
            ms: Some(number(event, "ElapsedMilliseconds")?),
            length: written(event, "ContentLength"),
            content: written(event, "ContentType"),
            proto: written(event, "Protocol"),
            outside: requests::outside(&url),
            served: requests::served(&url),
            ..Finished::default()
        }
    } else {
        return None;
    };
    let request_id = text(event, REQUEST_ID).map(str::to_string);
    Some(Finished { request_id, trace: event.trace.clone(), source: Source::Events, ..request })
}

/// The URL ASP.NET's request log names: its scheme, host, path base, path and query.
fn url(event: &LogEvent) -> String {
    let [scheme, host, base, path, query] =
        ["Scheme", "Host", "PathBase", "Path", "QueryString"].map(|name| written(event, name));
    format!("{scheme}://{host}{base}{path}{query}")
}

/// The request ASP.NET's "Request starting" event says started.
fn started(event: &LogEvent) -> Option<Started> {
    if !hosting(event, HOSTING_STARTING) {
        return None;
    }
    Some(Started {
        method: text(event, "Method")?.to_string(),
        path: requests::path_of(&url(event)),
        proto: written(event, "Protocol"),
        content: written(event, "ContentType"),
        length: written(event, "ContentLength"),
    })
}

/// The EF Core command an event says ran: how long it took (`elapsed`) and its SQL (`commandText`) on one line.
fn command(event: &LogEvent) -> Option<(f64, String)> {
    if !logged_by(event, EF_COMMANDS) || !event.template.starts_with(EXECUTED) {
        return None;
    }
    let sql: Vec<&str> = text(event, "commandText")?.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    Some((number(event, "elapsed")?, sql.join(" ")))
}

/// An event logged while a request ran: whose (its RequestId, its trace), when, the lines of its app's column it's on,
/// and what it says of the request.
#[derive(Clone, Debug)]
struct Logged {
    request_id: Option<String>,
    trace: Option<String>,
    at: Timestamp,
    lines: Vec<u64>,
    command: Option<(f64, String)>,
    started: Option<Started>,
}

impl Logged {
    /// Whether it was logged in the request with `request_id` and `trace`: by RequestId when both say one, else by
    /// trace.
    fn of(&self, request_id: Option<&str>, trace: Option<&str>) -> bool {
        match (self.request_id.as_deref(), request_id) {
            (Some(own), Some(theirs)) => own == theirs,
            _ => self.trace.is_some() && self.trace.as_deref() == trace,
        }
    }
}

/// The events of each app kept for the request they were logged in, until it finishes.
#[derive(Debug, Default)]
pub struct Pending {
    apps: HashMap<String, VecDeque<Logged>>,
}

impl Pending {
    /// An event shown on `lines` of its app's column: the request it says finished, with what its app logged while
    /// serving it - or, when it isn't one, kept for the request it was logged in.
    pub fn read(&mut self, event: &LogEvent, lines: Vec<u64>) -> Option<Finished> {
        match finished(event) {
            Some(request) => Some(self.finish(event, request, lines)),
            None => {
                self.keep(event, lines);
                None
            }
        }
    }

    fn keep(&mut self, event: &LogEvent, lines: Vec<u64>) {
        let request_id = text(event, REQUEST_ID).map(str::to_string);
        if request_id.is_none() && event.trace.is_none() {
            return;
        }
        let kept = self.apps.entry(event.app.clone()).or_default();
        let (command, started) = (command(event), started(event));
        kept.push_back(Logged { request_id, trace: event.trace.clone(), at: event.at, lines, command, started });
        if kept.len() > MAX_PENDING {
            kept.pop_front();
        }
    }

    /// Request `request`, which event `event` (on `lines`) says finished, with the events kept for it: their lines,
    /// each with when it was logged, its database commands, and what its start said.
    fn finish(&mut self, event: &LogEvent, mut request: Finished, lines: Vec<u64>) -> Finished {
        let kept = self.apps.entry(event.app.clone()).or_default();
        let (request_id, trace) = (request.request_id.clone(), event.trace.as_deref());
        let (own, rest): (Vec<Logged>, Vec<Logged>) =
            kept.drain(..).partition(|logged| logged.of(request_id.as_deref(), trace));
        *kept = rest.into();
        let took = request.ms.unwrap_or_default(); // an event that says one finished always says its time
        let from_start = |at: Timestamp| at.duration_since(event.at).as_secs_f64() * 1000.0 + took;
        let mut timed: Vec<(u64, f64)> = own
            .iter()
            .flat_map(|logged| logged.lines.iter().map(move |number| (*number, from_start(logged.at))))
            .collect();
        timed.extend(lines.into_iter().map(|number| (number, took)));
        let commands: Vec<(f64, String)> = own.iter().filter_map(|logged| logged.command.clone()).collect();
        request.db = requests::summarize(&commands);
        if let Some(started) = own.into_iter().find_map(|logged| logged.started) {
            if request.proto.is_empty() {
                request.proto = started.proto;
            }
            (request.sent_content, request.sent_length) = (started.content, started.length);
        }
        let (exact, offsets): (Vec<u64>, Vec<f64>) = timed.into_iter().unzip();
        (request.exact, request.timed) = (Some(exact), Some(offsets));
        request
    }
}

impl Requests {
    /// Adds request `request` app `app` finished at `at` - unless it's one here already, seen the other way (on its
    /// console and as an event) or as another event with its RequestId: then the two are one, the event's version
    /// first (it's exact). Whether it was new.
    pub fn merge(&mut self, app: &str, request: Finished, at: ZonedDateTime) -> bool {
        let Some(index) = self.same(app, &request, &at) else {
            self.add(app, request, at);
            return true;
        };
        let known = &mut self.items[index];
        let fresh = requests::made(known.seq, app, request, at);
        if fresh.source == Source::Events && known.source != Source::Events {
            let older = std::mem::replace(known, fresh);
            fill(known, older);
        } else {
            fill(known, fresh);
        }
        false
    }

    /// The oldest of the newest requests that is `request`, finished at about `at`.
    fn same(&self, app: &str, request: &Finished, at: &ZonedDateTime) -> Option<usize> {
        let near = |known: &Request| known.at.timestamp().duration_since(at.timestamp()).abs() <= SAME_WITHIN;
        self.items
            .iter()
            .enumerate()
            .rev()
            .take(LOOKBACK)
            .rfind(|(_, known)| known.app == app && near(known) && alike(known, request))
            .map(|(index, _)| index)
    }
}

/// Whether a request here and a new one are the same: by RequestId when both say one, else - one seen on the console
/// and the other as an event - by method, path (its query aside) and status. Two its app printed never are.
fn alike(known: &Request, new: &Finished) -> bool {
    if known.source != Source::Events && new.source != Source::Events {
        return false;
    }
    match (&known.request_id, &new.request_id) {
        (Some(known_id), Some(new_id)) => known_id == new_id,
        _ => {
            known.source != new.source
                && known.method == new.method
                && bare(&known.path) == bare(&new.path)
                && known.status == new.status
        }
    }
}

fn bare(path: &str) -> &str {
    path.split('?').next().unwrap_or_default()
}

/// Fills in what `into` doesn't say with what `from` - the same request, read another way - does.
fn fill(into: &mut Request, from: Request) {
    let texts = [
        (&mut into.proto, from.proto),
        (&mut into.length, from.length),
        (&mut into.content, from.content),
        (&mut into.sent_content, from.sent_content),
        (&mut into.sent_length, from.sent_length),
    ];
    for (text, other) in texts {
        if text.is_empty() {
            *text = other;
        }
    }
    if !into.path.contains('?') && from.path.contains('?') && bare(&from.path) == into.path {
        into.path = from.path;
    }
    let lineless = into.exact.as_ref().is_none_or(Vec::is_empty);
    if lineless && (from.exact.is_some() || from.logs.is_some()) {
        (into.exact, into.timed) = (from.exact, from.timed);
    }
    if into.logs.is_none() {
        (into.logs, into.mixed) = (from.logs, from.mixed);
    }
    into.ms = into.ms.or(from.ms);
    into.db = into.db.take().or(from.db);
    into.ended = into.ended.or(from.ended);
    into.served = into.served.or(from.served);
    into.outside |= from.outside;
    into.request_id = into.request_id.take().or(from.request_id);
    into.trace = into.trace.take().or(from.trace);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::log_events::parse;

    /// One request as an app using `UseSerilogRequestLogging` sends it, with ASP.NET's own request log on too: its
    /// start, a line it logged, two EF Core commands, a warning with only its trace, another request's line, Serilog's
    /// completion event, then ASP.NET's "Request finished".
    const BATCH: &str = concat!(
        r#"{"@t":"2026-12-15T09:30:01.0000000Z","@mt":"Request starting {Protocol} {Method} {Scheme}://{Host}{PathBase}{Path}{QueryString} - {ContentType} {ContentLength}","Protocol":"HTTP/1.1","Method":"POST","ContentType":"application/json","ContentLength":52,"Scheme":"http","Host":"localhost:5000","PathBase":"","Path":"/api/orders","QueryString":"?shop=1","EventId":{"Id":1},"SourceContext":"Microsoft.AspNetCore.Hosting.Diagnostics","RequestId":"0HN1:00000001","RequestPath":"/api/orders","ConnectionId":"0HN1","@tr":"aaaa","@sp":"01"}"#,
        "\n",
        r#"{"@t":"2026-12-15T09:30:01.0100000Z","@mt":"Placing order for {Shop}","Shop":1,"SourceContext":"Shop.Orders","RequestId":"0HN1:00000001","@tr":"aaaa"}"#,
        "\n",
        r#"{"@t":"2026-12-15T09:30:01.0300000Z","@mt":"Executed DbCommand ({elapsed}ms) [Parameters=[{parameters}], CommandType='{commandType}', CommandTimeout='{commandTimeout}']{newLine}{commandText}","elapsed":"12","parameters":"","commandType":"Text","commandTimeout":30,"newLine":"\n","commandText":"SELECT [o].[Id]\nFROM [Orders] AS [o]","EventId":{"Id":20101},"SourceContext":"Microsoft.EntityFrameworkCore.Database.Command","RequestId":"0HN1:00000001","@tr":"aaaa"}"#,
        "\n",
        r#"{"@t":"2026-12-15T09:30:02.0400000Z","@mt":"Executed DbCommand ({elapsed}ms) [Parameters=[{parameters}], CommandType='{commandType}', CommandTimeout='{commandTimeout}']{newLine}{commandText}","elapsed":"1,005","parameters":"","commandType":"Text","commandTimeout":30,"newLine":"\n","commandText":"INSERT INTO [Orders] DEFAULT VALUES","SourceContext":"Microsoft.EntityFrameworkCore.Database.Command","RequestId":"0HN1:00000001","@tr":"aaaa"}"#,
        "\n",
        r#"{"@t":"2026-12-15T09:30:02.0500000Z","@mt":"Stock is low","@l":"Warning","SourceContext":"Shop.Stock","@tr":"aaaa"}"#,
        "\n",
        r#"{"@t":"2026-12-15T09:30:02.0500000Z","@mt":"Polling","SourceContext":"Shop.Other","RequestId":"0HN1:00000002","@tr":"bbbb"}"#,
        "\n",
        r#"{"@t":"2026-12-15T09:30:02.1000000Z","@mt":"HTTP {RequestMethod} {RequestPath} responded {StatusCode} in {Elapsed:0.0000} ms","@r":["1100.0000"],"RequestMethod":"POST","RequestPath":"/api/orders","StatusCode":201,"Elapsed":1100.0,"SourceContext":"Serilog.AspNetCore.RequestLoggingMiddleware","RequestId":"0HN1:00000001","ConnectionId":"0HN1","@tr":"aaaa"}"#,
        "\n",
        r#"{"@t":"2026-12-15T09:30:02.1010000Z","@mt":"Request finished {Protocol} {Method} {Scheme}://{Host}{PathBase}{Path}{QueryString} - {StatusCode} {ContentLength} {ContentType} {ElapsedMilliseconds}ms","ElapsedMilliseconds":1101.2,"StatusCode":201,"ContentType":"application/json; charset=utf-8","ContentLength":null,"Protocol":"HTTP/1.1","Method":"POST","Scheme":"http","Host":"localhost:5000","PathBase":"","Path":"/api/orders","QueryString":"?shop=1","EventId":{"Id":2},"SourceContext":"Microsoft.AspNetCore.Hosting.Diagnostics","RequestId":"0HN1:00000001","@tr":"aaaa"}"#,
        "\n",
    );

    /// The batch read in order, each event on two lines numbered from 1 up: the requests they say finished.
    fn read(pending: &mut Pending) -> Vec<Finished> {
        let events = parse(BATCH, "shop", 100);
        let numbered = (1..).step_by(2).map(|first| vec![first, first + 1]);
        events.iter().zip(numbered).filter_map(|(event, lines)| pending.read(event, lines)).collect()
    }

    #[test]
    fn serilogs_request_log_is_a_request_with_the_events_logged_in_it() {
        let events = parse(BATCH, "shop", 100);
        let shown: Vec<bool> = events.iter().map(is_request_log).collect();
        assert_eq!(shown, [true, false, false, false, false, false, true, true]);
        let mut pending = Pending::default();
        let finished = read(&mut pending);
        assert_eq!(finished.len(), 2, "Serilog's and ASP.NET's");
        let serilog = &finished[0];
        assert_eq!(
            (serilog.method.as_str(), serilog.path.as_str(), serilog.status, serilog.ms),
            ("POST", "/api/orders", 201, Some(1100.0))
        );
        assert_eq!((serilog.source, serilog.request_id.as_deref()), (Source::Events, Some("0HN1:00000001")));
        assert_eq!(serilog.exact, Some(vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 13, 14]), "not the other request's");
        let timed = serilog.timed.clone().unwrap();
        assert_eq!((timed[0].round(), timed[5].round(), timed[11].round()), (0.0, 30.0, 1100.0));
        let db = serilog.db.clone().expect("its commands");
        assert_eq!((db.commands, db.total_ms, db.slowest_ms), (2, 1017.0, 1005.0));
        let (sent, proto) = ((serilog.sent_content.as_str(), serilog.sent_length.as_str()), serilog.proto.as_str());
        assert_eq!((sent, proto), (("application/json", "52"), "HTTP/1.1"), "from its start");
        let aspnet = &finished[1];
        assert_eq!((aspnet.path.as_str(), aspnet.ms, aspnet.status), ("/api/orders?shop=1", Some(1101.2), 201));
        assert_eq!((aspnet.content.as_str(), aspnet.length.as_str()), ("application/json; charset=utf-8", ""));
        assert!(aspnet.served.is_some() && !aspnet.outside);
        assert_eq!(aspnet.exact, Some(vec![15, 16]), "its own lines only: Serilog's took the rest");
        assert_eq!(pending.apps["shop"].len(), 1, "the other request's line waits for it");
    }

    #[test]
    fn serilogs_and_aspnets_logs_of_one_request_are_one_request() {
        let mut pending = Pending::default();
        let mut requests = Requests::default();
        let at = ZonedDateTime::now();
        let new: Vec<bool> =
            read(&mut pending).into_iter().map(|request| requests.merge("shop", request, at.clone())).collect();
        assert_eq!(new, [true, false]);
        let request = &requests.items[0];
        assert_eq!(
            (request.path.as_str(), request.ms),
            ("/api/orders?shop=1", Some(1100.0)),
            "Serilog's time, ASP.NET's query"
        );
        assert_eq!(request.content, "application/json; charset=utf-8");
        assert_eq!(request.exact.as_ref().map(Vec::len), Some(12));
    }

    fn console(path: &str, request_id: Option<&str>) -> Finished {
        let request_id = request_id.map(str::to_string);
        Finished {
            method: "GET".into(),
            path: path.into(),
            status: 200,
            ms: Some(3.1),
            request_id,
            ..Finished::default()
        }
    }

    fn event(path: &str, request_id: Option<&str>) -> Finished {
        let exact = Some(vec![40]);
        Finished {
            ms: Some(3.0473),
            source: Source::Events,
            exact,
            timed: Some(vec![1.0]),
            ..console(path, request_id)
        }
    }

    #[test]
    fn a_request_on_the_console_and_as_an_event_is_one_the_events_version() {
        let mut requests = Requests::default();
        let at = ZonedDateTime::now();
        let later = at.checked_add(SignedDuration::from_secs(2)).unwrap();
        assert!(requests.merge("web", console("/api/poll", None), at.clone()));
        assert!(requests.merge("web", console("/api/poll", None), at.clone()), "two on the console are two");
        assert!(!requests.merge("web", event("/api/poll", Some("0HN1:00000007")), later.clone()));
        assert!(!requests.merge("web", event("/api/poll", Some("0HN1:00000008")), later.clone()));
        assert!(requests.merge("web", event("/api/poll", Some("0HN1:00000009")), later.clone()), "a third is new");
        let sources: Vec<(u64, Source, Option<f64>)> =
            requests.items.iter().map(|request| (request.seq, request.source, request.ms)).collect();
        assert_eq!(sources, [1, 2, 3].map(|seq| (seq, Source::Events, Some(3.0473))), "each keeps its place and id");
        assert_eq!(requests.items[0].request_id.as_deref(), Some("0HN1:00000007"));
        let far = at.checked_add(SignedDuration::from_secs(60)).unwrap();
        assert!(requests.merge("web", console("/api/other", None), at.clone()));
        assert!(requests.merge("web", event("/api/other", None), far), "a minute apart they're two");
        assert!(requests.merge("admin", event("/api/other", None), at.clone()), "another app's");
    }

    #[test]
    fn a_console_line_with_its_request_id_is_matched_by_it() {
        let mut requests = Requests::default();
        let at = ZonedDateTime::now();
        let mut scoped = console("/api/poll?x=1", Some("0HN1:00000002"));
        (scoped.proto, scoped.logs) = ("HTTP/2".into(), Some((5, 9)));
        assert!(requests.merge("web", console("/api/poll?x=1", Some("0HN1:00000001")), at.clone()));
        assert!(requests.merge("web", scoped, at.clone()));
        assert!(!requests.merge("web", event("/api/poll", Some("0HN1:00000002")), at.clone()));
        let (first, second) = (&requests.items[0], &requests.items[1]);
        assert_eq!((first.source, second.source), (Source::Console, Source::Events), "by RequestId, not by path");
        assert_eq!((second.path.as_str(), second.proto.as_str()), ("/api/poll?x=1", "HTTP/2"), "filled in");
        assert_eq!((second.exact.clone(), second.logs), (Some(vec![40]), Some((5, 9))));
        assert!(!requests.merge("web", console("/api/poll?x=1", Some("0HN1:00000002")), at), "seen after it too");
        assert_eq!(requests.items.len(), 2);
    }
}
