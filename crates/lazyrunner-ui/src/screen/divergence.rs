//! A meter of how far the checkout has drifted from the main line, opened by a word typed whole in the palette: a row
//! of glass tubes, each a digit drawn with box lines, under WORLD LINE - behind the main line before the point, then
//! ahead and HEAD. The tubes flicker through their digits and settle one by one, left to right; with reduced motion
//! they show the reading at once.

use std::time::{Duration, Instant};

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::divergence::{self, Divergence};
use unicode_width::UnicodeWidthStr;

use super::seg::{Seg, seg};
use super::theme::C;
use super::{Overlay, Ui};

/// The word that opens it, and what the palette calls it.
pub const WORD: &str = "divergence";
pub const NAME: &str = "Divergence meter";
const TITLE: &str = "WORLD LINE";
const NONE: &str = "no world line here: not a git checkout, or no main line to measure from";
const KEYS: &str = "Esc closes";
/// A digit as three rows of three cells, 0 to 9.
const DIGITS: [[&str; 3]; 10] = [
    ["┌─┐", "│ │", "└─┘"],
    ["  ╷", "  │", "  ╵"],
    ["╶─┐", "┌─┘", "└─╴"],
    ["╶─┐", "╶─┤", "╶─┘"],
    ["╷ ╷", "└─┤", "  ╵"],
    ["┌─╴", "└─┐", "╶─┘"],
    ["┌─╴", "├─┐", "└─┘"],
    ["╶─┐", "  │", "  ╵"],
    ["┌─┐", "├─┤", "└─┘"],
    ["┌─┐", "└─┤", "╶─┘"],
];
const POINT: [&str; 3] = [" ", " ", "•"];
/// A tube's glass round its digit.
const GLASS_TOP: (&str, &str, &str) = ("╭", "─", "╮");
const GLASS_BOTTOM: (&str, &str, &str) = ("╰", "─", "╯");
const GLASS_SIDE: &str = "│";
const GAP: &str = " ";
/// The first tube settles this long after it opens, each next one this much later; a digit flickers this fast.
const SETTLE: Duration = Duration::from_millis(500);
const STAGGER: Duration = Duration::from_millis(140);
const FLICKER: u128 = 45;

/// Measures the checkout and opens the meter.
pub fn open(ui: &mut Ui, controller: &Controller) {
    ui.overlay = Some(Overlay::Divergence { reading: divergence::measure(&controller.root), opened: ui.now });
}

/// Esc or q closes it.
pub fn key(ui: &mut Ui, name: &str) {
    if matches!(name, "Escape" | "q") {
        ui.overlay = None;
    }
}

/// Whether its tubes still flicker.
pub fn animating(ui: &Ui) -> bool {
    match &ui.overlay {
        Some(Overlay::Divergence { reading: Some(reading), opened }) => {
            !ui.reduced_motion && ui.now < settles(*opened, reading.reading().len())
        }
        _ => false,
    }
}

/// When the tube at `at` settles on its digit.
fn settles(opened: Instant, at: usize) -> Instant {
    opened + SETTLE + STAGGER * u32::try_from(at).unwrap_or(u32::MAX)
}

/// The meter, centred in `cells` by `rows`.
pub fn rows(ui: &Ui, _controller: &Controller, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(Overlay::Divergence { reading, opened }) = &ui.overlay else { return Vec::new() };
    let mut block = vec![vec![seg(super::magi::letter_spaced(TITLE), C::Yellow)], Vec::new()];
    match reading {
        Some(reading) => {
            block.extend(tubes(ui, &reading.reading(), *opened));
            block.push(Vec::new());
            block.push(vec![seg(said(reading), C::Gray)]);
        }
        None => block.push(vec![seg(NONE, C::DarkGray)]),
    }
    block.push(Vec::new());
    block.push(vec![seg(KEYS, C::DarkGray)]);
    centred(block, cells, rows)
}

/// Every figure of the reading, in words.
fn said(reading: &Divergence) -> String {
    format!("{} behind {} · {} ahead · HEAD {}", reading.behind, reading.base, reading.ahead, reading.head)
}

/// The tubes, five rows: the glass, the digit's three rows, the glass.
fn tubes(ui: &Ui, reading: &str, opened: Instant) -> Vec<Vec<Seg>> {
    let faces: Vec<(bool, [&str; 3])> = reading
        .chars()
        .enumerate()
        .map(|(at, c)| match c.to_digit(10) {
            Some(digit) => (true, DIGITS[shown_digit(ui, opened, at, digit as usize)]),
            None => (false, POINT),
        })
        .collect();
    let glass = |(left, across, right): (&str, &str, &str), digit: bool, cells: usize| {
        if digit { format!("{left}{}{right}", across.repeat(cells)) } else { " ".repeat(cells + 2) }
    };
    let mut rows = vec![Vec::new(); 5];
    for (at, (digit, face)) in faces.iter().enumerate() {
        if at > 0 {
            rows.iter_mut().for_each(|row| row.push(seg(GAP, C::Gray)));
        }
        let cells = face[0].width();
        rows[0].push(seg(glass(GLASS_TOP, *digit, cells), C::DarkGray));
        for (line, text) in face.iter().enumerate() {
            let side = if *digit { GLASS_SIDE } else { " " };
            rows[line + 1].extend([seg(side, C::DarkGray), seg(*text, C::Yellow), seg(side, C::DarkGray)]);
        }
        rows[4].push(seg(glass(GLASS_BOTTOM, *digit, cells), C::DarkGray));
    }
    rows
}

/// A tube's digit: flickering through them until it settles on its own.
fn shown_digit(ui: &Ui, opened: Instant, at: usize, digit: usize) -> usize {
    if ui.reduced_motion || ui.now >= settles(opened, at) {
        return digit;
    }
    let flicks = ui.now.saturating_duration_since(opened).as_millis() / FLICKER;
    (usize::try_from(flicks).unwrap_or_default() + at * 3) % DIGITS.len()
}

/// `block` in the middle of `cells` by `rows`, its lines starting together.
fn centred(block: Vec<Vec<Seg>>, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let widest = block.iter().map(|line| super::seg::width(line)).max().unwrap_or(0);
    let left = " ".repeat(cells.saturating_sub(widest) / 2);
    let top = rows.saturating_sub(block.len()) / 2;
    let mut lines = vec![Vec::new(); top];
    lines.extend(block.into_iter().map(|line| {
        let mut row = vec![seg(left.clone(), C::Gray)];
        row.extend(line);
        super::columns::fit(row, cells)
    }));
    lines.resize(rows, Vec::new());
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_digit_is_three_cells_wide() {
        assert!(DIGITS.iter().flatten().all(|row| row.width() == 3));
    }
}
