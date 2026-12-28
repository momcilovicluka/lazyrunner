//! One request's two answers (`C` in `H`) and a suite's two runs (`C` in `T`) in NERV mode, with the plate of the
//! endpoints' phase plot ([`super::phase`]) by the same rule as there: the names either side of a `║` seam, what's
//! compared and how it did - and for a suite how many tests are IN PHASE of those both have. The rest of both screens
//! stays.

use std::time::{Duration, Instant};

use lazyrunner_core::run::compare::Comparison;
use lazyrunner_core::run::compare_all::{Rank, Side, rank, slower};
use lazyrunner_core::run::compare_suites::SuiteComparison;
use lazyrunner_core::run::suites::Outcome;

use super::super::super::Ui;
use super::super::super::jobs_motion::into;
use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::canvas::{hue, mix};
use super::super::nerv;
use super::phase::{Phase, plated, slower_words};
use super::{labels, plate};

/// How long the plate stays lit once it's decided.
const LIT: Duration = Duration::from_millis(300);
/// With fewer rows than this the plate's words stand in the names' row, and with fewer than this all of it does.
const PLATE_FROM: usize = 16;
const TWO_FROM: usize = 12;
const GAP: &str = "   ";
/// A bar's cell, and its last half.
const BAR: (&str, &str) = ("━", "╸");
const DIVIDER: &str = "║";

/// How one request's answers compare: as an endpoint's among all of them.
pub fn of_answers(comparison: &Comparison) -> Phase {
    Phase::of(&[rank(comparison)], false).unwrap_or(Phase::Undecided)
}

/// How a suite's runs compare: out of phase when a test passes in one only or a new one fails, a drift when the
/// tests both have come out the same but not all of it does, undecided when that says too little.
pub fn of_runs(found: &SuiteComparison) -> Phase {
    let (_, both) = found.in_both();
    let new_fails = found.only.iter().any(|only| only.test.outcome == Outcome::Failed);
    let ranks = [
        (!found.flipped.is_empty() || new_fails, Rank::Differs),
        (both > 0 && !(found.timed.is_empty() && found.only.is_empty()), Rank::Slower),
        (both == 0 || found.skipped_in_one > 0, Rank::Unsure),
        (true, Rank::Same),
    ];
    let ranks: Vec<Rank> = ranks.into_iter().filter_map(|(is, rank)| is.then_some(rank)).collect();
    Phase::of(&ranks, false).unwrap_or(Phase::Undecided)
}

/// `40.0× SLOWER HERE`, when one answer was by the endpoints' rule.
pub fn times(ui: &Ui, comparison: &Comparison) -> Option<Seg> {
    labels(ui)?;
    let (here, there) = (comparison.here.ms, comparison.there.ms);
    let side = slower(comparison)?;
    let (slow, fast) = if side == Side::Here { (here, there) } else { (there, here) };
    Some(seg(format!("{GAP}{}", slower_words(slow, fast, side)), C::Yellow))
}

/// ` IN PHASE 3/5`, of the tests both have.
pub fn in_phase(ui: &Ui, found: &SuiteComparison) -> Option<Vec<Seg>> {
    labels(ui)?;
    let share = match found.in_both() {
        (_, 0) => "–".into(),
        (same, both) => format!("{same}/{both}"),
    };
    let name = styled(" IN PHASE ", nerv::style(ui, hue::accent_dim(), true));
    Some(vec![name, seg(share, C::White)])
}

/// The heading in NERV mode: the names, what's compared and how it did, with the plate at their right; its words after
/// the names on a small screen. It says MEASURING until `decided`, and is lit for a moment then.
pub fn heading(
    ui: &Ui,
    told: [Vec<Seg>; 3],
    (phase, decided): (Option<Phase>, Option<Instant>),
    (width, rows): (usize, usize),
) -> Option<Vec<Vec<Seg>>> {
    let labels = labels(ui)?;
    let waits = super::super::super::stack::moving(ui) && decided.is_some_and(|at| ui.now < at);
    let phase = phase.map(|phase| if waits { Phase::Measuring } else { phase });
    let Some(phase) = phase else { return Some(kept(told, rows)) };
    let lit = into(ui, decided, LIT).filter(|_| !waits);
    let ink = lit.map_or(phase.color(), |through| mix(hue::bright(), phase.color(), through));
    if rows >= PLATE_FROM {
        return Some(plated(ui, told.to_vec(), (&plate(labels, phase.words()), ink), width));
    }
    let [mut names, what, how] = told;
    names.push(styled(format!("{GAP}{}", plate(labels, phase.words())), nerv::style(ui, ink, true)));
    Some(kept([names, what, how], rows))
}

/// The heading's rows without a plate, as many as a screen of `rows` has room for.
fn kept([names, what, how]: [Vec<Seg>; 3], rows: usize) -> Vec<Vec<Seg>> {
    let gap = vec![seg("  ", C::Gray)];
    match rows {
        PLATE_FROM.. => vec![names, what, how],
        TWO_FROM.. => vec![names, [what, gap, how].concat()],
        _ => vec![[names, gap.clone(), what, gap, how].concat()],
    }
}

/// The seam between two halves in NERV mode, as wide as the plain one; `lit` in green as the sweep passes it.
pub fn seam(ui: &Ui, lit: bool) -> Option<[Seg; 2]> {
    labels(ui)?;
    let color = if lit { hue::good() } else { hue::accent_dim() };
    Some([seg(" ", C::Gray), styled(DIVIDER, nerv::style(ui, color, lit))])
}

/// A bar `share` of `cells` long in NERV's lines, to half a cell, padded with spaces to `cells`.
pub fn bar(ui: &Ui, share: f64, cells: usize) -> Option<String> {
    labels(ui)?;
    let halves = (share.clamp(0.0, 1.0) * (cells * 2) as f64).round() as usize;
    let blank = cells - halves.div_ceil(2);
    Some(format!("{}{}{}", BAR.0.repeat(halves / 2), BAR.1.repeat(halves % 2), " ".repeat(blank)))
}
