//! A request read from its app's structured events: its details say so and list the events logged in it, and while
//! the profile receives events the agent tools say each request's source.

use lazyrunner_core::run::requests::{Finished, Source, summarize};
use serde_json::json;

use super::{agent, screen, with_requests};

#[tokio::test]
async fn a_request_from_events_says_so_and_get_request_has_its_lines_and_commands() {
    let mut screen = screen("event-requests", json!({}));
    with_requests(&mut screen);
    let now = screen.ui.now;
    let app = screen.controller.states.iter_mut().find(|state| state.key == "orders").expect("Orders");
    let first = app.output.total() + 1;
    app.output.push("[09:41:07 INF] Executed DbCommand (8ms) [Parameters=[], CommandType='Text']", now);
    app.output.push("  SELECT [o].[Id] FROM [Orders] AS [o]", now);
    app.output.push("[09:41:07 INF] Loaded 3 orders", now);
    let request = Finished {
        method: "GET".into(),
        path: "/api/orders".into(),
        status: 200,
        ms: Some(20.0),
        exact: Some(vec![first, first + 1, first + 2]),
        timed: Some(vec![9.0, 9.0, 15.0]),
        db: summarize(&[(8.0, "SELECT [o].[Id] FROM [Orders] AS [o]".into())]),
        request_id: Some("0HN1:00000001".into()),
        source: Source::Events,
        ..Finished::default()
    };
    screen.controller.requests.add("orders", request, jiff::ZonedDateTime::now());
    let id = screen.controller.requests.seq;
    let listed = agent(&mut screen, "requests", json!({ "limit": 1 }), None);
    assert!(listed["result"]["requests"][0]["source"].is_null(), "only while events come in: {listed}");
    screen.press("H Enter");
    let frame = screen.render(160, 40);
    assert!(frame.contains(" · from its events"), "{frame}");
    assert!(frame.contains("Log  3 lines · 0 errors · its own, by RequestId"), "{frame}");
    assert!(frame.contains("DB 1 commands · 8 ms"), "{frame}");
    screen.controller.logs.port = Some(1);
    let listed = agent(&mut screen, "requests", json!({}), None);
    let sources: Vec<&str> =
        listed["result"]["requests"].as_array().unwrap().iter().filter_map(|row| row["source"].as_str()).collect();
    assert_eq!(sources[0], "events", "{listed}");
    assert!(sources[1..].iter().all(|source| *source == "console"), "{listed}");
    let request = agent(&mut screen, "request", json!({ "id": id }), None);
    let log = &request["result"]["log"];
    assert_eq!((log["known"].as_bool(), log["count"].as_u64()), (Some(true), Some(3)), "{request}");
    assert!(log["text"].as_str().unwrap().ends_with("Loaded 3 orders"), "{request}");
    assert_eq!(request["result"]["database"]["commands"], 1, "{request}");
    assert_eq!(request["result"]["waterfall"]["spans"][0]["kind"], "db", "{request}");
}
