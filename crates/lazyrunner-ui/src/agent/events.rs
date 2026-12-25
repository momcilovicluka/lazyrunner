//! `get_events`: the structured events the apps sent (`"logs": "lazyrunner"`), narrowed as the events screen narrows
//! them - app, level and those above it, the same filter - and to one request, by its id from get_requests or its
//! RequestId; the newest `limit` of them - fewer when they're long - the oldest first, each with its properties, what
//! looks like a secret masked.

use jiff::{SignedDuration, Timestamp};
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::event_filter::{Followed, Narrowed};
use lazyrunner_core::run::log_events::{EventLevel, LogEvent};
use lazyrunner_core::run::secrets::{looks_secret, mask_text};
use serde_json::{Map, Value, json};

use super::{Answer, CLIENT_CHARS, Refusal, app_index, clean};

const LIMIT: usize = 50;
const MOST: usize = 500;
/// What an event's message, exception and each of its properties are cut to.
const TEXT_CHARS: usize = 2_000;
const PROPERTY_CHARS: usize = 500;
/// What an event's properties take together, and a whole answer: an agent's tools cut a longer one at its end, where
/// the newest events are.
const PROPERTIES_CHARS: usize = 6_000;
const ANSWER_CHARS: usize = 50_000;
/// Stands for the properties left out of an event that has too many.
const LEFT_OUT: &str = "…";
const MASKED: &str = "***";
const LEVELS: &str = "verbose, debug, information, warning, error, fatal";
const OFF: &str = "the profile has no \"logs\": \"lazyrunner\": with it, the apps that log to Seq or over OpenTelemetry \
                   send their events here from their next start; get_logs has what they print";
const NO_PORT: &str = "lazyrunner couldn't open a port for the structured logs: none come in until the user opens it \
                       again; get_logs has what the apps print";
const NONE_YET: &str = "no event has come in yet: get_status says each app's count, get_logs what they print";
const OLDER: &str = "older ones match too: narrow the query, or raise limit (long events fill an answer sooner)";

/// What a call narrows the events to.
pub fn narrowed(controller: &Controller, args: &Value) -> Result<Narrowed, Refusal> {
    let app = match &args["app"] {
        Value::Null => None,
        _ => Some(controller.apps[app_index(controller, args)?].key.clone()),
    };
    let level = match args["level"].as_str() {
        None => None,
        Some(name) => Some(EventLevel::known(name.trim()).ok_or_else(|| {
            ("bad_args", format!("\"level\" is one of {LEVELS}, not '{}'", clean(name, CLIENT_CHARS)))
        })?),
    };
    let text = args["filter"].as_str().unwrap_or_default().trim().to_string();
    let followed = followed(controller, args, app.as_deref())?;
    // A request's events are those of the apps it called too: its app says whose request it is.
    let app = app.filter(|_| followed.is_none());
    Ok(Narrowed { app, level, followed, text })
}

/// The request asked for: by its id, or by its RequestId in `app` - else in the app that logged one.
fn followed(controller: &Controller, args: &Value, app: Option<&str>) -> Result<Option<Followed>, Refusal> {
    if !args["request"].is_null() {
        let not_id = || ("bad_args", "\"request\" is a request's id from get_requests, a number".to_string());
        let id = args["request"].as_u64().ok_or_else(not_id)?;
        let Some(request) = controller.requests.items.iter().find(|request| request.seq == id) else {
            return Err(("not_found", format!("no request {id}: lazyrunner keeps the newest ones while it runs")));
        };
        let unknown = || ("not_found", format!("request {id}'s log says neither its RequestId nor its trace"));
        return Followed::request(request).map(Some).ok_or_else(unknown);
    }
    let Some(wanted) = args["request_id"].as_str().map(str::trim).filter(|wanted| !wanted.is_empty()) else {
        return Ok(None);
    };
    let events = &controller.logs.events;
    let named = events
        .numbered(app)
        .filter_map(|(_, event)| Followed::event(event))
        .find(|followed| followed.request_id.as_deref().is_some_and(|own| own.eq_ignore_ascii_case(wanted)));
    let unknown = || ("not_found", format!("no event kept has the RequestId '{}'", clean(wanted, CLIENT_CHARS)));
    named.map(Some).ok_or_else(unknown)
}

pub fn events(controller: &Controller, args: &Value) -> Answer {
    let narrowed = narrowed(controller, args)?;
    let events = &controller.logs.events;
    let since = args["since"].as_u64().unwrap_or(0);
    let reset = since > events.newest();
    let limit = args["limit"].as_u64().map_or(LIMIT, |limit| (limit as usize).clamp(1, MOST));
    let oldest = args["minutes"].as_u64().map(|minutes| {
        let ago = SignedDuration::from_mins(minutes.min(i32::MAX as u64) as i64);
        Timestamp::now().checked_sub(ago).unwrap_or(Timestamp::MIN)
    });
    let mut passing = narrowed.of(events, if reset { 0 } else { since });
    passing.retain(|(_, event)| oldest.is_none_or(|oldest| event.at >= oldest));
    let matching = passing.len();
    let shown = newest(passing, limit);
    let older = matching > shown.len();
    let mut answer = json!({ "next": events.newest(), "matching": matching, "events": shown });
    if reset {
        answer["reset"] = json!(true);
    }
    if older {
        answer["note"] = json!(OLDER);
    }
    if events.newest() == 0 {
        answer["hint"] = json!(match controller.logs.port {
            Some(_) => NONE_YET,
            None if controller.project.receive_logs => NO_PORT,
            None => OFF,
        });
    }
    Ok(answer)
}

/// The newest `limit` of `passing` as far as an answer holds them, one at least; the oldest of them first.
fn newest(passing: Vec<(u64, &LogEvent)>, limit: usize) -> Vec<Value> {
    let mut left = ANSWER_CHARS;
    let mut shown = Vec::new();
    for (number, event) in passing.into_iter().rev().take(limit) {
        let row = row(number, event);
        let size = row.to_string().chars().count();
        if size > left && !shown.is_empty() {
            break;
        }
        left = left.saturating_sub(size);
        shown.push(row);
    }
    shown.reverse();
    shown
}

/// An event: what it doesn't say is left out.
fn row(number: u64, event: &LogEvent) -> Value {
    let mut row = json!({
        "id": number,
        "at": event.at.to_string(),
        "app": event.app,
        "level": format!("{:?}", event.level),
        "message": mask_text(&cut(&event.message, TEXT_CHARS)),
    });
    if let Some(exception) = &event.exception {
        row["exception"] = json!(mask_text(&cut(exception, TEXT_CHARS)));
    }
    if let Some(trace) = &event.trace {
        row["trace"] = json!(trace);
    }
    let properties = properties(event);
    if !properties.is_empty() {
        row["properties"] = Value::Object(properties);
    }
    row
}

/// Its properties, as many as fit; the rest are counted.
fn properties(event: &LogEvent) -> Map<String, Value> {
    let mut left = PROPERTIES_CHARS;
    let mut shown = Map::new();
    for (name, value) in &event.properties {
        let value = short(masked(name, value));
        let size = name.chars().count() + value.to_string().chars().count();
        if size > left {
            shown.insert(LEFT_OUT.into(), json!(format!("{} more", event.properties.len() - shown.len())));
            break;
        }
        left -= size;
        shown.insert(name.clone(), value);
    }
    shown
}

/// A property without the secrets in it: all of it by its name, else what looks like one in its text.
fn masked(name: &str, value: &Value) -> Value {
    match value {
        Value::Object(fields) => {
            fields.iter().map(|(name, value)| (name.clone(), masked(name, value))).collect::<Map<_, _>>().into()
        }
        Value::Array(items) => items.iter().map(|item| masked(name, item)).collect(),
        Value::String(_) if looks_secret(name, "") => json!(MASKED),
        Value::String(text) => json!(mask_text(text)),
        other => other.clone(),
    }
}

/// A property as it is, or - when it's long - its start as text.
fn short(value: Value) -> Value {
    match value {
        Value::String(text) => json!(cut(&text, PROPERTY_CHARS)),
        Value::Object(_) | Value::Array(_) => {
            let text = value.to_string();
            if text.chars().count() > PROPERTY_CHARS { json!(cut(&text, PROPERTY_CHARS)) } else { value }
        }
        other => other,
    }
}

fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((at, _)) => format!("{}… ({} characters more)", &text[..at], text[at..].chars().count()),
        None => text.to_string(),
    }
}
