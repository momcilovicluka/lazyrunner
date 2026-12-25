//! H and what follows it for a command app's requests, read from its access lines (#91): their unknown times shown as
//! such and left out of the averages, in the list, the endpoints, the heatmap, the Health tab and an agent's answers.

use lazyrunner_core::profile::{AppKind, Command, Ready};
use lazyrunner_core::run::app::Status;
use lazyrunner_core::run::{Event, Tag};
use serde_json::json;

use super::{Screen, agent, screen};

const WIDE: (u16, u16) = (160, 34);

/// The sample's first app as a service that prints uvicorn's lines, and its own with a time.
fn service(label: &str, requests: &[&str]) -> Screen {
    let mut screen = screen(label, json!({}));
    let command = Command {
        tests: None,
        run: vec!["serve".into()],
        cwd: String::new(),
        port: Some(8000),
        build: Vec::new(),
        install: Vec::new(),
        ready: Ready::Started,
        watch: Vec::new(),
        errors: Vec::new(),
        warnings: Vec::new(),
        frames: None,
        requests: requests.iter().map(|pattern| pattern.to_string()).collect(),
        calls: Default::default(),
        database: Default::default(),
        audit: None,
        preset: None,
        path: Vec::new(),
        tools: Vec::new(),
        compose: None,
        migrations: None,
        setup: Vec::new(),
        install_from: Vec::new(),
    };
    screen.controller.apps[0].kind = AppKind::Command(Box::new(command));
    screen.controller.states[0].status = Status::Running;
    screen
}

fn print(screen: &mut Screen, line: &str) {
    let (key, generation) = (screen.controller.apps[0].key.clone(), screen.controller.states[0].generation);
    screen.controller.handle(Event::Output { tag: Tag::App { key, generation }, line: line.into() });
}

const PATTERN: &str = r#""(?P<method>[A-Z]+) (?P<path>\S+) HTTP/1.1" (?P<status>\d{3})(?: .* in (?P<ms>\S+)$)?"#;

/// Four requests: two of `/orders` without a time, one of it that took 40 ms, and a failed one without a time.
fn served(label: &str) -> Screen {
    let mut screen = service(label, &[PATTERN]);
    for (path, rest) in [
        ("/orders", "200 OK"),
        ("/orders", "200 OK in 40ms"),
        ("/orders", "200 OK"),
        ("/pay", "500 Internal Server Error"),
    ] {
        print(&mut screen, &format!("INFO:     127.0.0.1:52144 - \"GET {path} HTTP/1.1\" {rest}"));
    }
    screen
}

fn row<'a>(frame: &'a str, of: &str) -> &'a str {
    frame.lines().find(|line| line.contains(of)).unwrap_or_else(|| panic!("no {of}: {frame}"))
}

#[tokio::test]
async fn a_request_without_a_time_says_so_and_is_no_fast_one() {
    let mut screen = served("access-requests");
    screen.press("H");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("4 shown · 1 error · avg 40 ms of the 1 with a time"), "{frame}");
    assert!(row(&frame, "/pay").contains("   500       -  /pay"), "{frame}");
    screen.press("s");
    let frame = screen.render(WIDE.0, WIDE.1);
    let first = frame.lines().position(|line| line.contains("40  /orders")).expect("the known one");
    let unknown = frame.lines().position(|line| line.contains("-  /pay")).expect("an unknown one");
    assert!(first < unknown, "slowest first, the unknown ones last: {frame}");
}

#[tokio::test]
async fn an_access_lines_details_say_what_it_cant_tell() {
    let mut screen = served("access-details");
    screen.press("H Enter");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("500 Internal Server Error · time not logged"), "{frame}");
    assert!(frame.contains("From its app's access line, which says no more"), "{frame}");
    assert!(!frame.contains("no body") && !frame.contains("Serilog"), "{frame}");
}

#[tokio::test]
async fn an_endpoints_times_are_of_its_timed_requests_and_dashes_without_any() {
    let mut screen = served("access-endpoints");
    screen.press("H Tab");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(row(&frame, "/orders").contains("     3      0      40      40      40"), "{frame}");
    assert!(row(&frame, "/pay").contains("     1      1       -       -       -"), "{frame}");
    screen.press("j Enter");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("times not known"), "{frame}");
    assert!(!frame.contains("Slowest") && frame.contains("Latest failing"), "{frame}");
}

#[tokio::test]
async fn the_heatmap_marks_a_cell_whose_times_arent_known() {
    let mut screen = service("access-heatmap", &[PATTERN]);
    print(&mut screen, "\"GET /orders HTTP/1.1\" 200 OK");
    // The newest column stays the request's own, however long this takes.
    let served = screen.controller.requests.items.back().unwrap().at.timestamp();
    screen.ui.heatmap.clock = Some((screen.ui.now, served));
    screen.press("H Tab Tab Tab");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("? not logged"), "{frame}");
    assert!(frame.contains("1 request · time not logged · 0 5xx"), "{frame}");
    screen.press("v v");
    assert!(!screen.render(WIDE.0, WIDE.1).contains("? not logged"), "a count is known");
}

#[tokio::test]
async fn endpoints_without_a_time_come_by_how_many_requests_they_had() {
    let mut screen = service("access-order", &[PATTERN]);
    for path in ["/once", "/twice", "/twice"] {
        print(&mut screen, &format!("\"GET {path} HTTP/1.1\" 200 OK"));
    }
    screen.press("H Tab");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.find("/twice") < frame.find("/once"), "{frame}");
}

#[tokio::test]
async fn the_stack_maps_box_says_the_requests_a_command_app_served() {
    let mut screen = served("access-stack");
    screen.press("K");
    let frame = screen.render(WIDE.0, 90);
    assert!(frame.contains("4 req/min · p95 40 ms · 1 5xx"), "{frame}");
}

#[tokio::test]
async fn an_agent_gets_null_for_a_time_that_isnt_known() {
    let mut screen = served("access-agent");
    let listed = agent(&mut screen, "requests", json!({ "sort": "slowest" }), None);
    let rows = listed["result"]["requests"].as_array().unwrap();
    assert_eq!((&rows[0]["ms"], &rows[1]["ms"]), (&json!(40.0), &json!(null)), "{listed}");
    let summed = agent(&mut screen, "requests", json!({ "endpoints": true }), None);
    let endpoints = summed["result"]["endpoints"].as_array().unwrap();
    assert_eq!((&endpoints[0]["count"], &endpoints[0]["avg_ms"]), (&json!(3), &json!(40.0)), "{summed}");
    assert_eq!((&endpoints[1]["errors"], &endpoints[1]["p95_ms"]), (&json!(1), &json!(null)), "{summed}");
    let one = agent(&mut screen, "request", json!({ "id": 4 }), None);
    let one = &one["result"];
    assert_eq!(
        (&one["log"]["known"], &one["endpoint_stats"]["slower_than_p95"]),
        (&json!(false), &json!(null)),
        "{one}"
    );
    assert!(one["log"]["why"].as_str().unwrap().contains("access line") && one["sent"].is_null(), "{one}");
}

#[tokio::test]
async fn an_app_that_logs_no_requests_says_why_on_its_health_card() {
    let mut screen = service("access-none", &[]);
    print(&mut screen, "\"GET /orders HTTP/1.1\" 200 OK");
    assert!(screen.controller.requests.items.is_empty());
    screen.press("K Tab Tab");
    let frame = screen.render(WIDE.0, 44);
    assert!(frame.contains("no requests (none in its profile)"), "{frame}");
}
