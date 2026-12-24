//! Access lines as the servers print them - each format from its own project's source - read by the bundled presets'
//! patterns.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::*;
use crate::json::{field, list, text};
use crate::output::strip_ansi;
use crate::profile::preset::bundled;
use crate::profile::{App, ProfileDirs, import};
use crate::run::app::AppState;
use crate::testing::TempDir;

/// A bundled preset's patterns.
fn preset(id: &str) -> AccessLines {
    let preset = bundled().into_iter().find(|preset| text(field(preset, "id")) == id).unwrap();
    let patterns: Vec<String> = list(field(&preset, "requests")).into_iter().map(text).collect();
    let lines = AccessLines::new(&patterns);
    assert_eq!(lines.patterns.len(), patterns.len(), "{id}: each has its groups");
    lines
}

fn own(pattern: &str) -> AccessLines {
    AccessLines::new(&[pattern.to_string()])
}

/// What a line says: method, path, status and time.
fn said(lines: &AccessLines, line: &str) -> Option<(String, String, u16, Option<f64>)> {
    lines.read(&strip_ansi(line)).map(|request| (request.method, request.path, request.status, request.ms))
}

#[track_caller]
fn reads(lines: &AccessLines, line: &str, (method, path, status): (&str, &str, u16), ms: Option<f64>) {
    let Some((had_method, had_path, had_status, had_ms)) = said(lines, line) else { panic!("not read: {line}") };
    assert_eq!((had_method.as_str(), had_path.as_str(), had_status), (method, path, status), "{line}");
    let near = match (had_ms, ms) {
        (Some(had), Some(ms)) => (had - ms).abs() < 1e-6,
        (had, ms) => had == ms,
    };
    assert!(near, "{line}: {had_ms:?}, not {ms:?}");
}

#[test]
fn python_servers_access_lines_are_requests_without_a_time() {
    let python = preset("python");
    let get = ("GET", "/orders?page=2", 200);
    for line in [
        r#"INFO:     127.0.0.1:52144 - "GET /orders?page=2 HTTP/1.1" 200 OK"#,
        "\u{1b}[32mINFO\u{1b}[0m:     127.0.0.1:52144 - \"\u{1b}[1mGET /orders?page=2 HTTP/1.1\u{1b}[0m\" \u{1b}[32m200 OK\u{1b}[0m",
        r#"127.0.0.1 - - [23/Dec/2026:10:00:00 +0100] "GET /orders?page=2 HTTP/1.1" 200 12 "-" "curl/8.9""#,
        r#"[23/Dec/2026 10:00:00] "GET /orders?page=2 HTTP/1.1" 200 1203"#,
        r#"127.0.0.1 - - [23/Dec/2026 10:00:00] "GET /orders?page=2 HTTP/1.1" 200 -"#,
        r#"INFO:werkzeug:127.0.0.1 - - [23/Dec/2026 10:00:00] "GET /orders?page=2 HTTP/1.1" 200 -"#,
    ] {
        reads(&python, line, get, None);
    }
    let failed = "127.0.0.1 - - [23/Dec/2026 10:00:00] \"\u{1b}[35m\u{1b}[1mPOST /orders HTTP/1.1\u{1b}[0m\" 500 -";
    reads(&python, failed, ("POST", "/orders", 500), None);
}

#[test]
fn a_python_apps_own_calls_and_other_lines_are_not_requests_it_served() {
    let python = preset("python");
    for line in [
        r#"DEBUG:urllib3.connectionpool:http://localhost:5000 "GET /billing HTTP/1.1" 200 2"#,
        r#"INFO:httpx:HTTP Request: GET http://localhost:5000/billing "HTTP/1.1 200 OK""#,
        r#"127.0.0.1 - - [23/Dec/2026 10:00:00] code 400, message Bad request version ('x')"#,
        "INFO:     Uvicorn running on http://127.0.0.1:8000 (Press CTRL+C to quit)",
        "",
    ] {
        assert_eq!(said(&python, line), None, "{line}");
    }
}

#[test]
fn gins_line_says_its_time_in_whatever_unit_go_picks() {
    let go = preset("go");
    let line = |took: &str| {
        format!(r#"[GIN] 2026/12/23 - 10:00:00 | 200 | {took:>12} |       127.0.0.1 | GET      "/orders/7?full=1""#)
    };
    for (took, ms) in [("12.345ms", 12.345), ("1.2s", 1200.0), ("350µs", 0.35), ("900ns", 0.0009), ("1m20s", 80_000.0)]
    {
        reads(&go, &line(took), ("GET", "/orders/7?full=1", 200), Some(ms));
    }
    let coloured = "[GIN] 2026/12/23 - 10:00:00 |\u{1b}[97;41m 500 \u{1b}[0m|\u{1b}[97;42m   1.05ms \u{1b}[0m|             ::1 |\u{1b}[97;46m POST    \u{1b}[0m \"/orders\"";
    reads(&go, coloured, ("POST", "/orders", 500), Some(1.05));
    assert_eq!(said(&go, "[GIN-debug] GET    /orders                   --> main.orders (3 handlers)"), None);
}

#[test]
fn slogs_fields_are_read_in_any_order_as_text_or_json() {
    let go = preset("go");
    let get = ("GET", "/orders", 200);
    let time = "time=2026-12-23T10:00:00.000+01:00 level=INFO msg=request";
    reads(&go, &format!("{time} method=GET path=/orders status=200 latency=12.345ms"), get, Some(12.345));
    reads(&go, &format!("{time} status=200 duration=1m2.5s path=/orders method=GET"), get, Some(62_500.0));
    reads(&go, &format!("{time} request.method=GET request.path=\"/orders\" response.status=200"), get, None);
    reads(&go, &format!("{time} method=GET path=/orders status=200 duration_ms=7"), get, Some(7.0));
    reads(&go, &format!("{time} method=GET path=/orders status=200 latency=7"), get, None);
    let json = r#"{"time":"2026-12-23T10:00:00Z","level":"INFO","msg":"request","#;
    reads(
        &go,
        &format!(r#"{json}"method":"GET","path":"/orders","status":200,"latency":12345678}}"#),
        get,
        Some(12.345678),
    );
    reads(&go, &format!(r#"{json}"status":200,"latency_ms":7.5,"path":"/orders","method":"GET"}}"#), get, Some(7.5));
    reads(&go, &format!(r#"{json}"method":"GET","path":"/orders","status":200,"took":"12.5ms"}}"#), get, Some(12.5));
    let small = format!(r#"{json}"method":"GET","path":"/orders","status":200,"latency":1500}}"#);
    reads(&go, &small, get, None);
    assert_eq!(said(&go, &format!("{time} method=GET path=/orders")), None, "one that only started");
    assert_eq!(said(&go, r#"{"level":"INFO","msg":"worker","status":"ok","path":"/tmp"}"#), None);
}

#[test]
fn tower_https_and_actixs_lines_are_requests_with_their_time() {
    let rust = preset("rust");
    let span = "2026-12-23T10:00:00.000000Z DEBUG request{method=GET uri=/orders version=HTTP/1.1}: tower_http::trace";
    let get = ("GET", "/orders", 200);
    reads(&rust, &format!("{span}::on_response: finished processing request latency=3 ms status=200"), get, Some(3.0));
    reads(
        &rust,
        &format!("{span}::on_response: finished processing request latency=350 μs status=200"),
        get,
        Some(0.35),
    );
    assert_eq!(said(&rust, &format!("{span}::on_request: started processing request")), None);
    let failure = "response failed classification=Status code: 500 Internal Server Error latency=3 ms";
    assert_eq!(said(&rust, &format!("{span}::on_failure: {failure}")), None, "its on_response says it already");
    let coloured = "\u{1b}[2m2026-12-23T10:00:00Z\u{1b}[0m \u{1b}[34mDEBUG\u{1b}[0m \u{1b}[1mrequest\u{1b}[0m\u{1b}[1m{\u{1b}[0m\u{1b}[3mmethod\u{1b}[0m\u{1b}[2m=\u{1b}[0mGET \u{1b}[3muri\u{1b}[0m\u{1b}[2m=\u{1b}[0m/orders\u{1b}[1m}\u{1b}[0m\u{1b}[2m:\u{1b}[0m finished processing request \u{1b}[3mlatency\u{1b}[0m\u{1b}[2m=\u{1b}[0m0 ms \u{1b}[3mstatus\u{1b}[0m\u{1b}[2m=\u{1b}[0m200";
    reads(&rust, coloured, get, Some(0.0));
    let json = r#"{"timestamp":"2026-12-23T10:00:00Z","level":"DEBUG","fields":{"message":"finished processing request","latency":"3 ms","status":200},"target":"tower_http::trace::on_response","span":{"method":"GET","uri":"/orders","version":"HTTP/1.1","name":"request"}}"#;
    reads(&rust, json, get, Some(3.0));
    reads(&rust, "INFO shop: served method=GET path=/orders status=200 elapsed=1.25s", get, Some(1250.0));
    let actix = r#"[2026-12-23T10:00:00Z INFO  actix_web::middleware::logger] 127.0.0.1 "GET /orders HTTP/1.1" 200 12 "-" "curl/8.9" 0.012500"#;
    reads(&rust, actix, get, Some(12.5));
}

#[test]
fn reactor_nettys_line_says_its_time_and_a_common_log_line_none() {
    let java = preset("java");
    let get = ("GET", "/orders", 200);
    let netty = r#"2026-12-23T10:00:00.000+01:00  INFO 4120 --- [ctor-http-nio-2] r.n.http.server.AccessLog                : 127.0.0.1 - - [23/Dec/2026:10:00:00 +0100] "GET /orders HTTP/1.1" 200 12 5"#;
    reads(&java, netty, get, Some(5.0));
    let common = r#"0:0:0:0:0:0:0:1 - - [23/Dec/2026:10:00:00 +0100] "GET /orders HTTP/1.1" 200 12"#;
    reads(&java, common, get, None);
    reads(&java, &format!("{common} 5230"), get, None);
}

#[test]
fn a_go_apps_own_calls_are_not_requests_it_served() {
    let go = preset("go");
    let call = "level=INFO msg=called method=GET url=https://billing.example/api status=200 duration=12ms";
    assert_eq!(said(&go, call), None);
    let json = r#"{"level":"INFO","msg":"called","method":"GET","url":"https://billing.example/api","status":200}"#;
    assert_eq!(said(&go, json), None);
}

#[test]
fn a_rust_apps_calls_to_other_hosts_are_not_requests_it_served_and_full_local_addresses_are() {
    let rust = preset("rust");
    let line =
        |uri: &str| format!("DEBUG request{{method=POST uri={uri} version=HTTP/2.0}}: done latency=3 ms status=200");
    let json = |uri: &str| format!(r#"{{"level":"INFO","method":"POST","uri":"{uri}","status":200}}"#);
    for uri in ["https://billing.example/api", "http://localhost.example/api", "http://10.0.0.7:5000/api"] {
        assert_eq!((said(&rust, &line(uri)), said(&rust, &json(uri))), (None, None), "{uri}");
    }
    for host in ["http://localhost:50051", "https://127.0.0.1:3000", "http://[::1]:3000", ""] {
        let uri = format!("{host}/shop.Orders/Add?dry=1");
        for line in [line(&uri), json(&uri)] {
            let (method, path, status, _) = said(&rust, &line).unwrap_or_else(|| panic!("{line}"));
            assert_eq!((method.as_str(), path.as_str(), status), ("POST", "/shop.Orders/Add?dry=1", 200));
        }
    }
}

#[test]
fn a_patterns_time_group_names_the_unit_of_a_number_alone_and_a_written_unit_wins() {
    for (group, ms) in [("ms", 250.0), ("s", 250_000.0), ("us", 0.25), ("ns", 0.000_25)] {
        let lines = own(&format!(r"(?P<method>[A-Z]+) (?P<path>\S+) (?P<status>\d+) (?P<{group}>.+)$"));
        reads(&lines, "GET /x 200 250", ("GET", "/x", 200), Some(ms));
        reads(&lines, "GET /x 200 1.5 ms", ("GET", "/x", 200), Some(1.5));
        reads(&lines, "GET /x 200 soon", ("GET", "/x", 200), None);
    }
}

#[test]
fn a_status_thats_no_status_and_a_pattern_without_its_groups_read_nothing() {
    let lines = own(r"(?P<method>\w+) (?P<path>\S+) (?P<status>\d+)");
    assert_eq!(said(&lines, "GET /x 20000"), None);
    assert_eq!(said(&lines, "get http://localhost:8000/x 404"), Some(("GET".into(), "/x".into(), 404, None)));
    assert!(own(r"(?P<method>\w+) (?P<path>\S+)").patterns.is_empty(), "no status: profile check says so");
}

/// An app of a language's type as its profile loads it, with fields of its own.
fn app(language: &str, own: &Value) -> App {
    let mut app = json!({ "key": "shop", "name": "Shop", "type": language, "cwd": ".", "run": "serve" });
    for (name, value) in own.as_object().unwrap() {
        app[name] = value.clone();
    }
    let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "detect": { "anyFile": ["shop.md"] },
                          "watch": ["."], "apps": [app] });
    let temp = TempDir::new("access-lines");
    let file = temp.join("shop.json");
    crate::config::write(&file, &profile).unwrap();
    let dirs = ProfileDirs { user: temp.join("profiles"), bundled: temp.join("bundled"), only: None };
    import(&file, &dirs).unwrap().apps.remove(0)
}

fn column(state: &AppState) -> Vec<String> {
    let lines: Vec<String> = state.output.newest_first(0).map(|line| line.text.clone()).collect();
    lines.into_iter().rev().collect()
}

const ORDERS: &str = "INFO:     127.0.0.1:52144 - \"\u{1b}[1mGET /orders HTTP/1.1\u{1b}[0m\" \u{1b}[32m200 OK\u{1b}[0m";

#[test]
fn an_access_line_goes_to_the_requests_and_the_log_file_not_the_column() {
    let python = app("python", &json!({}));
    assert!(python.traits().counts_requests);
    let mut state = AppState::new("shop");
    let now = Instant::now();
    let served: Vec<_> =
        ["INFO:     Started", ORDERS, "listing orders"].map(|line| state.receive(&python, line, now)).into();
    assert_eq!(column(&state), ["INFO:     Started", "listing orders"]);
    let request = served[1].as_ref().expect("its request");
    assert_eq!((request.path.as_str(), request.ms, request.source), ("/orders", None, Source::AccessLine));
    assert_eq!(request.ended, Some(now));
    assert!(served[0].is_none() && served[2].is_none());
    let temp = TempDir::new("access-log");
    state.open_log(temp.path()).unwrap();
    state.receive(&python, ORDERS, now);
    state.flush_log();
    assert_eq!(std::fs::read_to_string(temp.join("shop.log")).unwrap(), format!("{}\n", strip_ansi(ORDERS)));
}

#[test]
fn an_access_line_thats_an_error_too_is_counted_and_stays_in_the_column() {
    let go = app("go", &json!({}));
    let mut state = AppState::new("shop");
    let line = "level=ERROR msg=\"no stock\" method=POST path=/orders status=500 duration=12ms err=empty";
    let request = state.receive(&go, line, Instant::now()).expect("its request");
    assert_eq!((request.status, request.ms), (500, Some(12.0)));
    assert_eq!((column(&state), state.errors), (vec![line.to_string()], 1));
}

#[test]
fn an_app_without_the_field_or_with_none_shows_its_access_lines_as_before() {
    for app in [app("command", &json!({})), app("python", &json!({ "requests": [] }))] {
        assert!(!app.traits().counts_requests);
        let mut state = AppState::new("shop");
        assert!(state.receive(&app, ORDERS, Instant::now()).is_none());
        assert_eq!(column(&state), [strip_ansi(ORDERS)]);
    }
}

#[test]
fn an_apps_own_patterns_win_over_its_presets() {
    let own = json!({ "requests": [r"^<- (?P<method>\w+) (?P<path>\S+) (?P<status>\d+) in (?P<s>\S+)$"] });
    let python = app("python", &own);
    let mut state = AppState::new("shop");
    let now = Instant::now();
    assert!(state.receive(&python, ORDERS, now).is_none(), "the preset's no longer hold");
    let request = state.receive(&python, "<- PUT /cart 204 in 0.25", now).unwrap();
    assert_eq!((request.method.as_str(), request.status, request.ms), ("PUT", 204, Some(250.0)));
}

/// What 20,000 lines - a busy app's in a few seconds - cost an app of each language, most of them not requests.
/// The bound is loose (this is an unoptimized build on a busy machine): it's for a pattern that backs up on a line.
#[test]
fn twenty_thousand_lines_are_read_in_a_moment() {
    const LINES: usize = 20_000;
    let long = format!("level=INFO msg=\"{}\" method=GET", "a word of a long line ".repeat(40));
    let lines = [
        ORDERS,
        "level=INFO msg=request method=GET path=/orders status=200 latency=12.345ms",
        "INFO:shop:listing orders for customer 42, page 3 of 7",
        "[GIN] 2026/12/23 - 10:00:00 | 200 | 12.345ms | 127.0.0.1 | GET \"/orders\"",
        &long,
    ];
    for language in ["python", "go", "rust", "java"] {
        let patterns = preset(language);
        let start = Instant::now();
        let requests =
            (0..LINES).filter(|index| patterns.read(&strip_ansi(lines[index % lines.len()])).is_some()).count();
        let took = start.elapsed();
        println!("{language}: {requests} requests in {LINES} lines, {took:?}");
        assert!(took < Duration::from_secs(20), "{language}: {took:?}");
    }
}
