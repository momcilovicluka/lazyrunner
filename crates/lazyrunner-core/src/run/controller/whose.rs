//! Whose results are whose (#36, 1.158.0): each test run's results as they were when it ended, for whom it ran - the
//! agent that started it, or you - so an agent asking for results gets its own run's, not whatever ran last; and the
//! requests agents sent again, by whom.

use std::collections::VecDeque;

use super::Controller;
use crate::run::gate::Op;
use crate::run::suites::{Outcome, Status, TestResult};

/// The test runs whose results are kept, and the failures kept of each suite of one.
const KEPT_RUNS: usize = 20;
const KEPT_FAILURES: usize = 30;
/// The requests sent again whose sender is kept.
const KEPT_REPLAYS: usize = 50;

/// A suite's results in one test run.
#[derive(Clone, Debug, PartialEq)]
pub struct SuiteResults {
    pub key: String,
    pub name: String,
    pub status: Status,
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
    pub failures: Vec<TestResult>,
}

/// A test run's results: its id (the one `run_tests` answered), for whom, when it ended, how long it took.
#[derive(Clone, Debug, PartialEq)]
pub struct TestRunResults {
    pub id: u64,
    pub by: Option<String>,
    pub at: String,
    pub seconds: f64,
    pub suites: Vec<SuiteResults>,
}

impl TestRunResults {
    pub fn suite(&self, key: &str) -> Option<&SuiteResults> {
        self.suites.iter().find(|suite| suite.key == key)
    }
}

/// The test runs' results kept, and the requests sent again by agents (the request sent again, by whom).
#[derive(Default)]
pub struct Whose {
    runs: VecDeque<TestRunResults>,
    replays: VecDeque<(u64, String)>,
}

impl Controller {
    /// The test run that just ended: its suites' results kept, for whom it ran.
    pub(super) fn keep_test_results(&mut self, ran: &[String], seconds: f64) {
        let Some(ask) = self.gate_ask(Op::Tests).cloned() else { return };
        let suites = ran
            .iter()
            .filter_map(|key| self.suite(key))
            .map(|suite| SuiteResults {
                key: suite.key.clone(),
                name: suite.name.clone(),
                status: suite.status,
                passed: suite.passed,
                failed: suite.failed,
                skipped: suite.skipped,
                failures: suite
                    .tests
                    .iter()
                    .filter(|test| test.outcome == Outcome::Failed)
                    .take(KEPT_FAILURES)
                    .cloned()
                    .collect(),
            })
            .collect();
        let at = crate::time::rfc3339(&jiff::ZonedDateTime::now());
        self.whose.runs.push_back(TestRunResults { id: ask.run, by: ask.by, at, seconds, suites });
        while self.whose.runs.len() > KEPT_RUNS {
            self.whose.runs.pop_front();
        }
    }

    /// The test runs' results kept, the oldest first.
    pub fn test_runs_kept(&self) -> impl DoubleEndedIterator<Item = &TestRunResults> {
        self.whose.runs.iter()
    }

    /// The id of the test run under way, or waiting at the gate.
    pub fn test_run_id(&self) -> Option<u64> {
        self.gate_ask(Op::Tests).map(|ask| ask.run)
    }

    /// A test run of `keys` for `by` (none: you), through the gate and ended now, its results kept as the suites
    /// have them: what a run does, for the tests of what reads them ([`crate::testing::ended_test_run`]); its id.
    pub(crate) fn end_test_run(&mut self, by: Option<String>, keys: &[String]) -> u64 {
        self.acting_for(by);
        self.gate_go(Op::Tests);
        let id = self.test_run_id().unwrap_or_default();
        self.keep_test_results(keys, 1.0);
        self.gate_done(Op::Tests, crate::run::controller::RunState::Passed);
        self.acting_for(None);
        id
    }

    /// An agent (`by`) sent request `request` again.
    pub fn replayed_by_agent(&mut self, request: u64, by: &str) {
        self.whose.replays.push_back((request, by.to_string()));
        while self.whose.replays.len() > KEPT_REPLAYS {
            self.whose.replays.pop_front();
        }
    }

    /// Who last sent request `request` again, when an agent did.
    pub fn replayed_by(&self, request: u64) -> Option<&str> {
        self.whose.replays.iter().rev().find(|(id, _)| *id == request).map(|(_, by)| by.as_str())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::tests::controller;
    use super::*;
    use crate::run::suites::{Runner, Suite};
    use crate::testing::TempDir;

    #[tokio::test]
    async fn a_test_runs_results_are_kept_for_whom_it_ran() {
        let temp = TempDir::new("whose-results");
        let (mut controller, _events) = controller(&temp, json!({}));
        let mut suite = Suite::new("npm:cart", "Cart", Runner::Npm { dir: temp.join("cart"), vitest: false });
        suite.status = Status::Failed;
        suite.failed = 1;
        let failure = TestResult {
            name: "adds".into(),
            outcome: Outcome::Failed,
            ms: 1.0,
            message: "expected 2".into(),
            stack: String::new(),
        };
        suite.tests = vec![failure];
        controller.suites = Some(vec![suite]);
        controller.test_queue = vec!["npm:cart".into()];
        controller.acting_for(Some("claude-code · repo · reviewer".into()));
        assert!(controller.gate_go(Op::Tests));
        let id = controller.test_run_id().unwrap();
        controller.keep_test_results(&["npm:cart".into()], 3.0);
        let kept = controller.test_runs_kept().next_back().unwrap();
        assert_eq!((kept.id, kept.by.as_deref()), (id, Some("claude-code · repo · reviewer")));
        assert_eq!(kept.suite("npm:cart").map(|suite| suite.failures.len()), Some(1));
        controller.replayed_by_agent(7, "codex · repo");
        assert_eq!(controller.replayed_by(7), Some("codex · repo"));
        assert_eq!(controller.replayed_by(8), None);
    }
}
