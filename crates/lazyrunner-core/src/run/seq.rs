//! lazyrunner as a Seq (`"logs": "lazyrunner"`): a small receiver of Seq's ingestion API on localhost. A .NET app
//! whose projects reference Serilog.Sinks.Seq starts with `Seq__ServerUrl` pointing at it - a path per app, so each
//! event says which app sent it - and `Seq__ApiKey` set, so an app that turns Serilog on only with both sends its
//! structured events here: to its column, and kept for what reads them later. An app whose own args or env set Seq
//! keeps its choice.
//!
//! Serilog.Sinks.Seq posts CLEF (`application/vnd.serilog.clef`) to `api/events/raw` after the server URL; Seq's own
//! documented endpoint is `ingest/clef`. Both are answered as Seq does: 201 and `{"MinimumLevelAccepted":null}`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;

use super::Event;
use super::tools::ServerCommand;
use crate::profile::{App, AppKind};

/// The variables a .NET app reads its Seq settings from, and the key lazyrunner gives it.
pub const SERVER_URL: &str = "Seq__ServerUrl";
pub const API_KEY: &str = "Seq__ApiKey";
pub const API_KEY_VALUE: &str = "lazyrunner";
/// The package that says a .NET app can send to Seq.
pub const SINK_PACKAGE: &str = "Serilog.Sinks.Seq";
/// Where events are posted, after the app's own path: the sink's endpoint, and Seq's documented one.
const RAW_PATH: &str = "/api/events/raw";
const CLEF_PATH: &str = "/ingest/clef";
/// A real Seq's port: never taken, so one can run beside lazyrunner.
const SEQ_PORT: u16 = 5341;
const BIND_TRIES: usize = 3;
/// What one request may hold: its body, its events, a header line, its headers.
const MAX_BODY: usize = 10 * 1024 * 1024;
const MAX_EVENTS: usize = 5_000;
const MAX_HEADER_LINE: u64 = 8 * 1024;
const MAX_HEADERS: usize = 100;
/// Connections served at once, and how long one may wait for its next request.
const MAX_CONNECTIONS: usize = 32;
const IDLE: Duration = Duration::from_secs(120);
/// How long a refused connection's rest is read before it's closed, so the refusal reaches the client.
const DRAIN: Duration = Duration::from_secs(2);
const ACCEPTED: &str = "201 Created";
const ACCEPTED_BODY: &str = r#"{"MinimumLevelAccepted":null}"#;
const NOT_FOUND: &str = "404 Not Found";
const BAD_REQUEST: &str = "400 Bad Request";
const LENGTH_REQUIRED: &str = "411 Length Required";
const TOO_LARGE: &str = "413 Payload Too Large";
const POST: &str = "POST";
/// What starts a Seq setting's name in an app's args and env, any case.
const SEQ_PREFIXES: [&str; 2] = ["seq:", "seq__"];
/// What may start a command-line argument before its configuration key.
const ARG_MARKS: [char; 2] = ['-', '/'];

/// What removing an app's own Seq setting would bring.
const ONCE_REMOVED: &str = "once that's removed its structured logs reach lazyrunner and its requests come from them";

/// Whether, and why not, a .NET app's structured events come to lazyrunner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    /// It references the sink and leaves Seq to lazyrunner.
    Sends,
    /// Its own args or env set Seq (`said`, as written; `off`: to nothing): that wins.
    Own { said: String, off: bool },
    /// Neither its project nor those it references reference Serilog.Sinks.Seq.
    NoSink,
}

impl Reach {
    /// What it means for app `key`, in a line.
    pub fn said(&self, key: &str) -> String {
        match self {
            Self::Sends => format!("{key} sends its structured logs to lazyrunner"),
            Self::Own { said, off } => {
                let does = if *off { "keeps Seq off" } else { "sets Seq itself" };
                format!("{key} {does} ({said}); {ONCE_REMOVED}")
            }
            Self::NoSink => format!("{key}: no {SINK_PACKAGE} in its projects"),
        }
    }
}

/// How a .NET app's events reach lazyrunner, by its profile's args and env; `None` for any other app.
pub fn reach(root: &Path, app: &App) -> Option<Reach> {
    let AppKind::Dotnet { project, args, .. } = &app.kind else { return None };
    Some(reach_with(&root.join(project), args, &app.env))
}

/// As [`reach`], by what `command` starts the app with (the start sheet's overrides too).
pub fn reach_started(root: &Path, app: &App, command: &ServerCommand) -> Option<Reach> {
    let AppKind::Dotnet { project, .. } = &app.kind else { return None };
    let lossy = |text: &std::ffi::OsString| text.to_string_lossy().into_owned();
    let args: Vec<String> = command.spec.args.iter().map(lossy).collect();
    let env: Vec<(String, String)> = command.spec.env.iter().map(|(name, value)| (lossy(name), lossy(value))).collect();
    Some(reach_with(&root.join(project), &args, &env))
}

fn reach_with(project: &Path, args: &[String], env: &[(String, String)]) -> Reach {
    if !references_sink(project) {
        return Reach::NoSink;
    }
    match own_arg(args).or_else(|| own_env(env)) {
        Some((said, off)) => Reach::Own { said, off },
        None => Reach::Sends,
    }
}

/// Whether a project, or one it references, references Serilog.Sinks.Seq.
fn references_sink(project: &Path) -> bool {
    crate::run::build::projects(project).iter().any(|file| {
        std::fs::read_to_string(file).is_ok_and(|text| text.to_lowercase().contains(&SINK_PACKAGE.to_lowercase()))
    })
}

fn is_seq_key(name: &str) -> bool {
    let name = name.to_lowercase();
    SEQ_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

/// The first argument that sets a Seq key (`--Seq:ApiKey=`, `/Seq:ServerUrl http://...`), and whether to nothing.
fn own_arg(args: &[String]) -> Option<(String, bool)> {
    args.iter().enumerate().find_map(|(at, arg)| {
        let bare = arg.trim_start_matches(ARG_MARKS);
        let (name, value) = bare.split_once('=').map_or((bare, None), |(name, value)| (name, Some(value)));
        if !is_seq_key(name) {
            return None;
        }
        let value = value.map(str::to_string).or_else(|| args.get(at + 1).cloned()).unwrap_or_default();
        Some((arg.clone(), value.trim().is_empty()))
    })
}

/// The first variable that sets a Seq key (`Seq__ServerUrl`), as `name=value`, and whether to nothing.
fn own_env(env: &[(String, String)]) -> Option<(String, bool)> {
    let (name, value) = env.iter().find(|(name, _)| is_seq_key(name))?;
    Some((format!("{name}={value}"), value.trim().is_empty()))
}

/// Listens on a free localhost port (never Seq's own) for Seq's ingestion API, each app posting under `/<app key>`:
/// their events as events.
pub fn listen(events: UnboundedSender<Event>) -> Option<u16> {
    let listener = (0..BIND_TRIES)
        .filter_map(|_| TcpListener::bind(("127.0.0.1", 0)).ok())
        .find(|listener| listener.local_addr().is_ok_and(|address| address.port() != SEQ_PORT))?;
    let port = listener.local_addr().ok()?.port();
    let open = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if !stream.peer_addr().is_ok_and(|peer| peer.ip().is_loopback()) {
                continue;
            }
            if open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                open.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let (events, open) = (events.clone(), Arc::clone(&open));
            std::thread::spawn(move || {
                serve(stream, &events);
                open.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    Some(port)
}

/// A request as read: its method, its path without the query, and its body.
struct Posted {
    method: String,
    path: String,
    body: Vec<u8>,
}

/// One connection: request after request, each answered at once, its events sent on; closed after a refusal. Read and
/// written as it is, never cloned: on Windows a clone passes on to the programs lazyrunner starts, which hold it open
/// once it's closed here and reset it when they end - an app stopped, another's events lost.
fn serve(stream: TcpStream, events: &UnboundedSender<Event>) {
    let _ = stream.set_read_timeout(Some(IDLE));
    let mut writer = &stream;
    let mut reader = BufReader::new(&stream);
    loop {
        let answered = match read_request(&mut reader) {
            Ok(None) => return,
            Ok(Some(posted)) => handle(posted, events),
            Err(refusal) => {
                let _ = writer.write_all(answer(refusal, "").as_bytes());
                close_gently(writer, &mut reader);
                return;
            }
        };
        if writer.write_all(answered.as_bytes()).is_err() {
            return;
        }
    }
}

/// Closes a refused connection without resetting it: this side says it's done, and what the client still sends is read
/// and dropped (up to [`MAX_BODY`], for [`DRAIN`] at most) - closing on unread data resets the connection on Windows,
/// and the client can lose the refusal.
fn close_gently(writer: &TcpStream, reader: &mut BufReader<&TcpStream>) {
    let _ = writer.shutdown(std::net::Shutdown::Write);
    let _ = reader.get_ref().set_read_timeout(Some(DRAIN));
    let _ = std::io::copy(&mut reader.by_ref().take(MAX_BODY as u64), &mut std::io::sink());
}

/// The answer to a request, its events sent on.
fn handle(posted: Posted, events: &UnboundedSender<Event>) -> String {
    let app = [RAW_PATH, CLEF_PATH].iter().find_map(|endpoint| posted.path.strip_suffix(endpoint));
    let Some(app) = app.filter(|_| posted.method.eq_ignore_ascii_case(POST)) else {
        return answer(NOT_FOUND, "");
    };
    let body = String::from_utf8_lossy(&posted.body);
    let received = super::log_events::parse(&body, app.trim_matches('/'), MAX_EVENTS);
    if !received.is_empty() {
        let _ = events.send(Event::LogEvents(received));
    }
    answer(ACCEPTED, ACCEPTED_BODY)
}

fn answer(status: &str, body: &str) -> String {
    format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len())
}

/// A line of at most [`MAX_HEADER_LINE`] bytes; `None` at the end of the stream.
fn read_line(reader: &mut BufReader<&TcpStream>) -> Result<Option<String>, &'static str> {
    let mut line = String::new();
    match reader.by_ref().take(MAX_HEADER_LINE).read_line(&mut line) {
        Ok(0) | Err(_) => Ok(None),
        Ok(_) if !line.ends_with('\n') => Err(BAD_REQUEST),
        Ok(_) => Ok(Some(line)),
    }
}

/// The next request on a connection, its size held to the limits; `None` once it's closed.
fn read_request(reader: &mut BufReader<&TcpStream>) -> Result<Option<Posted>, &'static str> {
    let Some(first) = read_line(reader)? else { return Ok(None) };
    let mut words = first.split_whitespace();
    let method = words.next().unwrap_or_default().to_string();
    let path = words.next().unwrap_or_default().split('?').next().unwrap_or_default().to_string();
    let mut length = None;
    for _ in 0..=MAX_HEADERS {
        let Some(header) = read_line(reader)? else { return Ok(None) };
        if header.trim().is_empty() {
            let length = length.ok_or(LENGTH_REQUIRED)?;
            if length > MAX_BODY {
                return Err(TOO_LARGE);
            }
            let mut body = vec![0; length];
            return match reader.read_exact(&mut body) {
                Ok(()) => Ok(Some(Posted { method, path, body })),
                Err(_) => Ok(None),
            };
        }
        if let Some((name, value)) = header.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            length = Some(value.trim().parse::<usize>().map_err(|_| BAD_REQUEST)?);
        }
    }
    Err(BAD_REQUEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    const CLEF: &str = concat!(
        r#"{"@t":"2026-12-15T09:30:01Z","@mt":"Placed {OrderId}","OrderId":7}"#,
        "\n",
        r#"{"@t":"2026-12-15T09:30:02Z","@mt":"Slow","@l":"Warning"}"#,
        "\n",
    );

    fn post(port: u16, path: &str, content_type: &str, body: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Seq-ApiKey: {API_KEY_VALUE}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(body.as_bytes()).unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    async fn received(
        events: &mut tokio::sync::mpsc::UnboundedReceiver<Event>,
    ) -> Vec<super::super::log_events::LogEvent> {
        let Some(Event::LogEvents(events)) = events.recv().await else { panic!("its events") };
        events
    }

    #[tokio::test]
    async fn the_receiver_answers_as_seq_does_on_both_endpoints_and_passes_the_events_on_with_their_app() {
        let (events, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let port = listen(events).expect("a port");
        assert_ne!(port, SEQ_PORT);
        let answer = post(port, "/web/api/events/raw?apiKey=x", "application/vnd.serilog.clef; charset=utf-8", CLEF);
        assert!(answer.starts_with("HTTP/1.1 201 Created\r\n"), "{answer}");
        assert!(answer.ends_with(ACCEPTED_BODY), "{answer}");
        let web = received(&mut rx).await;
        assert_eq!((web.len(), web[0].app.as_str(), web[0].message.as_str()), (2, "web", "Placed 7"));
        let raw = r#"{"Events":[{"Timestamp":"2026-12-15T09:30:00Z","Level":"Error","MessageTemplate":"Down"}]}"#;
        assert!(post(port, "/admin/api/events/raw", "application/json", raw).starts_with("HTTP/1.1 201"));
        let admin = received(&mut rx).await;
        assert_eq!((admin[0].app.as_str(), admin[0].message.as_str()), ("admin", "Down"));
        assert!(post(port, "/billing/ingest/clef", "application/vnd.serilog.clef", CLEF).starts_with("HTTP/1.1 201"));
        assert_eq!(received(&mut rx).await[1].app, "billing");
    }

    #[tokio::test]
    async fn the_receiver_refuses_what_isnt_an_ingestion_post_and_what_is_too_big() {
        let (events, _rx) = tokio::sync::mpsc::unbounded_channel();
        let port = listen(events).expect("a port");
        assert!(post(port, "/web/api/events", "application/json", "{}").starts_with("HTTP/1.1 404"));
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let head = format!("POST /web{RAW_PATH} HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1);
        stream.write_all(head.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 413"), "{answer}");
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .write_all(format!("POST /web{RAW_PATH} HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n").as_bytes())
            .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 411"), "{answer}");
    }

    #[tokio::test]
    async fn a_program_started_meanwhile_doesnt_hold_an_apps_connection_open() {
        let (events, _rx) = tokio::sync::mpsc::unbounded_channel();
        let mut stream = TcpStream::connect(("127.0.0.1", listen(events).expect("a port"))).unwrap();
        let head = format!("POST /web{RAW_PATH} HTTP/1.1\r\nContent-Length: {}\r\n\r\n{CLEF}", CLEF.len());
        stream.write_all(head.as_bytes()).unwrap();
        let mut answered = [0; 12];
        stream.read_exact(&mut answered).unwrap();
        assert_eq!(&answered, b"HTTP/1.1 201");
        let mut other = crate::testing::long_running();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let closed = stream.read_to_end(&mut Vec::new());
        other.kill().unwrap();
        other.wait().unwrap();
        assert!(closed.is_ok(), "closed once lazyrunner closes it: {closed:?}");
    }

    fn dotnet(temp: &TempDir, package: &str, args: &[&str], env: &[(&str, &str)]) -> (std::path::PathBuf, App) {
        let root = temp.join("repo");
        let csproj = r#"<Project Sdk="Microsoft.NET.Sdk.Web"><ItemGroup><ProjectReference Include="..\Shared\Shared.csproj" /></ItemGroup></Project>"#;
        crate::testing::write(root.join("Web/Web.csproj"), csproj);
        let shared = format!(
            r#"<Project><ItemGroup><PackageReference Include="{package}" Version="8.0.0" /></ItemGroup></Project>"#
        );
        crate::testing::write(root.join("Shared/Shared.csproj"), &shared);
        let app = App {
            key: "web".into(),
            name: "Web".into(),
            icon: None,
            nerd_icon: None,
            kind: AppKind::Dotnet {
                project: crate::profile::native("Web/Web.csproj"),
                launch_profile: "Web".into(),
                swagger: None,
                args: args.iter().map(|arg| arg.to_string()).collect(),
            },
            tests: Vec::new(),
            migrations: None,
            env: env.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect(),
            depends_on: Vec::new(),
            health: crate::profile::Health::default(),
            restart_on_crash: false,
            log_file: None,
            enabled: true,
        };
        (root, app)
    }

    #[test]
    fn an_app_sends_when_a_project_it_builds_references_the_sink_and_its_own_seq_settings_win() {
        let temp = TempDir::new("seq-reach");
        let (root, app) = dotnet(&temp, SINK_PACKAGE, &[], &[]);
        assert_eq!(reach(&root, &app), Some(Reach::Sends));
        let (root, app) = dotnet(&temp, SINK_PACKAGE, &["--Seq:ApiKey="], &[]);
        let off = Reach::Own { said: "--Seq:ApiKey=".into(), off: true };
        assert_eq!(reach(&root, &app), Some(off.clone()));
        assert_eq!(
            off.said("web"),
            "web keeps Seq off (--Seq:ApiKey=); once that's removed its structured logs reach lazyrunner and its requests come from them"
        );
        let (root, app) = dotnet(&temp, SINK_PACKAGE, &["/seq:serverurl", "http://127.0.0.1:5341"], &[]);
        assert_eq!(reach(&root, &app), Some(Reach::Own { said: "/seq:serverurl".into(), off: false }));
        let (root, app) = dotnet(&temp, SINK_PACKAGE, &[], &[("SEQ__APIKEY", "")]);
        assert_eq!(reach(&root, &app), Some(Reach::Own { said: "SEQ__APIKEY=".into(), off: true }));
        let (root, app) = dotnet(&temp, "Serilog.Sinks.Console", &[], &[]);
        assert_eq!(reach(&root, &app), Some(Reach::NoSink));
        assert_eq!(Reach::NoSink.said("web"), "web: no Serilog.Sinks.Seq in its projects");
    }
}
