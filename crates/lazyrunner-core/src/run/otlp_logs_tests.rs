use serde_json::json;

use super::super::otlp::tests::{encode_varint, field};
use super::*;

/// 2026-12-25T08:00:00.5Z.
const AT: u64 = 1_798_185_600_500_000_000;

fn string(text: &str) -> Vec<u8> {
    field(1, 2, text.as_bytes())
}

fn pair(key: &str, value: &[u8]) -> Vec<u8> {
    [field(1, 2, key.as_bytes()), field(2, 2, value)].concat()
}

fn int(value: i64) -> Vec<u8> {
    field(3, 0, &encode_varint(value as u64))
}

/// A record of `severity` with `body`, `AT`.
fn sent(severity: u64, body: &str, attributes: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = [field(1, 1, &AT.to_le_bytes()), field(2, 0, &encode_varint(severity))].concat();
    out.extend(field(5, 2, &string(body)));
    attributes.iter().for_each(|(key, value)| out.extend(field(6, 2, &pair(key, value))));
    out
}

/// A request with these records of one logger.
fn request(logger: &str, records: &[Vec<u8>]) -> Vec<u8> {
    let mut scope_logs = field(1, 2, &field(1, 2, logger.as_bytes()));
    records.iter().for_each(|record| scope_logs.extend(field(2, 2, record)));
    field(1, 2, &field(2, 2, &scope_logs))
}

#[test]
fn a_dotnet_apps_record_is_the_event_a_seq_would_get_with_its_message_put_together() {
    let mut record = sent(
        9,
        "Placed {OrderId} for {Total:0.00}",
        &[("OrderId", int(7)), ("Total", field(4, 1, &2.5f64.to_le_bytes()))],
    );
    record.extend([field(9, 2, &[0xab; 16]), field(10, 2, &[0xcd; 8]), field(12, 2, b"OrderPlaced")].concat());
    let read = from_protobuf(&request("Shop.Orders", &[record]), "api");
    let [event] = read.as_slice() else { panic!("{read:?}") };
    assert_eq!(
        (event.app.as_str(), event.message.as_str(), event.level),
        ("api", "Placed 7 for 2.5", EventLevel::Information)
    );
    assert_eq!(event.template, "Placed {OrderId} for {Total:0.00}");
    assert_eq!(event.at.to_string(), "2026-12-25T08:00:00.5Z");
    assert_eq!(
        (event.trace.as_deref(), event.span.as_deref()),
        (Some("ab".repeat(16).as_str()), Some("cd".repeat(8).as_str()))
    );
    let properties = json!({ "OrderId": 7, "Total": 2.5, "SourceContext": "Shop.Orders", "EventName": "OrderPlaced" });
    assert_eq!(Value::Object(event.properties.clone()), properties);
}

#[test]
fn a_message_sent_whole_stays_as_it_is_and_its_template_is_kept_beside_it() {
    let format = ("{OriginalFormat}", string("Placed {OrderId}"));
    let read = from_protobuf(&request("", &[sent(9, "Placed 7", &[("OrderId", int(7)), format])]), "api");
    assert_eq!((read[0].message.as_str(), read[0].template.as_str()), ("Placed 7", "Placed {OrderId}"));
    assert_eq!(Value::Object(read[0].properties.clone()), json!({ "OrderId": 7 }), "no logger, no template");
    let braces = from_protobuf(&request("app", &[sent(9, r#"got {{"id": 1}}"#, &[("lineno", int(3))])]), "py");
    assert_eq!(braces[0].message, r#"got {{"id": 1}}"#, "not a template");
}

#[test]
fn levels_come_from_the_number_else_the_name() {
    let of = |number, name| level(number, name);
    let named: Vec<EventLevel> = [1, 5, 9, 13, 17, 21].map(|number| of(number, "")).to_vec();
    use EventLevel::{Debug, Error, Fatal, Information, Verbose, Warning};
    assert_eq!(named, [Verbose, Debug, Information, Warning, Error, Fatal]);
    assert_eq!((of(12, ""), of(16, ""), of(24, "")), (Information, Warning, Fatal));
    assert_eq!((of(0, "WARN"), of(0, ""), of(99, "ERROR")), (Warning, Information, Error));
}

#[test]
fn an_exception_says_its_type_and_message_once() {
    let some = |text: &str| Some(text.to_string());
    let dotnet = "System.InvalidOperationException: no stock\n   at Shop.Orders.Place()";
    assert_eq!(exception(some("System.InvalidOperationException"), some("no stock"), some(dotnet)), some(dotnet));
    let python = "Traceback (most recent call last):\n  File \"a.py\", line 3\nValueError: no stock";
    assert_eq!(exception(some("ValueError"), some("no stock"), some(python)), some(python));
    let bare = "    at place (orders.js:3:9)";
    assert_eq!(exception(some("Error"), some("no stock"), some(bare)), Some(format!("Error: no stock\n{bare}")));
    assert_eq!(exception(some("KeyError"), None, some(bare)), Some(format!("KeyError\n{bare}")));
    assert_eq!(exception(some("KeyError"), None, None), some("KeyError"));
    assert_eq!((exception(None, some("no stock"), None), exception(None, None, None)), (some("no stock"), None));
    let stack = [
        (EXCEPTION_TYPE, string("ValueError")),
        (EXCEPTION_MESSAGE, string("no stock")),
        (EXCEPTION_STACK, string(python)),
    ];
    let read = from_protobuf(&request("orders", &[sent(17, "failed", &stack)]), "py");
    assert_eq!(
        (read[0].exception.as_deref(), read[0].properties.len()),
        (Some(python), 1),
        "not among its properties too"
    );
}

#[test]
fn json_reads_the_same_as_protobuf_with_its_numbers_as_text() {
    let body = json!({ "resourceLogs": [{ "resource": {}, "scopeLogs": [{ "scope": { "name": "checkout" }, "logRecords": [
        { "timeUnixNano": AT.to_string(), "severityNumber": 13, "severityText": "WARN", "body": { "stringValue": "slow" },
          "attributes": [
              { "key": "ms", "value": { "intValue": "1200" } }, { "key": "ok", "value": { "boolValue": false } },
              { "key": "ids", "value": { "arrayValue": { "values": [{ "intValue": 1 }, { "stringValue": "b" }] } } },
              { "key": "cart", "value": { "kvlistValue": { "values": [{ "key": "items", "value": { "doubleValue": 1.5 } }] } } },
              { "key": "none", "value": {} },
          ],
          "traceId": "ABCD0000000000000000000000000001", "spanId": "0000000000000000" },
        { "observedTimeUnixNano": AT, "body": { "kvlistValue": { "values": [{ "key": "a", "value": { "intValue": 1 } }] } } },
    ] }] }] });
    let read = from_json(body.to_string().as_bytes(), "web");
    assert_eq!((read.len(), read[0].message.as_str(), read[0].level), (2, "slow", EventLevel::Warning));
    let properties = json!({ "ms": 1200, "ok": false, "ids": [1, "b"], "cart": { "items": 1.5 }, "none": null, "SourceContext": "checkout" });
    assert_eq!(Value::Object(read[0].properties.clone()), properties);
    assert_eq!((read[0].trace.as_deref(), read[0].span.as_deref()), (Some("abcd0000000000000000000000000001"), None));
    assert_eq!(
        (read[1].message.as_str(), read[1].at),
        (r#"{"a":1}"#, read[0].at),
        "when it was seen, as it has no time"
    );
    assert!(from_json(b"{", "web").is_empty() && from_json(b"[]", "web").is_empty());
}

#[test]
fn what_cant_be_read_is_left_out_and_no_request_is_too_deep_or_too_long() {
    let good = request("a", &[sent(9, "fine", &[])]);
    assert!((0..good.len()).all(|end| from_protobuf(&good[..end], "api").len() <= 1), "cut anywhere");
    let mut deep = string("bottom");
    (0..500).for_each(|_| deep = field(5, 2, &field(1, 2, &deep)));
    let read = from_protobuf(&request("a", &[sent(9, "deep", &[("value", deep)])]), "api");
    assert_eq!(read[0].message, "deep");
    let many = vec![sent(9, "again", &[]); MAX_EVENTS + 1];
    assert_eq!(from_protobuf(&request("a", &many), "api").len(), MAX_EVENTS);
}

#[test]
fn a_requests_end_comes_after_what_was_logged_in_it_though_its_logger_was_sent_first() {
    let at = |later: u64, body: &str| {
        let time = field(1, 1, &(AT + later).to_le_bytes());
        [time, field(5, 2, &string(body))].concat()
    };
    let hosting = request("Hosting", &[at(0, "starting"), at(900, "finished")]);
    let body = [hosting, request("Orders", &[at(300, "placed")])].concat();
    let said: Vec<String> = from_protobuf(&body, "api").into_iter().map(|event| event.message).collect();
    assert_eq!(said, ["starting", "placed", "finished"]);
}

#[test]
fn a_null_dotnet_leaves_out_is_written_as_the_console_has_it() {
    let sent = sent(9, "Finished {Path} - {Length}", &[("Path", string("/orders"))]);
    let read = from_protobuf(&request("", &[sent]), "api");
    assert_eq!((read[0].message.as_str(), read[0].properties["Length"].is_null()), ("Finished /orders - null", true));
}
