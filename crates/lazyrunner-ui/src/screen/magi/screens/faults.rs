//! The faults (`f` on the map) in NERV mode, as an experiment: each fault a plate - 遅延 DELAY, 拒絶 REFUSED and its
//! status, 切断 DISCONNECT, 擬似 DUMMY PLUG for a canned response - the chaos preset 暴走 BERSERK, and while any is set
//! the title between `╱╱╱` stripes and the map's calls marked 実験中 · EXPERIMENT.

use lazyrunner_core::run::faults::Kind;

use super::super::super::Ui;
use super::super::super::seg::{Seg, pad, styled};
use super::super::canvas::hue;
use super::super::nerv;
use super::{labels, pair, plate};

const DELAY: (&str, &str) = ("遅延", "DELAY");
const REFUSED: (&str, &str) = ("拒絶", "REFUSED");
const DISCONNECT: (&str, &str) = ("切断", "DISCONNECT");
const DUMMY_PLUG: (&str, &str) = ("擬似", "DUMMY PLUG");
const BERSERK: (&str, &str) = ("暴走", "BERSERK");
const EXPERIMENT: (&str, &str) = ("実験中", "EXPERIMENT");
const STRIPES: &str = "╱╱╱";
/// The preset that runs wild.
const CHAOS: &str = "chaos";
/// The plates' column.
const PLATE_CELLS: usize = 18;

/// A fault's plate, padded to its column.
pub fn plate_of(ui: &Ui, kind: &Kind) -> Option<Seg> {
    let labels = labels(ui)?;
    let (words, color) = match kind {
        Kind::Delay(_) | Kind::Between(..) => (plate(labels, DELAY), hue::busy()),
        Kind::Fail(status) => (format!("{} {status}", plate(labels, REFUSED)), hue::bad()),
        Kind::Drop => (plate(labels, DISCONNECT), hue::bad()),
        Kind::Mock { .. } => (plate(labels, DUMMY_PLUG), hue::calm()),
    };
    Some(styled(pad(&words, PLATE_CELLS), nerv::style(ui, color, true)))
}

/// A preset's name: chaos runs berserk.
pub fn preset(ui: &Ui, name: &str) -> Option<String> {
    let labels = labels(ui)?;
    (name == CHAOS).then(|| format!("{name} · {}", plate(labels, BERSERK)))
}

/// The faults' title, between stripes while any is set.
pub fn title(ui: &Ui, title: &str, set: bool) -> Option<String> {
    labels(ui)?;
    set.then(|| format!("{STRIPES} {title} {STRIPES}"))
}

/// What the map's calls heading adds while any fault is set.
pub fn experiment(ui: &Ui, set: bool) -> Option<Seg> {
    let labels = labels(ui)?;
    let words = format!("   {STRIPES} {} {STRIPES}", pair(labels, EXPERIMENT));
    set.then(|| styled(words, nerv::style(ui, hue::busy(), true)))
}
