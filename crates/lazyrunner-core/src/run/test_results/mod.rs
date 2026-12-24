//! What test runners other than .NET's and jest's leave behind, read as the tests view keeps it ([`TestResult`]):
//! JUnit XML ([`junit`]: pytest, cargo-nextest, Maven Surefire, Gradle), `go test -json`'s events ([`go`]) and
//! `cargo test`'s own lines ([`libtest`]).
//!
//! A test is named `<group>.<test>` in all of them, the group being its class (JUnit), its package (Go) or its test
//! program (Rust): `tests.test_cart.test_adds`, `shop/cart.TestAdds`, `shop.cart::tests::adds`. So the tests view
//! runs a group as it runs a .NET class.

pub mod go;
pub mod junit;
pub mod libtest;
pub(super) mod xml;

use super::suites::{Outcome, TestResult, WHOLE_FILE};

/// What a test that started and has no result says, before anything it printed.
const UNFINISHED: &str = "it didn't finish: its run ended first";

/// What a run's results say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub tests: Vec<TestResult>,
    /// How long the run took, when the results say.
    pub seconds: Option<f64>,
    /// Why these aren't all of the run's results: it broke off (a test program that crashed, a package that didn't
    /// build, a text that stops halfway). A run with this never passed, even without a failed test.
    ///
    /// Without it, nothing in the results says so - a run stopped between two test programs, packages or files leaves
    /// no trace in them, so a runner that ends with an exit code other than 0 and no failed test broke off too.
    pub broke_off: Option<String>,
}

impl Report {
    /// Every test the run was to run did, and none failed, as far as the results say.
    pub fn passed(&self) -> bool {
        self.broke_off.is_none() && self.tests.iter().all(|test| test.outcome != Outcome::Failed)
    }
}

/// A test file, package or test program that failed as a whole, as one failed test: a run of it again that loads it
/// drops it.
fn whole(name: &str, message: String, stack: String) -> TestResult {
    TestResult { name: format!("{name}{WHOLE_FILE}"), outcome: Outcome::Failed, ms: 0.0, message, stack }
}

/// A test's full name: in its group, unless it has none or its name says it already.
fn full_name(group: &str, name: &str) -> String {
    let said = name.strip_prefix(group).is_some_and(|rest| rest.starts_with('.'));
    if group.is_empty() || said { name.to_string() } else { format!("{group}.{name}") }
}

/// Why a run broke off, in one line: the first reason, and how many more there are.
fn first_reason(reasons: Vec<String>) -> Option<String> {
    let more = reasons.len().saturating_sub(1);
    let first = reasons.into_iter().next()?;
    Some(if more == 0 { first } else { format!("{first} (and {more} more)") })
}

/// The parts that say something, one under the other.
fn joined<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    let parts: Vec<&str> = parts.into_iter().map(str::trim_end).filter(|part| !part.trim().is_empty()).collect();
    parts.join("\n")
}

#[cfg(test)]
mod testing {
    use super::*;

    /// The test of that name.
    pub fn named<'a>(report: &'a Report, name: &str) -> &'a TestResult {
        let names = || report.tests.iter().map(|test| test.name.as_str()).collect::<Vec<_>>();
        report.tests.iter().find(|test| test.name == name).unwrap_or_else(|| panic!("no {name} in {:?}", names()))
    }

    /// Each test's name and outcome.
    pub fn outcomes(report: &Report) -> Vec<(&str, Outcome)> {
        report.tests.iter().map(|test| (test.name.as_str(), test.outcome)).collect()
    }

    /// A run that passed, cut off anywhere before its last character: never one that passed.
    pub fn never_passes_when_cut(text: &str, read: impl Fn(&str) -> Result<Report, String>) {
        let text = text.trim_end();
        assert!(read(text).unwrap().passed(), "the whole run passed");
        for (end, _) in text.char_indices() {
            let passed = read(&text[..end]).is_ok_and(|report| report.passed());
            assert!(!passed, "cut off, it reads as passed: …{}", &text[end.saturating_sub(80)..end]);
        }
    }
}
