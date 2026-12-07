//! The stack map (`K`) in NERV mode, as 作戦行動予想図 · OPERATION MAP: a faint `┼` grid where nothing is drawn, the
//! apps as units with cut corners saying their EVA power ([`eva`](super::super::eva)) - the picked one with a
//! crosshair on its edges - the edges with calls in double lines carrying `◆` packets, a failing one crossed `╳` before
//! its arrow, and the calls under it headed 補給線 · SUPPLY LINES.

use lazyrunner_core::run::Controller;

use super::super::super::Ui;
use super::super::super::graph::{Map, Motion};
use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::canvas::hue;
use super::super::eva::{self, Power};
use super::super::nerv;
use super::{labels, pair};

const SUPPLY: (&str, &str) = ("補給線", "SUPPLY LINES");
const SUPPLY_TAIL: &str = " · the last minute";
/// The grid's mark and how far apart, a unit's crosshair, a call on its way, a failing edge's cross.
const GRID: &str = "┼";
const GRID_EVERY: (usize, usize) = (8, 4);
const CROSSHAIR: &str = "┼";
/// A unit's corners, cut: top left, top right, bottom left, bottom right.
const CORNERS: [&str; 4] = ["╱", "╲", "╲", "╱"];
pub const PACKET: &str = "◆";
const FAILING: &str = "╳";

/// The edges of the map in NERV mode: the ones with calls (drawn double) and the failing ones.
#[derive(Debug, Default)]
pub struct Lines {
    pub live: Vec<(usize, usize)>,
    pub failing: Vec<(usize, usize)>,
}

/// An app's state on its unit in NERV mode: its power's words and colour, while it has one.
pub fn power(ui: &Ui, controller: &Controller, index: usize) -> Option<(String, C)> {
    let labels = labels(ui)?;
    let key = &controller.states[index].key;
    let power = eva::power(controller, index, ui.now, ui.magi.nerv.down.get(key).copied())?;
    let color = match power {
        Power::External => C::Green,
        Power::Main => C::Yellow,
        Power::Internal(_) | Power::Berserk => C::Red,
    };
    Some((power.words(labels), color))
}

/// A unit's name in NERV mode: in capitals.
pub fn name(ui: &Ui, name: &str) -> String {
    if labels(ui).is_some() { name.to_uppercase() } else { name.to_string() }
}

/// The calls' motions with packets for dots, in NERV mode.
pub fn packets(ui: &Ui, motions: Vec<Motion>) -> Vec<Motion> {
    if labels(ui).is_none() {
        return motions;
    }
    let dot = Motion::default().glyph;
    motions
        .into_iter()
        .map(|motion| if motion.glyph == dot { Motion { glyph: PACKET, ..motion } } else { motion })
        .collect()
}

/// The map in NERV's look: the grid, the units' corners cut, the picked one's crosshair, the edges with calls double,
/// the failing ones crossed.
pub fn dress(ui: &Ui, map: &mut Map, (units, picked): (usize, usize), lines: &Lines) {
    if labels(ui).is_none() {
        return;
    }
    map.grid(GRID_EVERY, GRID, C::DarkGray);
    for at in 0..units {
        map.corners(at, CORNERS);
    }
    map.crosshair(picked, CROSSHAIR, C::FocusBorder);
    for ends in &lines.live {
        map.double(*ends);
    }
    for ends in &lines.failing {
        map.before_arrow(*ends, FAILING, C::Red);
    }
}

/// The calls' heading in NERV mode.
pub fn supply(ui: &Ui) -> Option<Vec<Seg>> {
    let labels = labels(ui)?;
    Some(vec![
        styled(format!(" {}", pair(labels, SUPPLY)), nerv::style(ui, hue::accent(), true)),
        seg(SUPPLY_TAIL, C::DarkCyan),
    ])
}
