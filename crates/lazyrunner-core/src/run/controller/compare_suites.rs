//! Where a test suite can be compared (#118): the project's other worktrees with a lazyrunner open, whether their apps
//! run or not, what a suite is called there - an npm or Nx suite's key has its folder in it - and this worktree's half
//! of a comparison: a normal run of the suite, as `r` in the tests view starts it.

use std::path::{Path, PathBuf};
use std::time::Instant;

use super::compare::NONE_OPEN;
use super::own_state::{TESTS, own_state_dir};
use super::{Controller, RunState};
use crate::run::command_suite::CommandTests;
use crate::run::gate::Op;
use crate::run::suite_there::{Ask, Doing};
use crate::run::suites::{Runner, Status, Suite, TestResult};
use crate::run::worktrees;

/// Another worktree a suite can run in: its checkout, what it's called, its lazyrunner's control channel, and the
/// database both use when it's one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuiteThere {
    pub root: PathBuf,
    pub name: String,
    pub channel: String,
    pub shared_database: Option<String>,
}

/// This worktree's run of a suite for a comparison: its id, and when the suite's last run before it finished.
#[derive(Clone, Copy, Debug)]
pub struct RunHere {
    pub id: u64,
    before: Option<Instant>,
}

impl Controller {
    /// The other worktrees a suite can run in, by the open lazyrunners as last read; why there are none otherwise.
    pub fn suite_worktrees(&self) -> Result<Vec<SuiteThere>, String> {
        let sharing = self.sharing();
        let found: Vec<SuiteThere> = self
            .other_instances()
            .iter()
            .filter(|other| other.project == self.project.id && !other.runs(&self.root))
            .map(|other| {
                let root = PathBuf::from(&other.root);
                let shared = sharing.iter().find(|sharer| worktrees::same_path(&sharer.root, &root));
                SuiteThere {
                    name: self.worktree_name(&root),
                    channel: other.channel.clone(),
                    shared_database: shared.map(|sharer| sharer.database.clone()),
                    root,
                }
            })
            .collect();
        if found.is_empty() { Err(NONE_OPEN.into()) } else { Ok(found) }
    }

    /// What suite `key`'s run in `there` needs; `label` is a name no other run there has. Why it can't be asked for
    /// otherwise.
    pub fn suite_ask(&self, key: &str, there: &SuiteThere, label: String) -> Result<Ask, String> {
        let suite = self.suite(key).ok_or("the suite isn't here any more")?;
        let suite = moved(suite, &self.root, &there.root);
        let results = self.results_there(&there.root);
        if suite.key == key && results == self.tests_dir() {
            return Err(format!(
                "{} is a separate clone, and both keep this suite's results in one file - compare git worktrees instead",
                there.name
            ));
        }
        Ok(Ask {
            worktree: there.name.clone(),
            channel: there.channel.clone(),
            suite,
            results,
            state_dir: self.paths.state_dir.clone(),
            label,
        })
    }

    /// Where the lazyrunner in `root` keeps its suites' results: a worktree of this repo's list has a folder of its
    /// own, another clone's lazyrunner takes itself for the main checkout.
    fn results_there(&self, root: &Path) -> PathBuf {
        let listed = self.worktrees.entries.iter().flatten();
        if listed.into_iter().any(|entry| worktrees::same_path(&entry.worktree.path, root)) {
            return self.tests_dir_in(root);
        }
        own_state_dir(&self.state_dir, root).join(TESTS)
    }

    /// Runs suite `key` whole for a comparison made for `by` (none: you). None while other tests run here; why it
    /// can't otherwise.
    pub fn run_suite_to_compare(&mut self, key: &str, by: Option<&str>) -> Option<Result<RunHere, String>> {
        let Some(suite) = self.suite(key) else { return Some(Err("the suite isn't here any more".into())) };
        if suite.untested {
            return Some(Err("it has no tests".into()));
        }
        if self.tests_active() {
            return None;
        }
        let before = suite.finished;
        let latest = |controller: &Self| controller.latest_run(Op::Tests, by).map(|run| run.id);
        let last = latest(self);
        self.acting_for(by.map(str::to_string));
        self.run_tests(&[key.to_string()], false);
        self.acting_for(None);
        // What can't even start said why in the log.
        let why = || self.log.back().map_or_else(|| "it didn't start".to_string(), |entry| entry.text.clone());
        let id = latest(self).filter(|id| Some(*id) != last);
        Some(id.map(|id| RunHere { id, before }).ok_or_else(why))
    }

    /// Suite `key`'s results of `run`, once it has them; why it has none, once that's known.
    pub fn suite_ran_here(&self, key: &str, run: RunHere) -> Option<Result<Vec<TestResult>, String>> {
        let Some(suite) = self.suite(key) else { return Some(Err("the suite isn't here any more".into())) };
        if self.run_record(run.id).is_none_or(|record| record.state == RunState::Cancelled) {
            return Some(Err("the run was stopped".into()));
        }
        match suite.status {
            Status::Queued | Status::Running => None,
            Status::Error => Some(Err(format!("the suite didn't run: {}", suite.note))),
            Status::Passed | Status::Failed if suite.finished != run.before => Some(Ok(suite.tests.clone())),
            _ => Some(Err("the run left no results".into())),
        }
    }

    /// How far `run` is.
    pub fn suite_doing_here(&self, key: &str) -> Doing {
        let queued = self.gate_note(Op::Tests);
        let (note, running) =
            self.suite(key).map_or(("", false), |suite| (suite.note.as_str(), suite.status == Status::Running));
        match (queued.is_empty(), note.is_empty() || running) {
            (false, _) => Doing::Waiting(queued),
            (true, false) => Doing::Waiting(note.to_string()),
            (true, true) => Doing::Testing(running.then(|| self.test_progress())),
        }
    }

    /// Stops `run` of suite `key` - unless it's over, or other suites run with it: false when it goes on for them.
    pub fn stop_suite_here(&mut self, key: &str, run: RunHere) -> bool {
        if self.test_run_id() != Some(run.id) {
            return true;
        }
        if self.suites.iter().flatten().any(|suite| suite.is_active() && suite.key != key) {
            return false;
        }
        self.stop_tests(false);
        true
    }
}

/// `suite` as the checkout in `to` has it when it's in the one in `from`, without results.
fn moved(suite: &Suite, from: &Path, to: &Path) -> Suite {
    let there = |path: &Path| moved_path(path, from, to);
    let (key, runner) = match &suite.runner {
        // Its key is its path from the root.
        Runner::Dotnet { project } => (suite.key.clone(), Runner::Dotnet { project: there(project) }),
        Runner::Npm { dir, vitest } => {
            let folder = there(dir);
            (rekeyed(&suite.key, dir, &folder), Runner::Npm { dir: folder, vitest: *vitest })
        }
        Runner::Nx { workspace, project } => {
            let folder = there(workspace);
            (rekeyed(&suite.key, workspace, &folder), Runner::Nx { workspace: folder, project: project.clone() })
        }
        // Its key is its folder from the root.
        Runner::Command(tests) => {
            let tests = CommandTests { root: there(&tests.root), own_target: None, ..(**tests).clone() };
            (suite.key.clone(), Runner::Command(Box::new(tests)))
        }
    };
    Suite::new(key, suite.name.clone(), runner)
}

/// `path` in `to` instead of `from`, the rest of it letter for letter: a suite's key holds its folder as the profile
/// spells it, `.` and `./web` too.
fn moved_path(path: &Path, from: &Path, to: &Path) -> PathBuf {
    let [text, from, to] = [path, from, to].map(|path| path.display().to_string());
    let [from, to] = [&from, &to].map(|root| root.trim_end_matches(['/', '\\']));
    match text.split_at_checked(from.len()) {
        Some((root, rest)) if root.eq_ignore_ascii_case(from) && (rest.is_empty() || rest.starts_with(['/', '\\'])) => {
            format!("{to}{rest}").into()
        }
        _ => path.to_path_buf(),
    }
}

fn rekeyed(key: &str, from: &Path, to: &Path) -> String {
    key.replacen(&from.display().to_string(), &to.display().to_string(), 1)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::super::tests::controller;
    use super::*;
    use crate::run::suites::discover;
    use crate::testing::{TempDir, other_lazyrunner, sample_repo, write};

    fn suite(key: &str) -> Suite {
        Suite::new(key, "Cart", Runner::Dotnet { project: "Cart.Tests.csproj".into() })
    }

    #[tokio::test]
    async fn the_worktrees_a_suite_can_run_in_are_the_ones_with_a_lazyrunner_whatever_runs_there() {
        let temp = TempDir::new("suite-worktrees");
        let (mut controller, _events) = controller(&temp, json!({}));
        assert_eq!(controller.suite_worktrees().unwrap_err(), NONE_OPEN);
        let root = temp.join("repo-fix");
        let there = root.display().to_string();
        let other = other_lazyrunner(&controller.paths.state_dir, (&there, &controller.project.id, "1.0.0"), &[]);
        controller.read_instances(Duration::ZERO);
        let found = controller.suite_worktrees().unwrap();
        let channel = other.channel;
        assert_eq!(found, [SuiteThere { root, name: "repo-fix".into(), channel, shared_database: None }]);
        assert!(controller.suite_ask("dotnet:none", &found[0], "one".into()).is_err(), "no such suite here");
    }

    #[tokio::test]
    async fn another_clones_results_are_read_where_it_keeps_them_and_never_taken_from_the_file_both_write() {
        let temp = TempDir::new("suite-clones");
        let (mut controller, _events) = controller(&temp, json!({}));
        let clone = temp.join("clone");
        std::fs::create_dir_all(clone.join(".git")).unwrap();
        let there = SuiteThere { root: clone, name: "clone".into(), channel: "none".into(), shared_database: None };
        let dir = controller.root.join("web");
        let web = Suite::new(format!("npm:{}", dir.display()), "Web", Runner::Npm { dir, vitest: false });
        let key = web.key.clone();
        controller.suites = Some(vec![suite("dotnet:cart"), web]);
        let ask = controller.suite_ask(&key, &there, "one".into()).unwrap();
        assert_eq!((&ask.results, ask.suite.key == key), (&controller.state_dir.join(TESTS), false));
        let refused = controller.suite_ask("dotnet:cart", &there, "one".into()).err().unwrap();
        assert!(refused.contains("both keep this suite's results in one file"), "{refused}");
    }

    #[test]
    fn a_suite_is_found_in_the_other_worktree_by_the_key_it_has_there() {
        let temp = TempDir::new("suite-moved");
        let [here, fix] = ["repo", "repo-fix"].map(|name| {
            let root = sample_repo(&temp.join(name));
            let package = r#"{ "name": "shop", "scripts": { "test": "jest" } }"#;
            write(root.join("web").join("shop").join("package.json"), package);
            write(root.join("tests/Cart.Tests/Cart.Tests.csproj"), "<Project>Microsoft.NET.Test.Sdk</Project>");
            root
        });
        let project = crate::profile::import(
            &crate::testing::sample_profile(),
            &crate::profile::ProfileDirs { user: temp.join("p"), bundled: temp.join("b"), only: None },
        );
        let apps = project.unwrap().apps;
        let (mine, theirs) = (discover(&here, &apps), discover(&fix, &apps));
        assert_eq!(mine.len(), 2, "{mine:?}");
        for (mine, theirs) in mine.iter().zip(&theirs) {
            let moved = moved(mine, &here, &fix);
            assert_eq!((&moved.key, &moved.runner), (&theirs.key, &theirs.runner));
        }
    }

    #[test]
    fn a_folder_is_moved_as_its_spelled() {
        let root = |name: &str| Path::new("/work").join(name);
        let (from, to) = (root("sample"), root("sample-fix"));
        for dir in [".", "./web", "web/./shop", "web"] {
            let folder = from.join(dir);
            let suite =
                Suite::new(format!("npm:{}", folder.display()), "Web", Runner::Npm { dir: folder, vitest: false });
            let there = moved(&suite, &from, &to);
            assert_eq!(there.key, format!("npm:{}", to.join(dir).display()));
            let Runner::Npm { dir: moved, .. } = there.runner else { panic!("another runner") };
            assert_eq!(moved.display().to_string(), to.join(dir).display().to_string(), "to the letter");
        }
        let elsewhere = root("sample-old").join("web");
        assert_eq!(moved_path(&elsewhere, &from, &to), elsewhere, "not in it, though it starts the same");
    }

    #[test]
    fn an_nx_projects_key_keeps_its_project() {
        let runner = Runner::Nx { workspace: "/work/sample/web".into(), project: "ui".into() };
        let suite = Suite::new("nx:/work/sample/web:ui", "ui", runner);
        let there = moved(&suite, Path::new("/work/sample"), Path::new("/work/sample-fix"));
        assert_eq!(there.key, "nx:/work/sample-fix/web:ui");
        assert_eq!(there.runner, Runner::Nx { workspace: "/work/sample-fix/web".into(), project: "ui".into() });
    }

    #[tokio::test]
    async fn a_run_here_waits_for_other_tests_and_is_stopped_only_when_its_the_comparisons_own() {
        let temp = TempDir::new("suite-here");
        let (mut controller, _events) = controller(&temp, json!({}));
        let (mut cart, mut other) = (suite("dotnet:cart"), suite("dotnet:other"));
        other.status = Status::Running;
        cart.status = Status::Passed;
        controller.suites = Some(vec![cart, other]);
        assert!(controller.run_suite_to_compare("dotnet:cart", None).is_none(), "other tests run");
        controller.suites.as_mut().unwrap()[1].status = Status::Idle;
        // A run under way, as the gate has it.
        controller.test_queue = vec!["dotnet:cart".into()];
        assert!(controller.gate_go(Op::Tests));
        let run = RunHere { id: controller.test_run_id().unwrap(), before: None };
        let set = |controller: &mut Controller, at: usize, status| {
            controller.suites.as_mut().unwrap()[at].status = status;
        };
        set(&mut controller, 0, Status::Running);
        assert!(controller.suite_ran_here("dotnet:cart", run).is_none());
        set(&mut controller, 1, Status::Queued);
        assert!(!controller.stop_suite_here("dotnet:cart", run), "somebody's other suite joined it");
        assert!(controller.tests_active());
        set(&mut controller, 1, Status::Idle);
        let earlier = RunHere { id: run.id + 1, before: None };
        assert!(controller.stop_suite_here("dotnet:cart", earlier) && controller.tests_active(), "not that run");
        assert!(controller.stop_suite_here("dotnet:cart", run) && !controller.tests_active());
        assert_eq!(controller.suite_ran_here("dotnet:cart", run), Some(Err("the run was stopped".into())));
        set(&mut controller, 0, Status::Error);
        controller.suites.as_mut().unwrap()[0].note = "build failed".into();
        let run = RunHere { id: controller.end_test_run(None, &[]), before: None };
        let failed = controller.suite_ran_here("dotnet:cart", run);
        assert_eq!(failed, Some(Err("the suite didn't run: build failed".into())));
        set(&mut controller, 0, Status::Passed);
        let old = controller.suite_ran_here("dotnet:cart", run);
        assert_eq!(old, Some(Err("the run left no results".into())), "it finished nothing since");
        controller.suites.as_mut().unwrap()[0].finished = Some(Instant::now());
        assert_eq!(controller.suite_ran_here("dotnet:cart", run), Some(Ok(Vec::new())));
    }
}
