//! The code map (`K` Tab) in NERV mode, as a schematic: the boxes' corners cut as the stack map's units are, `LAYER`
//! labelled down the left edge, the picked box's path through what it depends on lit (drawing outward as the plain
//! map's edges do) and the rest dimmed, a cycle's edge plated 循環 · CYCLE and a broken rule's 違反 · RULE BREAK, and
//! the details' 被害予測 · DAMAGE FORECAST and 接続 · LINKS.

use std::collections::HashSet;

use lazyrunner_core::run::code::{CodeMap, Link};

use super::super::super::Ui;
use super::super::super::graph::Map;
use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::canvas::hue;
use super::super::nerv;
use super::{labels, pair};

const CYCLE: (&str, &str) = ("循環", "CYCLE");
const RULE_BREAK: (&str, &str) = ("違反", "RULE BREAK");
const FORECAST: (&str, &str) = ("被害予測", "DAMAGE FORECAST");
const LINKS: (&str, &str) = ("接続", "LINKS");
const CROSS: &str = "✗";
/// A box's corners, cut: top left, top right, bottom left, bottom right.
const CORNERS: [&str; 4] = ["╱", "╲", "╲", "╱"];
const LAYER: &str = "LAYER";
/// The margin's cells before the map.
const MARGIN: usize = 2;

/// An edge's plate: a cycle's, else a broken rule's.
pub fn label(ui: &Ui, looped: bool, broken: bool) -> Option<String> {
    let labels = labels(ui)?;
    match () {
        _ if looped => Some(format!("{CROSS} {}", pair(labels, CYCLE))),
        _ if broken => Some(format!("{CROSS} {}", pair(labels, RULE_BREAK))),
        _ => None,
    }
}

/// The picked box and everything it depends on: the lit path.
pub fn path(ui: &Ui, map: &CodeMap, picked: Option<usize>) -> Option<HashSet<usize>> {
    labels(ui)?;
    let picked = picked?;
    let mut path: HashSet<usize> = map.reach(picked, true, false).into_iter().collect();
    path.insert(picked);
    Some(path)
}

/// An edge's colour on the schematic: lit on the picked box's path, dim off it; a cycle's and a broken rule's keep
/// theirs.
pub fn lit(path: Option<&HashSet<usize>>, link: &Link, color: C) -> C {
    let Some(path) = path else { return color };
    match () {
        _ if matches!(color, C::Red | C::Yellow) => color,
        _ if path.contains(&link.from) && path.contains(&link.to) => C::Green,
        _ => C::DarkGray,
    }
}

/// The boxes' corners cut.
pub fn corners(ui: &Ui, map: &mut Map, boxes: usize) {
    if labels(ui).is_none() {
        return;
    }
    for at in 0..boxes {
        map.corners(at, CORNERS);
    }
}

/// The margin before each of the map's `rows`: `LAYER` and its level, a letter a row, when it fits down the side.
pub fn margin(ui: &Ui, level: usize, rows: usize) -> Option<Vec<Seg>> {
    labels(ui)?;
    let word: Vec<char> = format!("{LAYER}{level}").chars().collect();
    let ink = nerv::style(ui, hue::accent_dim(), false);
    Some(
        (0..rows)
            .map(|row| match word.get(row).filter(|_| rows >= word.len()) {
                Some(letter) => styled(format!("{letter:<MARGIN$}"), ink),
                None => seg(" ".repeat(MARGIN), C::Gray),
            })
            .collect(),
    )
}

/// What a change to the picked box would hit, as NERV words it.
pub fn forecast(ui: &Ui) -> Option<String> {
    Some(pair(labels(ui)?, FORECAST))
}

/// What goes before the names the picked box uses.
pub fn links(ui: &Ui) -> Option<String> {
    Some(pair(labels(ui)?, LINKS))
}
