//! The migrations (`M`) in NERV mode, as TERMINAL DOGMA: the rail a shaft going down between `║` walls, each month a
//! floor drawn as a gauge - its name, a rule, `LEVEL n` at the right - framed by marching hazard stripes, 危険 · DANGER ·
//! ELEVATOR beside its floor, while `u` moves the lift, and each migration a door on it - applied `━━ ●`, pending `╱╱ ○` with `╱╱ KEEP OUT` beside it -
//! the database the lift, `◆ 現在位置 · DATABASE HERE`; and the question before it moves an engine telegraph, its
//! pointer on 前進 AHEAD to apply or 後進 ASTERN to go back.

use ratatui::style::Style;
use unicode_width::UnicodeWidthStr;

use super::super::super::Ui;
use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::canvas::hue;
use super::super::labels::Labels;
use super::super::nerv;
use super::super::poly::RISING;
use super::{labels, pair, plate};

const LEVEL: &str = "LEVEL";
const HERE: (&str, &str) = ("現在位置", "DATABASE HERE");
const KEEP_OUT: &str = "╱╱ KEEP OUT";
const LIFT: &str = "◆";
const DANGER: (&str, &str) = ("危険", "DANGER · ELEVATOR");
/// A floor's rule.
const RULE: &str = "─";
/// The hazard stripes while the lift moves: so many on, one off, marching this many cells a second.
const STRIPE_RUN: usize = 2;
const MARCH: f64 = 8.0;
/// A floor's door: applied, pending, unknown.
const APPLIED: &str = "━━ ";
const PENDING: &str = "╱╱ ";
const UNKNOWN: &str = "   ";
/// The shaft's walls and floor.
const WALL: &str = "║";
const BOTTOM: (&str, &str, &str) = ("╚", "═", "╝");
/// The telegraph's orders, astern to ahead, and the pointer round the one it's on.
const ASTERN: (&str, &str) = ("後進", "ASTERN");
const STOP: (&str, &str) = ("停止", "STOP");
const AHEAD: (&str, &str) = ("前進", "AHEAD");
const POINTER: (&str, &str) = ("▶ ", " ◀");

/// How the shaft is drawn: the labels' language, its inks, and how far its hazard stripes have marched while the lift
/// moves.
#[derive(Clone)]
pub struct Shaft {
    labels: Labels,
    wall: Style,
    door: Style,
    closed: Style,
    lift: Style,
    hazard: Style,
    stripes: Option<usize>,
}

/// A hazard stripe's cell `at` along it.
fn stripe(at: usize) -> char {
    if at % (STRIPE_RUN + 1) < STRIPE_RUN { RISING } else { ' ' }
}

/// The shaft in NERV mode, else none.
pub fn shaft(ui: &Ui) -> Option<Shaft> {
    Some(Shaft {
        labels: labels(ui)?,
        wall: nerv::style(ui, hue::accent(), false),
        door: nerv::style(ui, hue::pale(), false),
        closed: nerv::style(ui, hue::accent_dim(), false),
        lift: nerv::style(ui, hue::accent(), true),
        hazard: nerv::style(ui, hue::bad(), false),
        stripes: None,
    })
}

impl Shaft {
    /// The shaft while `u` moves the lift, `seconds` into it (0 with reduced motion): framed by hazard stripes.
    pub fn lifting(&self, seconds: f64) -> Self {
        Self { stripes: Some((seconds * MARCH) as usize), ..self.clone() }
    }

    /// A month's floor as a gauge `inner` wide: its name (`tick` starts with a space), a rule, `LEVEL n` at the right.
    pub fn level(&self, level: usize, tick: &str, inner: usize) -> Vec<Seg> {
        let number = format!(" {LEVEL} {level:>2}");
        let rule = inner.saturating_sub(tick.width() + 1 + number.width()).max(1);
        vec![styled(format!("{tick} {}", RULE.repeat(rule)), self.closed), styled(number, self.door)]
    }

    /// A migration's door, by whether it's applied.
    pub fn door(&self, applied: Option<bool>) -> Seg {
        match applied {
            Some(true) => styled(APPLIED, self.door),
            Some(false) => styled(PENDING, self.closed),
            None => seg(UNKNOWN, C::DarkGray),
        }
    }

    /// Beside a pending door.
    pub fn keep_out(&self) -> Seg {
        styled(format!("  {KEEP_OUT}"), self.closed)
    }

    /// What the lift says where the database is.
    pub fn here(&self, db: &str) -> String {
        let here = format!("{LIFT} {}", pair(self.labels, HERE));
        if db.is_empty() { here } else { format!("{here} · {db}") }
    }

    /// The lift's ink.
    pub fn lift(&self) -> Style {
        self.lift
    }

    /// Row `at` in the shaft: `mark` (the rail), the walls round `inside` padded to `inner`, and what's beside it.
    pub fn row(&self, at: usize, mark: Seg, inside: Vec<Seg>, inner: usize, beside: Vec<Seg>) -> Vec<Seg> {
        let used = super::super::super::seg::width(&inside);
        let mut row = vec![mark, self.side(at)];
        row.extend(inside);
        row.push(seg(" ".repeat(inner.saturating_sub(used) + 1), C::Gray));
        row.push(self.side(at));
        row.extend(beside);
        row
    }

    /// A wall's cell on row `at`: `║`, or while the lift moves a hazard stripe marching down it.
    fn side(&self, at: usize) -> Seg {
        match self.stripes {
            Some(step) => styled(stripe(at + STRIPE_RUN + 1 - step % (STRIPE_RUN + 1)).to_string(), self.hazard),
            None => styled(WALL, self.wall),
        }
    }

    /// The shaft's floor under its rows, `lead` cells in (the rail's).
    pub fn bottom(&self, lead: usize, inner: usize) -> Vec<Seg> {
        let (left, level, right) = BOTTOM;
        let floor = match self.stripes {
            Some(step) => styled((0..=inner).map(|at| stripe(at + step)).collect::<String>(), self.hazard),
            None => styled(level.repeat(inner + 1), self.wall),
        };
        let danger = self.stripes.map(|_| styled(format!("  {}", pair(self.labels, DANGER)), self.lift));
        let corners = [styled(left, self.wall), floor, styled(right, self.wall)];
        std::iter::once(seg(" ".repeat(lead), C::Gray)).chain(corners).chain(danger).collect()
    }
}

/// The engine telegraph for the question before the migrations move: its pointer on ahead (`forward`) or astern.
pub fn telegraph(ui: &Ui, forward: bool) -> Option<Vec<Seg>> {
    let labels = labels(ui)?;
    let (dim, lit) = (
        nerv::style(ui, hue::accent_dim(), false),
        nerv::style(ui, if forward { hue::pale() } else { hue::accent() }, true),
    );
    let order = |which: (&str, &str), on: bool| match on {
        true => styled(format!("{}{}{}", POINTER.0, plate(labels, which), POINTER.1), lit),
        false => styled(plate(labels, which), dim),
    };
    Some(vec![
        order(ASTERN, !forward),
        styled(" · ", dim),
        order(STOP, false),
        styled(" · ", dim),
        order(AHEAD, forward),
    ])
}
