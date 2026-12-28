//! The phase plot of 位相差 · PHASE ([`super::phase`]): each endpoint's line leaves its own row and bends down to how
//! much longer it took there than here, on a ruler where every step is a doubling - `±0` the same time, `╂` twice as
//! long, where lazyrunner starts to ask whether it's slower. Past the ruler's end a line stops in an arrow; one
//! without an answer breaks off in `╳`. A line's colour is its rank's, never its length's.

use std::collections::BTreeSet;

use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::super::{Ui, seg};
use super::super::canvas::hue;
use super::super::motion::ease;
use super::super::nerv;

/// The doublings the ruler has on either side.
const DOUBLINGS: usize = 3;
/// The fewest cells a doubling takes.
const STEP_LEAST: usize = 5;
/// The ruler's cells beside its steps: the middle one, and one past either end for the arrows.
const EXTRA: usize = 3;
/// Under this many ms two times are as good as the same (as [`super::super::super::compare_all::ratio`] has it).
const LEAST_MS: f64 = 1.0;
/// The cells a line without an answer gets before it breaks off.
const LOST_AFTER: usize = 3;
/// The ruler's rows: the line, the doublings under it, and which side is which.
pub const RULER_ROWS: usize = 3;
const LONGER: (&str, &str) = ("◀ LONGER HERE", "LONGER THERE ▶");
const SAME: &str = "±0";

/// Which ways a cell's line goes on.
const LEFT: u8 = 1;
const RIGHT: u8 = 2;
const UP: u8 = 4;
const DOWN: u8 = 8;
const ACROSS: Stroke = Stroke::Arms(LEFT | RIGHT);
const BEND: Stroke = Stroke::Arms(LEFT | DOWN);
const FALL: Stroke = Stroke::Arms(UP | DOWN);

/// Where a line ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// It bends down at this cell.
    Bend(usize),
    /// Past the ruler: it took over eight times as long here (the left end), or there (the right one).
    OffLeft,
    OffRight,
    /// One of the two didn't answer.
    Lost,
}

/// An endpoint's line: the row it leaves, where it ends, its rank's colour, and how much of it is drawn (0 to 1).
#[derive(Clone, Copy, Debug)]
pub struct Trace {
    pub row: usize,
    pub end: End,
    pub color: C,
    pub picked: bool,
    pub grown: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stroke {
    Arms(u8),
    Mark(char),
}

#[derive(Clone, Copy, Debug, Default)]
struct Cell {
    arms: u8,
    mark: Option<char>,
    ink: Option<(C, bool)>,
}

impl Cell {
    /// With another line's stroke; the first one's colour stays, which is the worse endpoint's.
    fn with(self, stroke: Stroke, ink: (C, bool)) -> Self {
        let ink = self.ink.or(Some(ink));
        match stroke {
            Stroke::Arms(arms) => Self { arms: self.arms | arms, ink, ..self },
            Stroke::Mark(mark) => Self { mark: self.mark.or(Some(mark)), ink, ..self },
        }
    }

    fn glyph(self) -> char {
        const CROSSED: u8 = LEFT | RIGHT | UP | DOWN;
        const JOINED: u8 = LEFT | UP | DOWN;
        const BENT: u8 = LEFT | DOWN;
        const LEVEL: u8 = LEFT | RIGHT;
        const FALLING: u8 = UP | DOWN;
        self.mark.unwrap_or(match self.arms {
            CROSSED => '┼',
            JOINED => '┤',
            BENT => '┐',
            LEVEL => '─',
            FALLING => '│',
            _ => ' ',
        })
    }
}

/// The ruler: how many cells a doubling takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ruler {
    step: usize,
}

impl Ruler {
    /// The widest ruler in `cells`; none when a doubling would be too narrow to read.
    pub fn of(cells: usize) -> Option<Self> {
        let step = cells.saturating_sub(EXTRA) / (2 * DOUBLINGS);
        (step >= STEP_LEAST).then_some(Self { step })
    }

    pub fn cells(self) -> usize {
        2 * DOUBLINGS * self.step + EXTRA
    }

    fn middle(self) -> usize {
        self.cells() / 2
    }

    /// Where the line of an endpoint that took `ms` (here, there) ends.
    pub fn end(self, (here, there): (f64, f64)) -> End {
        let doublings = (there.max(LEAST_MS) / here.max(LEAST_MS)).log2();
        let most = DOUBLINGS as f64;
        match doublings {
            _ if doublings < -most => End::OffLeft,
            _ if doublings > most => End::OffRight,
            _ => End::Bend((self.middle() as f64 + doublings * self.step as f64).round() as usize),
        }
    }

    /// A line's strokes in the order they're drawn, `rows` rows down to the ruler.
    fn strokes(self, trace: &Trace, rows: usize) -> Vec<(usize, usize, Stroke)> {
        let level = |to: usize| (0..to).map(|cell| (trace.row, cell, ACROSS));
        let ended = |at: usize, mark: char| level(at).chain([(trace.row, at, Stroke::Mark(mark))]).collect();
        match trace.end {
            End::OffLeft => ended(0, '◀'),
            End::OffRight => ended(self.cells() - 1, '▶'),
            End::Lost => ended(LOST_AFTER, '╳'),
            End::Bend(at) => {
                let falls = (trace.row + 1..rows).map(|row| (row, at, FALL));
                level(at).chain([(trace.row, at, BEND)]).chain(falls).collect()
            }
        }
    }

    /// The lines over `rows` rows, and the ruler under them. The picked line is on top, then the worst.
    pub fn draw(self, ui: &Ui, traces: &[Trace], rows: usize) -> Vec<Vec<Seg>> {
        let (picked, others): (Vec<&Trace>, Vec<&Trace>) = traces.iter().partition(|trace| trace.picked);
        let mut grid = vec![vec![Cell::default(); self.cells()]; rows];
        let mut landed = BTreeSet::new();
        for trace in picked.into_iter().chain(others) {
            let strokes = self.strokes(trace, rows);
            let drawn = (ease(trace.grown) * strokes.len() as f64).ceil() as usize;
            if let (End::Bend(at), true) = (trace.end, drawn >= strokes.len()) {
                landed.insert(at);
            }
            for (row, cell, stroke) in strokes.into_iter().take(drawn) {
                if let Some(under) = grid.get_mut(row).and_then(|row| row.get_mut(cell)) {
                    *under = under.with(stroke, (trace.color, trace.picked));
                }
            }
        }
        grid.into_iter().map(|row| joined(ui, &row)).chain(self.ruler(ui, &landed)).collect()
    }

    /// The ruler, a line ending on it where one `landed`.
    fn ruler(self, ui: &Ui, landed: &BTreeSet<usize>) -> [Vec<Seg>; RULER_ROWS] {
        let (middle, cells) = (self.middle(), self.cells());
        let line: String = (0..cells)
            .map(|cell| {
                let on = landed.contains(&cell);
                let away = middle.abs_diff(cell);
                match (away.is_multiple_of(self.step) && cell > 0 && cell + 1 < cells, away / self.step) {
                    (true, 0) => {
                        if on {
                            '╫'
                        } else {
                            '╥'
                        }
                    }
                    (true, 1) => {
                        if on {
                            '╂'
                        } else {
                            '┰'
                        }
                    }
                    (true, _) => {
                        if on {
                            '┼'
                        } else {
                            '┬'
                        }
                    }
                    (false, _) => {
                        if on {
                            '┴'
                        } else {
                            '─'
                        }
                    }
                }
            })
            .collect();
        let mark = |at: usize| match at.abs_diff(DOUBLINGS) {
            0 => SAME.to_string(),
            away => format!("{}×", 1_u32 << away),
        };
        let marks: String = (0..=2 * DOUBLINGS).map(|at| seg::pad(&mark(at), self.step)).collect();
        let gap = " ".repeat(cells.saturating_sub(seg::width(&[seg(LONGER.0, C::Gray), seg(LONGER.1, C::Gray)])));
        let dim = |text: String| vec![styled(text, nerv::style(ui, hue::accent_dim(), false))];
        [
            dim(line),
            vec![styled(seg::pad(&format!(" {marks}"), cells), nerv::style(ui, hue::accent(), false))],
            dim(format!("{}{gap}{}", LONGER.0, LONGER.1)),
        ]
    }
}

/// A row of cells as text, a run for each colour; the picked line bold.
fn joined(ui: &Ui, row: &[Cell]) -> Vec<Seg> {
    let mut runs: Vec<(String, Option<(C, bool)>)> = Vec::new();
    for cell in row {
        match runs.last_mut() {
            Some((text, ink)) if *ink == cell.ink => text.push(cell.glyph()),
            _ => runs.push((cell.glyph().to_string(), cell.ink)),
        }
    }
    runs.into_iter()
        .map(|(text, ink)| {
            let (color, picked) = ink.unwrap_or((C::Gray, false));
            let style = ui.theme.style(color, None).add_modifier(ratatui::style::Modifier::BOLD);
            Seg { style: picked.then_some(style), ..seg(text, color) }
        })
        .collect()
}
