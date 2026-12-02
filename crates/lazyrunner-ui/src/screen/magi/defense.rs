//! Screen B, the defense screen, over the Tests screen: green braille rings rippling out from the hub and a three-armed
//! star round it with a row for each suite - a spinner while it runs, its name, its bar (a bright sweep running along
//! it while the suite runs), its counts, its state and its time. Round the edge: the screen's name, the time left to
//! the run's end, what runs now and how far the run has got, the failures, the tests' count and the time since the
//! screen was raised. The Tests screen's keys all work on it.

use std::time::Instant;

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::suites::{Outcome, Status, Suite};
use unicode_width::UnicodeWidthStr;

use super::super::suites::{self, Row};
use super::super::{Overlay, Ui};
use super::canvas::{AMBER, BLACK, Canvas, GREEN, GREEN_DIM, ORANGE, ORANGE_DIM, RED, Rgb, WHITE, mix};
use super::labels;
use super::rings::{self, Grid, Ripple};
use super::verdict::{self, Deal, Side};
use super::{cut, letter_spaced};

/// The least room the full screen takes; below it the corners take a line each.
pub const FULL: (usize, usize) = (100, 30);
/// The hub box's size, and the gap between it and the arms.
const HUB_WIDE: i32 = 20;
const HUB_TALL: i32 = 5;
const GAP: i32 = 2;
/// The longest an arm's rows get; a row's name at most and at least, its bar at least, its state's and its time's
/// cells.
const ARM_MOST: i32 = 64;
const NAME_MOST: usize = 24;
const NAME_LEAST: usize = 8;
const BAR_LEAST: usize = 6;
const STATE_WIDE: usize = 7;
const TIME_WIDE: usize = 6;
/// How far out the left arms' rows slant at most, in cells.
const SLANT_MOST: i32 = 8;
/// The corners' rows, and the cells an entry of what runs now takes.
const CORNER_ROWS: i32 = 4;
const NOW_WIDE: i32 = 30;
/// How fast the rings ripple for each thing that's busy, in cells a second.
const SPEED_APP: f64 = 1.5;
const SPEED_TESTS: f64 = 6.0;
const SPEED_BUILD: f64 = 4.0;
/// The spinner's frames and how many a second; the sweep's speed (cells a second) and width.
const SPINNER: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
const SPINNER_STILL: char = '▶';
const SPIN: f64 = 12.0;
const SWEEP: f64 = 24.0;
const SWEEP_WIDE: i32 = 4;
/// The most failures kept for the failures box.
const FAILURES_MOST: usize = 8;
/// The most the countdown shows.
const MOST_SECONDS: f64 = 999.999;
const UNKNOWN_TIME: &str = "---.---";
const NO_TIME: &str = "000.000";
const NO_SUITES: &str = "NO SUITES";
const NOW_RUNNING: &str = "NOW RUNNING";
const NOTHING_RUNNING: &str = "NOTHING RUNNING";
const FAILURES: &str = "FAILURES";
const NO_FAILURES: &str = "NO FAILURES";
const PICKED_TEST: &str = "TEST";
const KEYS: &str =
    " j k PICK · r RUN · R ALL · f FAILED · l TESTS · w WATCH · / FILTER · z FOLD · s STOP · Esc TYPE-A · Alt+3 OFF";

/// A suite's row.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub key: String,
    pub name: String,
    pub passed: usize,
    pub failed: usize,
    pub total: usize,
    /// Tests the run under way has finished.
    pub done: usize,
    pub status: Status,
    pub picked: bool,
    /// How long it has run, or its last run took.
    pub seconds: Option<f64>,
}

impl Line {
    fn running(&self) -> bool {
        self.status == Status::Running
    }
}

/// An arm of the star: its name and its suites.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arm {
    pub name: String,
    pub lines: Vec<Line>,
}

/// How far the run has got: suites and tests done of all, and the failed tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub suites: (usize, usize),
    pub tests: (usize, usize),
    pub failed: usize,
}

/// What screen B draws from.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    /// Right, upper left, lower left.
    pub arms: [Arm; 3],
    pub picked: usize,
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

/// The arm a suite is on.
fn arm_of(controller: &Controller, deal: Deal, suite: &Suite) -> usize {
    let app = suite.app.as_deref().and_then(|key| controller.apps.iter().position(|app| app.key == key));
    match deal {
        Deal::Statements => verdict::suite_arm(suite),
        Deal::Apps if controller.apps.len() <= 3 => app.unwrap_or(controller.apps.len()).min(2),
        Deal::Apps => match app.map(|at| verdict::side(&controller.apps[at])) {
            Some(side) => Side::ALL.iter().position(|each| *each == side).unwrap_or(2),
            None if suite.runner.backend() => 0,
            None => 1,
        },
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

/// Screen B's stage, from the Tests screen's list as it shows it.
pub fn stage(ui: &Ui, controller: &Controller, deal: Deal, now: Instant, raised: Instant) -> Stage {
    let (rows, picked_row) = suites::visible(ui, controller);
    let all = controller.suites.as_deref().unwrap_or_default();
    let mut arms: [Arm; 3] = arm_names(controller, deal).map(|name| Arm { name, lines: Vec::new() });
    let mut picked = 0;
    for row in &rows {
        let Row::Suite(at) = row else { continue };
        let Some(suite) = all.get(*at) else { continue };
        let arm = arm_of(controller, deal, suite);
        let is_picked = picked_row.as_ref() == Some(row);
        if is_picked {
            picked = arm;
        }
        arms[arm].lines.push(line(controller, suite, is_picked, now));
    }
    let mut running: Vec<Line> = all
        .iter()
        .filter(|suite| suite.status == Status::Running)
        .map(|suite| line(controller, suite, false, now))
        .collect();
    running.sort_by(|a, b| b.seconds.unwrap_or(0.0).total_cmp(&a.seconds.unwrap_or(0.0)));
    let (failures, failures_total) = failures(all);
    let active = controller.tests_active();
    let apps = controller.states.iter().filter(|state| state.is_running()).count() as f64;
    let building = controller.building.is_some() || !controller.build_queue.is_empty();
    let speed = apps * SPEED_APP + if active { SPEED_TESTS } else { 0.0 } + if building { SPEED_BUILD } else { 0.0 };
    Stage {
        arms,
        picked,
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
        footer: footer(ui, controller),
    }
}

/// The last line: the filter being typed, the test picked, or the keys.
fn footer(ui: &Ui, controller: &Controller) -> String {
    if ui.tests_typing {
        return format!(" /{}{}", ui.tests_query, ui.cursor());
    }
    let Some(Overlay::Tests { picking: Some(at), .. }) = &ui.overlay else { return KEYS.to_string() };
    let (_, picked) = suites::visible(ui, controller);
    let suite = match picked {
        Some(Row::Suite(index)) => controller.suites.as_deref().and_then(|all| all.get(index)),
        _ => None,
    };
    let Some(test) = suite.and_then(|suite| suites::test_list(suite).get(*at).copied()) else {
        return KEYS.to_string();
    };
    let mark = match test.outcome {
        Outcome::Failed => "✗",
        Outcome::Passed => "✓",
        _ => "·",
    };
    format!(" {PICKED_TEST} · {mark} {} · h BACK", test.name)
}

/// Where a row is: its row on screen and its first and last cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    y: i32,
    left: i32,
    right: i32,
}

/// What a row shows: a suite's line, or how many more are hidden above or below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Line(usize),
    Above(usize),
    Below(usize),
}

/// An arm laid out: its rows (nearest the hub first), the edge glyph each row ends in, where its name goes (cell,
/// row, ending there or starting there), and for an arm without suites where its note goes instead (cell, row,
/// centred there or starting there).
#[derive(Clone, Debug, Default, PartialEq)]
struct Plan {
    places: Vec<Place>,
    edges: Vec<&'static str>,
    label: Option<(i32, i32, bool)>,
    note: Option<(i32, i32, bool)>,
    /// The rows read from the far end in (the upper arm, rising from the hub).
    reversed: bool,
}

/// The arms round the hub at (`cx`, `cy`), `reach` of the way unfolded, in `width` × `rows` with `top` rows kept for
/// the corners above and below: the right arm's rows centred beside the hub, the left arms slanting away above and
/// below it - or, when only one of them has suites, a straight band beside it; an arm without suites only a note.
fn plan(stage: &Stage, (cx, cy): (i32, i32), (width, rows): (i32, i32), top: i32, reach: f64) -> [Plan; 3] {
    let (low, high) = (top, rows - top - 1);
    let hub_right = cx + HUB_WIDE / 2 + GAP + 1;
    let hub_left = cx - HUB_WIDE / 2 - GAP - 2;
    let unfolded = |count: usize| ((count as f64 * reach).ceil() as usize).min(count);
    let long = |room: i32| ((f64::from(room.min(ARM_MOST)) * reach).round() as i32).max(1);
    let lines = |arm: usize| stage.arms[arm].lines.len();
    let band = (high - low - 1).max(1) as usize;
    let mut plans: [Plan; 3] = Default::default();

    if lines(0) > 0 {
        let count = unfolded(lines(0).min(band));
        let first = cy - count as i32 / 2;
        let right = hub_right + long(width - 2 - hub_right) - 1;
        plans[0] = Plan {
            places: (0..count).map(|at| Place { y: first + at as i32, left: hub_right, right }).collect(),
            edges: vec!["│"; count],
            label: Some((right, first - 1, true)),
            ..Plan::default()
        };
    } else {
        plans[0].note = Some((hub_right, cy, false));
    }

    let (upper, lower) = (lines(1) > 0, lines(2) > 0);
    if upper && lower {
        let away = HUB_TALL / 2 + 1;
        let room = (cy - away - low).max(1) as usize;
        for (arm, down) in [(1, false), (2, true)] {
            let count = unfolded(lines(arm).min(room));
            let most = SLANT_MOST.min(count as i32 - 1).max(0);
            let shift = |at: i32| if count > 1 { at * most / (count as i32 - 1) } else { 0 };
            let length = long(hub_left - most - 1);
            let places: Vec<Place> = (0..count as i32)
                .map(|at| {
                    let right = hub_left - shift(at);
                    Place { y: if down { cy + away + at } else { cy - away - at }, left: right - length + 1, right }
                })
                .collect();
            let edges = (0..count as i32)
                .map(|at| {
                    let slants =
                        shift((at + 1).min(count as i32 - 1)) != shift(at) || shift(at) != shift((at - 1).max(0));
                    match (slants, down) {
                        (false, _) => "│",
                        (true, false) => "╲",
                        (true, true) => "╱",
                    }
                })
                .collect();
            let label = places.last().map(|outer| (outer.left, if down { outer.y + 1 } else { outer.y - 1 }, false));
            plans[arm] = Plan { places, edges, label, reversed: !down, ..Plan::default() };
        }
    } else if upper || lower {
        let arm = if upper { 1 } else { 2 };
        let count = unfolded(lines(arm).min(band));
        let first = cy - count as i32 / 2;
        let length = long(hub_left - 1);
        plans[arm] = Plan {
            places: (0..count)
                .map(|at| Place { y: first + at as i32, left: hub_left - length + 1, right: hub_left })
                .collect(),
            edges: vec!["│"; count],
            label: Some((hub_left - length + 1, first - 1, false)),
            ..Plan::default()
        };
    }
    if !upper {
        plans[1].note = Some((cx, cy - HUB_TALL / 2 - 1, true));
    }
    if !lower {
        plans[2].note = Some((cx, cy + HUB_TALL / 2 + 1, true));
    }
    plans
}

/// What an arm's `room` rows show of its `lines`: all of them, or a window round the picked suite (else the first
/// running) with how many more there are above and below.
fn items(lines: &[Line], room: usize) -> Vec<Item> {
    let count = lines.len();
    if count <= room {
        return (0..count).map(Item::Line).collect();
    }
    let focus = lines.iter().position(|line| line.picked).or_else(|| lines.iter().position(Line::running)).unwrap_or(0);
    let inner = room.saturating_sub(2).max(1);
    let start = focus.saturating_sub(inner / 2).min(count - inner);
    let (mut from, mut to) = (start, start + inner);
    if from == 0 {
        to += 1;
    } else if to == count {
        from -= 1;
    }
    let to = to.min(count);
    let mut items = Vec::new();
    if from > 0 {
        items.push(Item::Above(from));
    }
    items.extend((from..to).map(Item::Line));
    if to < count {
        items.push(Item::Below(count - to));
    }
    items.truncate(room);
    items
}

/// The items on each of an arm's places, as the places go out from the hub.
fn placed(plan: &Plan, arm: &Arm) -> Vec<Item> {
    let mut items = items(&arm.lines, plan.places.len());
    if plan.reversed {
        items.reverse();
    }
    items
}

/// Draws screen B, `reach` of the way unfolded out of the hub (1: in place).
pub fn draw(canvas: &mut Canvas, stage: &Stage, reach: f64, still: bool, grid: &mut Grid) {
    let full = canvas.width >= FULL.0 && canvas.height >= FULL.1;
    let (width, rows) = (canvas.width as i32, canvas.height as i32 - 1);
    let (cx, cy) = (width / 2, rows / 2);
    let top = if full { CORNER_ROWS } else { 1 };
    let plans = plan(stage, (cx, cy), (width, rows), top, reach);
    let mut pulses = Vec::new();
    for (arm, plan) in stage.arms.iter().zip(&plans) {
        for (item, place) in placed(plan, arm).iter().zip(&plan.places) {
            let Item::Line(at) = item else { continue };
            for (key, age) in &stage.pulses {
                if *key == arm.lines[*at].key {
                    pulses.push(((f64::from(place.left + place.right) / 2.0, f64::from(place.y)), *age));
                }
            }
        }
    }
    let ripple = Ripple {
        speed: if still { 0.0 } else { stage.speed },
        clock: stage.clock,
        pulses: if still { Vec::new() } else { pulses },
        reach,
    };
    rings::draw(canvas, grid, (f64::from(cx) + 0.5, f64::from(cy) + 0.5), &ripple);
    hub(canvas, stage, (cx, cy));
    for (at, (arm, plan)) in stage.arms.iter().zip(&plans).enumerate() {
        arm_rows(canvas, stage, arm, plan, (at == stage.picked, still));
    }
    if reach >= 1.0 {
        if full {
            corners(canvas, stage, rows, still);
        } else {
            corner_lines(canvas, stage, rows);
        }
    }
    let footer = cut(&stage.footer, canvas.width);
    let color = if stage.footer == KEYS { ORANGE_DIM } else { ORANGE };
    canvas.put(0, rows, &footer, color, None, false);
}

/// Writes `text` centred in `wide` cells from `left`.
fn centred(canvas: &mut Canvas, left: i32, wide: i32, row: i32, text: &str, color: Rgb, bold: bool) {
    let text = cut(text, wide.max(0) as usize);
    let cells = text.width() as i32;
    canvas.put(left + (wide - cells).max(0) / 2, row, &text, color, None, bold);
}

/// The hub's box: the picked arm, `MAGI 01`, `ORIGINAL`.
fn hub(canvas: &mut Canvas, stage: &Stage, (cx, cy): (i32, i32)) {
    let (left, top) = (cx - HUB_WIDE / 2, cy - HUB_TALL / 2);
    let inner = HUB_WIDE - 2;
    let line = "─".repeat(inner as usize);
    canvas.put(left, top, &format!("┌{line}┐"), ORANGE, None, false);
    let name = &stage.arms[stage.picked].name;
    let texts = [
        (name.clone(), AMBER, true),
        (letter_spaced(labels::HUB), ORANGE, true),
        (labels::ORIGINAL.into(), ORANGE, false),
    ];
    for (at, (text, color, bold)) in texts.iter().enumerate() {
        let row = top + 1 + at as i32;
        canvas.put(left, row, &format!("│{}│", " ".repeat(inner as usize)), ORANGE, None, false);
        centred(canvas, left + 1, inner, row, text, *color, *bold);
    }
    canvas.put(left, top + HUB_TALL - 1, &format!("└{line}┘"), ORANGE, None, false);
}

/// The columns an arm's rows take: the name's cells, the bar's, and which of the counts, the state and the time fit
/// (the time goes first, then the counts, then the name shrinks).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Columns {
    name: usize,
    bar: usize,
    counts: Option<usize>,
    state: bool,
    time: bool,
}

fn columns(lines: &[Line], wide: usize) -> Columns {
    let name = lines.iter().map(|line| line.name.width()).max().unwrap_or(0).min(NAME_MOST);
    let counts =
        lines.iter().map(|line| counts(line).iter().map(|(text, _)| text.width()).sum::<usize>()).max().unwrap_or(0);
    let mut columns = Columns { name, bar: 0, counts: Some(counts), state: true, time: true };
    loop {
        let fixed = 2
            + columns.name
            + 1
            + columns.counts.map_or(0, |cells| cells + 1)
            + if columns.state { STATE_WIDE + 1 } else { 0 }
            + if columns.time { TIME_WIDE + 1 } else { 0 };
        if wide >= fixed + BAR_LEAST
            || (!columns.time && columns.counts.is_none() && columns.name <= NAME_LEAST && !columns.state)
        {
            columns.bar = wide.saturating_sub(fixed);
            return columns;
        }
        if columns.time {
            columns.time = false;
        } else if columns.counts.is_some() {
            columns.counts = None;
        } else if columns.name > NAME_LEAST {
            columns.name -= 1;
        } else {
            columns.state = false;
        }
    }
}

/// An arm's rows, their edges, and its name and count at its far end - or, without suites, a note by the hub.
fn arm_rows(canvas: &mut Canvas, stage: &Stage, arm: &Arm, plan: &Plan, (picked, still): (bool, bool)) {
    let edge_color = if picked { AMBER } else { ORANGE };
    if let Some((x, y, centred)) = plan.note {
        let note = cut(&format!("{} · {NO_SUITES}", arm.name), (HUB_WIDE + 2 * GAP) as usize);
        let x = if centred { x - note.width() as i32 / 2 } else { x };
        canvas.put(x, y, &note, ORANGE_DIM, None, false);
        return;
    }
    let Some(first) = plan.places.first() else { return };
    let wide = (first.right - first.left + 1).max(0) as usize;
    let columns = columns(&arm.lines, wide);
    for ((item, place), edge) in placed(plan, arm).iter().zip(&plan.places).zip(&plan.edges) {
        canvas.hush(place.left, place.y, wide, 1);
        canvas.put(place.left - 1, place.y, edge, edge_color, None, false);
        canvas.put(place.right + 1, place.y, edge, edge_color, None, false);
        match item {
            Item::Line(at) => row(canvas, &arm.lines[*at], place, &columns, (stage.clock, still)),
            Item::Above(more) | Item::Below(more) => {
                let arrow = if matches!(item, Item::Above(_)) { "▲" } else { "▼" };
                let text = format!("{arrow} {more} MORE");
                let blank = " ".repeat((place.right - place.left + 1).max(0) as usize);
                canvas.put(place.left, place.y, &blank, ORANGE_DIM, None, false);
                canvas.put(place.left + 2, place.y, &text, ORANGE_DIM, None, false);
            }
        }
    }
    if let Some((x, y, ending)) = plan.label {
        let name = format!("{} · {}", arm.name, summary(arm));
        let cells = name.width() as i32;
        let x = if ending { x - cells + 1 } else { x };
        canvas.put(x, y, &name, edge_color, None, true);
    }
}

/// An arm's count: its suites, how many run and how many failed.
fn summary(arm: &Arm) -> String {
    let running = arm.lines.iter().filter(|line| line.running()).count();
    let failed = arm.lines.iter().filter(|line| matches!(line.status, Status::Failed | Status::Error)).count();
    let count = arm.lines.len();
    let mut parts = vec![format!("{count} SUITE{}", if count == 1 { "" } else { "S" })];
    if running > 0 {
        parts.push(format!("{running} RUNNING"));
    }
    if failed > 0 {
        parts.push(format!("{failed} FAILED"));
    }
    parts.join(" · ")
}

/// A suite's state, and its colour.
fn state(line: &Line) -> (&'static str, Rgb) {
    match line.status {
        Status::Running => ("RUNNING", AMBER),
        Status::Queued => ("QUEUED", ORANGE_DIM),
        Status::Passed => ("PASSED", GREEN),
        Status::Failed => ("FAILED", RED),
        Status::Error => ("ERROR", RED),
        Status::Cancelled => ("STOPPED", ORANGE_DIM),
        Status::Idle => ("IDLE", ORANGE_DIM),
    }
}

/// A row's mark: the spinner while it runs (still: a fixed mark), else what it came to.
fn mark(line: &Line, clock: f64, still: bool) -> char {
    match line.status {
        Status::Running if still => SPINNER_STILL,
        Status::Running => SPINNER[(clock * SPIN) as usize % SPINNER.len()],
        Status::Queued => '◦',
        Status::Passed => '✓',
        Status::Failed | Status::Error => '✗',
        Status::Cancelled => '■',
        Status::Idle => '·',
    }
}

/// A row's counts: done of all while it runs, else passed, failed and all.
fn counts(line: &Line) -> Vec<(String, Rgb)> {
    if matches!(line.status, Status::Running | Status::Queued) {
        return vec![(format!("{}/{}", line.done, line.total), AMBER)];
    }
    let failed = if line.failed > 0 { RED } else { ORANGE_DIM };
    vec![
        (line.passed.to_string(), GREEN),
        ("/".into(), ORANGE_DIM),
        (line.failed.to_string(), failed),
        (format!("/{}", line.total), ORANGE),
    ]
}

/// A row's time: seconds, or minutes and seconds.
fn time(seconds: f64) -> String {
    if seconds < 60.0 {
        format!("{seconds:.1}s")
    } else {
        format!("{}m{:02}s", seconds as u64 / 60, seconds as u64 % 60)
    }
}

/// A suite's row: its mark, its name, its bar, then its counts, its state and its time as they fit.
fn row(canvas: &mut Canvas, line: &Line, place: &Place, columns: &Columns, (clock, still): (f64, bool)) {
    let (state_text, color) = state(line);
    let y = place.y;
    let mut x = place.left;
    let mut glyph = [0u8; 4];
    x += canvas.put(x, y, mark(line, clock, still).encode_utf8(&mut glyph), color, None, true) as i32;
    x += canvas.put(x, y, " ", color, None, false) as i32;
    let name = cut(&line.name, columns.name);
    let name = format!("{name}{}", " ".repeat(columns.name.saturating_sub(name.width())));
    let (fg, bg) = if line.picked { (BLACK, Some(ORANGE)) } else { (color, None) };
    canvas.put(x, y, &name, fg, bg, true);
    x += columns.name as i32 + 1;
    bar(canvas, (x, y), columns.bar, line, (clock, still));
    x += columns.bar as i32 + 1;
    if let Some(cells) = columns.counts {
        let parts = counts(line);
        let used: usize = parts.iter().map(|(text, _)| text.width()).sum();
        let mut at = x + cells.saturating_sub(used) as i32;
        for (text, color) in &parts {
            at += canvas.put(at, y, text, *color, None, false) as i32;
        }
        x += cells as i32 + 1;
    }
    if columns.state {
        canvas.put(x, y, &format!("{state_text:<STATE_WIDE$}"), color, None, true);
        x += STATE_WIDE as i32 + 1;
    }
    if columns.time {
        let text = line.seconds.map(time).unwrap_or_default();
        canvas.put(x, y, &format!("{text:>TIME_WIDE$}"), ORANGE_DIM, None, false);
    }
}

/// A suite's bar `wide` cells from (`x`, `y`): running, what's done so far solid and the rest dashed with a bright
/// sweep running along it; queued, dashed and dim; else its passed and failed tests solid and the rest pale.
fn bar(canvas: &mut Canvas, (x, y): (i32, i32), wide: usize, line: &Line, (clock, still): (f64, bool)) {
    let share = |count: usize| if line.total == 0 { 0 } else { (count * wide).div_ceil(line.total).min(wide) };
    let sweep = |at: i32| {
        let lap = wide as i32 + SWEEP_WIDE * 2;
        let head = (clock * SWEEP) as i32 % lap.max(1) - SWEEP_WIDE;
        !still && (head..head + SWEEP_WIDE).contains(&at)
    };
    let mut glyph = [0u8; 4];
    for at in 0..wide as i32 {
        let (symbol, color) = match line.status {
            Status::Running if (at as usize) < share(line.done) => {
                ('█', if sweep(at) { mix(GREEN, WHITE, 0.5) } else { GREEN })
            }
            Status::Running => ('╌', if sweep(at) { AMBER } else { ORANGE_DIM }),
            Status::Queued => ('╌', ORANGE_DIM),
            _ => {
                let (failed, passed) = (share(line.failed), share(line.passed));
                let passed = passed.min(wide.saturating_sub(failed));
                match at as usize {
                    at if at < passed => ('█', GREEN),
                    at if at < passed + failed => ('█', RED),
                    _ => ('░', GREEN_DIM),
                }
            }
        };
        canvas.put(x + at, y, symbol.encode_utf8(&mut glyph), color, None, false);
    }
}

/// The countdown: the time left, red and counting up past the estimate.
fn countdown(stage: &Stage) -> (String, Rgb) {
    match stage.remaining {
        Some(left) if left < 0.0 => (format!("{:07.3}", (-left).min(MOST_SECONDS)), RED),
        Some(left) => (format!("{:07.3}", left.min(MOST_SECONDS)), ORANGE),
        None if stage.running => (UNKNOWN_TIME.to_string(), ORANGE),
        None => (NO_TIME.to_string(), ORANGE_DIM),
    }
}

/// The time since the screen was raised.
fn clock(seconds: f64) -> String {
    let seconds = seconds as u64;
    format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// A box of two lines from cell (`x`, `y`): `lines` with their colours and boldness. Returns its width.
fn framed(canvas: &mut Canvas, (x, y): (i32, i32), lines: [(&str, Rgb, bool); 2]) -> i32 {
    let inner = lines.iter().map(|(text, ..)| text.width()).max().unwrap_or(0) + 2;
    let line = "─".repeat(inner);
    canvas.put(x, y, &format!("┌{line}┐"), ORANGE, None, false);
    for (at, (text, color, bold)) in lines.iter().enumerate() {
        let row = y + 1 + at as i32;
        canvas.put(x, row, &format!("│{}│", " ".repeat(inner)), ORANGE, None, false);
        canvas.put(x + 2, row, text, *color, None, *bold);
    }
    canvas.put(x, y + 3, &format!("└{line}┘"), ORANGE, None, false);
    inner as i32 + 2
}

/// How far the run has got, in as few words as the room needs.
fn progress_line(progress: &Progress, room: usize) -> String {
    let Progress { suites, tests, failed } = progress;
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
    let color = if stage.now.is_empty() { ORANGE_DIM } else { AMBER };
    centred(canvas, left, wide, 0, heading, color, true);
    centred(canvas, left, wide, 1, &progress_line(&stage.progress, wide as usize), ORANGE, false);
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
        canvas.put(x, y, mark(line, stage.clock, still).encode_utf8(&mut glyph), AMBER, None, true);
        let used = canvas.put(x + 2, y, &name, AMBER, None, true) as i32;
        canvas.put(x + 2 + used, y, &cut(&tail, (cell - 3 - used).max(0) as usize), ORANGE, None, false);
    }
    if more > 0 {
        let at = slots as i32 - 1;
        let (x, y) = (left + (at % per_row) * cell, 2 + at / per_row);
        canvas.put(x, y, &format!("+{} MORE", more + 1), ORANGE_DIM, None, false);
    }
}

/// The failures, bottom centre between `left` and `right`: the latest failed tests, and how many more.
fn failures_box(canvas: &mut Canvas, stage: &Stage, (left, right): (i32, i32), top: i32) {
    let wide = right - left + 1;
    if wide < 16 {
        return;
    }
    let inner = (wide - 2) as usize;
    let color = if stage.failures_total > 0 { RED } else { ORANGE_DIM };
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
            canvas.put(left + 2, row, &cut(&format!("✗ {failure}"), inner - 2), RED, None, false);
        }
    }
    let more = stage.failures_total.saturating_sub(2);
    let more = if more > 0 { format!(" +{more} MORE ") } else { String::new() };
    canvas.put(left, top + 3, &line(&more, '└', '┘'), color, None, false);
}

/// The full screen's edge: the screen's name, the countdown, what runs now, the failures, the tests' count and the
/// time raised - figures in bold, spaced out.
fn corners(canvas: &mut Canvas, stage: &Stage, rows: i32, still: bool) {
    let width = canvas.width as i32;
    let name = format!("{} {}", labels::TYPE_B, labels::TEST_SCREEN);
    let below = format!("{}  {}", labels::ON_MAGI, labels::ORIGINAL);
    let left_wide = framed(canvas, (1, 0), [(&name, ORANGE, true), (&below, ORANGE, false)]);

    let (time, color) = countdown(stage);
    let figures = format!("{}  {}", letter_spaced(&time), labels::SECONDS);
    let right_wide = labels::REMAINING.width().max(figures.width()) as i32 + 4;
    framed(canvas, (width - 1 - right_wide, 0), [(labels::REMAINING, ORANGE, false), (&figures, color, true)]);
    now_running(canvas, stage, (left_wide + 3, width - right_wide - 4), still);

    let bottom = rows - CORNER_ROWS;
    let protect = format!("{}  {}", labels::PROTECT, letter_spaced(&stage.protect.to_string()));
    let below = format!("{}  {}", labels::ON_MAGI, labels::ORIGINAL);
    let left_wide = framed(canvas, (1, bottom), [(&protect, ORANGE, true), (&below, ORANGE, false)]);
    let raised = letter_spaced(&clock(stage.raised));
    let right_wide = labels::RAISED.width().max(raised.width()) as i32 + 4;
    framed(canvas, (width - 1 - right_wide, bottom), [(labels::RAISED, ORANGE, false), (&raised, ORANGE, true)]);
    failures_box(canvas, stage, (left_wide + 3, width - right_wide - 4), bottom);
}

/// The corners on a line each: the name, the progress and the countdown on top; the count, the failures and the
/// time raised under the star.
fn corner_lines(canvas: &mut Canvas, stage: &Stage, rows: i32) {
    let width = canvas.width as i32;
    let left = canvas.put(0, 0, &format!("{} {}", labels::TYPE_B, labels::TEST_SCREEN), ORANGE, None, true) as i32;
    let (time, color) = countdown(stage);
    let right = format!("{time} {}", labels::SECONDS);
    let right_cells = right.width() as i32;
    canvas.put(width - right_cells, 0, &right, color, None, true);
    let room = width - left - right_cells - 4;
    centred(canvas, left + 2, room, 0, &progress_line(&stage.progress, room.max(0) as usize), ORANGE, false);
    let protect = format!("{} {}", labels::PROTECT, stage.protect);
    let left = canvas.put(0, rows - 1, &protect, ORANGE, None, false) as i32;
    let raised = clock(stage.raised);
    canvas.put(width - raised.width() as i32, rows - 1, &raised, ORANGE, None, false);
    if let Some(failure) = stage.failures.first() {
        let room = width - left - raised.width() as i32 - 4;
        centred(canvas, left + 2, room, rows - 1, &format!("✗ {failure}"), RED, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(arm: usize, at: usize, status: Status) -> Line {
        Line {
            key: format!("{arm}.{at}"),
            name: format!("Suite{arm}{at}"),
            passed: 3,
            failed: usize::from(at == 0),
            total: 5,
            done: 2,
            status,
            picked: arm == 1 && at == 0,
            seconds: Some(1.5),
        }
    }

    fn stage(lines: [usize; 3]) -> Stage {
        Stage {
            arms: std::array::from_fn(|arm| Arm {
                name: format!("ARM{arm}"),
                lines: (0..lines[arm]).map(|at| line(arm, at, Status::Failed)).collect(),
            }),
            picked: 1,
            remaining: Some(-2.5),
            running: true,
            raised: 75.0,
            protect: 214,
            progress: Progress { suites: (1, 3), tests: (10, 20), failed: 1 },
            now: Vec::new(),
            failures: vec!["Suite10 · Case".into()],
            failures_total: 1,
            speed: 0.0,
            clock: 0.0,
            pulses: Vec::new(),
            footer: KEYS.into(),
        }
    }

    fn cells(plans: &[Plan; 3]) -> Vec<(i32, i32)> {
        plans
            .iter()
            .flat_map(|plan| &plan.places)
            .flat_map(|place| (place.left - 1..=place.right + 1).map(|x| (x, place.y)))
            .collect()
    }

    #[test]
    fn the_arms_keep_clear_of_the_hub_the_corners_and_each_other() {
        for lines in [[30, 30, 30], [25, 0, 3], [0, 12, 0], [3, 0, 0], [2, 2, 2]] {
            for (width, rows) in [(100, 29), (120, 35), (200, 49)] {
                let stage = stage(lines);
                let plans = plan(&stage, (width / 2, rows / 2), (width, rows), CORNER_ROWS, 1.0);
                let all = cells(&plans);
                let unique: std::collections::HashSet<_> = all.iter().collect();
                assert_eq!(unique.len(), all.len(), "{lines:?} {width}x{rows}: rows overlap");
                let (cx, cy) = (width / 2, rows / 2);
                for (x, y) in &all {
                    assert!(*y >= CORNER_ROWS && *y < rows - CORNER_ROWS, "{lines:?} {width}x{rows}: row {y}");
                    assert!(*x >= 1 && *x < width - 1, "{lines:?} {width}x{rows}: cell {x}");
                    let in_hub = (cx - HUB_WIDE / 2..cx + HUB_WIDE / 2).contains(x)
                        && (cy - HUB_TALL / 2..=cy + HUB_TALL / 2).contains(y);
                    assert!(!in_hub, "{lines:?} {width}x{rows}: {x},{y} under the hub");
                }
            }
        }
    }

    #[test]
    fn rows_hang_off_their_arm_and_an_arm_without_suites_is_only_a_note() {
        let plans = plan(&stage([4, 0, 6]), (60, 17), (120, 35), CORNER_ROWS, 1.0);
        let (right, lower) = (&plans[0], &plans[2]);
        assert!(right.places.iter().all(|place| place.left == right.places[0].left), "the right arm's rows line up");
        let ys: Vec<i32> = lower.places.iter().map(|place| place.y).collect();
        assert!(ys.windows(2).all(|pair| pair[1] == pair[0] + 1), "one band: {ys:?}");
        assert!(ys.contains(&17), "only one left arm: a band beside the hub, not slanting off: {ys:?}");
        assert!(plans[1].places.is_empty() && plans[1].note.is_some(), "the empty arm: a note");
        let (label_x, label_y, _) = right.label.unwrap();
        assert_eq!((label_x, label_y), (right.places[0].right, right.places[0].y - 1), "its name at its end");
    }

    #[test]
    fn both_left_arms_slant_a_little_and_no_further() {
        let plans = plan(&stage([3, 12, 12]), (60, 17), (120, 35), CORNER_ROWS, 1.0);
        for plan in &plans[1..] {
            let rights: Vec<i32> = plan.places.iter().map(|place| place.right).collect();
            let slant = rights.first().unwrap() - rights.last().unwrap();
            assert!(slant > 0 && slant <= SLANT_MOST, "{rights:?}");
        }
    }

    #[test]
    fn a_long_arm_shows_a_window_round_the_picked_suite_with_how_many_more() {
        let mut lines: Vec<Line> = (0..25).map(|at| line(0, at, Status::Passed)).collect();
        lines[12].picked = true;
        let shown = items(&lines, 9);
        assert_eq!(shown.len(), 9);
        assert!(shown.contains(&Item::Line(12)), "{shown:?}");
        assert!(matches!(shown[0], Item::Above(_)) && matches!(shown[8], Item::Below(_)), "{shown:?}");
        let hidden: usize = shown
            .iter()
            .map(|item| match item {
                Item::Above(n) | Item::Below(n) => *n,
                Item::Line(_) => 1,
            })
            .sum();
        assert_eq!(hidden, 25, "every suite is a row or counted in a marker");
        lines[12].picked = false;
        assert_eq!(items(&lines, 9)[0], Item::Line(0), "nothing picked: from the top");
        assert_eq!(items(&lines[..5], 9).len(), 5);
    }

    #[test]
    fn the_columns_give_way_time_first_then_the_counts() {
        let lines = vec![line(0, 0, Status::Passed)];
        let wide = columns(&lines, 60);
        assert!(wide.time && wide.counts.is_some() && wide.state && wide.bar >= BAR_LEAST);
        let narrow = columns(&lines, 30);
        assert!(!narrow.time && narrow.state && narrow.bar >= BAR_LEAST, "{narrow:?}");
        let tight = columns(&lines, 22);
        assert!(!tight.time && tight.counts.is_none(), "{tight:?}");
    }

    #[test]
    fn a_running_suite_spins_and_its_bar_sweeps_a_finished_one_stands_still() {
        let running = line(0, 1, Status::Running);
        assert_ne!(mark(&running, 0.0, false), mark(&running, 0.1, false), "the spinner turns");
        assert_eq!(mark(&running, 0.0, true), SPINNER_STILL, "still: a fixed mark");
        assert_eq!((mark(&line(0, 1, Status::Passed), 0.0, false), state(&running).0), ('✓', "RUNNING"));
        let drawn = |line: &Line, clock: f64, still: bool| {
            let mut canvas = Canvas::new(20, 1);
            bar(&mut canvas, (0, 0), 20, line, (clock, still));
            let area = ratatui::layout::Rect::new(0, 0, 20, 1);
            let mut buf = ratatui::buffer::Buffer::empty(area);
            canvas.flush(&mut buf, area, false);
            buf
        };
        let (early, later) = (drawn(&running, 0.3, false), drawn(&running, 0.6, false));
        assert!(early.content.iter().any(|cell| cell.symbol() == "╌"), "the rest dashed");
        assert_ne!(early, later, "the sweep moves");
        assert_eq!(drawn(&running, 0.3, true), drawn(&running, 0.6, true), "still: no sweep");
        let finished = drawn(&line(0, 1, Status::Passed), 0.3, false);
        assert!(finished.content.iter().all(|cell| cell.symbol() != "╌"), "a finished bar has no dashes");
        assert_eq!(finished, drawn(&line(0, 1, Status::Passed), 0.6, false));
    }

    #[test]
    fn past_the_estimate_the_countdown_turns_red_and_counts_up() {
        assert_eq!(countdown(&stage([1, 1, 1])), ("002.500".into(), RED));
        let waiting = Stage { remaining: Some(12.25), ..stage([1, 1, 1]) };
        assert_eq!(countdown(&waiting), ("012.250".into(), ORANGE));
        let unknown = Stage { remaining: None, ..stage([1, 1, 1]) };
        assert_eq!(countdown(&unknown).0, UNKNOWN_TIME);
        assert_eq!(clock(3725.0), "01:02:05");
        assert_eq!((time(4.25), time(125.0)), ("4.2s".into(), "2m05s".into()));
    }

    #[test]
    fn the_progress_line_drops_words_to_fit() {
        let progress = Progress { suites: (3, 30), tests: (1204, 4020), failed: 12 };
        assert_eq!(progress_line(&progress, 80), "SUITES 3/30 · TESTS 1204/4020 · 12 FAILED");
        assert_eq!(progress_line(&progress, 30), "SUITES 3/30 · TESTS 1204/4020");
        assert_eq!(progress_line(&progress, 5), "");
    }
}
