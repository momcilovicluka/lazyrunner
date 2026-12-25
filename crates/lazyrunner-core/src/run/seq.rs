//! lazyrunner as a Seq (`"logs": "lazyrunner"`): a small receiver of Seq's ingestion API on localhost. A .NET app
//! whose projects reference Serilog.Sinks.Seq starts with `Seq__ServerUrl` pointing at it - a path per app, so each
//! event says which app sent it - and `Seq__ApiKey` set, so an app that turns Serilog on only with both sends its
//! structured events here: to its column, and kept for what reads them later. An app whose own args or env set Seq
//! keeps its choice.
//!
//! Serilog.Sinks.Seq posts CLEF (`application/vnd.serilog.clef`) to `api/events/raw` after the server URL; Seq's own
//! documented endpoint is `ingest/clef`. Both are answered as Seq does: 201 and `{"MinimumLevelAccepted":null}`.

use tokio::sync::mpsc::UnboundedSender;

use super::Event;
use super::ingest::{self, Answer, Posted};

/// The variables a .NET app reads its Seq settings from, and the key lazyrunner gives it.
pub const SERVER_URL: &str = "Seq__ServerUrl";
pub const API_KEY: &str = "Seq__ApiKey";
pub const API_KEY_VALUE: &str = "lazyrunner";
/// Where events are posted, after the app's own path: the sink's endpoint, and Seq's documented one.
const RAW_PATH: &str = "/api/events/raw";
const CLEF_PATH: &str = "/ingest/clef";
/// A real Seq's port: never taken, so one can run beside lazyrunner.
const SEQ_PORT: u16 = 5341;
/// The events one request may hold.
pub(super) const MAX_EVENTS: usize = 5_000;
const ACCEPTED: &str = "201 Created";
const ACCEPTED_BODY: &str = r#"{"MinimumLevelAccepted":null}"#;
const NOT_FOUND: &str = "404 Not Found";

/// Listens on a free localhost port (never Seq's own) for the apps' structured logs, each app posting under
/// `/<app key>`: to Seq's ingestion API, or to OpenTelemetry's `/v1/logs`. Their events as events.
pub fn listen(events: UnboundedSender<Event>) -> Option<u16> {
    ingest::listen(Some(SEQ_PORT), move |posted| handle(posted, &events))
}

/// The answer to a request, its events sent on.
fn handle(posted: Posted, events: &UnboundedSender<Event>) -> Answer {
    if let Some(answer) = super::otlp_logs::received(&posted, events) {
        return answer;
    }
    let Some(app) = [RAW_PATH, CLEF_PATH].iter().find_map(|endpoint| posted.app(endpoint)) else {
        return Answer { status: NOT_FOUND, content: ingest::JSON, body: "" };
    };
    let received = super::log_events::parse(&String::from_utf8_lossy(&posted.body), app, MAX_EVENTS);
    if !received.is_empty() {
        let _ = events.send(Event::LogEvents(received));
    }
    Answer { status: ACCEPTED, content: ingest::JSON, body: ACCEPTED_BODY }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;

    use super::ingest::MAX_BODY;
    use super::*;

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
        stream.write_all(format!("POST /web{RAW_PATH} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap();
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
}
