//! A worktree's own state (#36): what lazyrunner keeps of the checkout it runs - the apps' last runs and log files,
//! build stamps and warnings, the build maps and profiles, the dependency audits, the kept log levels, the test
//! history, runs and coverage. The main checkout keeps it in the project's state folder, as before; a linked
//! worktree in a folder of its own under it ([`worktrees::state_folder`]). Switching to another worktree in place
//! loads that one's.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{Controller, log_levels};
use crate::output::Hue;
use crate::profile::App;
use crate::run::{audit, build_map, coverage, diff, profile, test_history, tools, worktrees};

/// The folder results under the own state folder: test history, runs and coverage, suites' merged files.
pub(super) const TESTS: &str = "tests";
/// The apps' log files under it.
pub(super) const LOGS: &str = "logs";

/// The own state folder of the checkout in `root`, made on first use.
pub(super) fn own_state_dir(state_dir: &Path, root: &Path) -> PathBuf {
    let dir = worktrees::state_folder(state_dir, root, tools::git_dir(root).as_deref());
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// What's read from a worktree's own state folder.
pub(super) struct OwnState {
    pub runs: HashMap<String, diff::Digest>,
    pub audits: audit::Audits,
    pub log_levels: log_levels::LogLevels,
    pub build_runs: HashMap<String, build_map::BuildRun>,
    pub profiles: HashMap<String, Vec<profile::Profile>>,
    pub build_warnings: HashMap<String, diff::Warnings>,
    pub test_history: test_history::TestHistory,
    pub test_runs: test_history::TestRuns,
    pub coverage: coverage::CoverageHistory,
}

impl OwnState {
    /// Reads it from `dir`, for `apps` (the .NET ones have profiles).
    pub fn load(dir: &Path, apps: &[App]) -> Self {
        let dotnet = || apps.iter().filter(|app| app.is_dotnet());
        let tests = dir.join(TESTS);
        Self {
            runs: diff::load(dir),
            audits: audit::load(dir),
            log_levels: log_levels::load(dir),
            build_runs: (apps.iter())
                .filter_map(|app| build_map::load(dir, &app.key))
                .map(|run| (run.key.clone(), run))
                .collect(),
            profiles: dotnet()
                .map(|app| (app.key.clone(), profile::load(dir, &app.key)))
                .filter(|(_, kept)| !kept.is_empty())
                .collect(),
            build_warnings: diff::load_builds(dir),
            test_history: test_history::TestHistory::load(&tests),
            test_runs: test_history::TestRuns::load(&tests),
            coverage: coverage::CoverageHistory::load(&tests),
        }
    }
}

impl Controller {
    /// After a switch to another worktree in place: its own state folder, and what's kept in it, in place of the
    /// one before's. The apps stopped already, so their log files start there.
    pub(super) fn switch_own_state(&mut self, own: PathBuf) {
        if own == self.own_dir {
            return;
        }
        let _ = std::fs::create_dir_all(&own);
        self.own_dir = own;
        let OwnState {
            mut runs,
            audits,
            log_levels,
            build_runs,
            profiles,
            build_warnings,
            test_history,
            test_runs,
            coverage,
        } = OwnState::load(&self.own_dir, &self.project.apps);
        (self.audits, self.log_levels, self.build_runs, self.profiles) = (audits, log_levels, build_runs, profiles);
        (self.build_warnings, self.test_history, self.test_runs, self.coverage) =
            (build_warnings, test_history, test_runs, coverage);
        self.builds_began.clear();
        self.code_map = super::code_map::CodeMapJob::default();
        let logs = self.own_dir.join(LOGS);
        let mut problems = Vec::new();
        for state in &mut self.states {
            state.previous = runs.remove(&state.key);
            if let Err(error) = state.open_log(&logs) {
                problems.push(format!("! {}'s output isn't saved to a log file ({error})", state.key));
            }
        }
        for problem in problems {
            self.add_log(problem, Hue::Yellow);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::super::tests::controller;
    use super::TESTS;
    use crate::run::session;
    use crate::run::suites::{Outcome, TestResult};
    use crate::run::test_history;
    use crate::testing::TempDir;

    fn git(dir: &Path, args: &[&str]) {
        let done =
            std::process::Command::new("git").current_dir(dir).args(["-c", "core.autocrlf=false"]).args(args).output();
        assert!(done.is_ok_and(|done| done.status.success()), "git {args:?}");
    }

    fn passed() -> TestResult {
        TestResult {
            name: "Orders.Tests.Adds".into(),
            outcome: Outcome::Passed,
            ms: 3.0,
            message: String::new(),
            stack: String::new(),
        }
    }

    #[tokio::test]
    async fn each_worktree_keeps_its_own_session_and_test_history_and_the_main_checkout_keeps_its_paths() {
        let temp = TempDir::new("own-state");
        let (mut controller, _events) = controller(&temp, json!({ "restoreSession": true }));
        let main = controller.root.clone();
        assert_eq!(
            controller.own_state(),
            controller.state_folder(),
            "the main checkout's state is where it always was"
        );
        let (a, b) = (temp.join("wt-a"), temp.join("wt-b"));
        for (folder, branch) in [(&a, "a"), (&b, "b")] {
            git(&main, &["worktree", "add", "-q", "-b", branch, &folder.display().to_string()]);
        }
        assert!(controller.moments.items.is_empty(), "opening isn't a switch");
        controller.set_root(&a);
        let moment = controller.moments.items.back().map(|moment| (moment.kind, moment.text.as_str()));
        assert_eq!(moment, Some((crate::run::moments::Kind::Worktree, "switched to the worktree wt-a")));
        let own_a = controller.own_state().to_path_buf();
        assert!(own_a.starts_with(controller.state_folder().join("worktrees")), "{}", own_a.display());
        controller.save_session(json!({ "view": "a" }));
        controller.test_history.record("orders", None, &[passed()]);
        controller.test_history.save(&own_a.join(TESTS)).unwrap();
        controller.set_root(&b);
        let own_b = controller.own_state().to_path_buf();
        assert_ne!(own_a, own_b);
        assert!(controller.test_history.0.is_empty(), "b's history isn't a's");
        assert!(!own_b.join(session::FILE).exists() && !own_b.join(TESTS).join(test_history::FILE).exists());
        controller.set_root(&main);
        assert_eq!(controller.own_state(), controller.state_folder());
        assert!(!controller.state_folder().join(session::FILE).exists(), "a's session isn't the main checkout's");
        assert!(controller.test_history.0.is_empty());
        controller.set_root(&a);
        controller.load_session();
        assert!(
            controller.resume.as_ref().is_some_and(|kept| kept.view == json!({ "view": "a" })),
            "a's session is a's"
        );
        assert!(controller.test_history.suite("orders").is_some(), "and so is its history");
    }
}
