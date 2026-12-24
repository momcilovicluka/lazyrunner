//! The audit (`A`) in NERV mode, as an Angel scan: each severity a pattern - 青 (blue, a confirmed Angel) for high and
//! critical, 橙 (orange, unconfirmed) for moderate and unknown - and an outdated-only package 旧式 · OUTDATED; a vulnerable
//! package's details open with a `BLOOD TYPE` card, a clean one reads パターン · NONE; a fixed one 目標沈黙 · TARGET
//! SILENCED; while it scans, 解析中 · ANALYZING with a strand of bases running down the right edge; the apps are the
//! SIGMA UNITS, the worst one a POLLUTED AREA.

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::audit::Severity;

use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::super::{Ui, stack};
use super::super::canvas::hue;
use super::super::nerv;
use super::{labels, pair, plate_lines};

const BLUE: &str = "青";
const ORANGE: &str = "橙";
const OUTDATED: (&str, &str) = ("旧式", "OUTDATED");
const NO_PATTERN: (&str, &str) = ("パターン", "NONE");
const SILENCED: (&str, &str) = ("目標沈黙", "TARGET SILENCED");
const ANALYZING: (&str, &str) = ("解析中", "ANALYZING");
const IDENTIFIED: (&str, &str) = ("使徒", "ANGEL IDENTIFIED");
const UNCONFIRMED: (&str, &str) = ("未確認", "PATTERN UNCONFIRMED");
const BLOOD_BLUE: &str = "BLOOD TYPE : BLUE";
const BLOOD_ORANGE: &str = "BLOOD TYPE : ORANGE";
const SIGMA: &str = "SIGMA UNITS";
const POLLUTED: &str = "POLLUTED AREA";
/// The strand the scan reads, how many rows of it run down the edge, and how many bases a second pass.
const STRAND: &[u8] = b"GATTACACGTTAGCCATGCAATCGGTCA";
const STRAND_ROWS: usize = 6;
const BASES_A_SECOND: f64 = 8.0;

/// A severity as a pattern, after a space: 青 for high and critical (critical bold), 橙 for moderate and unknown.
pub fn severity(ui: &Ui, severity: Severity) -> Option<Seg> {
    let labels = labels(ui)?;
    let name = severity.name().to_uppercase();
    let (text, color, bold) = match severity {
        Severity::Critical => (pair(labels, (BLUE, &name)), hue::bad(), true),
        Severity::High => (pair(labels, (BLUE, &name)), hue::bad(), false),
        Severity::Unknown | Severity::Moderate => (pair(labels, (ORANGE, &name)), hue::busy(), false),
        Severity::Low => (name, hue::accent_dim(), false),
        Severity::Info => (name, hue::calm(), false),
    };
    Some(styled(format!(" {text}"), nerv::style(ui, color, bold)))
}

/// An outdated-only package's severity cell.
pub fn outdated(ui: &Ui) -> Option<Seg> {
    Some(styled(format!(" {}", pair(labels(ui)?, OUTDATED)), nerv::style(ui, hue::accent_dim(), false)))
}

/// What the last scan fixed.
pub fn silenced(ui: &Ui) -> Option<Seg> {
    Some(styled(format!(" {}", pair(labels(ui)?, SILENCED)), nerv::style(ui, hue::good(), false)))
}

/// What a scan says it's doing, in place of the spinner's `scanning`.
pub fn analyzing(ui: &Ui) -> Option<String> {
    Some(pair(labels(ui)?, ANALYZING))
}

/// The details' first lines for a package: a vulnerable one's `BLOOD TYPE` card (blue for high and critical, orange
/// below) with its advisory and severity, `inner` cells wide; a clean one's パターン · NONE.
pub fn card(ui: &Ui, severity: Option<Severity>, advisory: Option<&str>, inner: usize) -> Option<Vec<Vec<Seg>>> {
    let labels = labels(ui)?;
    let Some(severity) = severity else {
        let none = styled(format!(" {}", pair(labels, NO_PATTERN)), nerv::style(ui, hue::accent_dim(), false));
        return Some(vec![vec![none]]);
    };
    let (blood, who, color) = match severity >= Severity::High {
        true => (BLOOD_BLUE, IDENTIFIED, hue::bad()),
        false => (BLOOD_ORANGE, UNCONFIRMED, hue::busy()),
    };
    let name = severity.name().to_uppercase();
    let which = advisory.map_or(name.clone(), |id| format!("{id} · {name}"));
    let words = [format!(" {blood}"), format!(" {}", pair(labels, who)), format!(" {which}")];
    let mut lines = plate_lines(ui, &words, color, inner);
    for line in &mut lines {
        line.insert(0, seg(" ", C::Gray));
    }
    Some(lines)
}

/// The apps pane's title.
pub fn units(ui: &Ui) -> Option<&'static str> {
    labels(ui).map(|_| SIGMA)
}

/// The app with the worst finding, high or worse - the first of them on a tie - and the row under it that says so.
pub fn polluted(ui: &Ui, controller: &Controller) -> Option<(usize, Vec<Seg>)> {
    labels(ui)?;
    let scans = controller.audits();
    let worst = |at: usize| controller.audit_apps().get(at).and_then(|app| scans.get(&app.key)?.worst());
    let apps = controller.audit_apps().len();
    let at = (0..apps).filter(|at| worst(*at) >= Some(Severity::High)).max_by_key(|at| (worst(*at), apps - at))?;
    Some((at, vec![styled(format!("     {POLLUTED}"), nerv::style(ui, hue::bad(), true))]))
}

/// The strand's bases down the right edge while a scan runs: one a row, read on as the scan goes (still with reduced
/// motion).
pub fn strand(ui: &Ui, controller: &Controller) -> Option<Vec<Seg>> {
    labels(ui)?;
    if controller.auditing().is_empty() {
        return None;
    }
    let read = if stack::moving(ui) { (ui.seconds() * BASES_A_SECOND) as usize } else { 0 };
    let ink = nerv::style(ui, hue::accent_dim(), false);
    let bases = (0..STRAND_ROWS).map(|row| char::from(STRAND[(row + read) % STRAND.len()]));
    Some(bases.map(|base| styled(format!(" {base}"), ink)).collect())
}

/// Whether the strand runs this frame.
pub fn moving(ui: &Ui, controller: &Controller) -> bool {
    labels(ui).is_some() && stack::moving(ui) && !controller.auditing().is_empty()
}
