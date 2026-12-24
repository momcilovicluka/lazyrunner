//! A command app's outgoing calls from its HTTP client's own log lines (#94): httpx's
//! `HTTP Request: GET http://localhost:5001/orders "HTTP/1.1 200 OK"`, slog's or tracing's
//! `method=GET url=http://localhost:5001/orders status=200 latency=12ms` - each line one of the patterns in the app's
//! `"calls"` finds a call in. A client that logs a call as two lines (Spring's RestTemplate, Feign) has a pattern for
//! the one that starts it and one for its end; an `id` in both (the thread, the client's own) says which start an end
//! belongs to. A call's time is what the line says; one that says none has none.

use regex::{Match, Regex};

use super::access_lines::{STATUSES, TIMES, millis};

/// A pattern's groups: where the call went, as a `url` or a `host` and `port`, with a `path` when the line says it
/// apart; its `method`; how it ended, a `status` or, with no answer, an `error`; and what its two lines share.
pub const URL: &str = "url";
pub const HOST: &str = "host";
const PORT: &str = "port";
const PATH: &str = "path";
const METHOD: &str = "method";
pub const STATUS: &str = "status";
pub const ERROR: &str = "error";
const ID: &str = "id";
const SCHEME_END: &str = "://";

/// What a pattern's lines say of a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// All of it: where it went and how it ended.
    Whole,
    /// Where it goes: its end comes in a line of its own.
    Start,
    /// How one that started ended.
    End,
}

impl Kind {
    /// What a pattern with these groups reads; `None` when they say neither where a call went nor how it ended.
    pub fn of(regex: &Regex) -> Option<Self> {
        let has = |names: [&str; 2]| regex.capture_names().flatten().any(|name| names.contains(&name));
        match (has([URL, HOST]), has([STATUS, ERROR])) {
            (true, true) => Some(Self::Whole),
            (true, false) => Some(Self::Start),
            (false, true) => Some(Self::End),
            (false, false) => None,
        }
    }
}

/// What a line says of a call.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub kind: Kind,
    pub id: Option<String>,
    pub method: Option<String>,
    pub url: Option<String>,
    /// `None` for a start, and for a call that had no answer.
    pub status: Option<u16>,
    pub ms: Option<f64>,
}

/// One pattern, and the unit of each of its time groups.
#[derive(Debug)]
struct Pattern {
    regex: Regex,
    kind: Kind,
    times: Vec<(&'static str, f64)>,
}

/// The texts a line's matches have for a pattern's groups.
struct Found<'a> {
    texts: Vec<(&'a str, Match<'a>)>,
    /// Where the line says the call went: a field is said more than once when the call was made while serving a
    /// request (a span's own `method`), and the call's is the one nearest to it.
    near: usize,
}

impl<'a> Found<'a> {
    fn new(texts: Vec<(&'a str, Match<'a>)>) -> Self {
        let place = texts.iter().find(|(name, _)| [URL, HOST].contains(name));
        let near = place.map_or(0, |(_, text)| text.start());
        Self { texts, near }
    }

    fn text(&self, wanted: &str) -> Option<&'a str> {
        let said = self.texts.iter().filter(|(name, _)| *name == wanted);
        said.min_by_key(|(_, text)| text.start().abs_diff(self.near)).map(|(_, text)| text.as_str())
    }

    /// The call's whole address: its `url`, or one made of its `host` and `port`, with its `path` when that's apart
    /// (through a proxy the path is the whole address). `None` for a path alone: that's no call to another app.
    fn url(&self) -> Option<String> {
        let path = self.text(PATH).unwrap_or_default();
        if path.contains(SCHEME_END) {
            return Some(path.to_string());
        }
        let base = match (self.text(URL), self.text(HOST), self.text(PORT)) {
            (Some(url), ..) => url.to_string(),
            (None, Some(host), Some(port)) => format!("http{SCHEME_END}{host}:{port}"),
            (None, Some(host), None) => format!("http{SCHEME_END}{host}"),
            (None, None, _) => return None,
        };
        if path.is_empty() {
            return base.contains(SCHEME_END).then_some(base);
        }
        base.contains(SCHEME_END).then(|| format!("{}{path}", base.trim_end_matches('/')))
    }
}

impl Pattern {
    fn new(pattern: &str) -> Option<Self> {
        let regex = Regex::new(pattern).ok()?;
        let kind = Kind::of(&regex)?;
        let has = |wanted: &str| regex.capture_names().flatten().any(|name| name == wanted);
        let times = TIMES.into_iter().filter(|(name, _)| has(name)).collect();
        Some(Self { regex, kind, times })
    }

    /// What a line says: as in an access line's pattern, its groups can each be in a match of their own.
    fn read(&self, line: &str) -> Option<Said> {
        let names = || self.regex.capture_names().enumerate().filter_map(|(at, name)| Some((at, name?)));
        let mut texts = Vec::new();
        for found in self.regex.captures_iter(line) {
            for (at, name) in names() {
                if let Some(text) = found.get(at) {
                    texts.push((name, text));
                }
            }
        }
        if texts.is_empty() {
            return None;
        }
        let found = Found::new(texts);
        let status = match found.text(STATUS) {
            Some(status) => Some(status.parse().ok().filter(|status| STATUSES.contains(status))?),
            None => None,
        };
        let url = found.url();
        let ended = status.is_some() || found.text(ERROR).is_some();
        let complete = match self.kind {
            Kind::Whole => url.is_some() && ended,
            Kind::Start => url.is_some(),
            Kind::End => ended,
        };
        if !complete {
            return None;
        }
        let time = || self.times.iter().find_map(|(name, unit)| millis(found.text(name)?, *unit));
        Some(Said {
            kind: self.kind,
            id: found.text(ID).map(str::to_string),
            method: found.text(METHOD).map(str::to_uppercase),
            url,
            status,
            ms: status.and_then(|_| time()),
        })
    }
}

/// An app's patterns, in the order its profile has them.
#[derive(Debug, Default)]
pub struct ClientLines {
    patterns: Vec<Pattern>,
}

impl ClientLines {
    pub fn new(patterns: &[String]) -> Self {
        Self { patterns: patterns.iter().filter_map(|pattern| Pattern::new(pattern)).collect() }
    }

    /// What a line (its colours stripped) says of a call, by the first pattern that finds one in it.
    pub fn read(&self, line: &str) -> Option<Said> {
        self.patterns.iter().find_map(|pattern| pattern.read(line))
    }
}

#[cfg(test)]
#[path = "client_lines_tests.rs"]
mod tests;
