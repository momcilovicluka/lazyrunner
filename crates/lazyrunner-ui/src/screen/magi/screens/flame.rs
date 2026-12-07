//! The flame chart (`Alt+p`) in NERV mode, as a heat analysis: while dotnet-trace samples, the column's title a
//! 捕捉 CAPTURE sight with an ellipse pulsing each second; each frame keeps its namespace's colour, segmented by a faint
//! `┊` every 5% of the CPU after its name, one over half the CPU in itself marked 過熱 OVERHEAT and, comparing, how
//! much slower (`▲`) or faster (`▼`) it got at its right end; the top frames' self time as level bars over a `╌` SAFETY LINE; and comparing, the two
//! captures' totals at either end of a contour band drifting across the top.

use unicode_width::UnicodeWidthStr;

use lazyrunner_core::run::Controller;

use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::super::{Overlay, Ui, stack};
use super::super::canvas::hue;
use super::super::nerv;
use super::{labels, plate};

const CAPTURE: (&str, &str) = ("捕捉", "CAPTURE");
const OVERHEAT: (&str, &str) = ("過熱", "OVERHEAT");
const SIGHT: &str = "⌖";
const ELLIPSE: &str = "⢎⡱";
const SAFETY_LINE: &str = " SAFETY LINE";
const TICK: char = '┊';
/// A tick every this share of the chart.
const TICKS: usize = 20;
/// Over this share of the CPU in itself, a frame overheats; past this one, its level bar crosses the safety line.
const OVER: f64 = 0.5;
const SAFE: f64 = 0.2;
/// The level bars' rows, each this share of the CPU, the safety line on the row that reaches `SAFE`.
const LEVELS: usize = 5;
const LEVEL: f64 = 0.1;
/// The contour band's braille, low to high, and how many cells a second it drifts.
const CONTOUR: [char; 4] = ['⣀', '⠤', '⠒', '⠉'];
const DRIFT: f64 = 6.0;
const CONTOUR_SPAN: f64 = 3.0;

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
    let ink = |share: f64| nerv::style(ui, if share > SAFE { hue::bad() } else { hue::good() }, false);
    let dim = nerv::style(ui, hue::accent_dim(), false);
    let rows = (1..=LEVELS).rev().map(|row| {
        let reach = row as f64 * LEVEL;
        let safety = (reach - SAFE).abs() < f64::EPSILON;
        let gap = if safety { "╌" } else { " " };
        let mut line = vec![styled(format!(" {gap}"), dim)];
        for &share in shares {
            line.push(if share >= reach { styled("┃", ink(share)) } else { styled(gap, dim) });
            line.push(styled(gap, dim));
        }
        if safety {
            line.push(styled(SAFETY_LINE, dim));
        }
        line
    });
    Some(rows.collect())
}

/// Comparing, the band across the top: this capture's total at the left, the one before's at the right, a contour
/// drifting between (still with reduced motion).
pub fn band(ui: &Ui, (now, before): (f64, f64), cells: usize) -> Option<Vec<Seg>> {
    labels(ui)?;
    let (left, right) = (format!(" + {now:.0} ms "), format!(" − {before:.0} ms"));
    let room = cells.saturating_sub(left.width() + right.width());
    let drift = if stack::moving(ui) { ui.seconds() * DRIFT } else { 0.0 };
    let contour: String = (0..room)
        .map(|at| {
            let height = ((at as f64 + drift) / CONTOUR_SPAN).sin() * 0.5 + 0.5;
            CONTOUR[((height * CONTOUR.len() as f64) as usize).min(CONTOUR.len() - 1)]
        })
        .collect();
    Some(vec![
        styled(left, nerv::style(ui, hue::bad(), true)),
        styled(contour, nerv::style(ui, hue::calm_dim(), false)),
        styled(right, nerv::style(ui, hue::good(), true)),
    ])
}

/// Whether the heat analysis moves this frame: the capture's ellipse while sampling, the contour while comparing.
pub fn moving(ui: &Ui, controller: &Controller) -> bool {
    let comparing = matches!(&ui.overlay, Some(Overlay::Flame(view)) if view.compare);
    labels(ui).is_some() && stack::moving(ui) && (comparing || controller.profiling.is_some())
}
