//! Agents and headless lazyrunners (#36). Every lazyrunner keeps the agents that called it lately - who, when, what -
//! and what of theirs runs now - and writes them to its registry entry when that changes, what runs at most once a
//! second (the worktree list shows them). One started headless for
//! an agent has a lifetime: it stops its apps and quits after `headlessIdleMinutes` without a call, or at once when
//! its checkout goes (its folder, or its worktree pruned from the repo's list). Restart on code change is off in it:
//! an agent edits all the time, and builds when it asks.

use std::time::{Duration, Instant};

use super::Controller;
use crate::output::Hue;
use crate::run::instances::{self, AgentCall, Lifetime};
use crate::run::worktrees;

/// The machine setting: how long a headless lazyrunner waits for an agent's call before it quits.
pub const IDLE_MINUTES: &str = "headlessIdleMinutes";
/// Its value when it isn't set.
pub const IDLE_MINUTES_DEFAULT: u64 = 10;
/// The agents kept, the latest first.
const AGENTS_KEPT: usize = 5;
/// A call's time is written again once it's this much newer than the one written.
const AGENT_TIME_STEP: u64 = 60;
/// What an agent's run is doing is written at most this often.
const DOING_STEP: Duration = Duration::from_secs(1);

/// This lazyrunner's lifetime, its agents' latest calls and what it last wrote of them, and why it ends.
#[derive(Default)]
pub struct Agents {
    lifetime: Lifetime,
    calls: Vec<AgentCall>,
    published: Vec<AgentCall>,
    published_at: Option<Instant>,
    /// The last call, or when it became headless.
    last_call: Option<Instant>,
    ended: Option<String>,
}

impl Controller {
    /// Runs as `lifetime`: headless for an agent unless it's interactive (set before it registers).
    pub fn set_lifetime(&mut self, lifetime: Lifetime) {
        self.agents.lifetime = lifetime;
        self.agents.last_call = Some((self.now)());
    }

    pub fn lifetime(&self) -> Lifetime {
        self.agents.lifetime
    }

    /// Started for an agent, without a terminal.
    pub fn is_headless(&self) -> bool {
        self.agents.lifetime != Lifetime::Interactive
    }

    /// An agent (`identity`: client · worktree, maybe its label) called `op`.
    pub fn agent_called(&mut self, identity: &str, op: &str) {
        self.agents.last_call = Some((self.now)());
        let call = AgentCall {
            identity: identity.to_string(),
            at: instances::now_secs(),
            op: op.to_string(),
            ..AgentCall::default()
        };
        self.agents.calls.retain(|kept| kept.identity != identity);
        self.agents.calls.insert(0, call);
        self.agents.calls.truncate(AGENTS_KEPT);
    }

    /// The agents' latest calls, the latest first.
    pub fn agent_calls(&self) -> &[AgentCall] {
        &self.agents.calls
    }

    /// Writes the agents to the registry when one came, went or did something else, or called again a while later;
    /// or, at most once a second, when what runs for one changed (`testing 41/120`).
    pub(super) fn publish_agents(&mut self) {
        let calls: Vec<AgentCall> = self.agents.calls.iter().map(|call| self.with_doing(call)).collect();
        let now = (self.now)();
        let same = same_calls(&calls, &self.agents.published);
        let doing_same = calls.iter().zip(&self.agents.published).all(|(now, written)| same_doing(now, written));
        let too_soon = self.agents.published_at.is_some_and(|at| now.saturating_duration_since(at) < DOING_STEP);
        if same && (doing_same || too_soon) {
            return;
        }
        if instances::set_agents(&self.paths.state_dir, std::process::id(), calls.clone()).is_ok() {
            self.agents.published = calls;
            self.agents.published_at = Some(now);
        }
    }

    /// An agent's call with what of theirs runs now.
    fn with_doing(&self, call: &AgentCall) -> AgentCall {
        let doing = self.doing_for(Some(&call.identity));
        AgentCall {
            doing: doing.as_ref().map(|doing| doing.text.clone()),
            progress: doing.and_then(|doing| doing.progress),
            ..call.clone()
        }
    }

    /// `headlessIdleMinutes`, one at least.
    pub fn idle_limit(&self) -> Duration {
        let minutes = self.config[IDLE_MINUTES].as_u64().unwrap_or(IDLE_MINUTES_DEFAULT).max(1);
        Duration::from_secs(minutes * 60)
    }

    /// Once a second, headless: it ends when no agent called for `headlessIdleMinutes`, or its checkout is gone.
    pub(super) fn tick_headless(&mut self, now: Instant) {
        if !self.is_headless() || self.agents.ended.is_some() {
            return;
        }
        let idle = self.agents.last_call.is_some_and(|at| now.saturating_duration_since(at) >= self.idle_limit());
        let why = if worktrees::gone(&self.root, self.git_dir.as_deref()) {
            format!("{} is gone", self.root.display())
        } else if idle {
            format!("no agent called for {} min", self.idle_limit().as_secs() / 60)
        } else {
            return;
        };
        self.add_log(format!("Headless and {why} - stopping everything and quitting"), Hue::Yellow);
        self.agents.ended = Some(why);
    }

    /// Why this headless lazyrunner ends, once: it stops its apps and quits.
    pub fn headless_ended(&mut self) -> Option<String> {
        self.agents.ended.take()
    }
}

/// Whether two lists of calls say the same: the same agents doing the same, their times within a step.
fn same_calls(now: &[AgentCall], written: &[AgentCall]) -> bool {
    now.len() == written.len()
        && now.iter().zip(written).all(|(now, written)| {
            now.identity == written.identity
                && now.op == written.op
                && now.at.saturating_sub(written.at) < AGENT_TIME_STEP
        })
}

/// Whether two calls say the same of what runs for their agent.
fn same_doing(now: &AgentCall, written: &AgentCall) -> bool {
    now.doing == written.doing && now.progress == written.progress
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::super::tests::controller;
    use super::*;
    use crate::config::Toggle;
    use crate::testing::TempDir;

    #[tokio::test]
    async fn a_headless_lazyrunner_ends_when_idle_or_its_folder_goes_and_doesnt_restart_on_code_changes() {
        let temp = TempDir::new("controller-headless");
        let (mut agent, _events) = controller(&temp, json!({ "restartOnCodeChange": true, IDLE_MINUTES: 2 }));
        assert!(!agent.is_headless() && agent.setting(Toggle::RestartOnCodeChange));
        let start = Instant::now();
        agent.set_lifetime(Lifetime::Detached);
        assert!(agent.is_headless() && !agent.setting(Toggle::RestartOnCodeChange), "off headless");
        agent.tick_headless(start + Duration::from_secs(60));
        assert_eq!(agent.headless_ended(), None, "a minute without calls");
        agent.agent_called("claude-code · repo", "build");
        agent.agent_called("codex · repo", "status");
        agent.agent_called("claude-code · repo", "run_tests");
        let calls: Vec<(&str, &str)> =
            agent.agent_calls().iter().map(|call| (call.identity.as_str(), call.op.as_str())).collect();
        assert_eq!(calls, [("claude-code · repo", "run_tests"), ("codex · repo", "status")], "the latest first");
        agent.tick_headless(Instant::now() + Duration::from_secs(119));
        assert_eq!(agent.headless_ended(), None);
        agent.tick_headless(Instant::now() + Duration::from_secs(121));
        assert_eq!(agent.headless_ended().as_deref(), Some("no agent called for 2 min"));
        assert_eq!(agent.headless_ended(), None, "said once");

        let other = TempDir::new("controller-headless-gone");
        let (mut gone, _events) = controller(&other, json!({}));
        gone.set_lifetime(Lifetime::Session);
        gone.root = other.join("removed-worktree");
        gone.tick_headless(Instant::now());
        assert!(gone.headless_ended().is_some_and(|why| why.ends_with("removed-worktree is gone")));
    }

    #[test]
    fn calls_are_written_again_only_when_they_change_or_a_minute_later() {
        let call = |identity: &str, at: u64, op: &str| AgentCall {
            identity: identity.into(),
            at,
            op: op.into(),
            ..AgentCall::default()
        };
        let written = [call("a", 100, "build")];
        assert!(same_calls(&[call("a", 159, "build")], &written));
        assert!(!same_calls(&[call("a", 160, "build")], &written), "a minute later");
        assert!(!same_calls(&[call("a", 101, "status")], &written), "another op");
        assert!(!same_calls(&[call("b", 100, "build"), call("a", 100, "build")], &written), "another agent");
    }
}
