//! The last run's memory behind this one's on a Health card: a line one braille dot thick, at the age this run has. It's
//! dim above the area; through it, a thin dark line of dots left out - a cell has one colour, so in a cell with the top
//! of the area it goes on in the area's, a dot over it. Where the two are level there's nothing to tell apart, and
//! nothing is drawn. In words, what the line is under the chart and what it was
//! where the pointer is, the least important of what stands there giving way on a narrow card.

use lazyrunner_core::run::Controller;

use super::health_draw::{Chart, DOTS, megabytes};
use super::seg::{Seg, seg, width};
use super::theme::C;

/// The line's colour, and what says it.
pub const LINE: C = C::DarkGray;
const LEGEND: &str = " · ╌ last run";
/// A cell's rows of dots.
const ROWS: usize = 4;

/// What the last run was at each sample of app `index`'s `chart`: only its memory is kept.
pub fn behind(controller: &Controller, index: usize, chart: Chart) -> Vec<Option<f32>> {
    if chart == Chart::Memory { controller.last_run_memory(index) } else { Vec::new() }
}

/// The dots a column of the line takes, from the bottom (1): its own, and up or down to the column before's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    pub level: usize,
    from: usize,
    to: usize,
}

impl Stroke {
    /// The line at `level` in a column, after one at `before`.
    pub fn new(level: usize, before: Option<usize>) -> Self {
        let (from, to) = match before {
            Some(before) if before < level => (before + 1, level),
            Some(before) if before > level => (level, before - 1),
            _ => (level, level),
        };
        Self { level, from, to }
    }

    /// Its dots of side `side` in the cell from dot `base` up, behind an area `height` dots high. The area's very top is
    /// left as it is, or it would look lower.
    pub fn dots(self, side: usize, base: usize, height: usize) -> Dots {
        let of = |is_one: &dyn Fn(usize) -> bool| {
            let within = (1..=ROWS).filter(|dot| (self.from..=self.to).contains(&(base + dot)));
            within.filter(|dot| is_one(base + dot)).fold(0, |all, dot| all | DOTS[side][dot - 1])
        };
        Dots { over: of(&|at| at > height), apart: of(&|at| at > height + 1), through: of(&|at| at < height) }
    }
}

/// The line's strokes, a column each: its height there in dots, none where there's no line.
pub fn strokes(levels: &[Option<usize>]) -> Vec<Option<Stroke>> {
    let before = |at: usize| at.checked_sub(1).and_then(|at| levels[at]);
    levels.iter().enumerate().map(|(at, level)| level.map(|level| Stroke::new(level, before(at)))).collect()
}

/// A stroke's dots in a cell: those over the area, those of them it doesn't touch, and those in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dots {
    pub over: u32,
    pub apart: u32,
    pub through: u32,
}

impl Dots {
    /// These with the cell's other side's.
    pub fn with(self, other: Self) -> Self {
        Self { over: self.over | other.over, apart: self.apart | other.apart, through: self.through | other.through }
    }
}

/// Under a chart: what's drawn, the last run's line too when there `is_one`, as much of it as fits in `inner` cells.
pub fn caption(chart: Chart, target: &str, is_one: bool, inner: usize) -> Vec<Seg> {
    let (name, legend) = (chart.name(), if is_one { LEGEND } else { "" });
    let said = [
        format!("{name} · last 60 s{target}{legend} · v another"),
        format!("{name} · last 60 s{target}{legend}"),
        format!("{name}{target}{legend}"),
    ];
    vec![seg(first_fitting(said, inner, |said| said.chars().count()), C::DarkGray)]
}

/// The reading under the pointer - its `value` in its `color`, the target, how long `ago` - beside what the last run
/// had then, as much of it as fits in `inner` cells.
pub fn moment(name: &str, (value, color): (f64, C), (against, ago): (&str, &str), last: f32, inner: usize) -> Vec<Seg> {
    let last = format!(" · last run {}", megabytes(f64::from(last)));
    let said = |name: &str, more: String| {
        let name = if name.is_empty() { String::new() } else { format!("{name} ") };
        vec![seg(name, C::DarkGray), seg(megabytes(value), color), seg(more, C::DarkGray)]
    };
    let forms = [
        said(name, format!("{against}{ago}{last}")),
        said(name, format!("{ago}{last}")),
        said("", format!("{ago}{last}")),
        said("", last.clone()),
    ];
    first_fitting(forms, inner, |form| width(form))
}

/// The first of `forms` no wider than `inner`, else the last.
fn first_fitting<T, const N: usize>(forms: [T; N], inner: usize, width: impl Fn(&T) -> usize) -> T
where
    T: Default,
{
    let mut last = T::default();
    for form in forms {
        let fits = width(&form) <= inner;
        last = form;
        if fits {
            break;
        }
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The narrowest card's room.
    const NARROW: usize = 35;

    fn text(segs: &[Seg]) -> String {
        segs.iter().map(|part| part.text.as_str()).collect()
    }

    #[test]
    fn a_stroke_joins_the_column_before_and_leaves_the_areas_top() {
        assert_eq!(Stroke::new(3, None), Stroke { level: 3, from: 3, to: 3 });
        assert_eq!(Stroke::new(6, Some(3)), Stroke { level: 6, from: 4, to: 6 });
        assert_eq!(Stroke::new(3, Some(6)), Stroke { level: 3, from: 3, to: 5 });
        let bit = |dot: usize| DOTS[0][dot - 1];
        let dots = |base, height| Stroke::new(3, None).dots(0, base, height);
        let over = Dots { over: bit(3), ..Dots::default() };
        assert_eq!(dots(0, 0), Dots { apart: bit(3), ..over }, "over it");
        assert_eq!(dots(0, 2), over, "right on it");
        assert_eq!(dots(0, 4), Dots { through: bit(3), ..Dots::default() }, "through it");
        assert_eq!(dots(0, 3), Dots::default(), "level with it");
        assert_eq!(dots(4, 0), Dots::default(), "in the cell under this one");
    }

    #[test]
    fn a_caption_drops_the_least_it_says_first() {
        let said = |inner| text(&caption(Chart::Memory, " · ┄ 2048 MB", true, inner));
        assert_eq!(said(60), "memory · last 60 s · ┄ 2048 MB · ╌ last run · v another");
        assert_eq!(said(45), "memory · last 60 s · ┄ 2048 MB · ╌ last run");
        assert_eq!(said(NARROW), "memory · ┄ 2048 MB · ╌ last run");
        let first_run = |inner| text(&caption(Chart::Memory, " · ┄ 2048 MB", false, inner));
        assert_eq!(first_run(60), "memory · last 60 s · ┄ 2048 MB · v another");
        assert_eq!(first_run(NARROW), "memory · last 60 s · ┄ 2048 MB");
    }

    #[test]
    fn a_reading_keeps_both_figures_on_the_narrowest_card() {
        let said = |inner| {
            let moment = moment("memory", (2960.0, C::Red), (" of 2048 MB", " · 58 s ago"), 1945.0, inner);
            assert!(moment.iter().any(|part| part.fg == C::Red && part.text == "2.9 GB"), "{moment:?}");
            text(&moment)
        };
        assert_eq!(said(60), "memory 2.9 GB of 2048 MB · 58 s ago · last run 1.9 GB");
        assert_eq!(said(45), "memory 2.9 GB · 58 s ago · last run 1.9 GB");
        assert_eq!(said(NARROW), "2.9 GB · 58 s ago · last run 1.9 GB");
        assert_eq!(said(30), "2.9 GB · last run 1.9 GB");
    }
}
