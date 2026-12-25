//! Structured log events (`"logs": "lazyrunner"`): what a .NET app's Serilog sends to Seq, read from CLEF lines or
//! the older `{"Events":[...]}` form, and what any app exports with OpenTelemetry ([`super::otlp_logs`]), each kept whole - its time, level, template, rendered message, exception and
//! properties - and shown in its app's column as Serilog's console sink would print it.

use std::collections::{BTreeMap, HashMap, VecDeque};

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Map, Value};

use crate::output::Hue;

/// The events kept per app, the newest last.
const KEPT_PER_APP: usize = 5_000;
/// What a CLEF event's own fields start with; a property whose name starts with it is written with it twice.
const RESERVED: char = '@';
/// What starts the lines that go on an event's first one in its column.
const CONTINUED: &str = "  ";

/// An event's level, as Serilog names it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EventLevel {
    Verbose,
    Debug,
    #[default]
    Information,
    Warning,
    Error,
    Fatal,
}

impl EventLevel {
    /// A level by its name or Serilog's three letters, any case; Information for anything else.
    pub fn named(name: &str) -> Self {
        Self::known(name).unwrap_or_default()
    }

    /// As [`Self::named`]; none for anything that names no level.
    pub fn known(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "verbose" | "vrb" | "trace" => Self::Verbose,
            "debug" | "dbg" => Self::Debug,
            "information" | "inf" | "info" => Self::Information,
            "warning" | "wrn" | "warn" => Self::Warning,
            "error" | "err" => Self::Error,
            "fatal" | "ftl" | "critical" => Self::Fatal,
            _ => return None,
        })
    }

    /// Serilog's three letters for it, as its console sink prints them.
    pub fn badge(self) -> &'static str {
        match self {
            Self::Verbose => "VRB",
            Self::Debug => "DBG",
            Self::Information => "INF",
            Self::Warning => "WRN",
            Self::Error => "ERR",
            Self::Fatal => "FTL",
        }
    }

    /// The colour of its first line, and of the lines that go on it.
    pub fn hues(self) -> (Hue, Hue) {
        match self {
            Self::Verbose | Self::Debug => (Hue::DarkGray, Hue::DarkGray),
            Self::Information => (Hue::Gray, Hue::Gray),
            Self::Warning => (Hue::Yellow, Hue::DarkYellow),
            Self::Error | Self::Fatal => (Hue::Red, Hue::Red),
        }
    }
}

/// One event an app sent: its app (by the path it posted to), when it happened, its level, its message template and
/// the message rendered from it, its exception, its trace and span, and its properties as sent.
#[derive(Clone, Debug, PartialEq)]
pub struct LogEvent {
    pub app: String,
    pub at: Timestamp,
    pub level: EventLevel,
    pub template: String,
    pub message: String,
    pub exception: Option<String>,
    pub trace: Option<String>,
    pub span: Option<String>,
    pub properties: Map<String, Value>,
}

impl LogEvent {
    /// Its lines in the column, each with its colour: `[10:00:00 INF] message` in local time, the message's further
    /// lines indented under it, then its exception's.
    pub fn lines(&self) -> Vec<(String, Hue)> {
        let (first, rest) = self.level.hues();
        let clock = self.at.to_zoned_datetime(TimeZone::system()).strftime(crate::time::CLOCK).to_string();
        let mut message = self.message.lines();
        let head = format!("[{clock} {}] {}", self.level.badge(), message.next().unwrap_or_default());
        let mut lines = vec![(head.trim_end().to_string(), first)];
        lines.extend(message.filter(|line| !line.trim().is_empty()).map(|line| (format!("{CONTINUED}{line}"), rest)));
        let exception = self.exception.iter().flat_map(|text| text.lines());
        lines.extend(exception.filter(|line| !line.trim().is_empty()).map(|line| (line.to_string(), rest)));
        lines
    }

    /// Its message's first line, as the console would print it too.
    pub fn first_line(&self) -> &str {
        self.message.lines().next().unwrap_or_default().trim()
    }
}

/// The events of a body posted to Seq's ingestion API by app `app`: the older `{"Events":[...]}` form, else CLEF (a
/// JSON object per line), at most `most` of them. What doesn't read is left out.
pub fn parse(body: &str, app: &str, most: usize) -> Vec<LogEvent> {
    if let Ok(Value::Object(whole)) = serde_json::from_str::<Value>(body)
        && let Some(Value::Array(events)) = whole.get("Events")
    {
        return events.iter().filter_map(Value::as_object).take(most).map(|event| from_raw(event, app)).collect();
    }
    body.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter_map(|line| serde_json::from_str::<Map<String, Value>>(line).ok())
        .take(most)
        .map(|event| from_clef(event, app))
        .collect()
}

fn text_of(object: &Map<String, Value>, name: &str) -> Option<String> {
    object.get(name).and_then(Value::as_str).map(str::to_string)
}

fn time_of(text: Option<String>) -> Timestamp {
    text.and_then(|text| text.parse().ok()).unwrap_or_else(Timestamp::now)
}

/// A CLEF event: `@t`, `@mt` or `@m`, `@l` (Information without it), `@x`, `@r`, `@tr`, `@sp`, and its properties.
fn from_clef(mut event: Map<String, Value>, app: &str) -> LogEvent {
    let mut take = |name: &str| event.remove(name).and_then(|value| value.as_str().map(str::to_string));
    let (at, level) =
        (time_of(take("@t")), take("@l").map_or_else(EventLevel::default, |name| EventLevel::named(&name)));
    let (template, rendered, exception) = (take("@mt"), take("@m"), take("@x"));
    let (trace, span) = (take("@tr"), take("@sp"));
    let renderings: Vec<String> = match event.remove("@r") {
        Some(Value::Array(texts)) => texts.iter().map(|value| value.as_str().unwrap_or_default().to_string()).collect(),
        _ => Vec::new(),
    };
    let properties: Map<String, Value> =
        event.into_iter().filter_map(|(name, value)| Some((property_name(&name)?, value))).collect();
    let template = template.or_else(|| rendered.clone()).unwrap_or_default();
    let message = rendered.unwrap_or_else(|| render(&template, &properties, &renderings));
    LogEvent { app: app.to_string(), at, level, template, message, exception, trace, span, properties }
}

/// A CLEF field's property name: its own, or without the escaping `@`; none for the event's own fields.
fn property_name(name: &str) -> Option<String> {
    match name.strip_prefix(RESERVED) {
        None => Some(name.to_string()),
        Some(escaped) if escaped.starts_with(RESERVED) => Some(escaped.to_string()),
        Some(_) => None,
    }
}

/// An event of the older form: `Timestamp`, `Level`, `MessageTemplate`, `RenderedMessage`, `Exception`, `Properties`.
fn from_raw(event: &Map<String, Value>, app: &str) -> LogEvent {
    let properties = event.get("Properties").and_then(Value::as_object).cloned().unwrap_or_default();
    let template = text_of(event, "MessageTemplate").unwrap_or_default();
    let message = text_of(event, "RenderedMessage").unwrap_or_else(|| render(&template, &properties, &[]));
    LogEvent {
        app: app.to_string(),
        at: time_of(text_of(event, "Timestamp")),
        level: text_of(event, "Level").map_or_else(EventLevel::default, |name| EventLevel::named(&name)),
        template,
        message,
        exception: text_of(event, "Exception"),
        trace: text_of(event, "TraceId"),
        span: text_of(event, "SpanId"),
        properties,
    }
}

/// A Serilog message template with its properties put in, as the console sink's `{Message:lj}` does: text as it is,
/// structures as JSON. A token with a format takes the next of `renderings` (CLEF's `@r`, in the template's order); a
/// token without its property, or that isn't one, stays as written; `{{` and `}}` are braces.
pub fn render(template: &str, properties: &Map<String, Value>, renderings: &[String]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut formatted = renderings.iter();
    let mut rest = template;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            out.push_str(&tail[..1]);
            rest = &tail[2..];
            continue;
        }
        let token = tail.find('}').filter(|_| tail.starts_with('{')).map(|end| &tail[..=end]);
        let Some(token) = token else {
            out.push_str(&tail[..1]);
            rest = &tail[1..];
            continue;
        };
        out.push_str(&put_in(token, properties, &mut formatted).unwrap_or_else(|| token.to_string()));
        rest = &tail[token.len()..];
    }
    out.push_str(rest);
    out
}

/// A token's value (`{Name}`, `{@Name}`, `{Name:000}`, `{Name,8}`), aligned; none when it's no token or has no
/// property.
fn put_in<'a>(
    token: &str,
    properties: &Map<String, Value>,
    formatted: &mut impl Iterator<Item = &'a String>,
) -> Option<String> {
    let inner = token[1..token.len() - 1].trim_start_matches(['@', '$']);
    let (head, format) = inner.split_once(':').map_or((inner, None), |(head, format)| (head, Some(format)));
    let (name, width) = head.split_once(',').map_or((head, None), |(name, width)| (name, Some(width)));
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let width: Option<i64> = match width {
        Some(width) => Some(width.trim().parse().ok()?),
        None => None,
    };
    let value = properties.get(name)?;
    let text = match format {
        Some(_) => formatted.next().cloned().unwrap_or_else(|| shown(value)),
        None => shown(value),
    };
    Some(aligned(text, width))
}

/// A property as the message shows it: text without quotes, anything else as JSON.
pub fn shown(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Padded to `width` characters: on the left when it's positive, on the right when negative.
fn aligned(text: String, width: Option<i64>) -> String {
    let Some(width) = width else { return text };
    let pad = (width.unsigned_abs() as usize).saturating_sub(text.chars().count());
    if width < 0 { format!("{text}{}", " ".repeat(pad)) } else { format!("{}{text}", " ".repeat(pad)) }
}

/// The events received, by app: the newest kept (a ring per app), each numbered as it came over every app, and how
/// many came in all.
#[derive(Debug, Default)]
pub struct Events {
    kept: HashMap<String, VecDeque<(u64, LogEvent)>>,
    received: BTreeMap<String, u64>,
    newest: u64,
}

impl Events {
    pub fn add(&mut self, event: LogEvent) {
        *self.received.entry(event.app.clone()).or_default() += 1;
        let kept = self.kept.entry(event.app.clone()).or_default();
        self.newest += 1;
        kept.push_back((self.newest, event));
        if kept.len() > KEPT_PER_APP {
            kept.pop_front();
        }
    }

    /// How many events app `key` sent since lazyrunner opened.
    pub fn received(&self, key: &str) -> u64 {
        self.received.get(key).copied().unwrap_or(0)
    }

    /// App `key`'s events kept, the oldest first.
    pub fn kept(&self, key: &str) -> impl Iterator<Item = &LogEvent> {
        self.kept.get(key).into_iter().flatten().map(|(_, event)| event)
    }

    /// The newest event's number: how many came since lazyrunner opened.
    pub fn newest(&self) -> u64 {
        self.newest
    }

    /// The events kept with their numbers - app `key`'s, or every app's - in no order between apps.
    pub fn numbered(&self, key: Option<&str>) -> impl Iterator<Item = (u64, &LogEvent)> {
        let wanted = self.kept.iter().filter(move |(app, _)| key.is_none_or(|key| key == app.as_str()));
        wanted.flat_map(|(_, kept)| kept).map(|(number, event)| (*number, event))
    }

    /// Event `number`, while it's kept.
    pub fn at(&self, number: u64) -> Option<&LogEvent> {
        self.kept.values().find_map(|kept| {
            let place = kept.binary_search_by_key(&number, |(own, _)| *own).ok()?;
            kept.get(place).map(|(_, event)| event)
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A batch as Serilog.Sinks.Seq posts it: ASP.NET Core's request log with a formatted token, a warning, and an
    /// error with its exception.
    const BATCH: &str = concat!(
        r#"{"@t":"2026-12-15T09:30:01.1234567Z","@mt":"HTTP {RequestMethod} {RequestPath} responded {StatusCode} in {Elapsed:0.0000} ms","@r":["12.3456"],"RequestMethod":"GET","RequestPath":"/api/orders","StatusCode":200,"Elapsed":12.345612,"SourceContext":"Serilog.AspNetCore.RequestLoggingMiddleware","RequestId":"0HN1:00000001","@tr":"4bf92f3577b34da6a3ce929d0e0e4736","@sp":"00f067aa0ba902b7"}"#,
        "\r\n",
        r#"{"@t":"2026-12-15T09:30:02Z","@mt":"Stock for {@Item} is low","@l":"Warning","Item":{"Sku":"A-1","Left":2},"@@weird":"x"}"#,
        "\n",
        r#"{"@t":"2026-12-15T09:30:03Z","@mt":"Order {OrderId} failed","@l":"Error","OrderId":7,"@x":"System.InvalidOperationException: no stock\r\n   at Shop.Orders.Place() in Orders.cs:line 9"}"#,
        "\n",
        "not json\n",
    );

    #[test]
    fn a_clef_batch_reads_as_events_with_their_rendered_messages_and_properties() {
        let events = parse(BATCH, "web", 100);
        assert_eq!(events.len(), 3, "the line that isn't JSON is left out");
        let request = &events[0];
        assert_eq!(request.message, "HTTP GET /api/orders responded 200 in 12.3456 ms");
        assert_eq!((request.level, request.app.as_str()), (EventLevel::Information, "web"));
        assert_eq!(request.properties["StatusCode"], json!(200));
        assert_eq!(request.trace.as_deref(), Some("4bf92f3577b34da6a3ce929d0e0e4736"));
        assert_eq!(request.at, "2026-12-15T09:30:01.1234567Z".parse::<Timestamp>().unwrap());
        assert_eq!(events[1].message, r#"Stock for {"Sku":"A-1","Left":2} is low"#);
        assert_eq!(events[1].properties.get("@weird"), Some(&json!("x")), "an escaped @ property is its own name");
        assert_eq!(events[2].level, EventLevel::Error);
        assert_eq!(events[2].exception.as_deref().map(|text| text.lines().count()), Some(2));
        assert_eq!(parse(BATCH, "web", 2).len(), 2, "at most what's asked for");
    }

    #[test]
    fn the_older_json_form_reads_too() {
        let body = json!({ "Events": [
            { "Timestamp": "2026-12-15T09:30:00+01:00", "Level": "Debug", "MessageTemplate": "Cache {Hit}", "Properties": { "Hit": true } },
            { "Timestamp": "2026-12-15T09:30:00Z", "MessageTemplate": "x {Y}", "RenderedMessage": "as sent", "Exception": "boom" },
        ]});
        let events = parse(&body.to_string(), "admin", 100);
        assert_eq!(events.len(), 2);
        assert_eq!((events[0].level, events[0].message.as_str()), (EventLevel::Debug, "Cache true"));
        assert_eq!((events[1].message.as_str(), events[1].exception.as_deref()), ("as sent", Some("boom")));
    }

    #[test]
    fn a_template_keeps_what_it_cannot_fill_and_aligns_what_asks() {
        let properties = json!({ "Name": "ann", "Count": 3 });
        let properties = properties.as_object().unwrap();
        let render = |template: &str| render(template, properties, &[]);
        assert_eq!(
            render("Hi {Name}, {{literal}} {Missing} {0} {not a token} {"),
            "Hi ann, {literal} {Missing} {0} {not a token} {"
        );
        assert_eq!(render("[{Name,5}|{Name,-5}|{$Name}]"), "[  ann|ann  |ann]");
        assert_eq!(render("{Count:000} left"), "3 left", "without @r, its value as it is");
    }

    #[test]
    fn an_event_shows_as_the_console_sink_prints_it_in_its_levels_colours() {
        let events = parse(BATCH, "web", 100);
        let lines = events[2].lines();
        let texts: Vec<&str> = lines.iter().map(|(text, _)| text.as_str()).collect();
        assert!(texts[0].ends_with(" ERR] Order 7 failed") && texts[0].starts_with('['), "{texts:?}");
        assert_eq!(
            &texts[1..],
            ["System.InvalidOperationException: no stock", "   at Shop.Orders.Place() in Orders.cs:line 9"]
        );
        assert!(lines.iter().all(|(_, hue)| *hue == Hue::Red));
        assert_eq!(events[1].lines()[0].1, Hue::Yellow);
        assert_eq!(events[0].first_line(), "HTTP GET /api/orders responded 200 in 12.3456 ms");
    }

    #[test]
    fn each_app_keeps_its_newest_events_and_counts_them_all() {
        let mut store = Events::default();
        let event = parse(BATCH, "web", 1).remove(0);
        for _ in 0..KEPT_PER_APP + 2 {
            store.add(event.clone());
        }
        assert_eq!((store.received("web"), store.kept("web").count()), (KEPT_PER_APP as u64 + 2, KEPT_PER_APP));
        assert_eq!((store.received("admin"), store.kept("admin").count()), (0, 0));
        store.add(LogEvent { app: "admin".into(), ..event });
        assert_eq!(store.newest(), KEPT_PER_APP as u64 + 3);
        assert_eq!(store.at(store.newest()).map(|event| event.app.as_str()), Some("admin"));
        assert!(store.at(2).is_none() && store.at(3).is_some(), "the oldest went");
        assert_eq!((store.numbered(None).count(), store.numbered(Some("admin")).count()), (KEPT_PER_APP + 1, 1));
    }
}
