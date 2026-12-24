//! A command app's database commands from its own SQL log (#94): SQLAlchemy's `echo`, sqlx's statement log, Hibernate's
//! `org.hibernate.SQL` - each line one of the patterns in its `"database"` finds is one command, with its time when the
//! line says it. How many there were is kept by the second, so a busy app's log costs no more than a quiet one's.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use regex::Regex;

use super::access_lines::{TIMES, millis};
use super::calls::WINDOW;

const SECOND: Duration = Duration::from_secs(1);

/// An app's patterns.
#[derive(Debug, Default)]
pub struct SqlLines {
    patterns: Vec<Regex>,
}

/// A database command, and how long it took when its line says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Command {
    pub ms: Option<f64>,
}

impl SqlLines {
    pub fn new(patterns: &[String]) -> Self {
        Self { patterns: patterns.iter().filter_map(|pattern| Regex::new(pattern).ok()).collect() }
    }

    /// The command a line (its colours stripped) says was run.
    pub fn read(&self, line: &str) -> Option<Command> {
        let found = self.patterns.iter().find_map(|pattern| pattern.captures(line))?;
        let ms = TIMES.iter().find_map(|(name, unit)| millis(found.name(name)?.as_str(), *unit));
        Some(Command { ms })
    }
}

/// Commands together: how many, and - while every one's time is known - their time and the slowest.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sum {
    pub commands: usize,
    /// How many of them said their time.
    timed: usize,
    total_ms: f64,
    slowest_ms: f64,
}

impl Sum {
    fn add(&mut self, other: Self) {
        self.commands += other.commands;
        self.timed += other.timed;
        self.total_ms += other.total_ms;
        self.slowest_ms = self.slowest_ms.max(other.slowest_ms);
    }

    /// Their time together and the slowest's; `None` when one of them didn't say its time.
    pub fn times(&self) -> Option<(f64, f64)> {
        (self.timed == self.commands).then_some((self.total_ms, self.slowest_ms))
    }
}

/// The commands an app's log said, by the second they came in.
#[derive(Debug, Default)]
pub struct Commands {
    seconds: VecDeque<(Instant, Sum)>,
    /// Any was seen since lazyrunner opened: the app logs them.
    pub seen: bool,
}

impl Commands {
    pub fn add(&mut self, command: Command, now: Instant) {
        self.seen = true;
        let timed = usize::from(command.ms.is_some());
        let ms = command.ms.unwrap_or_default();
        let one = Sum { commands: 1, timed, total_ms: ms, slowest_ms: ms };
        while self.seconds.front().is_some_and(|(at, _)| now.saturating_duration_since(*at) > WINDOW) {
            self.seconds.pop_front();
        }
        match self.seconds.back_mut().filter(|(at, _)| now.saturating_duration_since(*at) < SECOND) {
            Some((_, sum)) => sum.add(one),
            None => self.seconds.push_back((now, one)),
        }
    }

    /// Over the last minute.
    pub fn last_minute(&self, now: Instant) -> Sum {
        let mut all = Sum::default();
        for (_, sum) in self.seconds.iter().filter(|(at, _)| now.saturating_duration_since(*at) <= WINDOW) {
            all.add(*sum);
        }
        all
    }
}

#[cfg(test)]
#[path = "sql_lines_tests.rs"]
mod tests;
