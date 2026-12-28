//! A .NET app's runtime on its Health card in NERV mode: its heap a segmented gauge as the machine's are, its
//! exceptions' last seconds in braille, 枯渇 · STARVING plated on the card's top edge while its thread pool starves, and
//! its four readings after the other LIFE bars, over the same SAFETY LINE, once its runtime is read.

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::health::Metric;
use unicode_width::UnicodeWidthStr;

use super::super::super::Ui;
use super::super::super::health_runtime::starving;
use super::super::super::seg::{Seg, seg};
use super::super::super::theme::C;
use super::health::{EMPTY, FILLED};
use super::{labels, pair};

const STARVING: (&str, &str) = ("枯渇", "STARVING");
/// The plate's ends on the card's edge, and the edge.
const PLATE: (&str, &str) = ("┤ ", " ├");
const EDGE: &str = "─";
/// The runtime's LIFE bars: their names, and the cells each takes (all nine fit the panel).
const LIFE: [(&str, Metric); 4] =
    [("tp", Metric::Starvation), ("gc", Metric::Gc), ("hp", Metric::Leak), ("ex", Metric::Exceptions)];
const LIFE_CELLS: usize = 3;
/// The sparkline's eight levels in braille: nothing, then half as fine.
const BRAILLE: [&str; 8] = ["⣀", "⣤", "⣤", "⣶", "⣶", "⣶", "⣿", "⣿"];

/// App `index`'s runtime as LIFE bars - each one's name, its share of its target and its cells; none until its
/// runtime is read, nor for an app without one.
pub fn life(controller: &Controller, index: usize) -> Vec<(&'static str, f64, usize)> {
    let app = &controller.apps[index];
    if !app.is_dotnet() || controller.runtime_now(&app.key).is_none() {
        return Vec::new();
    }
    let starving = starving(controller, index);
    LIFE.into_iter()
        .map(|(name, metric)| {
            let reading = controller.reading(index, metric);
            let share = reading.map_or(0.0, |reading| share(reading, metric != Metric::Starvation || starving));
            (name, share, LIFE_CELLS)
        })
        .collect()
}

/// A reading as a share of its target, no further than the target unless it `counts` over it: a queue does only while
/// the thread pool starves, as the alerts judge it.
fn share((value, target): (f64, f64), counts: bool) -> f64 {
    let judged = if counts { value } else { value.min(target) };
    judged / target.max(f64::EPSILON)
}

/// The heap's bar as segments in NERV mode: `┃` where it's filled, `╎` where it's empty.
pub fn segments(ui: &Ui, bar: Seg) -> Vec<Seg> {
    if labels(ui).is_none() {
        return vec![bar];
    }
    let cells = bar.text.chars().count();
    let filled = bar.text.trim_end().chars().count();
    vec![Seg { text: FILLED.repeat(filled), ..bar }, seg(EMPTY.repeat(cells - filled), C::DarkGray)]
}

/// The exceptions' sparkline in braille in NERV mode, `levels` the blocks it's drawn in.
pub fn sparkline(ui: &Ui, bars: String, levels: &[&str; 8]) -> String {
    if labels(ui).is_none() {
        return bars;
    }
    let braille = |bar: char| levels.iter().position(|level| level.chars().eq([bar])).map_or(" ", |at| BRAILLE[at]);
    bars.chars().map(braille).collect()
}

/// A card's top edge, `cells` of it: STARVING plated in its middle while app `index`'s thread pool starves in NERV
/// mode.
pub fn edge(ui: &Ui, controller: &Controller, index: usize, cells: usize) -> String {
    let plain = || EDGE.repeat(cells);
    let Some(labels) = labels(ui).filter(|_| starving(controller, index)) else { return plain() };
    let plate = format!("{}{}{}", PLATE.0, pair(labels, STARVING), PLATE.1);
    let Some(rest) = cells.checked_sub(plate.width()) else { return plain() };
    format!("{}{plate}{}", EDGE.repeat(rest / 2), EDGE.repeat(rest - rest / 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_queue_is_over_its_target_only_while_the_pool_starves() {
        assert!((share((14.0, 10.0), true) - 1.4).abs() < 1e-9);
        assert!((share((14.0, 10.0), false) - 1.0).abs() < 1e-9, "at the line, not over it");
        assert!((share((5.0, 10.0), false) - 0.5).abs() < 1e-9);
        assert!(share((14.0, 0.0), true) > 1.0, "the default target: any queue of a starving pool");
        assert!(share((14.0, 0.0), false).abs() < 1e-9, "a passing queue");
    }

    #[test]
    fn the_braille_sparkline_never_falls_as_its_levels_rise() {
        let dots = |glyph: &str| glyph.chars().map(|c| (u32::from(c) - 0x2800).count_ones()).sum::<u32>();
        assert!(BRAILLE.windows(2).all(|pair| dots(pair[0]) <= dots(pair[1])));
        assert!(dots(BRAILLE[0]) < dots(BRAILLE[1]), "none is told from some");
    }
}
