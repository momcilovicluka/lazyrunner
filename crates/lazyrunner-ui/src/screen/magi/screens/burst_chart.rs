//! The answers' times in NERV mode ([`super::burst`]): a column of `┃` a time's bucket, `╻` its last half row, and
//! p50, p95 and p99 as limit lines down through them, each at its real place on the scale, over a ruled axis.

use unicode_width::UnicodeWidthStr;

use super::super::super::Ui;
use super::super::super::burst_motion::{MARKS, Motion};
use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::canvas::hue;
use super::super::nerv;
use super::labels;

/// A cell of a column: empty, its upper half empty, whole.
const COLUMN: [&str; 3] = [" ", "╻", "┃"];
/// The limit lines, told apart without colours too.
const LIMITS: [(&str, &str, C); MARKS] = [("│", "p50", C::Green), ("╎", "p95", C::Yellow), ("║", "p99", C::Red)];
/// A column less than this share of a row high is on its way out.
const GONE: f64 = 0.02;

/// Which buckets are drawn, and how: from `first`, as many as `shown`, each `cell` cells wide.
#[derive(Clone, Copy, Debug)]
pub struct Scale {
    pub first: usize,
    pub shown: usize,
    pub cell: usize,
}

impl Scale {
    fn cells(self) -> usize {
        self.shown * self.cell
    }

    /// The cell a place among the buckets (its bucket, and how far through it) falls on.
    fn at(self, place: f64) -> usize {
        let cell = ((place - self.first as f64).max(0.0) * self.cell as f64) as usize;
        cell.min(self.cells().saturating_sub(1))
    }
}

/// How a column `share` of `rows` rows high fills the row `up` rows from the bottom; one with an answer never looks
/// empty.
fn filled(share: f64, rows: usize, up: usize) -> &'static str {
    let halves = share.clamp(0.0, 1.0) * (rows * 2) as f64;
    let halves = if halves < GONE { 0 } else { (halves.round() as usize).max(1) };
    COLUMN[halves.saturating_sub(up * 2).min(2)]
}

/// The columns in `rows` rows with the limit lines through them, their names over them and the ruler under them; none
/// outside NERV mode.
pub fn drawn(ui: &Ui, motion: &Motion, scale: Scale, rows: usize) -> Option<Vec<Vec<Seg>>> {
    labels(ui)?;
    let at = motion.places.map(|places| places.map(|limit| scale.at(limit.at)));
    let tall = rows.saturating_sub(1).max(1);
    let row = |up: usize| {
        let mut row = vec![seg(" ", C::Gray)];
        row.extend((0..scale.cells()).map(|cell| {
            // Where two limits meet, the slower one's line is seen.
            let limit = at.iter().flat_map(|at| at.iter().zip(LIMITS)).rev().find(|(at, _)| **at == cell);
            let gap = scale.cell > 1 && cell % scale.cell == scale.cell - 1;
            match limit {
                Some((_, (line, _, color))) => seg(line, color),
                None if gap => seg(" ", C::Gray),
                None => {
                    let share = motion.bars.get(scale.first + cell / scale.cell).map_or(0.0, |bar| bar.at);
                    styled(filled(share, tall, up), nerv::style(ui, hue::good(), false))
                }
            }
        }));
        joined(row)
    };
    let mut out = vec![names(at)];
    out.extend((0..tall).rev().map(row));
    out.push(ruler(ui, scale));
    Some(out)
}

/// `│p50` over each limit's line, or its name alone after the one before where they stand too close.
fn names(at: Option<[usize; MARKS]>) -> Vec<Seg> {
    let mut row = vec![seg(" ", C::Gray)];
    let mut used = 0;
    for (place, (line, name, color)) in at.into_iter().flatten().zip(LIMITS) {
        let text = if place >= used { format!("{line}{name} ") } else { format!("{name} ") };
        row.push(seg(" ".repeat(place.saturating_sub(used)), C::Gray));
        used = used.max(place) + text.width();
        row.push(seg(text, color));
    }
    row
}

/// The axis, a tick where each bucket ends.
fn ruler(ui: &Ui, scale: Scale) -> Vec<Seg> {
    let tick = |cell: usize| if (cell + 1).is_multiple_of(scale.cell) { '┴' } else { '─' };
    let line: String = (0..scale.cells()).map(tick).collect();
    vec![styled(format!(" {line}"), nerv::style(ui, hue::accent_dim(), false))]
}

/// A row's segments, those in the same colours joined.
fn joined(row: Vec<Seg>) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    for part in row {
        match out.last_mut() {
            Some(last) if last.fg == part.fg && last.style == part.style => last.text.push_str(&part.text),
            _ => out.push(part),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_stands_at_its_place_on_the_scale_and_never_off_it() {
        let scale = Scale { first: 12, shown: 8, cell: 9 };
        assert_eq!((scale.at(14.5), scale.at(12.0), scale.at(99.0), scale.at(3.0)), (22, 0, 71, 0));
    }

    #[test]
    fn a_column_is_whole_and_half_rows_and_one_answer_still_shows() {
        let column = |share: f64| (0..4).map(|up| filled(share, 4, up)).collect::<String>();
        assert_eq!(column(1.0), "┃┃┃┃");
        assert_eq!(column(0.5), "┃┃  ");
        assert_eq!(column(0.62), "┃┃╻ ");
        assert_eq!(column(0.01), "╻   ", "one answer of many");
        assert_eq!(column(0.0), "    ");
        assert_eq!(column(1.2), "┃┃┃┃", "a column that overshoots stays in its room");
        assert_eq!(column(-0.1), "    ");
    }

    #[test]
    fn names_that_would_overlap_follow_each_other() {
        let text = |at| names(Some(at)).into_iter().map(|part| part.text).collect::<String>();
        assert_eq!(text([0, 10, 20]), " │p50      ╎p95      ║p99 ");
        assert_eq!(text([4, 5, 5]), "     │p50 p95 p99 ");
        assert_eq!(names(None).len(), 1);
    }
}
