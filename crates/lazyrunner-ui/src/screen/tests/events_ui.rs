//! The events screen (`V`) and an agent's `get_events`: the structured events the apps sent, narrowed by level, app,
//! property and request.

use lazyrunner_core::run::log_events::parse;
use lazyrunner_core::run::requests::{Finished, Source};
use serde_json::{Value, json};

use super::super::Overlay;
use super::super::mouse::Target;
use super::{Screen, agent, screen};

/// Orders places an order (R1) and asks Billing for a charge in the same trace; another request of Orders (R2); a job.
fn with_events(screen: &mut Screen) {
    let orders = [
        json!({ "@t": "2026-12-23T09:00:00.000Z", "@mt": "Placing order {OrderId}", "OrderId": 7, "RequestId": "R1", "@tr": "t1", "SourceContext": "Shop.Orders.OrderService" }),
        json!({ "@t": "2026-12-23T09:00:00.250Z", "@mt": "Order {OrderId} failed", "@l": "Error", "@x": "System.TimeoutException: Billing didn't answer\n   at Shop.Orders.Place() in Orders.cs:line 9", "OrderId": 7, "RequestId": "R1", "@tr": "t1", "Reason": "no answer" }),
        json!({ "@t": "2026-12-23T09:00:01.000Z", "@mt": "Listed orders", "RequestId": "R2", "@tr": "t2" }),
        json!({ "@t": "2026-12-23T09:00:02.000Z", "@mt": "Cleaning up", "@l": "Debug" }),
    ];
    let billing = [
        json!({ "@t": "2026-12-23T09:00:00.100Z", "@mt": "Charging {OrderId}", "@l": "Warning", "OrderId": 7, "RequestId": "B1", "@tr": "t1" }),
    ];
    let body = |events: &[Value]| events.iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
    screen.controller.logs.port = Some(1);
    for event in parse(&body(&orders), "orders", 100).into_iter().chain(parse(&body(&billing), "billing", 100)) {
        screen.controller.logs.events.add(event);
    }
    let request = Finished {
        method: "POST".into(),
        path: "/api/orders".into(),
        status: 500,
        ms: Some(260.0),
        request_id: Some("R1".into()),
        source: Source::Events,
        ..Finished::default()
    };
    screen.controller.requests.add("orders", request, jiff::ZonedDateTime::now());
}

/// The messages in the frame, from its top row down.
fn listed(frame: &str) -> Vec<&'static str> {
    let all = ["Placing order 7", "Charging 7", "Order 7 failed", "Listed orders", "Cleaning up"];
    let mut found: Vec<(usize, &str)> =
        all.into_iter().filter_map(|message| Some((frame.find(message)?, message))).collect();
    found.sort_unstable();
    found.into_iter().map(|(_, message)| message).collect()
}

#[tokio::test]
async fn without_the_receiver_v_says_how_to_turn_it_on_and_the_bar_has_no_events() {
    let mut screen = screen("events-off", json!({}));
    screen.press("V");
    assert!(screen.ui.overlay.is_none());
    let said = screen.controller.log.iter().any(|entry| entry.text.contains("\"logs\": \"lazyrunner\" in the profile"));
    assert!(said, "it says what turns them on");
    screen.press("H");
    assert!(!screen.render(200, 30).contains("V Events"));
    screen.controller.logs.port = Some(1);
    assert!(screen.render(200, 30).contains("V Events"), "in the bar once the profile asks for them");
    screen.press("V");
    assert!(screen.render(200, 30).contains("No events yet"));
}

#[tokio::test]
async fn the_events_show_newest_first_and_narrow_by_app_level_and_filter() {
    let mut screen = screen("events-narrow", json!({}));
    with_events(&mut screen);
    screen.ui.focus = screen.controller.apps.iter().position(|app| app.key == "orders").unwrap();
    screen.press("V");
    let frame = screen.render(200, 30);
    assert_eq!(listed(&frame), ["Cleaning up", "Listed orders", "Order 7 failed", "Placing order 7"], "{frame}");
    assert!(frame.contains("4 shown · 1 error · 0 warnings"), "the focused app's: {frame}");
    screen
        .controller
        .logs
        .events
        .add(parse(r#"{"@mt":"Just now","@t":"2026-12-23T09:00:09Z"}"#, "orders", 1).remove(0));
    assert!(screen.render(200, 30).contains("5 shown"), "one that comes while it's open shows");
    screen.press("a a");
    let frame = screen.render(200, 30);
    assert!(frame.contains("6 shown"), "round to every app: {frame}");
    screen.press("v v");
    let frame = screen.render(200, 30);
    assert_eq!(listed(&frame), ["Order 7 failed", "Charging 7"], "{frame}");
    assert!(frame.contains("[Warning and up]"), "{frame}");
    screen.press("v v / o r d e r i d = 7 Space c h a r g Enter");
    let frame = screen.render(200, 30);
    assert_eq!(listed(&frame), ["Charging 7"], "{frame}");
    assert!(frame.contains("[/orderid=7 charg]"), "{frame}");
    screen.press("Esc");
    assert!(screen.render(200, 30).contains("6 shown"), "Esc takes the filter off");
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none(), "and then closes the screen");
}

#[tokio::test]
async fn an_events_details_have_its_properties_and_one_picked_narrows_to_its_value() {
    let mut screen = screen("events-details", json!({}));
    with_events(&mut screen);
    screen.ui.focus = screen.controller.apps.iter().position(|app| app.key == "orders").unwrap();
    screen.press("V j j Enter");
    let frame = screen.render(200, 40);
    for part in ["Error · Orders", "Reason", "no answer", "System.TimeoutException", "Orders.cs:line 9"] {
        assert!(frame.contains(part), "{part}: {frame}");
    }
    let names: Vec<String> = {
        let event = screen.controller.logs.events.at(2).unwrap();
        event.properties.keys().cloned().collect()
    };
    let steps = names.iter().position(|name| name == "Reason").unwrap() + 1;
    screen.press(&vec!["]"; steps].join(" "));
    screen.press("Enter");
    let frame = screen.render(200, 40);
    assert!(frame.contains(r#"/Reason="no answer"]"#), "{frame}");
    assert!(frame.contains("1 shown"), "{frame}");
    screen.press("] [ Esc Esc Esc");
    assert!(screen.render(200, 40).contains("4 shown"), "Esc took back the property, the details and the filter");
    screen.press("j j");
    screen.press(&vec!["]"; steps].join(" "));
    screen.press("x");
    let frame = screen.render(200, 40);
    assert!(frame.contains(r#"/Reason!="no answer"]"#) && frame.contains("3 shown"), "{frame}");
    let narrow = screen.render(80, 30);
    assert!(narrow.contains("────"), "under the list on a narrow screen: {narrow}");
}

#[tokio::test]
async fn a_followed_request_shows_its_events_in_order_and_goes_to_h_and_back() {
    let mut screen = screen("events-follow", json!({}));
    with_events(&mut screen);
    screen.press("H Enter V");
    let frame = screen.render(200, 40);
    assert_eq!(listed(&frame), ["Placing order 7", "Charging 7", "Order 7 failed"], "with the app it called: {frame}");
    assert!(frame.contains("[request R1]") && frame.contains("+250 ms"), "{frame}");
    screen.press("r");
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Requests(view)) if view.details), "its request in H");
    assert!(screen.render(200, 40).contains("/api/orders"));
    screen.press("V f");
    let frame = screen.render(200, 40);
    assert!(frame.contains("5 shown"), "f again: every event: {frame}");
    screen.press("g f");
    let said = screen.controller.log.iter().any(|entry| entry.text.contains("wasn't logged in a request"));
    assert!(said, "the newest is a job's");
    screen.press("j f");
    let frame = screen.render(200, 40);
    assert!(frame.contains("[request R2]") && frame.contains("1 shown"), "{frame}");
}

#[tokio::test]
async fn an_agent_gets_the_events_narrowed_and_the_screen_follows() {
    let mut screen = screen("events-agent", json!({}));
    let empty = agent(&mut screen, "events", json!({}), None);
    assert!(empty["result"]["hint"].as_str().unwrap().contains("\"logs\": \"lazyrunner\""), "{empty}");
    with_events(&mut screen);
    let messages = |answer: &Value| -> Vec<String> {
        let events = answer["result"]["events"].as_array().unwrap_or_else(|| panic!("{answer}"));
        events.iter().map(|event| event["message"].as_str().unwrap().to_string()).collect()
    };
    let all = agent(&mut screen, "events", json!({}), None);
    assert_eq!((all["result"]["matching"].as_u64(), all["result"]["next"].as_u64()), (Some(5), Some(5)), "{all}");
    let failed = agent(&mut screen, "events", json!({ "app": "Orders", "level": "warning" }), None);
    assert_eq!(messages(&failed), ["Order 7 failed"]);
    let event = &failed["result"]["events"][0];
    assert_eq!((event["properties"]["OrderId"].as_u64(), event["trace"].as_str()), (Some(7), Some("t1")), "{event}");
    assert!(event["exception"].as_str().unwrap().starts_with("System.TimeoutException"));
    let filtered = agent(&mut screen, "events", json!({ "filter": "OrderId=7", "limit": 1 }), None);
    assert_eq!(messages(&filtered), ["Order 7 failed"], "the newest of them");
    assert_eq!(filtered["result"]["matching"], 3);
    assert!(filtered["result"]["note"].is_string(), "{filtered}");
    let id = screen.controller.requests.seq;
    for asked in
        [json!({ "request": id }), json!({ "request_id": "r1" }), json!({ "request_id": "R1", "app": "orders" })]
    {
        let request = agent(&mut screen, "events", asked, None);
        assert_eq!(messages(&request), ["Placing order 7", "Charging 7", "Order 7 failed"]);
    }
    assert!(messages(&agent(&mut screen, "events", json!({ "since": 5 }), None)).is_empty());
    assert_eq!(agent(&mut screen, "events", json!({ "minutes": 5 }), None)["result"]["matching"], 0, "they're old");
    assert_eq!(agent(&mut screen, "events", json!({ "level": "loud" }), None)["code"], "bad_args");
    assert_eq!(agent(&mut screen, "events", json!({ "request_id": "nope" }), None)["code"], "not_found");
}
#[tokio::test]
async fn details_with_little_room_start_at_the_top_and_keep_the_picked_property_in_sight() {
    let mut screen = screen("events-low", json!({}));
    with_events(&mut screen);
    screen.press("V j j Enter");
    let frame = screen.render(170, 16);
    assert!(frame.contains("Error · Orders") && frame.contains("more below · y copies it all"), "{frame}");
    let count = screen.controller.logs.events.at(2).unwrap().properties.len();
    let last = screen.controller.logs.events.at(2).unwrap().properties.keys().next_back().unwrap().clone();
    screen.press(&vec!["]"; count].join(" "));
    let frame = screen.render(170, 16);
    assert!(frame.contains(&last) && !frame.contains("Error · Orders"), "{last}: {frame}");
}

/// One more event of Orders, seconds after the last.
fn one_more(screen: &mut Screen, message: &str) {
    let line = json!({ "@t": "2026-12-23T09:00:09Z", "@mt": message, "Reason": "new" });
    screen.controller.logs.events.add(parse(&line.to_string(), "orders", 100).remove(0));
}

#[tokio::test]
async fn an_event_that_comes_takes_neither_the_details_nor_a_click() {
    let mut screen = screen("events-pinned", json!({}));
    with_events(&mut screen);
    screen.press("V Enter");
    assert!(screen.render(170, 40).contains("│ Cleaning up"));
    one_more(&mut screen, "Just now");
    let frame = screen.render(170, 40);
    assert!(frame.contains("Just now") && frame.contains("│ Cleaning up"), "the details stay: {frame}");
    screen.press("Esc g");
    let third = screen.spot(Target::Item(2));
    one_more(&mut screen, "Later still");
    screen.click_at(third.0, third.1);
    screen.press("Enter");
    let frame = screen.render(170, 40);
    assert!(frame.contains("│ Listed orders"), "the row as it was drawn: {frame}");
    screen.press("/ n o t h i n g Enter");
    assert!(screen.render(170, 40).contains("No event passes"));
}

#[tokio::test]
async fn details_of_an_event_no_longer_kept_close() {
    let mut screen = screen("events-gone", json!({}));
    with_events(&mut screen);
    screen.press("V G ]");
    assert!(screen.render(170, 40).contains("│ Placing order 7"));
    for _ in 0..5_000 {
        one_more(&mut screen, "Just now");
    }
    let frame = screen.render(170, 40);
    assert!(!frame.contains('│') && !frame.contains("another property"), "{frame}");
}

#[tokio::test]
async fn esc_takes_off_the_level_and_a_property_goes_before_an_open_quote() {
    let mut screen = screen("events-esc", json!({}));
    with_events(&mut screen);
    screen.press("V v v Esc");
    let frame = screen.render(200, 40);
    assert!(frame.contains("4 shown") && !frame.contains("and up"), "{frame}");
    screen.press("/ \" o r d e r Enter ]");
    assert!(screen.render(200, 40).contains("3 shown"));
    screen.press("Enter");
    let frame = screen.render(200, 40);
    assert!(frame.contains("1 shown") && frame.contains(r#"RequestId=R2 "order]"#), "{frame}");
    screen.press("Esc Esc j / Down");
    let picked = matches!(&screen.ui.overlay, Some(Overlay::Events(view)) if view.picked.is_some());
    assert!(picked, "an arrow while typing changes nothing");
}

#[tokio::test]
async fn a_followed_requests_times_count_from_its_first_event_whatever_shows() {
    let mut screen = screen("events-offsets", json!({}));
    with_events(&mut screen);
    screen.press("V j j f v v");
    let frame = screen.render(200, 40);
    assert_eq!(listed(&frame), ["Charging 7", "Order 7 failed"], "{frame}");
    assert!(frame.contains("+100 ms") && frame.contains("+250 ms"), "{frame}");
}

#[tokio::test]
async fn a_huge_property_doesnt_slow_the_screen() {
    let mut screen = screen("events-huge", json!({}));
    with_events(&mut screen);
    let long = "body ".repeat(600_000);
    let line =
        json!({ "@t": "2026-12-23T09:00:09Z", "@mt": "Huge", "Body": long, "Parts": { "All": long }, "@x": long });
    screen.controller.logs.events.add(parse(&line.to_string(), "orders", 100).remove(0));
    screen.press("V Enter");
    let frame = screen.render(200, 40);
    assert!(frame.contains("body body") && frame.contains(r#"{"All":"body"#), "{frame}");
    // The fastest of a few: a busy machine can hold any one of them up.
    let took = |_| {
        let at = std::time::Instant::now();
        screen.render(200, 40);
        at.elapsed()
    };
    let fastest = (0..5).map(took).min().unwrap();
    assert!(fastest < std::time::Duration::from_millis(150), "{fastest:?}");
}

#[tokio::test]
async fn an_agents_answer_keeps_the_newest_events_when_they_are_long_and_masks_secrets() {
    let mut screen = screen("events-long", json!({}));
    screen.controller.logs.port = Some(1);
    let stack = "at Shop.Orders.Place()\n".repeat(400);
    for n in 0..60 {
        let many: serde_json::Map<String, Value> =
            (0..200).map(|at| (format!("P{at:03}"), json!("v".repeat(80)))).collect();
        let mut line = json!({ "@t": format!("2026-12-23T09:00:{n:02}Z"), "@mt": format!("Failed {n}"), "@x": stack });
        line.as_object_mut().unwrap().extend(many);
        screen.controller.logs.events.add(parse(&line.to_string(), "orders", 100).remove(0));
    }
    let answer = agent(&mut screen, "events", json!({}), None);
    assert!(answer.to_string().chars().count() < 60_000);
    let events = answer["result"]["events"].as_array().unwrap();
    assert_eq!(events.last().unwrap()["message"], "Failed 59");
    assert!(answer["result"]["note"].is_string() && events[0]["properties"]["…"].as_str().unwrap().ends_with("more"));
    let secret = json!({
        "@t": "2026-12-23T10:00:00Z", "@mt": "Using {Connection}", "Connection": "Server=db;Password=hunter2",
        "Login": { "ApiKey": "hunter2", "User": "ann" }, "RefreshToken": "hunter2",
    });
    screen.controller.logs.events.add(parse(&secret.to_string(), "orders", 100).remove(0));
    let answer = agent(&mut screen, "events", json!({ "limit": 1 }), None);
    assert!(!answer.to_string().contains("hunter2"), "{answer}");
    assert_eq!(answer["result"]["events"][0]["properties"]["Login"]["User"], "ann");
    assert_eq!(agent(&mut screen, "events", json!({ "request": "3" }), None)["code"], "bad_args");
}

#[tokio::test]
async fn following_an_agent_opens_the_events_only_of_a_project_that_has_them() {
    let mut screen = screen("events-follow-agent", json!({ "followAgent": true }));
    agent(&mut screen, "events", json!({}), None);
    assert!(screen.ui.follow.on && !matches!(screen.ui.overlay, Some(Overlay::Events(_))));
    with_events(&mut screen);
    agent(&mut screen, "events", json!({ "level": "error" }), None);
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Events(view)) if view.narrowed.level.is_some()));
}
