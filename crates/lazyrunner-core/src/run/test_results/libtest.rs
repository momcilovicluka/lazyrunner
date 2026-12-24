//! `cargo test`'s own output: libtest's lines (`test cart::tests::adds ... ok`), its failure blocks and its summary,
//! once per test program, and cargo's lines around them naming the program. libtest has no other format outside
//! nightly.
//!
//! cargo names the programs on stderr and they print on stdout, so the text is both, in the order they came. It holds
//! no test's time.

use std::collections::{HashMap, HashSet};

use super::{Report, UNFINISHED, first_reason, full_name, joined, whole};
use crate::output::strip_ansi;
use crate::run::suites::{Outcome, TestResult};

/// What libtest says of a test after its name: what it expects of it.
const MODES: [&str; 3] = [" - should panic", " - compile fail", " - compile"];
/// libtest's and std's hints on seeing more of a backtrace, which say nothing about the failure.
const HINTS: [&str; 2] = ["note: run with `RUST_BACKTRACE", "note: Some details are omitted"];
const BACKTRACE: &str = "stack backtrace:";
const FAILURES: &str = "failures:";
const SUMMARY: &str = "test result: ";
/// What a whole summary has, whatever its version of libtest.
const COUNTED: &str = " filtered out";
/// cargo's line about a program that ended with an exit code other than 0.
const PROGRAM_FAILED: &str = "error: test failed";
/// cargo's closing line when it ran every program whatever failed (`error: 2 targets failed:`).
const ALL_RAN: &str = " failed:";
const ENDED_BADLY: &str = "process didn't exit successfully";

/// What `cargo test` printed (stdout and stderr together): each test by its program's name and its own, a test
/// program that never got to its summary as one failed test. An error when it ran no test program: it didn't build.
///
/// Where a program ended before its summary, or the text stops, [`Report::broke_off`] says so - also when a test
/// ended it with exit code 0, which cargo takes for a pass.
pub fn read_libtest(text: &str) -> Result<Report, String> {
    let text = strip_ansi(text);
    let mut reader = Reader::default();
    for line in text.lines() {
        reader.read(line);
    }
    reader.finish(&text)
}

/// Where in a test program's output a line is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// The tests, one per line.
    Tests,
    /// What the failed tests printed, a block for each.
    Blocks,
    /// The failed tests' names, before the summary.
    Names,
}

/// A test program's run: from `running 3 tests` to its summary.
struct Program<'a> {
    name: &'a str,
    /// cargo named it before it ran; else its name may still come.
    named: bool,
    expected: usize,
    part: Part,
    tests: Vec<TestResult>,
    by_name: HashMap<&'a str, usize>,
    /// A test whose name came without its result: its own output, uncaptured, comes first.
    pending: Option<&'a str>,
    /// Lines that are no result: what the tests printed uncaptured, and what cargo said of the program's end.
    said: Vec<&'a str>,
    /// The threads whose panics are among them.
    panicked: HashSet<&'a str>,
    /// The failed test whose block is being read, and its lines.
    block: Option<(usize, Vec<&'a str>)>,
}

#[derive(Default)]
struct Reader<'a> {
    done: Vec<TestResult>,
    seconds: Option<f64>,
    broke: Vec<String>,
    programs: usize,
    /// The last program cargo named, and whether it has printed anything of libtest's.
    header: Option<&'a str>,
    unused: bool,
    /// cargo's lines since it named a program that printed nothing yet.
    since: Vec<&'a str>,
    program: Option<Program<'a>>,
}

impl<'a> Reader<'a> {
    fn read(&mut self, line: &'a str) {
        let in_block = self.program.as_ref().is_some_and(|program| program.part == Part::Blocks);
        if !in_block && let Some(name) = program_name(line) {
            self.name_program(name);
            return;
        }
        if !in_block && let Some(expected) = running(line) {
            self.start(expected);
            return;
        }
        let Some(program) = &mut self.program else {
            if self.unused {
                self.since.push(line);
            }
            return;
        };
        if program.part != Part::Blocks && line.starts_with(SUMMARY) && line.contains(COUNTED) {
            self.summarise(line);
            return;
        }
        program.read(line);
    }

    /// cargo names the program it runs next - or the one that runs already, when its line comes late.
    fn name_program(&mut self, name: &'a str) {
        if let Some(program) = self.program.as_mut().filter(|program| !program.named) {
            (program.name, program.named) = (name, true);
            self.header = Some(name);
            return;
        }
        self.break_off();
        self.leave_unused();
        (self.header, self.unused) = (Some(name), true);
    }

    fn start(&mut self, expected: usize) {
        self.break_off();
        self.programs += 1;
        let named = std::mem::take(&mut self.unused);
        self.since.clear();
        self.program = Some(Program {
            name: self.header.unwrap_or_default(),
            named,
            expected,
            part: Part::Tests,
            tests: Vec::new(),
            by_name: HashMap::new(),
            pending: None,
            said: Vec::new(),
            panicked: HashSet::new(),
            block: None,
        });
    }

    /// The program got to its summary: every test of it finished.
    fn summarise(&mut self, line: &str) {
        let Some(mut program) = self.program.take() else { return };
        program.settle_pending(Outcome::Passed);
        let failed = line[SUMMARY.len()..].starts_with("FAILED");
        if failed && program.tests.iter().all(|test| test.outcome != Outcome::Failed) {
            let said = joined(program.said.iter().copied());
            program.tests.push(whole(program.label(), line.to_string(), said));
        }
        if program.tests.is_empty() && program.expected > 0 {
            self.broke.push(format!("{} doesn't say which tests it ran", program.label()));
        }
        let seconds = line.rsplit_once("finished in ").and_then(|(_, took)| took.trim_end_matches('s').parse().ok());
        self.seconds = seconds.map(|seconds: f64| seconds + self.seconds.unwrap_or_default()).or(self.seconds);
        self.done.extend(program.into_tests());
    }

    /// The program being read, if there is one, ended before its summary.
    fn break_off(&mut self) {
        let Some(mut program) = self.program.take() else { return };
        program.close_block();
        let finished = program.tests.len();
        let unfinished = program.pending.is_some();
        program.settle_pending(Outcome::Failed);
        if let Some(test) = program.tests.last_mut().filter(|_| unfinished) {
            test.message = joined([UNFINISHED, test.message.as_str()]);
        }
        let ending = ending(&program.said);
        let why = format!("{} ended after {finished} of its {} tests{ending}", program.label(), program.expected);
        let said = joined(program.said.iter().copied());
        program.tests.push(whole(program.label(), why.clone(), said));
        self.broke.push(why);
        self.done.extend(program.into_tests());
    }

    /// A program cargo named that printed nothing of libtest's: one that didn't start, when cargo says it failed.
    fn leave_unused(&mut self) {
        let since = std::mem::take(&mut self.since);
        let name = self.header.filter(|_| std::mem::take(&mut self.unused));
        let Some(name) = name.filter(|_| since.iter().any(|line| line.starts_with(PROGRAM_FAILED))) else { return };
        let why = format!("{name} ended before its first test{}", ending(&since));
        self.done.push(whole(name, why.clone(), joined(since)));
        self.broke.push(why);
    }

    fn finish(mut self, text: &str) -> Result<Report, String> {
        if self.programs == 0 && self.header.is_none() {
            return Err(build_error(text));
        }
        self.break_off();
        let last = self.header.filter(|_| self.unused);
        let known = self.broke.len();
        self.leave_unused();
        if let Some(name) = last.filter(|_| self.broke.len() == known) {
            self.broke.push(format!("{name} left no results to read"));
        }
        if self.broke.is_empty() && stopped_early(text) {
            self.broke
                .push("cargo stopped at the first test program that failed (--no-fail-fast runs them all)".into());
        }
        Ok(Report { tests: self.done, seconds: self.seconds, broke_off: first_reason(self.broke) })
    }
}

impl<'a> Program<'a> {
    fn label(&self) -> &'a str {
        if self.name.is_empty() { "the test program" } else { self.name }
    }

    fn read(&mut self, line: &'a str) {
        match self.part {
            Part::Tests => self.read_test(line),
            Part::Blocks => self.read_block(line),
            Part::Names => self.read_name(line),
        }
    }

    fn read_test(&mut self, line: &'a str) {
        if line == FAILURES {
            self.part = Part::Blocks;
            return;
        }
        if self.pending.is_some()
            && let Some((outcome, why)) = outcome_of(line)
        {
            self.settle(outcome, why);
            return;
        }
        let Some((name, result)) = line.strip_prefix("test ").and_then(|rest| rest.split_once(" ... ")) else {
            self.say(line);
            return;
        };
        self.settle_pending(Outcome::Passed);
        self.pending = Some(without_mode(name));
        match outcome_of(result) {
            Some((outcome, why)) => self.settle(outcome, why),
            None => self.say(result),
        }
    }

    /// The pending test's result.
    fn settle(&mut self, outcome: Outcome, why: &str) {
        let Some(name) = self.pending.take() else { return };
        let mut test =
            TestResult { name: name.to_string(), outcome, ms: 0.0, message: why.to_string(), stack: String::new() };
        if outcome == Outcome::Failed {
            // Its block, when its output was captured, says it better.
            (test.message, test.stack) = failure_parts(&self.said_by(name));
        }
        self.by_name.insert(name, self.tests.len());
        self.tests.push(test);
    }

    /// The pending test, if there is one, when nothing said how it went.
    fn settle_pending(&mut self, outcome: Outcome) {
        self.settle(outcome, "");
    }

    /// What a test whose output isn't captured printed, when its panic is in it: all that came since the last failure.
    fn said_by(&mut self, name: &str) -> Vec<&'a str> {
        if !self.panicked.contains(name) {
            return Vec::new();
        }
        self.panicked.clear();
        std::mem::take(&mut self.said)
    }

    fn say(&mut self, line: &'a str) {
        self.panicked.extend(panicking(line));
        self.said.push(line);
    }

    fn read_block(&mut self, line: &'a str) {
        if line == FAILURES {
            self.close_block();
            self.part = Part::Names;
        } else if let Some(test) = self.block_of(line) {
            self.close_block();
            self.block = Some((test, Vec::new()));
        } else if let Some((_, lines)) = &mut self.block {
            lines.push(line);
        }
    }

    fn read_name(&mut self, line: &'a str) {
        if let Some(test) = self.block_of(line) {
            // The list was a failed test's own output.
            self.part = Part::Blocks;
            self.block = Some((test, Vec::new()));
            return;
        }
        let Some(name) = line.strip_prefix("    ") else { return };
        if self.pending == Some(name) {
            self.settle_pending(Outcome::Failed);
        } else if let Some(&test) = self.by_name.get(name) {
            self.tests[test].outcome = Outcome::Failed;
        }
    }

    /// The failed test whose block a line starts (`---- cart::tests::totals stdout ----`).
    fn block_of(&self, line: &str) -> Option<usize> {
        let name = line.strip_prefix("---- ")?.strip_suffix(" stdout ----")?;
        self.by_name.get(name).copied().filter(|&test| self.tests[test].outcome == Outcome::Failed)
    }

    fn close_block(&mut self) {
        let Some((test, lines)) = self.block.take() else { return };
        let test = &mut self.tests[test];
        let (message, stack) = failure_parts(&lines);
        let place = doc_place(&test.name).unwrap_or_default();
        (test.message, test.stack) = (message, joined([place.as_str(), stack.as_str()]));
    }

    fn into_tests(self) -> impl Iterator<Item = TestResult> {
        let group = self.name;
        self.tests.into_iter().map(move |test| match test.name.ends_with(super::WHOLE_FILE) {
            true => test,
            false => TestResult { name: full_name(group, &test.name), ..test },
        })
    }
}

/// Whether cargo left out the programs after one that failed, which it does unless it's told not to.
fn stopped_early(text: &str) -> bool {
    let errors = || text.lines().filter(|line| line.starts_with("error: "));
    errors().any(|line| line.starts_with(PROGRAM_FAILED)) && !errors().any(|line| line.ends_with(ALL_RAN))
}

/// The program cargo says it runs: `Running tests/orders.rs (target/debug/deps/orders-8b19e88f29b18b4a)`, by its
/// file without its hash; `Doc-tests shop`.
fn program_name(line: &str) -> Option<&str> {
    let line = line.strip_prefix("   ")?.trim();
    if let Some(name) = line.strip_prefix("Doc-tests ") {
        return Some(name);
    }
    let (_, path) = line.strip_prefix("Running ")?.strip_suffix(')')?.rsplit_once(" (")?;
    let file = path.rsplit(['/', '\\']).next()?;
    let file = file.strip_suffix(".exe").unwrap_or(file);
    Some(file.rsplit_once('-').map_or(file, |(name, _)| name))
}

/// How many tests a program is about to run (`running 3 tests`).
fn running(line: &str) -> Option<usize> {
    let count = line.strip_prefix("running ")?;
    count.strip_suffix(" tests").or_else(|| count.strip_suffix(" test"))?.parse().ok()
}

/// A result as libtest says it, and why a test is ignored when it says that too.
fn outcome_of(result: &str) -> Option<(Outcome, &str)> {
    match result {
        "ok" => Some((Outcome::Passed, "")),
        "FAILED" => Some((Outcome::Failed, "")),
        "ignored" => Some((Outcome::Skipped, "")),
        _ => result.strip_prefix("ignored, ").map(|why| (Outcome::Skipped, why)),
    }
}

fn without_mode(name: &str) -> &str {
    MODES.iter().find_map(|mode| name.strip_suffix(mode)).unwrap_or(name)
}

/// The thread a panic's first line names - a test's runs under the test's name.
fn panicking(line: &str) -> Option<&str> {
    let (thread, rest) = line.strip_prefix("thread '")?.split_once('\'')?;
    rest.contains(" panicked at ").then_some(thread)
}

/// A failure's message - what its panic said, else all it printed - and its stack: the panic's place, its backtrace,
/// then what else it printed.
pub(super) fn failure_parts(lines: &[&str]) -> (String, String) {
    let lines: Vec<&str> =
        lines.iter().copied().filter(|line| !HINTS.iter().any(|hint| line.starts_with(hint))).collect();
    let Some(panic) = lines.iter().position(|line| panicking(line).is_some()) else {
        return (lines.join("\n").trim().to_string(), String::new());
    };
    // Before Rust 1.73 the message was in the panic's own line, before its place.
    let own_line = lines[panic].ends_with(':');
    let start = if own_line { panic + 1 } else { panic };
    let over = |line: &&str| **line == *BACKTRACE || panicking(line).is_some();
    let end = lines[panic + 1..].iter().position(over).map_or(lines.len(), |at| panic + 1 + at);
    let message = lines[start..end].join("\n").trim().to_string();
    let place = if own_line { lines[panic] } else { "" };
    let (rest, before) = (lines[end..].join("\n"), lines[..panic].join("\n"));
    (message, joined([place, rest.as_str(), before.as_str()]))
}

/// A doc test's place, from its name (`src/lib.rs - add (line 9)`): its panic names only the file rustdoc made of it.
fn doc_place(name: &str) -> Option<String> {
    let (file, rest) = name.split_once(" - ")?;
    let line = rest.strip_suffix(')')?.rsplit_once("(line ")?.1;
    Some(format!("{file}:{line}"))
}

/// How cargo says a program ended: ` (exit code: 0xc00000fd, STATUS_STACK_OVERFLOW)`.
fn ending(said: &[&str]) -> String {
    let line = said.iter().rev().find(|line| line.trim_start().starts_with(ENDED_BADLY));
    line.and_then(|line| line.rfind(" (").map(|at| line[at..].to_string())).unwrap_or_default()
}

/// Why there's no test program in the output: the compiler's first error and its place.
fn build_error(text: &str) -> String {
    let mut lines = text.lines().skip_while(|line| !line.starts_with("error"));
    let Some(error) = lines.next() else { return "no test results in cargo's output".to_string() };
    let place = lines.take_while(|line| !line.is_empty()).find_map(|line| line.trim_start().strip_prefix("--> "));
    let place = place.map_or(String::new(), |place| format!(" ({place})"));
    format!("it didn't build: {error}{place}")
}

#[cfg(test)]
#[path = "libtest_tests.rs"]
mod tests;
