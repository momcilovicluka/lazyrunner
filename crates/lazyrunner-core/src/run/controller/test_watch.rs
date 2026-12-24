//! Test watch (`w` / `W` in the tests view): a watched suite runs again when its code is saved - a quiet moment after
//! the last save, so a formatter pass or a checkout is one run. A green suite runs whole; a red one its failed tests,
//! then, if they pass, whole, so the green is real. A running suite is never cancelled: a save during its run runs it
//! again after. .NET suites follow the profile's watch folder - only those a save affects: the saved file's project
//! is theirs or one they reference (`<ProjectReference>`, directly or not); a file no project owns affects all of
//! them. npm and Nx ones follow their own folder, watched while they are, and so do command apps' (Python, Go, Rust:
//! the app's `watch` globs there). A suite can instead watch one test, pinned in the test picker (`a`): a save runs only it - the tight loop for
//! a new test. For this session only: opening lazyrunner never runs tests by itself.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::Controller;
use crate::output::Hue;
use crate::run::impact::owning_project;
use crate::run::suites::{Outcome, Runner};
use crate::run::watcher::{self, CodeWatcher, Sources};

/// How long saving has to be quiet before the watched suites run.
pub const QUIET: Duration = Duration::from_millis(400);
/// The least time between two runs of a suite the watch starts.
const BETWEEN: Duration = Duration::from_millis(1500);

#[derive(Default)]
pub struct TestWatch {
    /// The suites watched, by key.
    pub suites: BTreeSet<String>,
    /// The watched suites that watch one test of theirs, not the whole: the test, by the suite's key.
    pub pinned: BTreeMap<String, String>,
    /// Saved, waiting for the quiet: the suites, and the last save (when, which file).
    due: BTreeSet<String>,
    last_save: Option<(Instant, PathBuf)>,
    /// Why a saved .NET suite runs: the project it references that changed.
    why: HashMap<String, String>,
    /// Saved while they ran: they run again once their run is over.
    again: BTreeSet<String>,
    /// Red, their failed tests running: whole next, if those pass.
    then_whole: BTreeSet<String>,
    ran: HashMap<String, Instant>,
    /// Whether each watched suite (its pinned test, when it has one) was green after its last run: a flip notifies.
    colors: HashMap<String, bool>,
    /// The npm, Nx and command apps' suites' folders, watched.
    watchers: Vec<(Watched, CodeWatcher)>,
}

/// A watched folder, and the globs of a command app's code there (`None`: an npm or Nx suite's).
type Watched = (PathBuf, Option<Vec<String>>);

impl TestWatch {
    /// How long until the saved suites run, while they wait for the quiet.
    pub fn runs_in(&self, now: Instant) -> Option<Duration> {
        let (at, _) = self.last_save.as_ref().filter(|_| !self.due.is_empty())?;
        Some(QUIET.saturating_sub(now.saturating_duration_since(*at)))
    }

    /// How much of the quiet is left, 1 to 0, while the saved suites wait for it (the header's capsule drains it).
    pub fn quiet_left(&self, now: Instant) -> Option<f64> {
        self.runs_in(now).map(|left| left.as_secs_f64() / QUIET.as_secs_f64())
    }

    /// When the watch last queued suite `key` to run (its row sweeps once).
    pub fn queued_at(&self, key: &str) -> Option<Instant> {
        self.ran.get(key).copied()
    }

    /// Whether suite `key` waits to run for a save, and why (the project it references that changed).
    #[cfg(test)]
    pub(super) fn due_for(&self, key: &str) -> Option<Option<&str>> {
        self.due.contains(key).then(|| self.why.get(key).map(String::as_str))
    }

    /// The command apps' folders it listens to for saves, and the globs of what counts there.
    #[cfg(test)]
    pub(super) fn listens(&self) -> Vec<(PathBuf, Vec<String>)> {
        let commands = self.watchers.iter().filter_map(|((folder, globs), _)| Some((folder.clone(), globs.clone()?)));
        commands.collect()
    }

    /// `r` / `f` and the like reset what a save was about to run of these.
    pub(super) fn ran_by_hand(&mut self, keys: &[String]) {
        for key in keys {
            self.due.remove(key);
        }
    }

    /// `s`: what was waiting to run doesn't; the watch stays.
    pub(super) fn drop_pending(&mut self) {
        self.due.clear();
        self.again.clear();
        self.then_whole.clear();
        self.last_save = None;
    }
}

impl Controller {
    /// `w` / `W`: watches these suites, or, when all of them are watched, stops; one watching a pinned test watches
    /// all of itself again.
    pub fn toggle_watch(&mut self, keys: &[String]) {
        let keys: Vec<String> =
            keys.iter().filter(|key| self.suite(key).is_some_and(|suite| !suite.untested)).cloned().collect();
        if keys.is_empty() {
            self.add_log("Nothing to watch here: these projects have no test files.", Hue::DarkGray);
            return;
        }
        if keys.iter().any(|key| self.test_watch.pinned.contains_key(key)) {
            for key in &keys {
                self.test_watch.pinned.remove(key);
                self.test_watch.colors.remove(key);
                self.test_watch.suites.insert(key.clone());
            }
            let names = self.suite_names(&keys);
            self.add_log(format!("◉ Watching all of {names} again: a save runs them"), Hue::Cyan);
            self.update_test_watchers();
            return;
        }
        let stop = keys.iter().all(|key| self.test_watch.suites.contains(key));
        for key in &keys {
            if stop {
                self.test_watch.suites.remove(key);
                self.test_watch.due.remove(key);
            } else {
                self.test_watch.suites.insert(key.clone());
            }
        }
        let names = self.suite_names(&keys);
        if stop {
            self.add_log(format!("Stopped watching {names}"), Hue::DarkGray);
        } else {
            self.add_log(
                format!("◉ Watching {names}: a save runs them again (s stops a run, a again unwatches)"),
                Hue::Cyan,
            );
        }
        self.update_test_watchers();
    }

    /// `a` in the test picker: suite `key` watches only `test` (a save runs just it); again on it stops watching.
    pub fn pin_watch(&mut self, key: &str, test: &str) {
        let Some(suite) = self.suite(key) else { return };
        let suite_name = suite.name.clone();
        if !suite.tests.iter().any(|known| known.name == test) {
            self.add_log(format!("{suite_name} has no result for {test} yet - r runs it once"), Hue::DarkGray);
            return;
        }
        self.test_watch.colors.remove(key);
        if self.test_watch.pinned.get(key).is_some_and(|pinned| pinned == test) {
            self.test_watch.pinned.remove(key);
            self.test_watch.suites.remove(key);
            self.test_watch.due.remove(key);
            self.add_log(format!("Stopped watching {test}"), Hue::DarkGray);
        } else {
            self.test_watch.pinned.insert(key.to_string(), test.to_string());
            self.test_watch.suites.insert(key.to_string());
            self.add_log(
                format!("◉ Watching {test} in {suite_name}: a save runs only it (a on the suite watches all of it)"),
                Hue::Cyan,
            );
        }
        self.update_test_watchers();
    }

    /// A file was saved: the watched suites it belongs to run once saving is quiet. `dotnet`: a .NET source in the
    /// profile's watch folder; otherwise one in a watched npm, Nx or command app's suite's folder.
    pub(super) fn test_file_saved(&mut self, path: &Path, dotnet: bool, now: Instant) {
        let owner = if dotnet { owning_project(path, &self.root) } else { None };
        let hit: Vec<(String, Option<String>)> = self
            .suites
            .iter()
            .flatten()
            .filter(|suite| self.test_watch.suites.contains(&suite.key))
            .filter_map(|suite| {
                let why = match &suite.runner {
                    Runner::Dotnet { project } if dotnet => match &owner {
                        Some(owner) => Some(affected(project, owner)?),
                        None => None,
                    },
                    Runner::Npm { dir, .. } | Runner::Nx { workspace: dir, .. }
                        if !dotnet && path.starts_with(dir) && watcher::is_test_source(path) =>
                    {
                        None
                    }
                    Runner::Command(tests) if !dotnet && tests.sources().has(path) => None,
                    _ => return None,
                };
                Some((suite.key.clone(), why))
            })
            .collect();
        if hit.is_empty() {
            return;
        }
        for (key, why) in hit {
            match why.filter(|why| !why.is_empty()) {
                Some(why) => self.test_watch.why.insert(key.clone(), why),
                None => self.test_watch.why.remove(&key),
            };
            self.test_watch.due.insert(key);
        }
        self.test_watch.last_save = Some((now, path.to_path_buf()));
    }

    /// Once saving has been quiet: the saved suites run - or again after their run, or after the least time between.
    pub(super) fn tick_test_watch(&mut self, now: Instant) {
        let finished: Vec<String> = self
            .test_watch
            .again
            .iter()
            .filter(|key| !self.suite(key).is_some_and(|suite| suite.is_active()))
            .cloned()
            .collect();
        for key in finished {
            self.test_watch.again.remove(&key);
            self.test_watch.due.insert(key);
            self.test_watch.last_save.get_or_insert_with(|| (now - QUIET, PathBuf::new()));
        }
        let Some((at, file)) = self.test_watch.last_save.clone() else { return };
        if self.test_watch.due.is_empty() || now.saturating_duration_since(at) < QUIET {
            return;
        }
        let (mut whole, mut failed, mut pins) = (Vec::new(), Vec::new(), Vec::new());
        for key in std::mem::take(&mut self.test_watch.due) {
            let Some(suite) = self.suite(&key) else { continue };
            if suite.is_active() {
                self.test_watch.again.insert(key);
            } else if self.test_watch.ran.get(&key).is_some_and(|ran| now.saturating_duration_since(*ran) < BETWEEN) {
                self.test_watch.due.insert(key);
            } else if let Some(test) = self.test_watch.pinned.get(&key) {
                pins.push((key.clone(), test.clone()));
            } else if suite.failed > 0 {
                failed.push(key);
            } else {
                whole.push(key);
            }
        }
        if self.test_watch.due.is_empty() {
            self.test_watch.last_save = None;
        }
        if whole.is_empty() && failed.is_empty() && pins.is_empty() {
            return;
        }
        let name = file.file_name().map_or("a file".into(), |name| name.to_string_lossy().into_owned());
        let all: Vec<String> = whole.iter().chain(&failed).chain(pins.iter().map(|(key, _)| key)).cloned().collect();
        let named = if all.len() > 2 {
            self.suite_names(&all)
        } else {
            let label = |key: &String| {
                let name = self.suite(key).map(|suite| suite.name.clone()).unwrap_or_default();
                match self.test_watch.why.get(key) {
                    Some(why) => format!("{name} ({why})"),
                    None => name,
                }
            };
            all.iter().map(label).collect::<Vec<_>>().join(" + ")
        };
        for key in &all {
            self.test_watch.why.remove(key);
        }
        self.add_log(format!("↻ {name} changed - running the watched tests: {named}"), Hue::Cyan);
        for key in &all {
            self.test_watch.ran.insert(key.clone(), now);
        }
        self.test_watch.then_whole.extend(failed.iter().cloned());
        if !whole.is_empty() {
            self.run_tests(&whole, false);
        }
        if !failed.is_empty() {
            self.run_tests(&failed, true);
        }
        for (key, test) in pins {
            self.run_test(&key, &test);
        }
    }

    /// A suite's run is over: a pinned test that's gone (renamed) stops being watched; a red watched suite whose
    /// failed tests now pass runs whole; one that turned green or red says so in a desktop notification.
    pub(super) fn watched_run_over(&mut self, key: &str) {
        if !self.test_watch.suites.contains(key) {
            return;
        }
        if let Some(test) = self.test_watch.pinned.get(key).cloned()
            && let Some(suite) = self.suite(key)
            && suite.total() > 0
            && !suite.tests.iter().any(|known| known.name == test)
        {
            let name = suite.name.clone();
            self.test_watch.pinned.remove(key);
            self.test_watch.suites.remove(key);
            self.add_log(
                format!("Stopped watching {test}: {name} has no test by that name now (renamed?)"),
                Hue::Yellow,
            );
            self.update_test_watchers();
            return;
        }
        let partly = self.test_watch.then_whole.remove(key);
        let Some(suite) = self.suite(key) else { return };
        if partly && suite.failed == 0 {
            let name = suite.name.clone();
            self.add_log(format!("{name}: the failed tests pass - checking the rest"), Hue::Cyan);
            self.run_tests(&[key.to_string()], false);
            return;
        }
        self.notice_flip(key);
    }

    /// A watched suite (or its pinned test) that turned green or red since its last run: a desktop notification -
    /// the transition is what's worth one; staying the same colour isn't.
    fn notice_flip(&mut self, key: &str) {
        let Some(green) = self.watch_color(key) else { return };
        let was = self.test_watch.colors.insert(key.to_string(), green);
        if was.is_none_or(|was| was == green) {
            return;
        }
        let Some(suite) = self.suite(key) else { return };
        let what = match self.test_watch.pinned.get(key) {
            Some(test) => format!("{test} in {}", suite.name),
            None => suite.name.clone(),
        };
        let notice = if green {
            (format!("{what} passes again"), format!("{} passed", suite.passed))
        } else {
            (format!("{what} fails now"), format!("{} failed, {} passed", suite.failed, suite.passed))
        };
        self.notifications.push(notice);
    }

    /// Whether a watched suite is green: its pinned test passed, or none of its tests failed; `None` before a result.
    fn watch_color(&self, key: &str) -> Option<bool> {
        let suite = self.suite(key)?;
        match self.test_watch.pinned.get(key) {
            Some(test) => {
                suite.tests.iter().find(|known| known.name == *test).map(|known| known.outcome != Outcome::Failed)
            }
            None => (suite.total() > 0).then_some(suite.failed == 0),
        }
    }

    /// After the suites are found again (a branch change): the watched ones that are gone stop being watched.
    pub(super) fn prune_test_watch(&mut self) {
        let gone: Vec<String> =
            self.test_watch.suites.iter().filter(|key| self.suite(key).is_none()).cloned().collect();
        for key in &gone {
            self.test_watch.suites.remove(key);
            self.test_watch.pinned.remove(key);
            self.add_log(format!("Stopped watching {key}: it isn't here any more"), Hue::Yellow);
        }
        if !gone.is_empty() {
            self.update_test_watchers();
        }
    }

    /// The watched npm, Nx and command apps' suites' folders are watched, no others; each watched suite's colour now is the one a
    /// flip is measured against.
    fn update_test_watchers(&mut self) {
        let watched: Vec<String> = self.test_watch.suites.iter().cloned().collect();
        self.test_watch.colors.retain(|key, _| watched.contains(key));
        for key in watched {
            if !self.test_watch.colors.contains_key(&key)
                && let Some(green) = self.watch_color(&key)
            {
                self.test_watch.colors.insert(key, green);
            }
        }
        let wanted: BTreeSet<Watched> = self
            .suites
            .iter()
            .flatten()
            .filter(|suite| self.test_watch.suites.contains(&suite.key))
            .filter_map(|suite| match &suite.runner {
                Runner::Npm { dir, .. } | Runner::Nx { workspace: dir, .. } => Some((dir.clone(), None)),
                Runner::Command(tests) => Some((tests.folder(), Some(tests.watched()))),
                Runner::Dotnet { .. } => None,
            })
            .collect();
        self.test_watch.watchers.retain(|(watched, _)| wanted.contains(watched));
        for watched in wanted {
            if self.test_watch.watchers.iter().any(|(known, _)| *known == watched) {
                continue;
            }
            let (dir, globs) = &watched;
            let watching = match globs {
                Some(globs) => watcher::watch_command_tests(Sources::new(dir, globs), self.events.clone()),
                None => watcher::watch_tests(dir, self.events.clone()),
            };
            match watching {
                Some(watching) => self.test_watch.watchers.push((watched, watching)),
                None => self.add_log(format!("Can't watch {} for test changes", dir.display()), Hue::Yellow),
            }
        }
    }

    /// "Orders.Tests", "Orders.Tests + Billing.Tests", "5 test suites".
    fn suite_names(&self, keys: &[String]) -> String {
        if keys.len() > 2 {
            return format!("{} test suites", keys.len());
        }
        keys.iter().filter_map(|key| self.suite(key).map(|suite| suite.name.clone())).collect::<Vec<_>>().join(" + ")
    }
}

/// Whether test project `tests` runs for a change to project `changed`: it is that project (`""`), or references
/// it, directly or not ("references Orders, which changed"); `None` when it does neither.
fn affected(tests: &Path, changed: &Path) -> Option<String> {
    let changed_key = same(changed);
    if same(tests) == changed_key {
        return Some(String::new());
    }
    let references = crate::run::build::projects(tests);
    references.iter().any(|project| same(project) == changed_key).then(|| {
        let name = changed.file_stem().map_or(String::new(), |stem| stem.to_string_lossy().into_owned());
        format!("references {name}, which changed")
    })
}

/// A path as it compares with another: one kind of slash, any case.
fn same(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}
