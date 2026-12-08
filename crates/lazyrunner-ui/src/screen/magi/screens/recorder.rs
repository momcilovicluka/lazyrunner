//! The apps' panes in NERV mode as recorders: ● RECORDING over a running app's pane, its dot pulsing while output
//! arrives; an error line marked 警告 · ALERT in the gutter, a warning 注意 · WARN.

use std::time::Duration;

use lazyrunner_core::output::Level;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::app::AppState;
use ratatui::style::Style;
use unicode_width::UnicodeWidthStr;

use super::super::super::Ui;
use super::super::super::columns::fit;
use super::super::super::seg::{Seg, styled};
use super::super::canvas::{hue, mix};
use super::super::nerv;
use super::labels;

const DOT: &str = "●";
const RECORDING: &str = " RECORDING ";
/// The stripe's cells kept right of the words.
const EDGE: usize = 1;
/// One breath of the dot, and how long after a line it keeps breathing.
const PULSE: Duration = Duration::from_millis(900);
const ARRIVING: Duration = Duration::from_secs(2);
const ALERT: (&str, &str) = ("警告", "ALERT");
const CAUTION: (&str, &str) = ("注意", "WARN");

/// Whether output is arriving at a running app's pane.
fn arriving(ui: &Ui, state: &AppState) -> bool {
    state.is_running()
        && state.output.last_line_at().is_some_and(|at| ui.now.saturating_duration_since(at) < PULSE.max(ARRIVING))
}

/// The stripe over a pane, with `● RECORDING` at its right end while its app runs (when it fits); the dot breathes
/// while output arrives, every frame, and holds still with reduced motion.
pub fn stripe(ui: &Ui, state: &AppState, stripe: Vec<Seg>, cells: usize) -> Vec<Seg> {
    let words = DOT.width() + 1 + RECORDING.width();
    let Some(room) = cells.checked_sub(words + EDGE).filter(|_| state.is_running() && labels(ui).is_some()) else {
        return stripe;
    };
    let dot = match state.output.last_line_at().filter(|_| arriving(ui, state)) {
        Some(_) if ui.reduced_motion => hue::bad(),
        Some(at) => {
            let turn = ui.now.saturating_duration_since(at).as_secs_f64() / PULSE.as_secs_f64();
            mix(hue::bad_dim(), hue::bad(), 0.5 + 0.5 * (turn * std::f64::consts::TAU).cos())
        }
        None => hue::bad_dim(),
    };
    let mut row = fit(stripe.clone(), room);
    row.extend([
        styled(" ", Style::default()),
        styled(DOT, nerv::style(ui, dot, true)),
        styled(RECORDING, nerv::style(ui, hue::accent(), true)),
    ]);
    row.extend(fit(stripe, EDGE));
    row
}

/// An error or warning line's gutter mark and its style, in NERV mode.
pub fn alert(ui: &Ui, level: Level) -> Option<(String, Style)> {
    let labels = labels(ui)?;
    let (words, color) = match level {
        Level::Error => (ALERT, hue::bad()),
        Level::Warn => (CAUTION, hue::accent()),
        Level::Info | Level::Debug => return None,
    };
    let word = if labels.english { words.1 } else { words.0 };
    Some((format!("{word} "), nerv::style(ui, color, true)))
}

/// Whether a recorder's dot breathes this frame.
pub fn moving(ui: &Ui, controller: &Controller) -> bool {
    labels(ui).is_some() && !ui.reduced_motion && controller.states.iter().any(|state| arriving(ui, state))
}
