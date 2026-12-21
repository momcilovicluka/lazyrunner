//! The machine-wide run gate (#36, 1.158.0): a build or a test run, in any lazyrunner open on this machine, takes a
//! slot before it starts - `parallelRuns` of them, 2 unless set - so agents in three worktrees don't all compile at
//! once. The slots held and the runs waiting for one live in the registry's file ([`crate::run::instances`]), changed
//! only under its lock; every change drops the entries whose process is gone. The runs waiting get the slots that free
//! in the order they came - a lazyrunner asks again on its tick, and starts when its turn has come - except that the
//! user's own run goes ahead of the other runs waiting in the same lazyrunner.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::run::instances::{self, runs_since};

/// The machine setting: how many builds and test runs go at once, over every lazyrunner open.
pub const PARALLEL_RUNS: &str = "parallelRuns";
/// Its value when it isn't set.
pub const PARALLEL_RUNS_DEFAULT: u64 = 2;
/// The file's parts: the slots held, the runs waiting for one.
const RUNS: &str = "runs";
const QUEUED: &str = "queued";
/// Who the user's own runs are, where an agent's identity would be.
pub const YOU: &str = "you";

/// What takes a slot: an app's build (a start's builds, `b`, an agent's build), a test run (its test build too) or a
/// lint run (#125).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    #[default]
    Build,
    Tests,
    Lint,
}

impl Op {
    pub const ALL: [Self; 3] = [Self::Build, Self::Tests, Self::Lint];

    pub fn name(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Tests => "tests",
            Self::Lint => "lint",
        }
    }
}

/// A slot held, or a run waiting for one: whose (the lazyrunner's process and its own token - tests run two in one
/// process), what, in which worktree, for whom (none: the user), and since when (milliseconds since 1970).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    pub pid: u32,
    pub owner: String,
    pub op: Op,
    pub what: String,
    pub worktree: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
    pub since: u64,
}

impl Slot {
    /// Who it's for: the agent, or "you".
    pub fn who(&self) -> &str {
        self.identity.as_deref().unwrap_or(YOU)
    }

    /// `fix-login (claude-code · reviewer): build Orders` - what a run waiting behind it says.
    pub fn said(&self) -> String {
        format!("{} ({}): {}", self.worktree, self.who(), self.what)
    }

    fn is(&self, owner: &str, op: Op) -> bool {
        self.owner == owner && self.op == op
    }

    fn alive(&self) -> bool {
        runs_since(self.pid, self.since / MILLIS)
    }
}

const MILLIS: u64 = 1000;

/// The gate as the registry has it: the slots held (the oldest first) and the runs waiting (in their order).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gate {
    pub runs: Vec<Slot>,
    pub queued: Vec<Slot>,
}

impl Gate {
    /// `runs 2/2 · 1 queued`: the worktree list's header.
    pub fn said(&self, limit: usize) -> String {
        let queued = if self.queued.is_empty() { String::new() } else { format!(" · {} queued", self.queued.len()) };
        format!("runs {}/{limit}{queued}", self.runs.len())
    }

    fn of(value: &Value) -> Self {
        // One by one: a slot another version wrote (an op this one doesn't know) is left out, not all of them.
        let part = |name: &str| -> Vec<Slot> {
            let slots = value[name].as_array().into_iter().flatten();
            slots.filter_map(|slot| serde_json::from_value(slot.clone()).ok()).collect()
        };
        Self { runs: part(RUNS), queued: part(QUEUED) }
    }

    fn prune(&mut self) {
        self.runs.retain(Slot::alive);
        self.queued.retain(Slot::alive);
        self.runs.sort_by_key(|slot| slot.since);
        self.queued.sort_by(|a, b| (a.since, &a.owner, a.op.name()).cmp(&(b.since, &b.owner, b.op.name())));
    }

    fn write(&self, value: &mut Value) {
        instances::set(value, RUNS, json!(self.runs));
        instances::set(value, QUEUED, json!(self.queued));
    }
}

/// Whether a run may start, or what it waits behind: the slot held longest, or the run waiting just ahead of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Turn {
    Go,
    Wait(Slot),
}

/// Milliseconds since 1970, now.
pub fn now_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(0))
}

/// `parallelRuns` as `config` has it, one at least.
pub fn limit(config: &Value) -> usize {
    usize::try_from(config[PARALLEL_RUNS].as_u64().unwrap_or(PARALLEL_RUNS_DEFAULT).max(1)).unwrap_or(1)
}

/// The run `asking` asks for a slot, `limit` at most held at once: it goes when it holds one already, or when its
/// place among the runs waiting is within the slots free (it takes one); else it waits in the queue - in its place
/// since it first asked, or, `first` (the user's own), ahead of the runs its lazyrunner has waiting.
pub fn ask(state_dir: &Path, asking: Slot, limit: usize, first: bool) -> Result<Turn> {
    changed(state_dir, |gate| {
        if gate.runs.iter().any(|slot| slot.is(&asking.owner, asking.op)) {
            return Turn::Go;
        }
        if !gate.queued.iter().any(|slot| slot.is(&asking.owner, asking.op)) {
            let mut waiting = asking.clone();
            let own_earliest =
                gate.queued.iter().filter(|slot| slot.owner == asking.owner).map(|slot| slot.since).min();
            if let Some(earliest) = own_earliest.filter(|_| first) {
                waiting.since = waiting.since.min(earliest.saturating_sub(1));
            }
            gate.queued.push(waiting);
            gate.prune();
        }
        let place = gate.queued.iter().position(|slot| slot.is(&asking.owner, asking.op)).unwrap_or_default();
        let free = limit.saturating_sub(gate.runs.len());
        if place < free {
            let mut taken = gate.queued.remove(place);
            taken.since = now_millis();
            gate.runs.push(taken);
            return Turn::Go;
        }
        let ahead = match gate.runs.first() {
            Some(held) if free == 0 => held.clone(),
            _ => gate.queued.get(place.saturating_sub(1)).cloned().unwrap_or_default(),
        };
        Turn::Wait(ahead)
    })
}

/// The slot `owner`'s `op` holds, or its place in the queue, given back.
pub fn release(state_dir: &Path, owner: &str, op: Op) -> Result<()> {
    changed(state_dir, |gate| {
        gate.runs.retain(|slot| !slot.is(owner, op));
        gate.queued.retain(|slot| !slot.is(owner, op));
    })
}

/// Everything `owner` holds or waits for, given back: it quits or hands over.
pub fn release_owner(state_dir: &Path, owner: &str) -> Result<()> {
    changed(state_dir, |gate| {
        gate.runs.retain(|slot| slot.owner != owner);
        gate.queued.retain(|slot| slot.owner != owner);
    })
}

/// Everything the lazyrunner in process `pid` holds or waits for, given back: it's closing.
pub fn release_pid(state_dir: &Path, pid: u32) -> Result<()> {
    changed(state_dir, |gate| {
        gate.runs.retain(|slot| slot.pid != pid);
        gate.queued.retain(|slot| slot.pid != pid);
    })
}

/// The gate now, the entries of processes that are gone dropped (from the file too).
pub fn read(state_dir: &Path) -> Gate {
    changed(state_dir, |gate| gate.clone()).unwrap_or_default()
}

/// Changes the gate under the registry's lock, its gone entries dropped first.
fn changed<T>(state_dir: &Path, change: impl FnOnce(&mut Gate) -> T) -> Result<T> {
    crate::config::update_state(&instances::file(state_dir), |value| {
        let read = Gate::of(value);
        let mut gate = read.clone();
        gate.prune();
        let result = change(&mut gate);
        if gate != read {
            gate.write(value);
        }
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::instances::{Instance, register};
    use crate::testing::TempDir;

    fn slot(owner: &str, op: Op, worktree: &str, identity: Option<&str>) -> Slot {
        Slot {
            pid: std::process::id(),
            owner: owner.into(),
            op,
            what: format!("{} {worktree}", op.name()),
            worktree: worktree.into(),
            identity: identity.map(str::to_string),
            since: now_millis(),
        }
    }

    #[test]
    fn two_runs_go_and_a_third_waits_behind_the_oldest_then_goes_when_one_ends() {
        let temp = TempDir::new("gate-full");
        let state = temp.path();
        let fix = slot("a", Op::Build, "fix-login", Some("claude-code · fix-login"));
        assert_eq!(ask(state, fix.clone(), 2, false).unwrap(), Turn::Go);
        assert_eq!(ask(state, slot("b", Op::Tests, "shop", None), 2, false).unwrap(), Turn::Go);
        let third = slot("c", Op::Build, "shop-pay", Some("codex · shop-pay"));
        let Turn::Wait(ahead) = ask(state, third.clone(), 2, false).unwrap() else { panic!("the gate is full") };
        assert_eq!(ahead.said(), "fix-login (claude-code · fix-login): build fix-login");
        assert_eq!(read(state).said(2), "runs 2/2 · 1 queued");
        assert_eq!(ask(state, fix.clone(), 2, false).unwrap(), Turn::Go, "a slot held stays held");
        release(state, "a", Op::Build).unwrap();
        assert_eq!(ask(state, third, 2, false).unwrap(), Turn::Go);
        assert_eq!(read(state).said(2), "runs 2/2");
    }

    #[test]
    fn the_queue_keeps_its_order_and_the_users_own_run_goes_ahead_of_its_lazyrunners_others() {
        let temp = TempDir::new("gate-order");
        let state = temp.path();
        assert_eq!(ask(state, slot("held", Op::Build, "main", None), 1, false).unwrap(), Turn::Go);
        let agents = slot("x", Op::Tests, "fix", Some("claude-code · fix"));
        let other = slot("y", Op::Build, "pay", Some("codex · pay"));
        assert!(matches!(ask(state, agents.clone(), 1, false).unwrap(), Turn::Wait(_)));
        assert!(matches!(ask(state, other.clone(), 1, false).unwrap(), Turn::Wait(_)));
        let mut yours = slot("x", Op::Build, "fix", None);
        yours.since = now_millis() + 5;
        let Turn::Wait(ahead) = ask(state, yours.clone(), 1, true).unwrap() else { panic!("still full") };
        assert_eq!(ahead.owner, "held");
        let order: Vec<(String, Op)> = read(state).queued.iter().map(|slot| (slot.owner.clone(), slot.op)).collect();
        let want = [("x".to_string(), Op::Build), ("x".to_string(), Op::Tests), ("y".to_string(), Op::Build)];
        assert_eq!(order, want, "yours ahead of your lazyrunner's other run, not of another's");
        release(state, "held", Op::Build).unwrap();
        assert!(matches!(ask(state, other.clone(), 1, false).unwrap(), Turn::Wait(_)), "not its turn yet");
        assert_eq!(ask(state, yours, 1, true).unwrap(), Turn::Go);
    }

    #[test]
    fn a_lazyrunner_that_quits_or_dies_gives_its_slots_back() {
        let temp = TempDir::new("gate-release");
        let state = temp.path();
        register(state, Instance { pid: std::process::id(), started: instances::now_secs(), ..Instance::default() })
            .unwrap();
        ask(state, slot("mine", Op::Build, "shop", None), 2, false).unwrap();
        ask(state, slot("mine", Op::Tests, "shop", None), 2, false).unwrap();
        let mut gone = slot("dead", Op::Build, "old", Some("codex · old"));
        gone.pid = u32::MAX - 7;
        let mut file = crate::json::read(&instances::file(state)).unwrap();
        file[RUNS].as_array_mut().unwrap().push(json!(gone));
        crate::config::write(&instances::file(state), &file).unwrap();
        let gate = read(state);
        assert_eq!(gate.runs.len(), 2, "the dead process's slot is dropped");
        assert_eq!(instances::read(state).len(), 1, "the instances are kept beside the gate");
        release_owner(state, "mine").unwrap();
        assert!(read(state).runs.is_empty());
        ask(state, slot("mine", Op::Build, "shop", None), 2, false).unwrap();
        release_pid(state, std::process::id()).unwrap();
        assert!(read(state).runs.is_empty());
        assert_eq!(instances::read(state).len(), 1);
    }

    #[test]
    fn the_limit_is_parallel_runs_one_at_least() {
        assert_eq!(limit(&json!({})), 2);
        assert_eq!(limit(&json!({ PARALLEL_RUNS: 0 })), 1);
        assert_eq!(limit(&json!({ PARALLEL_RUNS: 4 })), 4);
    }
}
