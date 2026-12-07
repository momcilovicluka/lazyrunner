//! The migrations (`M`) in NERV mode, as TERMINAL DOGMA: the rail a shaft going down between `║` walls, each month a
//! `LEVEL n` floor and each migration a door on it - applied `━━ ●`, pending `╱╱ ○` with `╱╱ KEEP OUT` beside it -
//! the database the lift, `◆ 現在位置 · DATABASE HERE`; and the question before it moves an engine telegraph, its
//! pointer on 前進 AHEAD to apply or 後進 ASTERN to go back.

use ratatui::style::Style;

use super::super::super::Ui;
use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::canvas::hue;
use super::super::labels::Labels;
use super::super::nerv;
use super::{labels, pair, plate};

const LEVEL: &str = "LEVEL";
const HERE: (&str, &str) = ("現在位置", "DATABASE HERE");
const KEEP_OUT: &str = "╱╱ KEEP OUT";
const LIFT: &str = "◆";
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

/// How the shaft is drawn: the labels' language and its inks.
pub struct Shaft {
    labels: Labels,
    wall: Style,
    door: Style,
    closed: Style,
    lift: Style,
}

/// The shaft in NERV mode, else none.
pub fn shaft(ui: &Ui) -> Option<Shaft> {
    Some(Shaft {
        labels: labels(ui)?,
        wall: nerv::style(ui, hue::accent(), false),
        door: nerv::style(ui, hue::pale(), false),
        closed: nerv::style(ui, hue::accent_dim(), false),
        lift: nerv::style(ui, hue::accent(), true),
    })
}

impl Shaft {
    /// A month's floor: `LEVEL n` before its name (`tick` starts with a space).
    pub fn level(&self, level: usize, tick: &str) -> Seg {
        styled(format!(" {LEVEL} {level} ·{tick}"), self.closed)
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

    /// A row in the shaft: `mark` (the rail), the walls round `inside` padded to `inner`, and what's beside it.
    pub fn row(&self, mark: Seg, inside: Vec<Seg>, inner: usize, beside: Vec<Seg>) -> Vec<Seg> {
        let used = super::super::super::seg::width(&inside);
        let mut row = vec![mark, styled(WALL, self.wall)];
        row.extend(inside);
        row.push(seg(" ".repeat(inner.saturating_sub(used) + 1), C::Gray));
        row.push(styled(WALL, self.wall));
        row.extend(beside);
        row
    }

    /// The shaft's floor under its rows, `lead` cells in (the rail's).
    pub fn bottom(&self, lead: usize, inner: usize) -> Vec<Seg> {
        let (left, level, right) = BOTTOM;
        vec![seg(" ".repeat(lead), C::Gray), styled(format!("{left}{}{right}", level.repeat(inner + 1)), self.wall)]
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
