//! `C` on a suite in `T` (#118): the suite run here and in another worktree - there by the lazyrunner open there - and
//! what differs: tests that pass in one and fail in the other, those only one has, those that took much longer in one.
//! `Enter` shows a test's two results side by side. One comparison at a time; it goes on when its view closes, and
//! says in the log how it went. `Esc` stops it, the run there too while that one is its own. When both worktrees use
//! one database the runs come one after the other. Drawn by [`super::compare_suites_paint`].

use std::path::PathBuf;
use std::time::{Duration, Instant};

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::compare_all::Side;
use lazyrunner_core::run::compare_suites::{Flipped, Only, SuiteComparison, Timed, compare};
use lazyrunner_core::run::controller::compare_suites::{RunHere, SuiteThere};
use lazyrunner_core::run::suite_there::{Doing, Failure, RunThere};
use lazyrunner_core::run::suites::{Outcome, TestResult};

use super::keys::wrapped;
use super::mouse::Target;
use super::requests::took;
use super::{Overlay, Ui, copy};

/// Ctrl+d / Ctrl+u move this far.
const PAGE: usize = 10;
/// Who asks the other lazyrunner, before what tells its runs apart: this process and the comparison.
const LABEL: &str = "compare";

pub enum Stage {
    /// Which of these worktrees.
    Picking(Vec<SuiteThere>, usize),
    /// The comparison under way, or the one that's over.
    Watching,
}

pub struct View {
    /// The suite it was opened on.
    pub key: String,
    pub stage: Stage,
    /// The comparison it shows: another one starts at the top.
    pub of: Option<u64>,
    pub index: usize,
    /// `Enter`: the picked test's two results, from this line.
    pub detail: Option<usize>,
    /// The tests view it was opened from, shown again when it closes.
    pub back: Box<Overlay>,
}

/// One worktree's run of the suite.
enum Half<R> {
    Waiting,
    Running(R),
    Done(Vec<TestResult>),
}

/// How long quitting waits for the run in the other worktree to be stopped.
const LEAVING: Duration = Duration::from_secs(3);
const LEAVING_POLL: Duration = Duration::from_millis(20);

pub enum Ending {
    Compared(SuiteComparison),
    Stopped,
    Failed(String),
}

pub struct Over {
    pub ending: Ending,
    pub at: Instant,
    /// When it was first on screen: its marks turn from then.
    pub shown: Option<Instant>,
    /// The agent that asked for it has it.
    pub read: bool,
}

/// The comparison under way or, until the next one, the last one.
pub struct Run {
    pub id: u64,
    pub key: String,
    /// The suite's name.
    pub suite: String,
    /// This worktree, by its folder and name.
    pub root: PathBuf,
    pub here: String,
    pub there: SuiteThere,
    /// The agent it's for (none: you).
    pub by: Option<String>,
    mine: Half<RunHere>,
    theirs: Half<RunThere>,
    pub over: Option<Over>,
}

/// The comparison, and the runs in other worktrees being stopped: how that goes is still said.
#[derive(Default)]
pub struct State {
    pub run: Option<Run>,
    stopping: Vec<RunThere>,
    started: u64,
}

impl State {
    /// The one under way, when one is.
    pub fn running(&self) -> Option<&Run> {
        self.run.as_ref().filter(|run| run.over.is_none())
    }
}

/// However lazyrunner is left - quit, another project, an error - the tests in the other worktree don't go on for
/// nobody.
impl Drop for State {
    fn drop(&mut self) {
        if let Some(Half::Running(run)) = self.run.take().map(|run| run.theirs) {
            run.stop();
            self.stopping.push(run);
        }
        let until = Instant::now() + LEAVING;
        while !self.stopping.is_empty() && Instant::now() < until {
            self.stopping.retain(|run| run.over().is_none());
            std::thread::sleep(LEAVING_POLL);
        }
    }
}

/// A test in the list.
#[derive(Clone, Copy)]
pub enum Listed<'a> {
    Flipped(&'a Flipped),
    Only(&'a Only),
    Timed(&'a Timed),
}

/// All that's listed, in order.
pub fn listed(found: &SuiteComparison) -> Vec<Listed<'_>> {
    let flipped = found.flipped.iter().map(Listed::Flipped);
    let only = found.only.iter().map(Listed::Only);
    flipped.chain(only).chain(found.timed.iter().map(Listed::Timed)).collect()
}

impl Run {
    pub fn name(&self, side: Side) -> &str {
        match side {
            Side::Here => &self.here,
            Side::There => &self.there.name,
        }
    }

    pub fn found(&self) -> Option<&SuiteComparison> {
        match &self.over.as_ref()?.ending {
            Ending::Compared(found) => Some(found),
            _ => None,
        }
    }

    /// What each worktree's run is doing; None for one that's done.
    pub fn doing(&self, controller: &Controller) -> [Option<Doing>; 2] {
        let mine = match &self.mine {
            Half::Waiting => Some(Doing::Waiting("waits for the tests that run here".into())),
            Half::Running(_) => Some(controller.suite_doing_here(&self.key)),
            Half::Done(_) => None,
        };
        let theirs = match &self.theirs {
            Half::Waiting => Some(Doing::Waiting(format!("waits for {}", self.here))),
            Half::Running(run) => Some(run.doing()),
            Half::Done(_) => None,
        };
        [mine, theirs]
    }

    /// Each worktree's results once they're there, or why there will be none.
    fn step(&mut self, controller: &mut Controller) -> Option<Ending> {
        if self.root != controller.root {
            return Some(Ending::Failed(format!("lazyrunner switched away from {}", self.here)));
        }
        if let Err(why) = self.step_here(controller) {
            return Some(Ending::Failed(format!("{}: {why}", self.here)));
        }
        match self.step_there(controller) {
            Ok(()) => {}
            Err(Failure::Stopped) => return Some(Ending::Stopped),
            Err(Failure::Why(why)) => return Some(Ending::Failed(why)),
        }
        match (&self.mine, &self.theirs) {
            (Half::Done(mine), Half::Done(theirs)) if mine.is_empty() && theirs.is_empty() => {
                Some(Ending::Failed("no tests ran in either".into()))
            }
            (Half::Done(mine), Half::Done(theirs)) => Some(Ending::Compared(compare(mine, theirs))),
            _ => None,
        }
    }

    fn step_here(&mut self, controller: &mut Controller) -> Result<(), String> {
        match &self.mine {
            Half::Waiting => {
                if let Some(run) = controller.run_suite_to_compare(&self.key, self.by.as_deref()) {
                    self.mine = Half::Running(run?);
                }
            }
            Half::Running(run) => {
                if let Some(tests) = controller.suite_ran_here(&self.key, *run) {
                    self.mine = Half::Done(tests?);
                }
            }
            Half::Done(_) => {}
        }
        Ok(())
    }

    fn step_there(&mut self, controller: &Controller) -> Result<(), Failure> {
        match &self.theirs {
            // With one database for both, only once the run here is over.
            Half::Waiting if self.there.shared_database.is_none() || matches!(self.mine, Half::Done(_)) => {
                let label = format!("{LABEL} {}-{}", std::process::id(), self.id);
                let ask = controller.suite_ask(&self.key, &self.there, label);
                self.theirs = Half::Running(RunThere::start(ask.map_err(Failure::Why)?));
            }
            Half::Running(run) => match run.over() {
                Some(Ok(tests)) => self.theirs = Half::Done(tests),
                Some(Err(failure)) => {
                    // Nothing of it is left to stop.
                    self.theirs = Half::Waiting;
                    return Err(failure);
                }
                None => {}
            },
            _ => {}
        }
        Ok(())
    }

    /// Stops what of it still runs; the run there, which takes a moment to stop.
    fn stop(&mut self, controller: &mut Controller) -> Option<RunThere> {
        if let Half::Running(run) = &self.mine
            && !controller.stop_suite_here(&self.key, *run)
        {
            let text = format!("{} goes on in {}: other suites run with it.", self.suite, self.here);
            controller.add_log(text, Hue::DarkGray);
        }
        match std::mem::replace(&mut self.theirs, Half::Waiting) {
            Half::Running(run) => {
                run.stop();
                Some(run)
            }
            _ => None,
        }
    }
}

/// `C` on suite `key`: the comparison under way when there's one, the suite's last one when it's new to you, else a
/// new one; asks which worktree when there's more than one. Why it can't goes to the log.
pub fn open(ui: &mut Ui, controller: &mut Controller, key: &str) {
    let last = ui.suites_compared.run.as_ref();
    let running = last.is_some_and(|run| run.over.is_none());
    let new = |run: &Run| run.key == key && run.over.as_ref().is_some_and(|over| over.shown.is_none());
    if running || last.is_some_and(new) {
        watch(ui);
        return;
    }
    match others(controller) {
        Err(why) => controller.add_log(format!("Can't compare: {why}."), Hue::Yellow),
        Ok(others) => pick(ui, controller, key, others),
    }
}

fn others(controller: &mut Controller) -> Result<Vec<SuiteThere>, String> {
    controller.read_instances(Duration::ZERO);
    controller.suite_worktrees()
}

fn pick(ui: &mut Ui, controller: &mut Controller, key: &str, mut others: Vec<SuiteThere>) {
    if others.len() == 1 {
        begin(ui, controller, key, others.remove(0), None);
        watch(ui);
        return;
    }
    let last = ui.compared_with.as_ref().and_then(|last| others.iter().position(|other| other.root == *last));
    show(ui, key, Stage::Picking(others, last.unwrap_or(0)));
}

/// Shows the comparison there is, under way or over.
pub fn watch(ui: &mut Ui) {
    if let Some(key) = ui.suites_compared.run.as_ref().map(|run| run.key.clone()) {
        show(ui, &key, Stage::Watching);
    }
}

fn show(ui: &mut Ui, key: &str, stage: Stage) {
    let back = match ui.overlay.take() {
        Some(Overlay::CompareSuites(view)) => view.back,
        Some(tests @ Overlay::Tests { .. }) => Box::new(tests),
        _ => Box::new(Overlay::Tests { index: super::suites::FIRST_SUITE, scroll: 0, picking: None }),
    };
    let view = View { key: key.to_string(), stage, of: None, index: 0, detail: None, back };
    ui.overlay = Some(Overlay::CompareSuites(Box::new(view)));
}

/// Starts comparing suite `key` with `there` for `by` (none: you), in place of the last comparison; its id.
pub fn begin(ui: &mut Ui, controller: &mut Controller, key: &str, there: SuiteThere, by: Option<String>) -> u64 {
    if by.is_none() {
        ui.compared_with = Some(there.root.clone());
    }
    let state = &mut ui.suites_compared;
    state.started += 1;
    let run = Run {
        id: state.started,
        key: key.to_string(),
        suite: controller.suite(key).map_or_else(|| key.to_string(), |suite| suite.name.clone()),
        root: controller.root.clone(),
        here: controller.worktree_name(&controller.root),
        there,
        by,
        mine: Half::Waiting,
        theirs: Half::Waiting,
        over: None,
    };
    let turns =
        run.there.shared_database.as_ref().map(|database| format!(", one after the other: both use {database}"));
    let text = format!("Δ Comparing {} with {}{}…", run.suite, run.there.name, turns.unwrap_or_default());
    controller.add_log(text, Hue::DarkGray);
    state.run = Some(run);
    poll(ui, controller);
    ui.suites_compared.started
}

/// Each tick: how the two runs do; once both are over, what differs, in the log too.
pub fn poll(ui: &mut Ui, controller: &mut Controller) {
    ui.suites_compared.stopping.retain(|run| match run.over() {
        None => true,
        Some(Err(Failure::Why(why))) => {
            controller.add_log(format!("✗ {why}"), Hue::Yellow);
            false
        }
        Some(_) => false,
    });
    let Some(run) = ui.suites_compared.run.as_mut().filter(|run| run.over.is_none()) else { return };
    if let Some(ending) = run.step(controller) {
        finish(ui, controller, ending);
    }
}

/// It's over: what still runs is stopped, and the log says how it went.
fn finish(ui: &mut Ui, controller: &mut Controller, ending: Ending) {
    let state = &mut ui.suites_compared;
    let Some(run) = &mut state.run else { return };
    state.stopping.extend(run.stop(controller));
    let what = format!("{} in {} and {}", run.suite, run.here, run.there.name);
    let (text, hue) = match &ending {
        Ending::Compared(found) if found.same() => (format!("Δ {what}: {}", verdict(found)), Hue::Green),
        Ending::Compared(found) => (format!("Δ {what}: {}", verdict(found)), Hue::Yellow),
        Ending::Stopped => (format!("Comparing {what} was stopped."), Hue::DarkGray),
        Ending::Failed(why) => (format!("✗ {what} couldn't be compared: {why}"), Hue::Red),
    };
    controller.add_log(text, hue);
    run.over = Some(Over { ending, at: ui.now, shown: None, read: false });
}

/// How they compare, in words: `2 fail in one · 1 only in one · 1 much slower in one`.
pub fn verdict(found: &SuiteComparison) -> String {
    let counts = [
        (found.flipped.len(), "fail in one"),
        (found.only.len(), "only in one"),
        (found.timed.len(), "much slower in one"),
    ];
    let said: Vec<String> =
        counts.iter().filter(|(count, _)| *count > 0).map(|(count, what)| format!("{count} {what}")).collect();
    if said.is_empty() { "nothing differs".into() } else { said.join(" · ") }
}

fn view_mut(ui: &mut Ui) -> Option<&mut View> {
    match &mut ui.overlay {
        Some(Overlay::CompareSuites(view)) => Some(view),
        _ => None,
    }
}

/// Closes it, back to the tests; the comparison goes on.
fn close(ui: &mut Ui) {
    if let Some(Overlay::CompareSuites(view)) = ui.overlay.take() {
        ui.overlay = Some(*view.back);
    }
}

/// A key on it; false for one it doesn't use.
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    let running = ui.suites_compared.running().is_some();
    let Some(view) = view_mut(ui) else { return false };
    if let Stage::Picking(others, at) = &mut view.stage {
        let count = others.len();
        match name {
            "j" | "DownArrow" => *at = wrapped(*at, 1, count),
            "k" | "UpArrow" => *at = wrapped(*at, -1, count),
            "Enter" | "Space" => {
                let at = *at;
                picked(ui, controller, at);
            }
            "Escape" | "q" | "n" => close(ui),
            digit => {
                if let Some(at) = digit.parse::<usize>().ok().and_then(|at| at.checked_sub(1)) {
                    picked(ui, controller, at);
                }
            }
        }
        return true;
    }
    match name {
        "Escape" if running => {
            finish(ui, controller, Ending::Stopped);
            return true;
        }
        "T" => ui.overlay = None,
        "Escape" | "q" | "h" | "LeftArrow" if view.detail.is_some() => view.detail = None,
        "Escape" | "q" | "h" | "LeftArrow" => close(ui),
        _ if running => return false,
        "." => again(ui, controller),
        "C" => {
            let key = view.key.clone();
            match others(controller) {
                Err(why) => controller.add_log(format!("Can't compare: {why}."), Hue::Yellow),
                Ok(others) => pick(ui, controller, &key, others),
            }
        }
        "y" => copy_it(ui, controller),
        _ => return moved(ui, name),
    }
    true
}

/// `.`: the same comparison again.
fn again(ui: &mut Ui, controller: &mut Controller) {
    let Some(run) = &ui.suites_compared.run else { return };
    let (key, root) = (run.key.clone(), run.there.root.clone());
    // Its lazyrunner may have closed since, or been opened again.
    let there = others(controller).and_then(|others| {
        let found = others.into_iter().find(|other| other.root == root);
        found.ok_or_else(|| "that worktree's lazyrunner was closed".to_string())
    });
    match there {
        Err(why) => controller.add_log(format!("Can't compare: {why}."), Hue::Yellow),
        Ok(there) => {
            begin(ui, controller, &key, there, None);
        }
    }
}

fn picked(ui: &mut Ui, controller: &mut Controller, at: usize) {
    // An agent may have started one meanwhile.
    let running = ui.suites_compared.running().is_some();
    let Some(view) = view_mut(ui) else { return };
    let Stage::Picking(others, _) = &view.stage else { return };
    let Some(there) = others.get(at).cloned() else { return };
    let key = view.key.clone();
    view.stage = Stage::Watching;
    if running {
        controller.add_log("Another comparison is under way: C again once it's over.", Hue::Yellow);
    } else {
        begin(ui, controller, &key, there, None);
    }
}

/// The keys that move: over the list, or down the two results.
fn moved(ui: &mut Ui, name: &str) -> bool {
    let count = ui.suites_compared.run.as_ref().and_then(Run::found).map_or(0, |found| listed(found).len());
    let Some(view) = view_mut(ui) else { return false };
    let last = count.saturating_sub(1);
    match (name, &mut view.detail) {
        ("Enter" | "Space" | "l" | "RightArrow", None) if count > 0 => view.detail = Some(0),
        ("Enter" | "Space", Some(_)) => view.detail = None,
        ("n", Some(top)) => (view.index, *top) = (wrapped(view.index, 1, count), 0),
        ("N", Some(top)) => (view.index, *top) = (wrapped(view.index, -1, count), 0),
        // The painting keeps it within the text.
        (_, Some(top)) => return stepped(name, top, usize::MAX),
        (_, None) => return stepped(name, &mut view.index, last),
    }
    true
}

fn stepped(name: &str, at: &mut usize, last: usize) -> bool {
    *at = match name {
        "j" | "DownArrow" => at.saturating_add(1),
        "k" | "UpArrow" => at.saturating_sub(1),
        "Ctrl+D" | "PageDown" => at.saturating_add(PAGE),
        "Ctrl+U" | "PageUp" => at.saturating_sub(PAGE),
        "g" | "Home" => 0,
        "G" | "End" => last,
        _ => return false,
    }
    .min(last);
    true
}

/// A click on a test picks it, a double click shows its results; on a worktree, compares with it.
pub fn click(ui: &mut Ui, controller: &mut Controller, target: Option<Target>, double: bool) -> bool {
    let Some(view) = view_mut(ui) else { return false };
    let Some(Target::Item(at)) = target else { return false };
    if matches!(view.stage, Stage::Picking(..)) {
        picked(ui, controller, at);
        return true;
    }
    view.index = at;
    if double {
        view.detail = Some(0);
    }
    true
}

/// `y`: the whole comparison, or the test whose results are open.
fn copy_it(ui: &Ui, controller: &mut Controller) {
    let Some(Overlay::CompareSuites(view)) = &ui.overlay else { return };
    let Some((run, found)) = ui.suites_compared.run.as_ref().and_then(|run| Some((run, run.found()?))) else { return };
    let all = listed(found);
    match view.detail.and_then(|_| all.get(view.index)) {
        Some(test) => copy::put(ui.clipboard, controller, &test_text(run, *test), "the test's two results"),
        None => copy::put(ui.clipboard, controller, &text(run, found, &all), "the comparison"),
    }
}

fn text(run: &Run, found: &SuiteComparison, all: &[Listed]) -> String {
    let mut lines = vec![format!("{}: {} against {} - {}", run.suite, run.here, run.there.name, verdict(found))];
    lines.extend(all.iter().map(|test| format!("{}: {}", test.name(), test.said(run))));
    lines.join(copy::NEWLINE)
}

fn test_text(run: &Run, test: Listed) -> String {
    let mut lines = vec![format!("{}: {}", run.suite, test.name())];
    for (side, result) in [Side::Here, Side::There].into_iter().zip(test.results()) {
        lines.push(format!("{}: {}", run.name(side), result.said()));
        lines.extend([result.message, result.stack].into_iter().filter(|part| !part.is_empty()).map(str::to_string));
    }
    lines.join(copy::NEWLINE)
}

/// What one worktree has of a test: no outcome when it isn't there.
#[derive(Clone, Copy, Default)]
pub struct Has<'a> {
    pub outcome: Option<Outcome>,
    pub ms: f64,
    pub message: &'a str,
    pub stack: &'a str,
}

impl<'a> Has<'a> {
    fn of(test: &'a TestResult) -> Self {
        Self { outcome: Some(test.outcome), ms: test.ms, message: &test.message, stack: &test.stack }
    }

    /// `passed in 4 ms`, `failed in 12 ms`, `skipped`, `not there`.
    pub fn said(&self) -> String {
        match self.outcome {
            Some(Outcome::Passed) => format!("passed in {}", took(self.ms)),
            Some(Outcome::Failed) => format!("failed in {}", took(self.ms)),
            Some(Outcome::Skipped) => "skipped".into(),
            None => "not there".into(),
        }
    }
}

impl<'a> Listed<'a> {
    pub fn name(&self) -> &'a str {
        match self {
            Self::Flipped(test) => &test.name,
            Self::Only(only) => &only.test.name,
            Self::Timed(test) => &test.name,
        }
    }

    /// What this worktree has of it, and the other.
    pub fn results(&self) -> [Has<'a>; 2] {
        let passed = |ms: f64| Has { outcome: Some(Outcome::Passed), ms, ..Has::default() };
        match self {
            Self::Flipped(test) => [Has::of(&test.here), Has::of(&test.there)],
            Self::Only(only) if only.side == Side::Here => [Has::of(&only.test), Has::default()],
            Self::Only(only) => [Has::default(), Has::of(&only.test)],
            Self::Timed(test) => [passed(test.here_ms), passed(test.there_ms)],
        }
    }

    /// How it differs, in one line.
    pub fn said(&self, run: &Run) -> String {
        let fails = |test: &TestResult| first_line(&test.message).map_or(String::new(), |line| format!(": {line}"));
        match self {
            Self::Flipped(test) => {
                let failed = if test.fails == Side::Here { &test.here } else { &test.there };
                format!("fails in {}{}", run.name(test.fails), fails(failed))
            }
            Self::Only(only) => {
                let how = match only.test.outcome {
                    Outcome::Passed => format!("passes in {}", took(only.test.ms)),
                    Outcome::Failed => format!("fails{}", fails(&only.test)),
                    Outcome::Skipped => "skipped".into(),
                };
                format!("only in {} · {how}", run.name(only.side))
            }
            Self::Timed(test) => {
                let (slow, fast) = (test.here_ms.max(test.there_ms), test.here_ms.min(test.there_ms));
                let slower = run.name(test.slower);
                format!("{:.1}x slower in {slower} · {} against {}", test.times, took(slow), took(fast))
            }
        }
    }
}

fn first_line(message: &str) -> Option<&str> {
    message.lines().map(str::trim).find(|line| !line.is_empty())
}
