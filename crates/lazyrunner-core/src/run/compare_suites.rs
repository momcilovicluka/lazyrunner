//! One test suite's results in two worktrees compared (#118): the tests that pass in one and fail in the other, those
//! only one has, and those that took much longer in one - the worst first. The other results say nothing about the
//! branch, so they're only counted.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::compare_all::Side;
use super::suites::{Outcome, TestResult};

/// A test's time changed when it's more than this many times as long.
pub const TIMES: f64 = 2.0;
/// A shorter time counts as this (ms): what a few milliseconds double to is chance.
pub const FLOOR_MS: f64 = 50.0;

/// A test that passes in one and fails in the other: both results, the failed one with its message and stack.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Flipped {
    pub name: String,
    /// Where it fails.
    pub fails: Side,
    pub here: TestResult,
    pub there: TestResult,
}

/// A test only one worktree's results have.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Only {
    pub side: Side,
    pub test: TestResult,
}

/// A test that passes in both, and took more than [`TIMES`] as long in one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timed {
    pub name: String,
    /// Where it's slower.
    pub slower: Side,
    pub here_ms: f64,
    pub there_ms: f64,
    /// How many times as long the slower one took, with [`FLOOR_MS`] as the shortest time.
    pub times: f64,
}

/// How many tests one worktree's results have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
}

/// Where a suite's results differ, each list the worst first and whole.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SuiteComparison {
    pub flipped: Vec<Flipped>,
    pub only: Vec<Only>,
    pub timed: Vec<Timed>,
    pub here: Counts,
    pub there: Counts,
    /// Tests that fail in both, and those skipped in one of them only: in none of the lists.
    pub fail_in_both: usize,
    pub skipped_in_one: usize,
}

impl SuiteComparison {
    /// Whether nothing is listed.
    pub fn same(&self) -> bool {
        self.flipped.is_empty() && self.only.is_empty() && self.timed.is_empty()
    }

    /// How many tests came out the same in both, and how many both have.
    pub fn in_both(&self) -> (usize, usize) {
        let here = self.here.passed + self.here.failed + self.here.skipped;
        let both = here - self.only.iter().filter(|only| only.side == Side::Here).count();
        (both - self.flipped.len() - self.skipped_in_one, both)
    }
}

/// Compares a suite's results in this worktree with the other's, both of a whole run. Tests are matched by name; of
/// several with one name, those with the same outcome first.
pub fn compare(here: &[TestResult], there: &[TestResult]) -> SuiteComparison {
    let mut found = SuiteComparison { here: count(here), there: count(there), ..SuiteComparison::default() };
    for (mine, theirs) in by_name(here, there).into_values() {
        let (pairs, only) = matched(mine, theirs);
        for (mine, theirs) in pairs {
            found.pair(mine, theirs);
        }
        found.only.extend(only.into_iter().map(|(side, test)| Only { side, test: test.clone() }));
    }
    found.sorted()
}

impl SuiteComparison {
    /// A test both have.
    fn pair(&mut self, here: &TestResult, there: &TestResult) {
        let fails = match (here.outcome, there.outcome) {
            (Outcome::Passed, Outcome::Passed) => return self.timed.extend(timed(here, there)),
            (Outcome::Failed, Outcome::Passed) => Side::Here,
            (Outcome::Passed, Outcome::Failed) => Side::There,
            (Outcome::Failed, Outcome::Failed) => {
                self.fail_in_both += 1;
                return;
            }
            (Outcome::Skipped, Outcome::Skipped) => return,
            (Outcome::Skipped, _) | (_, Outcome::Skipped) => {
                self.skipped_in_one += 1;
                return;
            }
        };
        self.flipped.push(Flipped { name: here.name.clone(), fails, here: here.clone(), there: there.clone() });
    }

    /// The worst first: what fails here before what fails there, what's slower here before what's slower there; then
    /// by name, which they come in.
    fn sorted(mut self) -> Self {
        self.flipped.sort_by_key(|test| test.fails == Side::There);
        self.only.sort_by_key(|only| (only.test.outcome != Outcome::Failed, only.side == Side::There));
        self.timed.sort_by(|one, other| {
            let there = |timed: &Timed| timed.slower == Side::There;
            there(one).cmp(&there(other)).then(other.times.total_cmp(&one.times))
        });
        self
    }
}

fn count(tests: &[TestResult]) -> Counts {
    let of = |outcome| tests.iter().filter(|test| test.outcome == outcome).count();
    Counts { passed: of(Outcome::Passed), failed: of(Outcome::Failed), skipped: of(Outcome::Skipped) }
}

/// Each name's results in both, by name.
type ByName<'a> = BTreeMap<&'a str, (Vec<&'a TestResult>, Vec<&'a TestResult>)>;

fn by_name<'a>(here: &'a [TestResult], there: &'a [TestResult]) -> ByName<'a> {
    let mut names = ByName::new();
    for test in here {
        names.entry(&test.name).or_default().0.push(test);
    }
    for test in there {
        names.entry(&test.name).or_default().1.push(test);
    }
    names
}

type Pair<'a> = (&'a TestResult, &'a TestResult);

/// One name's results in pairs, and those left over: usually one of each. More (a case with the same name) come in
/// any order in each run, so those with the same outcome belong together, the fast with the fast.
fn matched<'a>(here: Vec<&'a TestResult>, there: Vec<&'a TestResult>) -> (Vec<Pair<'a>>, Vec<(Side, &'a TestResult)>) {
    let (mut mine, mut theirs) = (by_time(here), by_time(there));
    let mut pairs = Vec::new();
    for outcome in [Outcome::Failed, Outcome::Passed, Outcome::Skipped] {
        let is = |test: &&TestResult| test.outcome == outcome;
        while let (Some(one), Some(other)) = (mine.iter().position(is), theirs.iter().position(is)) {
            pairs.push((mine.remove(one), theirs.remove(other)));
        }
    }
    let more = mine.len().min(theirs.len());
    pairs.extend(mine.drain(..more).zip(theirs.drain(..more)));
    let left = mine.into_iter().map(|test| (Side::Here, test));
    (pairs, left.chain(theirs.into_iter().map(|test| (Side::There, test))).collect())
}

fn by_time(mut tests: Vec<&TestResult>) -> Vec<&TestResult> {
    tests.sort_by(|one, other| one.ms.total_cmp(&other.ms));
    tests
}

/// A test that passes in both, when its time changed.
fn timed(here: &TestResult, there: &TestResult) -> Option<Timed> {
    let (mine, theirs) = (here.ms.max(FLOOR_MS), there.ms.max(FLOOR_MS));
    let times = mine.max(theirs) / mine.min(theirs);
    let slower = if mine > theirs { Side::Here } else { Side::There };
    (times > TIMES).then(|| Timed { name: here.name.clone(), slower, here_ms: here.ms, there_ms: there.ms, times })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test(name: &str, outcome: Outcome, ms: f64) -> TestResult {
        let failed = outcome == Outcome::Failed;
        let said = |text: &str| if failed { format!("{text} {name}") } else { String::new() };
        TestResult { name: name.into(), outcome, ms, message: said("expected"), stack: said("at") }
    }

    fn passed(name: &str) -> TestResult {
        test(name, Outcome::Passed, 5.0)
    }

    fn failed(name: &str) -> TestResult {
        test(name, Outcome::Failed, 5.0)
    }

    fn skipped(name: &str) -> TestResult {
        test(name, Outcome::Skipped, 0.0)
    }

    #[test]
    fn tests_that_pass_in_one_and_fail_in_the_other_come_with_the_failure_the_branchs_own_first() {
        let here = [passed("Cart.Adds"), failed("Cart.Totals"), failed("Cart.Old"), skipped("Cart.Later")];
        let there = [failed("Cart.Adds"), passed("Cart.Totals"), failed("Cart.Old"), passed("Cart.Later")];
        let found = compare(&here, &there);
        let flipped: Vec<(&str, Side)> = found.flipped.iter().map(|test| (test.name.as_str(), test.fails)).collect();
        assert_eq!(flipped, [("Cart.Totals", Side::Here), ("Cart.Adds", Side::There)]);
        assert_eq!(found.flipped[0].here.message, "expected Cart.Totals");
        let adds = &found.flipped[1].there;
        assert_eq!((adds.message.as_str(), adds.stack.as_str()), ("expected Cart.Adds", "at Cart.Adds"));
        assert!(found.only.is_empty() && found.timed.is_empty());
        assert_eq!((found.fail_in_both, found.skipped_in_one), (1, 1));
        assert_eq!(found.here, Counts { passed: 1, failed: 2, skipped: 1 });
        assert_eq!(found.there, Counts { passed: 2, failed: 2, skipped: 0 });
    }

    #[test]
    fn those_with_the_same_result_are_counted_out_of_those_both_have() {
        let here = [passed("a"), failed("b"), failed("c"), skipped("d"), skipped("e"), passed("only here")];
        let there = [passed("a"), passed("b"), failed("c"), passed("d"), skipped("e"), failed("only there")];
        assert_eq!(compare(&here, &there).in_both(), (3, 5), "a, c and e - not b, which flipped, nor d");
        assert_eq!(compare(&here, &here).in_both(), (6, 6));
        assert_eq!(compare(&here, &[]).in_both(), (0, 0), "none in both");
        let cases = [passed("Cart.Adds(1)"), failed("Cart.Adds(1)")];
        assert_eq!(compare(&cases, &cases[..1]).in_both(), (1, 1), "cases with one name");
    }

    #[test]
    fn tests_only_one_has_are_listed_the_failed_ones_first() {
        let here = [passed("Cart.New"), passed("Cart.Adds"), failed("Cart.NewToo")];
        let there = [passed("Cart.Adds"), passed("Cart.Gone"), failed("Cart.AlsoGone")];
        let found = compare(&here, &there);
        let only: Vec<(&str, Side)> = found.only.iter().map(|only| (only.test.name.as_str(), only.side)).collect();
        assert_eq!(
            only,
            [
                ("Cart.NewToo", Side::Here),
                ("Cart.AlsoGone", Side::There),
                ("Cart.New", Side::Here),
                ("Cart.Gone", Side::There)
            ]
        );
        assert!(found.flipped.is_empty() && !found.same());
    }

    #[test]
    fn times_that_more_than_doubled_are_listed_and_tiny_ones_are_chance() {
        let timed = |name: &str, ms: f64| test(name, Outcome::Passed, ms);
        let here = [timed("a", 1.0), timed("b", 200.0), timed("c", 900.0), timed("d", 10.0), timed("e", 101.0)];
        let there = [timed("a", 90.0), timed("b", 100.0), timed("c", 300.0), timed("d", 5000.0), timed("e", 1.0)];
        let found = compare(&here, &there);
        let slower: Vec<(&str, Side, f64)> =
            found.timed.iter().map(|test| (test.name.as_str(), test.slower, test.times)).collect();
        assert_eq!(slower, [("c", Side::Here, 3.0), ("e", Side::Here, 2.02), ("d", Side::There, 100.0)]);
        assert_eq!((found.timed[2].here_ms, found.timed[2].there_ms), (10.0, 5000.0), "as they were");
        let (slow, fast) = (test("f", Outcome::Failed, 9000.0), test("f", Outcome::Failed, 100.0));
        assert!(compare(&[slow], &[fast]).same(), "a failure's time says nothing");
    }

    #[test]
    fn cases_with_one_name_are_matched_by_their_outcome_whatever_their_order() {
        let both = [failed("Cart.Adds(1)"), passed("Cart.Adds(1)")];
        let turned = [passed("Cart.Adds(1)"), failed("Cart.Adds(1)")];
        assert!(compare(&both, &turned).same());
        let one_more = compare(&both, &[passed("Cart.Adds(1)")]);
        assert_eq!((one_more.flipped.len(), one_more.only.len()), (0, 1));
        assert_eq!(one_more.only[0].test.outcome, Outcome::Failed);
        let fixed = compare(&both, &[passed("Cart.Adds(1)"), passed("Cart.Adds(1)")]);
        assert_eq!((fixed.flipped.len(), fixed.only.len()), (1, 0));
    }

    #[test]
    fn the_same_results_differ_in_nothing_and_a_comparison_is_written_and_read_back() {
        let all = [passed("Cart.Adds"), failed("Cart.Totals"), skipped("Cart.Later")];
        assert!(compare(&all, &all).same() && compare(&[], &[]).same());
        let found = compare(&all, &[failed("Cart.Adds")]);
        let written = serde_json::to_value(&found).unwrap();
        assert_eq!(written["flipped"][0]["fails"], "there");
        assert_eq!(written["only"][0]["side"], "here");
        assert_eq!(serde_json::from_value::<SuiteComparison>(written).unwrap(), found);
    }
}
