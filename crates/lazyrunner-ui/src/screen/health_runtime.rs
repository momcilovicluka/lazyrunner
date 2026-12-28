//! A .NET app's runtime on its Health card (#119): a row for its heap and time in GC, a row for its thread pool and
//! exceptions, and what moves on them. The heap's tide eases to each reading, overshooting by 4% of the change, and
//! drops in one frame when the heap shrinks; a gen 0 collection sparks at the bar's tip, a gen 1 flashes along the
//! bar, a gen 2 sends a shockwave across the whole card. The thread pool is a funnel its work items flow through as
//! beads; starving, they pile up at its spout and the card's border throbs amber to red twice a second; when it
//! recovers a cyan wash crosses the row while the pile drains. A second with exceptions throws a red spark off the
//! sparkline's tip that arcs and fades. A chart draws in from the left when it's shown. With reduced motion nothing
//! moves: the values change in place.

use std::collections::HashMap;
use std::f64::consts::TAU;
use std::time::{Duration, Instant};

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::health::Metric;
use lazyrunner_core::run::runtime::{Counters, Reach, Runtime};

use super::Ui;
use super::icons::{self, Icon};
use super::jobs_motion::{into, mixed, phase, tint};
use super::magi::screens::health_runtime as nerv;
use super::motion::ease;
use super::seg::{Seg, cells, eighths, seg, width};
use super::theme::C;

/// The rows a .NET app's card adds.
pub const ROWS: usize = 2;
/// How long each motion lasts, and the throb's period (2 Hz).
const TIDE: Duration = Duration::from_millis(400);
const SPARK: Duration = Duration::from_millis(150);
const FLASH: Duration = Duration::from_millis(200);
const SHOCKWAVE: Duration = Duration::from_millis(200);
const WASH: Duration = Duration::from_millis(250);
const ARC: Duration = Duration::from_millis(150);
const DRAW_IN: Duration = Duration::from_millis(200);
const THROB: Duration = Duration::from_millis(500);
/// A bead moves a cell this often.
const BEAD_STEP: Duration = Duration::from_millis(120);
/// The tide's overshoot as a share of the change, and the share of the tide spent rising to it.
const OVERSHOOT: f64 = 0.04;
const RISE: f64 = 0.7;
/// The heap bar's scale over the last minute's highest heap.
const HEADROOM: f64 = 1.25;
/// The cells of the heap bar, the funnel (its spout included), the sparkline, the spark's arc, the shockwave's and
/// the wash's bands; the cells between beads.
const HEAP_CELLS: usize = 12;
const FUNNEL_CELLS: usize = 8;
const SPARKLINE_CELLS: usize = 5;
const ARC_CELLS: usize = 2;
const SHOCK_BAND: usize = 3;
const WASH_BAND: usize = 6;
const BEAD_GAP: usize = 3;
const HEAP_LABEL: &str = "heap ▕";
const BEAD: &str = "•";
const TRACK: &str = "·";
const SPOUT: &str = "▸";
const GEN0: &str = "✦";
const LEVELS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
/// The spark's arc, a frame at a time: its cell after the sparkline's tip and its dot.
const ARC_FRAMES: [(usize, &str); 5] = [(0, "⠄"), (0, "⠂"), (0, "⠈"), (1, "⠁"), (1, "⠂")];

/// What was last seen of each app's runtime, by its key, and when a chart was last shown.
#[derive(Debug, Default)]
pub struct Motion {
    apps: HashMap<String, Seen>,
    pub drawn: Option<Instant>,
}

/// An app's runtime as last noted: its last second, its heap's tide, when each generation was last collected and
/// exceptions last thrown, whether it starves and its pile, and the pile left draining when it stopped.
#[derive(Debug, Default)]
struct Seen {
    seq: u64,
    heap: Tide,
    collected: [Option<Instant>; 3],
    thrown: Option<Instant>,
    starving: bool,
    pile: usize,
    drained: Option<(Instant, usize)>,
}

/// The heap bar's level, from one reading to the next since `at`.
#[derive(Clone, Copy, Debug, Default)]
struct Tide {
    from: f64,
    to: f64,
    at: Option<Instant>,
}

impl Tide {
    fn level(self, ui: &Ui) -> f64 {
        into(ui, self.at, TIDE).map_or(self.to, |t| self.from + (self.to - self.from) * overshoot(t))
    }
}

/// How far a tide is at `t`: past the reading by the overshoot, then settling on it.
fn overshoot(t: f64) -> f64 {
    match t {
        t if t < RISE => (1.0 + OVERSHOOT) * ease(t / RISE),
        t => 1.0 + OVERSHOOT * (1.0 - ease((t - RISE) / (1.0 - RISE))),
    }
}

/// Whether app `index`'s thread pool starves against its target.
pub fn starving(controller: &Controller, index: usize) -> bool {
    let app = &controller.apps[index];
    controller.runtime_of(&app.key).is_some_and(|runtime| runtime.starving(Metric::Starvation.target(&app.health)))
}

/// The beads a queue piles up at the spout: one per doubling.
fn pile_of(queue: f64) -> usize {
    ((queue + 1.0).log2().ceil() as usize).clamp(1, FUNNEL_CELLS - 1)
}

/// Each frame the Health tab draws: each app's new second noted - its heap's tide, its collections, its exceptions,
/// and whether its thread pool started or stopped starving.
pub fn note(ui: &mut Ui, controller: &Controller) {
    let mut apps = std::mem::take(&mut ui.health_runtime.apps);
    apps.retain(|key, _| controller.runtime_of(key).is_some());
    for (index, app) in controller.apps.iter().enumerate() {
        let Some(runtime) = controller.runtime_of(&app.key) else { continue };
        let seen = apps.entry(app.key.clone()).or_default();
        if seen.seq == runtime.seq {
            continue;
        }
        seen.seq = runtime.seq;
        let Some(latest) = runtime.latest() else { continue };
        noted(ui, seen, latest, starving(controller, index));
    }
    ui.health_runtime.apps = apps;
}

fn noted(ui: &Ui, seen: &mut Seen, latest: &Counters, starving: bool) {
    let now = ui.now;
    let level = seen.heap.level(ui);
    let shrank = latest.heap_mb < level;
    seen.heap = Tide { from: level, to: latest.heap_mb, at: (!shrank).then_some(now) };
    for (generation, count) in [latest.gen0, latest.gen1, latest.gen2].into_iter().enumerate() {
        if count > 0.0 {
            seen.collected[generation] = Some(now);
        }
    }
    if latest.exceptions > 0.0 {
        seen.thrown = Some(now);
    }
    if seen.starving && !starving {
        seen.drained = Some((now, seen.pile));
    }
    seen.starving = starving;
    seen.pile = if starving { pile_of(latest.queue) } else { 0 };
}

/// Whether anything moves: a tide, a spark, a flash, a shockwave, a wash, an arc, a chart drawing in, beads flowing
/// or piled up.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    let busy = |key: &str, seen: &Seen| {
        let index = controller.apps.iter().position(|app| app.key == key);
        let starving = index.is_some_and(|index| starving(controller, index));
        let flowing = controller.runtime_now(key).is_some_and(|latest| latest.completed > 0.0) || starving;
        let lasting = [(seen.heap.at, TIDE), (seen.thrown, ARC), (seen.drained.map(|(at, _)| at), WASH)]
            .into_iter()
            .chain(seen.collected.iter().zip([SPARK, FLASH, SHOCKWAVE]).map(|(at, length)| (*at, length)))
            .any(|(at, length)| into(ui, at, length).is_some());
        (flowing && super::stack::moving(ui)) || lasting
    };
    into(ui, ui.health_runtime.drawn, DRAW_IN).is_some()
        || ui.health_runtime.apps.iter().any(|(key, seen)| busy(key, seen))
}

/// App `index`'s card's runtime rows: its heap and time in GC, its thread pool and exceptions - or why there are none.
pub fn rows(ui: &Ui, controller: &Controller, index: usize) -> [Vec<Seg>; ROWS] {
    let app = &controller.apps[index];
    let icon = icons::icon(ui.nerd, Icon::Runtime);
    let said =
        |first: String, second: &str| [vec![seg(first, C::DarkGray)], vec![seg(second.to_string(), C::DarkGray)]];
    if !app.is_dotnet() {
        return said("no .NET runtime to read".into(), "");
    }
    let state = &controller.states[index];
    let runtime = controller.runtime_of(&app.key).filter(|_| state.is_up());
    let Some(runtime) = runtime else {
        let when = match () {
            _ if state.is_up() => Reach::Looking.said(),
            _ if state.is_running() => "runtime · read once it's up".into(),
            _ => "runtime · not running".into(),
        };
        return said(format!("{icon} {when}"), "");
    };
    let Some(latest) = runtime.latest() else {
        let reach = runtime.reach.said();
        let (first, second) = reach.split_once(" - ").unwrap_or((&reach, ""));
        return said(format!("{icon} {first}"), second);
    };
    let seen = ui.health_runtime.apps.get(&app.key);
    [heap_row(ui, controller, (index, runtime, latest), seen), pool_row(ui, controller, (index, runtime, latest), seen)]
}

/// `row` with its cell `at` replaced by `part`, one cell wide.
fn put(row: Vec<Seg>, at: usize, part: Seg) -> Vec<Seg> {
    let mut out = cells(&row, 0, at);
    out.push(part);
    out.extend(cells(&row, at + 1, usize::MAX));
    out
}

/// The heap bar at its tide's level against the last minute, flashing after a gen 1 collection, a spark at its tip
/// after a gen 0; the heap in MB and the time in GC.
fn heap_row(
    ui: &Ui,
    controller: &Controller,
    (index, runtime, latest): (usize, &Runtime, &Counters),
    seen: Option<&Seen>,
) -> Vec<Seg> {
    let level = seen.map_or(latest.heap_mb, |seen| seen.heap.level(ui));
    let highest = runtime.samples.iter().map(|second| second.heap_mb).fold(level, f64::max);
    let share = level / (highest * HEADROOM).max(f64::EPSILON);
    let bar = eighths(share, HEAP_CELLS);
    let bar = match seen.and_then(|seen| into(ui, seen.collected[1], FLASH)) {
        Some(t) => mixed(ui, bar, (C::White, C::DarkCyan), t),
        None => seg(bar, C::DarkCyan),
    };
    let gc =
        controller.reading(index, Metric::Gc).map_or(C::Gray, |(value, target)| super::health::tone(value, target));
    let mut row = vec![seg(HEAP_LABEL, C::DarkGray)];
    row.extend(nerv::segments(ui, bar));
    row.extend([
        seg("▏", C::DarkGray),
        seg(format!(" {:>4.0} MB", latest.heap_mb), C::Gray),
        seg("  gc ", C::DarkGray),
        seg(format!("{:.0}%", latest.gc_percent), gc),
    ]);
    let Some(t) = seen.and_then(|seen| into(ui, seen.collected[0], SPARK)) else { return row };
    let tip = ((share * HEAP_CELLS as f64) as usize).min(HEAP_CELLS - 1);
    put(row, HEAP_LABEL.chars().count() + tip, mixed(ui, GEN0.into(), (C::Yellow, C::DarkGray), t))
}

/// The thread pool's funnel, its threads and queue; the exceptions a second and their sparkline with its spark; a
/// cyan wash crossing it all while a starved pool's pile drains.
fn pool_row(
    ui: &Ui,
    controller: &Controller,
    (index, runtime, latest): (usize, &Runtime, &Counters),
    seen: Option<&Seen>,
) -> Vec<Seg> {
    let starving = starving(controller, index);
    let mut row = vec![seg("tp ", C::DarkGray)];
    row.extend(funnel(ui, (latest, starving), seen));
    let pool = if starving { C::Yellow } else { C::Gray };
    row.push(seg(format!(" {:.0}t {:.0}q", latest.threads, latest.queue), pool));
    row.push(seg("  ex ", C::DarkGray));
    let rate = latest.exceptions_per_second();
    let target = Metric::Exceptions.target(&controller.apps[index].health);
    row.push(seg(format!("{rate:.0}/s "), super::health::tone(rate, target)));
    let bars = sparkline(&runtime.series(Counters::exceptions_per_second), target);
    row.push(seg(nerv::sparkline(ui, bars, &LEVELS), C::DarkRed));
    row.extend(arc(ui, seen));
    let Some(t) = seen.and_then(|seen| into(ui, seen.drained.map(|(at, _)| at), WASH)) else { return row };
    let front = ((width(&row) + WASH_BAND) as f64 * ease(t)).round() as usize;
    tint(row, front.saturating_sub(WASH_BAND), front, C::Cyan)
}

/// The funnel: beads flowing to its spout while work items complete; piled up at it while the pool starves, throbbing
/// amber to red; the pile draining while it recovers.
fn funnel(ui: &Ui, (latest, starving): (&Counters, bool), seen: Option<&Seen>) -> Vec<Seg> {
    let track = FUNNEL_CELLS - 1;
    let draining = seen
        .and_then(|seen| seen.drained)
        .and_then(|(at, pile)| into(ui, Some(at), WASH).map(|t| (pile as f64 * (1.0 - t)).ceil() as usize));
    let pile = if starving { pile_of(latest.queue) } else { draining.unwrap_or(0) };
    let flowing = !starving && latest.completed > 0.0;
    let offset =
        if super::stack::moving(ui) { (phase(ui, BEAD_STEP * BEAD_GAP as u32) * BEAD_GAP as f64) as usize } else { 0 };
    let piled = |ui: &Ui| match throb(ui, starving) {
        Some(share) => mixed(ui, BEAD.into(), (C::Yellow, C::Red), share),
        None => seg(BEAD, if starving { C::Red } else { C::Yellow }),
    };
    let mut out: Vec<Seg> = (0..track)
        .map(|cell| match () {
            _ if cell >= track - pile => piled(ui),
            _ if flowing && cell % BEAD_GAP == offset % BEAD_GAP => seg(BEAD, C::Cyan),
            _ => seg(TRACK, C::DarkGray),
        })
        .collect();
    out.push(seg(SPOUT, if starving { C::Yellow } else { C::DarkCyan }));
    out
}

/// How far from amber to red a starving pool's throb is now; none while motion is off or it doesn't starve.
fn throb(ui: &Ui, starving: bool) -> Option<f64> {
    (starving && super::stack::moving(ui)).then(|| (1.0 - (TAU * phase(ui, THROB)).cos()) / 2.0)
}

/// App `index`'s card's border throb: how far from amber to red, while its thread pool starves and motion runs.
pub fn border_throb(ui: &Ui, controller: &Controller, index: usize) -> Option<f64> {
    throb(ui, starving(controller, index))
}

/// The last seconds of `series` as bars against the highest of them or `target`, whichever is higher.
fn sparkline(series: &[f32], target: f64) -> String {
    let recent = &series[series.len().saturating_sub(SPARKLINE_CELLS)..];
    let highest = recent.iter().copied().fold((target as f32).max(f32::EPSILON), f32::max);
    let bars: String =
        recent.iter().map(|&value| LEVELS[((value / highest) * (LEVELS.len() - 1) as f32).round() as usize]).collect();
    format!("{bars:<SPARKLINE_CELLS$}")
}

/// The spark a second with exceptions throws off the sparkline's tip: up and over, fading.
fn arc(ui: &Ui, seen: Option<&Seen>) -> Vec<Seg> {
    let Some(t) = seen.and_then(|seen| into(ui, seen.thrown, ARC)) else {
        return vec![seg(" ".repeat(ARC_CELLS), C::Gray)];
    };
    let (cell, dot) = ARC_FRAMES[((t * ARC_FRAMES.len() as f64) as usize).min(ARC_FRAMES.len() - 1)];
    let spark = mixed(ui, dot.into(), (C::Red, C::DarkGray), t);
    (0..ARC_CELLS).map(|at| if at == cell { spark.clone() } else { seg(" ", C::Gray) }).collect()
}

/// A card's rows with a gen 2 collection's shockwave crossing them, `cells` wide.
pub fn shockwave(ui: &Ui, controller: &Controller, index: usize, rows: Vec<Vec<Seg>>, cells: usize) -> Vec<Vec<Seg>> {
    let seen = ui.health_runtime.apps.get(&controller.apps[index].key);
    let Some(t) = seen.and_then(|seen| into(ui, seen.collected[2], SHOCKWAVE)) else { return rows };
    let front = ((cells + SHOCK_BAND) as f64 * t).round() as usize;
    rows.into_iter().map(|row| tint(row, front.saturating_sub(SHOCK_BAND), front, C::White)).collect()
}

/// A chart's rows drawing in from the left for a moment after it's shown.
pub fn drawn_in(ui: &Ui, rows: Vec<Vec<Seg>>) -> Vec<Vec<Seg>> {
    let Some(t) = into(ui, ui.health_runtime.drawn, DRAW_IN) else { return rows };
    rows.into_iter()
        .map(|row| {
            let cells_of = width(&row);
            let shown = (cells_of as f64 * ease(t)).round() as usize;
            let mut out = cells(&row, 0, shown);
            out.push(seg(" ".repeat(cells_of - shown), C::Gray));
            out
        })
        .collect()
}

/// A column's info line's runtime, `⚙ gc 3% · tp 0q`, and whether it's abnormal - a runtime breach, time in GC or
/// exceptions over their targets, or a starving thread pool - so it goes first, in amber.
pub fn compact(ui: &Ui, controller: &Controller, index: usize) -> Option<(Vec<Seg>, bool)> {
    let key = &controller.apps.get(index)?.key;
    let latest = controller.runtime_now(key)?;
    let over = |metric: Metric| controller.reading(index, metric).is_some_and(|(value, target)| value > target);
    let abnormal = controller.health.of(key).any(|breach| breach.metric.runtime())
        || over(Metric::Gc)
        || over(Metric::Exceptions)
        || starving(controller, index);
    let (label, value) = if abnormal { (C::Yellow, C::Yellow) } else { (C::DarkGray, C::Gray) };
    let icon = icons::icon(ui.nerd, Icon::Runtime);
    let said = vec![
        seg(format!("{icon} gc "), label),
        seg(format!("{:.0}%", latest.gc_percent), value),
        seg(" · tp ", label),
        seg(format!("{:.0}q", latest.queue), value),
    ];
    Some((said, abnormal))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tide_overshoots_by_four_percent_of_the_change_and_settles() {
        assert_eq!(overshoot(0.0), 0.0);
        assert!((overshoot(RISE) - (1.0 + OVERSHOOT)).abs() < 1e-9);
        assert!((overshoot(1.0) - 1.0).abs() < 1e-9);
        let highest = (0..=100).map(|step| overshoot(f64::from(step) / 100.0)).fold(0.0, f64::max);
        assert!((highest - 1.04).abs() < 1e-9, "{highest}");
    }

    #[test]
    fn a_queue_piles_a_bead_per_doubling_within_the_funnel() {
        assert_eq!(pile_of(0.0), 1);
        assert_eq!(pile_of(3.0), 2);
        assert_eq!(pile_of(40.0), 6);
        assert_eq!(pile_of(10_000.0), FUNNEL_CELLS - 1);
    }

    #[test]
    fn a_sparkline_is_its_last_seconds_against_the_highest() {
        assert_eq!(sparkline(&[], 1.0), "     ");
        assert_eq!(sparkline(&[9.0, 0.0, 2.0, 4.0, 8.0, 8.0], 1.0), "▁▃▅██");
        assert_eq!(sparkline(&[0.0, 0.5], 1.0), "▁▅   ", "under its target: against the target");
    }
}
