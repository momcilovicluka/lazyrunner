//! Segments: runs of text in one colour, as the PowerShell version builds every row. A row is a list of segments,
//! cut to the width it has.

use ratatui::buffer::Buffer;
use ratatui::style::{Modifier, Style};
use serde_json::Value;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::mouse::{Hit, Target};
use super::select::Source;
use super::theme::{C, Theme};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seg {
    pub text: String,
    pub fg: C,
    pub bg: Option<C>,
    /// A style of its own instead of the theme's for `fg` / `bg` (the theme picker's swatches show other themes).
    pub style: Option<Style>,
    /// What a click there means (drawing records where it landed).
    pub target: Option<Target>,
    /// Underlined: a link.
    pub underline: bool,
    /// Struck through: a row on its way out.
    pub strike: bool,
    /// The output it was drawn from, for what the mouse selects.
    pub source: Option<Source>,
}

impl Seg {
    pub fn at(mut self, target: Target) -> Self {
        self.target = Some(target);
        self
    }
}

pub fn seg(text: impl Into<String>, fg: C) -> Seg {
    Seg { text: text.into(), fg, bg: None, style: None, target: None, underline: false, strike: false, source: None }
}

/// A key as keycaps: each part of it (", f", "i c") a pill, a space between them.
pub fn keycaps(key: &str, fg: C, bg: C) -> Vec<Seg> {
    let mut caps = Vec::new();
    for part in key.split(' ').filter(|part| !part.is_empty()) {
        if !caps.is_empty() {
            caps.push(seg(" ", fg));
        }
        caps.push(on(format!(" {part} "), fg, bg));
    }
    caps
}

pub fn on(text: impl Into<String>, fg: C, bg: C) -> Seg {
    Seg {
        text: text.into(),
        fg,
        bg: Some(bg),
        style: None,
        target: None,
        underline: false,
        strike: false,
        source: None,
    }
}

/// Text in a style of its own, whatever theme is showing.
pub fn styled(text: impl Into<String>, style: Style) -> Seg {
    Seg {
        text: text.into(),
        fg: C::Gray,
        bg: None,
        style: Some(style),
        target: None,
        underline: false,
        strike: false,
        source: None,
    }
}

/// The row's segments that have no target yet get this one.
pub fn aim(segs: Vec<Seg>, target: Target) -> Vec<Seg> {
    segs.into_iter().map(|seg| if seg.target.is_some() { seg } else { seg.at(target) }).collect()
}

/// The cells a row takes.
pub fn width(segs: &[Seg]) -> usize {
    segs.iter().map(|seg| seg.text.width()).sum()
}

/// The first `cells` cells of `text`.
/// `segs` on as many rows as they need (at most `most`), broken between words - each word in its segment's colour -
/// the rows after the first indented by `indent` cells; past `most` the last row ends with `…`.
pub fn wrap(segs: &[Seg], cells: usize, indent: usize, most: usize) -> Vec<Vec<Seg>> {
    let mut rows: Vec<Vec<Seg>> = vec![Vec::new()];
    let mut used = 0;
    let pieces = segs.iter().flat_map(|part| words(&part.text).into_iter().map(move |word| (word, part)));
    for (word, part) in pieces {
        let needs = word.trim_end().width();
        if used > 0 && used + needs > cells {
            let mut row = Vec::new();
            if indent > 0 {
                row.push(Seg { text: " ".repeat(indent), ..part.clone() });
            }
            rows.push(row);
            used = indent;
        }
        let word = if used == indent && rows.len() > 1 { word.trim_start().to_string() } else { word };
        let word = if word.width() > cells.saturating_sub(used) && used <= indent {
            take_cells(&word, cells.saturating_sub(used))
        } else {
            word
        };
        used += word.width();
        if let Some(row) = rows.last_mut() {
            row.push(Seg { text: word, ..part.clone() });
        }
    }
    if rows.len() > most {
        rows.truncate(most);
        if let Some(row) = rows.last_mut() {
            let text: String = row.iter().map(|part| part.text.as_str()).collect();
            let kept = take_cells(&text, cells.saturating_sub(1));
            let template = row.last().cloned().unwrap_or_else(|| seg("", C::Gray));
            *row = vec![Seg { text: format!("{kept}…"), ..template }];
        }
    }
    rows
}

/// A text's words, each with the spaces after it (the spaces before the first word with it).
fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut spaces = false;
    for c in text.chars() {
        if c != ' ' && spaces && !word.trim().is_empty() {
            words.push(std::mem::take(&mut word));
        }
        spaces = c == ' ';
        word.push(c);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

pub fn take_cells(text: &str, cells: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for grapheme in text.graphemes(true) {
        let w = grapheme.width();
        if used + w > cells {
            break;
        }
        used += w;
        out.push_str(grapheme);
    }
    out
}

/// `segs` with the cells `from..to` drawn in `fg` on `bg`: a band, sweeping across a row, say.
pub fn band(segs: Vec<Seg>, from: usize, to: usize, fg: C, bg: C) -> Vec<Seg> {
    let mut at = 0;
    let mut inside = |_: usize, grapheme: &str| {
        let inside = (from..to).contains(&at);
        at += grapheme.width();
        inside
    };
    segs.iter().flat_map(|part| lit(part, &mut inside, (fg, bg))).collect()
}

/// `part` with its characters that are `inside` - by their first byte in it, and themselves - in `colors` (a foreground
/// and a background).
pub fn lit(part: &Seg, mut inside: impl FnMut(usize, &str) -> bool, (fg, bg): (C, C)) -> Vec<Seg> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut was = None;
    let piece = |from: usize, to: usize, lit: bool| {
        let source = part.source.map(|source| source.later(from));
        let plain = Seg { text: part.text[from..to].to_string(), source, ..part.clone() };
        if lit { Seg { fg, bg: Some(bg), style: None, ..plain } } else { plain }
    };
    for (at, grapheme) in part.text.grapheme_indices(true) {
        let now = inside(at, grapheme);
        if let Some(was) = was.filter(|was| *was != now) {
            out.push(piece(from, at, was));
            from = at;
        }
        was = Some(now);
    }
    out.extend(was.map(|was| piece(from, part.text.len(), was)));
    out
}

/// The part of a row from cell `from` up to cell `to` (a wide character across either edge left out).
pub fn cells(segs: &[Seg], from: usize, to: usize) -> Vec<Seg> {
    let mut out = Vec::new();
    let mut at = 0;
    for part in segs {
        let mut text = String::new();
        let mut skipped = 0;
        for grapheme in part.text.graphemes(true) {
            let cells = grapheme.width();
            if at >= from && at + cells <= to {
                text.push_str(grapheme);
            } else if text.is_empty() {
                skipped += grapheme.len();
            }
            at += cells;
        }
        if !text.is_empty() {
            out.push(Seg { text, source: part.source.map(|source| source.later(skipped)), ..part.clone() });
        }
    }
    out
}

/// `over` drawn on `under`: from its first cell that isn't a space - the spaces before it let `under` show - to its
/// end, `under` on either side. An empty `over` leaves `under` as it is.
pub fn splice(under: Vec<Seg>, over: Vec<Seg>) -> Vec<Seg> {
    let text: String = over.iter().map(|part| part.text.as_str()).collect();
    let end = text.width();
    let margin = end - text.trim_start_matches(' ').width();
    if margin == end {
        return under;
    }
    let mut row = cells(&under, 0, margin);
    let short = margin.saturating_sub(width(&row));
    if short > 0 {
        row.push(seg(" ".repeat(short), C::Gray));
    }
    row.extend(cells(&over, margin, end));
    row.extend(cells(&under, end, usize::MAX));
    row
}

/// A row behind a box: grey, without its backgrounds, nothing in it to click.
pub fn dim(segs: Vec<Seg>) -> Vec<Seg> {
    segs.into_iter()
        .map(|part| Seg {
            fg: C::DarkGray,
            bg: None,
            style: None,
            target: None,
            underline: false,
            strike: false,
            ..part
        })
        .collect()
}

/// The cells a sweep's band lights.
pub const SWEEP_BAND: usize = 6;

/// `segs` with a band `through` (0 to 1) of its way across `cells`, lit `fg` on `bg`: a sweep, once across a row.
pub fn sweep(segs: Vec<Seg>, through: f64, cells: usize, fg: C, bg: C) -> Vec<Seg> {
    let at = (through.clamp(0.0, 1.0) * (cells + SWEEP_BAND) as f64) as usize;
    band(segs, at.saturating_sub(SWEEP_BAND), at, fg, bg)
}

/// `text` on `left`'s background for `share` (0 to 1) of it from the left and on `right`'s for the rest (each a
/// foreground and a background), the edge between them an eighth block - `left`'s background drawn on `right`'s - so it
/// moves an eighth of a cell at a time.
pub fn fill(text: &str, share: f64, left: (C, C), right: (C, C)) -> Vec<Seg> {
    let cells = text.width();
    let eighths = (share.clamp(0.0, 1.0) * (cells * EIGHTHS.len()) as f64).round() as usize;
    let (whole, part) = (eighths / EIGHTHS.len(), eighths % EIGHTHS.len());
    let filled = take_cells(text, whole);
    let rest = &text[filled.len()..];
    let mut segs = vec![on(filled, left.0, left.1)];
    match rest.graphemes(true).next().filter(|_| part > 0) {
        Some(edge) => {
            segs.push(on(eighth(part).repeat(edge.width().max(1)), left.1, right.1));
            segs.push(on(&rest[edge.len()..], right.0, right.1));
        }
        None => segs.push(on(rest, right.0, right.1)),
    }
    segs.into_iter().filter(|part| !part.text.is_empty()).collect()
}

/// A segment on the selection bar: on `C::FocusBack`, its plain text (grey, dim or white) in `C::FocusText`; one on
/// a background of its own (a keycap, a tag) keeps it, and every other colour - a red status, a slow time - stays.
pub fn focus_seg(part: Seg) -> Seg {
    if part.bg.is_some() {
        return part;
    }
    let fg = if matches!(part.fg, C::Gray | C::DarkGray | C::White) { C::FocusText } else { part.fg };
    Seg { fg, bg: Some(C::FocusBack), ..part }
}

/// A row on the selection bar, padded to `cells`: every segment `focus_seg`ed, so it keeps what its colours mean.
pub fn focus_row(segs: Vec<Seg>, cells: usize) -> Vec<Seg> {
    let room = cells.saturating_sub(width(&segs));
    let padding = (room > 0).then(|| seg(" ".repeat(room), C::Gray));
    segs.into_iter().chain(padding).map(focus_seg).collect()
}

/// The blocks that fill a cell from its left an eighth at a time: `EIGHTHS[n - 1]` is `n` eighths.
pub const EIGHTHS: [&str; 8] = ["▏", "▎", "▍", "▌", "▋", "▊", "▉", "█"];
/// A gauge's cell reached, and one it leaves empty.
const BEAD: &str = "▰";
const TRACK: &str = "▱";

/// A cell `filled` eighths full: a space for none, a whole block from eight.
pub fn eighth(filled: usize) -> &'static str {
    match filled {
        0 => " ",
        filled => EIGHTHS[filled.min(EIGHTHS.len()) - 1],
    }
}

/// `share` (0 to 1) of `cells` cells in eighth blocks, to the nearest eighth, padded with spaces to `cells`.
pub fn eighths(share: f64, cells: usize) -> String {
    let filled = (share.clamp(0.0, 1.0) * (cells * EIGHTHS.len()) as f64).round() as usize;
    (0..cells).map(|cell| eighth(filled.saturating_sub(cell * EIGHTHS.len()))).collect()
}

/// `share` (0 to 1) of `cells` small rectangles, `▰▰▰▱▱`: the whole cells reached, and the track after them. Its
/// cells are as small as the track's, so a gauge reads as one row of beads rather than a block beside them.
pub fn gauge(share: f64, cells: usize) -> (String, String) {
    let reached = if share.is_nan() { 0.0 } else { share.clamp(0.0, 1.0) * cells as f64 };
    let filled = (reached.floor() as usize).min(cells);
    (BEAD.repeat(filled), TRACK.repeat(cells - filled))
}

/// A bead for each of `total` things, the `done` ones filled, packed together: `▰▰▰▱` is 3 of 4. With more things than
/// `room`, the share of `room` beads (`gauge`), so a bar never runs wider than its place.
pub fn beads(done: usize, total: usize, room: usize) -> (String, String) {
    if total > room {
        return gauge(done as f64 / total as f64, room);
    }
    let done = done.min(total);
    (BEAD.repeat(done), TRACK.repeat(total - done))
}

/// `text` padded with spaces (or cut) to exactly `cells` cells.
pub fn pad(text: &str, cells: usize) -> String {
    let cut = take_cells(text, cells);
    let room = cells.saturating_sub(cut.width());
    format!("{cut}{}", " ".repeat(room))
}

/// Cuts a row to `cells`, ending in … when something was cut off.
pub fn limit(segs: &[Seg], cells: usize) -> Vec<Seg> {
    if width(segs) <= cells {
        return segs.to_vec();
    }
    let mut out = Vec::new();
    let mut used = 0;
    for seg in segs {
        let room = cells.saturating_sub(used);
        if room == 0 {
            break;
        }
        let text =
            if seg.text.width() <= room { seg.text.clone() } else { format!("{}…", take_cells(&seg.text, room - 1)) };
        used += text.width();
        out.push(Seg { text, ..seg.clone() });
    }
    out
}

/// Draws a row at (x, y), cut to `cells`; where segments with a target landed goes to `hits`.
/// What the pointer touches: what it's over (lit up), and what was just clicked (shown pressed).
#[derive(Clone, Copy, Debug, Default)]
pub struct Touch {
    pub hover: Option<Target>,
    pub pressed: Option<Target>,
}

/// Whether a target is something to click (a title, an item, a link…), not the background of a box or a column.
fn clickable(target: Target) -> bool {
    !matches!(target, Target::Box | Target::Output(_))
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    cells: u16,
    segs: &[Seg],
    theme: &Theme,
    hits: &mut Vec<Hit>,
    touch: Touch,
) {
    let right = x.saturating_add(cells).min(buf.area.right());
    if y >= buf.area.bottom() {
        return;
    }
    let mut cx = x;
    for seg in segs {
        if cx >= right {
            break;
        }
        if seg.text.is_empty() {
            // An empty line of the output has no cell, but it can be selected.
            let empty = seg.target.filter(|_| seg.source.is_some());
            hits.extend(empty.map(|target| Hit { x: cx, y, width: 0, target, source: seg.source }));
            continue;
        }
        let mut style = seg.style.unwrap_or_else(|| theme.style(seg.fg, seg.bg));
        if seg.underline {
            style = style.add_modifier(Modifier::UNDERLINED);
        }
        if seg.strike {
            style = style.add_modifier(Modifier::CROSSED_OUT);
        }
        if let Some(target) = seg.target.filter(|target| clickable(*target)) {
            if touch.pressed == Some(target) {
                style = style.add_modifier(Modifier::REVERSED);
            } else if touch.hover == Some(target) {
                style = style.add_modifier(Modifier::BOLD);
                if matches!(target, Target::Link { .. } | Target::Tests | Target::Reveal(_)) {
                    style = style.add_modifier(Modifier::UNDERLINED);
                }
            }
        }
        let (next, _) = buf.set_stringn(cx, y, &seg.text, usize::from(right - cx), style);
        if let Some(target) = seg.target {
            hits.push(Hit { x: cx, y, width: next.saturating_sub(cx), target, source: seg.source });
        }
        cx = next;
    }
}

/// A JSON value as text (a string as it is, anything else as JSON).
pub fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// How fast a selected row too long for its box scrolls sideways, and how long it rests at either end.
const MARQUEE_CELLS_PER_SECOND: f64 = 10.0;
const MARQUEE_REST: f64 = 1.2;

/// `text` in exactly `cells`: as it is when it fits; otherwise `seconds` into scrolling sideways through it - resting
/// at its start, moving along to its end, resting there, then from the start again.
pub fn marquee(text: &str, cells: usize, seconds: f64) -> String {
    let overflow = text.width().saturating_sub(cells);
    if overflow == 0 {
        return pad(text, cells);
    }
    let travel = overflow as f64 / MARQUEE_CELLS_PER_SECOND;
    let at = seconds % (2.0 * MARQUEE_REST + travel);
    let offset = (((at - MARQUEE_REST).max(0.0) * MARQUEE_CELLS_PER_SECOND) as usize).min(overflow);
    let mut skipped = 0;
    let rest: String = text
        .graphemes(true)
        .skip_while(|grapheme| {
            let skip = skipped < offset;
            if skip {
                skipped += grapheme.width();
            }
            skip
        })
        .collect();
    pad(&rest, cells)
}

/// `text` in exactly `cells`, cut with … when it doesn't fit.
pub fn ellipsis(text: &str, cells: usize) -> String {
    if text.width() <= cells {
        return pad(text, cells);
    }
    format!("{}…", take_cells(text, cells.saturating_sub(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_too_long_scrolls_sideways_resting_at_both_ends() {
        let text = "abcdefghij";
        assert_eq!(marquee("short", 8, 5.0), "short   ", "a row that fits stays put");
        assert_eq!(marquee(text, 6, 0.0), "abcdef", "resting at its start");
        assert_eq!(marquee(text, 6, MARQUEE_REST + 0.25), "cdefgh", "moving along");
        assert_eq!(marquee(text, 6, MARQUEE_REST + 1.0), "efghij", "resting at its end");
        assert_eq!(marquee(text, 6, 2.0 * MARQUEE_REST + 0.5), "abcdef", "from the start again");
        assert_eq!(ellipsis(text, 6), "abcde…");
        assert_eq!(ellipsis("abc", 6), "abc   ");
    }

    #[test]
    fn a_box_row_is_drawn_over_what_is_behind_it() {
        let text = |segs: &[Seg]| segs.iter().map(|part| part.text.as_str()).collect::<String>();
        let under = vec![seg("0123456789", C::Gray).at(Target::Output(0))];
        let over = vec![seg("   ", C::Gray), seg("│ab│", C::Cyan)];
        let row = splice(dim(under.clone()), over);
        assert_eq!(text(&row), "012│ab│789");
        assert!(row.iter().all(|part| part.target.is_none()), "what's behind the box isn't clickable");
        assert_eq!(row[0].fg, C::DarkGray);
        assert_eq!(text(&splice(under.clone(), Vec::new())), "0123456789", "a row the box hasn't reached");
        assert_eq!(text(&splice(Vec::new(), vec![seg("  ", C::Gray), seg("x", C::Gray)])), "  x");
        assert_eq!(text(&cells(&[seg("ab", C::Gray), seg("cd", C::Red)], 1, 3)), "bc");
    }

    #[test]
    fn a_band_lights_its_cells_across_segments() {
        let row = vec![seg("abc", C::Gray), seg("defg", C::Red)];
        let lit = band(row, 2, 5, C::Black, C::Cyan);
        let parts: Vec<(&str, Option<C>)> = lit.iter().map(|part| (part.text.as_str(), part.bg)).collect();
        assert_eq!(parts, [("ab", None), ("c", Some(C::Cyan)), ("de", Some(C::Cyan)), ("fg", None)]);
    }

    #[test]
    fn a_fill_moves_an_eighth_of_a_cell_at_a_time() {
        let parts = |segs: Vec<Seg>| segs.into_iter().map(|part| (part.text, part.fg, part.bg)).collect::<Vec<_>>();
        assert_eq!(
            parts(fill("abcd", 0.5 + 1.0 / 32.0, (C::Black, C::Green), (C::White, C::Yellow))),
            [
                ("ab".to_string(), C::Black, Some(C::Green)),
                ("▏".to_string(), C::Green, Some(C::Yellow)),
                ("d".to_string(), C::White, Some(C::Yellow)),
            ],
            "two cells and an eighth: the third cell is the edge"
        );
        let (green, yellow) = ((C::Black, C::Green), (C::White, C::Yellow));
        assert_eq!(parts(fill("ab", 1.0, green, yellow)), [("ab".into(), C::Black, Some(C::Green))]);
        assert_eq!(parts(fill("ab", 0.0, green, yellow)), [("ab".into(), C::White, Some(C::Yellow))]);
    }

    #[test]
    fn a_sweep_crosses_the_row_once() {
        let row = || vec![seg("x".repeat(10), C::Gray)];
        let lit =
            |segs: Vec<Seg>| segs.iter().filter(|part| part.bg.is_some()).map(|part| part.text.len()).sum::<usize>();
        assert_eq!(lit(sweep(row(), 0.0, 10, C::Black, C::Green)), 0, "not in yet");
        assert_eq!(lit(sweep(row(), 0.5, 10, C::Black, C::Green)), SWEEP_BAND);
        assert_eq!(lit(sweep(row(), 1.0, 10, C::Black, C::Green)), 0, "gone off its end");
    }

    #[test]
    fn a_bar_fills_its_cells_to_the_nearest_eighth() {
        assert_eq!(eighths(0.0, 3), "   ");
        assert_eq!(eighths(1.0, 3), "███");
        assert_eq!(eighths(0.5, 3), "█▌ ", "12 of 24 eighths");
        assert_eq!(eighths(1.0 / 24.0, 3), "▏  ", "one eighth");
        assert_eq!(eighths(0.98, 2), "██", "15.7 eighths round up to a whole");
        assert_eq!(eighths(2.0, 2), "██", "more than all of it is full");
        assert_eq!(eighths(-1.0, 2), "  ");
        assert_eq!(eighths(f64::NAN, 2), "  ");
        assert_eq!(eighths(0.5, 0), "");
        assert_eq!(gauge(0.5, 4), ("▰▰".to_string(), "▱▱".to_string()));
        assert_eq!(gauge(0.3, 4), ("▰".to_string(), "▱▱▱".to_string()), "a cell is filled once it's reached");
        assert_eq!(gauge(11.0 / 12.0, 12), ("▰".repeat(11), "▱".to_string()));
        assert_eq!(gauge(1.0, 3), ("▰▰▰".to_string(), String::new()));
        assert_eq!(gauge(0.0, 3), (String::new(), "▱▱▱".to_string()));
        assert_eq!(gauge(f64::NAN, 2), (String::new(), "▱▱".to_string()));
        assert_eq!(beads(12, 12, 30), ("▰".repeat(12), String::new()), "a bead a thing");
        assert_eq!(beads(11, 12, 30), ("▰".repeat(11), "▱".to_string()), "packed, however much room");
        assert_eq!(beads(1, 2, 30), ("▰".to_string(), "▱".to_string()));
        assert_eq!(beads(5, 40, 10), ("▰".to_string(), "▱".repeat(9)), "more than there's room for: a share");
        assert_eq!(beads(0, 0, 10), (String::new(), String::new()));
    }

    #[test]
    fn a_selected_row_keeps_its_colours_on_the_bar() {
        let row = vec![seg("GET ", C::DarkGray), seg("500", C::Red), on(" NEW ", C::Black, C::Red)];
        let lit = focus_row(row, 14);
        let parts: Vec<(&str, C, Option<C>)> = lit.iter().map(|part| (part.text.as_str(), part.fg, part.bg)).collect();
        assert_eq!(
            parts,
            [
                ("GET ", C::FocusText, Some(C::FocusBack)),
                ("500", C::Red, Some(C::FocusBack)),
                (" NEW ", C::Black, Some(C::Red)),
                ("  ", C::FocusText, Some(C::FocusBack)),
            ]
        );
    }

    #[test]
    fn rows_are_cut_with_an_ellipsis() {
        let row = [seg("hello ", C::Gray), seg("world", C::Cyan)];
        assert_eq!(width(&row), 11);
        let cut = limit(&row, 8);
        assert_eq!(cut.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["hello ", "w…"]);
        assert_eq!(pad("ab", 4), "ab  ");
        assert_eq!(pad("abcdef", 3), "abc");
    }

    #[test]
    fn what_the_pointer_is_over_lights_up_and_what_was_clicked_shows_pressed() {
        let row = [seg("Orders", C::Gray).at(Target::Title(0)), seg(" box", C::Gray).at(Target::Box)];
        let theme = crate::screen::theme::Theme::no_color();
        let style_at = |touch: Touch, x: u16| {
            let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, 20, 1));
            draw(&mut buf, 0, 0, 20, &row, &theme, &mut Vec::new(), touch);
            buf[(x, 0)].modifier
        };
        let over = Touch { hover: Some(Target::Title(0)), pressed: None };
        assert!(style_at(over, 0).contains(Modifier::BOLD));
        let pressed = Touch { hover: Some(Target::Title(0)), pressed: Some(Target::Title(0)) };
        assert!(style_at(pressed, 0).contains(Modifier::REVERSED));
        let over_the_box = Touch { hover: Some(Target::Box), pressed: Some(Target::Box) };
        assert!(style_at(over_the_box, 8).is_empty(), "a box's background isn't something to click");
        assert!(style_at(Touch::default(), 0).is_empty());
    }
}
