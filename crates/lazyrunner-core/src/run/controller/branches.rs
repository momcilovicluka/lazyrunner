//! The repo's branches in the controller (#36): read in the background - the branches whenever asked, the open pull
//! requests through `gh` (or what stands in for it) when asked - and `git switch` here, in the background, followed at
//! once by everything a branch change does: what changed for running, the migrations, the apps restarted.

use super::Controller;
use crate::output::Hue;
use crate::run::Event;
use crate::run::branches::{self, Switch};

impl Controller {
    /// Reads the branches again in the background; what an earlier read still says is dropped.
    pub fn refresh_branches(&mut self) {
        self.branches.generation += 1;
        self.branches.reading = true;
        let (root, events, generation) = (self.root.clone(), self.events.clone(), self.branches.generation);
        std::thread::spawn(move || {
            let listing = branches::read(&root);
            let _ = events.send(Event::Branches { generation, listing });
        });
    }

    /// Reads the open pull requests in the background, through [`Controller::pull_requests`].
    pub fn read_pulls(&mut self) {
        self.branches.pulls_generation += 1;
        self.branches.pulls_reading = true;
        self.branches.pulls_asked = Some(std::time::Instant::now());
        let (root, events, generation) = (self.root.clone(), self.events.clone(), self.branches.pulls_generation);
        let read = self.pull_requests;
        std::thread::spawn(move || {
            let pulls = read(&root);
            let _ = events.send(Event::Pulls { generation, pulls });
        });
    }

    /// The running apps a branch switch restarts (they build), and those that keep running (they watch their own
    /// files), by name.
    pub fn branch_switch_restarts(&self) -> (Vec<String>, Vec<String>) {
        let running = self.keys().into_iter().filter(|key| self.is_running(key));
        let (watching, restarting): (Vec<String>, Vec<String>) =
            running.partition(|key| self.app(key).is_some_and(|app| app.traits().watches_own_files));
        let names = |keys: Vec<String>| -> Vec<String> {
            keys.iter().filter_map(|key| self.app(key).map(|app| app.name.clone())).collect()
        };
        (names(restarting), names(watching))
    }

    /// `git switch` to `switch`'s branch here, in the background: one at a time.
    pub fn switch_branch(&mut self, switch: Switch) {
        if let Some(branch) = &self.switching_branch {
            self.add_log(format!("Still switching to {branch} - one at a time"), Hue::Gray);
            return;
        }
        self.switching_branch = Some(switch.branch.clone());
        self.add_log(format!("Switching this worktree to {}…", switch.branch), Hue::Cyan);
        let (root, events) = (self.root.clone(), self.events.clone());
        std::thread::spawn(move || {
            let result = branches::switch(&root, &switch);
            let _ = events.send(Event::BranchSwitched { switch, result });
        });
    }

    /// A switch ended: on its branch, what a branch change does runs now and the screen is told; else why not, said.
    /// The branches and worktrees are read again.
    pub(super) fn branch_switch_ended(&mut self, switch: Switch, result: Result<(), String>) {
        self.switching_branch = None;
        match result {
            Ok(()) => {
                let from = self.branch.clone();
                self.add_log(format!("✓ Switched this worktree to {}", switch.branch), Hue::Green);
                self.settle_branch_now();
                self.branch_switched = Some((from, switch.branch));
            }
            Err(why) => self.add_log(format!("✗ Not switched to {}: {why}", switch.branch), Hue::Yellow),
        }
        self.refresh_branches();
        self.refresh_worktrees();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::tests::controller;
    use crate::run::Event;
    use crate::run::branches::Switch;
    use crate::run::pulls::{Pull, Pulls};
    use crate::run::tools;
    use crate::testing::{TempDir, write};

    fn no_gh(_: &std::path::Path) -> Pulls {
        Pulls::Read(vec![Pull { number: 7, head: "fix".into(), ..Pull::default() }])
    }

    /// The next switch's end, within a while.
    async fn ended(events: &mut tokio::sync::mpsc::UnboundedReceiver<Event>) -> Event {
        let next = async {
            loop {
                match events.recv().await {
                    Some(event @ Event::BranchSwitched { .. }) => return event,
                    Some(_) => {}
                    None => panic!("the events ended"),
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(30), next).await.expect("the switch ended")
    }

    #[tokio::test]
    async fn a_switch_here_moves_the_branch_at_once_and_one_over_changes_is_refused() {
        let temp = TempDir::new("branch-switch");
        let (mut controller, mut events) = controller(&temp, serde_json::json!({}));
        controller.pull_requests = no_gh;
        let root = controller.root.clone();
        if tools::git(&root, &["branch", "fix"]).is_none() {
            return;
        }
        controller.branch = "main".into();
        controller.switch_branch(Switch { branch: "fix".into(), remote: None });
        controller.switch_branch(Switch { branch: "main".into(), remote: None });
        assert!(controller.log.back().is_some_and(|entry| entry.text.contains("one at a time")));
        let event = ended(&mut events).await;
        controller.handle(event);
        assert_eq!(controller.branch, "fix", "acted on at once, not after the settle");
        let moment = controller.moments.items.back().map(|moment| (moment.kind, moment.text.as_str()));
        assert_eq!(moment, Some((crate::run::moments::Kind::Branch, "branch main → fix")), "on the heatmap's axis");
        assert_eq!(controller.branch_switched, Some(("main".into(), "fix".into())));
        assert!(controller.branch_changes.as_ref().is_some_and(|(from, to, _)| from == "main" && to == "fix"));
        assert!(controller.switching_branch.is_none() && controller.branches.reading, "read again");

        write(root.join("Sample.sln"), "changed\n");
        controller.switch_branch(Switch { branch: "main".into(), remote: None });
        let event = ended(&mut events).await;
        controller.handle(event);
        assert_eq!(controller.branch, "fix");
        let said = controller.log.back().map(|entry| entry.text.clone()).unwrap_or_default();
        assert!(said.contains("Not switched to main") && said.contains("commit or stash first"), "{said}");
    }

    #[tokio::test]
    async fn the_pull_requests_come_from_what_stands_in_for_gh() {
        let temp = TempDir::new("branch-pulls");
        let (mut controller, mut events) = controller(&temp, serde_json::json!({}));
        controller.pull_requests = no_gh;
        controller.read_pulls();
        assert!(controller.branches.pulls_reading && controller.branches.pulls == Pulls::Unread);
        let pulled = loop {
            match events.recv().await {
                Some(event @ Event::Pulls { .. }) => break event,
                Some(_) => {}
                None => panic!("no pull requests"),
            }
        };
        controller.handle(pulled);
        assert!(!controller.branches.pulls_reading);
        assert_eq!(controller.branches.pulls.from("fix").map(|pull| pull.number), Some(7));
    }
}
