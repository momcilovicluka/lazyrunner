//! The durations (`D`) in NERV mode, as 活動時間 · OPERATION TIME: each group headed in both languages (起動 · Builds,
//! 発進 · Starts, 補給 · npm ci …), a row that slowed down plated 遅延 DELAY past a quarter and 限界突破 OVER LIMIT
//! past double, and the picked one's last time read off an INTERNAL clock - three rows of line digits in a `┃ ┃`
//! frame (spaced out in one on a short screen), its usual, trend and runs beside it; whatever is under way counting up
//! live on 経過時間 · ELAPSED, over a strip that fills from NORMAL through RACING past its usual to DANGER past double.

use std::time::Instant;

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::history::Kind;
use ratatui::style::Style;
use unicode_width::UnicodeWidthStr;

use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::super::{Overlay, Ui, line_digits, stack};
use super::super::canvas::{Rgb, hue};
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
/// The fewest rows of details a big clock leaves the whole chart and two runs in: with something under way, and with
/// only its last run.
const ROOMY: (usize, usize) = (21, 18);
/// The strip's cells between two tempos, one filled and one not.
const STRETCH: usize = 6;
const PASSED: &str = "━";
const AHEAD: &str = "╌";

/// How something under way does against its usual.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tempo {
    Normal,
    /// Past its usual.
    Racing,
    /// Past double.
    Danger,
}

impl Tempo {
    const ALL: [Self; 3] = [Self::Normal, Self::Racing, Self::Danger];

    /// After `share` of its usual.
    fn at(share: f64) -> Self {
        match share {
            share if share > 1.0 + OVER => Self::Danger,
            share if share > 1.0 => Self::Racing,
            _ => Self::Normal,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Racing => "RACING",
            Self::Danger => "DANGER",
        }
    }

    fn ink(self) -> Rgb {
        match self {
            Self::Normal => hue::pale(),
            Self::Racing => hue::busy(),
            Self::Danger => hue::bad(),
        }
    }
}

/// The groups' names in Japanese.
fn japanese(kind: Kind) -> &'static str {
    match kind {
        Kind::Build => "起動",
        Kind::Project => "構築",
        Kind::Start => "発進",
        Kind::NpmCi | Kind::NpmInstall => "補給",
        Kind::Test => "試験",
        Kind::Lint => "検査",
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

/// Whether `room` rows of details have place for a big clock, with something `under_way` or without.
pub fn roomy(room: usize, under_way: bool) -> bool {
    room >= if under_way { ROOMY.0 } else { ROOMY.1 }
}

/// `face` in the clock's frame and the usual beside it: in line digits when it's `big`, else spaced out in a row.
fn framed(ui: &Ui, face: &str, ink: Style, usual: Option<f64>, big: bool) -> Vec<Vec<Seg>> {
    let frame = || styled(FRAME, nerv::style(ui, hue::accent(), false));
    let dim = nerv::style(ui, hue::accent_dim(), true);
    let usual = usual.map_or("–".to_string(), clock_face);
    if !big {
        let face = styled(format!("  {}  ", letter_spaced(face)), ink);
        return vec![vec![seg(" ", C::Gray), frame(), face, frame(), styled(format!("  {USUAL} {usual}"), dim)]];
    }
    let beside = [String::new(), USUAL.to_string(), usual];
    line_digits::face(face)
        .into_iter()
        .zip(beside)
        .map(|(row, said)| {
            let digits = styled(format!(" {row} "), ink);
            vec![seg(" ", C::Gray), frame(), digits, frame(), styled(format!("  {said}"), dim)]
        })
        .collect()
}

/// The picked item's last run on the INTERNAL clock (red when it failed), `big` or not, and its usual; under it its
/// trend and its runs.
pub fn clock(
    ui: &Ui,
    (last, ok, big): (f64, bool, bool),
    usual: Option<f64>,
    (trend, color): (String, C),
    runs: usize,
) -> Option<Vec<Vec<Seg>>> {
    labels(ui)?;
    let ink = nerv::style(ui, if ok { hue::bright() } else { hue::bad() }, false);
    let mut rows = framed(ui, &clock_face(last), ink, usual, big);
    rows.push(vec![
        seg(" ", C::Gray),
        seg(if trend.is_empty() { "–".into() } else { trend }, color),
        seg(format!(" · {runs} run{}", if runs == 1 { "" } else { "s" }), C::DarkGray),
    ]);
    Some(rows)
}

/// What a live readout shows after `seconds`: to the hundredth while it `moves` - but not in line digits from an hour
/// on, where they'd have no room.
fn live_face(seconds: f64, moves: bool, big: bool) -> String {
    let whole = clock_face(seconds.floor());
    let (_, hour) = SECONDS_IN;
    match moves && !(big && seconds >= hour as f64) {
        true => format!("{whole}:{:02}", (seconds.fract() * HUNDREDTHS) as u64),
        false => whole,
    }
}

/// What's under way since `since`, live: ELAPSED over its time so far in the clock's frame against its usual, in its
/// tempo's colour, and when `big` the strip under it; none outside NERV mode.
pub fn elapsed(ui: &Ui, since: Instant, usual: Option<f64>, big: bool) -> Option<Vec<Vec<Seg>>> {
    let labels = labels(ui)?;
    let moves = stack::moving(ui);
    let passed = ui.now.saturating_duration_since(since).as_secs_f64();
    let seconds = if moves { passed } else { passed.floor() };
    let share = usual.filter(|usual| *usual > 0.0).map(|usual| seconds / usual);
    let ink = nerv::style(ui, Tempo::at(share.unwrap_or_default()).ink(), true);
    let mut rows = vec![vec![styled(format!(" {}", pair(labels, ELAPSED)), nerv::style(ui, hue::accent(), true))]];
    rows.extend(framed(ui, &live_face(seconds, moves, big), ink, usual, big));
    rows.extend(share.filter(|_| big).map(|share| strip(ui, share)));
    Some(rows)
}

/// The tempos in a row, the one `share` of the usual is at in brackets, the way to the next filling as it nears.
fn strip(ui: &Ui, share: f64) -> Vec<Seg> {
    let now = Tempo::at(share);
    let dim = nerv::style(ui, hue::accent_dim(), false);
    let mut row = vec![seg(" ", C::Gray)];
    for (at, tempo) in Tempo::ALL.into_iter().enumerate() {
        if at > 0 {
            let through = (share - (at - 1) as f64).clamp(0.0, 1.0);
            let passed = (through * STRETCH as f64) as usize;
            row.push(styled(PASSED.repeat(passed), nerv::style(ui, now.ink(), false)));
            row.push(styled(AHEAD.repeat(STRETCH - passed), dim));
        }
        row.push(match tempo == now {
            true => styled(format!("[ {} ]", tempo.name()), nerv::style(ui, tempo.ink(), true)),
            false => styled(format!("  {}  ", tempo.name()), dim),
        });
    }
    row
}

/// Whether a live readout counts this frame: the durations open while something they time is under way.
pub fn moving(ui: &Ui, controller: &Controller) -> bool {
    labels(ui).is_some()
        && stack::moving(ui)
        && matches!(ui.overlay, Some(Overlay::Durations { .. }))
        && controller.anything_under_way()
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
    fn past_its_usual_it_races_and_past_double_it_is_in_danger() {
        assert_eq!([0.0, 1.0].map(Tempo::at), [Tempo::Normal; 2]);
        assert_eq!([1.01, 2.0].map(Tempo::at), [Tempo::Racing; 2]);
        assert_eq!(Tempo::at(2.01), Tempo::Danger);
    }

    #[test]
    fn a_live_face_counts_hundredths_while_it_moves_but_not_big_ones_past_an_hour() {
        assert_eq!(live_face(125.5, true, true), "02:05:50");
        assert_eq!(live_face(125.75, false, true), "02:05", "still: whole seconds, never ahead");
        assert_eq!(live_face(3725.5, true, true), "1:02:05");
        assert_eq!(live_face(3725.5, true, false), "1:02:05:50");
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
