//! What narrows the structured events (`"logs": "lazyrunner"`) in the events screen and an agent's `get_events`: one
//! app, a level and those above it, one request's events, and a filter as typed - words an event's message or
//! exception holds, and its properties: `StatusCode=500`, `SourceContext~Orders` (holds it), `Region!=EU` (isn't it, or
//! has none). Every part has to hold, any case; `"two words"` are one, a name too (`"Order Id"=7`), and `""` in them is
//! a quote.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};

use regex::{Regex, RegexBuilder};
use serde_json::Value;

use super::event_requests::REQUEST_ID;
use super::log_events::{EventLevel, Events, LogEvent, shown};
use super::requests::Request;

const QUOTE: char = '"';
/// An event's own fields a filter names as if they were properties, when it has none by that name.
const TRACE_ID: &str = "TraceId";
const SPAN_ID: &str = "SpanId";

/// How a property is held against a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Is {
    Equal,
    Not,
    Holding,
}

impl Is {
    /// Each with its sign, the longer first: `!=` isn't a name ending in `!` with `=`.
    const SIGNS: [(Self, &'static str); 3] = [(Self::Not, "!="), (Self::Equal, "="), (Self::Holding, "~")];

    fn sign(self) -> &'static str {
        Self::SIGNS.iter().find(|(is, _)| *is == self).map_or("=", |(_, sign)| sign)
    }
}

/// A part of the filter: words in the message or the exception, or a property's value.
#[derive(Clone, Debug)]
enum Part {
    Words(Regex),
    Property { name: String, is: Is, value: String, holding: Option<Regex> },
}

/// A request whose events alone show: its app, and its RequestId, its trace or both.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Followed {
    pub app: String,
    pub request_id: Option<String>,
    pub trace: Option<String>,
}

impl Followed {
    /// Request `request`'s events; none when its log says neither its RequestId nor its trace.
    pub fn request(request: &Request) -> Option<Self> {
        Self::new(&request.app, request.request_id.clone(), request.trace.clone())
    }

    /// The events of the request event `event` was logged in, if it was in one.
    pub fn event(event: &LogEvent) -> Option<Self> {
        let request_id = event.properties.get(REQUEST_ID).and_then(Value::as_str).map(str::to_string);
        Self::new(&event.app, request_id, event.trace.clone())
    }

    fn new(app: &str, request_id: Option<String>, trace: Option<String>) -> Option<Self> {
        (request_id.is_some() || trace.is_some()).then(|| Self { app: app.to_string(), request_id, trace })
    }

    /// How it's named: by its RequestId, else its trace.
    pub fn name(&self) -> &str {
        self.request_id.as_deref().or(self.trace.as_deref()).unwrap_or_default()
    }

    /// The traces it ran in: its own, and those of its app's events with its RequestId.
    fn traces<'a>(&'a self, events: &'a Events) -> BTreeSet<&'a str> {
        let logged = events
            .kept(&self.app)
            .filter(|event| self.request_id.is_some() && request_id(event) == self.request_id.as_deref());
        logged.filter_map(|event| event.trace.as_deref()).chain(self.trace.as_deref()).collect()
    }

    /// Whether an event is of it: in its own app by RequestId when both say one - a browser can give a page's requests
    /// one trace - else, and in the apps it called, by trace.
    fn has(&self, event: &LogEvent, traces: &BTreeSet<&str>) -> bool {
        match (request_id(event), self.request_id.as_deref()) {
            (Some(own), Some(followed)) if event.app == self.app => own == followed,
            _ => event.trace.as_deref().is_some_and(|trace| traces.contains(trace)),
        }
    }
}

fn request_id(event: &LogEvent) -> Option<&str> {
    event.properties.get(REQUEST_ID)?.as_str()
}

/// What narrows the events; everything passes the default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Narrowed {
    /// Only this app's (its key).
    pub app: Option<String>,
    /// Only this level's, and those above it.
    pub level: Option<EventLevel>,
    pub followed: Option<Followed>,
    /// The filter as typed.
    pub text: String,
}

impl Narrowed {
    /// The events after number `since` that pass, with their numbers, by when they happened, the oldest first.
    pub fn of<'a>(&self, events: &'a Events, since: u64) -> Vec<(u64, &'a LogEvent)> {
        let parts = parts(&self.text);
        let traces = self.followed.as_ref().map(|followed| (followed, followed.traces(events)));
        let mut passing: Vec<(u64, &LogEvent)> = events
            .numbered(self.app.as_deref())
            .filter(|(number, _)| *number > since)
            .filter(|(_, event)| self.level.is_none_or(|level| event.level >= level))
            .filter(|(_, event)| traces.as_ref().is_none_or(|(followed, traces)| followed.has(event, traces)))
            .filter(|(_, event)| parts.iter().all(|part| part.passes(event)))
            .collect();
        passing.sort_unstable_by_key(|(number, event)| (event.at, *number));
        passing
    }
}

impl Part {
    fn passes(&self, event: &LogEvent) -> bool {
        match self {
            Self::Words(words) => {
                words.is_match(&event.message) || event.exception.as_deref().is_some_and(|text| words.is_match(text))
            }
            Self::Property { name, is, value, holding } => {
                let own = property(event, name);
                match (is, own) {
                    (Is::Equal, Some(own)) => same(&own, value),
                    (Is::Not, Some(own)) => !same(&own, value),
                    (Is::Not, None) => true,
                    (Is::Holding, Some(own)) => holding.as_ref().is_some_and(|holding| holding.is_match(&own)),
                    (_, None) => false,
                }
            }
        }
    }
}

fn same(own: &str, value: &str) -> bool {
    own == value || own.to_lowercase() == value.to_lowercase()
}

/// An event's property as text, its name in any case: by its whole name, else step by step into structures
/// (`Order.Id`), else its trace or span.
fn property<'a>(event: &'a LogEvent, name: &str) -> Option<Cow<'a, str>> {
    let named = |object: &'a serde_json::Map<String, Value>, name: &str| {
        object.get(name).or_else(|| object.iter().find(|(own, _)| own.eq_ignore_ascii_case(name)).map(|(_, own)| own))
    };
    let inside = || {
        let mut steps = name.split('.');
        let first = named(&event.properties, steps.next()?)?;
        steps.try_fold(first, |value, step| named(value.as_object()?, step))
    };
    if let Some(value) = named(&event.properties, name).or_else(inside) {
        return Some(value.as_str().map_or_else(|| Cow::Owned(shown(value)), Cow::Borrowed));
    }
    let own = [(TRACE_ID, &event.trace), (SPAN_ID, &event.span)];
    own.into_iter()
        .find(|(own, _)| own.eq_ignore_ascii_case(name))
        .and_then(|(_, own)| own.as_deref().map(Cow::Borrowed))
}

/// The parts of a filter as typed; one being typed (`Name` before its `=`, an open quote) counts as it is.
fn parts(text: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let (part, after) = part(rest);
        parts.extend(part);
        rest = after.trim_start();
    }
    parts
}

/// The first part of `text` and what's after it.
fn part(text: &str) -> (Option<Part>, &str) {
    let (name, after) = name(text);
    let sign = Is::SIGNS.iter().find_map(|&(is, sign)| Some((is, after.strip_prefix(sign)?)));
    if let Some((is, value)) = sign.filter(|_| !name.is_empty()) {
        let (value, after) = word(value);
        let holding = (is == Is::Holding).then(|| words(&value)).flatten();
        return (Some(Part::Property { name, is, value, holding }), after);
    }
    let (said, after) = word(text);
    (words(&said).filter(|_| !said.is_empty()).map(Part::Words), after)
}

/// The name `text` starts with - up to its sign, or what's between quotes - and what's after it.
fn name(text: &str) -> (String, &str) {
    if text.starts_with(QUOTE) {
        return word(text);
    }
    let end = text.find(|letter: char| letter.is_whitespace() || letter == QUOTE).unwrap_or(text.len());
    let at = Is::SIGNS.iter().filter_map(|(_, sign)| text[..end].find(sign)).min().unwrap_or(end);
    (text[..at].to_string(), &text[at..])
}

/// The word `text` starts with - up to a space, or what's between quotes - and what's after it.
fn word(text: &str) -> (String, &str) {
    let Some(quoted) = text.strip_prefix(QUOTE) else {
        let end = text.find(char::is_whitespace).unwrap_or(text.len());
        return (text[..end].to_string(), &text[end..]);
    };
    let mut said = String::new();
    let mut rest = quoted;
    while let Some(at) = rest.find(QUOTE) {
        said.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let Some(after) = rest.strip_prefix(QUOTE) else { return (said, rest) };
        said.push(QUOTE);
        rest = after;
    }
    said.push_str(rest);
    (said, "")
}

fn words(text: &str) -> Option<Regex> {
    RegexBuilder::new(&regex::escape(text)).case_insensitive(true).build().ok()
}

/// Property `name` held against `value`, as it's typed in a filter.
pub fn written(name: &str, is: Is, value: &Value) -> String {
    let splits = |letter: char| letter.is_whitespace() || letter == QUOTE;
    let signs = |letter: char| Is::SIGNS.iter().any(|(_, sign)| sign.contains(letter));
    let name = quoted(name, name.contains(|letter| splits(letter) || signs(letter)));
    let value = shown(value);
    format!("{name}{}{}", is.sign(), quoted(&value, value.is_empty() || value.contains(splits)))
}

/// `text`, between quotes when it `has_to` be.
fn quoted(text: &str, has_to: bool) -> String {
    if has_to { format!("{QUOTE}{}{QUOTE}", text.replace(QUOTE, "\"\"")) } else { text.to_string() }
}

/// The names of the apps that logged in `events`, in the order they first did.
pub fn apps<'a>(events: &[(u64, &'a LogEvent)]) -> Vec<&'a str> {
    let mut seen = HashSet::new();
    events.iter().map(|(_, event)| event.app.as_str()).filter(|app| seen.insert(*app)).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::run::log_events::parse;

    /// A shop's order placed (request R1, which calls stock in the same trace), another request of the same page (R2,
    /// the same trace), and a job outside any.
    fn events() -> Events {
        let web = [
            json!({ "@t": "2026-12-23T09:00:00.00Z", "@mt": "Placing {OrderId}", "OrderId": 7, "RequestId": "R1", "@tr": "t1", "SourceContext": "Shop.Orders.OrderService", "Order": { "Id": 7, "Region": "EU" } }),
            json!({ "@t": "2026-12-23T09:00:03.00Z", "@mt": "Order {OrderId} failed", "@l": "Error", "@x": "System.TimeoutException: Stock didn't answer", "OrderId": 7, "RequestId": "R1", "@tr": "t1", "Reason": "no \"stock\" left" }),
            json!({ "@t": "2026-12-23T09:00:04.00Z", "@mt": "Listed orders", "RequestId": "R2", "@tr": "t1" }),
            json!({ "@t": "2026-12-23T09:00:05.00Z", "@mt": "Cleaning up", "@l": "Debug" }),
        ];
        let stock = [
            json!({ "@t": "2026-12-23T09:00:01.00Z", "@mt": "Reserving", "@l": "Warning", "RequestId": "S1", "@tr": "t1" }),
            json!({ "@t": "2026-12-23T09:00:02.00Z", "@mt": "Counted", "RequestId": "S2", "@tr": "t2" }),
        ];
        let lines = |events: &[Value]| events.iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
        let mut store = Events::default();
        for event in parse(&lines(&web), "web", 100).into_iter().chain(parse(&lines(&stock), "stock", 100)) {
            store.add(event);
        }
        store
    }

    fn said(narrowed: &Narrowed) -> Vec<String> {
        narrowed.of(&events(), 0).into_iter().map(|(_, event)| event.message.clone()).collect()
    }

    fn typed(text: &str) -> Vec<String> {
        said(&Narrowed { text: text.into(), ..Narrowed::default() })
    }

    #[test]
    fn every_apps_events_come_by_when_they_happened() {
        let all = ["Placing 7", "Reserving", "Counted", "Order 7 failed", "Listed orders", "Cleaning up"];
        assert_eq!(typed(""), all);
        assert_eq!(said(&Narrowed { app: Some("stock".into()), ..Narrowed::default() }), ["Reserving", "Counted"]);
        let after: Vec<u64> = Narrowed::default().of(&events(), 4).into_iter().map(|(number, _)| number).collect();
        assert_eq!(after, [5, 6], "those that came after the fourth");
        let store = events();
        assert_eq!(apps(&Narrowed::default().of(&store, 0)), ["web", "stock"]);
    }

    #[test]
    fn a_level_lets_those_above_it_through() {
        let at = |level| said(&Narrowed { level: Some(level), ..Narrowed::default() });
        assert_eq!(at(EventLevel::Warning), ["Reserving", "Order 7 failed"]);
        assert_eq!(at(EventLevel::Fatal), [""; 0]);
    }

    #[test]
    fn words_are_found_in_the_message_and_the_exception_in_any_case() {
        assert_eq!(typed("ORDER"), ["Order 7 failed", "Listed orders"]);
        assert_eq!(typed("order failed"), ["Order 7 failed"], "each word somewhere");
        assert_eq!(typed("\"order failed\""), [""; 0], "quoted, as one");
        assert_eq!(typed("timeoutexception"), ["Order 7 failed"]);
        assert_eq!(typed("\"didn't answer"), ["Order 7 failed"], "a quote still open");
        assert_eq!(typed("("), [""; 0], "text, not a pattern");
        assert_eq!(typed("=").len(), 0);
        assert_eq!(typed("\"").len(), 6, "a quote just typed narrows nothing");
    }

    #[test]
    fn a_property_whose_name_has_spaces_or_signs_reads_back_as_it_was_written() {
        for name in ["Order Id", "a=b", "a~b", "why!", "say \"hi\"", "Plain", "Order.Id"] {
            let line = json!({ "@t": "2026-12-23T09:00:00Z", "@mt": "Here", name: "two words" });
            let event = parse(&line.to_string(), "web", 100).remove(0);
            let passes = |text: &str| parts(text).iter().all(|part| part.passes(&event));
            let picked = written(name, Is::Equal, &json!("two words"));
            assert!(passes(&picked), "{picked}");
            assert!(!passes(&written(name, Is::Not, &json!("two words"))), "{picked}");
            assert!(!passes(&written(name, Is::Equal, &json!("two"))), "{picked}");
        }
    }

    #[test]
    fn properties_are_held_against_their_values() {
        assert_eq!(typed("OrderId=7"), ["Placing 7", "Order 7 failed"], "a number as it's written");
        assert_eq!(typed("orderid=7 failed"), ["Order 7 failed"], "its name in any case, with a word");
        assert_eq!(typed("sourcecontext~orderservice"), ["Placing 7"]);
        assert_eq!(typed("SourceContext=orderservice"), [""; 0], "= is the whole value");
        assert_eq!(typed("OrderId!=7").len(), 4, "those without it aren't 7 either");
        assert_eq!(typed("Order.Region=eu"), ["Placing 7"], "inside a structure");
        assert_eq!(typed("TraceId=t2"), ["Counted"]);
        assert_eq!(typed("Nope=1"), [""; 0]);
    }

    #[test]
    fn a_value_is_written_so_that_it_reads_back() {
        let store = events();
        let events = Narrowed::default().of(&store, 0);
        let failed = events.iter().find(|(_, event)| event.level == EventLevel::Error).unwrap().1;
        let text = written("Reason", Is::Equal, &failed.properties["Reason"]);
        assert_eq!(text, r#"Reason="no ""stock"" left""#);
        assert_eq!(typed(&text), ["Order 7 failed"]);
        assert_eq!(typed(&format!("{text} OrderId=7")), ["Order 7 failed"], "and what's after it");
        assert_eq!(written("OrderId", Is::Not, &json!(7)), "OrderId!=7");
        assert_eq!(written("Empty", Is::Equal, &json!("")), "Empty=\"\"");
        assert_eq!(written("Path", Is::Holding, &json!(r"C:\shop\")), r"Path~C:\shop\");
    }

    #[test]
    fn a_followed_request_shows_its_own_events_and_those_of_the_apps_it_called() {
        let store = events();
        let first = store.kept("web").next().unwrap();
        let followed = Followed::event(first).unwrap();
        assert_eq!(followed.name(), "R1");
        let of = |followed: Followed| said(&Narrowed { followed: Some(followed), ..Narrowed::default() });
        assert_eq!(of(followed.clone()), ["Placing 7", "Reserving", "Order 7 failed"], "not the page's other request");
        let by_id = Followed { trace: None, ..followed.clone() };
        assert_eq!(of(by_id), ["Placing 7", "Reserving", "Order 7 failed"], "its trace is known from its events");
        let by_trace = Followed { request_id: None, ..followed };
        assert_eq!(
            of(by_trace),
            ["Placing 7", "Reserving", "Order 7 failed", "Listed orders"],
            "a trace is all we have"
        );
        assert_eq!(Followed::event(store.kept("web").last().unwrap()), None, "a job's isn't in a request");
    }
}
