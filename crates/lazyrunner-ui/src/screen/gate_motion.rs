//! A build at the machine's run gate, in its column (#36, 1.158.0): while it waits for a slot its title says `queued
//! behind fix-login (claude-code): build Orders` with a dot that breathes slowly; when its turn comes a bright pulse
//! runs along the column's top rule from the left, and the build's spinner takes over. With reduced motion the dot
//! stays and nothing runs.

use std::time::Duration;

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::gate::Op;

use super::Ui;
use super::seg::{Seg, seg};
use super::theme::C;

/// The dot breathes once this long, through these.
const BREATH: Duration = Duration::from_millis(1600);
const BREATHING: [&str; 4] = ["·", "•", "●", "•"];
/// The pulse runs along the rule this long, this many cells wide.
const PULSE: Duration = Duration::from_millis(180);
const PULSE_CELLS: usize = 6;

fn moving(ui: &Ui) -> bool {
    ui.motion.enabled && !ui.reduced_motion
}

/// App `key`'s title state while its build waits at the gate: `• queued behind fix-login (you): build Orders`.
pub fn queued(ui: &Ui, controller: &Controller, key: &str) -> Option<Vec<Seg>> {
    if !controller.build_waiting() || !controller.build_queue.iter().any(|queued| queued == key) {
        return None;
    }
    let dot = if moving(ui) {
        let at = ui.now.duration_since(ui.started).as_millis() % BREATH.as_millis();
        BREATHING[(at * BREATHING.len() as u128 / BREATH.as_millis()) as usize]
    } else {
        "●"
    };
    Some(vec![seg(format!("{dot} {}", controller.gate_note(Op::Build)), C::DarkYellow)])
}

/// How far the pulse has run along app `key`'s rule, 0 to 1, just after its build's turn came.
fn pulse(ui: &Ui, controller: &Controller, key: &str) -> Option<f64> {
    let building = controller.building.as_ref().is_some_and(|job| job.key == key);
    let went = controller.gate_went(Op::Build).filter(|_| building && moving(ui))?;
    let gone = ui.now.saturating_duration_since(went);
    (gone < PULSE).then(|| gone.as_secs_f64() / PULSE.as_secs_f64())
}

/// App `key`'s top rule, `text` in `color`, with the pulse on it while it runs.
pub fn rule(ui: &Ui, controller: &Controller, key: &str, text: String, color: C) -> Vec<Seg> {
    let Some(share) = pulse(ui, controller, key) else { return vec![seg(text, color)] };
    let cells: Vec<char> = text.chars().collect();
    let head = ((share * cells.len() as f64).round() as usize).min(cells.len());
    let tail = head.saturating_sub(PULSE_CELLS);
    let part = |from: usize, to: usize| cells[from..to].iter().collect::<String>();
    vec![seg(part(0, tail), color), seg(part(tail, head), C::White), seg(part(head, cells.len()), color)]
}

/// Whether a queued build's dot breathes or its pulse runs.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    let pulsing = controller.building.as_ref().is_some_and(|job| pulse(ui, controller, &job.key).is_some());
    moving(ui) && (controller.build_waiting() || pulsing)
}
