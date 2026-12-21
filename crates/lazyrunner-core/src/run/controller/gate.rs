//! This lazyrunner at the machine-wide run gate (#36, 1.158.0, [`crate::run::gate`]): its build queue (a start's
//! builds, `b`, an agent's build) and its test run each take a slot before anything of theirs spawns, and give it back
//! when they end, fail or are cancelled - and everything goes back as it quits or hands over. While the gate is full
//! the run waits, `queued behind fix-login (claude-code): tests` in its column and once in the log, and asks again on
//! the tick, at most every 500 ms. Each run is recorded with whom it's for - the agent that started it, or you - so
//! an agent's results and waits are its own.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::Controller;
use crate::output::Hue;
use crate::run::gate::{self, Op, Slot, Turn};
use crate::run::suites::Status;

/// While a run waits, the gate is asked again this often.
pub const ASK_EVERY: Duration = Duration::from_millis(500);
/// The runs whose outcome is kept, for whom they were (the newest last).
const KEPT_RUNS: usize = 40;

/// Tells this process's lazyrunners apart at the gate (tests run two in one).
static OWNERS: AtomicU64 = AtomicU64::new(0);

/// A run at the gate: for whom, what, whether it holds its slot or waits (behind what), when it asked and when its
/// turn came after a wait, and its record's id.
#[derive(Clone, Debug)]
pub struct Ask {
    pub by: Option<String>,
    pub what: String,
    pub held: bool,
    pub behind: Option<String>,
    pub asked: Instant,
    pub went: Option<Instant>,
    pub run: u64,
}

/// How a run went: still waiting or running, or over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    Queued,
    Running,
    Passed,
    Failed,
    Cancelled,
}

impl RunState {
    pub fn name(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn is_over(self) -> bool {
        !matches!(self, Self::Queued | Self::Running)
    }
}

/// A build or test run, as recorded: its id, what, for whom, and how it went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRecord {
    pub id: u64,
    pub op: Op,
    pub by: Option<String>,
    pub state: RunState,
}

/// This lazyrunner's part of the gate.
pub struct GateState {
    owner: String,
    build: Option<Ask>,
    tests: Option<Ask>,
    lint: Option<Ask>,
    checked: Option<Instant>,
    runs: VecDeque<RunRecord>,
    next_run: u64,
}

impl Default for GateState {
    fn default() -> Self {
        let owner = format!("{}-{}", std::process::id(), OWNERS.fetch_add(1, Ordering::Relaxed));
        Self { owner, build: None, tests: None, lint: None, checked: None, runs: VecDeque::new(), next_run: 0 }
    }
}

/// What an agent's run is doing now, as the worktree list and its chip say: `building Orders`, `testing 41/120`
/// (with the tests done and expected), `queued behind fix-login`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentDoing {
    pub text: String,
    pub progress: Option<(u32, u32)>,
    pub running: bool,
}

impl Controller {
    /// Whom what follows is for: the agent whose call it is (its identity), or none - you.
    pub fn acting_for(&mut self, identity: Option<String>) {
        self.caller = identity;
    }

    fn ask_of(&self, op: Op) -> Option<&Ask> {
        match op {
            Op::Build => self.gate.build.as_ref(),
            Op::Tests => self.gate.tests.as_ref(),
            Op::Lint => self.gate.lint.as_ref(),
        }
    }

    fn ask_mut(&mut self, op: Op) -> &mut Option<Ask> {
        match op {
            Op::Build => &mut self.gate.build,
            Op::Tests => &mut self.gate.tests,
            Op::Lint => &mut self.gate.lint,
        }
    }

    /// The run `op` at the gate, if one is.
    pub fn gate_ask(&self, op: Op) -> Option<&Ask> {
        self.ask_of(op)
    }

    /// What `op` waits behind, while it waits for a slot.
    pub fn gate_waiting(&self, op: Op) -> Option<&str> {
        self.ask_of(op).filter(|ask| !ask.held).and_then(|ask| ask.behind.as_deref())
    }

    /// The build queue waits for a slot.
    pub fn build_waiting(&self) -> bool {
        self.ask_of(Op::Build).is_some_and(|ask| !ask.held)
    }

    /// What a run of `op` is called at the gate: `build Orders + Billing`, `tests: Cart.Tests`, `tests: 3 suites`.
    fn gate_what(&self, op: Op) -> String {
        match op {
            Op::Build => format!("build {}", self.names(&self.build_queue)),
            Op::Tests => match self.test_queue.as_slice() {
                [one] => format!("tests: {}", self.suite(one).map_or(one.as_str(), |suite| suite.name.as_str())),
                many => format!("tests: {} suites", many.len().max(self.run_keys.len())),
            },
            Op::Lint => format!("lint: {}", self.lint_what()),
        }
    }

    /// Whether `op` may go now: it holds its slot, or takes one; else it waits (said in the log the first time).
    pub(super) fn gate_go(&mut self, op: Op) -> bool {
        if self.ask_of(op).is_some_and(|ask| ask.held) {
            return true;
        }
        let now = (self.now)();
        if self.ask_of(op).is_none() {
            let run = self.record_run(op);
            let ask = Ask {
                by: self.caller.clone(),
                what: self.gate_what(op),
                held: false,
                behind: None,
                asked: now,
                went: None,
                run,
            };
            *self.ask_mut(op) = Some(ask);
        }
        let Some(ask) = self.ask_of(op).cloned() else { return true };
        let slot = Slot {
            pid: std::process::id(),
            owner: self.gate.owner.clone(),
            op,
            what: ask.what.clone(),
            worktree: self.root.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            identity: ask.by.clone(),
            since: gate::now_millis(),
        };
        let limit = gate::limit(&self.config);
        let turn = gate::ask(&self.paths.state_dir, slot, limit, ask.by.is_none()).unwrap_or(Turn::Go);
        self.gate.checked = Some(now);
        let waited = ask.behind.is_some();
        match turn {
            Turn::Go => {
                if let Some(held) = self.ask_mut(op) {
                    (held.held, held.behind) = (true, None);
                    held.went = waited.then_some(now);
                }
                self.set_run_state(ask.run, RunState::Running);
                true
            }
            Turn::Wait(ahead) => {
                let behind = ahead.said();
                if !waited {
                    let text = format!("⧗ {} queued behind {behind} - {limit} runs at once (parallelRuns)", ask.what);
                    self.add_log(text, Hue::DarkYellow);
                }
                if let Some(waiting) = self.ask_mut(op) {
                    waiting.behind = Some(behind);
                }
                if op == Op::Tests {
                    let note = self.gate_note(op);
                    let keys = self.test_queue.clone();
                    self.note_suites(&keys, &note);
                }
                false
            }
        }
    }

    /// `queued behind fix-login (claude-code): build Orders`, while `op` waits.
    pub fn gate_note(&self, op: Op) -> String {
        self.gate_waiting(op).map_or_else(String::new, |behind| format!("queued behind {behind}"))
    }

    /// `op` is over - done, failed or cancelled: its slot (or its place in the queue) goes back.
    pub(super) fn gate_done(&mut self, op: Op, state: RunState) {
        let Some(ask) = self.ask_mut(op).take() else { return };
        self.set_run_state(ask.run, state);
        let _ = gate::release(&self.paths.state_dir, &self.gate.owner, op);
    }

    /// Everything this lazyrunner holds or waits for at the gate goes back: it quits or hands over.
    pub(super) fn gate_release_all(&mut self) {
        for op in Op::ALL {
            if let Some(ask) = self.ask_mut(op).take() {
                self.set_run_state(ask.run, RunState::Cancelled);
            }
        }
        let _ = gate::release_owner(&self.paths.state_dir, &self.gate.owner);
    }

    /// On the tick, while a run waits: the gate asked again (every [`ASK_EVERY`] at most); a run whose turn came
    /// starts.
    pub(super) fn tick_gate(&mut self, now: Instant) {
        let waiting = Op::ALL.into_iter().filter(|op| self.ask_of(*op).is_some_and(|ask| !ask.held));
        let waiting: Vec<Op> = waiting.collect();
        if waiting.is_empty() || self.gate.checked.is_some_and(|at| now.saturating_duration_since(at) < ASK_EVERY) {
            return;
        }
        for op in waiting {
            if !self.gate_go(op) {
                continue;
            }
            match op {
                Op::Build => self.next_build(),
                Op::Tests => {
                    let keys = self.test_queue.clone();
                    self.note_suites(&keys, "");
                    self.pump_tests();
                }
                Op::Lint => self.pump_lint(),
            }
        }
    }

    /// When `op`'s turn came after it waited (its column's top rule pulses).
    pub fn gate_went(&self, op: Op) -> Option<Instant> {
        self.ask_of(op).and_then(|ask| ask.went)
    }

    /// A new run's record, for whom it's for; its id.
    fn record_run(&mut self, op: Op) -> u64 {
        self.gate.next_run += 1;
        let id = self.gate.next_run;
        self.gate.runs.push_back(RunRecord { id, op, by: self.caller.clone(), state: RunState::Queued });
        while self.gate.runs.len() > KEPT_RUNS {
            self.gate.runs.pop_front();
        }
        id
    }

    fn set_run_state(&mut self, id: u64, state: RunState) {
        if let Some(run) = self.gate.runs.iter_mut().find(|run| run.id == id) {
            run.state = state;
        }
    }

    /// The run recorded as `id`, while it's kept.
    pub fn run_record(&self, id: u64) -> Option<&RunRecord> {
        self.gate.runs.iter().find(|run| run.id == id)
    }

    /// The latest `op` run for `by` (none: yours), if it made one.
    pub fn latest_run(&self, op: Op, by: Option<&str>) -> Option<&RunRecord> {
        self.gate.runs.iter().rev().find(|run| run.op == op && run.by.as_deref() == by)
    }

    /// What runs for `by` (none: you) now: its build or its test run, running or waiting.
    pub fn doing_for(&self, by: Option<&str>) -> Option<AgentDoing> {
        let mine = |op: Op| self.ask_of(op).filter(|ask| ask.by.as_deref() == by);
        if let Some(ask) = mine(Op::Build) {
            return Some(self.build_doing(ask));
        }
        if let Some(ask) = mine(Op::Lint) {
            return Some(self.lint_doing(ask));
        }
        let ask = mine(Op::Tests)?;
        if !ask.held {
            return Some(queued_doing(ask));
        }
        let (done, total) = self.test_progress();
        Some(AgentDoing { text: format!("testing {done}/{total}"), progress: Some((done, total)), running: true })
    }

    fn lint_doing(&self, ask: &Ask) -> AgentDoing {
        if !ask.held {
            return queued_doing(ask);
        }
        let (done, total) = self.lint_progress();
        AgentDoing { text: format!("linting {done}/{total}"), progress: Some((done, total)), running: true }
    }

    fn build_doing(&self, ask: &Ask) -> AgentDoing {
        if !ask.held {
            return queued_doing(ask);
        }
        let key = self.building.as_ref().map(|job| job.key.clone()).or_else(|| self.build_queue.first().cloned());
        let name = key.and_then(|key| self.app(&key)).map_or_else(String::new, |app| format!(" {}", app.name));
        AgentDoing { text: format!("building{name}"), progress: None, running: true }
    }

    /// The test run's tests done, and expected (each suite's last count until it says more).
    pub fn test_progress(&self) -> (u32, u32) {
        let started = self.tests_started;
        let (mut done, mut total) = (0usize, 0usize);
        for suite in self.run_keys.iter().filter_map(|key| self.suite(key)) {
            let finished = suite.finished.zip(started).is_some_and(|(finished, started)| finished >= started);
            let (counted, expected) = match suite.status {
                Status::Running => (suite.done, suite.tests.len().max(suite.done)),
                Status::Queued => (0, suite.tests.len()),
                _ if finished => {
                    let ran = suite.passed + suite.failed + suite.skipped;
                    (ran, ran)
                }
                _ => (0, 0),
            };
            done += counted;
            total += expected;
        }
        (u32::try_from(done).unwrap_or(u32::MAX), u32::try_from(total.max(done)).unwrap_or(u32::MAX))
    }
}

/// `queued behind fix-login`: a run waiting, by the worktree of what it waits behind.
fn queued_doing(ask: &Ask) -> AgentDoing {
    let worktree = ask.behind.as_deref().and_then(|behind| behind.split(" (").next()).unwrap_or_default();
    AgentDoing { text: format!("queued behind {worktree}"), progress: None, running: false }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use serde_json::json;
    use tokio::sync::mpsc::UnboundedReceiver;

    use super::*;
    use crate::paths::Paths;
    use crate::profile::{ProfileDirs, import};
    use crate::run::Event;
    use crate::run::controller::Setup;
    use crate::testing::{TempDir, sample_profile, sample_repo};

    /// A lazyrunner on its own checkout (`name`), its state - and so the registry - in `state`, shared.
    fn instance(temp: &TempDir, name: &str, config: serde_json::Value) -> (Controller, UnboundedReceiver<Event>) {
        let paths = Paths {
            config_file: temp.join(format!("{name}.json")),
            state_dir: temp.join("state"),
            profiles: ProfileDirs {
                user: temp.join("profiles"),
                bundled: temp.join("bundled"),
                only: Some(sample_profile()),
            },
        };
        crate::config::write(&paths.config_file, &config).unwrap();
        let repo = sample_repo(&temp.join(name));
        let project = import(&sample_profile(), &paths.profiles).unwrap();
        let (events, rx) = tokio::sync::mpsc::unbounded_channel();
        let controller = Controller::new(Setup { project, root: repo, paths, events, guard: None }).unwrap();
        (controller, rx)
    }

    fn queue(controller: &mut Controller, key: &str) {
        controller.build_queue = vec![key.to_string()];
    }

    #[tokio::test]
    async fn a_full_gate_queues_the_other_lazyrunners_build_and_it_goes_once_the_slot_frees() {
        let temp = TempDir::new("gate-two");
        let (mut shop, _a) = instance(&temp, "shop", json!({ gate::PARALLEL_RUNS: 1 }));
        let (mut fix, _b) = instance(&temp, "fix", json!({ gate::PARALLEL_RUNS: 1 }));
        queue(&mut shop, "orders");
        shop.acting_for(Some("claude-code · shop".into()));
        assert!(shop.gate_go(Op::Build));
        queue(&mut fix, "orders");
        assert!(!fix.gate_go(Op::Build), "the gate is full");
        assert_eq!(fix.gate_note(Op::Build), "queued behind shop (claude-code · shop): build Orders");
        let said = fix.log.iter().filter(|entry| entry.text.contains("queued behind")).count();
        assert!(!fix.gate_go(Op::Build));
        let again = fix.log.iter().filter(|entry| entry.text.contains("queued behind")).count();
        assert_eq!((said, again), (1, 1), "said once");
        assert_eq!(fix.doing_for(None).map(|doing| doing.text), Some("queued behind shop".into()));
        shop.gate_done(Op::Build, RunState::Failed);
        assert_eq!(shop.latest_run(Op::Build, Some("claude-code · shop")).map(|run| run.state), Some(RunState::Failed));
        assert!(fix.gate_go(Op::Build), "released on failure: its turn");
        assert!(fix.gate_went(Op::Build).is_some(), "its top rule pulses");
        fix.gate_release_all();
        assert!(gate::read(&temp.join("state")).runs.is_empty(), "released as it quits");
    }

    #[tokio::test]
    async fn the_tick_asks_again_at_most_every_half_second_and_quitting_gives_every_slot_back() {
        let temp = TempDir::new("gate-tick");
        let (mut shop, _a) = instance(&temp, "shop", json!({ gate::PARALLEL_RUNS: 1 }));
        let (mut fix, _b) = instance(&temp, "fix", json!({ gate::PARALLEL_RUNS: 1 }));
        queue(&mut shop, "orders");
        assert!(shop.gate_go(Op::Build));
        fix.acting_for(Some("codex · fix".into()));
        fix.test_queue = vec!["npm:cart".into()];
        assert!(!fix.gate_go(Op::Tests));
        shop.shutdown();
        let asked = fix.gate.checked.unwrap();
        fix.tick_gate(asked + Duration::from_millis(100));
        assert!(fix.build_waiting() || fix.gate_waiting(Op::Tests).is_some(), "too soon to ask again");
        fix.tick_gate(asked + ASK_EVERY);
        assert!(fix.gate_ask(Op::Tests).is_some_and(|ask| ask.held), "the slot shop held went back as it quit");
        assert_eq!(fix.latest_run(Op::Tests, Some("codex · fix")).map(|run| run.state), Some(RunState::Running));
        assert!(fix.latest_run(Op::Tests, None).is_none(), "not yours");
        let state: &Path = &temp.join("state");
        assert_eq!(gate::read(state).runs.len(), 1);
    }
}
