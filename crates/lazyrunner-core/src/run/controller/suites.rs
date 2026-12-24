//! Running the test suites (T): several at once in the background, up to `"testParallelism"` (half the cores by
//! default), so the running apps stay responsive. The .NET suites build together first, in one MSBuild run (the
//! projects they share build once), then run with --no-build side by side. An app's build stops that test build,
//! which runs again after it (they share obj and bin); npm ci stops the suites that run from its folder. A test run
//! takes a slot at the machine-wide run gate before its build or first suite starts, and gives it back once it's
//! over or stopped (#36); its results are kept for whom it ran.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::Controller;
use super::gate::RunState;
use crate::config::Toggle;
use crate::output::{Hue, strip_ansi};
use crate::profile::AppKind;
use crate::run::build::{self, ToolLine};
use crate::run::child::Child;
use crate::run::coverage;
use crate::run::gate::Op;
use crate::run::history::Kind;
use crate::run::suites::{self, MAX_OUTPUT, Outcome, Runner, Status, Suite};
use crate::run::{Tag, format_duration};

/// Lines of a failed test build shown when it named no errors.
const BUILD_TAIL: usize = 40;
/// Characters of test names a run of the failed tests passes at most (cmd.exe, which npm runs scripts with, takes
/// 8191); more failed tests than that and the whole suite runs.
const MAX_NAMES: usize = 6000;

/// What a suite says whose tests run again pass, while its last full run didn't get to them all.
const BROKEN_BEFORE: &str = "its last full run broke off - ";

/// The test build: the queued .NET suites' projects, built in one MSBuild run.
pub struct TestBuild {
    pub id: u64,
    pub keys: Vec<String>,
    pub started: Instant,
    /// Projects built so far.
    pub done: usize,
    /// The output worth showing (no warnings), the newest last.
    pub output: VecDeque<String>,
    lines: Vec<String>,
    child: Child,
}

/// What a run that left no results said went wrong: its first line naming something missing or an error, to its
/// first full stop ("Test environment jest-environment-jsdom cannot be found").
fn reason(lines: &[String]) -> Option<String> {
    const SIGNS: [&str; 7] =
        ["cannot be found", "Cannot find", "not found", "is not recognized", "error TS", "Error: ", "No module named"];
    let line = lines
        .iter()
        .map(|line| line.trim())
        .find(|line| !line.contains("Validation Error") && SIGNS.iter().any(|sign| line.contains(sign)))?;
    let sentence = line.split(". ").next().unwrap_or(line).trim_end_matches('.');
    Some(sentence.chars().take(160).collect())
}

/// Why a `dotnet test` run, or a command app's, that says it failed left no failed test: its test host crashed, say, and
/// the tests after that never ran. None when it didn't.
fn broke_off(suite: &Suite, code: Option<i32>) -> Option<String> {
    const SIGNS: [&str; 3] = ["crashed", "aborted", "no tests ran"];
    if suite.runner.command().is_some_and(|tests| tests.only_none_asked(&suite.lines)) {
        return None;
    }
    let ended = match (&suite.runner, code) {
        (_, Some(0)) | (Runner::Npm { .. } | Runner::Nx { .. }, _) | (Runner::Dotnet { .. }, None) => return None,
        (_, Some(code)) => format!("exit code {code}"),
        (Runner::Command(_), None) => "it was stopped from outside".into(),
    };
    let signs = || suite.lines.iter().find(|line| SIGNS.iter().any(|sign| line.contains(sign)));
    let said = signs().map(|line| line.trim().chars().take(160).collect());
    let said = said.or_else(|| suite.runner.command().and_then(|_| reason(&suite.lines)));
    let why = said.map_or_else(String::new, |said: String| format!(": {said}"));
    Some(format!("the run failed without a failed test ({ended}){why}"))
}

/// What installs a suite's packages, as its note says it.
fn install_name(runner: &Runner) -> &'static str {
    if runner.command().is_some() { "its install" } else { "npm ci" }
}

/// The suites' results added up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
    /// Suites that didn't run (their build failed, they left no results).
    pub errors: usize,
    /// Suites with results.
    pub ran: usize,
}

impl Controller {
    /// Where the suites' results and logs are kept.
    pub fn tests_dir(&self) -> PathBuf {
        self.own_dir.join(super::own_state::TESTS)
    }

    /// T: looks for the suites (and their last results) in the background; they arrive as `Event::Suites`. Again
    /// each time, to find new ones, unless tests are running.
    pub fn find_suites(&mut self) {
        if self.finding_suites || self.tests_active() {
            return;
        }
        self.finding_suites = true;
        let (root, apps, dir, events) = (self.root.clone(), self.apps.clone(), self.tests_dir(), self.events.clone());
        tokio::task::spawn_blocking(move || {
            let mut found = suites::discover(&root, &apps);
            for suite in &mut found {
                suite.load_last(&dir);
            }
            let _ = events.send(crate::run::Event::Suites(found));
        });
    }

    /// Whether the suites are being looked for.
    pub fn finding_suites(&self) -> bool {
        self.finding_suites
    }

    /// The suites were found: the ones already known keep what they have (results, a run going on).
    pub(super) fn suites_found(&mut self, found: Vec<Suite>) {
        self.finding_suites = false;
        let mut known = self.suites.take().unwrap_or_default();
        let mut suites: Vec<Suite> = Vec::new();
        for suite in found {
            match known.iter().position(|old| old.key == suite.key) {
                Some(at) => {
                    let mut known = known.remove(at);
                    known.app = suite.app; // the profile may have changed
                    known.coverage.coverlet = suite.coverage.coverlet;
                    if suite.runner.command().is_some() && !known.is_active() {
                        let own = known.runner.command_mut().and_then(|tests| tests.own_target.take());
                        known.runner = suite.runner; // and how its tests run is in it
                        if let Some(tests) = known.runner.command_mut() {
                            tests.own_target = own;
                        }
                    }
                    suites.push(known);
                }
                None => suites.push(suite),
            }
        }
        suites.extend(known.into_iter().filter(Suite::is_active));
        if suites.iter().all(|suite| suite.untested) {
            self.add_log(
                "No tests found: .NET projects referencing Microsoft.NET.Test.Sdk, npm apps whose test script runs \
                 jest or vitest, Nx projects with a test target, Python, Go, Rust or command apps with \"tests\".",
                Hue::Yellow,
            );
        }
        self.suites = Some(suites);
        self.check_packages();
        self.prune_test_watch();
    }

    /// Whether each npm and Nx suite's packages are there (when found, before a run, after npm ci).
    pub(super) fn check_packages(&mut self) {
        for suite in self.suites.iter_mut().flatten() {
            suite.needs_packages = crate::run::tools::packages_problem(&suite.runner);
        }
    }

    pub fn suite(&self, key: &str) -> Option<&Suite> {
        self.suites.as_ref()?.iter().find(|suite| suite.key == key)
    }

    pub(super) fn suite_mut(&mut self, key: &str) -> Option<&mut Suite> {
        self.suites.as_mut()?.iter_mut().find(|suite| suite.key == key)
    }

    fn all_suites(&self) -> impl Iterator<Item = &Suite> {
        self.suites.iter().flatten()
    }

    /// Whether tests are queued, building or running.
    pub fn tests_active(&self) -> bool {
        self.test_build.is_some() || self.all_suites().any(Suite::is_active)
    }

    /// When the test run under way began.
    pub fn test_run_started(&self) -> Option<Instant> {
        self.tests_started
    }

    /// How many suites run at once: `"testParallelism"`, or half the cores.
    pub fn test_parallelism(&self) -> usize {
        match self.config["testParallelism"].as_u64() {
            Some(count) if count > 0 => count as usize,
            _ => std::thread::available_parallelism().map_or(1, |cores| (cores.get() / 2).max(1)),
        }
    }

    pub fn test_totals(&self) -> Totals {
        self.totals(|_| true)
    }

    fn totals(&self, counted: impl Fn(&Suite) -> bool) -> Totals {
        self.all_suites().filter(|suite| counted(suite)).fold(Totals::default(), |totals, suite| Totals {
            passed: totals.passed + suite.passed,
            failed: totals.failed + suite.failed,
            skipped: totals.skipped + suite.skipped,
            errors: totals.errors + usize::from(suite.status == Status::Error),
            ran: totals.ran + usize::from(suite.last_run.is_some()),
        })
    }

    /// The suite's log file, with what a running suite printed so far; `None` before its first run.
    pub fn suite_log(&self, key: &str) -> Option<PathBuf> {
        let suite = self.suite(key)?;
        let file = suite.log_file(&self.tests_dir());
        if suite.status == Status::Running {
            let _ = std::fs::write(&file, suite.log_text());
        }
        file.is_file().then_some(file)
    }

    /// r, R, f, F: queues these suites (only their failed tests with `failed_only`).
    pub fn run_tests(&mut self, keys: &[String], failed_only: bool) {
        self.test_watch.ran_by_hand(keys);
        self.check_packages();
        let mut queued = Vec::new();
        // Suites that can't run for want of packages: one line per folder, not one per suite.
        let mut missing: Vec<(String, usize)> = Vec::new();
        for key in keys {
            let Some(suite) = self.suite(key) else { continue };
            if suite.untested {
                continue;
            }
            if let Some(problem) = suite.needs_packages.clone() {
                match missing.iter_mut().find(|(known, _)| *known == problem) {
                    Some((_, count)) => *count += 1,
                    None => missing.push((problem, 1)),
                }
                continue;
            }
            let failed: Vec<String> = suite
                .tests
                .iter()
                .filter(|test| test.outcome == Outcome::Failed)
                .map(|test| test.name.clone())
                .collect();
            if suite.is_active() || (failed_only && failed.is_empty()) {
                continue;
            }
            queued.extend(self.queue_suite(key, failed_only.then_some(failed)));
        }
        for (problem, count) in &missing {
            let suites = if *count == 1 { "1 suite".to_string() } else { format!("{count} suites") };
            self.add_log(format!("{suites} can't run: {problem} - i installs the packages"), Hue::Yellow);
        }
        if queued.is_empty() {
            if missing.is_empty() {
                let why =
                    if failed_only { "No failed tests to run again." } else { "Those tests are already running." };
                self.add_log(why, Hue::DarkGray);
            }
            return;
        }
        let now = (self.now)();
        self.tests_started.get_or_insert(now);
        let what = if queued.len() == 1 { queued.remove(0) } else { format!("{} test suites", queued.len()) };
        let only = if failed_only { " (failed tests only)" } else { "" };
        let at_once = self.test_parallelism();
        self.add_log(format!("Running tests: {what}{only}, up to {at_once} at once"), Hue::Cyan);
        self.pump_tests();
    }

    /// Alt+f in the tests view: these suites' flaky tests again - those that failed and passed on the same code.
    pub fn run_flaky(&mut self, keys: &[String]) {
        let mut queued = Vec::new();
        for key in keys {
            let Some(suite) = self.suite(key).filter(|suite| !suite.is_active() && suite.needs_packages.is_none())
            else {
                continue;
            };
            let Some(history) = self.test_history.suite(key) else { continue };
            let flaky: Vec<String> = suite
                .tests
                .iter()
                .filter(|test| history.story(&test.name).flaky.is_some())
                .map(|test| test.name.clone())
                .collect();
            if !flaky.is_empty() {
                queued.extend(self.queue_suite(key, Some(flaky)));
            }
        }
        if queued.is_empty() {
            self.add_log("No flaky tests to run again.", Hue::DarkGray);
            return;
        }
        let now = (self.now)();
        self.tests_started.get_or_insert(now);
        let what = if queued.len() == 1 { queued.remove(0) } else { format!("{} test suites", queued.len()) };
        self.add_log(format!("Running tests: {what} (flaky tests only)"), Hue::Cyan);
        self.pump_tests();
    }

    /// One test of a suite (picked in the tests view); its result joins the suite's.
    pub fn run_test(&mut self, key: &str, test: &str) {
        match self.suite(key) {
            None => return,
            Some(suite) if suite.is_active() => {
                let text = format!("{} is already running.", suite.name);
                self.add_log(text, Hue::DarkGray);
                return;
            }
            Some(_) => {}
        }
        self.queue_suite(key, Some(vec![test.to_string()]));
        let now = (self.now)();
        self.tests_started.get_or_insert(now);
        let said = match test.strip_suffix(suites::UNDER) {
            Some(class) => format!("Running the tests in {class}"),
            None => format!("Running 1 test: {test}"),
        };
        self.add_log(said, Hue::Cyan);
        self.pump_tests();
    }

    /// Runs every test under `class` - a class's or a namespace's full name - in one run of its suite; their results
    /// join the suite's, as one test's do.
    pub fn run_class(&mut self, key: &str, class: &str) {
        let class = class.trim_end_matches(['*', '.']);
        self.run_test(key, &format!("{class}{}", suites::UNDER));
    }

    /// Puts a suite in the queue (only the `rerun` tests, when there are some); its name.
    fn queue_suite(&mut self, key: &str, rerun: Option<Vec<String>>) -> Option<String> {
        let suite = self.suite_mut(key)?;
        suite.before = suite.status;
        suite.status = Status::Queued;
        suite.note.clear();
        suite.built = false;
        suite.failed_only = rerun.is_some();
        suite.rerun = rerun.unwrap_or_default();
        let name = suite.name.clone();
        self.test_queue.push(key.to_string());
        if !self.run_keys.iter().any(|known| known == key) {
            self.run_keys.push(key.to_string());
        }
        Some(name)
    }

    /// s in the tests view, and quitting: stops the running suites and the test build, and drops the queue (the
    /// queued suites keep their last results).
    pub fn stop_tests(&mut self, quiet: bool) {
        self.test_watch.drop_pending();
        let dir = self.tests_dir();
        if let Some(build) = self.test_build.take() {
            build.child.kill();
        }
        let mut stopped = Vec::new();
        let mut queued = false;
        for suite in self.suites.iter_mut().flatten() {
            match suite.status {
                Status::Running => {
                    if let Some(child) = suite.child.take() {
                        child.kill();
                    }
                    let _ = std::fs::write(suite.log_file(&dir), suite.log_text());
                    suite.status = Status::Cancelled;
                    suite.failed_only = false;
                    suite.rerun.clear();
                    stopped.push(suite.name.clone());
                }
                Status::Queued => {
                    suite.status = suite.before;
                    suite.note.clear();
                    suite.failed_only = false;
                    suite.rerun.clear();
                    queued = true;
                }
                _ => {}
            }
        }
        self.test_queue.clear();
        self.run_keys.clear();
        self.gate_done(Op::Tests, RunState::Cancelled);
        self.tests_started = None;
        self.tests_code = None;
        self.tests_base = None;
        if quiet || (stopped.is_empty() && !queued) {
            return;
        }
        let running =
            if stopped.is_empty() { String::new() } else { format!(" ({} were running)", stopped.join(", ")) };
        self.add_log(format!("■ Tests stopped{running}"), Hue::Yellow);
    }

    /// The timed part: the test build, the suites that can start, and the summary once all are done - once the run
    /// holds its slot at the run gate (while it waits, the tick asks the gate again).
    pub(super) fn pump_tests(&mut self) {
        if self.gate_waiting(Op::Tests).is_some() {
            return;
        }
        if self.tests_started.is_some() && self.tests_active() && !self.gate_go(Op::Tests) {
            return;
        }
        self.start_test_build();
        self.start_ready_suites();
        if self.tests_started.is_some() && !self.tests_active() {
            self.tests_done();
        }
    }

    /// One MSBuild run over every queued .NET suite's project not built yet; it waits for an app's build.
    fn start_test_build(&mut self) {
        if self.test_build.is_some() {
            return;
        }
        let waiting: Vec<(String, PathBuf)> = self
            .test_queue
            .iter()
            .filter_map(|key| match self.suite(key) {
                Some(Suite { runner: Runner::Dotnet { project }, built: false, .. }) => {
                    Some((key.clone(), project.clone()))
                }
                _ => None,
            })
            .collect();
        if waiting.is_empty() {
            return;
        }
        let keys: Vec<String> = waiting.iter().map(|(key, _)| key.clone()).collect();
        if self.building.is_some() {
            self.note_suites(&keys, "waits for the build");
            return;
        }
        let dir = self.tests_dir();
        let file = dir.join("lazyrunner-tests.proj");
        let projects: Vec<&Path> = waiting.iter().map(|(_, project)| project.as_path()).collect();
        let written =
            std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&file, suites::build_project(&projects)));
        if let Err(error) = written {
            let why = vec![format!("Can't write {} ({error})", file.display())];
            self.fail_suites(&keys, "the test build didn't start", why);
            return;
        }
        let mut spec = self.commands.test_build(&file);
        spec.env.extend(crate::run::tools::own_build_servers(&self.root));
        self.next_job += 1;
        let id = self.next_job;
        match Child::spawn(&spec, Tag::TestBuild { job: id }, self.events.clone(), self.guard.as_ref()) {
            Ok(child) => {
                self.note_suites(&keys, "building");
                let started = (self.now)();
                self.test_build =
                    Some(TestBuild { id, keys, started, done: 0, output: VecDeque::new(), lines: Vec::new(), child });
            }
            Err(error) => self.fail_suites(&keys, "the test build didn't start", vec![format!("dotnet: {error}")]),
        }
    }

    /// Starts queued suites that are ready (.NET: built; the others: no install in their folder), up to the limit.
    fn start_ready_suites(&mut self) {
        let limit = self.test_parallelism();
        let installing = self.npm_ci.as_ref().and_then(|job| match &self.app(&job.key)?.kind {
            AppKind::Npm { dir, .. } => Some(self.root.join(dir)),
            AppKind::Command(command) => Some(self.root.join(&command.cwd)),
            AppKind::Dotnet { .. } => None,
        });
        for key in self.test_queue.clone() {
            let running = self.all_suites().filter(|suite| suite.status == Status::Running).count();
            if running >= limit {
                return;
            }
            let Some(suite) = self.suite_mut(&key) else { continue };
            if matches!(suite.runner, Runner::Dotnet { .. }) && !suite.built {
                continue;
            }
            if installing.is_some() && suite.runner.packages_dir() == installing {
                suite.note = format!("waits for {}", install_name(&suite.runner));
                continue;
            }
            self.test_queue.retain(|queued| *queued != key);
            self.choose_target(&key);
            self.start_suite(&key);
        }
    }

    pub(super) fn start_suite(&mut self, key: &str) {
        let dir = self.tests_dir();
        let now = (self.now)();
        self.next_job += 1;
        let job = self.next_job;
        let Some(suite) = self.suite_mut(key) else { return };
        // Never this run's results from the run before.
        let file = if suite.failed_only { suite.rerun_file(&dir) } else { suite.results_file(&dir) };
        let _ = std::fs::remove_file(&file);
        let mut names: Vec<String> = if suite.failed_only { suite.rerun.clone() } else { Vec::new() };
        let too_many = names.iter().map(|name| name.len() * 2 + 24).sum::<usize>() > MAX_NAMES;
        let whole = if too_many {
            Some("too many failed tests to name on a command line".to_string())
        } else {
            suite.runner.runs_whole(&names)
        };
        if whole.is_some() {
            names.clear();
            suite.failed_only = false;
            suite.rerun.clear();
            let file = suite.results_file(&dir);
            let _ = std::fs::remove_file(file);
        }
        let file = if suite.failed_only { file } else { suite.results_file(&dir) };
        suite.rerun = names.clone();
        let runner = suite.runner.clone();
        let name = suite.name.clone();
        let coverage = self.coverage_dir(key);
        if let Some(why) = whole {
            self.add_log(format!("{name}: {why} - all of it runs"), Hue::DarkGray);
        }
        let code = match runner.command() {
            // Its code is its own folder, which the profile's watch folder needn't hold.
            Some(tests) => build::fingerprint(&self.root, &tests.command.cwd),
            None => {
                self.tests_code.get_or_insert_with(|| build::fingerprint(&self.root, &self.project.source_dir)).clone()
            }
        };
        let base = self.tests_base.get_or_insert_with(|| crate::run::impact::baseline(&self.root)).clone();
        let Some(suite) = self.suite_mut(key) else { return };
        suite.code = code;
        suite.base = base;
        suite.output.clear();
        suite.lines.clear();
        suite.done = 0;
        suite.note.clear();
        suite.started = Some(now);
        suite.job = job;
        suite.status = Status::Running;
        suite.coverage.collecting = coverage.is_some();
        suite.results_before = runner.command().map(|tests| tests.before(&file)).unwrap_or_default();
        let spawned = std::fs::create_dir_all(&dir)
            .map_err(anyhow::Error::from)
            .and_then(|()| match &coverage {
                Some(folder) => self.commands.covered_test(&runner, &file, folder),
                None => self.commands.test(&runner, &file, &names),
            })
            .and_then(|spec| {
                let tag = Tag::Suite { key: key.to_string(), job };
                // A command app's results can be what it prints, which needs its lines in order.
                let spawn = if runner.command().is_some() { Child::spawn_joined } else { Child::spawn };
                Ok(spawn(&spec, tag, self.events.clone(), self.guard.as_ref())?)
            });
        match spawned {
            Ok(child) => {
                if let Some(suite) = self.suite_mut(key) {
                    suite.child = Some(child);
                }
            }
            Err(error) => {
                self.fail_suites(&[key.to_string()], "didn't start", vec![error.to_string()]);
                let name = self.suite(key).map(|suite| suite.name.clone()).unwrap_or_default();
                self.add_log(format!("✗ {name} didn't start: {error}"), Hue::Red);
            }
        }
    }

    pub(super) fn suite_output(&mut self, key: &str, job: u64, line: &str) {
        if let Some(suite) = self.suite_mut(key).filter(|suite| suite.job == job && suite.status == Status::Running) {
            suite.receive(line);
        }
    }

    pub(super) fn suite_exited(&mut self, key: &str, job: u64, code: Option<i32>) {
        if self.suite(key).is_some_and(|suite| suite.job == job && suite.status == Status::Running) {
            if code != Some(0) && self.run_beside_app(key) {
                return;
            }
            self.complete_suite(key, code);
            self.watched_run_over(key);
            self.pump_tests();
        }
    }

    /// A suite's run is over: its results (merged into the last ones for a run of the failed tests), its log file,
    /// its duration, and a line in the log.
    fn complete_suite(&mut self, key: &str, code: Option<i32>) {
        let dir = self.tests_dir();
        let now = (self.now)();
        let Some(suite) = self.suite_mut(key) else { return };
        suite.child = None;
        let _ = std::fs::write(suite.log_file(&dir), suite.log_text());
        suite.seconds = suite.started.map_or(0.0, |started| now.saturating_duration_since(started).as_secs_f64());
        suite.finished = Some(now);
        suite.last_run = Some(jiff::ZonedDateTime::now());
        let failed_only = std::mem::take(&mut suite.failed_only);
        let requested = std::mem::take(&mut suite.rerun);
        let collected = std::mem::take(&mut suite.coverage.collecting);
        let file = if failed_only { suite.rerun_file(&dir) } else { suite.results_file(&dir) };
        let (name, seconds) = (suite.name.clone(), suite.seconds);
        let red_before = suite.failed > 0 || suite.before == Status::Error;
        let results = suite.results(&file);
        if results == Ok(None) && code == Some(0) && self.nothing_changed(key) {
            return;
        }
        let Some(suite) = self.suite_mut(key) else { return };
        let report = match results {
            Ok(Some(report)) => report,
            unread => {
                suite.status = Status::Error;
                let exit = code.map_or_else(|| "?".to_string(), |code| code.to_string());
                let why = suite.runner.command().and_then(|tests| tests.why_none(&suite.lines));
                let missed = (failed_only && code == Some(0)).then(|| crate::run::jvm_builds::NONE_FOUND.to_string());
                let why = why.or_else(|| reason(&suite.lines)).or(missed);
                let said = || why.clone().unwrap_or_else(|| format!("no results (exit code {exit})"));
                let printed = suite.runner.command().is_some_and(|tests| tests.tests.format.is_printed());
                let (note, why) = match unread {
                    Err(error) if printed => (error.clone(), error),
                    Err(error) => ("unreadable results".into(), error),
                    Ok(_) => (said(), said()),
                };
                suite.note.clone_from(&note);
                if !failed_only {
                    suite.broke_off = Some(note.clone());
                }
                if let Err(error) = suite.save_unread(&dir, &note) {
                    self.add_log(format!("! {name}'s broken-off run isn't saved ({error})"), Hue::Yellow);
                }
                self.add_log(format!("✗ {name}: {why} - o in the tests view opens its log"), Hue::Red);
                return;
            }
        };
        let tests = report.tests;
        // A run of some tests only is a run of those in their history.
        let ran_now: Vec<suites::TestResult> =
            tests.iter().filter(|test| !failed_only || suites::asked_for(&requested, &test.name)).cloned().collect();
        // A failed test explains the exit code.
        let unexplained = || tests.iter().all(|test| test.outcome != Outcome::Failed).then(|| broke_off(suite, code));
        let broke = report.broke_off.or_else(|| unexplained().flatten());
        let code = suite.code.take();
        let base = suite.base.take();
        let ran = if failed_only {
            suite.merge(tests, &requested)
        } else {
            suite.set_tests(tests);
            0
        };
        if !failed_only {
            suite.broke_off.clone_from(&broke);
        }
        let known = suite.broke_off.clone();
        // A command app's own files are the project's, or not there: its results are only here.
        let kept = if failed_only || broke.is_some() || suite.runner.command().is_some() {
            suite.save_broken(&dir, broke.as_deref().or(known.as_deref())).err()
        } else {
            let _ = std::fs::remove_file(suite.merged_file(&dir));
            None
        };
        // Its failed tests passing again don't make up for those a full run never got to.
        let broke = broke.or_else(|| known.map(|why| format!("{BROKEN_BEFORE}{why}")));
        suite.judge(broke.as_deref());
        let (passed, failed, skipped) = (suite.passed, suite.failed, suite.skipped);
        if let Some(error) = kept {
            self.add_log(format!("! {name}'s results since its last full run aren't saved ({error})"), Hue::Yellow);
        }
        self.test_history.record_on(key, code.as_deref(), base.as_ref(), &ran_now);
        if !failed_only {
            self.test_history.set_base(key, base);
            self.impact_soon(now);
        }
        if let Err(error) = self.test_history.save(&dir) {
            self.add_log(format!("! The tests' history isn't saved ({error})"), Hue::Yellow);
        }
        let mut note = if failed_only {
            String::new()
        } else {
            self.record_duration_as(Kind::Test, key, &name, seconds, failed == 0 && broke.is_none())
        };
        if collected {
            note.push_str(&self.read_coverage(key, now));
        }
        let again =
            if failed_only { format!(" ({ran} test{} again)", if ran == 1 { "" } else { "s" }) } else { String::new() };
        let skipped = if skipped > 0 { format!(", {skipped} skipped") } else { String::new() };
        let took = format_duration(seconds);
        if failed > 0 {
            let text = format!("✗ {name}{again} - {failed} failed, {passed} passed{skipped} ({took}){note}");
            self.add_log(text, Hue::Red);
        } else if let Some(broke) = &broke {
            let text = format!("✗ {name}{again} - {broke}, {passed} passed{skipped} ({took}){note}");
            self.add_log(text, Hue::Red);
        } else {
            self.add_log(format!("✓ {name}{again} - {passed} passed{skipped} ({took}){note}"), Hue::Green);
        }
        if red_before && !failed_only && failed == 0 && broke.is_none() {
            // A whole run gone green after a red one: the panel's banner celebrates it.
            self.celebrate = Some((format!("{name}: all {passed} tests green"), now + super::watch::CELEBRATE_FOR));
        }
    }

    /// Whether the run of suite `key` that's over had no tests to run because nothing changed since the last one:
    /// what that one found still holds, so the suite is as it was. Without a run before, it's one without results.
    fn nothing_changed(&mut self, key: &str) -> bool {
        let Some(suite) = self.suite_mut(key).filter(|suite| !suite.tests.is_empty()) else { return false };
        let Some(why) = suite.runner.command().and_then(|tests| tests.unchanged(&suite.lines)) else { return false };
        suite.judge(suite.broke_off.clone().as_deref());
        suite.note.clone_from(&why);
        let text = format!("– {}: {why} - its results are those", suite.name);
        self.add_log(text, Hue::DarkGray);
        true
    }

    /// The folder suite `key`'s run collects its code coverage into, emptied, when it collects it: the setting is on,
    /// it runs whole, and (.NET) its project references coverlet (#33).
    fn coverage_dir(&self, key: &str) -> Option<PathBuf> {
        let suite = self.suite(key)?;
        let wanted = self.setting(Toggle::Coverage) && !suite.failed_only;
        if !wanted || !coverage::collects(&suite.runner, suite.coverage.coverlet) {
            return None;
        }
        let folder = coverage::run_dir(&self.tests_dir(), &suite.file_name());
        let _ = std::fs::remove_dir_all(&folder);
        Some(folder)
    }

    /// A run's coverage, kept with the suite's runs before; what the log line adds (` · coverage 78.4% (+1.2)`), or
    /// why there's none.
    fn read_coverage(&mut self, key: &str, now: Instant) -> String {
        let dir = self.tests_dir();
        let Some(suite) = self.suite_mut(key) else { return String::new() };
        let folder = coverage::run_dir(&dir, &suite.file_name());
        let found = coverage::collect(&suite.runner, &folder);
        let name = suite.name.clone();
        let coverage = match found {
            Ok(coverage) => {
                suite.coverage.read_at = Some(now);
                coverage
            }
            Err(why) => {
                self.add_log(format!("! {name}: no coverage ({why})"), Hue::Yellow);
                return String::new();
            }
        };
        let percent = coverage.percent;
        self.coverage.record(key, coverage);
        if let Err(error) = self.coverage.save(&dir) {
            self.add_log(format!("! The coverage isn't saved ({error})"), Hue::Yellow);
        }
        let change = self.coverage.suite(key).and_then(coverage::SuiteCoverage::change);
        let change = change.map_or(String::new(), |change| format!(" ({change:+.1})"));
        format!(" · coverage {percent:.1}%{change}")
    }

    /// Every suite of the run is done: one line, and a notification when something failed.
    fn tests_done(&mut self) {
        self.tests_code = None;
        self.tests_base = None;
        let Some(started) = self.tests_started.take() else { return };
        let seconds = (self.now)().saturating_duration_since(started).as_secs_f64();
        let took = format_duration(seconds);
        let ran = std::mem::take(&mut self.run_keys);
        let totals = self.totals(|suite| ran.contains(&suite.key));
        self.keep_test_results(&ran, seconds);
        let state = if totals.failed == 0 && totals.errors == 0 { RunState::Passed } else { RunState::Failed };
        self.gate_done(Op::Tests, state);
        self.test_runs.push(totals.passed, totals.failed, totals.errors, seconds);
        if let Err(error) = self.test_runs.save(&self.tests_dir()) {
            self.add_log(format!("! The test runs aren't saved ({error})"), Hue::Yellow);
        }
        if totals.failed == 0 && totals.errors == 0 {
            self.add_log(format!("Tests done in {took}: all {} passed", totals.passed), Hue::Green);
            let payload = self.tests_json();
            self.happened("tests.green", None, format!("all {} passed", totals.passed), payload);
            return;
        }
        let didnt = if totals.errors > 0 { format!(", {} suites didn't run", totals.errors) } else { String::new() };
        let counts = format!("{} failed, {} passed", totals.failed, totals.passed);
        self.add_log(format!("Tests done in {took}: {counts}{didnt} - T shows them"), Hue::Red);
        let payload = self.tests_json();
        self.happened("tests.red", None, format!("{counts}{didnt}"), payload);
        self.notifications.push(("Tests failed".into(), counts));
    }

    pub(super) fn test_build_output(&mut self, job: u64, line: &str) {
        let Some(build) = self.test_build.as_mut().filter(|build| build.id == job) else { return };
        let text = strip_ansi(line);
        build.lines.push(text.clone());
        match build::tool_line(&text, true) {
            ToolLine::Built(project) => {
                build.done += 1;
                let keys = build.keys.clone();
                let output = text.split_once(" -> ").map(|(_, path)| path.trim().to_lowercase()).unwrap_or_default();
                // Its output under its project's folder; by name only when no folder matches (an artifacts folder).
                let under = |suite: &Suite| match &suite.runner {
                    Runner::Dotnet { project } => {
                        project.parent().is_some_and(|dir| output.starts_with(&dir.to_string_lossy().to_lowercase()))
                    }
                    _ => false,
                };
                let by_folder = keys.iter().any(|key| self.suite(key).is_some_and(under));
                for key in keys {
                    let built = |suite: &Suite| if by_folder { under(suite) } else { suite.name == project };
                    if let Some(suite) = self.suite_mut(&key).filter(|suite| built(suite)) {
                        suite.built = true;
                        suite.note.clear();
                    }
                }
                self.start_ready_suites();
            }
            ToolLine::Warning => {}
            ToolLine::Shown(text, _) => {
                build.output.push_back(text);
                while build.output.len() > MAX_OUTPUT {
                    build.output.pop_front();
                }
            }
        }
    }

    pub(super) fn test_build_exited(&mut self, job: u64, code: Option<i32>) {
        let Some(build) = self.test_build.take_if(|build| build.id == job) else { return };
        let _ = std::fs::write(self.tests_dir().join("build.log"), build.lines.join("\n") + "\n");
        let unbuilt: Vec<String> = build
            .keys
            .iter()
            .filter(|key| self.suite(key).is_some_and(|suite| !suite.built && suite.status == Status::Queued))
            .cloned()
            .collect();
        if code == Some(0) {
            // Built, though MSBuild didn't name them (another AssemblyName, say).
            for key in &unbuilt {
                if let Some(suite) = self.suite_mut(key) {
                    suite.built = true;
                    suite.note.clear();
                }
            }
        } else if !unbuilt.is_empty() {
            let mut errors: Vec<String> = Vec::new();
            for line in build.lines.iter().filter(|line| line.contains(": error ")) {
                let error = build::format_error(line);
                if !errors.contains(&error) {
                    errors.push(error);
                }
            }
            let count = errors.len();
            if errors.is_empty() {
                errors = build.output.iter().rev().take(BUILD_TAIL).rev().cloned().collect();
            }
            self.fail_suites(&unbuilt, "build failed", errors);
            let names: Vec<String> =
                unbuilt.iter().filter_map(|key| self.suite(key)).map(|suite| suite.name.clone()).collect();
            let names = names.join(", ");
            let text = format!("✗ Test build failed ({count} errors) - {names} can't run; T shows the errors");
            self.add_log(text, Hue::Red);
        }
        self.pump_tests();
    }

    /// An app's build is about to start: the test build stops (they share obj and bin) and runs again after it.
    pub(super) fn pause_test_build(&mut self, reason: &str) {
        let Some(build) = self.test_build.take() else { return };
        build.child.kill();
        let unbuilt: Vec<String> =
            build.keys.iter().filter(|key| self.suite(key).is_some_and(|suite| !suite.built)).cloned().collect();
        self.note_suites(&unbuilt, "waits for the build");
        self.add_log(
            format!("Tests paused for {reason} - the test build runs again after it (running suites carry on)"),
            Hue::DarkGray,
        );
    }

    /// An install is about to rewrite the packages in `dir` (npm ci its node_modules): the suites running from it stop
    /// and run again after it.
    pub(super) fn pause_npm_suites(&mut self, dir: &Path) {
        let mut paused = Vec::new();
        for suite in self.suites.iter_mut().flatten() {
            if suite.status == Status::Running && suite.runner.packages_dir().as_deref() == Some(dir) {
                if let Some(child) = suite.child.take() {
                    child.kill();
                }
                suite.status = Status::Queued;
                suite.note = format!("waits for {}", install_name(&suite.runner));
                paused.push((suite.key.clone(), suite.name.clone(), install_name(&suite.runner)));
            }
        }
        let Some(&(_, _, install)) = paused.first() else { return };
        for (key, ..) in paused.iter().rev() {
            self.test_queue.insert(0, key.clone());
        }
        let names: Vec<&str> = paused.iter().map(|(_, name, _)| name.as_str()).collect();
        self.add_log(format!("Tests paused for {install} - {} run again after it", names.join(", ")), Hue::DarkGray);
    }

    pub(super) fn note_suites(&mut self, keys: &[String], note: &str) {
        for key in keys {
            if let Some(suite) = self.suite_mut(key) {
                suite.note = note.to_string();
            }
        }
    }

    /// These suites can't run: out of the queue, with what went wrong as their output.
    fn fail_suites(&mut self, keys: &[String], note: &str, output: Vec<String>) {
        self.test_queue.retain(|queued| !keys.contains(queued));
        for key in keys {
            if let Some(suite) = self.suite_mut(key) {
                suite.status = Status::Error;
                suite.note = note.to_string();
                suite.output = output.iter().cloned().collect();
                suite.last_run = Some(jiff::ZonedDateTime::now());
                suite.failed_only = false;
                suite.rerun.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use serde_json::json;
    use tokio::sync::mpsc::UnboundedReceiver;

    use crate::paths::Paths;
    use crate::profile::{App, ProfileDirs, import};
    use crate::run::child::Spec;
    use crate::run::history::Kind;
    use crate::run::suites::{Runner, Status, Suite};
    use crate::run::tools::{Commands, ServerCommand};
    use crate::run::{Controller, Event};
    use crate::testing::{TempDir, sample_profile, sample_repo};

    #[test]
    fn a_dotnet_run_that_fails_without_a_failed_test_broke_off() {
        let dotnet = Runner::Dotnet { project: "Cart.Tests.csproj".into() };
        let mut suite = Suite::new("dotnet:cart", "Cart", dotnet);
        assert_eq!(super::broke_off(&suite, Some(0)), None);
        assert_eq!(super::broke_off(&suite, None), None, "nothing is known of it");
        let said = |suite: &Suite| super::broke_off(suite, Some(1)).unwrap();
        assert_eq!(said(&suite), "the run failed without a failed test (exit code 1)");
        suite.lines.push("  The active test run was aborted. Reason: Test host process crashed".into());
        assert!(said(&suite).ends_with(": The active test run was aborted. Reason: Test host process crashed"));
        suite.runner = Runner::Npm { dir: "web".into(), vitest: false };
        assert_eq!(super::broke_off(&suite, Some(1)), None, "a coverage threshold fails jest too");
    }

    /// A suite's run prints a line and writes jest results: its first test passes, the second fails unless it runs
    /// on its own (the failed tests again); the test build does nothing.
    struct Scripts;

    fn shell(script: String, dir: &Path) -> Spec {
        let (program, flag) = if cfg!(windows) { ("cmd", "/C") } else { ("sh", "-c") };
        Spec {
            program: program.into(),
            args: vec![flag.into(), script.into()],
            dir: dir.to_path_buf(),
            env: Vec::new(),
        }
    }

    impl Commands for Scripts {
        fn server(&self, root: &Path, app: &App, _: &[App]) -> anyhow::Result<ServerCommand> {
            Ok(ServerCommand { spec: shell("exit 0".into(), root), label: app.name.clone(), script: None })
        }

        fn build(&self, root: &Path, _: &str) -> Spec {
            shell("exit 0".into(), root)
        }

        fn npm_ci(&self, dir: &Path) -> anyhow::Result<Spec> {
            Ok(shell("exit 0".into(), dir))
        }

        fn test(&self, _: &Runner, results: &Path, names: &[String]) -> anyhow::Result<Spec> {
            let second = if names.is_empty() { "failed" } else { "passed" };
            let json = format!(
                r#"{{"startTime":0,"testResults":[{{"name":"a.spec.ts","endTime":5,"assertionResults":[{{"fullName":"adds","status":"passed"}},{{"fullName":"rounds","status":"{second}","failureMessages":["Expected 2"]}}]}}]}}"#
            );
            let dir = results.parent().expect("the tests folder").to_path_buf();
            let file = results.file_name().expect("a file").to_string_lossy().into_owned();
            let next = format!("{file}.next");
            std::fs::write(dir.join(&next), json)?;
            let copy = if cfg!(windows) { "copy /y" } else { "cp" };
            Ok(shell(format!("echo PASS a.spec.ts&& {copy} {next} {file}"), &dir))
        }

        fn test_build(&self, project: &Path) -> Spec {
            shell("exit 0".into(), project.parent().expect("the tests folder"))
        }

        /// The run, and a coverage summary: 3 of 4 lines covered.
        fn covered_test(&self, runner: &Runner, results: &Path, coverage: &Path) -> anyhow::Result<Spec> {
            let summary =
                r#"{"total":{"lines":{"total":4,"covered":3}},"/w/cart.ts":{"lines":{"total":4,"covered":3}}}"#;
            crate::testing::write(coverage.join("coverage-summary.json"), summary);
            self.test(runner, results, &[])
        }
    }

    fn controller(temp: &TempDir) -> (Controller, UnboundedReceiver<Event>) {
        let repo = sample_repo(&temp.join("repo"));
        let paths = Paths {
            config_file: temp.join("config.json"),
            state_dir: temp.join("state"),
            profiles: ProfileDirs {
                user: temp.join("profiles"),
                bundled: temp.join("bundled"),
                only: Some(sample_profile()),
            },
        };
        crate::config::write(&paths.config_file, &json!({ "testParallelism": 1 })).unwrap();
        let project = import(&sample_profile(), &paths.profiles).unwrap();
        let (events, rx) = tokio::sync::mpsc::unbounded_channel();
        let setup = crate::run::controller::Setup { project, root: repo, paths, events, guard: None };
        let mut controller = Controller::new(setup).unwrap();
        controller.commands = Arc::new(Scripts);
        let npm = |name: &str| {
            std::fs::create_dir_all(temp.join(name).join("node_modules")).unwrap(); // its packages are there
            Suite::new(format!("npm:{name}"), name, Runner::Npm { dir: temp.join(name), vitest: false })
        };
        controller.suites = Some(vec![npm("cart"), npm("checkout")]);
        (controller, rx)
    }

    async fn run_until(
        controller: &mut Controller,
        events: &mut UnboundedReceiver<Event>,
        done: impl Fn(&Controller) -> bool,
    ) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        while !done(controller) {
            match tokio::time::timeout_at(deadline, events.recv()).await {
                Ok(Some(event)) => controller.handle(event),
                _ => panic!("timed out; the log:\n{}", log(controller)),
            }
        }
    }

    fn log(controller: &Controller) -> String {
        controller.log.iter().map(|entry| entry.text.as_str()).collect::<Vec<_>>().join("\n")
    }

    fn keys(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| format!("npm:{name}")).collect()
    }

    #[tokio::test]
    async fn a_net_save_runs_the_watched_test_projects_it_affects_and_says_why() {
        let temp = TempDir::new("suites-affected");
        let (mut sample, _events) = controller(&temp);
        let repo = temp.join("repo");
        let project = |path: &str, references: &[&str]| {
            let items: String = references.iter().map(|to| format!(r#"<ProjectReference Include="{to}" />"#)).collect();
            crate::testing::write(repo.join(path), &format!("<Project><ItemGroup>{items}</ItemGroup></Project>"));
            repo.join(path)
        };
        project("lib/Orders.Core/Orders.Core.csproj", &[]);
        project("lib/Billing/Billing.csproj", &[]);
        let tests = project("tests/Orders.Tests/Orders.Tests.csproj", &[r"..\..\lib\Orders.Core\Orders.Core.csproj"]);
        let key = "dotnet:tests/Orders.Tests/Orders.Tests.csproj".to_string();
        let mut suites = sample.suites.take().unwrap_or_default();
        suites.push(Suite::new(key.clone(), "Orders.Tests", Runner::Dotnet { project: tests }));
        sample.suites = Some(suites);
        sample.toggle_watch(std::slice::from_ref(&key));
        let saved = std::time::Instant::now();

        sample.test_file_saved(&repo.join("lib/Billing/Invoice.cs"), true, saved);
        assert_eq!(sample.test_watch.due_for(&key), None, "Billing isn't referenced: nothing to run");
        sample.test_file_saved(&repo.join("lib/Orders.Core/Cart.cs"), true, saved);
        assert_eq!(sample.test_watch.due_for(&key), Some(Some("references Orders.Core, which changed")));
        sample.test_file_saved(&repo.join("tests/Orders.Tests/CartTests.cs"), true, saved);
        assert_eq!(sample.test_watch.due_for(&key), Some(None), "its own code: no reason needed");
        sample.test_file_saved(&repo.join("Directory.Build.props"), true, saved);
        assert_eq!(sample.test_watch.due_for(&key), Some(None), "a file no project owns affects them all");
    }

    #[tokio::test]
    async fn a_pinned_test_is_all_a_save_runs_and_pinning_it_again_stops() {
        let temp = TempDir::new("suites-pin");
        let (mut sample, mut events) = controller(&temp);
        sample.run_tests(&keys(&["cart"]), false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        sample.pin_watch("npm:cart", "nothing like it");
        assert!(log(&sample).ends_with("r runs it once"), "{}", log(&sample));
        sample.pin_watch("npm:cart", "rounds");
        assert_eq!(sample.test_watch.pinned.get("npm:cart").map(String::as_str), Some("rounds"));
        let saved = std::time::Instant::now();
        sample.test_file_saved(&temp.join("cart").join("cart.test.js"), false, saved);
        sample.tick_test_watch(saved + super::super::test_watch::QUIET);
        assert_eq!(log(&sample).lines().last(), Some("Running 1 test: rounds"), "{}", log(&sample));
        assert_eq!(sample.suite("npm:cart").unwrap().rerun, ["rounds"]);
        assert!(sample.test_watch.queued_at("npm:cart").is_some(), "its row sweeps");
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        let notices: Vec<String> = sample.notifications.iter().map(|(title, _)| title.clone()).collect();
        assert!(notices.contains(&"rounds in cart passes again".to_string()), "red to green notifies: {notices:?}");
        sample.toggle_watch(&keys(&["cart"]));
        assert!(
            sample.test_watch.pinned.is_empty() && sample.test_watch.suites.contains("npm:cart"),
            "a on the suite: all of it"
        );
        sample.pin_watch("npm:cart", "rounds");
        sample.pin_watch("npm:cart", "rounds");
        assert!(sample.test_watch.suites.is_empty(), "pinning it again stops watching");
    }

    #[tokio::test]
    async fn a_watched_red_suite_runs_its_failed_tests_on_a_save_then_all_of_it() {
        let temp = TempDir::new("suites-watch");
        let (mut sample, mut events) = controller(&temp);
        sample.run_tests(&keys(&["cart"]), false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        sample.toggle_watch(&keys(&["cart"]));
        assert!(log(&sample).ends_with("(s stops a run, a again unwatches)"), "{}", log(&sample));
        let saved = std::time::Instant::now();
        let quiet = super::super::test_watch::QUIET;
        sample.test_file_saved(&temp.join("checkout").join("pay.js"), false, saved);
        sample.tick_test_watch(saved + quiet);
        assert!(!sample.tests_active(), "checkout is not watched");
        sample.test_file_saved(&temp.join("cart").join("cart.test.js"), false, saved);
        sample.tick_test_watch(saved + Duration::from_millis(100));
        assert!(!sample.tests_active(), "not before saving is quiet");
        sample.tick_test_watch(saved + quiet);
        let said = log(&sample);
        assert!(said.contains("cart.test.js changed - running the watched tests: cart"), "{said}");
        assert!(sample.suite("npm:cart").unwrap().failed_only, "red: its failed tests first");
        run_until(&mut sample, &mut events, |sample| {
            log(sample).contains("checking the rest") && !sample.tests_active()
        })
        .await;
        let flips = sample.notifications.iter().filter(|(title, _)| title.contains("again") || title.contains("now"));
        assert_eq!(flips.count(), 0, "red, then red after all of it ran: nothing to notify");
        sample.toggle_watch(&keys(&["cart"]));
        assert!(log(&sample).ends_with("Stopped watching cart"));
    }

    #[test]
    fn a_run_without_results_says_what_went_wrong() {
        let lines = [
            "> nx run @focus/core:test --ci --json --outputFile=x.json",
            "  NX   ● Validation Error:",
            "  Test environment jest-environment-jsdom cannot be found. Make sure the testEnvironment option points to an existing node module.",
            "  NX   Running target test for project @focus/core failed",
        ]
        .map(String::from);
        assert_eq!(super::reason(&lines).as_deref(), Some("Test environment jest-environment-jsdom cannot be found"));
        assert_eq!(super::reason(&["all good".to_string()]), None);
    }

    #[tokio::test]
    async fn suites_run_up_to_the_limit_and_their_results_are_read() {
        let temp = TempDir::new("suites-run");
        let (mut sample, mut events) = controller(&temp);
        sample.run_tests(&keys(&["cart", "checkout"]), false);
        let status = |sample: &Controller, key: &str| sample.suite(key).unwrap().status;
        assert_eq!(status(&sample, "npm:cart"), Status::Running);
        assert_eq!(status(&sample, "npm:checkout"), Status::Queued, "one at a time");
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        let cart = sample.suite("npm:cart").unwrap();
        assert_eq!((cart.status, cart.passed, cart.failed, cart.done), (Status::Failed, 1, 1, 1));
        let log = log(&sample);
        assert!(log.contains("✗ cart - 1 failed, 1 passed"), "{log}");
        assert!(log.contains(": 2 failed, 2 passed - T shows them"), "{log}");
        assert_eq!(sample.notifications.last().map(|(title, _)| title.as_str()), Some("Tests failed"));
        let saved = sample.suite_log("npm:cart").map(|file| std::fs::read_to_string(file).unwrap());
        assert!(saved.is_some_and(|text| text.contains("PASS a.spec.ts")));
        assert_eq!(sample.durations.item(Kind::Test, "npm:cart").map(|item| item.runs.len()), Some(1));
    }

    #[tokio::test]
    async fn a_failures_likely_cause_is_what_changed_since_it_last_passed() {
        use crate::run::cause::{Cause, Lead};
        let temp = TempDir::new("suites-likely-cause");
        let (mut sample, mut events) = controller(&temp);
        let shop = temp.join("repo").join("web").join("shop");
        sample.suites = Some(vec![Suite::new("npm:shop", "shop", Runner::Npm { dir: shop.clone(), vitest: false })]);
        let key = vec!["npm:shop".to_string()];
        sample.run_tests(&key, false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        sample.run_tests(&key, true);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        assert_eq!(sample.test_history.suite("npm:shop").map(|history| history.line("rounds")), Some("fp"));
        crate::testing::write(shop.join("src").join("cart.ts"), "export const total = 2;");
        sample.run_tests(&key, false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;

        sample.causes_now("npm:shop");
        let found = sample.likely_cause("npm:shop", "rounds").expect("it passed the run before");
        let cart = Cause { file: "web/shop/src/cart.ts".into(), lead: Lead::Chain(vec!["shop".into()]) };
        assert_eq!(found.causes, [cart], "the source changed since, in its folder");
        assert!(found.passed_at.is_some());
        assert!(sample.likely_cause("npm:shop", "adds").is_none(), "it passed");
    }

    #[tokio::test]
    async fn the_affected_suites_are_those_what_changed_since_their_last_whole_run_affects() {
        let temp = TempDir::new("suites-run-affected");
        let (mut sample, mut events) = controller(&temp);
        let shop = temp.join("repo").join("web").join("shop");
        let mut suites = sample.suites.take().unwrap_or_default();
        suites.push(Suite::new("npm:shop", "shop", Runner::Npm { dir: shop.clone(), vitest: false }));
        sample.suites = Some(suites);
        sample.run_affected();
        assert!(sample.tests_active(), "never run whole: it can't be told, so they all run");
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        let base = sample.test_history.suite("npm:shop").and_then(|history| history.base.as_ref());
        assert!(base.is_some(), "a whole run keeps what it ran on");

        sample.run_affected();
        assert!(!sample.tests_active());
        assert_eq!(log(&sample).lines().last(), Some("Nothing changed since the last runs."));

        crate::testing::write(shop.join("src").join("cart.ts"), "export const total = 2;");
        sample.run_affected();
        assert_eq!(sample.suite("npm:shop").map(|suite| suite.status), Some(Status::Running), "its folder changed");
        assert!(!sample.suite("npm:cart").is_some_and(Suite::is_active), "outside the repo: nothing changed for it");
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        sample.run_affected();
        assert!(!sample.tests_active(), "it ran on that change");
    }

    /// Every run of these passes: each is asked for its tests by name.
    struct Green;

    impl Commands for Green {
        fn server(&self, root: &Path, app: &App, apps: &[App]) -> anyhow::Result<ServerCommand> {
            Scripts.server(root, app, apps)
        }

        fn build(&self, root: &Path, key: &str) -> Spec {
            Scripts.build(root, key)
        }

        fn npm_ci(&self, dir: &Path) -> anyhow::Result<Spec> {
            Scripts.npm_ci(dir)
        }

        fn test(&self, runner: &Runner, results: &Path, _: &[String]) -> anyhow::Result<Spec> {
            Scripts.test(runner, results, &["rounds".to_string()])
        }

        fn test_build(&self, project: &Path) -> Spec {
            Scripts.test_build(project)
        }

        fn covered_test(&self, runner: &Runner, results: &Path, _: &Path) -> anyhow::Result<Spec> {
            self.test(runner, results, &[])
        }
    }

    #[tokio::test]
    async fn a_whole_run_gone_green_after_a_red_one_is_celebrated() {
        let temp = TempDir::new("suites-green");
        let (mut sample, mut events) = controller(&temp);
        sample.run_tests(&keys(&["cart"]), false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        assert!(sample.celebrate.is_none(), "red: nothing to celebrate");
        sample.run_tests(&keys(&["cart"]), true);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        assert!(sample.celebrate.is_none(), "green again, but only the failed tests ran");
        sample.run_tests(&keys(&["cart"]), false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        sample.commands = Arc::new(Green);
        sample.run_tests(&keys(&["cart"]), false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        let said = sample.celebrate.as_ref().map(|(text, _)| text.as_str());
        assert_eq!(said, Some("cart: all 2 tests green"));
        sample.celebrate = None;
        sample.run_tests(&keys(&["cart"]), false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        assert!(sample.celebrate.is_none(), "green after green: nothing new");
    }

    #[tokio::test]
    async fn the_failed_tests_run_again_and_their_results_merge() {
        let temp = TempDir::new("suites-failed-only");
        let (mut sample, mut events) = controller(&temp);
        sample.run_tests(&keys(&["cart"]), false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        sample.run_tests(&keys(&["checkout"]), true);
        assert!(log(&sample).ends_with("No failed tests to run again."), "checkout hasn't run");
        sample.run_tests(&keys(&["cart"]), true);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        let cart = sample.suite("npm:cart").unwrap();
        assert_eq!((cart.status, cart.passed, cart.failed), (Status::Passed, 2, 0));
        assert!(log(&sample).contains("✓ cart (1 test again) - 2 passed"), "{}", log(&sample));
        let restart = |sample: &Controller| {
            let mut reloaded = Suite::new("npm:cart", "cart", Runner::Npm { dir: temp.join("cart"), vitest: false });
            reloaded.load_last(&sample.tests_dir());
            (reloaded.passed, reloaded.failed)
        };
        assert_eq!(restart(&sample), (2, 0), "a restart shows the tests run again too");
        sample.run_tests(&keys(&["cart"]), false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        assert_eq!(restart(&sample), (1, 1), "until it runs whole");
    }

    /// A `dotnet test` whose test host crashes after its first test in a full run, and passes what it's asked for.
    struct Crashing;

    impl Commands for Crashing {
        fn server(&self, root: &Path, app: &App, apps: &[App]) -> anyhow::Result<ServerCommand> {
            Scripts.server(root, app, apps)
        }

        fn build(&self, root: &Path, key: &str) -> Spec {
            Scripts.build(root, key)
        }

        fn npm_ci(&self, dir: &Path) -> anyhow::Result<Spec> {
            Scripts.npm_ci(dir)
        }

        fn test(&self, _: &Runner, results: &Path, names: &[String]) -> anyhow::Result<Spec> {
            let result = |name: &str, outcome: &str| {
                format!(r#"<UnitTestResult testId="{name}" testName="Cart.{name}" outcome="{outcome}" />"#)
            };
            let (failed, code) = if names.is_empty() { ("Failed", 1) } else { ("Passed", 0) };
            let tests = result("Adds", "Passed") + &result("Rounds", failed);
            // What the run writes: copied there by it, so it isn't there before.
            let next = results.with_extension("next");
            crate::testing::write(&next, &format!("<TestRun><Results>{tests}</Results></TestRun>"));
            let copy = if cfg!(windows) { "copy /y" } else { "cp" };
            let name = |path: &Path| path.file_name().expect("a file").to_string_lossy().into_owned();
            let script = format!("{copy} {} {}&& echo The test host crashed&& exit {code}", name(&next), name(results));
            Ok(shell(script, results.parent().expect("the tests folder")))
        }

        fn test_build(&self, project: &Path) -> Spec {
            Scripts.test_build(project)
        }
    }

    #[tokio::test]
    async fn failed_tests_that_pass_again_dont_make_a_run_that_broke_off_green() {
        let temp = TempDir::new("suites-crashed");
        let (mut sample, mut events) = controller(&temp);
        sample.commands = Arc::new(Crashing);
        let key = "dotnet:cart".to_string();
        let project = temp.join("cart").join("Cart.Tests.csproj");
        let suite = Suite::new(key.clone(), "Cart", Runner::Dotnet { project });
        sample.suites = Some(vec![suite]);
        sample.run_tests(std::slice::from_ref(&key), false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        assert_eq!(sample.suite(&key).map(|suite| (suite.status, suite.failed)), Some((Status::Failed, 1)));
        assert_eq!(sample.suite(&key).unwrap().broke_off, None, "a failed test explains its exit code");
        // The same run, had it been known to break off.
        sample.suites.iter_mut().flatten().for_each(|suite| suite.broke_off = Some("the test host crashed".into()));
        sample.run_tests(std::slice::from_ref(&key), true);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        let suite = sample.suite(&key).unwrap();
        assert_eq!((suite.status, suite.failed, suite.passed), (Status::Error, 0, 2), "{}", log(&sample));
        assert_eq!(suite.note, "its last full run broke off - the test host crashed");
        let mut restarted = Suite::new(key.clone(), "Cart", suite.runner.clone());
        restarted.load_last(&sample.tests_dir());
        assert_eq!((restarted.status, restarted.note.as_str()), (Status::Error, "the test host crashed"));
    }

    #[tokio::test]
    async fn a_full_run_collects_coverage_with_the_setting_on_and_a_run_of_the_failed_tests_doesnt() {
        let temp = TempDir::new("suites-coverage");
        let (mut sample, mut events) = controller(&temp);
        sample.run_tests(&keys(&["cart"]), false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        assert!(sample.coverage.suite("npm:cart").is_none(), "the setting is off: no coverage");
        assert!(!log(&sample).contains("coverage"), "{}", log(&sample));

        sample.set_toggle(crate::config::Toggle::Coverage, true);
        sample.run_tests(&keys(&["cart"]), false);
        assert!(sample.suite("npm:cart").unwrap().coverage.collecting, "its row says so while it runs");
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        assert!(log(&sample).contains("· coverage 75.0%"), "{}", log(&sample));
        let cart = sample.suite("npm:cart").unwrap();
        assert!(!cart.coverage.collecting && cart.coverage.read_at.is_some());
        sample.run_tests(&keys(&["cart"]), true);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        assert_eq!(sample.coverage.suite("npm:cart").map(|runs| runs.runs.len()), Some(1), "failed tests only: none");
        sample.run_tests(&keys(&["cart"]), false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        assert!(log(&sample).contains("· coverage 75.0% (+0.0)"), "{}", log(&sample));
        let kept = crate::run::coverage::CoverageHistory::load(&sample.tests_dir());
        assert_eq!(kept.suite("npm:cart").map(|runs| runs.runs.len()), Some(2), "kept for a restart");
    }

    #[tokio::test]
    async fn one_test_runs_on_its_own_and_its_result_joins_the_suites() {
        let temp = TempDir::new("suites-one");
        let (mut sample, mut events) = controller(&temp);
        sample.run_tests(&keys(&["cart"]), false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        sample.run_test("npm:cart", "rounds");
        assert_eq!(sample.suite("npm:cart").unwrap().rerun, ["rounds"]);
        assert_eq!(log(&sample).lines().last(), Some("Running 1 test: rounds"));
        sample.run_test("npm:cart", "adds");
        assert_eq!(log(&sample).lines().last(), Some("cart is already running."));
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        let cart = sample.suite("npm:cart").unwrap();
        assert_eq!((cart.passed, cart.failed, cart.rerun.len()), (2, 0, 0));
        assert!(log(&sample).contains("✓ cart (1 test again) - 2 passed"), "{}", log(&sample));
    }

    #[tokio::test]
    async fn a_class_runs_in_one_run_of_its_suite() {
        let temp = TempDir::new("suites-class");
        let (mut sample, mut events) = controller(&temp);
        sample.run_tests(&keys(&["cart"]), false);
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        sample.run_class("npm:cart", "cart.");
        assert_eq!(sample.suite("npm:cart").unwrap().rerun, [format!("cart{}", crate::run::suites::UNDER)]);
        assert_eq!(log(&sample).lines().last(), Some("Running the tests in cart"));
        sample.run_class("npm:cart", "checkout");
        assert_eq!(log(&sample).lines().last(), Some("cart is already running."));
        run_until(&mut sample, &mut events, |sample| !sample.tests_active()).await;
        let cart = sample.suite("npm:cart").unwrap();
        assert_eq!((cart.passed + cart.failed, cart.rerun.len()), (2, 0), "the suite's tests kept: {}", log(&sample));
    }

    #[tokio::test]
    async fn suites_without_packages_are_said_once_and_untested_ones_never_run() {
        let temp = TempDir::new("suites-packages");
        let (mut sample, _events) = controller(&temp);
        let nx = |name: &str| {
            Suite::new(format!("nx:{name}"), name, Runner::Nx { workspace: temp.join("spa"), project: name.into() })
        };
        let mut empty = nx("models");
        empty.untested = true;
        sample.suites = Some(vec![nx("core"), nx("settings"), empty]);
        sample.run_tests(&["nx:core".into(), "nx:settings".into(), "nx:models".into()], false);
        assert!(!sample.tests_active(), "nothing queued");
        let log = log(&sample);
        let lines: Vec<&str> = log.lines().collect();
        assert_eq!(lines.len(), 1, "one line for the folder: {lines:?}");
        assert!(lines[0].starts_with("2 suites can't run: "), "{}", lines[0]);
        assert!(lines[0].ends_with("has no node_modules - i installs the packages"), "{}", lines[0]);
        assert!(sample.suite("nx:core").unwrap().needs_packages.is_some());
        assert_eq!(sample.suite("nx:core").unwrap().status, Status::Idle, "not red");
    }

    #[tokio::test]
    async fn npm_ci_pauses_its_folders_suites_and_a_stop_puts_the_queued_back() {
        let temp = TempDir::new("suites-stop");
        let (mut sample, _events) = controller(&temp);
        sample.run_tests(&keys(&["cart", "checkout"]), false);
        sample.pause_npm_suites(&temp.join("cart"));
        assert_eq!(sample.suite("npm:cart").unwrap().note, "waits for npm ci");
        assert_eq!(sample.test_queue, keys(&["cart", "checkout"]), "first again");
        sample.stop_tests(false);
        assert!(!sample.tests_active());
        assert_eq!(sample.suite("npm:cart").unwrap().status, Status::Idle, "as before");
        assert_eq!(log(&sample).lines().last(), Some("■ Tests stopped"));
    }
}
