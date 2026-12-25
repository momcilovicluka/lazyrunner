//! The build map in NERV mode: while a build runs, each project's box is an entry plug - 挿入 · ENTRY PLUG - filling
//! as it compiles against its usual time; the critical path is the 活動限界 · ACTIVITY LIMIT.

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::build_map::{BuildRun, ProjectState};
use lazyrunner_core::run::history::Kind;

use super::super::super::Ui;
use super::super::super::seg::{Seg, styled};
use super::super::canvas::hue;
use super::super::nerv;
use super::{labels, pair};

const PLUG: (&str, &str) = ("挿入", "ENTRY PLUG");
const LIMIT: (&str, &str) = ("活動限界", "ACTIVITY LIMIT");
const FULL: &str = "▰";
const EMPTY: &str = "▱";
const CELLS: usize = 6;
/// A building plug stops short of full until it's done; without a usual it creeps there, half full after this long.
const ALMOST_FULL: f64 = 0.95;
const HALF_WITHOUT_USUAL: f64 = 5.0;

/// How full each project's plug is while a build runs in NERV mode - a done one full, a queued one empty, a building
/// one its own time so far against its usual - and none for a failed or skipped one; empty outside it.
pub fn plugs(ui: &Ui, controller: &Controller, run: &BuildRun) -> Vec<Option<f64>> {
    if labels(ui).is_none() || !run.running() {
        return Vec::new();
    }
    let elapsed =
        controller.under_way(Kind::Build, &run.key).map(|since| ui.now.saturating_duration_since(since).as_secs_f64());
    let usual =
        |at: usize| controller.durations.usual(Kind::Project, &format!("{}/{}", run.key, run.projects[at].name));
    (0..run.projects.len())
        .map(|at| match run.state(at) {
            ProjectState::Done | ProjectState::UpToDate => Some(1.0),
            ProjectState::Queued => Some(0.0),
            ProjectState::Building => Some(filling(elapsed.map(|elapsed| elapsed - run.ready_at(at)), usual(at))),
            ProjectState::Failed | ProjectState::Unfinished | ProjectState::Skipped => None,
        })
        .collect()
}

/// A building plug: its own time against its usual, short of full; without one, creeping towards full.
pub fn filling(own: Option<f64>, usual: Option<f64>) -> f64 {
    let Some(own) = own.map(|own| own.max(0.0)) else { return 0.0 };
    let fill = match usual {
        Some(usual) if usual > 0.0 => own / usual,
        _ => own / (own + HALF_WITHOUT_USUAL),
    };
    fill.min(ALMOST_FULL)
}

/// A box's plug line: `挿入 · ENTRY PLUG ▰▰▰▱▱▱` and what the box said after it (its time, the spinner).
pub fn line(ui: &Ui, fill: f64, said: &str) -> Option<Vec<Seg>> {
    let labels = labels(ui)?;
    let full = ((fill.clamp(0.0, 1.0) * CELLS as f64).round() as usize).min(CELLS);
    let color = match () {
        _ if fill >= 1.0 => hue::good(),
        _ if fill > 0.0 => hue::accent(),
        _ => hue::calm_dim(),
    };
    Some(vec![
        styled(format!("{} ", pair(labels, PLUG)), nerv::style(ui, hue::accent_dim(), true)),
        styled(format!("{}{}", FULL.repeat(full), EMPTY.repeat(CELLS - full)), nerv::style(ui, color, false)),
        styled(format!(" {said}"), nerv::style(ui, color, false)),
    ])
}

/// What the critical path is called: `活動限界 · ACTIVITY LIMIT` in NERV mode.
pub fn limit(ui: &Ui) -> Option<String> {
    labels(ui).map(|labels| pair(labels, LIMIT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plug_fills_against_its_usual_and_stops_short_of_full() {
        assert_eq!(filling(None, Some(4.0)), 0.0, "not timed yet");
        assert_eq!(filling(Some(2.0), Some(4.0)), 0.5);
        assert_eq!(filling(Some(9.0), Some(4.0)), ALMOST_FULL, "past its usual, not done");
        assert_eq!(filling(Some(5.0), None), 0.5, "no usual: half after five seconds");
        assert!(filling(Some(500.0), None) <= ALMOST_FULL);
    }
}
