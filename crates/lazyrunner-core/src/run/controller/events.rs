//! What happened, as JSON: the events the control channel's `watch` sends, and what a hook gets in
//! `LAZYRUNNER_PAYLOAD` - `{"type": "app" | "build" | "tests" | "migrations" | "task" | "update", ...}`.

use serde_json::{Value, json};

use super::Controller;
use crate::output::{Level, strip_ansi};
use crate::run::suites::Outcome;

pub const APP: &str = "app";
pub const BUILD: &str = "build";
pub const TESTS: &str = "tests";
pub const MIGRATIONS: &str = "migrations";
pub const TASK: &str = "task";
pub const UPDATE: &str = "update";
/// The events kept for `watch` while the UI doesn't take them (the tests, a frozen screen).
const MAX_ANNOUNCED: usize = 256;
/// A test run's failed tests named at most.
const FAILING: usize = 5;
/// The lines a crashed app's output is searched back for its last error.
const LAST_ERROR_WITHIN: usize = 200;

/// A build's event: `{"type": "build", "state": "started", "app": "orders", "name": "Orders"}`.
pub(super) fn build_event(key: &str, name: &str, state: &str) -> Value {
    json!({ "type": BUILD, "state": state, "app": key, "name": name })
}

pub(super) fn millis(seconds: f64) -> u64 {
    (seconds * 1000.0).round() as u64
}

impl Controller {
    /// `event` happened: the control channel's watchers get it.
    pub(super) fn announce(&mut self, event: Value) {
        if self.announced.len() >= MAX_ANNOUNCED {
            self.announced.remove(0);
        }
        self.announced.push(event);
    }

    /// App `index` as it is now: its state, whether it's up or building, its port and its error count.
    pub fn app_json(&self, index: usize) -> Value {
        let (app, state) = (&self.apps[index], &self.states[index]);
        json!({
            "type": APP,
            "key": app.key,
            "name": app.name,
            "status": state.status.name(),
            "up": state.is_up(),
            "building": self.building.as_ref().is_some_and(|job| job.key == app.key),
            "port": self.port(&app.key),
            "errors": state.errors,
        })
    }

    /// App `key` as it is now, with `more` on top (an exit code, how long it took to come up).
    pub(super) fn app_payload(&self, key: &str, more: Value) -> Value {
        let mut payload = self.index(key).map_or_else(|| json!({ "type": APP, "key": key }), |at| self.app_json(at));
        if let (Some(payload), Value::Object(more)) = (payload.as_object_mut(), more) {
            payload.extend(more);
        }
        payload
    }

    /// The newest error line app `key` printed (without its colours).
    pub(super) fn last_error(&self, key: &str) -> Option<String> {
        let state = self.state(key)?;
        state
            .output
            .newest_first(0)
            .take(LAST_ERROR_WITHIN)
            .filter(|line| line.severity() == Level::Error && !line.text.starts_with('■'))
            .map(|line| strip_ansi(&line.text).trim().to_string())
            .find(|text| !text.is_empty())
    }

    /// The tests as they are now: running, done or not run, the totals and the first failed tests' names.
    pub fn tests_json(&self) -> Value {
        let totals = self.test_totals();
        let state = match () {
            _ if self.tests_active() => "running",
            _ if totals.ran > 0 => "done",
            _ => "not_run",
        };
        let failing: Vec<&str> = self
            .suites
            .iter()
            .flatten()
            .flat_map(|suite| &suite.tests)
            .filter(|test| test.outcome == Outcome::Failed)
            .map(|test| test.name.as_str())
            .take(FAILING)
            .collect();
        json!({
            "type": TESTS,
            "state": state,
            "passed": totals.passed,
            "failed": totals.failed,
            "skipped": totals.skipped,
            "did_not_run": totals.errors,
            "failing": failing,
        })
    }
}
