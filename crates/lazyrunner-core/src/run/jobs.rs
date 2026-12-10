//! Hangfire's background jobs (#120). Which .NET apps run Hangfire, and on which storage, is read from their projects
//! (a `Hangfire.*` package, in the app's project or one it references) and where their dashboard is from their code
//! (`UseHangfireDashboard` / `MapHangfireDashboard`, `/hangfire` when it names no path). On SQL Server storage the jobs
//! are read from Hangfire's own tables in the `HangFire` schema - read-only, through sqlcmd as every query lazyrunner
//! runs - from the database of the first connection string in secrets.json that has them: the recurring jobs (the
//! `recurring-jobs` set, each one's `recurring-job:<id>` hash and its last job's state), the jobs processing, failed
//! and scheduled (`Job` with its `State`), how many wait in each queue (`JobQueue`) and the servers with their
//! heartbeats (`Server`). Each part is written as JSON, hex-encoded on a line of its own, as an agent's query's rows
//! are, so nothing in a job's data can break them. lazyrunner never writes Hangfire's tables: a trigger or a requeue
//! goes through the app's own dashboard ([`super::jobs_dashboard`]).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::Value;

use crate::profile::{App, AppKind};

/// Hangfire's schema on SQL Server, as its install script names it.
pub const SCHEMA: &str = "HangFire";
const TABLES: [&str; 7] = ["Job", "State", "Set", "Hash", "Server", "JobQueue", "JobParameter"];
/// The set every recurring job's id is in (scored by its next run), and what its hash's key starts with.
const RECURRING_SET: &str = "recurring-jobs";
const RECURRING_PREFIX: &str = "recurring-job:";
/// The job parameter a recurring job's runs carry its id in.
const RECURRING_PARAMETER: &str = "RecurringJobId";
/// The states as Hangfire names them.
const PROCESSING: &str = "Processing";
const FAILED: &str = "Failed";
const SCHEDULED: &str = "Scheduled";
const SUCCEEDED: &str = "Succeeded";
/// Each list's rows at most.
pub const MOST_RECURRING: usize = 200;
pub const MOST_PROCESSING: usize = 100;
pub const MOST_FAILED: usize = 200;
pub const MOST_SCHEDULED: usize = 100;
pub const MOST_SERVERS: usize = 50;
/// A server whose heartbeat is older than this is dead: Hangfire's own default (`ServerWatchdog`).
pub const SERVER_TIMEOUT: Duration = Duration::from_secs(300);
/// An exception's message, in characters, at most.
const MESSAGE_CHARS: usize = 500;
/// How long a read may take, in seconds, and wait for a lock, in milliseconds.
pub const SECONDS: u32 = 15;
const LOCK_MS: u32 = 2000;
/// What starts the lines the batch writes: no Hangfire here, the server's time, a recurring job, a job, the queues, a
/// server, the counts, a failed job's state, and the end.
const NO_SCHEMA: char = 'X';
const NOW: char = 'T';
const RECURRING: char = 'R';
const JOB: char = 'J';
const QUEUES: char = 'Q';
const SERVER: char = 'S';
const COUNTS: char = 'C';
const FAILURE: char = 'F';
const END: char = 'E';
/// A timestamp past this is in milliseconds, below it in seconds (Hangfire's `JobHelper`).
const MILLISECOND_BOUNDARY: i64 = 253_402_300_799;
const MS_PER_SECOND: i64 = 1000;
/// The dashboard's path when the code names none.
pub const DASHBOARD_PATH: &str = "/hangfire";
/// The packages that make an app a Hangfire one, and the storages other than SQL Server it may use.
const HANGFIRE: &str = "Hangfire";
const SQL_SERVER_PACKAGE: &str = "Hangfire.SqlServer";
const OTHER_STORAGES: [&str; 12] = [
    "Hangfire.Redis",
    "Hangfire.Pro.Redis",
    "Hangfire.PostgreSql",
    "Hangfire.Mongo",
    "Hangfire.MySql",
    "Hangfire.InMemory",
    "Hangfire.MemoryStorage",
    "Hangfire.LiteDB",
    "Hangfire.Storage.SQLite",
    "Hangfire.SQLite",
    "Hangfire.Firebird",
    "Hangfire.AzureCosmosDB",
];
const QUARTZ: &str = "Quartz";
/// The folders the code is never looked through in, the source files read at most, and the biggest read.
const SKIPPED: [&str; 7] = ["bin", "obj", "node_modules", ".git", ".vs", "dist", "wwwroot"];
const MOST_SOURCES: usize = 2000;
const MOST_SOURCE_BYTES: u64 = 1_000_000;
const SOURCE_EXTENSION: &str = "cs";

fn pattern(regex: &str) -> Regex {
    Regex::new(regex).expect("a valid pattern")
}

static PACKAGE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"(?i)<PackageReference\s[^>]*?\b(?:Include|Update)\s*=\s*"([^"]+)""#));
static DASHBOARD: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"\b(?:Use|Map)HangfireDashboard\w*\s*(?:<[^>]*>\s*)?\(\s*(?:(?:pathMatch|pattern)\s*:\s*)?("([^"]*)")?"#)
});

/// What an app keeps its jobs in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Storage {
    SqlServer,
    /// Another of Hangfire's storages, by its package.
    Other(String),
    /// Quartz.NET rather than Hangfire.
    Quartz,
}

impl Storage {
    /// What the overlay says isn't read yet.
    pub fn unsupported(&self) -> Option<String> {
        match self {
            Self::SqlServer => None,
            Self::Other(package) => Some(format!("{package} storage")),
            Self::Quartz => Some("Quartz.NET".into()),
        }
    }
}

/// A .NET app that runs background jobs: its key, its storage, and its dashboard's path when it hosts one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hosted {
    pub key: String,
    pub storage: Storage,
    pub dashboard: Option<String>,
}

/// The packages a project references, its referenced projects' too.
fn packages(project: &Path) -> Vec<String> {
    let texts = super::build::projects(project).into_iter().filter_map(|file| std::fs::read_to_string(file).ok());
    texts.flat_map(|text| PACKAGE.captures_iter(&text).map(|found| found[1].to_string()).collect::<Vec<_>>()).collect()
}

/// Whether `name` is `package` or one of its family (`Hangfire.Redis.StackExchange` for `Hangfire.Redis`).
fn is_package(name: &str, package: &str) -> bool {
    name.eq_ignore_ascii_case(package)
        || name.get(..package.len() + 1).is_some_and(|start| start.eq_ignore_ascii_case(&format!("{package}.")))
}

/// The storage an app's packages say it keeps its jobs in: none without Hangfire or Quartz. SQL Server when it
/// references Hangfire's SQL Server package, or no other storage's (the `Hangfire` package brings it).
pub fn storage_of(packages: &[String]) -> Option<Storage> {
    let hangfire: Vec<&String> = packages.iter().filter(|name| is_package(name, HANGFIRE)).collect();
    if hangfire.is_empty() {
        return packages.iter().any(|name| is_package(name, QUARTZ)).then_some(Storage::Quartz);
    }
    if hangfire.iter().any(|name| name.eq_ignore_ascii_case(SQL_SERVER_PACKAGE)) {
        return Some(Storage::SqlServer);
    }
    let other = hangfire.iter().find(|name| OTHER_STORAGES.iter().any(|storage| is_package(name, storage)));
    Some(other.map_or(Storage::SqlServer, |name| Storage::Other((*name).clone())))
}

/// The dashboard's path in a source file: the path `UseHangfireDashboard` or `MapHangfireDashboard` names, `/hangfire`
/// when it names none; `None` without either.
pub fn dashboard_in(source: &str) -> Option<String> {
    let found = DASHBOARD.captures(source)?;
    let path = found.get(2).map_or(DASHBOARD_PATH, |path| path.as_str()).trim().trim_end_matches('/');
    Some(if path.is_empty() || path.starts_with('/') { path.to_string() } else { format!("/{path}") })
}

/// The dashboard's path in the code under `dir`.
fn dashboard_under(dir: &Path) -> Option<String> {
    let mut folders = vec![dir.to_path_buf()];
    let mut read = 0;
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        let mut files: Vec<PathBuf> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_lowercase();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && !SKIPPED.contains(&name.as_str()) => folders.push(path),
                Ok(kind) if kind.is_file() && path.extension().is_some_and(|ext| ext == SOURCE_EXTENSION) => {
                    files.push(path);
                }
                _ => {}
            }
        }
        for file in files {
            read += 1;
            if read > MOST_SOURCES {
                return None;
            }
            let small = std::fs::metadata(&file).is_ok_and(|meta| meta.len() <= MOST_SOURCE_BYTES);
            if let Some(path) =
                small.then(|| std::fs::read_to_string(&file).ok()).flatten().and_then(|text| dashboard_in(&text))
            {
                return Some(path);
            }
        }
    }
    None
}

/// The .NET apps that run background jobs, by their projects; each one's dashboard by its code.
pub fn detect(root: &Path, apps: &[App]) -> Vec<Hosted> {
    apps.iter()
        .filter_map(|app| {
            let AppKind::Dotnet { project, .. } = &app.kind else { return None };
            let project = root.join(project);
            let storage = storage_of(&packages(&project))?;
            let dashboard = (storage != Storage::Quartz).then(|| dashboard_under(project.parent()?)).flatten();
            Some(Hosted { key: app.key.clone(), storage, dashboard })
        })
        .collect()
}

/// A recurring job: its id, cron and time zone, its queue, how long until its next run and since its last (seconds,
/// as the server's clock had it at the read), its last job with that one's state and time, and why it can't be
/// scheduled when it can't.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recurring {
    pub id: String,
    pub cron: String,
    pub time_zone: Option<String>,
    pub queue: Option<String>,
    pub next_in: Option<i64>,
    pub last_ago: Option<i64>,
    pub last_job: Option<String>,
    pub last_state: Option<String>,
    pub last_ms: Option<u64>,
    pub error: Option<String>,
}

impl Recurring {
    /// Whether its last run went well.
    pub fn succeeded(&self) -> bool {
        self.last_state.as_deref() == Some(SUCCEEDED)
    }

    /// Whether its last run failed.
    pub fn failed(&self) -> bool {
        self.last_state.as_deref() == Some(FAILED)
    }

    /// Whether its last run is under way.
    pub fn running(&self) -> bool {
        self.last_state.as_deref() == Some(PROCESSING)
    }
}

/// The state a listed job is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Processing,
    Failed,
    Scheduled,
}

impl State {
    fn of(name: &str) -> Option<Self> {
        match name {
            PROCESSING => Some(Self::Processing),
            FAILED => Some(Self::Failed),
            SCHEDULED => Some(Self::Scheduled),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Processing => "processing",
            Self::Failed => "failed",
            Self::Scheduled => "scheduled",
        }
    }
}

/// A job processing, failed or scheduled: its id, what it runs (`Cleanup.Run`), the recurring job it's a run of,
/// seconds since it came into its state, a scheduled one's seconds until it's enqueued, a failed one's exception and
/// message, the server it runs on and why it's in its state.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub id: String,
    pub state: State,
    pub name: String,
    pub recurring: Option<String>,
    pub since: Option<i64>,
    pub due_in: Option<i64>,
    pub exception: Option<String>,
    pub message: Option<String>,
    pub server: Option<String>,
    pub reason: Option<String>,
}

/// A queue: the jobs waiting in it and those a worker fetched.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queue {
    pub name: String,
    pub enqueued: u64,
    pub fetched: u64,
}

/// A Hangfire server: its id, its workers and queues, and how long ago its last heartbeat was (seconds).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Server {
    pub id: String,
    pub workers: u32,
    pub queues: Vec<String>,
    pub heartbeat_ago: Option<i64>,
}

impl Server {
    /// Whether its heartbeat stopped: older than Hangfire's server timeout.
    pub fn dead(&self) -> bool {
        self.heartbeat_ago.is_some_and(|ago| ago > SERVER_TIMEOUT.as_secs() as i64)
    }
}

/// How many jobs are in each state, past the lists' caps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub processing: u64,
    pub failed: u64,
    pub scheduled: u64,
    pub enqueued: u64,
}

/// What a read found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub recurring: Vec<Recurring>,
    pub jobs: Vec<Job>,
    pub queues: Vec<Queue>,
    pub servers: Vec<Server>,
    pub counts: Counts,
}

impl Snapshot {
    /// The jobs in `state`, as listed: the newest first, a scheduled one's soonest first.
    pub fn in_state(&self, state: State) -> impl Iterator<Item = &Job> {
        self.jobs.iter().filter(move |job| job.state == state)
    }
}

/// A failed job's exception, from its Failed state: its type, message and details (the stack), and when it failed
/// (Unix milliseconds).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Failure {
    pub exception: String,
    pub message: String,
    pub details: String,
    pub failed_at: Option<i64>,
}

/// A failed state's data (its JSON) as a failure; `None` when it isn't one.
pub fn failure(data: &str) -> Option<Failure> {
    let value: Value = serde_json::from_str(data).ok()?;
    let exception = text(&value, "ExceptionType")?;
    Some(Failure {
        exception,
        message: text(&value, "ExceptionMessage").unwrap_or_default(),
        details: text(&value, "ExceptionDetails").unwrap_or_default(),
        failed_at: text(&value, "FailedAt").as_deref().and_then(epoch_ms),
    })
}

/// A time as Hangfire keeps it - Unix seconds or milliseconds, or ISO 8601 - in Unix milliseconds.
pub fn epoch_ms(text: &str) -> Option<i64> {
    let text = text.trim();
    if let Ok(number) = text.parse::<i64>() {
        return Some(if number > MILLISECOND_BOUNDARY { number } else { number * MS_PER_SECOND });
    }
    if let Ok(stamp) = text.parse::<jiff::Timestamp>() {
        return Some(stamp.as_millisecond());
    }
    let civil = text.parse::<jiff::civil::DateTime>().ok()?;
    jiff::tz::TimeZone::UTC.to_timestamp(civil).ok().map(|stamp| stamp.as_millisecond())
}

/// What a job's invocation data says it runs: `Cleanup.Run` of `{"Type": "Shop.Jobs.Cleanup, Shop", "Method": "Run"}`.
pub fn job_name(kind: Option<&str>, method: Option<&str>) -> String {
    let kind = kind.unwrap_or_default();
    let kind = kind.split([',', '[', '`']).next().unwrap_or_default();
    let short = kind.rsplit(['.', '+']).next().unwrap_or_default();
    match (short, method) {
        ("", Some(method)) => method.to_string(),
        ("", None) => "?".into(),
        (short, Some(method)) => format!("{short}.{method}"),
        (short, None) => short.to_string(),
    }
}

/// A value of a row as text (a number too); none when it's missing or empty.
fn text(row: &Value, key: &str) -> Option<String> {
    match &row[key] {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// A value of a row as a whole number (a numeric string too).
fn int(row: &Value, key: &str) -> Option<i64> {
    match &row[key] {
        Value::Number(number) => number.as_i64().or_else(|| number.as_f64().map(|float| float as i64)),
        Value::String(text) => text.trim().parse::<f64>().ok().map(|float| float as i64),
        _ => None,
    }
}

/// A job parameter's value as its JSON holds it: `"nightly"` is `nightly`.
fn unquoted(value: String) -> String {
    serde_json::from_str::<String>(&value).unwrap_or(value)
}

/// `[HangFire].[table]`.
fn table(name: &str) -> String {
    format!("[{SCHEMA}].[{name}]")
}

/// A JSON value from a column only when the column holds JSON (`JSON_VALUE` fails on anything else).
fn json_value(column: &str, path: &str) -> String {
    format!("IIF(ISJSON({column}) = 1, JSON_VALUE({column}, '$.{path}'), NULL)")
}

/// The SQL of a line: `kind`, then `json` (a query's one JSON value, `fallback` when it has none) as UTF-16 hex.
fn hexed(kind: char, json: &str, fallback: &str) -> String {
    format!("'{kind}' + CONVERT(varchar(max), CONVERT(varbinary(max), ISNULL(({json}), N'{fallback}')), 2)")
}

/// The batch's start: read-only, waiting a moment at most for a lock, reading what's being written as Hangfire's own
/// dashboard does; and `X` alone when the database has no Hangfire tables.
fn preamble() -> String {
    let missing: Vec<String> =
        TABLES.iter().map(|name| format!("OBJECT_ID(N'{}', N'U') IS NULL", table(name))).collect();
    format!(
        "SET NOCOUNT ON; SET LOCK_TIMEOUT {LOCK_MS}; SET TRANSACTION ISOLATION LEVEL READ UNCOMMITTED; \
         IF {} BEGIN SELECT '{NO_SCHEMA}'; RETURN; END; \
         SELECT '{NOW}' + CONVERT(varchar(30), DATEDIFF_BIG(MILLISECOND, '19700101', SYSUTCDATETIME())); ",
        missing.join(" OR ")
    )
}

/// The recurring jobs, the soonest first: each one's hash fields, its last job's state and its time when it succeeded.
fn recurring_sql() -> String {
    let fields = [
        ("Cron", "cron"),
        ("TimeZoneId", "tz"),
        ("Queue", "queue"),
        ("NextExecution", "nextAt"),
        ("LastExecution", "lastAt"),
        ("LastJobId", "lastJob"),
        ("Error", "error"),
    ];
    let fields: Vec<String> = fields
        .iter()
        .map(|(field, name)| format!("MAX(CASE WHEN h.[Field] = N'{field}' THEN h.[Value] END) AS {name}"))
        .collect();
    let json = format!(
        "SELECT r.id AS id, r.cron AS cron, r.tz AS tz, r.queue AS queue, r.nextAt AS nextAt, r.lastAt AS lastAt, \
         r.lastJob AS lastJob, LEFT(r.error, {MESSAGE_CHARS}) AS error, j.StateName AS lastState, {} AS lastMs \
         FOR JSON PATH, WITHOUT_ARRAY_WRAPPER",
        json_value("st.Data", "PerformanceDuration")
    );
    format!(
        "WITH s AS (SELECT TOP ({MOST_RECURRING}) [Value] AS id, [Score] AS score FROM {set} WHERE [Key] = \
         N'{RECURRING_SET}' ORDER BY [Score]), r AS (SELECT s.id, s.score, {fields} FROM s LEFT JOIN {hash} h ON \
         h.[Key] = N'{RECURRING_PREFIX}' + s.id GROUP BY s.id, s.score) SELECT {line} FROM r LEFT JOIN {job} j ON \
         j.Id = TRY_CONVERT(bigint, r.lastJob) LEFT JOIN {state} st ON st.Id = j.StateId AND st.JobId = j.Id \
         ORDER BY r.score; ",
        set = table("Set"),
        hash = table("Hash"),
        job = table("Job"),
        state = table("State"),
        fields = fields.join(", "),
        line = hexed(RECURRING, &json, "{}"),
    )
}

/// The jobs processing and failed, the newest first, and scheduled, the oldest first: each with its state's data.
fn jobs_sql() -> String {
    let take = |most: usize, state: &str, order: &str| {
        format!(
            "SELECT * FROM (SELECT TOP ({most}) Id, StateId, StateName, InvocationData FROM {} WHERE StateName = \
             N'{state}' ORDER BY Id {order}) AS {}",
            table("Job"),
            state.to_lowercase()
        )
    };
    let union = [
        take(MOST_PROCESSING, PROCESSING, "DESC"),
        take(MOST_FAILED, FAILED, "DESC"),
        take(MOST_SCHEDULED, SCHEDULED, "ASC"),
    ]
    .join(" UNION ALL ");
    let json = format!(
        "SELECT CONVERT(nvarchar(20), x.Id) AS id, x.StateName AS state, COALESCE({}, {}) AS type, COALESCE({}, {}) \
         AS method, DATEDIFF(SECOND, s.CreatedAt, SYSUTCDATETIME()) AS since, s.Reason AS reason, {} AS exception, \
         LEFT({}, {MESSAGE_CHARS}) AS message, {} AS enqueueAt, {} AS server, (SELECT TOP (1) p.[Value] FROM {} p \
         WHERE p.JobId = x.Id AND p.[Name] = N'{RECURRING_PARAMETER}') AS recurring FOR JSON PATH, \
         WITHOUT_ARRAY_WRAPPER",
        json_value("x.InvocationData", "Type"),
        json_value("x.InvocationData", "t"),
        json_value("x.InvocationData", "Method"),
        json_value("x.InvocationData", "m"),
        json_value("s.Data", "ExceptionType"),
        json_value("s.Data", "ExceptionMessage"),
        json_value("s.Data", "EnqueueAt"),
        json_value("s.Data", "ServerId"),
        table("JobParameter"),
    );
    format!(
        "SELECT {} FROM ({union}) x LEFT JOIN {} s ON s.Id = x.StateId AND s.JobId = x.Id ORDER BY x.Id DESC; ",
        hexed(JOB, &json, "{}"),
        table("State")
    )
}

/// The queues with their jobs waiting and fetched, the servers with their heartbeats, and the counts.
fn queues_servers_counts_sql() -> String {
    let queues = format!(
        "SELECT [Queue] AS name, SUM(IIF(FetchedAt IS NULL, 1, 0)) AS enqueued, SUM(IIF(FetchedAt IS NULL, 0, 1)) AS \
         fetched FROM {} GROUP BY [Queue] ORDER BY [Queue] FOR JSON PATH",
        table("JobQueue")
    );
    let server = "SELECT v.Id AS id, v.Data AS data, DATEDIFF(SECOND, v.LastHeartbeat, SYSUTCDATETIME()) AS \
                  heartbeat FOR JSON PATH, WITHOUT_ARRAY_WRAPPER";
    let count = |state: &str| format!("(SELECT COUNT_BIG(*) FROM {} WHERE StateName = N'{state}')", table("Job"));
    let counts = format!(
        "SELECT {} AS processing, {} AS failed, {} AS scheduled, (SELECT COUNT_BIG(*) FROM {} WHERE FetchedAt IS \
         NULL) AS enqueued FOR JSON PATH, WITHOUT_ARRAY_WRAPPER",
        count(PROCESSING),
        count(FAILED),
        count(SCHEDULED),
        table("JobQueue")
    );
    format!(
        "SELECT {}; SELECT TOP ({MOST_SERVERS}) {} FROM {} v ORDER BY v.Id; SELECT {}; ",
        hexed(QUEUES, &queues, "[]"),
        hexed(SERVER, server, "{}"),
        table("Server"),
        hexed(COUNTS, &counts, "{}")
    )
}

/// The batch that reads the jobs, read-only: the server's time, the recurring jobs, the jobs, the queues, the servers,
/// the counts and the end, each a line - or `X` alone without Hangfire's tables.
pub fn batch() -> String {
    format!("{}{}{}{}SELECT '{END}';", preamble(), recurring_sql(), jobs_sql(), queues_servers_counts_sql())
}

/// The batch that reads failed job `id`'s latest Failed state; `None` when `id` isn't a job's id.
pub fn failure_batch(id: &str) -> Option<String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let json = format!(
        "SELECT TOP (1) s.Data AS data FROM {} s WHERE s.JobId = {id} AND s.[Name] = N'{FAILED}' ORDER BY s.Id DESC \
         FOR JSON PATH, WITHOUT_ARRAY_WRAPPER",
        table("State")
    );
    Some(format!(
        "SET NOCOUNT ON; SET LOCK_TIMEOUT {LOCK_MS}; SET TRANSACTION ISOLATION LEVEL READ UNCOMMITTED; SELECT {}; \
         SELECT '{END}';",
        hexed(FAILURE, &json, "{}")
    ))
}

/// The JSON a line holds after its kind, when it's one of the batch's.
fn json_of(hex: &str) -> Option<Value> {
    if hex.is_empty() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    serde_json::from_str(&super::query::unhex(hex)?).ok()
}

/// The lines the batch wrote, each its kind and its JSON; whether it reached its end and found Hangfire's tables, and
/// the server's time.
fn lines_of(lines: &[String]) -> (Vec<(char, Value)>, bool, bool, Option<i64>) {
    let (mut found, mut ended, mut schema, mut now) = (Vec::new(), false, true, None);
    for line in lines.iter().map(|line| line.trim()) {
        let Some(kind) = line.chars().next() else { continue };
        let rest = &line[kind.len_utf8()..];
        match kind {
            NO_SCHEMA if rest.is_empty() => schema = false,
            END if rest.is_empty() => ended = true,
            NOW => now = rest.parse::<i64>().ok().or(now),
            _ => found.extend(json_of(rest).map(|json| (kind, json))),
        }
    }
    (found, ended, schema, now)
}

/// Seconds from `now` to a time Hangfire keeps (`at`), negative when it's past.
fn seconds_to(at: Option<String>, now: Option<i64>) -> Option<i64> {
    Some((epoch_ms(&at?)? - now?).div_euclid(MS_PER_SECOND))
}

fn recurring_row(row: &Value, now: Option<i64>) -> Recurring {
    Recurring {
        id: text(row, "id").unwrap_or_default(),
        cron: text(row, "cron").unwrap_or_default(),
        time_zone: text(row, "tz"),
        queue: text(row, "queue"),
        next_in: seconds_to(text(row, "nextAt"), now),
        last_ago: seconds_to(text(row, "lastAt"), now).map(|to| -to),
        last_job: text(row, "lastJob"),
        last_state: text(row, "lastState"),
        last_ms: int(row, "lastMs").and_then(|ms| u64::try_from(ms).ok()),
        error: text(row, "error"),
    }
}

fn job_row(row: &Value, now: Option<i64>) -> Option<Job> {
    let state = State::of(&text(row, "state")?)?;
    Some(Job {
        id: text(row, "id")?,
        state,
        name: job_name(text(row, "type").as_deref(), text(row, "method").as_deref()),
        recurring: text(row, "recurring").map(unquoted),
        since: int(row, "since"),
        due_in: (state == State::Scheduled).then(|| seconds_to(text(row, "enqueueAt"), now)).flatten(),
        exception: text(row, "exception"),
        message: text(row, "message"),
        server: text(row, "server"),
        reason: text(row, "reason"),
    })
}

/// A server's row: its `Data` (Hangfire's JSON, `WorkerCount` and `Queues`) read as it is, its case either way.
fn server_row(row: &Value) -> Server {
    let data: Value = text(row, "data").and_then(|data| serde_json::from_str(&data).ok()).unwrap_or_default();
    let field = |name: &str| {
        data.as_object()
            .and_then(|fields| fields.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value))
            .cloned()
            .unwrap_or_default()
    };
    let queues = field("Queues");
    let queues = queues.as_array().into_iter().flatten().filter_map(|queue| queue.as_str()).map(str::to_string);
    Server {
        id: text(row, "id").unwrap_or_default(),
        workers: field("WorkerCount").as_u64().and_then(|count| u32::try_from(count).ok()).unwrap_or_default(),
        queues: queues.collect(),
        heartbeat_ago: int(row, "heartbeat"),
    }
}

fn counted(row: &Value, key: &str) -> u64 {
    int(row, key).and_then(|count| u64::try_from(count).ok()).unwrap_or_default()
}

/// What the batch wrote: what it found, `None` when the database has no Hangfire tables; why not when it didn't
/// finish.
pub fn read(lines: &[String]) -> Result<Option<Snapshot>, String> {
    let (found, ended, schema, now) = lines_of(lines);
    if !schema {
        return Ok(None);
    }
    if !ended {
        return Err("the jobs' read didn't finish (sqlcmd said nothing more)".into());
    }
    let mut snapshot = Snapshot::default();
    for (kind, row) in found {
        match kind {
            RECURRING => snapshot.recurring.push(recurring_row(&row, now)),
            JOB => snapshot.jobs.extend(job_row(&row, now)),
            SERVER => snapshot.servers.push(server_row(&row)),
            QUEUES => {
                let queues = row.as_array().into_iter().flatten().map(|queue| Queue {
                    name: text(queue, "name").unwrap_or_default(),
                    enqueued: counted(queue, "enqueued"),
                    fetched: counted(queue, "fetched"),
                });
                snapshot.queues = queues.collect();
            }
            COUNTS => {
                snapshot.counts = Counts {
                    processing: counted(&row, "processing"),
                    failed: counted(&row, "failed"),
                    scheduled: counted(&row, "scheduled"),
                    enqueued: counted(&row, "enqueued"),
                };
            }
            _ => {}
        }
    }
    snapshot.jobs.sort_by_key(|job| job.state == State::Scheduled);
    Ok(Some(snapshot))
}

/// What the failure's batch wrote: the failure, or why not.
pub fn read_failure(lines: &[String]) -> Result<Failure, String> {
    let (found, ended, ..) = lines_of(lines);
    if !ended {
        return Err("the failure's read didn't finish (sqlcmd said nothing more)".into());
    }
    let data = found.iter().find(|(kind, _)| *kind == FAILURE).and_then(|(_, row)| text(row, "data"));
    data.as_deref().and_then(failure).ok_or_else(|| "it has no Failed state left - Hangfire expired it".to_string())
}

/// Where Hangfire's tables were found, and what was read there.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub server: String,
    pub database: String,
    pub snapshot: Snapshot,
}

/// The jobs as lazyrunner knows them: the apps that run them (`None` until looked for, a look under way), the last
/// read with where and when it came, a read under way, why the last one found nothing, failed jobs' exceptions read
/// for `Enter` (`None` while one's read), the failed jobs already seen (none before the first read) with how many
/// failed since the jobs were last looked at, and a trigger or requeue on its way to a dashboard and the last one's
/// answer.
#[derive(Debug, Default)]
pub struct Board {
    pub hosted: Option<Vec<Hosted>>,
    pub finding: bool,
    pub found: Option<Found>,
    pub read_at: Option<Instant>,
    pub asked_at: Option<Instant>,
    pub reading: bool,
    pub generation: u64,
    pub problem: Option<String>,
    pub failures: HashMap<String, Option<Result<Failure, String>>>,
    seen_failed: Option<HashSet<String>>,
    pub unseen_failures: usize,
    pub sending: Option<super::jobs_dashboard::Command>,
    pub sent: Option<(super::jobs_dashboard::Command, Result<(), String>)>,
}

impl Board {
    /// The apps that run background jobs.
    pub fn apps(&self) -> &[Hosted] {
        self.hosted.as_deref().unwrap_or_default()
    }

    /// Whether an app keeps its jobs on SQL Server, where they're read.
    pub fn reads(&self) -> bool {
        self.apps().iter().any(|hosted| hosted.storage == Storage::SqlServer)
    }

    /// The app whose dashboard takes a trigger or a requeue: the first on SQL Server that hosts one.
    pub fn dashboard_app(&self) -> Option<&Hosted> {
        self.apps().iter().find(|hosted| hosted.storage == Storage::SqlServer && hosted.dashboard.is_some())
    }

    /// What was read last.
    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.found.as_ref().map(|found| &found.snapshot)
    }

    /// Read `generation` ended at `now`; an older read's answer is dropped. The failed jobs not seen before - after
    /// the first read - count as new; how many.
    pub fn apply(&mut self, generation: u64, read: Result<Option<Found>, String>, now: Instant) -> usize {
        if generation != self.generation {
            return 0;
        }
        self.reading = false;
        match read {
            Ok(Some(found)) => {
                let failed: HashSet<String> =
                    found.snapshot.in_state(State::Failed).map(|job| job.id.clone()).collect();
                let new = self.seen_failed.as_ref().map_or(0, |seen| failed.difference(seen).count());
                self.unseen_failures += new;
                (self.seen_failed, self.found, self.read_at, self.problem) =
                    (Some(failed), Some(found), Some(now), None);
                new
            }
            Ok(None) => {
                let said = format!("no database in secrets.json has Hangfire's tables ({SCHEMA}.Job)");
                (self.found, self.problem) = (None, Some(said));
                0
            }
            Err(why) => {
                self.problem = Some(why);
                0
            }
        }
    }

    /// The jobs were looked at: the failures since are seen.
    pub fn seen(&mut self) {
        self.unseen_failures = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::query::tests::line;
    use crate::testing::{TempDir, write};

    fn lines(parts: &[(char, &str)]) -> Vec<String> {
        parts.iter().map(|(kind, json)| if json.is_empty() { kind.to_string() } else { line(*kind, json) }).collect()
    }

    #[test]
    fn hangfire_and_its_storage_are_found_in_the_project_and_its_references() {
        let temp = TempDir::new("jobs-detect");
        let api = temp.join("Shop.Api").join("Shop.Api.csproj");
        write(
            &api,
            r#"<Project Sdk="Microsoft.NET.Sdk.Web"><ItemGroup><PackageReference Include="Hangfire.AspNetCore" Version="1.8.14" /><ProjectReference Include="..\Shop.Jobs\Shop.Jobs.csproj" /></ItemGroup></Project>"#,
        );
        write(
            temp.join("Shop.Jobs").join("Shop.Jobs.csproj"),
            r#"<Project Sdk="Microsoft.NET.Sdk"><ItemGroup><PackageReference Include="Hangfire.SqlServer" Version="1.8.14" /></ItemGroup></Project>"#,
        );
        write(
            temp.join("Shop.Api").join("Program.cs"),
            "var app = builder.Build();\napp.UseHangfireDashboard(\"/jobs/\");\napp.Run();\n",
        );
        write(temp.join("Shop.Api").join("bin").join("Old.cs"), "app.UseHangfireDashboard(\"/stale\");");
        assert_eq!(storage_of(&packages(&api)), Some(Storage::SqlServer));
        assert_eq!(dashboard_under(&temp.join("Shop.Api")).as_deref(), Some("/jobs"), "bin is never read");
        let plain = temp.join("Plain").join("Plain.csproj");
        write(&plain, r#"<Project><ItemGroup><PackageReference Include="Serilog" /></ItemGroup></Project>"#);
        assert_eq!(storage_of(&packages(&plain)), None);
    }

    #[test]
    fn the_storage_is_sql_server_unless_another_ones_package_says_otherwise() {
        let of = |names: &[&str]| storage_of(&names.iter().map(|name| (*name).to_string()).collect::<Vec<_>>());
        assert_eq!(of(&["Hangfire"]), Some(Storage::SqlServer), "the package brings SQL Server's");
        assert_eq!(of(&["hangfire.core", "Hangfire.AspNetCore"]), Some(Storage::SqlServer));
        assert_eq!(
            of(&["Hangfire.Core", "Hangfire.Redis.StackExchange"]),
            Some(Storage::Other("Hangfire.Redis.StackExchange".into()))
        );
        assert_eq!(of(&["Hangfire.Core", "Hangfire.PostgreSql"]), Some(Storage::Other("Hangfire.PostgreSql".into())));
        assert_eq!(of(&["Hangfire.SqlServer", "Hangfire.InMemory"]), Some(Storage::SqlServer), "SQL Server named");
        assert_eq!(of(&["Quartz.Extensions.Hosting"]), Some(Storage::Quartz));
        assert_eq!(of(&["HangfireLike", "Serilog"]), None);
        assert_eq!(Storage::Quartz.unsupported().as_deref(), Some("Quartz.NET"));
    }

    #[test]
    fn the_dashboards_path_comes_from_the_code_and_defaults_to_hangfire() {
        let found = [
            ("app.UseHangfireDashboard();", Some("/hangfire")),
            ("app.UseHangfireDashboard(\"/admin/jobs\", new DashboardOptions());", Some("/admin/jobs")),
            ("app.UseHangfireDashboard(pathMatch: \"ops\");", Some("/ops")),
            ("endpoints.MapHangfireDashboard(\"/hf\");", Some("/hf")),
            ("app.MapHangfireDashboardWithAuthorizationPolicy(\"admins\");", Some("/admins")),
            ("app.MapHangfireDashboard(DashboardPath);", Some("/hangfire")),
            ("app.UseHangfireServer();", None),
            ("services.AddHangfire(x => x.UseSqlServerStorage(connection));", None),
        ];
        for (source, path) in found {
            assert_eq!(dashboard_in(source).as_deref(), path, "{source}");
        }
    }

    #[test]
    fn a_failed_states_data_reads_as_its_exception() {
        let data = r#"{"FailedAt":"1796904000000","ExceptionType":"System.InvalidOperationException","ExceptionMessage":"The cart is empty","ExceptionDetails":"System.InvalidOperationException: The cart is empty\r\n   at Shop.Jobs.Cleanup.Run() in C:\\src\\Shop\\Jobs\\Cleanup.cs:line 42","ServerId":"web:1234:abc"}"#;
        let failure = failure(data).unwrap();
        assert_eq!(failure.exception, "System.InvalidOperationException");
        assert_eq!(failure.message, "The cart is empty");
        assert!(failure.details.contains("Cleanup.cs:line 42"), "{}", failure.details);
        assert_eq!(failure.failed_at, Some(1_796_904_000_000));
        let iso = r#"{"FailedAt":"2026-12-10T12:00:00.0000000Z","ExceptionType":"System.Exception"}"#;
        assert_eq!(super::failure(iso).unwrap().failed_at, epoch_ms("2026-12-10T12:00:00Z"));
        assert_eq!(super::failure(r#"{"SucceededAt":"1765370400000"}"#), None, "not a failure");
        assert_eq!(super::failure("not json"), None);
    }

    #[test]
    fn hangfire_times_read_in_seconds_milliseconds_or_iso() {
        assert_eq!(epoch_ms("1796904000"), Some(1_796_904_000_000), "seconds below the boundary");
        assert_eq!(epoch_ms("1796904000123"), Some(1_796_904_000_123));
        assert_eq!(epoch_ms("2026-12-10T12:00:00.0000000Z"), Some(1_796_904_000_000));
        assert_eq!(epoch_ms("2026-12-10T12:00:00.0000000"), Some(1_796_904_000_000), "no kind: UTC");
        assert_eq!(epoch_ms("soon"), None);
    }

    #[test]
    fn a_server_is_dead_once_its_heartbeat_is_older_than_hangfires_timeout() {
        let server = |ago: Option<i64>| Server { heartbeat_ago: ago, ..Server::default() };
        assert!(!server(Some(10)).dead());
        assert!(!server(Some(300)).dead(), "at the timeout, not past it");
        assert!(server(Some(301)).dead());
        assert!(!server(None).dead(), "never heard from: not counted dead");
    }

    #[test]
    fn a_jobs_name_is_its_type_and_method_without_namespace_or_assembly() {
        assert_eq!(job_name(Some("Shop.Jobs.Cleanup, Shop"), Some("Run")), "Cleanup.Run");
        assert_eq!(job_name(Some("Shop.Jobs.Outer+Inner, Shop"), Some("Go")), "Inner.Go");
        assert_eq!(job_name(Some("Shop.Jobs.Mailer`1[[System.String]], Shop"), Some("Send")), "Mailer.Send");
        assert_eq!(job_name(None, Some("Run")), "Run");
        assert_eq!(job_name(None, None), "?");
    }

    #[test]
    fn the_batch_reads_every_part_and_the_rows_come_back_as_the_board_shows_them() {
        let batch = batch();
        for part in
            ["[HangFire].[Set]", "N'recurring-jobs'", "N'recurring-job:'", "[HangFire].[JobQueue]", "SELECT 'E';"]
        {
            assert!(batch.contains(part), "{part}");
        }
        for write in ["INSERT", "UPDATE", "DELETE", "MERGE", "EXEC", "DROP", "TRUNCATE"] {
            assert!(!batch.to_uppercase().contains(&format!(" {write} ")), "read-only: {write}");
        }
        let now = 1_796_904_000_000_i64;
        let rows = lines(&[
            (NOW, ""),
            (
                RECURRING,
                r#"{"id":"nightly-cleanup","cron":"0 2 * * *","tz":"UTC","queue":"default","nextAt":"1796944800000","lastAt":"2026-12-09T02:00:00.0000000Z","lastJob":"41","lastState":"Succeeded","lastMs":"1234"}"#,
            ),
            (
                JOB,
                r#"{"id":"42","state":"Failed","type":"Shop.Jobs.Cleanup, Shop","method":"Run","since":30,"exception":"System.InvalidOperationException","message":"The cart is empty","recurring":"\"nightly-cleanup\""}"#,
            ),
            (JOB, r#"{"id":"43","state":"Scheduled","t":"x","method":"Send","since":5,"enqueueAt":"1796904060000"}"#),
            (
                JOB,
                r#"{"id":"44","state":"Processing","type":"Shop.Jobs.Import, Shop","method":"Run","since":12,"server":"web:1"}"#,
            ),
            (QUEUES, r#"[{"name":"default","enqueued":3,"fetched":1},{"name":"emails","enqueued":0,"fetched":0}]"#),
            (
                SERVER,
                r#"{"id":"web:1234:abc","data":"{\"WorkerCount\":20,\"Queues\":[\"default\",\"emails\"],\"StartedAt\":\"1796900000000\"}","heartbeat":4}"#,
            ),
            (SERVER, r#"{"id":"old:99:def","data":"{\"workerCount\":5,\"queues\":[\"default\"]}","heartbeat":900}"#),
            (COUNTS, r#"{"processing":1,"failed":250,"scheduled":1,"enqueued":3}"#),
            (END, ""),
        ]);
        let mut rows = rows;
        rows[0] = format!("{NOW}{now}");
        rows.insert(1, "Changed database context to 'Shop'.".to_string());
        let snapshot = read(&rows).unwrap().unwrap();
        let nightly = &snapshot.recurring[0];
        assert_eq!((nightly.id.as_str(), nightly.cron.as_str()), ("nightly-cleanup", "0 2 * * *"));
        assert_eq!(nightly.next_in, Some(40_800), "from the server's clock");
        assert_eq!(nightly.last_ago, Some(122_400));
        assert_eq!((nightly.last_ms, nightly.succeeded()), (Some(1234), true));
        let failed: Vec<&Job> = snapshot.in_state(State::Failed).collect();
        assert_eq!(failed[0].name, "Cleanup.Run");
        assert_eq!(failed[0].recurring.as_deref(), Some("nightly-cleanup"), "the parameter's JSON unquoted");
        assert_eq!(failed[0].exception.as_deref(), Some("System.InvalidOperationException"));
        let scheduled = snapshot.in_state(State::Scheduled).next().unwrap();
        assert_eq!((scheduled.name.as_str(), scheduled.due_in), ("Send", Some(60)));
        assert_eq!(snapshot.jobs.last().map(|job| job.state), Some(State::Scheduled), "scheduled ones last");
        assert_eq!(snapshot.queues[0], Queue { name: "default".into(), enqueued: 3, fetched: 1 });
        assert_eq!(snapshot.servers[0].workers, 20);
        assert_eq!(snapshot.servers[1].queues, ["default"], "its data's case either way");
        assert!(!snapshot.servers[0].dead() && snapshot.servers[1].dead());
        assert_eq!(snapshot.counts.failed, 250);
    }

    #[test]
    fn a_database_without_hangfire_says_so_and_a_cut_read_is_an_error() {
        assert_eq!(read(&["X".to_string()]), Ok(None));
        let cut = lines(&[(NOW, ""), (RECURRING, r#"{"id":"a"}"#)]);
        assert!(read(&cut).unwrap_err().contains("didn't finish"));
    }

    #[test]
    fn a_failures_batch_takes_only_a_jobs_id_and_reads_its_failed_state() {
        assert!(failure_batch("42").unwrap().contains("s.JobId = 42 AND s.[Name] = N'Failed'"));
        assert_eq!(failure_batch("42; DROP TABLE x"), None);
        assert_eq!(failure_batch(""), None);
        let data = r#"{"ExceptionType":"System.TimeoutException","ExceptionMessage":"slow","ExceptionDetails":"at x"}"#;
        let found = lines(&[(FAILURE, &serde_json::json!({ "data": data }).to_string()), (END, "")]);
        assert_eq!(read_failure(&found).unwrap().exception, "System.TimeoutException");
        let gone = lines(&[(FAILURE, "{}"), (END, "")]);
        assert!(read_failure(&gone).unwrap_err().contains("expired"));
    }

    #[test]
    fn failures_after_the_first_read_count_as_new_until_seen() {
        let failed = |ids: &[&str]| Snapshot {
            jobs: ids
                .iter()
                .map(|id| Job {
                    id: (*id).to_string(),
                    state: State::Failed,
                    name: "Cleanup.Run".into(),
                    recurring: None,
                    since: None,
                    due_in: None,
                    exception: None,
                    message: None,
                    server: None,
                    reason: None,
                })
                .collect(),
            ..Snapshot::default()
        };
        let found = |ids: &[&str]| Ok(Some(Found { server: "s".into(), database: "d".into(), snapshot: failed(ids) }));
        let mut board = Board::default();
        let now = Instant::now();
        board.generation = 1;
        assert_eq!(board.apply(1, found(&["1"]), now), 0, "the first read's failures aren't news");
        board.generation = 2;
        assert_eq!(board.apply(1, found(&["1", "2", "3"]), now), 0, "an older read is dropped");
        assert_eq!(board.apply(2, found(&["1", "2", "3"]), now), 2);
        assert_eq!(board.unseen_failures, 2);
        board.seen();
        assert_eq!(board.unseen_failures, 0);
        board.generation = 3;
        board.apply(3, Ok(None), now);
        assert!(board.problem.as_deref().is_some_and(|problem| problem.contains("HangFire.Job")));
        assert!(board.found.is_none());
    }
}
