//! The durations (`D`) in NERV mode, as 活動時間 · OPERATION TIME: each group headed in both languages (起動 · Builds,
//! 発進 · Starts, 補給 · npm ci …), a row that slowed down plated 遅延 DELAY past a quarter and 限界突破 OVER LIMIT
//! past double, and the picked one's last time read off an INTERNAL clock - its digits spaced out in a `┃ ┃` frame,
//! its usual, trend and runs beside it; a build or start under way counting up live on 経過時間 · ELAPSED against its
//! usual, red once past it.

use std::time::Instant;

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::history::Kind;
use unicode_width::UnicodeWidthStr;

use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::super::{Overlay, Ui, stack};
use super::super::canvas::hue;
use super::super::labels::Labels;
use super::super::{letter_spaced, nerv};
use super::{labels, pair, plate};

const DELAY: (&str, &str) = ("遅延", "DELAY");
const OVER_LIMIT: (&str, &str) = ("限界突破", "OVER LIMIT");
/// Slower than this share of the usual: a delay; past the other, over the limit.
const DELAYED: f64 = 0.25;
const OVER: f64 = 1.0;
/// The plate's gap before it.
const GAP: usize = 1;
/// The clock's frame, and what it says beside it.
const FRAME: &str = "┃";
const USUAL: &str = "USUAL";
const SECONDS_IN: (u64, u64) = (60, 3600);
const ELAPSED: (&str, &str) = ("経過時間", "ELAPSED");
/// The hundredths a live readout adds while it moves.
const HUNDREDTHS: f64 = 100.0;

/// The groups' names in Japanese.
fn japanese(kind: Kind) -> &'static str {
    match kind {
        Kind::Build => "起動",
        Kind::Project => "構築",
        Kind::Start => "発進",
        Kind::NpmCi | Kind::NpmInstall => "補給",
        Kind::Test => "試験",
        Kind::Task => "作業",
    }
}

/// A group's name in NERV mode, else as it is.
pub fn group(ui: &Ui, kind: Kind) -> String {
    labels(ui).map_or_else(|| kind.title().to_string(), |labels| pair(labels, (japanese(kind), kind.title())))
}

/// The cells a row's plate takes, whatever it says.
fn room(labels: Labels) -> usize {
    GAP + plate(labels, OVER_LIMIT).width().max(plate(labels, DELAY).width())
}

/// The cells a row's plate takes in NERV mode (none outside it).
pub fn plate_cells(ui: &Ui) -> usize {
    labels(ui).map_or(0, room)
}

/// A row's plate for how much slower than usual its last run was (`change`, a share of the usual) - blank when it
/// didn't slow down enough - as wide whatever it says.
pub fn slowed(labels: Labels, change: Option<f64>) -> Seg {
    let (said, color) = match change {
        Some(change) if change > OVER => (plate(labels, OVER_LIMIT), C::Red),
        Some(change) if change > DELAYED => (plate(labels, DELAY), C::Yellow),
        _ => (String::new(), C::Gray),
    };
    let pad = room(labels).saturating_sub(GAP + said.width());
    seg(format!("{}{said}{}", " ".repeat(GAP), " ".repeat(pad)), color)
}

/// `seconds` as a clock reads it: `mm:ss`, or `h:mm:ss` from an hour.
fn clock_face(seconds: f64) -> String {
    let whole = seconds.round().max(0.0) as u64;
    let (minute, hour) = SECONDS_IN;
    match whole >= hour {
        true => format!("{}:{:02}:{:02}", whole / hour, whole % hour / minute, whole % minute),
        false => format!("{:02}:{:02}", whole / minute, whole % minute),
    }
}

/// The picked item's last run on the INTERNAL clock (red when it failed) and its usual; under it its trend and its
/// runs.
pub fn clock(
    ui: &Ui,
    (last, ok): (f64, bool),
    usual: Option<f64>,
    (trend, color): (String, C),
    runs: usize,
) -> Option<Vec<Vec<Seg>>> {
    labels(ui)?;
    let frame = nerv::style(ui, hue::accent(), false);
    let usual = usual.map_or("–".to_string(), clock_face);
    Some(vec![
        vec![
            seg(" ", C::Gray),
            styled(FRAME, frame),
            seg(format!("  {}  ", letter_spaced(&clock_face(last))), if ok { C::White } else { C::Red }),
            styled(FRAME, frame),
            styled(format!("  {USUAL} {usual}"), nerv::style(ui, hue::accent_dim(), true)),
        ],
        vec![
            seg(" ", C::Gray),
            seg(if trend.is_empty() { "–".into() } else { trend }, color),
            seg(format!(" · {runs} run{}", if runs == 1 { "" } else { "s" }), C::DarkGray),
        ],
    ])
}

/// When the build or start `kind` of `key` began, while it's under way.
pub fn under_way(controller: &Controller, kind: Kind, key: &str) -> Option<Instant> {
    match kind {
        Kind::Build => controller.building.as_ref().filter(|job| job.key == key).map(|job| job.started),
        Kind::Start => {
            let at = controller.apps.iter().position(|app| app.key == key)?;
            let state = &controller.states[at];
            state.started_at.filter(|_| state.is_running() && !state.is_up())
        }
        _ => None,
    }
}

/// A build or start under way since `since`, live: ELAPSED over its time so far in the clock's frame - to the
/// hundredth while motion is on - against its usual, red once past it; none outside NERV mode.
pub fn elapsed(ui: &Ui, since: Instant, usual: Option<f64>) -> Option<Vec<Vec<Seg>>> {
    let labels = labels(ui)?;
    let seconds = ui.now.saturating_duration_since(since).as_secs_f64();
    let ink = nerv::style(ui, if usual.is_some_and(|usual| seconds > usual) { hue::bad() } else { hue::pale() }, true);
    let face = match stack::moving(ui) {
        true => format!("{}:{:02}", clock_face(seconds.floor()), (seconds.fract() * HUNDREDTHS) as u64),
        false => clock_face(seconds.floor()),
    };
    let frame = nerv::style(ui, hue::accent(), false);
    let usual = usual.map_or("–".to_string(), clock_face);
    Some(vec![
        vec![styled(format!(" {}", pair(labels, ELAPSED)), nerv::style(ui, hue::accent(), true))],
        vec![
            seg(" ", C::Gray),
            styled(FRAME, frame),
            styled(format!("  {}  ", letter_spaced(&face)), ink),
            styled(FRAME, frame),
            styled(format!("  {USUAL} {usual}"), nerv::style(ui, hue::accent_dim(), true)),
        ],
    ])
}

/// Whether a live readout counts this frame: the durations open while a build or start is under way.
pub fn moving(ui: &Ui, controller: &Controller) -> bool {
    let starting =
        controller.states.iter().any(|state| state.started_at.is_some() && state.is_running() && !state.is_up());
    labels(ui).is_some()
        && stack::moving(ui)
        && matches!(ui.overlay, Some(Overlay::Durations { .. }))
        && (controller.building.is_some() || starting)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_reads_minutes_and_seconds_then_hours() {
        assert_eq!(clock_face(55.0), "00:55");
        assert_eq!(clock_face(125.4), "02:05");
        assert_eq!(clock_face(3725.0), "1:02:05");
    }

    #[test]
    fn a_quarter_slower_is_a_delay_and_double_is_over_the_limit() {
        let labels = Labels::default();
        assert_eq!(slowed(labels, Some(0.2)).text.trim(), "");
        assert_eq!(slowed(labels, None).text.width(), room(labels));
        assert_eq!(slowed(labels, Some(0.41)).text, " 遅延 DELAY         ");
        let over = slowed(Labels { english: true }, Some(11.5));
        assert_eq!((over.text.as_str(), over.fg), (" OVER LIMIT", C::Red));
    }
}
