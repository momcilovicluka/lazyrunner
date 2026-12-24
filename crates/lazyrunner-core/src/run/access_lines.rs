//! A command app's requests from its access lines (#91): uvicorn's `"GET /orders HTTP/1.1" 200`, gin's, slog's or
//! tracing's `method=GET path=/orders status=200 latency=12ms` - each line one of the app's `"requests"` patterns finds
//! a `method`, a `path` and a `status` in. Its time is what the line says; one that says none has none.

use regex::Regex;

use super::requests::{Finished, Source, outside, path_of, served};

/// The groups a pattern must have.
pub const NEEDED: [&str; 3] = [METHOD, PATH, STATUS];
const METHOD: &str = "method";
const PATH: &str = "path";
const STATUS: &str = "status";
/// The groups that hold how long it took, each named for the unit of a number without one, in ms.
pub const TIMES: [(&str, f64); 4] = [("ms", 1.0), ("s", 1000.0), ("us", 0.001), ("ns", 0.000_001)];
/// The units a time is written with, in ms: Go's and Rust's durations, with either of Unicode's two micro signs.
const UNITS: [(&str, f64); 8] = [
    ("ms", 1.0),
    ("s", 1000.0),
    ("µs", 0.001),
    ("μs", 0.001),
    ("us", 0.001),
    ("ns", 0.000_001),
    ("m", 60_000.0),
    ("h", 3_600_000.0),
];
pub(super) const STATUSES: std::ops::RangeInclusive<u16> = 100..=599;

/// One pattern and where its groups are.
#[derive(Debug)]
struct Pattern {
    regex: Regex,
    needed: [usize; 3],
    /// Its time groups, each with its unit in ms.
    times: Vec<(usize, f64)>,
}

impl Pattern {
    fn new(pattern: &str) -> Option<Self> {
        let regex = Regex::new(pattern).ok()?;
        let group = |name: &str| regex.capture_names().position(|known| known == Some(name));
        let needed = [group(METHOD)?, group(PATH)?, group(STATUS)?];
        let times = TIMES.iter().filter_map(|(name, unit)| Some((group(name)?, *unit))).collect();
        Some(Self { regex, needed, times })
    }

    /// The request a line says: its groups can be in one match, or each in one of its own - so a pattern of
    /// alternatives reads a structured log's fields in whatever order they come. A field's first value counts.
    fn read(&self, line: &str) -> Option<Finished> {
        let mut said: [Option<&str>; 3] = [None; 3];
        let mut ms = None;
        for found in self.regex.captures_iter(line) {
            for (value, group) in said.iter_mut().zip(self.needed) {
                *value = value.or_else(|| found.get(group).map(|text| text.as_str()));
            }
            let time = || self.times.iter().find_map(|(group, unit)| millis(found.get(*group)?.as_str(), *unit));
            ms = ms.or_else(time);
        }
        let [Some(method), Some(url), Some(status)] = said else { return None };
        Some(Finished {
            method: method.to_uppercase(),
            path: path_of(url),
            status: status.parse().ok().filter(|status| STATUSES.contains(status))?,
            ms,
            outside: outside(url),
            served: served(url),
            source: Source::AccessLine,
            ..Finished::default()
        })
    }
}

/// An app's patterns, in the order its profile has them.
#[derive(Debug, Default)]
pub struct AccessLines {
    patterns: Vec<Pattern>,
}

impl AccessLines {
    pub fn new(patterns: &[String]) -> Self {
        Self { patterns: patterns.iter().filter_map(|pattern| Pattern::new(pattern)).collect() }
    }

    /// The request a line (its colours stripped) says was served, by the first pattern that finds one in it.
    pub fn read(&self, line: &str) -> Option<Finished> {
        self.patterns.iter().find_map(|pattern| pattern.read(line))
    }
}

/// A time as a line writes it, in ms: `12.345ms`, `1.2s`, `350µs`, `0 ms`, Go's `1m2.5s`; a number alone is in `bare`s.
pub(super) fn millis(text: &str, bare: f64) -> Option<f64> {
    let mut rest = text.trim();
    if let Ok(number) = rest.parse::<f64>() {
        return Some(number * bare).filter(|ms| ms.is_finite() && *ms >= 0.0);
    }
    let mut total = 0.0;
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit() && c != '.')?;
        let (number, after) = rest.split_at(digits);
        let after = after.trim_start();
        let end = after.find(|c: char| !c.is_alphabetic()).unwrap_or(after.len());
        let (_, unit) = UNITS.iter().find(|(name, _)| *name == &after[..end])?;
        total += number.parse::<f64>().ok()? * unit;
        rest = after[end..].trim_start();
    }
    Some(total)
}

#[cfg(test)]
#[path = "access_lines_tests.rs"]
mod tests;
