//! Calls as HTTP clients log them - each format from its own project's source - read by the bundled presets' patterns.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::*;
use crate::json::{field, list, text};
use crate::output::strip_ansi;
use crate::profile::preset::bundled;
use crate::profile::{App, ProfileDirs, import};
use crate::run::app::AppState;
use crate::run::calls::{Call, NO_ANSWER};
use crate::testing::TempDir;

/// An app of a language's type as its profile loads it, with fields of its own.
fn app(language: &str, own: &Value) -> App {
    let mut app = json!({ "key": "shop", "name": "Shop", "type": language, "cwd": ".", "run": "serve" });
    for (name, value) in own.as_object().unwrap() {
        app[name] = value.clone();
    }
    let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "detect": { "anyFile": ["shop.md"] },
                          "watch": ["."], "apps": [app] });
    let temp = TempDir::new("client-lines");
    let file = temp.join("shop.json");
    crate::config::write(&file, &profile).unwrap();
    let dirs = ProfileDirs { user: temp.join("profiles"), bundled: temp.join("bundled"), only: None };
    import(&file, &dirs).unwrap().apps.remove(0)
}

/// The calls an app of a language made, as its output says them; none of the lines is a request it served.
#[track_caller]
fn calls(language: &str, lines: &[&str]) -> Vec<Call> {
    let app = app(language, &json!({}));
    let mut state = AppState::new("shop");
    let now = Instant::now();
    for line in lines {
        assert!(state.receive(&app, line, now).is_none(), "a call isn't a request it served: {line}");
    }
    assert_eq!(state.output.total(), lines.len() as u64, "its own log stays in the column");
    state.outgoing.take()
}

const INVOICES: &str = "http://localhost:5001/invoices";

#[track_caller]
fn is_call(call: &Call, (method, url): (&str, &str), status: u16, ms: Option<f64>) {
    assert_eq!((call.from.as_str(), call.method.as_str(), call.url.as_str()), ("shop", method, url));
    assert_eq!((call.status, call.ms), (Some(status), ms), "{call:?}");
}

/// One line (or a start and an end) that says one call.
#[track_caller]
fn one(language: &str, lines: &[&str], said: (&str, &str), status: u16, ms: Option<f64>) {
    let made = calls(language, lines);
    assert_eq!(made.len(), 1, "{lines:?}: {made:?}");
    is_call(&made[0], said, status, ms);
}

#[test]
fn every_bundled_pattern_says_where_a_call_went_or_how_it_ended() {
    for preset in bundled() {
        let id = text(field(&preset, "id"));
        let patterns: Vec<String> = list(field(field(&preset, "calls"), "log")).into_iter().map(text).collect();
        assert!(!patterns.is_empty(), "{id}");
        assert_eq!(ClientLines::new(&patterns).patterns.len(), patterns.len(), "{id}");
    }
}

#[test]
fn httpx_and_urllib3_log_a_python_apps_calls() {
    let get = ("GET", INVOICES);
    one(
        "python",
        &[r#"INFO:httpx:HTTP Request: GET http://localhost:5001/invoices "HTTP/1.1 200 OK""#],
        get,
        200,
        None,
    );
    let dated = r#"2026-12-24 10:00:00,000 INFO httpx HTTP Request: POST http://localhost:5001/invoices?draft=1 "HTTP/2 503 Service Unavailable""#;
    one("python", &[dated], ("POST", "http://localhost:5001/invoices?draft=1"), 503, None);
    let urllib3 = r#"DEBUG:urllib3.connectionpool:http://localhost:5001 "GET /invoices HTTP/1.1" 200 12"#;
    one(
        "python",
        &["DEBUG:urllib3.connectionpool:Starting new HTTP connection (1): localhost:5001", urllib3],
        get,
        200,
        None,
    );
    let proxied =
        r#"DEBUG:urllib3.connectionpool:http://localhost:8888 "GET http://localhost:5001/invoices HTTP/1.1" 200 12"#;
    one("python", &[proxied], get, 200, None);
}

#[test]
fn what_a_python_app_served_is_no_call_even_with_a_referer() {
    let python = app("python", &json!({}));
    let mut state = AppState::new("shop");
    for line in [
        r#"INFO:     127.0.0.1:52144 - "GET /orders?page=2 HTTP/1.1" 200 OK"#,
        r#"127.0.0.1 - - [24/Dec/2026:10:00:00 +0100] "GET /orders HTTP/1.1" 200 12 "http://localhost:3000/" "curl/8.9""#,
    ] {
        assert!(state.receive(&python, line, Instant::now()).is_some(), "{line}");
    }
    assert!(state.outgoing.take().is_empty());
    assert!(!state.outgoing.logged);
}

#[test]
fn a_go_apps_slog_and_zap_fields_say_its_calls_in_any_order() {
    let get = ("GET", INVOICES);
    let time = "time=2026-12-24T10:00:00.000+01:00 level=INFO msg=called";
    one("go", &[&format!("{time} method=GET url={INVOICES} status=200 duration=12.5ms")], get, 200, Some(12.5));
    one(
        "go",
        &[&format!("{time} status=500 latency_ms=7 url=\"{INVOICES}?a=b\" method=GET")],
        ("GET", "http://localhost:5001/invoices?a=b"),
        500,
        Some(7.0),
    );
    let slog = format!(
        r#"{{"time":"2026-12-24T10:00:00Z","level":"INFO","msg":"called","method":"GET","url":"{INVOICES}","status":200,"duration":12500000}}"#
    );
    one("go", &[&slog], get, 200, Some(12.5));
    let zap = format!(
        "2026-12-24T10:00:00.000+0100\tINFO\tshop/main.go:41\tcalled\t{{\"method\": \"GET\", \"url\": \"{INVOICES}\", \"status\": 200, \"duration\": \"12.5ms\"}}"
    );
    one("go", &[&zap], get, 200, Some(12.5));
    let seconds = format!(
        r#"{{"level":"info","ts":1798102800.12,"msg":"called","method":"GET","url":"{INVOICES}","status":200,"duration":0.0125}}"#
    );
    one("go", &[&seconds], get, 200, None);
}

#[test]
fn a_go_apps_call_without_an_answer_failed_and_one_that_only_started_says_nothing() {
    let refused = format!(
        r#"level=ERROR msg="call failed" method=GET url={INVOICES} err="dial tcp [::1]:5001: connection refused""#
    );
    let made = calls("go", &[&refused]);
    assert_eq!((made.len(), made[0].status, made[0].ms, made[0].failed()), (1, None, None, true));
    let app = app("go", &json!({}));
    let mut state = AppState::new("shop");
    let now = Instant::now();
    for line in [
        format!("level=INFO msg=calling method=GET url={INVOICES}"),
        format!("level=INFO method=GET url={INVOICES} err=<nil>"),
    ] {
        state.receive(&app, &line, now);
    }
    state.outgoing.expire("shop", now + NO_ANSWER);
    assert!(state.outgoing.take().is_empty(), "nothing says how they ended");
}

#[test]
fn restys_debug_log_says_a_call_over_several_lines() {
    let lines = [
        "2026/12/24 10:00:00.000000 DEBUG RESTY ",
        "~~~ REQUEST ~~~",
        "GET  /invoices  HTTP/1.1",
        "HOST   : localhost:5001",
        "~~~ RESPONSE ~~~",
        "STATUS       : 200 OK",
        "PROTO        : HTTP/1.1",
    ];
    one("go", &lines, ("", "http://localhost:5001"), 200, None);
}

#[test]
fn a_rust_apps_tracing_fields_say_its_calls_not_the_request_it_was_serving() {
    let get = ("GET", INVOICES);
    let span =
        "2026-12-24T10:00:00.000000Z  INFO request{method=POST uri=/checkout version=HTTP/1.1}: shop::billing: called";
    one("rust", &[&format!("{span} method=GET url={INVOICES} status=200 elapsed=12.5ms")], get, 200, Some(12.5));
    let json = format!(
        r#"{{"timestamp":"2026-12-24T10:00:00Z","level":"INFO","fields":{{"message":"called","method":"GET","url":"{INVOICES}","status":200,"elapsed":"12.5ms"}},"target":"shop::billing","span":{{"method":"POST","uri":"/checkout","name":"request"}},"spans":[{{"method":"POST","uri":"/checkout","name":"request"}}]}}"#
    );
    one("rust", &[&json], get, 200, Some(12.5));
}

#[test]
fn reqwest_tracings_span_is_a_call_as_it_closes_and_a_servers_isnt() {
    let span = |kind: &str, end: &str| {
        format!(
            r#"2026-12-24T10:00:00.000000Z  INFO request{{method=POST uri=/checkout}}:HTTP request{{http.request.method=GET url.scheme=http server.address=localhost server.port=5001 user_agent.original= otel.kind="{kind}" otel.name="GET" {end}}}: reqwest_tracing::reqwest_otel_span_builder: close time.busy=1.20ms time.idle=11.3ms"#
        )
    };
    let get = ("GET", "http://localhost:5001");
    one("rust", &[&span("client", "http.response.status_code=200")], get, 200, None);
    one("rust", &[&span("client", r#"otel.status_code="ERROR" http.response.status_code=502"#)], get, 502, None);
    let refused = calls(
        "rust",
        &[&span("client", r#"otel.status_code="ERROR" error.message="error sending request" error.cause_chain="..""#)],
    );
    assert_eq!((refused.len(), refused[0].status), (1, None));
    assert!(calls("rust", &[&span("server", "http.response.status_code=200")]).is_empty());
    let json = r#"{"timestamp":"2026-12-24T10:00:00Z","level":"INFO","fields":{"message":"close","time.busy":"1.20ms","time.idle":"11.3ms"},"target":"reqwest_tracing","span":{"http.request.method":"GET","http.response.status_code":200,"otel.kind":"client","otel.name":"GET","server.address":"localhost","server.port":"5001","url.scheme":"http","name":"HTTP request"},"spans":[]}"#;
    one("rust", &[json], get, 200, None);
}

#[test]
fn ureq_logs_a_calls_start_and_its_response() {
    let lines = [
        "[2026-12-24T10:00:00Z DEBUG ureq::run] GET http://localhost:5001/******",
        "[2026-12-24T10:00:00Z DEBUG ureq::run] Response { status: 200, version: HTTP/1.1, headers: {} }",
    ];
    one("rust", &lines, ("GET", "http://localhost:5001/******"), 200, None);
}

/// Spring Boot's console line: the app's name and the correlation ids are there when they're configured.
fn spring(thread: &str, correlation: &str, logger: &str, says: &str) -> String {
    format!("2026-12-24T10:00:00.000+01:00 DEBUG 4120 --- [shop] [{thread:>15}] {correlation}{logger:<40} : {says}")
}

#[test]
fn rest_templates_two_lines_are_matched_by_their_thread() {
    let logger = "o.s.web.client.RestTemplate";
    let line = |thread: &str, says: &str| spring(thread, "", logger, says);
    let lines = [
        line("nio-8080-exec-1", "HTTP GET http://localhost:5001/invoices"),
        line("nio-8080-exec-2", "HTTP POST http://localhost:5002/stock"),
        line("nio-8080-exec-1", "Accept=[application/json]"),
        line("nio-8080-exec-1", "Response 200 OK"),
        line("nio-8080-exec-2", "Response 503 SERVICE_UNAVAILABLE"),
    ];
    let made = calls("java", &lines.each_ref().map(String::as_str));
    assert_eq!(made.len(), 2);
    is_call(&made[0], ("GET", INVOICES), 200, None);
    is_call(&made[1], ("POST", "http://localhost:5002/stock"), 503, None);
}

#[test]
fn rest_templates_lines_match_with_tracing_on_and_in_logbacks_own_layout() {
    let logger = "o.s.web.client.RestTemplate";
    let ids = |span: &str| format!("[803b448a0489f84084905d3093480352-{span}] ");
    let start = spring("nio-8080-exec-1", &ids("3425f23bb2432450"), logger, "HTTP GET http://localhost:5001/invoices");
    let end = spring("nio-8080-exec-1", &ids("11d2fa4d6b1c9a02"), logger, "Response 200 OK");
    one("java", &[&start, &end], ("GET", INVOICES), 200, None);
    let logback =
        |says: &str| format!("10:00:00.000 [main] DEBUG org.springframework.web.client.RestTemplate -- {says}");
    one(
        "java",
        &[&logback("HTTP GET http://localhost:5001/invoices"), &logback("Response 404 NOT_FOUND")],
        ("GET", INVOICES),
        404,
        None,
    );
}

#[test]
fn a_call_that_was_refused_isnt_given_the_next_ones_answer() {
    let line = |says: &str| spring("nio-8080-exec-1", "", "o.s.web.client.RestTemplate", says);
    let java = app("java", &json!({}));
    let mut state = AppState::new("shop");
    let now = Instant::now();
    for says in ["HTTP GET http://localhost:5002/stock", "HTTP GET http://localhost:5001/invoices", "Response 200 OK"] {
        state.receive(&java, &line(says), now);
    }
    let made = state.outgoing.take();
    assert_eq!(made.len(), 1);
    is_call(&made[0], ("GET", INVOICES), 200, None);
    state.outgoing.expire("shop", now + NO_ANSWER);
    let refused = state.outgoing.take();
    assert_eq!((refused.len(), refused[0].url.as_str(), refused[0].failed()), (1, "http://localhost:5002/stock", true));
    assert!(calls("java", &[&line("Response 200 OK")]).is_empty(), "an end whose start wasn't seen says nothing");
}

#[test]
fn web_clients_lines_match_by_the_id_it_gives_each_call() {
    let line = |says: &str| spring("ctor-http-nio-3", "", "o.s.w.r.f.client.ExchangeFunctions", says);
    let lines = [
        line("[3d5ff2b8] HTTP GET http://localhost:5001/invoices, headers={}"),
        line("[63d4a1f0] HTTP GET http://localhost:5002/stock"),
        line(
            "[63d4a1f0] [7f6ec3a1-1, L:/[0:0:0:0:0:0:0:1]:53212 - R:localhost/[0:0:0:0:0:0:0:1]:5002] Response 500 INTERNAL_SERVER_ERROR",
        ),
        line("[3d5ff2b8] [ba1a5bc1-1] Response 200 OK, headers={}"),
    ];
    let made = calls("java", &lines.each_ref().map(String::as_str));
    assert_eq!(made.len(), 2);
    is_call(&made[0], ("GET", "http://localhost:5002/stock"), 500, None);
    is_call(&made[1], ("GET", INVOICES), 200, None);
    let served =
        spring("ctor-http-nio-3", "", "o.s.w.s.adapter.HttpWebHandlerAdapter", "[b5e6a8b2-1] HTTP GET \"/orders\"");
    assert!(calls("java", &[&served]).is_empty(), "WebFlux's own line for a request it serves");
}

#[test]
fn the_jdks_client_logs_the_request_and_its_response() {
    let lines = [
        "Dec 24, 2026 10:00:00 AM jdk.internal.net.http.Http1Request headers",
        "INFO: REQUEST: http://localhost:5001/invoices GET",
        "Dec 24, 2026 10:00:00 AM jdk.internal.net.http.Exchange lambda$wrapForLog$11",
        "INFO: RESPONSE: (GET http://localhost:5001/invoices) 200 HTTP_1_1 Local port:  53212",
    ];
    one("java", &lines, ("GET", INVOICES), 200, None);
}

#[test]
fn okhttps_interceptor_says_its_time_and_a_redirect_doesnt_leave_a_call_open() {
    let start = "INFO: --> GET http://localhost:5001/invoices";
    let end = "INFO: <-- 200 OK http://localhost:5001/invoices (12ms, 34-byte body)";
    one("java", &[start, end], ("GET", INVOICES), 200, Some(12.0));
    one(
        "java",
        &["--> END GET", start, "<-- 404 Not Found http://localhost:5001/invoices (3ms)", "<-- END HTTP"],
        ("GET", INVOICES),
        404,
        Some(3.0),
    );
    let java = app("java", &json!({}));
    let mut state = AppState::new("shop");
    let now = Instant::now();
    state.receive(&java, start, now);
    state.receive(&java, "<-- 200 http://localhost:5001/invoices/all (12ms, unknown-length body)", now);
    state.receive(&java, "--> POST http://localhost:5002/stock (3-byte body)", now);
    state.receive(&java, "<-- HTTP FAILED: java.net.ConnectException: Failed to connect to localhost:5002. http://localhost:5002/stock (3ms)", now);
    state.outgoing.expire("shop", now + NO_ANSWER);
    let made = state.outgoing.take();
    assert_eq!(made.len(), 2, "{made:?}");
    is_call(&made[0], ("GET", "http://localhost:5001/invoices/all"), 200, Some(12.0));
    assert_eq!((made[1].url.as_str(), made[1].status, made[1].ms), ("http://localhost:5002/stock", None, None));
}

#[test]
fn feigns_lines_match_by_the_method_they_name() {
    let line = |says: &str| spring("nio-8080-exec-1", "", "com.example.shop.InvoiceClient", says);
    let lines = [
        line("[InvoiceClient#list] ---> GET http://localhost:5001/invoices HTTP/1.1"),
        line("[StockClient#reserve] ---> POST http://localhost:5002/stock HTTP/1.1"),
        line("[InvoiceClient#list] <--- HTTP/1.1 200 OK (34ms)"),
        line("[InvoiceClient#list] <--- END HTTP (12-byte body)"),
        line("[StockClient#reserve] <--- ERROR ConnectException: Connection refused (3ms)"),
    ];
    let made = calls("java", &lines.each_ref().map(String::as_str));
    assert_eq!(made.len(), 2, "{made:?}");
    is_call(&made[0], ("GET", INVOICES), 200, Some(34.0));
    assert_eq!((made[1].method.as_str(), made[1].status, made[1].ms), ("POST", None, None));
}

#[test]
fn quarkus_rest_client_logs_the_request_and_its_response() {
    let line = |says: &str| {
        format!(
            "2026-12-24 10:00:00,000 INFO  [org.jbo.res.rea.cli.log.DefaultClientLogger] (vert.x-eventloop-thread-1) {says}"
        )
    };
    let lines = [
        line("Request: GET http://localhost:5001/invoices Headers[Accept=application/json], Empty body"),
        line("Response: GET http://localhost:5001/invoices, Status[200 OK], Headers[content-length=2], Body:"),
        "[]".to_string(),
    ];
    one("java", &lines.each_ref().map(String::as_str), ("GET", INVOICES), 200, None);
}

#[test]
fn an_apps_own_patterns_win_over_its_presets_and_false_turns_them_off() {
    let httpx = r#"HTTP Request: GET http://localhost:5001/invoices "HTTP/1.1 200 OK""#;
    let now = Instant::now();
    let own = json!({ "calls": { "log": [r"^-> (?P<method>\w+) (?P<url>\S+) (?P<status>\d+) in (?P<s>\S+)$"] } });
    let python = app("python", &own);
    let turn_on = &python.command().unwrap().calls.turn_on;
    assert!(turn_on.iter().any(|(library, _)| library == "httpx"), "the preset's other half stays");
    let mut state = AppState::new("shop");
    state.receive(&python, httpx, now);
    state.receive(&python, "-> GET http://localhost:5001/invoices 200 in 0.25", now);
    let made = state.outgoing.take();
    assert_eq!(made.len(), 1);
    is_call(&made[0], ("GET", INVOICES), 200, Some(250.0));
    assert_eq!(made[0].at, now - Duration::from_millis(250), "it started that long before its line");
    for app in [app("python", &json!({ "calls": false })), app("command", &json!({}))] {
        let mut state = AppState::new("shop");
        state.receive(&app, httpx, now);
        assert!(state.outgoing.take().is_empty() && !state.outgoing.logged);
    }
}

#[test]
fn a_path_alone_or_a_status_thats_none_is_no_call() {
    let own = ClientLines::new(&[r"(?P<method>[A-Z]+) (?P<url>\S+) (?P<status>\d+)".to_string()]);
    assert_eq!(own.read("GET /invoices 200"), None);
    assert_eq!(own.read("GET http://localhost:5001/invoices 20000"), None);
    assert!(own.read("GET http://localhost:5001/invoices 200").is_some());
    assert!(ClientLines::new(&["(?P<method>[A-Z]+)".into(), "(".into()]).patterns.is_empty());
}

/// What 20,000 lines cost an app of each language; the bound is loose, as this is an unoptimized build on a busy
/// machine: it's for a pattern that backs up on a line.
#[test]
fn twenty_thousand_lines_are_read_in_a_moment() {
    const LINES: usize = 20_000;
    let long = format!("[{}] --- [a] RestTemplate method=GET", "[a] word of a long line ".repeat(40));
    let lines = [
        r#"INFO:httpx:HTTP Request: GET http://localhost:5001/invoices "HTTP/1.1 200 OK""#,
        "level=INFO msg=called method=GET url=http://localhost:5001/invoices status=200 duration=12ms",
        "INFO:shop:listing orders for customer 42, page 3 of 7",
        "INFO: RESPONSE: (GET http://localhost:5001/invoices) 200 HTTP_1_1 Local port:  53212",
        &long,
    ];
    for language in ["python", "go", "rust", "java"] {
        let patterns = ClientLines::new(&app(language, &json!({})).command().unwrap().calls.lines);
        let start = Instant::now();
        let read = (0..LINES).filter(|at| patterns.read(&strip_ansi(lines[at % lines.len()])).is_some()).count();
        let took = start.elapsed();
        println!("{language}: {read} calls in {LINES} lines, {took:?}");
        assert!(took < Duration::from_secs(40), "{language}: {took:?}");
    }
}
