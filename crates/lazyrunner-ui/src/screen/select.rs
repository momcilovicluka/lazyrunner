//! Text selected with the mouse in a column: a drag over its output copies what it covers as it's let go, and only that
//! – no border, no neighbour's text, no gutter - a wrapped line in one piece. It goes by the text, not by the screen:
//! what's selected stays selected as lines come, and the column holds still until it's over. A drag past the column's
//! top or bottom scrolls it; `Esc` lets go without copying.

use std::time::{Duration, Instant};

use lazyrunner_core::config::Toggle;
use lazyrunner_core::output::ColumnView;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::app::AppState;
use lazyrunner_core::run::compose;
use lazyrunner_core::run::entries::Entry;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::motion::COPY_FLASH;
use super::mouse::{Hit, Target};
use super::seg::{self, Seg};
use super::theme::C;
use super::{Ui, columns, copy, keys};

/// How far a pressed pointer moves along its row before it selects: a click with a shaky hand copies nothing.
const DRAG_CELLS: u16 = 2;
/// A pointer a row past the column's edge scrolls it a line this often, further out faster, up to so many rows.
const SCROLL_EVERY: Duration = Duration::from_millis(60);
const SCROLL_FASTEST: u16 = 8;

/// A place in a column's output: a line's number and a byte in it.
type Place = (u64, usize);

/// What a piece of a column's row was drawn from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A line's text from byte `at`; `end` is where its row's part of the line ends (all of it, when it's cut short).
    Text { line: u64, at: usize, end: usize },
    /// An entry told in other words (an SQL command on one row): it's selected as a whole, by its lines.
    Entry { first: u64, last: u64 },
}

impl Source {
    /// The source of what's `bytes` further in the same piece.
    pub fn later(self, bytes: usize) -> Self {
        match self {
            Self::Text { line, at, end } => Self::Text { line, at: at + bytes, end },
            Self::Entry { .. } => self,
        }
    }
}

/// What the pointer is on: a character, from its first byte to past its last - or no character's width, beside a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Spot {
    from: Place,
    to: Place,
}

impl Spot {
    fn beside(place: Place) -> Self {
        Self { from: place, to: place }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// The button is down where text is: a click, unless the pointer moves.
    Pressed,
    Dragging,
    /// Let go and copied, lit a moment.
    Copied(Instant),
}

/// What's being selected, in one column.
#[derive(Clone, Debug)]
pub struct Selection {
    column: usize,
    /// Where the button went down, and where the pointer is.
    pressed: (u16, u16),
    pointer: (u16, u16),
    anchor: Spot,
    head: Spot,
    stage: Stage,
    /// When it last scrolled for a pointer past its edge.
    scrolled: Instant,
}

impl Selection {
    /// What's covered, whichever way the drag went.
    fn range(&self) -> (Place, Place) {
        (self.anchor.from.min(self.head.from), self.anchor.to.max(self.head.to))
    }
}

/// `segs`, drawn from line `line` one after the other from its byte `from` on, know where they're from.
pub fn sourced(segs: Vec<Seg>, line: u64, from: usize, end: usize) -> Vec<Seg> {
    let mut at = from;
    segs.into_iter()
        .map(|part| {
            let source = Some(Source::Text { line, at, end });
            at += part.text.len();
            Seg { source, ..part }
        })
        .collect()
}

/// A parsed entry's message, drawn as `segs`: from the line that says it, else from the entry as a whole.
pub fn from_message(segs: Vec<Seg>, state: &AppState, entry: &Entry) -> Vec<Seg> {
    let said = message_line(state, entry).filter(|_| entry.sql.is_none());
    let Some((line, text)) = said.and_then(|line| Some((line, line_text(state, line)?.trim_end()))) else {
        let source = Some(Source::Entry { first: *block(state, entry).start(), last: entry.last });
        return segs.into_iter().map(|part| Seg { source, ..part }).collect();
    };
    sourced(segs, line, text.len() - entry.message.len(), text.len())
}

fn line_text(state: &AppState, number: u64) -> Option<&str> {
    let position = state.output.position_of(number)?;
    state.output.at(position).map(|line| line.text.as_str())
}

/// The line `entry`'s message is on: of one that repeats, its newest.
fn message_line(state: &AppState, entry: &Entry) -> Option<u64> {
    let says = |number: &u64| line_text(state, *number).is_some_and(|text| text.trim_end().ends_with(&entry.message));
    if entry.message.is_empty() {
        return None;
    }
    let mut lines = entry.first..=entry.last;
    if entry.repeats > 1 { lines.rev().find(says) } else { lines.find(says) }
}

/// The lines an entry stands for: all of it, or of one that repeats the newest time it came.
fn block(state: &AppState, entry: &Entry) -> std::ops::RangeInclusive<u64> {
    let newest = message_line(state, entry).filter(|_| entry.repeats > 1).map(|line| {
        // Under a header of its own that line is above it.
        let under = entry.category.is_some() && line_text(state, line).is_some_and(|text| text.starts_with(' '));
        line.saturating_sub(u64::from(under)).max(entry.first)
    });
    newest.unwrap_or(entry.first)..=entry.last
}

/// The column a text is in, by what it's a target for.
fn column_of(target: Target) -> Option<usize> {
    match target {
        Target::Output(column) | Target::Link { column, .. } => Some(column),
        _ => None,
    }
}

/// The pieces of `column`'s text in the last frame, as they were drawn.
fn texts(ui: &Ui, column: usize) -> impl Iterator<Item = (&Hit, Source)> {
    ui.hits.iter().filter(move |hit| column_of(hit.target) == Some(column)).filter_map(|hit| Some((hit, hit.source?)))
}

/// The character of `state`'s text the pointer is on; past a row's end that end, over the text its start and under it
/// its end. None: the column shows no text.
fn spot(ui: &Ui, state: &AppState, column: usize, (x, y): (u16, u16)) -> Option<Spot> {
    let start = |source: Source| match source {
        Source::Text { line, at, .. } => (line, at),
        Source::Entry { first, .. } => (first, 0),
    };
    let end = |source: Source| match source {
        Source::Text { line, end, .. } => (line, end),
        Source::Entry { last, .. } => (last, line_text(state, last).map_or(0, str::len)),
    };
    let row = texts(ui, column).filter(|(hit, _)| hit.y <= y).map(|(hit, _)| hit.y).max();
    let Some(row) = row else {
        let top = texts(ui, column).min_by_key(|(hit, _)| (hit.y, hit.x))?;
        return Some(Spot::beside(start(top.1)));
    };
    let on_row = || texts(ui, column).filter(move |(hit, _)| hit.y == row);
    let (last, last_source) = on_row().max_by_key(|(hit, _)| hit.x)?;
    if row < y || x >= last.x.saturating_add(last.width) {
        return Some(Spot::beside(end(last_source)));
    }
    let Some((hit, source)) = on_row().filter(|(hit, _)| hit.x <= x).max_by_key(|(hit, _)| hit.x) else {
        let (_, first) = on_row().min_by_key(|(hit, _)| hit.x)?;
        return Some(Spot::beside(start(first)));
    };
    let Source::Text { line, at, end: row_end } = source else {
        return Some(Spot { from: start(source), to: end(source) });
    };
    let (from, to) = character(line_text(state, line)?, at, usize::from(x - hit.x));
    Some(Spot { from: (line, from.min(row_end)), to: (line, to.min(row_end)) })
}

/// The character `cells` cells after byte `at` of `text`: its first byte, and the one past it.
fn character(text: &str, at: usize, cells: usize) -> (usize, usize) {
    let mut used = 0;
    for (byte, grapheme) in text.get(at..).unwrap_or_default().grapheme_indices(true) {
        used += grapheme.width();
        if used > cells {
            return (at + byte, at + byte + grapheme.len());
        }
    }
    (text.len(), text.len())
}

/// The button went down at a cell: text there may be the start of a selection. What was selected is let go.
pub fn press(ui: &mut Ui, controller: &mut Controller, target: Option<Target>, at: (u16, u16), modified: bool) {
    cancel(ui, controller);
    let boxed = ui.overlay.is_some() || ui.picker.is_some();
    // A link a plain click opens did just that.
    let opened = matches!(target, Some(Target::Link { .. })) && !controller.setting(Toggle::LinksOnAltClick);
    let Some(column) = target.and_then(column_of).filter(|_| !boxed && !opened && !modified) else { return };
    let Some(anchor) = controller.states.get(column).and_then(|state| spot(ui, state, column, at)) else { return };
    ui.selection = Some(Selection {
        column,
        pressed: at,
        pointer: at,
        anchor,
        head: anchor,
        stage: Stage::Pressed,
        scrolled: ui.now,
    });
}

/// The pointer moved with the button down: whether that's a selection's, and changed it.
pub fn drag(ui: &mut Ui, controller: &mut Controller, at: (u16, u16)) -> bool {
    let now = ui.now;
    let Some(selection) = &mut ui.selection else { return false };
    let Some(state) = controller.states.get_mut(selection.column) else { return false };
    match selection.stage {
        Stage::Copied(_) => return false,
        Stage::Pressed if at.1 == selection.pressed.1 && at.0.abs_diff(selection.pressed.0) < DRAG_CELLS => {
            return false;
        }
        Stage::Pressed => {
            (selection.stage, selection.scrolled) = (Stage::Dragging, now);
            state.hold();
            ui.last_click = None;
        }
        Stage::Dragging => {}
    }
    selection.pointer = at;
    reach(ui, controller);
    true
}

/// The selection reaches to what the pointer is on now.
fn reach(ui: &mut Ui, controller: &Controller) {
    let Some((column, pointer)) = ui.selection.as_ref().map(|selection| (selection.column, selection.pointer)) else {
        return;
    };
    let head = controller.states.get(column).and_then(|state| spot(ui, state, column, pointer));
    if let (Some(selection), Some(head)) = (&mut ui.selection, head) {
        selection.head = head;
    }
}

/// Whether a drag is selecting now.
pub fn dragging(ui: &Ui) -> bool {
    ui.selection.as_ref().is_some_and(|selection| selection.stage == Stage::Dragging)
}

/// Whether `column` holds still for a selection.
pub fn holds(ui: &Ui, column: usize) -> bool {
    ui.selection.as_ref().is_some_and(|selection| selection.column == column && selection.stage != Stage::Pressed)
}

/// The button is up: what's selected is copied. False: nothing was.
pub fn release(ui: &mut Ui, controller: &mut Controller) -> bool {
    if !dragging(ui) {
        ui.selection.take_if(|selection| selection.stage == Stage::Pressed);
        return false;
    }
    reach(ui, controller);
    let Some(selection) = &mut ui.selection else { return false };
    let column = selection.column;
    let (Some(app), Some(state)) = (controller.apps.get(column), controller.states.get(column)) else { return false };
    let range = selection.range();
    selection.stage = Stage::Copied(ui.now);
    let lines = lines(ui, state, column, controller, range);
    let what = match lines.as_slice() {
        [] => return cancel(ui, controller),
        [line] => match line.graphemes(true).count() {
            1 => format!("1 character from {}", app.name),
            count => format!("{count} characters from {}", app.name),
        },
        lines => format!("{} lines from {}", lines.len(), app.name),
    };
    copy::put(ui.clipboard, controller, &lines.join(copy::NEWLINE), &what);
    true
}

/// What's selected, a string a line: of the lines the column shows, each from its text's start - a compose service's
/// without its name, which is in the gutter - but the first and the last, from and to where the drag was.
fn lines(ui: &Ui, state: &AppState, column: usize, controller: &Controller, (from, to): (Place, Place)) -> Vec<String> {
    let prefix = |text: &str| prefix(controller, column, text);
    let piece = |number: u64| {
        let text = line_text(state, number).filter(|_| (from.0..=to.0).contains(&number))?;
        let start = if number == from.0 { from.1 } else { prefix(text) };
        let end = if number == to.0 { to.1.min(text.len()) } else { text.len() };
        Some(text.get(start..end).unwrap_or_default().to_string())
    };
    let shown = columns::shown_lines(state, ui.search.as_ref());
    let numbers = shown.iter().flat_map(|item| match item.entry {
        Some(entry) => block(state, entry),
        None => {
            let number = state.output.number_at(item.position);
            number..=number
        }
    });
    let mut lines: Vec<String> = numbers.filter_map(piece).collect();
    // The drag began past a line's end, or ended before the next one's start: nothing of that line.
    let kept = lines.iter().rposition(|line| !line.is_empty()).map_or(0, |last| last + 1);
    lines.truncate(kept);
    let empty = lines.iter().take_while(|line| line.is_empty()).count();
    lines.split_off(empty)
}

/// Where the text a row shows of a line starts: after its compose service's name, in a raw column.
fn prefix(controller: &Controller, column: usize, text: &str) -> usize {
    let composed = controller.apps[column].command().is_some_and(|command| command.compose.is_some());
    let split = compose::split_line(text).filter(|_| composed && controller.states[column].view == ColumnView::Raw);
    split.map_or(0, |(_, rest)| text.len() - rest.len())
}

/// Lets go of what's selected; the column that held still for it follows its newest line again. Whether there was any.
pub fn cancel(ui: &mut Ui, controller: &mut Controller) -> bool {
    let Some(selection) = ui.selection.take() else { return false };
    if selection.stage != Stage::Pressed
        && let Some(state) = controller.states.get_mut(selection.column)
    {
        state.let_go();
    }
    true
}

/// Before a frame: a pointer held past the column's top or bottom scrolls it, and what was copied goes out.
pub fn step(ui: &mut Ui, controller: &mut Controller) {
    let Some(selection) = &ui.selection else { return };
    match selection.stage {
        Stage::Pressed => {}
        Stage::Copied(at) if ui.now.saturating_duration_since(at) < COPY_FLASH => {}
        Stage::Copied(_) => {
            cancel(ui, controller);
        }
        Stage::Dragging => {
            let elsewhere = ui.overlay.is_some() || ui.picker.is_some() || ui.follow.on;
            if elsewhere || !controller.setting(Toggle::Mouse) {
                cancel(ui, controller);
                return;
            }
            scroll(ui, controller);
            reach(ui, controller);
        }
    }
}

fn scroll(ui: &mut Ui, controller: &mut Controller) {
    let now = ui.now;
    let Some(selection) = &ui.selection else { return };
    let (column, y, since) = (selection.column, selection.pointer.1, selection.scrolled);
    let rows = || texts(ui, column).map(|(hit, _)| hit.y);
    let (Some(top), Some(bottom)) = (rows().min(), rows().max()) else { return };
    let past = top.saturating_sub(y).max(y.saturating_sub(bottom)).min(SCROLL_FASTEST);
    if past == 0 || (y < top && shows_oldest(ui, controller, column, top)) {
        if let Some(selection) = &mut ui.selection {
            selection.scrolled = now;
        }
        return;
    }
    let every = SCROLL_EVERY / u32::from(past);
    let lines = (now.saturating_duration_since(since).as_micros() / every.as_micros()) as u32;
    if lines == 0 {
        return;
    }
    let direction = if y < top { 1 } else { -1 };
    keys::scroll_column(controller, column, direction * lines as isize, ui.search.as_ref());
    if let Some(selection) = &mut ui.selection {
        selection.scrolled = since + every * lines;
    }
}

/// Whether the oldest line `column` has to show starts on its top row, `top`: there's nothing more to scroll to.
fn shows_oldest(ui: &Ui, controller: &Controller, column: usize, top: u16) -> bool {
    let state = &controller.states[column];
    let shown = columns::shown_lines(state, ui.search.as_ref());
    let Some(oldest) = shown.first() else { return true };
    let first = match oldest.entry {
        Some(entry) => message_line(state, entry).unwrap_or(entry.first),
        None => state.output.number_at(oldest.position),
    };
    let begins = |at: usize| oldest.entry.is_some() || at <= prefix(controller, column, &oldest.line.text);
    texts(ui, column).filter(|(hit, _)| hit.y == top).any(|(_, source)| match source {
        Source::Text { line, at, .. } => line < first || (line == first && begins(at)),
        Source::Entry { first: from, .. } => from <= first,
    })
}

/// Whether the next frame differs: a drag goes on, or what was copied is lit.
pub fn animating(ui: &Ui) -> bool {
    ui.selection.as_ref().is_some_and(|selection| selection.stage != Stage::Pressed)
}

/// What's selected in `column`, on its rows: in the selection's colours, and as it's copied in those of what `y` copies.
pub fn paint(ui: &Ui, column: usize, rows: &mut [Vec<Seg>]) {
    let Some(selection) = ui.selection.as_ref().filter(|_| holds(ui, column)) else { return };
    let (fg, bg) = match selection.stage {
        Stage::Copied(_) => (C::Black, C::Cyan),
        _ => (C::FocusText, C::FocusBack),
    };
    let (from, to) = selection.range();
    for row in rows {
        *row = std::mem::take(row).into_iter().flat_map(|part| painted(part, (from, to), (fg, bg))).collect();
    }
}

fn painted(part: Seg, (from, to): (Place, Place), colors: (C, C)) -> Vec<Seg> {
    match part.source {
        _ if part.text.is_empty() => vec![part],
        None => vec![part],
        Some(Source::Text { line, at, end }) => {
            seg::lit(&part, |byte, _| at + byte < end && (from..to).contains(&(line, at + byte)), colors)
        }
        Some(Source::Entry { first, last }) => seg::lit(&part, |_, _| from.0 <= last && to.0 >= first, colors),
    }
}
