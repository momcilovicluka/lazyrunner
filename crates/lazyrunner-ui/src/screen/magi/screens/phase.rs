//! Every endpoint compared (`C` in `H`) in NERV mode, as 位相差 · PHASE: a heading with how many answer the same, the
//! slowest and those without an answer, and a plate - 同相 IN PHASE, 位相ずれ DRIFT when only the times differ, 位相差
//! OUT OF PHASE - and each endpoint's line bending to its time difference ([`super::phase_plot`]): beside the list
//! where there's room, the worst few over it on a narrower screen that's tall enough, else none. The list stays.

use std::time::Duration;

use lazyrunner_core::run::compare_all::{Rank, Side, State};
use unicode_width::UnicodeWidthStr;

use super::super::super::Ui;
use super::super::super::compare_all::{Item, Run, ratio, slower, verdict};
use super::super::super::compare_all_paint::look;
use super::super::super::jobs_motion::into;
use super::super::super::mouse::Target;
use super::super::super::seg::{self, Seg, aim, focus_seg, pad, seg, styled};
use super::super::super::theme::C;
use super::super::canvas::{Rgb, hue};
use super::super::nerv;
use super::phase_plot::{End, RULER_ROWS, Ruler, Trace};
use super::{labels, pair, plate, plate_box};

const TITLE: (&str, &str) = ("位相差", "PHASE");
/// How long an endpoint's line takes to grow out of its row and bend into place.
const GROW: Duration = Duration::from_millis(500);
/// The list keeps at least this many cells beside the plot, and the plot takes no more than this share of the width.
const LIST_CELLS: usize = 104;
const PLOT_SHARE: (usize, usize) = (2, 5);
/// With fewer rows than this there's no plot beside the list, and with fewer than this none over it.
const BESIDE_FROM: usize = 16;
const BAND_FROM: usize = 22;
/// The list's rows a plot leaves it, at least.
const LIST_ROWS: usize = 4;
/// The lines over the list, at most and at least, and the cells an endpoint's name takes before its line.
const BAND_MOST: usize = 6;
const BAND_LEAST: usize = 2;
const NAME_CELLS: usize = 36;
/// The gauge while it goes on: a cell reached, and one still to come.
const GAUGE: (&str, &str) = ("┃", "╎");
/// The plate's cells, and the gap before it.
const PLATE_CELLS: usize = 26;
const PLATE_GAP: usize = 2;

/// How the endpoints compare as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Measuring,
    /// An endpoint answers otherwise, or not at all.
    Out,
    /// The same answers, some of them slower on one side.
    Drift,
    In,
    /// Nothing differs, but not everything could be compared.
    Undecided,
}

impl Phase {
    /// Of `ranks`, while more may come (`going`) or once it's over; none when nothing was compared.
    pub fn of(ranks: &[Rank], going: bool) -> Option<Self> {
        let any = |of: &[Rank]| ranks.iter().any(|rank| of.contains(rank));
        match () {
            () if any(&[Rank::Status, Rank::Failed, Rank::Differs]) => Some(Self::Out),
            () if going => Some(Self::Measuring),
            () if ranks.is_empty() => None,
            () if any(&[Rank::Slower, Rank::Faster]) => Some(Self::Drift),
            () if any(&[Rank::Unsure]) || !any(&[Rank::Same]) => Some(Self::Undecided),
            () => Some(Self::In),
        }
    }

    pub fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Measuring => ("測定中", "MEASURING"),
            Self::Out => ("位相差", "OUT OF PHASE"),
            Self::Drift => ("位相ずれ", "DRIFT"),
            Self::In => ("同相", "IN PHASE"),
            Self::Undecided => ("判定保留", "UNDECIDED"),
        }
    }

    pub fn color(self) -> Rgb {
        match self {
            Self::Measuring => hue::accent(),
            Self::Out => hue::bad(),
            Self::Drift => hue::busy(),
            Self::In => hue::good(),
            Self::Undecided => hue::calm(),
        }
    }
}

fn ranks(run: &Run) -> Vec<Rank> {
    run.now.rows.iter().filter_map(|row| row.rank()).collect()
}

/// The endpoints with the same answer, out of those that gave one in both (a refusal says nothing of the endpoint).
fn in_phase(ranks: &[Rank]) -> (usize, usize) {
    let count = |keep: fn(&Rank) -> bool| ranks.iter().filter(|rank| keep(rank)).count();
    let same = count(|rank| matches!(rank, Rank::Same | Rank::Slower | Rank::Faster));
    (same, count(|rank| !matches!(rank, Rank::Failed | Rank::Refused)))
}

/// The slowest endpoint against the other side's, of those that count as slower: both times, the slow one first, and
/// where.
fn worst(run: &Run) -> Option<(f64, f64, Side)> {
    let times = run.now.rows.iter().filter_map(|row| {
        let State::Done(answers) = &row.state else { return None };
        let (here, there) = answers.ms;
        let side = slower(row)?;
        Some(if side == Side::Here { (here, there, side) } else { (there, here, side) })
    });
    times.max_by(|one, other| ratio(one.0, one.1).total_cmp(&ratio(other.0, other.1)))
}

/// Its name in NERV mode, and the seam between the two worktrees' names.
pub fn name(ui: &Ui) -> Option<[Seg; 2]> {
    let labels = labels(ui)?;
    let title = styled(format!(" {}   ", pair(labels, TITLE)), nerv::style(ui, hue::accent(), true));
    Some([title, styled(" ║ ", nerv::style(ui, hue::accent_dim(), false))])
}

/// How far it is, in the lines of NERV's bars.
pub fn gauge(ui: &Ui, share: f64, cells: usize) -> Option<String> {
    labels(ui)?;
    let filled = ((share.clamp(0.0, 1.0) * cells as f64) as usize).min(cells);
    Some(format!("{}{}", GAUGE.0.repeat(filled), GAUGE.1.repeat(cells - filled)))
}

/// Over the list in NERV mode: the `names` compared and what's `told` of the run, how they compare in words, then in
/// figures - the plate at the right where all three fit beside it, else its words after the figures.
pub fn heading(ui: &Ui, run: &Run, (names, told): (Vec<Seg>, Vec<Seg>), width: usize) -> Option<Vec<Vec<Seg>>> {
    let labels = labels(ui)?;
    let ranks = ranks(run);
    let mut rows =
        vec![[names, vec![seg("  ", C::Gray)], told].concat(), vec![seg(format!(" {}", verdict(run)), C::Gray)]];
    rows.push(figures(ui, run, &ranks));
    let Some(phase) = Phase::of(&ranks, run.now.ending.is_none()) else { return Some(rows) };
    Some(plated(ui, rows, (&plate(labels, phase.words()), phase.color()), width))
}

/// A heading's three `rows` with a plate of `words` at their right where all of them fit beside it, else with its words
/// after the last.
pub fn plated(ui: &Ui, mut rows: Vec<Vec<Seg>>, (words, ink): (&str, Rgb), width: usize) -> Vec<Vec<Seg>> {
    let left = width.saturating_sub(PLATE_CELLS + PLATE_GAP);
    if rows.iter().any(|row| seg::width(row) > left) {
        rows.last_mut().into_iter().for_each(|row| row.push(styled(format!("   {words}"), nerv::style(ui, ink, true))));
        return rows;
    }
    let centred = format!("{}{words}", " ".repeat((PLATE_CELLS - 2).saturating_sub(words.width()) / 2));
    let beside = |(mut row, plate): (Vec<Seg>, Vec<Seg>)| {
        row.push(seg(" ".repeat(width.saturating_sub(PLATE_CELLS + seg::width(&row))), C::Gray));
        row.extend(plate);
        row
    };
    rows.into_iter().zip(plate_box(ui, &centred, ink, PLATE_CELLS)).map(beside).collect()
}

/// `40.0× SLOWER HERE`.
pub fn slower_words(slow: f64, fast: f64, side: Side) -> String {
    format!("{:.1}× SLOWER {}", ratio(slow, fast), if side == Side::Here { "HERE" } else { "THERE" })
}

/// `IN PHASE 4/6   WORST 40.0× SLOWER HERE   LOST 1`.
fn figures(ui: &Ui, run: &Run, ranks: &[Rank]) -> Vec<Seg> {
    let name = |text: &str| styled(text.to_string(), nerv::style(ui, hue::accent_dim(), true));
    let (same, compared) = in_phase(ranks);
    let share = if compared == 0 { "–".into() } else { format!("{same}/{compared}") };
    let mut row = vec![name(" IN PHASE "), seg(share, C::White)];
    if let Some((slow, fast, side)) = worst(run) {
        row.extend([name("   WORST "), seg(slower_words(slow, fast, side), C::Yellow)]);
    }
    let lost = run.count(Rank::Failed);
    if lost > 0 {
        row.extend([name("   LOST "), seg(lost.to_string(), C::Red)]);
    }
    row
}

/// An endpoint's line from `row`; none for one that isn't compared.
fn trace(ui: &Ui, run: &Run, ruler: Ruler, (row, item, picked): (usize, Item, bool)) -> Option<Trace> {
    let Item::Compared(place) = item else { return None };
    let end = match &run.row(place).state {
        State::Done(answers) => ruler.end(answers.ms),
        State::Failed(_) => End::Lost,
        State::Waiting | State::Asking => return None,
    };
    let grown = into(ui, run.landed[place], GROW).unwrap_or(1.0);
    Some(Trace { row, end, color: look(run.row(place).rank()).1, picked, grown })
}

fn compared(items: &[Item]) -> usize {
    items.iter().filter(|item| matches!(item, Item::Compared(_))).count()
}

/// Whether a line is still on its way into place.
pub fn growing(ui: &Ui, run: &Run) -> bool {
    labels(ui).is_some() && run.landed.iter().any(|landed| into(ui, *landed, GROW).is_some())
}

/// The plot beside the list: the cells the list keeps, and the ruler.
pub struct Beside {
    pub list: usize,
    ruler: Ruler,
}

impl Beside {
    /// None outside NERV mode, without room, or with no endpoint to draw a line for.
    pub fn of(ui: &Ui, run: &Run, items: &[Item], (width, rows): (usize, usize)) -> Option<Self> {
        labels(ui)?;
        if rows < BESIDE_FROM || (compared(items) == 0 && run.now.ending.is_some()) {
            return None;
        }
        let (part, whole) = PLOT_SHARE;
        let room = width.saturating_sub(LIST_CELLS + 1).min(width * part / whole);
        let ruler = Ruler::of(room)?;
        Some(Self { list: width - ruler.cells() - 1, ruler })
    }

    /// The rows the ruler needs under a list of `lines` lines in `height` rows: none when it fits beside the lines
    /// after the endpoints compared.
    pub fn under(&self, items: &[Item], lines: usize, height: usize) -> usize {
        let fits = lines <= height && compared(items) + RULER_ROWS <= height;
        if fits || height < LIST_ROWS + RULER_ROWS { 0 } else { RULER_ROWS }
    }

    /// The list's lines `shown` from line `top` on, in `height` rows, each endpoint's line beside it.
    pub fn draw(
        &self,
        ui: &Ui,
        (run, items, picked): (&Run, &[Item], Option<usize>),
        shown: Vec<Vec<Seg>>,
        (top, height): (usize, usize),
    ) -> Vec<Vec<Seg>> {
        let compared = compared(items).saturating_sub(top).min(shown.len());
        let after = height - compared;
        if after < RULER_ROWS {
            return shown;
        }
        let traces: Vec<Trace> = (0..compared)
            .filter_map(|row| trace(ui, run, self.ruler, (row, items[top + row], picked == Some(top + row))))
            .collect();
        // A row for the lines to fall through before the ruler, when there's one; on a scrolled list, down to its end.
        let down = if shown.len() + RULER_ROWS >= height { height - RULER_ROWS } else { compared + 1 };
        let down = down.clamp(compared, height - RULER_ROWS);
        let plot = self.ruler.draw(ui, &traces, down);
        let rows = shown.len().max(plot.len());
        let (mut list, mut plot) = (shown.into_iter(), plot.into_iter());
        (0..rows)
            .map(|row| {
                let at = Some(top + row).filter(|at| *at < top + compared);
                let (line, drawn) = (list.next().unwrap_or_default(), plot.next().unwrap_or_default());
                self.beside(line, drawn, at, at.is_some() && at == picked)
            })
            .collect()
    }

    /// A line of the list and its part of the plot, the selection bar running on through it.
    fn beside(&self, line: Vec<Seg>, drawn: Vec<Seg>, item: Option<usize>, picked: bool) -> Vec<Seg> {
        let mut row = seg::limit(&line, self.list);
        let gap = seg(" ".repeat(self.list + 1 - seg::width(&row)), C::Gray);
        let drawn = std::iter::once(gap).chain(drawn);
        if picked {
            row.extend(drawn.map(|part| focus_seg(Seg { style: None, ..part })));
        } else {
            row.extend(drawn);
        }
        match item {
            Some(at) => aim(row, Target::Item(at)),
            None => row,
        }
    }
}

/// The worst endpoints' lines over the list, in at most `room` rows: where there's none beside it.
pub fn band(
    ui: &Ui,
    (run, items, picked): (&Run, &[Item], Option<usize>),
    (width, rows, room): (usize, usize, usize),
) -> Vec<Vec<Seg>> {
    let most = room.saturating_sub(RULER_ROWS).min(BAND_MOST).min(compared(items));
    let plain = labels(ui).is_none() || rows < BAND_FROM || Beside::of(ui, run, items, (width, rows)).is_some();
    let Some(ruler) = Ruler::of(width.saturating_sub(NAME_CELLS)).filter(|_| !plain && most >= BAND_LEAST) else {
        return Vec::new();
    };
    let lines = || items.iter().copied().take(most).enumerate();
    let traces: Vec<Trace> =
        lines().filter_map(|(row, item)| trace(ui, run, ruler, (row, item, picked == Some(row)))).collect();
    let mut plot = ruler.draw(ui, &traces, most).into_iter();
    let mut out: Vec<Vec<Seg>> = lines()
        .zip(plot.by_ref())
        .map(|((row, item), drawn)| {
            let Item::Compared(place) = item else { return drawn };
            let (mark, color) = look(run.row(place).rank());
            let name = super::super::cut(&run.request(item).endpoint, NAME_CELLS - 4);
            let fg = if picked == Some(row) { C::White } else { C::Gray };
            let named = vec![seg(format!(" {mark} "), color), seg(pad(&name, NAME_CELLS - 3), fg)];
            aim([named, drawn].concat(), Target::Item(row))
        })
        .collect();
    out.extend(plot.map(|row| [vec![seg(" ".repeat(NAME_CELLS), C::Gray)], row].concat()));
    out
}

#[cfg(test)]
#[path = "phase_tests.rs"]
mod tests;
