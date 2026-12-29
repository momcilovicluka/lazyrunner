//! Slim columns: an app with nothing to show yet - not started this session, no output, no last start or build kept
//! to say - is a strip a few cells wide rather than a whole column: its icon on top, its name down the strip, its
//! state and its port (and, focused, the key that starts it). The width it frees goes to the other columns. Once it
//! starts or gets output it glides out to a whole column, as widths always glide (`Motion::widths`, every frame;
//! at once with reduced motion). When every app would be slim, none is: there's nothing to give the width to.
//! Stacked top to bottom, a slim app is its title row alone.

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::app::Status;
use lazyrunner_core::run::history::Kind;
use unicode_segmentation::UnicodeSegmentation;

use super::Ui;
use super::icons::{self, Icon};
use super::mouse::Target;
use super::seg::{Seg, aim, on, seg, width};
use super::theme::C;

/// A slim column's cells, and a slim app's rows when the apps stack.
pub const CELLS: usize = 9;
pub const BAND: usize = 1;
/// The gaps around a slim column's name, and the rows the focused one's key takes (a gap, the key).
const GAPS: usize = 2;
const KEY_ROWS: usize = 2;
/// The block starts this far down: a quarter of the way.
const TOP_SHARE: usize = 4;

/// Whether the app has nothing to show yet: stopped, never started this session, no output, nothing building, not
/// waiting for another app, no last start or build kept.
pub fn empty(controller: &Controller, index: usize) -> bool {
    let (Some(app), Some(state)) = (controller.apps.get(index), controller.states.get(index)) else { return false };
    let key = &app.key;
    let kept = |kind: Kind| controller.durations.item(kind, key).is_some_and(|item| !item.runs.is_empty());
    let tooling = controller.building.as_ref().is_some_and(|job| job.key == *key)
        || controller.npm_ci.as_ref().is_some_and(|job| job.key == *key);
    matches!(state.status, Status::Stopped)
        && state.started_wall.is_none()
        && state.output.is_empty()
        && !tooling
        && !controller.is_held(key)
        && !kept(Kind::Start)
        && !kept(Kind::Build)
}

/// Which of `keys` are slim: the empty ones, unless every one is - or the others wouldn't fit `room` beside them,
/// each `least` at least and a slim one `size`.
pub fn of(controller: &Controller, keys: &[usize], room: usize, least: usize, size: usize) -> Vec<bool> {
    let empty: Vec<bool> = keys.iter().map(|&index| empty(controller, index)).collect();
    let slim = empty.iter().filter(|slim| **slim).count();
    let wide = keys.len() - slim;
    if slim == 0 || wide == 0 || slim * size + wide * least > room {
        return vec![false; keys.len()];
    }
    empty
}

/// The sizes for `keys` sharing `total`: a slim one `slim_size`, the others what `share` gives them of the rest (the
/// spare to the last of them).
pub fn sizes(
    keys: &[usize],
    slim: &[bool],
    total: usize,
    slim_size: usize,
    share: impl FnOnce(&[usize], usize, usize) -> Vec<usize>,
) -> Vec<usize> {
    let wide: Vec<usize> = keys.iter().zip(slim).filter(|(_, slim)| !**slim).map(|(&index, _)| index).collect();
    let thin = keys.len() - wide.len();
    let shared = share(&wide, total.saturating_sub(thin * slim_size), wide.len().saturating_sub(1));
    let mut shared = shared.into_iter();
    slim.iter().map(|slim| if *slim { slim_size } else { shared.next().unwrap_or(slim_size) }).collect()
}

/// A slim column, `cells` wide (more while it glides) and `rows` high.
pub fn pane(ui: &Ui, controller: &Controller, index: usize, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let target = Target::Title(index);
    let blank = || vec![seg(" ".repeat(cells), C::Gray)];
    let mut pane = vec![aim(title(ui, controller, index, cells), target), aim(blank(), target)];
    let body = rows.saturating_sub(2);
    let block = block(ui, controller, index, body);
    // Every strip's block starts on the same row, a share of the way down, whatever its name's length.
    let top = (body / TOP_SHARE).min(body.saturating_sub(block.len()));
    pane.extend((0..top).map(|_| aim(blank(), target)));
    for line in block.into_iter().take(body) {
        let left = cells.saturating_sub(width(&line)) / 2;
        let mut row = vec![seg(" ".repeat(left), C::Gray)];
        row.extend(line);
        pane.push(aim(super::columns::fit(row, cells), target));
    }
    pane.resize_with(rows, || aim(blank(), target));
    pane.truncate(rows);
    pane
}

/// The title row: the app's icon in its chip (the focus marker before it), then the rule.
fn title(ui: &Ui, controller: &Controller, index: usize, cells: usize) -> Vec<Seg> {
    let app = &controller.apps[index];
    let focused = index == ui.focus;
    let tone = super::columns::tone(ui, controller, index);
    let (fg, bg) = if ui.motion.title_lit(index, ui.now) {
        (C::Black, C::White)
    } else if tone == C::DarkGray {
        (C::White, tone)
    } else {
        (C::Black, tone)
    };
    let marker = if focused { "▸" } else { "" };
    let icon = icons::app(ui.nerd, app, controller.framework(&app.key));
    let mut segs = vec![on(format!(" {marker}{icon} "), fg, bg)];
    let rule = if focused { "━" } else { "─" };
    let length = cells.saturating_sub(width(&segs) + 1);
    let mut line = seg(format!(" {}", rule.repeat(length)), super::crashes::border(ui, controller, index));
    if focused {
        (line.fg, line.bg) = (C::FocusText, Some(C::FocusBack));
    }
    segs.push(line);
    super::columns::fit(segs, cells)
}

/// The block in the middle: the icon, the name down the strip, the state and the port; the focused one's key that
/// starts it. Short of rows, the key goes first, then the gaps, then the name's end (`…`), then the name.
fn block(ui: &Ui, controller: &Controller, index: usize, rows: usize) -> Vec<Vec<Seg>> {
    let app = &controller.apps[index];
    let key = &app.key;
    let focused = index == ui.focus;
    let icon = vec![seg(icons::app(ui.nerd, app, controller.framework(key)), C::Gray)];
    let mut tail = vec![state(ui, controller, key)];
    tail.extend(controller.port(key).map(|port| vec![seg(format!(":{port}"), C::DarkGray)]));
    let mut start = super::seg::keycaps("u", C::Black, C::Gray);
    start.push(seg(" start", C::DarkGray));
    let letters: Vec<&str> = app.name.graphemes(true).collect();
    for (gaps, with_key) in [(true, focused), (true, false), (false, false)] {
        let fixed = 1 + tail.len() + if gaps { GAPS } else { 0 } + if with_key { KEY_ROWS } else { 0 };
        let Some(room) = rows.checked_sub(fixed).filter(|room| *room > 0) else { continue };
        let mut name: Vec<String> = letters.iter().take(room).map(|letter| letter.to_string()).collect();
        if letters.len() > room
            && let Some(last) = name.last_mut()
        {
            *last = "…".to_string();
        }
        let gap = || if gaps { vec![Vec::new()] } else { Vec::new() };
        let mut lines = vec![icon.clone()];
        lines.extend(gap());
        lines.extend(name.into_iter().map(|letter| vec![seg(letter, if focused { C::White } else { C::Gray })]));
        lines.extend(gap());
        lines.extend(tail.clone());
        if with_key {
            lines.extend([Vec::new(), start.clone()]);
        }
        return lines;
    }
    let mut lines = vec![icon];
    lines.extend(tail);
    lines
}

/// The state, short: stopped, or on its way when it waits its turn to build and start.
fn state(ui: &Ui, controller: &Controller, key: &str) -> Vec<Seg> {
    if controller.build_queue.iter().any(|queued| queued == key) {
        let frame = if ui.reduced_motion { "●" } else { super::columns::spinner(ui) };
        return vec![seg(format!("{frame} start…"), C::Yellow)];
    }
    vec![seg(format!("{} stopped", icons::icon(ui.nerd, Icon::Stopped)), C::DarkGray)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slim_ones_take_their_cells_and_the_others_share_the_rest() {
        let share = |keys: &[usize], total: usize, _: usize| vec![total / keys.len(); keys.len()];
        let sizes = sizes(&[0, 1, 2], &[false, true, false], 100, CELLS, share);
        assert_eq!(sizes, vec![45, CELLS, 45]);
    }
}
