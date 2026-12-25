//! OpenTelemetry's logs (`/v1/logs`) as structured events: what any language's OTLP exporter posts, protobuf or JSON,
//! each record kept as an event a Seq would get - its time, level, message, exception, trace and attributes, the name
//! of the logger that wrote it as `SourceContext` - so the events screen, the columns and the requests read them alike.

use jiff::Timestamp;
use serde_json::{Map, Value};
use tokio::sync::mpsc::UnboundedSender;

use super::Event;
use super::ingest::{self, Answer, Posted};
use super::log_events::{EventLevel, LogEvent, render};
use super::otlp::{self, Field, fields, hex};
use super::seq::MAX_EVENTS;

/// Where an exporter posts its logs, after its app's own path.
pub const LOGS: &str = "/v1/logs";
const ACCEPTED_JSON: Answer = Answer { status: "200 OK", content: ingest::JSON, body: "{}" };
/// How deep a value inside a value is read.
const MAX_DEPTH: usize = 16;
/// The attributes with a message's template: .NET's, and Serilog's OpenTelemetry sink's.
const TEMPLATES: [&str; 2] = ["{OriginalFormat}", "message_template.text"];
const EXCEPTION_TYPE: &str = "exception.type";
const EXCEPTION_MESSAGE: &str = "exception.message";
const EXCEPTION_STACK: &str = "exception.stacktrace";
const SOURCE_CONTEXT: &str = "SourceContext";
const EVENT_NAME: &str = "EventName";

/// The answer to a request that posts logs, its events sent on; none for any other request.
pub fn received(posted: &Posted, events: &UnboundedSender<Event>) -> Option<Answer> {
    let app = posted.app(LOGS)?;
    let is_json = posted.is_json();
    let read = if is_json { from_json(&posted.body, app) } else { from_protobuf(&posted.body, app) };
    if !read.is_empty() {
        let _ = events.send(Event::OtlpLogs(read));
    }
    Some(if is_json { ACCEPTED_JSON } else { otlp::OK })
}

/// A log record as sent, in either form.
#[derive(Default)]
struct Record {
    at: u64,
    observed: u64,
    severity: u64,
    severity_text: String,
    body: Value,
    attributes: Map<String, Value>,
    trace: String,
    span: String,
    event: String,
}

impl Record {
    /// A null in a .NET message isn't sent: each name in `template` without a value was one.
    fn add_nulls(&mut self, template: &str) {
        let names = template.split('{').skip(1).filter_map(|rest| rest.split([',', ':', '}']).next());
        for name in names.filter(|name| !name.is_empty() && name.chars().all(char::is_alphanumeric)) {
            self.attributes.entry(name).or_insert(Value::Null);
        }
    }

    /// The event it is, written by the logger `logger`.
    fn event(mut self, app: &str, logger: &str) -> LogEvent {
        let mut take =
            |name: &str| self.attributes.remove(name).map(|value| text(&value)).filter(|text| !text.is_empty());
        let template = TEMPLATES.iter().filter_map(|name| take(name)).next();
        let exception = exception(take(EXCEPTION_TYPE), take(EXCEPTION_MESSAGE), take(EXCEPTION_STACK));
        for (name, value) in [(SOURCE_CONTEXT, logger), (EVENT_NAME, self.event.as_str())] {
            if !value.is_empty() && !self.attributes.contains_key(name) {
                self.attributes.insert(name.into(), value.into());
            }
        }
        let body = text(&self.body);
        // .NET sends the template alone unless it's told to send the message too.
        let is_whole = template.as_ref().is_some_and(|template| *template != body);
        let is_template = !is_whole && self.attributes.keys().any(|name| body.contains(&format!("{{{name}")));
        if is_template {
            self.add_nulls(&body);
        }
        let message = if is_template { render(&body, &self.attributes, &[]) } else { body.clone() };
        LogEvent {
            app: app.to_string(),
            at: time(self.at).or_else(|| time(self.observed)).unwrap_or_else(Timestamp::now),
            level: level(self.severity, &self.severity_text),
            template: template.unwrap_or(body),
            message,
            exception,
            trace: id(self.trace),
            span: id(self.span),
            properties: self.attributes,
        }
    }
}

/// As they were logged: an exporter groups what it sends by logger, so a request's end can come before what was logged
/// in it.
fn in_order(mut read: Vec<LogEvent>) -> Vec<LogEvent> {
    read.sort_by_key(|event| event.at);
    read
}

fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        other => super::log_events::shown(other),
    }
}

/// An id, unless it's empty or all zeros: no trace.
fn id(hex: String) -> Option<String> {
    hex.bytes().any(|byte| byte != b'0').then(|| hex.to_ascii_lowercase())
}

fn time(nanos: u64) -> Option<Timestamp> {
    (nanos > 0).then(|| Timestamp::from_nanosecond(i128::from(nanos)).ok()).flatten()
}

/// Its level by its number, four to a level, else by its name.
fn level(number: u64, name: &str) -> EventLevel {
    match number {
        1..=4 => EventLevel::Verbose,
        5..=8 => EventLevel::Debug,
        9..=12 => EventLevel::Information,
        13..=16 => EventLevel::Warning,
        17..=20 => EventLevel::Error,
        21..=24 => EventLevel::Fatal,
        _ => EventLevel::named(name),
    }
}

/// An exception as its app would print it: its stack trace, after its type and message when that doesn't say them.
fn exception(kind: Option<String>, message: Option<String>, stack: Option<String>) -> Option<String> {
    let message = message.unwrap_or_default();
    let named = match kind {
        Some(kind) if message.is_empty() => Some(kind),
        Some(kind) => Some(format!("{kind}: {message}")),
        None => Some(message.clone()).filter(|message| !message.is_empty()),
    };
    match (named, stack) {
        (Some(named), Some(stack))
            if !stack.contains(message.lines().next().unwrap_or_default()) || message.is_empty() =>
        {
            let said = stack.contains(named.as_str());
            Some(if said { stack } else { format!("{named}\n{stack}") })
        }
        (_, Some(stack)) => Some(stack),
        (named, None) => named,
    }
}

/// The records of a protobuf `ExportLogsServiceRequest` sent by app `app`, as events; what doesn't read is left out.
fn from_protobuf(body: &[u8], app: &str) -> Vec<LogEvent> {
    let mut read: Vec<LogEvent> = Vec::new();
    for scope_logs in messages(body, 1).flat_map(|resource_logs| messages(resource_logs, 2)) {
        let logger = messages(scope_logs, 1).flat_map(|scope| messages(scope, 1)).next().unwrap_or_default();
        let logger = String::from_utf8_lossy(logger);
        read.extend(
            messages(scope_logs, 2).map(|bytes| record(bytes).event(app, &logger)).take(MAX_EVENTS - read.len()),
        );
    }
    in_order(read)
}

/// The length-delimited fields `number` of a message.
fn messages(bytes: &[u8], number: u64) -> impl Iterator<Item = &[u8]> {
    fields(bytes).into_iter().filter_map(move |(own, field)| match field {
        Field::Bytes(inner) if own == number => Some(inner),
        _ => None,
    })
}

fn record(bytes: &[u8]) -> Record {
    let mut record = Record::default();
    let owned = |text: &[u8]| String::from_utf8_lossy(text).into_owned();
    for (number, field) in fields(bytes) {
        match (number, field) {
            (1, Field::Fixed64(nanos)) => record.at = nanos,
            (2, Field::Varint(number)) => record.severity = number,
            (3, Field::Bytes(name)) => record.severity_text = owned(name),
            (5, Field::Bytes(body)) => record.body = any_value(body, 0),
            (6, Field::Bytes(pair)) => record.attributes.extend(key_value(pair, 0)),
            (9, Field::Bytes(id)) => record.trace = hex(id),
            (10, Field::Bytes(id)) => record.span = hex(id),
            (11, Field::Fixed64(nanos)) => record.observed = nanos,
            (12, Field::Bytes(name)) => record.event = owned(name),
            _ => {}
        }
    }
    record
}

fn key_value(bytes: &[u8], depth: usize) -> Option<(String, Value)> {
    let key = messages(bytes, 1).next()?;
    let value = messages(bytes, 2).next().map_or(Value::Null, |value| any_value(value, depth));
    Some((String::from_utf8_lossy(key).into_owned(), value))
}

fn any_value(bytes: &[u8], depth: usize) -> Value {
    if depth > MAX_DEPTH {
        return Value::Null;
    }
    for (number, field) in fields(bytes) {
        return match (number, field) {
            (1, Field::Bytes(text)) => String::from_utf8_lossy(text).into(),
            (2, Field::Varint(flag)) => (flag != 0).into(),
            (3, Field::Varint(whole)) => (whole as i64).into(),
            (4, Field::Fixed64(bits)) => f64::from_bits(bits).into(),
            (5, Field::Bytes(array)) => messages(array, 1).map(|value| any_value(value, depth + 1)).collect(),
            (6, Field::Bytes(list)) => {
                Value::Object(messages(list, 1).filter_map(|pair| key_value(pair, depth + 1)).collect())
            }
            (7, Field::Bytes(raw)) => hex(raw).into(),
            _ => continue,
        };
    }
    Value::Null
}

/// As [`from_protobuf`], of OTLP's JSON form.
fn from_json(body: &[u8], app: &str) -> Vec<LogEvent> {
    let Ok(whole) = serde_json::from_slice::<Value>(body) else { return Vec::new() };
    let mut read: Vec<LogEvent> = Vec::new();
    for scope_logs in items(&whole, "resourceLogs").flat_map(|resource_logs| items(resource_logs, "scopeLogs")) {
        let logger = scope_logs["scope"]["name"].as_str().unwrap_or_default();
        let records = items(scope_logs, "logRecords").map(|record| json_record(record).event(app, logger));
        read.extend(records.take(MAX_EVENTS - read.len()));
    }
    in_order(read)
}

fn items<'a>(value: &'a Value, name: &str) -> impl Iterator<Item = &'a Value> {
    value[name].as_array().into_iter().flatten()
}

fn json_record(sent: &Value) -> Record {
    let owned = |name: &str| sent[name].as_str().unwrap_or_default().to_string();
    Record {
        at: whole(&sent["timeUnixNano"]).unwrap_or_default(),
        observed: whole(&sent["observedTimeUnixNano"]).unwrap_or_default(),
        severity: whole(&sent["severityNumber"]).unwrap_or_default(),
        severity_text: owned("severityText"),
        body: json_value(&sent["body"]),
        attributes: json_pairs(&sent["attributes"]),
        trace: owned("traceId"),
        span: owned("spanId"),
        event: owned("eventName"),
    }
}

/// A 64-bit whole number: JSON has them as text, some exporters as numbers.
fn whole<T: std::str::FromStr>(value: &Value) -> Option<T> {
    match value {
        Value::String(text) => text.parse().ok(),
        Value::Number(number) => number.to_string().parse().ok(),
        _ => None,
    }
}

fn json_pairs(pairs: &Value) -> Map<String, Value> {
    let pair = |pair: &Value| Some((pair["key"].as_str()?.to_string(), json_value(&pair["value"])));
    pairs.as_array().into_iter().flatten().filter_map(pair).collect()
}

/// An `AnyValue`; as deep as serde_json reads, which has its own limit.
fn json_value(sent: &Value) -> Value {
    let Some((kind, value)) = sent.as_object().and_then(|any| any.iter().next()) else { return Value::Null };
    match kind.as_str() {
        "intValue" => whole::<i64>(value).map_or(Value::Null, Value::from),
        "arrayValue" => items(value, "values").map(json_value).collect(),
        "kvlistValue" => Value::Object(json_pairs(&value["values"])),
        _ => value.clone(),
    }
}

#[cfg(test)]
#[path = "otlp_logs_tests.rs"]
mod tests;
