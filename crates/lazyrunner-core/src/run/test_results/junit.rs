//! JUnit XML, as pytest (`--junitxml`), cargo-nextest, Maven Surefire and Gradle write it: suites, in one another or
//! not, of `<testcase>`s with what went wrong inside. There's no standard; what they share is read here.
//!
//! All of them write a file once its tests are done, so a run that broke off leaves none, or one cut short, which
//! isn't XML - or, where each class has its own file (Surefire, Gradle), only the files of the classes before.

use roxmltree::Node;

use super::{Report, first_reason, full_name, joined, libtest, whole, xml};
use crate::output::strip_ansi;
use crate::run::suites::{Outcome, TestResult};

const SUITES: &str = "testsuites";
const SUITE: &str = "testsuite";
const CASE: &str = "testcase";
/// What makes a test a failed one.
const PROBLEMS: [&str; 2] = ["failure", "error"];
/// Tries that failed of a test that was tried again: what the last one said counts.
const TRIES: [&str; 4] = ["flakyFailure", "flakyError", "rerunFailure", "rerunError"];
const SKIPPED: &str = "skipped";
/// A test's own output, what it says of an error first.
const OUTPUTS: [&str; 2] = ["system-err", "system-out"];
/// pytest's message for a test file it couldn't load.
const NOT_COLLECTED: &str = "collection failure";
/// What Surefire and Gradle call what failed around a class's tests, before them (`@BeforeAll`, `@BeforeClass`) or
/// after (`@AfterAll`): no test's own name.
const OF_ITS_CLASS: [&str; 3] = ["initializationError", "executionError", "classMethod"];
/// A JUnit file: each test by its class's name and its own; a test file (pytest) or class (Surefire) that failed
/// before its tests as one failed test. A failure's message is its message, its stack the text under it.
///
/// An error when it isn't a whole JUnit file, which is how a run that broke off while writing it looks. A suite that
/// counts tests or failures and names none is in [`Report::broke_off`].
pub fn read_junit(text: &str) -> Result<Report, String> {
    let document = xml::parse(text).map_err(|why| format!("not a JUnit file ({why})"))?;
    let root = document.root_element();
    let suites: Vec<Node> = match root.tag_name().name() {
        SUITE => vec![root],
        SUITES => root.children().filter(|child| child.has_tag_name(SUITE)).collect(),
        other => return Err(format!("not a JUnit file (it's a <{other}>)")),
    };
    let tests = root.descendants().filter(|node| node.has_tag_name(CASE)).map(test).collect();
    let seconds =
        seconds(root).or_else(|| suites.iter().filter_map(|suite| self::seconds(*suite)).reduce(|a, b| a + b));
    let broke_off = first_reason(suites.into_iter().filter_map(unnamed).collect());
    Ok(Report { tests, seconds, broke_off })
}

/// The JUnit files of one run (Surefire and Gradle write one per class), each with its name: their tests in the
/// files' order, their times added up. An error when none can be read; when only some can't,
/// [`Report::broke_off`] names the first.
///
/// A class whose test process crashed has no file, which these can't say; a file left from an earlier run reads as
/// this run's. So the caller empties the folder before the run, and takes an exit code other than 0 without a failed
/// test for a run that broke off.
pub fn read_junit_files<'a>(files: impl IntoIterator<Item = (&'a str, &'a str)>) -> Result<Report, String> {
    let mut run: Option<Report> = None;
    let mut broke = Vec::new();
    for (name, text) in files {
        match read_junit(text) {
            Ok(report) => {
                let run = run.get_or_insert_default();
                run.tests.extend(report.tests);
                run.seconds = report.seconds.map(|more| more + run.seconds.unwrap_or_default()).or(run.seconds);
                broke.extend(report.broke_off);
            }
            Err(error) => broke.push(format!("{name}: {error}")),
        }
    }
    match run {
        Some(run) => Ok(Report { broke_off: first_reason(broke), ..run }),
        None => Err(first_reason(broke).unwrap_or_else(|| "no JUnit files".to_string())),
    }
}

fn test(case: Node) -> TestResult {
    let (class, name) = (case.attribute("classname").unwrap_or_default(), case.attribute("name").unwrap_or_default());
    let problems: Vec<Node> = named(case, &PROBLEMS).collect();
    let ms = seconds(case).unwrap_or_default() * 1000.0;
    if problems.is_empty() {
        let skipped = named(case, &[SKIPPED]).next();
        let outcome = if skipped.is_some() { Outcome::Skipped } else { Outcome::Passed };
        let message = skipped.map(|skipped| problem_parts(skipped).0).unwrap_or_default();
        return TestResult { name: full_name(class, name), outcome, ms, message, stack: String::new() };
    }
    let (messages, stacks): (Vec<String>, Vec<String>) = problems.iter().map(|problem| problem_parts(*problem)).unzip();
    let message = joined(messages.iter().map(String::as_str));
    let mut stack = joined(stacks.iter().map(String::as_str));
    if stack.is_empty() {
        let printed = OUTPUTS.map(|output| named(case, &[output]).next().map(text_of).unwrap_or_default());
        stack = joined(printed.iter().map(String::as_str));
    }
    let not_collected = class.is_empty() && message == NOT_COLLECTED;
    let of_its_class = name.is_empty() || (!class.is_empty() && OF_ITS_CLASS.contains(&name));
    if not_collected || of_its_class {
        return TestResult { ms, ..whole(if of_its_class { class } else { name }, message, stack) };
    }
    TestResult { name: full_name(class, name), outcome: Outcome::Failed, ms, message, stack }
}

/// What a failure says - its message, else its text's first line, else its type - and the rest of its text.
fn problem_parts(problem: Node) -> (String, String) {
    let text = text_of(problem);
    let attribute = |name| problem.attribute(name).map(|value| strip_ansi(value).trim().to_string());
    let kind = attribute("type").unwrap_or_default();
    let Some(message) = attribute("message").filter(|message| !message.is_empty()) else {
        let (first, rest) = text.split_once('\n').unwrap_or((&text, ""));
        let message = if first.is_empty() { kind } else { first.trim_end().to_string() };
        return (message, rest.trim().to_string());
    };
    if message.starts_with("thread '") {
        // nextest's: the panic's first line, which has its place and not what it said.
        return libtest::failure_parts(&text.lines().collect::<Vec<_>>());
    }
    let stack = without_message(&text, &kind, &message).to_string();
    (message, stack)
}

/// A Java stack without its first lines when they only repeat the exception's type and message.
fn without_message<'a>(text: &'a str, kind: &str, message: &str) -> &'a str {
    let rest = text.strip_prefix(kind).map_or(text, |rest| rest.strip_prefix(": ").unwrap_or(rest));
    match rest.strip_prefix(message) {
        Some(rest) if rest.is_empty() || rest.starts_with(['\r', '\n']) => rest.trim(),
        _ => text,
    }
}

/// What a suite counts and doesn't name. Only none at all is a sign: Gradle counts each try of a test tried again,
/// and pytest a test's subtests.
fn unnamed(suite: Node) -> Option<String> {
    let count = |name: &str| suite.attribute(name).and_then(|count| count.trim().parse::<u64>().ok()).unwrap_or(0);
    let has = |names: &[&str]| suite.descendants().any(|node| names.contains(&node.tag_name().name()));
    let (tests, failed) = (count("tests"), count("failures").saturating_add(count("errors")));
    let name = suite.attribute("name").unwrap_or("a suite");
    if failed > 0 && !has(&PROBLEMS) && !has(&TRIES) {
        return Some(format!("{name} counts {failed} failed and names none"));
    }
    (tests > 0 && !has(&[CASE])).then(|| format!("{name} counts {tests} tests and names none"))
}

fn named<'a, 'input>(case: Node<'a, 'input>, names: &[&str]) -> impl Iterator<Item = Node<'a, 'input>> {
    case.children().filter(move |child| names.contains(&child.tag_name().name()))
}

fn text_of(node: Node) -> String {
    strip_ansi(node.text().unwrap_or_default()).trim().to_string()
}

/// An element's time in seconds (Surefire groups its thousands: `1,021.5`).
fn seconds(node: Node) -> Option<f64> {
    let time: f64 = node.attribute("time")?.replace(',', "").trim().parse().ok()?;
    (time.is_finite() && time >= 0.0).then_some(time)
}

#[cfg(test)]
#[path = "junit_tests.rs"]
mod tests;
