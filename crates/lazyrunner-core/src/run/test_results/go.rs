//! `go test -json`'s events: a line of JSON for each thing a package or one of its tests did, those of packages that
//! run side by side mixed. Lines that are no event (what the go command says itself; before Go 1.24, the compiler's
//! errors) may stand between them.

use std::collections::HashMap;

use serde::Deserialize;

use super::{Report, UNFINISHED, first_reason, full_name, joined, whole};
use crate::output::strip_ansi;
use crate::run::suites::{Outcome, TestResult};

/// How Go's own lines in a test's output start: they say what its events say.
const FRAMES: [&str; 7] = ["=== RUN", "=== PAUSE", "=== CONT", "=== NAME", "--- PASS: ", "--- FAIL: ", "--- SKIP: "];
/// A package's own last line when it failed, as text.
const PACKAGE_FAILED: &str = "FAIL\t";
/// What that line says of a package that never ran: it doesn't compile, or what it imports isn't there.
const NOT_BUILT: [&str; 2] = ["[build failed]", "[setup failed]"];
/// A panic, or the time that was up: Go ends the package there.
const PANIC: &str = "panic: ";
/// What Go puts before a line a test logs.
const LOG_INDENT: usize = 4;

/// A line of `go test -json` (`go doc test2json`), or of the build before it (`go help buildjson`).
#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Event {
    time: Option<String>,
    action: String,
    package: String,
    test: String,
    elapsed: f64,
    output: String,
    import_path: String,
    failed_build: String,
}

/// What `go test -json` printed (stderr too, for the lines about a build before Go 1.24): each test and subtest by
/// its package's name and its own, a package that didn't build or failed outside its tests as one failed test. An
/// error when there's no event in it.
///
/// Where a package ended before its tests did, or the text stops before a package's end, [`Report::broke_off`] says
/// so; a test that started and has no result failed.
pub fn read_go_json(text: &str) -> Result<Report, String> {
    let mut run = Run::default();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let event = serde_json::from_str::<Event>(line);
        run.cut = event.is_err() && line.starts_with('{');
        match event {
            Ok(event) if !event.action.is_empty() => run.event(event),
            _ => run.text(line),
        }
    }
    run.finish()
}

/// What a line of a run going on is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Printed {
    /// A test ended.
    Finished,
    /// What a test, a package or the compiler printed.
    Output(String),
    /// Another event.
    Other,
    /// No event.
    Not,
}

/// What `line` of a `go test -json` is, for a run going on.
pub fn printed(line: &str) -> Printed {
    let Some(event) = serde_json::from_str::<Event>(line).ok().filter(|event| !event.action.is_empty()) else {
        return Printed::Not;
    };
    match event.action.as_str() {
        "pass" | "fail" | "skip" if !event.test.is_empty() => Printed::Finished,
        "output" | "build-output" => Printed::Output(event.output),
        _ => Printed::Other,
    }
}

struct Test {
    package: usize,
    name: String,
    outcome: Option<Outcome>,
    ms: f64,
    output: String,
}

#[derive(Default)]
struct Package {
    name: String,
    outcome: Option<Outcome>,
    output: String,
    /// The package whose build failed: itself, or one it imports.
    failed_build: String,
}

#[derive(Default)]
struct Run {
    tests: Vec<Test>,
    /// Each test's last run, by its package and name.
    by_name: HashMap<(usize, String), usize>,
    packages: Vec<Package>,
    by_path: HashMap<String, usize>,
    /// The compiler's lines, by the package they're about.
    builds: HashMap<String, String>,
    /// The package the compiler's lines are about, when they come as text.
    building: Option<String>,
    times: Option<(String, String)>,
    first_text: Option<String>,
    /// The last line starts as an event and isn't a whole one.
    cut: bool,
}

impl Run {
    fn event(&mut self, event: Event) {
        if let Some(time) = event.time {
            let first = self.times.take().map_or_else(|| time.clone(), |(first, _)| first);
            self.times = Some((first, time));
        }
        if event.action == "build-output" {
            let build = self.builds.entry(built_package(&event.import_path).to_string()).or_default();
            if !event.output.starts_with("# ") {
                build.push_str(&event.output);
            }
        }
        if event.package.is_empty() {
            return;
        }
        let package = self.package(&event.package);
        let outcome = match event.action.as_str() {
            "pass" | "bench" => Some(Outcome::Passed),
            "fail" => Some(Outcome::Failed),
            "skip" => Some(Outcome::Skipped),
            _ => None,
        };
        if event.test.is_empty() {
            let package = &mut self.packages[package];
            package.output.push_str(&event.output);
            package.outcome = outcome.or(package.outcome);
            package.failed_build.push_str(built_package(&event.failed_build));
            return;
        }
        let test = self.test(package, event.test, event.action == "run");
        let test = &mut self.tests[test];
        test.output.push_str(&event.output);
        if outcome.is_some() {
            (test.outcome, test.ms) = (outcome, event.elapsed * 1000.0);
        }
        if test.outcome == Some(Outcome::Passed) {
            test.output = String::new();
        }
    }

    /// A line that is no event: the compiler's, under the package it names (`# shop/cart [shop/cart.test]`), or the
    /// end of a package that didn't build.
    fn text(&mut self, line: &str) {
        if let Some(path) = line.strip_prefix("# ") {
            self.building = Some(built_package(path).to_string());
        } else if let Some(failed) = line.strip_prefix(PACKAGE_FAILED) {
            self.building = None;
            let package = self.package(failed.split_whitespace().next().unwrap_or_default());
            self.packages[package].outcome = Some(Outcome::Failed);
            self.packages[package].output.push_str(line);
        } else if let Some(path) = &self.building {
            let build = self.builds.entry(path.clone()).or_default();
            build.push_str(line);
            build.push('\n');
        }
        self.first_text.get_or_insert_with(|| line.trim().to_string());
    }

    fn package(&mut self, path: &str) -> usize {
        if let Some(&known) = self.by_path.get(path) {
            return known;
        }
        self.packages.push(Package { name: path.to_string(), ..Package::default() });
        self.by_path.insert(path.to_string(), self.packages.len() - 1);
        self.packages.len() - 1
    }

    /// The test an event is about; one that `starts` again (`-count 2`) is a result of its own.
    fn test(&mut self, package: usize, name: String, starts: bool) -> usize {
        let key = (package, name);
        let known = self.by_name.get(&key).copied();
        if let Some(known) = known.filter(|&known| !starts || self.tests[known].outcome.is_none()) {
            return known;
        }
        let test = Test { package, name: key.1.clone(), outcome: None, ms: 0.0, output: String::new() };
        self.tests.push(test);
        self.by_name.insert(key, self.tests.len() - 1);
        self.tests.len() - 1
    }

    fn finish(self) -> Result<Report, String> {
        if self.packages.is_empty() {
            let said = self.first_text.map_or(String::new(), |line| format!(": {line}"));
            return Err(format!("no go test events{said}"));
        }
        let mut endings: Vec<Ending> = vec![Ending::default(); self.packages.len()];
        let mut tests: Vec<TestResult> = Vec::with_capacity(self.tests.len());
        for test in &self.tests {
            let ending = &mut endings[test.package];
            let result = test.result(&self.packages[test.package]);
            ending.failed |= result.outcome == Outcome::Failed;
            ending.early |= result.message.lines().any(|line| line == UNFINISHED || line.starts_with(PANIC));
            tests.push(result);
        }
        let mut broke = Vec::new();
        for (package, ending) in self.packages.iter().zip(endings) {
            let Some(why) = package.broke_off(ending) else { continue };
            if package.outcome == Some(Outcome::Failed) && !ending.failed {
                tests.push(package.as_test(&why, &self.builds));
            }
            broke.push(why);
        }
        if self.cut {
            broke.push("the results stop halfway".to_string());
        }
        let seconds = self.times.and_then(|(first, last)| seconds_between(&first, &last));
        Ok(Report { tests, seconds, broke_off: first_reason(broke) })
    }
}

/// What a package's tests say about how it ended.
#[derive(Clone, Copy, Default)]
struct Ending {
    /// One of them failed.
    failed: bool,
    /// One of them panicked, or has no result.
    early: bool,
}

impl Test {
    fn result(&self, package: &Package) -> TestResult {
        // A benchmark says nothing of how it went, unless it failed or logged something.
        let benchmark = self.name.starts_with("Benchmark") && package.outcome == Some(Outcome::Passed);
        let outcome = self.outcome.or(benchmark.then_some(Outcome::Passed));
        let (message, stack) = match outcome {
            Some(Outcome::Passed) => (String::new(), String::new()),
            _ => failure_parts(&self.output),
        };
        let message = if outcome.is_none() { joined([UNFINISHED, message.as_str()]) } else { message };
        let outcome = outcome.unwrap_or(Outcome::Failed);
        TestResult { name: full_name(&package.name, &self.name), outcome, ms: self.ms, message, stack }
    }
}

impl Package {
    /// Why its tests aren't all of its results, when they aren't.
    fn broke_off(&self, ending: Ending) -> Option<String> {
        let name = &self.name;
        match self.outcome {
            None => Some(format!("the results stop before {name} was done")),
            Some(Outcome::Failed) if self.not_built() => Some(format!("{name} didn't build")),
            Some(Outcome::Failed) if !ending.failed => Some(format!("{name} failed outside its tests")),
            Some(_) => ending.early.then(|| format!("{name} ended before its tests were done")),
        }
    }

    fn not_built(&self) -> bool {
        !self.failed_build.is_empty() || NOT_BUILT.iter().any(|sign| self.output.contains(sign))
    }

    /// The package as one failed test: the compiler's lines, else what it printed.
    fn as_test(&self, why: &str, builds: &HashMap<String, String>) -> TestResult {
        let build = builds.get(&self.failed_build).or_else(|| builds.get(&self.name));
        let (message, stack) = failure_parts(build.filter(|_| self.not_built()).unwrap_or(&self.output));
        whole(&self.name, if message.is_empty() { why.to_string() } else { message }, stack)
    }
}

/// The package a build is of: a package's own (`shop/db`), or the one whose tests it is for
/// (`shop/cart_test [shop/cart.test]`).
fn built_package(path: &str) -> &str {
    let tested = path.split_once(" [").and_then(|(_, tested)| tested.strip_suffix(".test]"));
    tested.unwrap_or(path)
}

/// A failure's message - what the test logged, or its panic - and its stack, from the first goroutine's on.
fn failure_parts(output: &str) -> (String, String) {
    let output = strip_ansi(output);
    let own = |line: &&str| {
        let start = line.trim_start();
        !FRAMES.iter().any(|frame| start.starts_with(frame)) && *line != "FAIL" && !line.starts_with(PACKAGE_FAILED)
    };
    let lines: Vec<&str> = output.lines().filter(own).collect();
    let is_stack = |line: &&str| line.starts_with("goroutine ") && line.ends_with("]:");
    let (message, stack) = lines.split_at(lines.iter().position(is_stack).unwrap_or(lines.len()));
    let message: Vec<&str> = message.iter().map(|line| without_indent(line)).collect();
    (message.join("\n").trim().to_string(), stack.join("\n").trim().to_string())
}

fn without_indent(line: &str) -> &str {
    let spaces = line.bytes().take(LOG_INDENT).take_while(|&byte| byte == b' ').count();
    &line[spaces..]
}

fn seconds_between(first: &str, last: &str) -> Option<f64> {
    let (first, last) = (first.parse::<jiff::Timestamp>().ok()?, last.parse::<jiff::Timestamp>().ok()?);
    Some((last.duration_since(first).as_millis() as f64 / 1000.0).max(0.0))
}

#[cfg(test)]
#[path = "go_tests.rs"]
mod tests;
