//! The timeline (`~`) in NERV mode, as 予想図 · FORECAST: the activity strip's lanes drawn by the weight of a line -
//! `┊` quiet to `║` busiest, `╳` where an error was - the stretch on screen an orange band across them, `◀` at its
//! edge; a request's rule a double line, `╞═ GET /api/orders · 200 · 34 ms ═══`; a quiet stretch `── 空白 QUIET 4.2 s ──`.

use ratatui::style::Style;

use super::super::super::Ui;
use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::canvas::hue;
use super::super::nerv;
use super::{labels, plate};

const QUIET: (&str, &str) = ("空白", "QUIET");
/// A lane's cell by how busy it was, quiet to busiest; where an error was.
const WEIGHTS: [&str; 4] = ["┊", "│", "┃", "║"];
const ERROR: &str = "╳";
/// The band across the lanes on screen, and its edge.
const BAND: &str = "━";
const EDGE: &str = "◀";
/// A request's rule: its start and its line.
const RULE: (&str, &str) = ("╞═ ", "═");
const GAP_LINE: &str = "──";

/// How the strip is drawn in NERV mode: its edge (following, or scrolled back), the band, an error.
pub struct Band {
    edge: Style,
    live: Style,
    band: Style,
    error: Style,
}

/// The strip's look in NERV mode, else none.
pub fn band(ui: &Ui) -> Option<Band> {
    labels(ui)?;
    Some(Band {
        edge: nerv::style(ui, hue::accent(), true),
        live: nerv::style(ui, hue::accent_dim(), false),
        band: nerv::style(ui, hue::accent_dim(), false),
        error: nerv::style(ui, hue::bad(), true),
    })
}

impl Band {
    /// The edge beside a row: `◀` on the stretch on screen, in full orange while scrolled back.
    pub fn edge(&self, on: bool, live: bool) -> Seg {
        match on {
            true => styled(EDGE, if live { self.live } else { self.edge }),
            false => seg(" ", C::DarkGray),
        }
    }

    /// A lane's cell: `lines` against the `busiest` cell, an error crossed, the band where it's empty on screen.
    pub fn cell(&self, (lines, busiest): (usize, usize), error: bool, on: bool, color: C) -> Seg {
        match lines {
            0 if on => styled(BAND, self.band),
            0 => seg(" ", C::DarkGray),
            _ if error => styled(ERROR, self.error),
            lines => seg(WEIGHTS[(lines * WEIGHTS.len()).div_ceil(busiest.max(1)) - 1], color),
        }
    }
}

/// A request's rule in NERV mode: its method and path, its status in its colour, how long, then the double line.
pub fn rule(ui: &Ui, (method, path): (&str, &str), status: Seg, ms: f64, cells: usize) -> Option<Vec<Seg>> {
    let line = nerv::style(ui, hue::accent_dim(), false);
    labels(ui)?;
    Some(vec![
        styled(format!("{}{method} {path} · ", RULE.0), line),
        status,
        styled(format!(" · {ms:.0} ms "), line),
        styled(RULE.1.repeat(cells), line),
    ])
}

/// A quiet stretch of `seconds` in NERV mode.
pub fn gap(ui: &Ui, seconds: f64) -> Option<Seg> {
    let labels = labels(ui)?;
    Some(styled(
        format!("      {GAP_LINE} {} {seconds:.1} s {GAP_LINE}", plate(labels, QUIET)),
        nerv::style(ui, hue::accent_dim(), false),
    ))
}
