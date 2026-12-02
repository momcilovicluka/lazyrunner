//! Screen B, the defense screen, over the Tests screen: green braille rings rippling out from the hub, a three-armed
//! star round it with a row for each suite, and the four corners - the time left to the run's end, the time since the
//! screen was raised, the tests' count and the screen's name. The Tests screen's keys all work on it.

use std::time::Instant;

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::suites::{Outcome, Status, Suite};

use super::super::suites::{self, Row};
use super::super::{Overlay, Ui};
use super::canvas::{AMBER, BLACK, Canvas, GREEN, GREEN_DIM, ORANGE, ORANGE_DIM, RED, Rgb};
use super::cut;
use super::font;
use super::labels;
use super::rings::{self, Ripple};
use super::verdict::{self, Deal, Side};

/// The least room the full screen takes; below it the corners take a line each.
pub const FULL: (usize, usize) = (100, 30);
/// The hub box's size, and the gap between it and the arms.
const HUB_WIDE: i32 = 14;
const HUB_TALL: i32 = 5;
const GAP: i32 = 2;
/// The longest an arm's rows get, and the share of a row its suite's name takes at most.
const ARM_MOST: i32 = 44;
const NAME_MOST: usize = 22;
/// Each row of a left arm sits this far further out than the one before it.
const SLANT: i32 = 1;
/// The fewest rows an arm takes, so the star keeps its shape with few suites.
const RIGHT_LEAST: usize = 5;
const SLANTED_LEAST: usize = 7;
/// The corners' rows (the full screen's figures are big).
const CORNER_ROWS: i32 = 5;
/// How fast the rings ripple for each thing that's busy, in cells a second.
const SPEED_APP: f64 = 1.5;
const SPEED_TESTS: f64 = 6.0;
const SPEED_BUILD: f64 = 4.0;
/// The most the countdown shows.
const MOST_SECONDS: f64 = 999.999;
const UNKNOWN_TIME: &str = "---.---";
const NO_TIME: &str = "000.000";
const NO_SUITES: &str = "NO SUITES";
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
    pub status: Status,
    pub picked: bool,
}

/// An arm of the star: its name and its suites.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arm {
    pub name: String,
    pub lines: Vec<Line>,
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
    /// Cell widths a second the rings ripple, and the clock they ripple by.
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

fn line(controller: &Controller, suite: &Suite, picked: bool) -> Line {
    let known = controller.test_history.suite(&suite.key).map_or(0, |history| history.ms.len());
    Line {
        key: suite.key.clone(),
        name: suite.name.clone(),
        passed: suite.passed,
        failed: suite.failed,
        total: suite.total().max(known).max(suite.passed + suite.failed + suite.skipped),
        status: suite.status,
        picked,
    }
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
        arms[arm].lines.push(line(controller, suite, is_picked));
    }
    let running = controller.tests_active();
    let apps = controller.states.iter().filter(|state| state.is_running()).count() as f64;
    let building = controller.building.is_some() || !controller.build_queue.is_empty();
    let speed = apps * SPEED_APP + if running { SPEED_TESTS } else { 0.0 } + if building { SPEED_BUILD } else { 0.0 };
    Stage {
        arms,
        picked,
        remaining: verdict::remaining(&verdict::phases(controller, now)),
        running,
        raised: now.saturating_duration_since(raised).as_secs_f64(),
        protect: all.iter().map(|suite| line(controller, suite, false).total).sum(),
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

/// The rows of each arm round the hub at (`cx`, `cy`), `reach` of the way unfolded, in `width` × `rows` with `top`
/// rows kept for the corners above and below.
fn places(stage: &Stage, (cx, cy): (i32, i32), (width, rows): (i32, i32), top: i32, reach: f64) -> [Vec<Place>; 3] {
    let hub_right = cx + HUB_WIDE / 2 + GAP;
    let hub_left = cx - HUB_WIDE / 2 - GAP;
    let unfolded = |count: usize| ((count as f64 * reach).ceil() as usize).min(count);
    let long = |most: i32| ((f64::from(most.min(ARM_MOST)) * reach).round() as i32).max(1);
    let slots = |arm: usize, least: usize, room: i32| {
        unfolded(stage.arms[arm].lines.len().max(least).min(room.max(1) as usize))
    };

    let right_count = slots(0, RIGHT_LEAST, rows - 2 * top - 2);
    let right_long = long(width - hub_right - 2);
    let first = cy - right_count as i32 / 2;
    let right = (0..right_count)
        .map(|at| Place { y: first + at as i32, left: hub_right, right: hub_right + right_long - 1 })
        .collect();

    let slanted = |arm: usize, down: bool| -> Vec<Place> {
        let away = HUB_TALL / 2 + 1;
        let count = slots(arm, SLANTED_LEAST, cy - away - top);
        let start = hub_left + GAP;
        let length = long(start - SLANT * count.saturating_sub(1) as i32 - 1);
        (0..count as i32)
            .map(|at| {
                let end = start - SLANT * at;
                let y = if down { cy + away + at } else { cy - away - at };
                Place { y, left: end - length + 1, right: end }
            })
            .collect()
    };
    [right, slanted(1, false), slanted(2, true)]
}

/// The window of an arm's lines its rows show: the picked one in it.
fn window(lines: &[Line], room: usize) -> &[Line] {
    if lines.len() <= room {
        return lines;
    }
    let picked = lines.iter().position(|line| line.picked).unwrap_or(0);
    let start = picked.saturating_sub(room - 1).min(lines.len() - room);
    &lines[start..start + room]
}

/// Draws screen B, `reach` of the way unfolded out of the hub (1: in place).
pub fn draw(canvas: &mut Canvas, stage: &Stage, reach: f64, still: bool) {
    let full = canvas.width >= FULL.0 && canvas.height >= FULL.1;
    let (width, rows) = (canvas.width as i32, canvas.height as i32 - 1);
    let (cx, cy) = (width / 2, rows / 2);
    let top = if full { CORNER_ROWS } else { 1 };
    let places = places(stage, (cx, cy), (width, rows), top, reach);
    let mut pulses = Vec::new();
    for (arm, at) in stage.arms.iter().zip(&places) {
        for (line, place) in window(&arm.lines, at.len()).iter().zip(at) {
            for (key, age) in &stage.pulses {
                if *key == line.key {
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
    rings::draw(canvas, (f64::from(cx) + 0.5, f64::from(cy) + 0.5), &ripple);
    hub(canvas, stage, (cx, cy));
    for (at, arm) in stage.arms.iter().enumerate() {
        arm_rows(canvas, arm, &places[at], at, at == stage.picked);
    }
    if reach >= 1.0 {
        if full { corners(canvas, stage, rows) } else { corner_lines(canvas, stage, rows) }
    }
    let footer = cut(&stage.footer, canvas.width);
    let color = if stage.footer == KEYS { ORANGE_DIM } else { ORANGE };
    canvas.put(0, rows, &footer, color, Some(BLACK), false);
}

/// The hub's box: the picked arm, `MAGI 01`, `ORIGINAL`.
fn hub(canvas: &mut Canvas, stage: &Stage, (cx, cy): (i32, i32)) {
    let (left, top) = (cx - HUB_WIDE / 2, cy - HUB_TALL / 2);
    let inner = "─".repeat((HUB_WIDE - 2) as usize);
    canvas.put(left, top, &format!("┌{inner}┐"), ORANGE, Some(BLACK), false);
    let name = &stage.arms[stage.picked].name;
    for (at, text) in [name.as_str(), labels::HUB, labels::ORIGINAL].iter().enumerate() {
        let text = cut(text, (HUB_WIDE - 2) as usize);
        let pad = (HUB_WIDE - 2) as usize - unicode_width::UnicodeWidthStr::width(text.as_str());
        let row = format!("│{}{text}{}│", " ".repeat(pad / 2), " ".repeat(pad - pad / 2));
        canvas.put(left, top + 1 + at as i32, &row, if at == 0 { AMBER } else { ORANGE }, Some(BLACK), at == 0);
    }
    canvas.put(left, top + HUB_TALL - 1, &format!("└{inner}┘"), ORANGE, Some(BLACK), false);
}

/// An arm's rows, its edges and its name at its far end.
fn arm_rows(canvas: &mut Canvas, arm: &Arm, places: &[Place], at: usize, picked: bool) {
    let edge = ["│", "╲", "╱"][at];
    let edge_color = if picked { AMBER } else { ORANGE };
    let lines = window(&arm.lines, places.len());
    for (index, place) in places.iter().enumerate() {
        canvas.put(place.left - 1, place.y, edge, edge_color, Some(BLACK), false);
        canvas.put(place.right + 1, place.y, edge, edge_color, Some(BLACK), false);
        match lines.get(index) {
            Some(line) => row(canvas, line, place),
            None if index == 0 => {
                let text = cut(NO_SUITES, (place.right - place.left + 1).max(0) as usize);
                canvas.put(place.left, place.y, &text, ORANGE_DIM, Some(BLACK), false);
            }
            None => {
                let blank = " ".repeat((place.right - place.left + 1).max(0) as usize);
                canvas.put(place.left, place.y, &blank, BLACK, Some(BLACK), false);
            }
        }
    }
    let Some((outer, side)) = (match at {
        0 => places.first().map(|place| (place, -1)),
        1 => places.last().map(|place| (place, -1)),
        _ => places.last().map(|place| (place, 1)),
    }) else {
        return;
    };
    let hidden = arm.lines.len().saturating_sub(places.len());
    let more = if hidden > 0 { format!(" +{hidden}") } else { String::new() };
    let name = format!("{}{more}", arm.name);
    let cells = unicode_width::UnicodeWidthStr::width(name.as_str()) as i32;
    let x = if at == 0 { outer.right - cells + 1 } else { outer.left };
    canvas.put(x, outer.y + side, &name, edge_color, Some(BLACK), true);
}

/// A suite's row: its name, then a bar of its tests - passed, failed, the rest.
fn row(canvas: &mut Canvas, line: &Line, place: &Place) {
    let wide = (place.right - place.left + 1).max(0) as usize;
    let name_room = (wide * 2 / 5).clamp(1, NAME_MOST);
    let name = cut(&line.name, name_room);
    let pad = name_room.saturating_sub(unicode_width::UnicodeWidthStr::width(name.as_str()));
    let color = match line.status {
        Status::Running | Status::Queued => AMBER,
        _ if line.failed > 0 => RED,
        Status::Error => RED,
        Status::Passed => GREEN,
        _ => ORANGE,
    };
    let (fg, bg) = if line.picked { (BLACK, ORANGE) } else { (color, BLACK) };
    let mut x =
        place.left + canvas.put(place.left, place.y, &format!("{name}{}", " ".repeat(pad)), fg, Some(bg), true) as i32;
    x += canvas.put(x, place.y, " ", fg, Some(bg), false) as i32;
    let bar = wide.saturating_sub(name_room + 1);
    let share = |count: usize| if line.total == 0 { 0 } else { (count * bar).div_ceil(line.total).min(bar) };
    let (passed, failed) = (share(line.passed), share(line.failed));
    let passed = passed.min(bar.saturating_sub(failed));
    let parts: [(usize, &str, Rgb); 3] =
        [(passed, "█", GREEN), (failed, "▓", RED), (bar.saturating_sub(passed + failed), "░", GREEN_DIM)];
    for (count, symbol, color) in parts {
        x += canvas.put(x, place.y, &symbol.repeat(count), color, Some(BLACK), false) as i32;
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

/// Big figures from cell (`x`, `row`), nothing showing between their strokes.
fn big(canvas: &mut Canvas, x: i32, row: i32, text: &str, color: Rgb) {
    canvas.hush(x - 1, row, font::width(text) + 2, font::ROWS);
    font::draw(canvas, x, row * 2, text, color);
}

/// The full screen's corners: the screen's name, the countdown, the tests' count and the time raised, big.
fn corners(canvas: &mut Canvas, stage: &Stage, rows: i32) {
    let width = canvas.width as i32;
    let name = format!("{} {}", labels::TYPE_B, labels::TEST_SCREEN);
    let below = format!("{}  {}", labels::ON_MAGI, labels::ORIGINAL);
    let inner = name.len().max(below.len()) + 2;
    canvas.put(1, 0, &format!("┌{}┐", "─".repeat(inner)), ORANGE, Some(BLACK), false);
    canvas.put(1, 1, &format!("│ {name:<0$} │", inner - 2), ORANGE, Some(BLACK), true);
    canvas.put(1, 2, &format!("│ {below:<0$} │", inner - 2), ORANGE, Some(BLACK), false);
    canvas.put(1, 3, &format!("└{}┘", "─".repeat(inner)), ORANGE, Some(BLACK), false);

    let (time, color) = countdown(stage);
    let seconds_wide = labels::SECONDS.len() as i32 + 1;
    let digits = font::width(&time) as i32;
    canvas.put(width - 1 - labels::REMAINING.len() as i32, 0, labels::REMAINING, ORANGE, Some(BLACK), false);
    let x = width - 2 - digits - seconds_wide;
    big(canvas, x, 1, &time, color);
    canvas.put(x + digits + 1, 3, labels::SECONDS, color, Some(BLACK), false);

    let bottom = rows - CORNER_ROWS + 1;
    canvas.put(1, bottom, labels::PROTECT, ORANGE, Some(BLACK), false);
    big(canvas, 1, bottom + 1, &stage.protect.to_string(), ORANGE);
    let raised = clock(stage.raised);
    canvas.put(width - 1 - labels::RAISED.len() as i32, bottom, labels::RAISED, ORANGE, Some(BLACK), false);
    big(canvas, width - 1 - font::width(&raised) as i32, bottom + 1, &raised, ORANGE);
}

/// The corners on a line each: the name and the countdown on top, the count and the time raised under the star.
fn corner_lines(canvas: &mut Canvas, stage: &Stage, rows: i32) {
    let width = canvas.width as i32;
    canvas.put(0, 0, &format!("{} {}", labels::TYPE_B, labels::TEST_SCREEN), ORANGE, Some(BLACK), true);
    let (time, color) = countdown(stage);
    let right = format!("{time} {}", labels::SECONDS);
    canvas.put(width - right.len() as i32, 0, &right, color, Some(BLACK), true);
    let protect = format!("{} {}", labels::PROTECT, stage.protect);
    canvas.put(0, rows - 1, &protect, ORANGE, Some(BLACK), false);
    let raised = clock(stage.raised);
    canvas.put(width - raised.len() as i32, rows - 1, &raised, ORANGE, Some(BLACK), false);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(lines: [usize; 3]) -> Stage {
        let line = |arm: usize, at: usize| Line {
            key: format!("{arm}.{at}"),
            name: format!("Suite{arm}{at}"),
            passed: 3,
            failed: usize::from(at == 0),
            total: 5,
            status: Status::Failed,
            picked: arm == 1 && at == 0,
        };
        Stage {
            arms: std::array::from_fn(|arm| Arm {
                name: format!("ARM{arm}"),
                lines: (0..lines[arm]).map(|at| line(arm, at)).collect(),
            }),
            picked: 1,
            remaining: Some(-2.5),
            running: true,
            raised: 75.0,
            protect: 214,
            speed: 0.0,
            clock: 0.0,
            pulses: Vec::new(),
            footer: KEYS.into(),
        }
    }

    #[test]
    fn the_arms_keep_clear_of_the_hub_the_corners_and_each_other() {
        for (width, rows) in [(100, 29), (120, 35), (200, 50)] {
            let stage = stage([30, 30, 30]);
            let all = places(&stage, (width / 2, rows / 2), (width, rows), CORNER_ROWS, 1.0);
            let mut cells = std::collections::HashSet::new();
            for place in all.iter().flatten() {
                assert!(place.y >= CORNER_ROWS && place.y < rows - CORNER_ROWS, "{width}x{rows}: {place:?}");
                assert!(place.left >= 1 && place.right < width - 1, "{width}x{rows}: {place:?}");
                for x in place.left - 1..=place.right + 1 {
                    assert!(cells.insert((x, place.y)), "{width}x{rows}: overlap at {x},{}", place.y);
                }
            }
        }
    }

    #[test]
    fn past_the_estimate_the_countdown_turns_red_and_counts_up() {
        assert_eq!(countdown(&stage([1, 1, 1])), ("002.500".into(), RED));
        let waiting = Stage { remaining: Some(12.25), ..stage([1, 1, 1]) };
        assert_eq!(countdown(&waiting), ("012.250".into(), ORANGE));
        let unknown = Stage { remaining: None, ..stage([1, 1, 1]) };
        assert_eq!(countdown(&unknown).0, UNKNOWN_TIME);
        assert_eq!(clock(3725.0), "01:02:05");
    }

    #[test]
    fn a_long_arm_shows_the_window_with_the_picked_suite() {
        let mut lines = stage([0, 12, 0]).arms[1].lines.clone();
        lines.iter_mut().for_each(|line| line.picked = false);
        lines[10].picked = true;
        let shown = window(&lines, 4);
        assert_eq!(shown.len(), 4);
        assert!(shown.iter().any(|line| line.picked));
    }
}
