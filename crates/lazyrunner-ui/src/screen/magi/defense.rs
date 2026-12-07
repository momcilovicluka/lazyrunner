//! Screen B, the defense screen, over the Tests screen: green braille rings rippling out from the hub and the three
//! slanted arms of the Y round it ([`arms`](super::arms)), every suite on one - the filter applied, the folds not -
//! a row each ([`rows`](super::rows)), scrolling inside its frame. Round the edge: the screen's name, the time left
//! to the run's end, what runs now and how far the run has got, the failures, the tests' count and the time since
//! the screen was raised, with the sync ratio under what runs. The hub and the last line name the suite `r` runs. The
//! Tests screen's keys all work on it. In the last seconds of the countdown its box blinks red; past it, it reads
//! ACTIVITY LIMIT and counts the overrun.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::time::Instant;

use lazyrunner_core::profile::{App, AppKind};
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::suites::{Outcome, Runner, Status, Suite};
use unicode_width::UnicodeWidthStr;

use super::super::suites::{self, Row};
use super::super::{Overlay, Ui};
use super::arms::{self, Drawn, Layout};
use super::canvas::{Canvas, Rgb, hue};
use super::labels::{self, Labels};
use super::motion::{self, ease};
use super::rings::{self, Grid, Ripple};
use super::rows::{Arm, Line, time};
use super::scroll::{Arms, Item, Slots, Span, items};
use super::sync;
use super::verdict::{self, Deal, Side};
use super::{cut, letter_spaced};

/// The least room the full screen takes; below it the corners take a line each.
pub const FULL: (usize, usize) = (100, 30);
/// The corners' rows, and the cells an entry of what runs now takes.
const CORNER_ROWS: i32 = 4;
const NOW_WIDE: i32 = 30;
/// How fast the rings ripple for each thing that's busy, in cells a second.
const SPEED_APP: f64 = 1.5;
const SPEED_TESTS: f64 = 6.0;
const SPEED_BUILD: f64 = 4.0;
/// The most failures kept for the failures box.
const FAILURES_MOST: usize = 8;
/// The most the countdown shows.
const MOST_SECONDS: f64 = 999.999;
const UNKNOWN_TIME: &str = "---.---";
const NO_TIME: &str = "000.000";
/// The countdown's last seconds, when its box blinks red, and how often a second it blinks.
const TENSION: f64 = 10.0;
const BLINKS: f64 = 2.0;
const NOW_RUNNING: &str = "NOW RUNNING";
const NOTHING_RUNNING: &str = "NOTHING RUNNING";
const FAILURES: &str = "FAILURES";
const NO_FAILURES: &str = "NO FAILURES";
const PICKED_TEST: &str = "TEST";
/// The last line's keys, round what `r` runs; the least of that name it keeps.
const KEYS_BEFORE: &str = " j k PICK · r RUN";
const KEYS_AFTER: &str = " · R ALL · f FAILED · l TESTS · w WATCH · / FILTER · s STOP · Esc TYPE-A · Alt+3 OFF";
const TARGET_LEAST: usize = 8;
/// The hub's third line: what `r` runs.
const RUNS: &str = "r ▸";

/// How far the run has got: suites and tests done of all, and the failed tests; the tests passed and failed so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub suites: (usize, usize),
    pub tests: (usize, usize),
    pub failed: usize,
    pub judged: (usize, usize),
}

impl Progress {
    /// The share of the tests judged that passed: the sync ratio (none before any).
    pub fn ratio(&self) -> Option<f64> {
        let (passed, failed) = self.judged;
        (passed + failed > 0).then(|| passed as f64 / (passed + failed) as f64)
    }
}

/// How far screen B has come out: the rings and the arms (1: in place), and the share of the corner boxes' text typed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unfold {
    pub rings: f64,
    pub arms: f64,
    pub typed: f64,
}

impl Unfold {
    /// All of it `reach` of the way out, the corners there once it's in place.
    pub fn whole(reach: f64) -> Self {
        Self { rings: reach, arms: reach, typed: if reach >= 1.0 { 1.0 } else { 0.0 } }
    }
}

/// What screen B draws from.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    /// By statement MELCHIOR, BALTHASAR, CASPER; by app the apps; past three by side.
    pub arms: [Arm; 3],
    /// The arm of the row picked, and what `r` runs: the suite's name, or the group's.
    pub picked: usize,
    pub target: Option<String>,
    /// The filter, the deal and which suites are on which arm: the slots change only when this does.
    pub key: u64,
    /// Seconds left to the run's end (below zero past it), whether a run is under way.
    pub remaining: Option<f64>,
    pub running: bool,
    pub raised: f64,
    pub protect: usize,
    pub progress: Progress,
    /// The suites running now, the longest running first.
    pub now: Vec<Line>,
    /// The failed tests as `suite · test`, the latest first (some), and how many there are.
    pub failures: Vec<String>,
    pub failures_total: usize,
    /// Cell widths a second the rings ripple, and the clock they ripple (and spin, and sweep) by.
    pub speed: f64,
    pub clock: f64,
    /// Red pulses: from which suite, how long ago (seconds).
    pub pulses: Vec<(String, f64)>,
    /// The last line: the keys, the filter being typed, or the test picked.
    pub footer: String,
    pub keys: bool,
    /// The decoration, in Japanese or in English.
    pub labels: Labels,
}

/// The arms' names, by statement, by app (three or fewer) or by side.
fn arm_names(controller: &Controller, deal: Deal) -> [String; 3] {
    let statements =
        [format!("{}-1", labels::MELCHIOR), format!("{}-2", labels::BALTHASAR), format!("{}-3", labels::CASPER)];
    match deal {
        Deal::Statements => statements,
        Deal::Apps if controller.apps.len() <= 3 => std::array::from_fn(|at| {
            controller.apps.get(at).map_or_else(|| labels::OFFLINE.to_string(), |app| app.name.to_uppercase())
        }),
        Deal::Apps => Side::ALL.map(|side| side.name().to_string()),
    }
}

/// The arm a suite is on: by statement what it tests; by app its app's - or the app it looks to belong to.
fn arm_of(controller: &Controller, deal: Deal, suite: &Suite) -> usize {
    let app = suite.app.as_deref().and_then(|key| controller.apps.iter().position(|app| app.key == key));
    match deal {
        Deal::Statements => verdict::suite_arm(suite),
        Deal::Apps if controller.apps.len() <= 3 => app.or_else(|| owner(&controller.apps, suite)).unwrap_or(0).min(2),
        Deal::Apps => match app.map(|at| verdict::side(&controller.apps[at])) {
            Some(side) => Side::ALL.iter().position(|each| *each == side).unwrap_or(2),
            None if suite.runner.backend() => 0,
            None => 1,
        },
    }
}

/// The app a suite that names none belongs to: one that lists it among its tests, the one whose project or folder
/// it shares the most of a name or a folder with, else the first on its side.
fn owner(apps: &[App], suite: &Suite) -> Option<usize> {
    let listed = |app: &App| app.tests.iter().any(|test| *test == suite.key || *test == suite.name);
    let shared = (0..apps.len()).map(|at| (shares(&apps[at], &suite.runner), at)).filter(|(score, _)| *score > 0);
    let backend = |app: &App| verdict::side(app) == Side::Backend;
    apps.iter()
        .position(listed)
        .or_else(|| shared.max_by_key(|(score, at)| (*score, std::cmp::Reverse(*at))).map(|(_, at)| at))
        .or_else(|| apps.iter().position(|app| backend(app) == suite.runner.backend()))
}

/// A .NET project's name, split at its dots.
fn dotted(path: &Path) -> Vec<String> {
    let stem = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or_default();
    stem.split('.').filter(|part| !part.is_empty()).map(str::to_lowercase).collect()
}

/// How much a test runner shares with an app: the leading parts of a .NET project's name they have in common, or
/// an npm folder one lies in.
fn shares(app: &App, runner: &Runner) -> usize {
    match (&app.kind, runner) {
        (AppKind::Dotnet { project, .. }, Runner::Dotnet { project: tests }) => {
            dotted(Path::new(project)).iter().zip(dotted(tests)).take_while(|(a, b)| *a == b).count()
        }
        (AppKind::Npm { dir, .. }, Runner::Npm { dir: tests, .. } | Runner::Nx { workspace: tests, .. }) => {
            usize::from(!dir.is_empty() && tests.ends_with(dir))
        }
        _ => 0,
    }
}

/// A suite's tests: as many as it has, its history knows or it counted.
fn total(controller: &Controller, suite: &Suite) -> usize {
    let known = controller.test_history.suite(&suite.key).map_or(0, |history| history.ms.len());
    suite.total().max(known).max(suite.passed + suite.failed + suite.skipped)
}

fn line(controller: &Controller, suite: &Suite, picked: bool, now: Instant) -> Line {
    let seconds = match suite.status {
        Status::Running => suite.started.map(|started| now.saturating_duration_since(started).as_secs_f64()),
        Status::Queued | Status::Idle => None,
        _ => (suite.seconds > 0.0).then_some(suite.seconds),
    };
    Line {
        key: suite.key.clone(),
        name: suite.name.clone(),
        passed: suite.passed,
        failed: suite.failed,
        total: total(controller, suite),
        done: suite.done,
        status: suite.status,
        picked,
        seconds,
    }
}

/// How far the run under way has got - or, between runs, the last one.
fn progress(controller: &Controller, all: &[Suite]) -> Progress {
    let started = verdict::run_started(controller);
    let in_run = |suite: &&Suite| {
        suite.is_active() || started.is_some_and(|at| suite.finished.is_some_and(|finished| finished >= at))
    };
    let mut scope: Vec<&Suite> = all.iter().filter(|suite| !suite.untested).filter(in_run).collect();
    if scope.is_empty() {
        scope = all.iter().filter(|suite| !suite.untested && suite.last_run.is_some()).collect();
    }
    let finished = |suite: &&&Suite| !suite.is_active();
    let ran = |suite: &Suite| if suite.is_active() { suite.done } else { suite.passed + suite.failed + suite.skipped };
    Progress {
        suites: (scope.iter().filter(finished).count(), scope.len()),
        tests: (scope.iter().map(|suite| ran(suite)).sum(), scope.iter().map(|suite| total(controller, suite)).sum()),
        failed: scope.iter().filter(finished).map(|suite| suite.failed).sum(),
        judged: (scope.iter().map(|suite| suite.passed).sum(), scope.iter().map(|suite| suite.failed).sum()),
    }
}

/// The failed tests, the suites that finished last first: some as `suite · test`, and how many.
fn failures(all: &[Suite]) -> (Vec<String>, usize) {
    let mut failed: Vec<&Suite> = all.iter().filter(|suite| !suite.is_active() && suite.failed > 0).collect();
    failed.sort_by_key(|suite| std::cmp::Reverse(suite.finished));
    let mut named = Vec::new();
    for suite in &failed {
        for test in suite.tests.iter().filter(|test| test.outcome == Outcome::Failed) {
            if named.len() == FAILURES_MOST {
                break;
            }
            named.push(format!("{} · {}", suite.name, test.name));
        }
    }
    (named, failed.iter().map(|suite| suite.failed).sum())
}

/// Screen B's stage: every suite the filter admits on its arm - folded or not - the running and queued first while a
/// run is under way.
pub fn stage(ui: &Ui, controller: &Controller, deal: Deal, now: Instant, raised: Instant) -> Stage {
    let (rows, picked_row) = suites::visible(ui, controller);
    let all = controller.suites.as_deref().unwrap_or_default();
    let mut arms: [Arm; 3] = arm_names(controller, deal).map(|name| Arm { name, lines: Vec::new() });
    let mut hasher = DefaultHasher::new();
    (format!("{deal:?} {:?}", ui.tests_only), &ui.tests_query).hash(&mut hasher);
    let mut picked = 0;
    for row in &rows {
        let Row::Suite(at) = row else { continue };
        let Some(suite) = all.get(*at) else { continue };
        let arm = arm_of(controller, deal, suite);
        (arm, &suite.key).hash(&mut hasher);
        let is_picked = picked_row.as_ref() == Some(row);
        if is_picked {
            picked = arm;
        }
        arms[arm].lines.push(line(controller, suite, is_picked, now));
    }
    let active = controller.tests_active();
    if active {
        for arm in &mut arms {
            arm.lines.sort_by_key(Line::rank);
        }
    }
    let mut running: Vec<Line> = all
        .iter()
        .filter(|suite| suite.status == Status::Running)
        .map(|suite| line(controller, suite, false, now))
        .collect();
    running.sort_by(|a, b| b.seconds.unwrap_or(0.0).total_cmp(&a.seconds.unwrap_or(0.0)));
    let (failures, failures_total) = failures(all);
    let apps = controller.states.iter().filter(|state| state.is_running()).count() as f64;
    let building = controller.building.is_some() || !controller.build_queue.is_empty();
    let speed = apps * SPEED_APP + if active { SPEED_TESTS } else { 0.0 } + if building { SPEED_BUILD } else { 0.0 };
    let target = picked_row.as_ref().map(|row| suites::title(controller, row)).filter(|title| !title.is_empty());
    let (footer, keys) = footer(ui, controller, target.as_deref());
    Stage {
        arms,
        picked,
        target,
        key: hasher.finish(),
        remaining: verdict::remaining(&verdict::phases(controller, now)),
        running: active,
        raised: now.saturating_duration_since(raised).as_secs_f64(),
        protect: all.iter().map(|suite| total(controller, suite)).sum(),
        progress: progress(controller, all),
        now: running,
        failures,
        failures_total,
        speed,
        clock: now.saturating_duration_since(ui.started).as_secs_f64(),
        pulses: Vec::new(),
        footer,
        keys,
        labels: ui.magi.labels.unwrap_or_default(),
    }
}

/// The last line: the filter being typed, the test picked, or the keys with what `r` runs (and whether it's those).
fn footer(ui: &Ui, controller: &Controller, target: Option<&str>) -> (String, bool) {
    if ui.tests_typing {
        return (format!(" /{}{}", ui.tests_query, ui.cursor()), false);
    }
    let keys = || {
        let room = ui.magi.size.0.saturating_sub(KEYS_BEFORE.width() + KEYS_AFTER.width() + 1);
        let target = target.map(|target| format!(" {}", cut(target, room.max(TARGET_LEAST)))).unwrap_or_default();
        (format!("{KEYS_BEFORE}{target}{KEYS_AFTER}"), true)
    };
    let Some(Overlay::Tests { picking: Some(at), .. }) = &ui.overlay else { return keys() };
    let (_, picked) = suites::visible(ui, controller);
    let suite = match picked {
        Some(Row::Suite(index)) => controller.suites.as_deref().and_then(|all| all.get(index)),
        _ => None,
    };
    let Some(test) = suite.and_then(|suite| suites::test_list(suite).get(*at).copied()) else { return keys() };
    let mark = match test.outcome {
        Outcome::Failed => "✗",
        Outcome::Passed => "✓",
        _ => "·",
    };
    (format!(" {PICKED_TEST} · {mark} {} · h BACK", test.name), false)
}

/// The rows the arms take in a `width` × `height` screen: whether it's the full one, the last row before the
/// footer, and the band between the corners.
fn band(width: usize, height: usize) -> (bool, i32, (i32, i32)) {
    let full = width >= FULL.0 && height >= FULL.1;
    let rows = height as i32 - 1;
    let top = if full { CORNER_ROWS } else { 1 };
    (full, rows, (top, rows - top - 1))
}

/// The Y as it stands in a `width` × `height` screen for `slots`, `reach` of the way unfolded.
pub fn layout(width: usize, height: usize, slots: Slots, stage: &Stage, reach: f64) -> Layout {
    let (_, rows, band) = band(width, height);
    let counts = stage.arms.each_ref().map(|arm| arm.lines.len());
    arms::layout(width as i32, rows, band, (slots, counts), reach)
}

/// The room each side of the hub in a `width` × `height` screen.
pub fn sides(width: usize, height: usize) -> (i32, i32) {
    let (_, rows, _) = band(width, height);
    arms::sides(width as i32, rows)
}

/// The slots drawn now, and how far unfolded: while the arms swap, the old ones folding into the hub, then the new
/// ones unfolding.
fn slots_now(state: &Arms, now: Instant, still: bool) -> (Slots, f64) {
    let Some((at, old)) = state.reslot else { return (state.slots, 1.0) };
    let t = motion::progress(Some(at), motion::RESLOT, now, still);
    match t {
        _ if t >= 1.0 => (state.slots, 1.0),
        _ if t < 0.5 => (old, ease(1.0 - t * 2.0)),
        _ => (state.slots, ease(t * 2.0 - 1.0)),
    }
}

/// Draws screen B as far as `unfold` has come out of the hub, and gives where the arms went.
pub fn draw(
    canvas: &mut Canvas,
    stage: &Stage,
    state: &Arms,
    (unfold, still, now): (Unfold, bool, Instant),
    grid: &mut Grid,
) -> Vec<Span> {
    let (full, rows, _) = band(canvas.width, canvas.height);
    let (slots, fold) = slots_now(state, now, still);
    let reach = unfold.arms * fold;
    let layout = layout(canvas.width, canvas.height, slots, stage, reach);
    let hub = layout.hub;
    let mut pulses = Vec::new();
    for ((arm, frame), scroll) in stage.arms.iter().zip(&layout.frames).zip(&state.scroll) {
        for (item, place) in items(arm.lines.len(), frame.rows.len(), scroll.shown).iter().zip(&frame.rows) {
            let Item::Line(at) = item else { continue };
            for (_, age) in stage.pulses.iter().filter(|(key, _)| *key == arm.lines[*at].key) {
                pulses.push(((f64::from(place.left + place.right) / 2.0, f64::from(place.y)), *age));
            }
        }
    }
    let ripple = Ripple {
        speed: stage.speed,
        clock: stage.clock,
        pulses: if still { Vec::new() } else { pulses },
        reach: unfold.rings * fold,
        still,
    };
    let middle = (f64::from(hub.left + hub.right) / 2.0 + 0.5, f64::from(hub.middle()) + 0.5);
    rings::draw(canvas, grid, middle, &ripple);
    hub_box(canvas, stage, &layout);
    let mut spans = Vec::new();
    for (at, ((arm, frame), scroll)) in stage.arms.iter().zip(&layout.frames).zip(&state.scroll).enumerate() {
        let open = reach >= 1.0;
        let drawn = Drawn { arm, offset: scroll.shown, picked: at == stage.picked, clock: stage.clock, still, open };
        spans.extend(arms::draw(canvas, frame, &drawn, at));
    }
    if reach >= 1.0 && unfold.typed > 0.0 {
        if full {
            corners(canvas, stage, rows, (still, unfold.typed));
        } else {
            corner_lines(canvas, stage, rows, unfold.typed);
        }
    }
    let footer = cut(&stage.footer, canvas.width);
    canvas.put(0, rows, &footer, if stage.keys { hue::accent_dim() } else { hue::accent() }, None, false);
    spans
}

/// Writes `text` centred in `wide` cells from `left`.
fn centred(canvas: &mut Canvas, left: i32, wide: i32, row: i32, text: &str, color: Rgb, bold: bool) {
    let text = cut(text, wide.max(0) as usize);
    let cells = text.width() as i32;
    canvas.put(left + (wide - cells).max(0) / 2, row, &text, color, None, bold);
}

/// The hub's box: the picked arm, `MAGI 01`, and what `r` runs.
fn hub_box(canvas: &mut Canvas, stage: &Stage, layout: &Layout) {
    let hub = layout.hub;
    let inner = hub.right - hub.left - 1;
    let line = "─".repeat(inner as usize);
    canvas.put(hub.left, hub.top, &format!("┌{line}┐"), hue::accent(), None, false);
    let name = &stage.arms[stage.picked].name;
    let runs = stage.target.as_ref().map_or_else(|| labels::ORIGINAL.to_string(), |target| format!("{RUNS} {target}"));
    let texts = [
        (name.clone(), hue::busy(), true),
        (letter_spaced(labels::HUB), hue::accent(), true),
        (runs, hue::accent(), false),
    ];
    for (at, (text, color, bold)) in texts.iter().enumerate() {
        let row = hub.top + 1 + at as i32;
        canvas.put(hub.left, row, &format!("│{}│", " ".repeat(inner as usize)), hue::accent(), None, false);
        centred(canvas, hub.left + 1, inner, row, text, *color, *bold);
    }
    canvas.put(hub.left, hub.bottom, &format!("└{line}┘"), hue::accent(), None, false);
}

/// The countdown: the time left, red and counting up past the estimate.
fn countdown(stage: &Stage) -> (String, Rgb) {
    match stage.remaining {
        Some(left) if left < 0.0 => (format!("{:07.3}", (-left).min(MOST_SECONDS)), hue::bad()),
        Some(left) => (format!("{:07.3}", left.min(MOST_SECONDS)), hue::accent()),
        None if stage.running => (UNKNOWN_TIME.to_string(), hue::accent()),
        None => (NO_TIME.to_string(), hue::accent_dim()),
    }
}

/// The countdown box's heading and its frame's and figures' colour: red, blinking twice a second, in its last ten
/// seconds (red without blinking with reduced motion); past zero ACTIVITY LIMIT in red.
fn tension(stage: &Stage, still: bool) -> (&'static str, Option<Rgb>) {
    match stage.remaining {
        Some(left) if left < 0.0 => (activity_limit(stage.labels), Some(hue::bad())),
        Some(left) if left <= TENSION && (still || ((stage.clock * BLINKS * 2.0) as u64).is_multiple_of(2)) => {
            (labels::REMAINING, Some(hue::bad()))
        }
        _ => (labels::REMAINING, None),
    }
}

/// The countdown's heading past zero.
fn activity_limit(labels: Labels) -> &'static str {
    if labels.english { labels::ACTIVITY_LIMIT } else { labels::ACTIVITY_LIMIT_JAPANESE }
}

/// The first `share` of `text`'s characters: the corner boxes typing in.
fn typed(text: &str, share: f64) -> String {
    let count = text.chars().count();
    text.chars().take((count as f64 * share).ceil() as usize).collect()
}

/// The time since the screen was raised.
fn clock(seconds: f64) -> String {
    let seconds = seconds as u64;
    format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// A box of two lines from cell (`x`, `y`) in `border`: `lines` with their colours and boldness, the first `share` of
/// each typed. Returns its width.
fn framed(canvas: &mut Canvas, (x, y): (i32, i32), lines: [(&str, Rgb, bool); 2], (border, share): (Rgb, f64)) -> i32 {
    let inner = lines.iter().map(|(text, ..)| text.width()).max().unwrap_or(0) + 2;
    let line = "─".repeat(inner);
    canvas.put(x, y, &format!("┌{line}┐"), border, None, false);
    for (at, (text, color, bold)) in lines.iter().enumerate() {
        let row = y + 1 + at as i32;
        canvas.put(x, row, &format!("│{}│", " ".repeat(inner)), border, None, false);
        canvas.put(x + 2, row, &typed(text, share), *color, None, *bold);
    }
    canvas.put(x, y + 3, &format!("└{line}┘"), border, None, false);
    inner as i32 + 2
}

/// How far the run has got, in as few words as the room needs.
fn progress_line(progress: &Progress, room: usize) -> String {
    let Progress { suites, tests, failed, .. } = progress;
    let parts = [
        format!("SUITES {}/{}", suites.0, suites.1),
        format!("TESTS {}/{}", tests.0, tests.1),
        format!("{failed} FAILED"),
    ];
    (1..=parts.len())
        .rev()
        .map(|count| parts[..count].join(" · "))
        .find(|line| line.width() <= room)
        .unwrap_or_default()
}

/// What runs now, top centre between `left` and `right`: the run's progress, then the suites running with their
/// spinners, as many as fit.
fn now_running(canvas: &mut Canvas, stage: &Stage, (left, right): (i32, i32), still: bool) {
    let wide = right - left + 1;
    if wide < 12 {
        return;
    }
    let heading = if stage.now.is_empty() { NOTHING_RUNNING } else { NOW_RUNNING };
    let color = if stage.now.is_empty() { hue::accent_dim() } else { hue::busy() };
    centred(canvas, left, wide, 0, heading, color, true);
    centred(canvas, left, wide, 1, &progress_line(&stage.progress, wide as usize), hue::accent(), false);
    let per_row = (wide / NOW_WIDE).max(1);
    let cell = wide / per_row;
    let slots = (per_row * 2) as usize;
    let more = stage.now.len().saturating_sub(slots);
    let shown = if more > 0 { slots - 1 } else { slots };
    for (at, line) in stage.now.iter().take(shown).enumerate() {
        let (x, y) = (left + (at as i32 % per_row) * cell, 2 + at as i32 / per_row);
        let seconds = line.seconds.map(time).unwrap_or_default();
        let tail = format!(" {}/{} {seconds}", line.done, line.total);
        let room = (cell - 3).max(1) as usize;
        let name = cut(&line.name, room.saturating_sub(tail.width()).max(4));
        let mut glyph = [0u8; 4];
        canvas.put(x, y, super::rows::mark(line, stage.clock, still).encode_utf8(&mut glyph), hue::busy(), None, true);
        let used = canvas.put(x + 2, y, &name, hue::busy(), None, true) as i32;
        canvas.put(x + 2 + used, y, &cut(&tail, (cell - 3 - used).max(0) as usize), hue::accent(), None, false);
    }
    if more > 0 {
        let at = slots as i32 - 1;
        let (x, y) = (left + (at % per_row) * cell, 2 + at / per_row);
        canvas.put(x, y, &format!("+{} MORE", more + 1), hue::accent_dim(), None, false);
    }
}

/// The failures, bottom centre between `left` and `right`: the latest failed tests, and how many more.
fn failures_box(canvas: &mut Canvas, stage: &Stage, (left, right): (i32, i32), top: i32) {
    let wide = right - left + 1;
    if wide < 16 {
        return;
    }
    let inner = (wide - 2) as usize;
    let color = if stage.failures_total > 0 { hue::bad() } else { hue::accent_dim() };
    let title = if stage.failures_total > 0 {
        format!(" {FAILURES} {} ", stage.failures_total)
    } else {
        format!(" {NO_FAILURES} ")
    };
    let line = |label: &str, open: char, close: char| {
        let label = cut(label, inner.saturating_sub(2));
        format!("{open}─{label}{}{close}", "─".repeat(inner.saturating_sub(1 + label.width())))
    };
    canvas.put(left, top, &line(&title, '┌', '┐'), color, None, true);
    for at in 0..2 {
        let row = top + 1 + at;
        canvas.put(left, row, &format!("│{}│", " ".repeat(inner)), color, None, false);
        if let Some(failure) = stage.failures.get(at as usize) {
            canvas.put(left + 2, row, &cut(&format!("✗ {failure}"), inner - 2), hue::bad(), None, false);
        }
    }
    let more = stage.failures_total.saturating_sub(2);
    let more = if more > 0 { format!(" +{more} MORE ") } else { String::new() };
    canvas.put(left, top + 3, &line(&more, '└', '┘'), color, None, false);
}

/// The full screen's edge: the screen's name, the countdown, what runs now with the sync ratio under it, the failures,
/// the tests' count and the time raised - figures in bold, spaced out; the boxes' text `share` typed in.
fn corners(canvas: &mut Canvas, stage: &Stage, rows: i32, (still, share): (bool, f64)) {
    let width = canvas.width as i32;
    let name = format!("{} {}", labels::TYPE_B, labels::TEST_SCREEN);
    let below = format!("{}  {}", labels::ON_MAGI, labels::ORIGINAL);
    let left_wide =
        framed(canvas, (1, 0), [(&name, hue::accent(), true), (&below, hue::accent(), false)], (hue::accent(), share));

    let (time, color) = countdown(stage);
    let (heading, tense) = tension(stage, still);
    let heading = format!("{heading}{}", " ".repeat(labels::REMAINING.width().saturating_sub(heading.width())));
    let heading = heading.as_str();
    let figures = format!("{}  {}", letter_spaced(&time), labels::SECONDS);
    let right_wide = heading.width().max(figures.width()) as i32 + 4;
    let (frame, heading_color, color) = tense.map_or((hue::accent(), hue::accent(), color), |red| (red, red, red));
    let lines = [(heading, heading_color, tense.is_some()), (figures.as_str(), color, true)];
    framed(canvas, (width - 1 - right_wide, 0), lines, (frame, share));

    let bottom = rows - CORNER_ROWS;
    let protect = format!("{}  {}", labels::PROTECT, letter_spaced(&stage.protect.to_string()));
    let below = format!("{}  {}", labels::ON_MAGI, labels::ORIGINAL);
    let low_left = framed(
        canvas,
        (1, bottom),
        [(&protect, hue::accent(), true), (&below, hue::accent(), false)],
        (hue::accent(), share),
    );
    let raised = letter_spaced(&clock(stage.raised));
    let low_right = labels::RAISED.width().max(raised.width()) as i32 + 4;
    let lines = [(labels::RAISED, hue::accent(), false), (raised.as_str(), hue::accent(), true)];
    framed(canvas, (width - 1 - low_right, bottom), lines, (hue::accent(), share));
    if share < 1.0 {
        return;
    }
    now_running(canvas, stage, (left_wide + 3, width - right_wide - 4), still);
    failures_box(canvas, stage, (low_left + 3, width - low_right - 4), bottom);
    sync_line(canvas, stage, (left_wide + 3, width - right_wide - 4), still);
}

/// The sync ratio under what runs, centred between `left` and `right` - or, with no room there, under the countdown.
fn sync_line(canvas: &mut Canvas, stage: &Stage, (left, right): (i32, i32), still: bool) {
    let ratio = stage.progress.ratio();
    let wide = sync::wide(ratio) as i32;
    let rows = CORNER_ROWS..CORNER_ROWS + sync::WAVE.1 as i32;
    let free = |x: i32| {
        x >= 0 && x + wide <= canvas.width as i32 && rows.clone().all(|y| (x..x + wide).all(|x| !canvas.taken(x, y)))
    };
    let centred = (right - left + 1 >= wide).then_some(left + (right - left + 1 - wide) / 2);
    let corner = canvas.width as i32 - 2 - wide;
    if let Some(x) = centred.into_iter().chain([corner]).find(|x| free(*x)) {
        sync::draw(canvas, (x, CORNER_ROWS), ratio, stage.clock, still);
    }
}

/// The corners on a line each: the name, the progress and the countdown on top - ACTIVITY LIMIT past it - with the
/// sync ratio under the countdown where that's free; the count, the failures and the time raised under the star.
fn corner_lines(canvas: &mut Canvas, stage: &Stage, rows: i32, share: f64) {
    let width = canvas.width as i32;
    let name = typed(&format!("{} {}", labels::TYPE_B, labels::TEST_SCREEN), share);
    let left = canvas.put(0, 0, &name, hue::accent(), None, true) as i32;
    let (time, color) = countdown(stage);
    let overrun = stage.remaining.is_some_and(|left| left < 0.0);
    let limit = if overrun { format!("{} ", activity_limit(stage.labels)) } else { String::new() };
    let right = typed(&format!("{limit}{time} {}", labels::SECONDS), share);
    let right_cells = right.width() as i32;
    canvas.put(width - right_cells, 0, &right, color, None, true);
    let room = width - left - right_cells - 4;
    centred(canvas, left + 2, room, 0, &progress_line(&stage.progress, room.max(0) as usize), hue::accent(), false);
    let protect = format!("{} {}", labels::PROTECT, stage.protect);
    let left = canvas.put(0, rows - 1, &protect, hue::accent(), None, false) as i32;
    let raised = clock(stage.raised);
    canvas.put(width - raised.width() as i32, rows - 1, &raised, hue::accent(), None, false);
    if let Some(failure) = stage.failures.first() {
        let room = width - left - raised.width() as i32 - 4;
        centred(canvas, left + 2, room, rows - 1, &format!("✗ {failure}"), hue::bad(), false);
    }
    let ratio = stage.progress.ratio();
    let words = sync::words(ratio);
    let x = width - words.width() as i32;
    if share >= 1.0 && (x..width).all(|x| !canvas.taken(x, 1)) {
        canvas.put(x, 1, &words, sync::color(ratio), None, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage() -> Stage {
        Stage {
            arms: Default::default(),
            picked: 1,
            target: None,
            key: 0,
            remaining: Some(-2.5),
            running: true,
            raised: 75.0,
            protect: 214,
            progress: Progress { suites: (1, 3), tests: (10, 20), failed: 1, judged: (9, 1) },
            now: Vec::new(),
            failures: vec!["Suite10 · Case".into()],
            failures_total: 1,
            speed: 0.0,
            clock: 0.0,
            pulses: Vec::new(),
            footer: String::new(),
            keys: true,
            labels: Labels::default(),
        }
    }

    #[test]
    fn past_the_estimate_the_countdown_turns_red_and_counts_up() {
        assert_eq!(countdown(&stage()), ("002.500".into(), hue::bad()));
        let waiting = Stage { remaining: Some(12.25), ..stage() };
        assert_eq!(countdown(&waiting), ("012.250".into(), hue::accent()));
        let unknown = Stage { remaining: None, ..stage() };
        assert_eq!(countdown(&unknown).0, UNKNOWN_TIME);
        assert_eq!(clock(3725.0), "01:02:05");
    }

    #[test]
    fn the_progress_line_drops_words_to_fit() {
        let progress = Progress { suites: (3, 30), tests: (1204, 4020), failed: 12, judged: (1192, 12) };
        assert_eq!(progress_line(&progress, 80), "SUITES 3/30 · TESTS 1204/4020 · 12 FAILED");
        assert_eq!(progress_line(&progress, 30), "SUITES 3/30 · TESTS 1204/4020");
        assert_eq!(progress_line(&progress, 5), "");
    }

    #[test]
    fn the_last_ten_seconds_blink_red_and_past_zero_it_reads_activity_limit() {
        let blinking = |clock: f64| tension(&Stage { remaining: Some(4.0), clock, ..stage() }, false).1;
        assert_eq!((blinking(0.0), blinking(0.3)), (Some(hue::bad()), None), "red, then not, twice a second");
        assert_eq!(
            tension(&Stage { remaining: Some(4.0), clock: 0.3, ..stage() }, true).1,
            Some(hue::bad()),
            "still: red"
        );
        assert_eq!(tension(&Stage { remaining: Some(40.0), ..stage() }, false), (labels::REMAINING, None));
        assert_eq!(tension(&stage(), false), (labels::ACTIVITY_LIMIT_JAPANESE, Some(hue::bad())));
        let english = Stage { labels: Labels { english: true }, ..stage() };
        assert_eq!(tension(&english, false).0, labels::ACTIVITY_LIMIT);
        assert_eq!(typed("ABCD", 0.5), "AB");
    }

    #[test]
    fn the_sync_ratio_is_the_share_of_the_judged_tests_that_passed() {
        assert_eq!(stage().progress.ratio(), Some(0.9));
        assert_eq!(Progress::default().ratio(), None);
    }

    #[test]
    fn while_the_arms_swap_the_old_fold_in_then_the_new_unfold() {
        let now = Instant::now();
        let old = Slots::default();
        let new = Slots { main: 1, upper: 2, lower: 0, mirrored: false };
        let mut state = Arms::default();
        (state.slots, state.reslot) = (new, Some((now, old)));
        let at = |ms: u64| slots_now(&state, now + std::time::Duration::from_millis(ms), false);
        assert_eq!(at(0), (old, 1.0));
        assert!(at(150).0 == old && at(150).1 < 1.0, "folding in");
        assert!(at(300).0 == new && at(300).1 < 1.0, "unfolding");
        assert_eq!(at(500), (new, 1.0));
        assert_eq!(slots_now(&state, now, true), (new, 1.0), "reduced motion: at once");
    }
}
