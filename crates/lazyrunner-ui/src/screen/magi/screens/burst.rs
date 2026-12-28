//! A burst (`b` in `H`) in NERV mode, as 出力試験 · OUTPUT TEST: its figures in tiles, the requests in flight as shots
//! between two `║` walls, the answers' times as `┃` columns with p50, p95 and p99 as limit lines at their real place
//! on the scale ([`super::burst_chart`]), and once it's over a plate - 承認 APPROVED when it's faster or the same, 否決
//! REJECTED when it's slower or fails more, none with nothing to compare it with. Every figure stays.

use std::time::{Duration, Instant};

use lazyrunner_core::run::burst_figures::Figures;
use lazyrunner_core::run::burst_summary::{Comparison, Measure, Verdict, said};
use unicode_width::UnicodeWidthStr;

use super::super::super::Ui;
use super::super::super::burst::Over;
use super::super::super::burst_motion::Dot;
use super::super::super::jobs_motion::into;
use super::super::super::requests::ms;
use super::super::super::seg::{self, Seg, pad, seg, styled};
use super::super::super::theme::C;
use super::super::canvas::{Rgb, hue, mix};
use super::super::nerv;
use super::{labels, pair, plate, plate_lines};

const TITLE: (&str, &str) = ("出力試験", "OUTPUT TEST");
const APPROVED: (&str, &str) = ("承認", "APPROVED");
const REJECTED: (&str, &str) = ("否決", "REJECTED");
/// A tile's cells inside its frame, and the rows it takes over the one the figures take without tiles.
const TILE_INNER: usize = 12;
const TILE_ROWS: usize = 3;
/// With fewer rows than this the figures stay on one row: the chart needs them more.
const TILES_FROM: usize = 20;
/// A shot, the line it trails, and that line's cells.
pub const TRAIL: &str = "─";
const SHOT: &str = "●";
const TRAIL_CELLS: usize = 2;
/// The plate's cells, the gap before it, and the chart's cells it leaves at least.
const PLATE_CELLS: usize = 26;
const PLATE_GAP: usize = 2;
const CHART_LEAST: usize = 72;
const PLATE_ROWS: usize = 4;
/// The plate stamps in this many cells wider each side; a refused one shakes this far.
const STAMP: Duration = Duration::from_millis(150);
const STAMP_CELLS: f64 = 2.0;
const LIT: Duration = Duration::from_millis(450);
const SHAKE: Duration = Duration::from_millis(300);
const SHAKE_SWINGS: f64 = 1.5;

/// Its name in NERV mode.
pub fn name(ui: &Ui) -> Option<Seg> {
    let labels = labels(ui)?;
    Some(styled(format!(" {}   ", pair(labels, TITLE)), nerv::style(ui, hue::accent(), true)))
}

/// The figures in tiles, in NERV mode with room for them on a screen `rows` high: the rate, the answers' times, the
/// errors, and the requests in flight - given up, once it's over.
pub fn tiles(ui: &Ui, figures: &Figures, (width, rows): (usize, usize)) -> Option<Vec<Vec<Seg>>> {
    labels(ui)?;
    let tiles = told(figures);
    if rows < TILES_FROM || width < 1 + tiles.len() * (TILE_INNER + 2) {
        return None;
    }
    let edge = |text: String| styled(text, nerv::style(ui, hue::accent_dim(), false));
    let mut out = vec![vec![seg(" ", C::Gray)]; TILE_ROWS];
    for (name, value, color) in tiles {
        let rule = "─".repeat(TILE_INNER.saturating_sub(name.width() + 2));
        out[0].extend([edge("┌ ".into()), seg(name, color), edge(format!(" {rule}┐"))]);
        out[1].extend([edge("│".into()), seg(pad(&format!(" {value}"), TILE_INNER), C::White), edge("│".into())]);
        out[2].push(edge(format!("└{}┘", "─".repeat(TILE_INNER))));
    }
    Some(out)
}

/// Each tile's name, figure and its name's colour: a percentile's is its limit line's.
fn told(figures: &Figures) -> Vec<(&'static str, String, C)> {
    let going = figures.ending.is_none();
    let rate = if going { figures.recent_rate } else { figures.rate };
    let time = |time: Option<f64>| time.map_or("–".into(), |time| format!("{} ms", ms(time)));
    let latency = figures.latency.as_ref();
    let flying = if going || figures.given_up == 0 {
        ("IN FLIGHT", figures.in_flight.to_string(), C::DarkCyan)
    } else {
        ("GIVEN UP", figures.given_up.to_string(), C::DarkCyan)
    };
    let failed = if figures.errors > 0 { C::Red } else { C::DarkCyan };
    vec![
        ("RATE", format!("{rate:.0}/s"), C::DarkCyan),
        ("P50", time(latency.map(|latency| latency.p50)), C::Green),
        ("P95", time(latency.map(|latency| latency.p95)), C::Yellow),
        ("P99", time(latency.map(|latency| latency.p99)), C::Red),
        ("MAX", time(latency.map(|latency| latency.max)), C::DarkCyan),
        ("ERRORS", format!("{} of {}", figures.errors, figures.done), failed),
        flying,
    ]
}

/// The two walls the shots fly between, and the app's name as they have it.
pub fn walls(ui: &Ui, app: &str) -> Option<([Seg; 2], String)> {
    labels(ui)?;
    let wall = |text: &str| styled(text.to_string(), nerv::style(ui, hue::accent(), false));
    Some(([wall(" ║"), wall("║ ")], app.to_uppercase()))
}

/// The cells of its trail behind a shot at cell `at` of `room`: none while it waits at the app, none outside NERV mode.
pub fn trail(ui: &Ui, dot: &Dot, (at, room): (usize, usize)) -> Vec<usize> {
    if labels(ui).is_none() || (dot.answer.is_none() && dot.at >= 1.0) {
        return Vec::new();
    }
    let behind = |by: usize| if dot.answer.is_none() { at.checked_sub(by) } else { Some(at + by) };
    (1..=TRAIL_CELLS).filter_map(behind).filter(|cell| *cell < room).collect()
}

/// A request in flight in NERV mode.
pub fn shot(ui: &Ui) -> Option<&'static str> {
    labels(ui).map(|_| SHOT)
}

/// The plate's words, its kind's and why: the errors when they decided it, else the p95. `here`: it's this worktree's
/// burst that's judged, by the other one's whose figures are shown.
fn words(comparison: &Comparison, here: bool) -> Option<((&'static str, &'static str), String)> {
    let verdict = comparison.verdict?;
    let kind = if verdict == Verdict::Worse { REJECTED } else { APPROVED };
    let changed = |measure| comparison.change(measure).filter(|change| change.verdict != Verdict::Same);
    if let Some(errors) = changed(Measure::Errors) {
        let before = if here { "THERE" } else { "WERE" };
        return Some((kind, format!("ERRORS {}%, {before} {}%", said(errors.after), said(errors.before))));
    }
    let Some(p95) = changed(Measure::P95) else { return Some((kind, "THE SAME".into())) };
    let how = if p95.verdict == Verdict::Worse { "SLOWER" } else { "FASTER" };
    let share = p95.percent.map_or(String::new(), |percent| format!("{}% ", said(percent.abs())));
    Some((kind, format!("{share}{how}{}", if here { " HERE" } else { "" })))
}

fn color(verdict: Option<Verdict>) -> Rgb {
    if verdict == Some(Verdict::Worse) { hue::bad() } else { hue::good() }
}

/// The cells the chart keeps of `width` beside the plate: all of them when there's none, or no room for one.
pub fn chart_cells(ui: &Ui, over: Option<&Over>, width: usize) -> usize {
    let left = width.saturating_sub(PLATE_CELLS + PLATE_GAP);
    let plated = over.and_then(|over| over.against.first()).is_some_and(|(_, other)| other.verdict.is_some());
    if labels(ui).is_some() && plated && left >= CHART_LEAST { left } else { width }
}

/// The verdict's line in NERV mode: in its colour, no background, the plate's word before it when the plate itself
/// isn't `shown`.
pub fn verdict_line(ui: &Ui, line: &str, comparison: &Comparison, shown: bool) -> Option<Vec<Seg>> {
    let labels = labels(ui)?;
    let ink = nerv::style(ui, color(comparison.verdict), true);
    let word = words(comparison, false).filter(|_| !shown).map(|(kind, _)| format!("{}   ", plate(labels, kind)));
    Some(vec![styled(format!(" {}{line}", word.unwrap_or_default()), ink)])
}

/// The chart's rows with the plate at their right, stamped in, lit, as the burst ends - and shaking when it's refused.
pub fn plated(ui: &Ui, chart: Vec<Vec<Seg>>, over: &Over, here: bool) -> Vec<Vec<Seg>> {
    let Some(labels) = labels(ui) else { return chart };
    let Some((comparison, (kind, why))) =
        over.against.first().and_then(|(_, comparison)| Some((comparison, words(comparison, here)?)))
    else {
        return chart;
    };
    let (grown, aside) = stamp(ui, over.at, comparison.verdict);
    let own = color(comparison.verdict);
    let ink = into(ui, Some(over.at), LIT).map_or(own, |through| mix(hue::bright(), own, through));
    let lines = [format!(" {}", pair(labels, kind)), format!(" {why}")];
    let boxed = plate_lines(ui, &lines, ink, PLATE_CELLS + 2 * grown);
    let cells = chart.iter().map(|row| seg::width(row)).max().unwrap_or(0);
    let from = (cells + PLATE_GAP + aside).saturating_sub(grown);
    let top = chart.len().saturating_sub(PLATE_ROWS) / 2;
    let mut boxed = boxed.into_iter();
    chart
        .into_iter()
        .enumerate()
        .map(|(row, mut line)| {
            let Some(plate) = (row >= top).then(|| boxed.next()).flatten() else { return line };
            line = seg::limit(&line, from);
            line.push(seg(" ".repeat(from - seg::width(&line)), C::Gray));
            line.extend(plate);
            line
        })
        .collect()
}

/// How many cells wider each side the plate still is, and how far aside it shakes.
fn stamp(ui: &Ui, at: Instant, verdict: Option<Verdict>) -> (usize, usize) {
    let grown = into(ui, Some(at), STAMP).map_or(0, |through| ((1.0 - through) * STAMP_CELLS).round() as usize);
    let shaking = into(ui, Some(at), SHAKE).filter(|_| verdict == Some(Verdict::Worse));
    let aside = shaking.map_or(0.0, |through| {
        (through * SHAKE_SWINGS * std::f64::consts::TAU).sin().abs() * STAMP_CELLS * (1.0 - through)
    });
    (grown, aside.round() as usize)
}
