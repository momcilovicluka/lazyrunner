//! What Maven and Gradle say around the tests they ran (#108), which their results files don't: a module that wasn't
//! built or reached, a task Gradle left out because nothing changed, a module without the tests asked for. Both end
//! with the same exit code for all of those and for a failed test.

use std::sync::LazyLock;

use regex::Regex;

use super::command_suite::Line;
use crate::profile::tested::Format;

/// The longest reason shown.
const LONGEST: usize = 160;
const MAVEN_SUMMARY: &str = "Reactor Summary";
const MAVEN_SKIPPED: &str = " SKIPPED";
/// Maven's plugins that run tests.
const MAVEN_TESTS: [&str; 2] = ["surefire", "failsafe"];
/// What those say of a run that isn't one with failed tests: its test process ended or hung, or had none to run.
const MAVEN_BROKE: [&str; 4] = ["timeout in the fork", "forked VM", "ExecutionException", "No tests"];
/// What Maven logs of a hung test process also where it's told to carry on.
const MAVEN_TIMEOUT: &str = "There was a timeout in the fork";
const MAVEN_NO_TESTS: &str = "No tests to run.";
const GRADLE_FAILED: &str = "* What went wrong:";
const GRADLE_TESTS_FAILED: &str = "failing tests";
const GRADLE_NONE_ASKED: &str = "No tests found for given includes";
const GRADLE_TASK: &str = "> Task ";
/// What a run says that was asked for tests nothing has.
pub const NONE_FOUND: &str = "none of the tests asked for was found";
const UP_TO_DATE: &str = "UP-TO-DATE";
const FROM_CACHE: &str = "FROM-CACHE";
const NO_SOURCE: &str = "NO-SOURCE";

/// A compiler's error, as Maven (`[ERROR] /shop/CartTest.java:[21,9] cannot find symbol`), Gradle
/// (`/shop/CartTest.java:21: error: cannot find symbol`) and Kotlin (`e: file:///shop/CartTest.kt:21:9 …`) say it.
static COMPILE_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    let place = r"(?P<file>[\w$-]+\.(?:java|kt|kts|groovy|scala)):";
    let error = format!(
        r"(?:^\[ERROR\] .*?{place}\[(?P<line>\d+),\d+\] |{}(?P<line2>\d+): error: |^e: .*?{}(?P<line3>\d+):\d+:? )(?P<why>.+)$",
        place.replace("file", "file2"),
        place.replace("file", "file3")
    );
    Regex::new(&error).expect("a valid pattern")
});
/// `… (default-test) on project cart: There are test failures.`
static MAVEN_GOAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"Failed to execute goal(?: (?P<goal>\S+:\S+)(?: \(\S+\))?)? on project (?P<module>[^:]+):(?P<why>.*)$")
        .expect("a valid pattern")
});
static GRADLE_GOAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Execution failed for task '(?P<task>[^']+)'").expect("a valid pattern"));
/// `[INFO] Tests run: 3, Failures: 0, Errors: 0, Skipped: 0, Time elapsed: 0.05 s -- in com.shop.CartTest`.
static MAVEN_CLASS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"Tests run: (?P<tests>\d+), Failures: (?P<failed>\d+), Errors: (?P<errors>\d+), .*Time elapsed")
        .expect("a valid pattern")
});

/// Why a build says it failed.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Failure {
    /// Tests that failed: the results have them.
    Tests,
    /// A module without any of the tests asked for.
    NoneAsked,
    /// Anything else, which kept tests from running.
    Other(String),
}

/// Why the results a run left aren't all there should be, when they aren't: a module that wasn't built, or that the
/// build didn't get to.
pub fn cut_short(format: Format, lines: &[String]) -> Option<String> {
    let mut reasons: Vec<String> = Vec::new();
    let others = failures(format, lines).into_iter().filter_map(|failure| match failure {
        Failure::Other(why) => Some(why),
        Failure::Tests | Failure::NoneAsked => None,
    });
    let (first, more) = first_and_more(others.collect());
    reasons.extend(first.map(|first| compile_error(lines).unwrap_or(first) + &more));
    match format {
        Format::Surefire => {
            if reasons.is_empty() && lines.iter().any(|line| line.contains(MAVEN_TIMEOUT)) {
                reasons.push("a test process hung until Maven stopped it".into());
            }
            let (first, more) = first_and_more(skipped_modules(lines));
            reasons.extend(first.map(|module| format!("Maven didn't get to {module}{more}")));
        }
        Format::Gradle => {
            let (first, more) = first_and_more(tasks(lines, &[UP_TO_DATE]));
            reasons.extend(first.map(|task| format!("Gradle left out {task}{more}, {UP_TO_DATE}")));
        }
        _ => {}
    }
    (!reasons.is_empty()).then(|| short(&reasons.join("; ")))
}

/// Whether all that failed is that some modules have none of the tests asked for: Gradle fails for each of those,
/// also when another module had them.
pub fn only_none_asked(format: Format, lines: &[String]) -> bool {
    let failures = failures(format, lines);
    !failures.is_empty() && failures.iter().all(|failure| *failure == Failure::NoneAsked)
}

/// What a run that left no results says when Gradle had nothing new to test: its last results are still right.
pub fn unchanged(format: Format, lines: &[String]) -> Option<String> {
    if format != Format::Gradle {
        return None;
    }
    let (first, more) = first_and_more(tasks(lines, &[UP_TO_DATE, FROM_CACHE]));
    first.map(|task| format!("Gradle ran no tests: nothing changed since it last ran {task}{more}"))
}

/// Why a run left no results.
pub fn why(format: Format, lines: &[String]) -> Option<String> {
    let has = |text: &str| lines.iter().any(|line| line.contains(text));
    if only_none_asked(format, lines) {
        return Some(NONE_FOUND.into());
    }
    let nothing = || match format {
        Format::Surefire => has(MAVEN_NO_TESTS).then(|| "Maven found no tests to run".to_string()),
        Format::Gradle => first_and_more(tasks(lines, &[NO_SOURCE])).0.map(|task| format!("{task} has no tests")),
        _ => None,
    };
    let unchanged = || unchanged(format, lines).filter(|_| failures(format, lines).is_empty());
    unchanged().or_else(|| cut_short(format, lines)).or_else(nothing)
}

fn failures(format: Format, lines: &[String]) -> Vec<Failure> {
    let mut found = match format {
        Format::Surefire => lines.iter().filter_map(|line| maven_failure(line)).collect(),
        Format::Gradle => gradle_failures(lines),
        _ => Vec::new(),
    };
    let mut seen: Vec<Failure> = Vec::new();
    found.retain(|failure| {
        let new = !seen.contains(failure);
        seen.push(failure.clone());
        new
    });
    found
}

fn maven_failure(line: &str) -> Option<Failure> {
    let found = MAVEN_GOAL.captures(line)?;
    let why = found["why"].trim();
    let goal = found.name("goal").map_or("", |goal| goal.as_str());
    let ran_tests = MAVEN_TESTS.iter().any(|plugin| goal.contains(plugin));
    if ran_tests && !MAVEN_BROKE.iter().any(|sign| why.contains(sign)) {
        return Some(Failure::Tests);
    }
    let why = why.split(" -> [Help").next().unwrap_or(why);
    Some(Failure::Other(format!("{}: {why}", &found["module"])))
}

/// Each failure's first line, and the one under it, which says why: `> There were failing tests. …`.
fn gradle_failures(lines: &[String]) -> Vec<Failure> {
    let after = |at: usize| lines[at + 1..].iter().map(|line| line.trim()).filter(|line| !line.is_empty()).take(2);
    let wrong = lines.iter().enumerate().filter(|(_, line)| line.trim() == GRADLE_FAILED);
    wrong
        .map(|(at, _)| {
            let said: Vec<&str> = after(at).collect();
            let (what, why) = (said.first().copied().unwrap_or_default(), said.get(1).copied().unwrap_or_default());
            let why = why.strip_prefix("> ").unwrap_or_default();
            match GRADLE_GOAL.captures(what) {
                Some(_) if why.contains(GRADLE_TESTS_FAILED) => Failure::Tests,
                Some(_) if why.starts_with(GRADLE_NONE_ASKED) => Failure::NoneAsked,
                Some(goal) => Failure::Other(format!("{}: {why}", &goal["task"])),
                None => Failure::Other(what.to_string()),
            }
        })
        .collect()
}

/// The first compiler's error: `CartTest.java:21 cannot find symbol`.
fn compile_error(lines: &[String]) -> Option<String> {
    let found = lines.iter().find_map(|line| COMPILE_ERROR.captures(line))?;
    let one = |names: [&str; 3]| names.iter().find_map(|name| found.name(name)).map_or("", |part| part.as_str());
    let (file, line) = (one(["file", "file2", "file3"]), one(["line", "line2", "line3"]));
    Some(format!("{file}:{line} {}", found["why"].trim()))
}

/// The modules Maven's summary says it skipped, as one they need failed.
fn skipped_modules(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .skip_while(|line| !line.contains(MAVEN_SUMMARY))
        .filter_map(|line| line.trim_end().strip_suffix(MAVEN_SKIPPED))
        .map(|line| line.trim_start_matches("[INFO]").trim_end_matches(['.', ' ']).trim().to_string())
        .collect()
}

/// The test tasks Gradle says one of `outcomes` of: `> Task :cart:test UP-TO-DATE`.
fn tasks(lines: &[String], outcomes: &[&str]) -> Vec<String> {
    let is_test = |task: &str| {
        let name = task.rsplit(':').next().unwrap_or(task).to_lowercase();
        name.ends_with("test") && !name.starts_with("clean")
    };
    lines
        .iter()
        .filter_map(|line| line.strip_prefix(GRADLE_TASK)?.trim_end().split_once(' '))
        .filter(|(task, outcome)| is_test(task) && outcomes.contains(outcome))
        .map(|(task, _)| task.to_string())
        .collect()
}

fn first_and_more(all: Vec<String>) -> (Option<String>, String) {
    let more = all.len().saturating_sub(1);
    (all.into_iter().next(), if more == 0 { String::new() } else { format!(" (and {more} more)") })
}

fn short(text: &str) -> String {
    text.chars().take(LONGEST).collect()
}

/// What a line of theirs is to the tests view: Surefire counts a class at a time, Gradle names a test that didn't pass.
pub fn line(text: &str) -> Line {
    const DOWNLOADS: [&str; 3] = ["Downloading from ", "Downloaded from ", "Progress ("];
    const FINISHED: [&str; 2] = [" FAILED", " SKIPPED"];
    let said = text.trim_start_matches("[INFO]").trim();
    if let Some(class) = MAVEN_CLASS.captures(text) {
        let passed = &class["failed"] == "0" && &class["errors"] == "0";
        let tests = class["tests"].parse().unwrap_or_default();
        return Line::Tests { count: tests, shown: (!passed).then(|| text.to_string()) };
    }
    let is_test = text.contains(" > ") && !text.starts_with('>');
    if is_test && text.trim_end().ends_with(" PASSED") {
        return Line::Test { shown: None };
    }
    if is_test && FINISHED.iter().any(|end| text.trim_end().ends_with(end)) {
        return Line::Test { shown: Some(text.to_string()) };
    }
    let rule = said.chars().all(|c| c == '-');
    if rule || DOWNLOADS.iter().any(|start| said.starts_with(start)) {
        return Line::Noise;
    }
    Line::Said(text.to_string())
}

#[cfg(test)]
#[path = "jvm_builds_tests.rs"]
mod tests;
