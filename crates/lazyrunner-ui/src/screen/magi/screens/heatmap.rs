//! The heat map (`H`) in NERV mode, as 負荷分布 · LOAD FIELD: its shades the weight of a line - `┊` coolest to `║`
//! hottest, as the timeline's lanes, one a cell so two thin ones never read as a double - what happened tagged beside
//! its mark on the axis, and the picked cell in a plate with its load: 0 to 4 as its line, UNKNOWN when its time isn't
//! logged, QUIET without a request.

use std::cmp::Reverse;
use std::ops::Range;

use lazyrunner_core::run::heatmap::{Cell, Metric};
use lazyrunner_core::run::moments::Kind;
use unicode_width::UnicodeWidthStr;

use super::super::super::Ui;
use super::super::super::heatmap_paint::{SHADES, heat, shade};
use super::super::super::seg::{self, Seg, pad, seg, styled};
use super::super::super::theme::C;
use super::super::canvas::{Rgb, hue};
use super::super::nerv;
use super::{labels, plate};

const LOAD: (&str, &str) = ("負荷", "LOAD");
const UNLOGGED: (&str, &str) = ("不明", "UNKNOWN");
const QUIET: (&str, &str) = ("空白", "QUIET");
/// The shades as lines, the coolest first.
const WEIGHTS: [&str; SHADES.len()] = ["┊", "│", "┃", "║"];
/// The coolest line's colour, from the background (0) to the theme's (1): a line covers less of its cell than a shade.
const COOLEST: f64 = 0.6;
/// The plate's edges, and the cells they take beside the line in it: a margin and its sides. A narrower screen's plate
/// is open at the sides, as the line needs all of it.
const EDGE: &str = "═";
const SIDES: usize = 3;
const SIDED_FROM: usize = 100;
/// The rows the plate takes beside the line in it, and those of a longer list it has to leave in view.
const PLATE_ROWS: usize = 2;
const LIST_ROWS: usize = 6;

/// What the picked cell's requests come to: nothing asked, times nobody logged, or how many of the weights - none
/// where no request failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Load {
    Quiet,
    Unknown,
    Of(usize),
}

impl Load {
    fn of(metric: Metric, cell: Option<&Cell>, busiest: usize) -> Self {
        let Some(cell) = cell else { return Self::Quiet };
        let Some(value) = cell.value(metric) else { return Self::Unknown };
        let shade = shade(metric, value, heat(metric, value, busiest));
        Self::Of(SHADES.iter().position(|each| *each == shade).map_or(0, |at| at + 1))
    }
}

/// A shade as the weight of a line in NERV mode; any other mark, and outside it, as it is.
pub fn weight(ui: &Ui, shade: &'static str) -> &'static str {
    let at = labels(ui).and_then(|_| SHADES.iter().position(|each| *each == shade));
    at.map_or(shade, |at| WEIGHTS[at])
}

/// A cell's text, `wide` cells: its weight once in NERV mode, else its shade all over.
pub fn text(ui: &Ui, shade: &'static str, wide: usize) -> String {
    if labels(ui).is_some() { pad(weight(ui, shade), wide) } else { shade.repeat(wide) }
}

/// How far from the background the coolest cell's colour is; none outside NERV mode.
pub fn coolest(ui: &Ui) -> Option<f64> {
    labels(ui).map(|_| COOLEST)
}

/// What each weight means when the cells count requests, `busiest` of them the most in one: a weight no count takes
/// says nothing. None outside NERV mode.
pub fn counts(ui: &Ui, busiest: usize) -> Option<[Option<String>; SHADES.len()]> {
    labels(ui)?;
    let from = |level: usize| (level * busiest.max(1)).div_ceil(SHADES.len()).max(1);
    Some(std::array::from_fn(|level| match from(level + 1) {
        _ if level + 1 == SHADES.len() => Some(format!("{busiest} at most")),
        next => (next > from(level)).then(|| format!("<{next}")),
    }))
}

/// Whether a legend `cells` wide drops how long the grid covers, which the axis says too, to keep what each weight
/// means in `width`.
pub fn shortens(ui: &Ui, cells: usize, width: usize) -> bool {
    labels(ui).is_some() && cells > width
}

/// A column's mark on the axis: the moment it's for, its colour and how many more came in that column.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub kind: Kind,
    pub color: C,
    pub more: usize,
}

/// The axis' cells that tag its marks, a column each `wide` cells; no cells outside NERV mode.
pub fn tags(ui: &Ui, marks: &[Option<Mark>], wide: usize) -> Vec<Option<(char, C)>> {
    if labels(ui).is_some() { laid(marks, wide) } else { Vec::new() }
}

/// Each mark's tag after it, `RESTARTED ├`, else before it, `┤ RESTARTED `, else none: the most telling and then the
/// newest take their place first, a cell of the axis left between a tag and the next one or a mark.
fn laid(marks: &[Option<Mark>], wide: usize) -> Vec<Option<(char, C)>> {
    let cells = marks.len() * wide;
    let mut taken: Vec<bool> = (0..cells).map(|cell| marks[cell / wide].is_some()).collect();
    let mut out = vec![None; cells];
    let mut order: Vec<(usize, Mark)> =
        marks.iter().enumerate().filter_map(|(place, mark)| Some((place, (*mark)?))).collect();
    order.sort_by_key(|(place, mark)| Reverse((mark.kind, *place)));
    for (place, mark) in order {
        let more = if mark.more > 0 { format!(" +{}", mark.more) } else { String::new() };
        let word = format!("{}{more}", mark.kind.name().replace('_', " ").to_uppercase());
        let after = format!("{}{word} ├", if wide == 1 { " " } else { "" });
        let before = format!("┤ {word} ");
        let (start, next) = (place * wide, (place + 1) * wide);
        let free = |range: &Range<usize>, gap: Option<usize>| {
            taken.get(range.clone()).is_some_and(|cells| !cells.contains(&true))
                && !gap.and_then(|gap| taken.get(gap)).copied().unwrap_or(false)
        };
        let right = next..next + after.width();
        let left = start.checked_sub(before.width()).map(|from| from..start);
        let (range, text) = match left {
            _ if free(&right, Some(right.end)) => (right, after),
            Some(left) if free(&left, left.start.checked_sub(1)) => (left, before),
            _ => continue,
        };
        taken[range.clone()].fill(true);
        out[range].iter_mut().zip(text.chars()).for_each(|(cell, glyph)| *cell = Some((glyph, mark.color)));
    }
    out
}

/// The rows the picked cell's plate adds under a grid of `rows` with `room` for them; none on a short screen, where the
/// grid keeps them, and outside NERV mode.
pub fn plate_rows(ui: &Ui, room: usize, rows: usize) -> usize {
    if labels(ui).is_some() && room >= PLATE_ROWS + rows.min(LIST_ROWS) { PLATE_ROWS } else { 0 }
}

/// The cells a plate `width` wide leaves the line in it.
pub fn plate_room(width: usize) -> usize {
    if width < SIDED_FROM { width } else { width.saturating_sub(SIDES) }
}

/// The picked `cell`'s plate, `width` wide, round what's `said` of it, its load in the upper edge.
pub fn cell_plate(
    ui: &Ui,
    said: Vec<Seg>,
    (metric, cell, busiest): (Metric, Option<&Cell>, usize),
    width: usize,
) -> Vec<Vec<Seg>> {
    let labels = labels(ui).unwrap_or_default();
    let (title, color): (String, Rgb) = match Load::of(metric, cell, busiest) {
        Load::Quiet => (plate(labels, QUIET), hue::accent_dim()),
        Load::Unknown => (plate(labels, UNLOGGED), hue::accent()),
        Load::Of(level) => {
            let hot = level == WEIGHTS.len() && metric != Metric::Count;
            let title = format!("{} {level}/{}", plate(labels, LOAD), WEIGHTS.len());
            (title, if hot { hue::bad() } else { hue::accent() })
        }
    };
    let ink = nerv::style(ui, color, true);
    let inside = width.saturating_sub(SIDES);
    let blank = " ".repeat(inside.saturating_sub(seg::width(&said)));
    let line = match width {
        ..SIDED_FROM => said,
        _ => [vec![styled(" ║", ink)], said, vec![seg(blank, C::Gray), styled("║", ink)]].concat(),
    };
    // The title's own cells in the edge: a line and a blank before it, a blank after.
    let edge = EDGE.repeat(inside.saturating_sub(title.width() + 3));
    vec![
        vec![styled(format!(" ╔{EDGE} {title} {edge}╗"), ink)],
        line,
        vec![styled(format!(" ╚{}╝", EDGE.repeat(inside)), ink)],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(kind: Kind) -> Option<Mark> {
        Some(Mark { kind, color: C::Green, more: 0 })
    }

    fn line(marks: &[Option<Mark>], wide: usize) -> String {
        let tagged = laid(marks, wide);
        let on = |(at, cell): (usize, &Option<(char, C)>)| match cell {
            Some((glyph, _)) => *glyph,
            None if marks[at / wide].is_some() => {
                if at % wide == 0 {
                    '*'
                } else {
                    ' '
                }
            }
            None => '─',
        };
        tagged.iter().enumerate().map(on).collect()
    }

    fn spread(columns: usize, at: &[(usize, Kind)]) -> Vec<Option<Mark>> {
        let kind = |place| at.iter().find(|(own, _)| *own == place).and_then(|(_, kind)| mark(*kind));
        (0..columns).map(kind).collect()
    }

    #[test]
    fn a_tag_goes_after_its_mark_else_before_it_else_nowhere() {
        assert_eq!(line(&spread(14, &[(2, Kind::Alert)]), 1), "──* ALERT ├───");
        assert_eq!(line(&spread(14, &[(12, Kind::Alert)]), 1), "────┤ ALERT *─");
        assert_eq!(line(&spread(7, &[(3, Kind::Alert)]), 1), "───*───");
        assert_eq!(line(&spread(7, &[(1, Kind::Alert)]), 2), "──* ALERT ├───");
    }

    #[test]
    fn the_most_telling_is_tagged_first() {
        let marks = spread(18, &[(0, Kind::Built), (11, Kind::Alert), (17, Kind::Built)]);
        assert_eq!(line(&marks, 1), "*──┤ ALERT *─────*");
    }

    #[test]
    fn tags_never_cover_a_mark_or_meet_another() {
        let kinds = [Kind::Built, Kind::Started, Kind::Restarted, Kind::Branch, Kind::BuildFailed, Kind::Alert];
        for wide in 1..=3 {
            for every in 1..30 {
                let marks: Vec<Option<Mark>> = (0..60)
                    .map(|place| (place % every == 0).then(|| kinds[place % kinds.len()]).and_then(mark))
                    .collect();
                let line = line(&marks, wide);
                assert_eq!(line.chars().filter(|c| *c == '*').count(), marks.iter().flatten().count(), "{line}");
                assert!(!["├┤", "├*", "├├", "┤┤"].iter().any(|met| line.contains(met)), "{line}");
                assert_eq!(line.chars().count(), 60 * wide);
            }
        }
    }

    #[test]
    fn a_cell_is_quiet_unknown_or_as_loaded_as_its_shade() {
        let cell = |p95| Cell { count: 1, p95, ..Cell::default() };
        let of = |cell: Option<&Cell>| Load::of(Metric::P95, cell, 1);
        assert_eq!((of(None), of(Some(&cell(None)))), (Load::Quiet, Load::Unknown));
        let loads = [0.0, 50.0, 200.0, 1000.0].map(|ms| of(Some(&cell(Some(ms)))));
        assert_eq!(loads, [1, 2, 3, 4].map(Load::Of), "no time is a time, however short");
        assert_eq!(Load::of(Metric::Errors, Some(&cell(None)), 1), Load::Of(0), "none failed, that's known");
    }
}
