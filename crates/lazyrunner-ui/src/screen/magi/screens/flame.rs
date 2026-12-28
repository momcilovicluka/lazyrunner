//! The flame chart (`Alt+p`) in NERV mode, as a heat analysis: while dotnet-trace samples, the column's title a
//! 捕捉 CAPTURE sight with an ellipse pulsing each second; each frame keeps its namespace's colour, segmented by a faint
//! `┊` every 5% of the CPU after its name, one over half the CPU in itself marked 過熱 OVERHEAT and, comparing, how
//! much slower (`▲`) or faster (`▼`) it got at its right end; the top frames' self time as level bars over a `╌` SAFETY
//! LINE; and comparing, the two captures' totals, and over the chart a contour that rises where a frame got slower and
//! falls where it got faster.

use unicode_width::UnicodeWidthStr;

use lazyrunner_core::run::Controller;

use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::super::{Ui, stack};
use super::super::canvas::hue;
use super::super::nerv;
use super::{labels, plate};

const CAPTURE: (&str, &str) = ("捕捉", "CAPTURE");
const OVERHEAT: (&str, &str) = ("過熱", "OVERHEAT");
const SIGHT: &str = "⌖";
const ELLIPSE: &str = "⢎⡱";
const TICK: char = '┊';
/// A tick every this share of the chart.
const TICKS: usize = 20;
/// Over this share of the CPU in itself, a frame overheats; past this one, its level bar crosses the safety line.
const OVER: f64 = 0.5;
const SAFE: f64 = 0.2;
/// The level bars' rows, each this share of the CPU, the safety line on the row that reaches `SAFE`.
const LEVELS: usize = 5;
const LEVEL: f64 = 0.1;
/// The first level bar's cells in, and each one's after the last.
const SPACING: (usize, usize) = (2, 2);
/// The contour, from much faster over the same to much slower, and what says so.
const CONTOUR: [&str; 5] = ["⣀", "⠤", "─", "⠒", "⠉"];
const MEANS: &str = "   ⠉ slower  ⣀ faster  ─ the same";
/// A change of fewer milliseconds than this is none.
const LEAST: f64 = 1.0;

/// The column's title while its app is sampled: the sight, the ellipse lit every other second (lit throughout with
/// reduced motion), then how long is left.
pub fn capture(ui: &Ui, bar: &str, left: f64) -> Option<Vec<Seg>> {
    let labels = labels(ui)?;
    let lit = !stack::moving(ui) || (ui.seconds() as u64).is_multiple_of(2);
    Some(vec![
        styled(format!("{SIGHT} {} ", plate(labels, CAPTURE)), nerv::style(ui, hue::good(), true)),
        styled(ELLIPSE, nerv::style(ui, if lit { hue::good() } else { hue::good_dim() }, false)),
        seg(format!(" {bar}{left:.0} s"), C::Magenta),
    ])
}

/// A frame's change when comparing, past `least` either way: `▲ +300 ms` slower, `▼ −100 ms` faster.
fn change_of(change: f64, least: f64) -> Option<String> {
    match () {
        _ if change > least => Some(format!("▲ +{change:.0} ms")),
        _ if change < -least => Some(format!("▼ −{:.0} ms", -change)),
        _ => None,
    }
}

/// A frame's bar text (`text`, already as wide as the bar) segmented: at its right end OVERHEAT when over half the
/// CPU is its own and, comparing, how much its time changed - both, else what fits first - and a `┊` after its name
/// wherever each 5% of the `chart` falls.
pub fn segmented(
    ui: &Ui,
    text: &str,
    (x, chart): (usize, usize),
    own: f64,
    (change, least): (f64, f64),
) -> Option<String> {
    let labels = labels(ui)?;
    let cells = text.width();
    let name = text.trim_end().width();
    let hot = (own > OVER).then(|| plate(labels, OVERHEAT));
    let tails = [
        [hot.clone(), change_of(change, least)].into_iter().flatten().collect::<Vec<_>>().join("  "),
        hot.unwrap_or_default(),
        change_of(change, least).unwrap_or_default(),
    ];
    let tail = tails.into_iter().find(|tail| !tail.is_empty() && name + 2 + tail.width() < cells);
    let text = match &tail {
        Some(tail) => format!("{}{}{tail} ", text.trim_end(), " ".repeat(cells - name - tail.width() - 1)),
        None => text.to_string(),
    };
    let ends = tail.map_or(cells, |tail| cells - tail.width() - 2);
    let every = (chart / TICKS).max(2);
    let mut at = 0;
    let mut out = String::new();
    for c in text.chars() {
        let blank = c == ' ' && at > name && at < ends;
        out.push(if blank && (x + at).is_multiple_of(every) { TICK } else { c });
        at += c.to_string().width();
    }
    Some(out)
}

/// The top frames' self time as level bars, a bar each, over the `╌` SAFETY LINE at 20% - red past it.
pub fn levels(ui: &Ui, shares: &[f64]) -> Option<Vec<Vec<Seg>>> {
    labels(ui)?;
    if shares.is_empty() {
        return None;
    }
    Some(super::level_bars(ui, shares, (LEVELS, LEVEL, SAFE), SPACING))
}

/// Comparing, the two captures' totals, this one's and the one before's, and how to read the contour.
pub fn band(ui: &Ui, (now, before): (f64, f64)) -> Option<Vec<Seg>> {
    labels(ui)?;
    Some(vec![
        styled(format!(" + {now:.0} ms "), nerv::style(ui, hue::bad(), true)),
        styled(format!(" − {before:.0} ms"), nerv::style(ui, hue::good(), true)),
        styled(MEANS, nerv::style(ui, hue::accent_dim(), false)),
    ])
}

/// Comparing, the contour over the chart: over each of its cells, how the frame on the CPU there changed (`changes`, in
/// ms) - all the way up or down from `most` on.
pub fn contour(ui: &Ui, changes: &[f64], most: f64) -> Option<Vec<Seg>> {
    labels(ui)?;
    let level = |change: f64| match change {
        change if change >= most.max(LEAST) => (CONTOUR[4], hue::bad()),
        change if change >= LEAST => (CONTOUR[3], hue::bad()),
        change if change <= -most.max(LEAST) => (CONTOUR[0], hue::good()),
        change if change <= -LEAST => (CONTOUR[1], hue::good()),
        _ => (CONTOUR[2], hue::accent_dim()),
    };
    let levels: Vec<_> = changes.iter().map(|change| level(*change)).collect();
    let runs = levels.chunk_by(|a, b| a == b);
    Some(runs.map(|run| styled(run[0].0.repeat(run.len()), nerv::style(ui, run[0].1, false))).collect())
}

/// Whether the heat analysis moves this frame: the capture's ellipse while sampling.
pub fn moving(ui: &Ui, controller: &Controller) -> bool {
    labels(ui).is_some() && stack::moving(ui) && controller.profiling.is_some()
}
