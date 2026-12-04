//! The apps as EVA units, in NERV mode: each app's state gains its power - `EXTERNAL` while it runs, `主電源 · MAIN
//! POWER` while it starts or builds, `INTERNAL 04:59` once it crashed (counting down to its restart when it starts
//! again by itself, else from five minutes, and standing at `00:00` when that ends), `暴走 · BERSERK` blinking when it
//! crash-loops. It only adds to the state's own words.

use std::time::{Duration, Instant};

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::app::Status;

use super::super::Ui;
use super::super::seg::{Seg, seg};
use super::super::theme::C;
use super::labels::Labels;
use super::nerv;

/// The internal battery when nothing starts the app again.
const BATTERY: Duration = Duration::from_secs(300);
/// How often a second BERSERK blinks.
const BLINKS: f64 = 2.0;

/// An app's power.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    External,
    Main,
    /// The time left on its internal battery.
    Internal(Duration),
    Berserk,
}

impl Power {
    /// Its words.
    pub fn words(self, labels: Labels) -> String {
        let japanese = !labels.english;
        match self {
            Self::External => "EXTERNAL".into(),
            Self::Main if japanese => "主電源 · MAIN POWER".into(),
            Self::Main => "MAIN POWER".into(),
            Self::Internal(left) => {
                let seconds = left.as_secs_f64().ceil() as u64;
                format!("INTERNAL {:02}:{:02}", seconds / 60, seconds % 60)
            }
            Self::Berserk if japanese => "暴走 · BERSERK".into(),
            Self::Berserk => "BERSERK".into(),
        }
    }
}

/// App `index`'s power now (none while it's stopped or exited cleanly); `down` is when it was first seen down.
pub fn power(controller: &Controller, index: usize, now: Instant, down: Option<Instant>) -> Option<Power> {
    let state = &controller.states[index];
    let busy =
        |job: &Option<lazyrunner_core::run::controller::ToolJob>| job.as_ref().is_some_and(|job| job.key == state.key);
    let recovery = controller.recovery(&state.key);
    match state.status {
        _ if recovery.is_some_and(|recovery| recovery.held) => Some(Power::Berserk),
        _ if busy(&controller.building) || busy(&controller.npm_ci) => Some(Power::Main),
        Status::Running if state.is_up() => Some(Power::External),
        Status::Running => Some(Power::Main),
        Status::Exited(Some(0)) | Status::Stopped => None,
        Status::Exited(_) | Status::Error(_) => {
            if let Some((left, _)) = recovery.and_then(|recovery| recovery.left(now)) {
                return Some(Power::Internal(left));
            }
            let crashed = controller.crashes_of(&state.key).last().map(|crash| crash.at);
            let since = crashed.filter(|at| state.started_at.is_none_or(|started| *at >= started)).or(down);
            let gone = since.map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
            Some(Power::Internal(BATTERY.saturating_sub(gone)))
        }
    }
}

/// Whether app `index` is down with a power worth a clock.
fn down(controller: &Controller, index: usize) -> bool {
    matches!(controller.states[index].status, Status::Exited(code) if code != Some(0))
        || matches!(controller.states[index].status, Status::Error(_))
}

/// Notes when each app was first seen down, and forgets the ones up again.
pub fn note(ui: &mut Ui, controller: &Controller) {
    let now = ui.now;
    let seen = &mut ui.magi.nerv.down;
    for (index, state) in controller.states.iter().enumerate() {
        if down(controller, index) {
            seen.entry(state.key.clone()).or_insert(now);
        } else {
            seen.remove(&state.key);
        }
    }
}

/// App `index`'s state words in NERV mode: its own, then its power.
pub fn dressed(ui: &Ui, controller: &Controller, index: usize, mut words: Vec<Seg>) -> Vec<Seg> {
    if !nerv::is_on(ui) {
        return words;
    }
    let key = &controller.states[index].key;
    let Some(power) = power(controller, index, ui.now, ui.magi.nerv.down.get(key).copied()) else { return words };
    let labels = ui.magi.labels.unwrap_or_default();
    let blinking = !ui.reduced_motion && (ui.seconds() * BLINKS * 2.0) as u64 % 2 == 1;
    let color = match power {
        Power::External => C::Green,
        Power::Main => C::Yellow,
        Power::Berserk if blinking => C::DarkRed,
        Power::Internal(_) | Power::Berserk => C::Red,
    };
    words.push(seg(format!("  {}", power.words(labels)), color));
    words
}

/// Whether a power moves: BERSERK blinking, INTERNAL counting down.
pub fn moving(ui: &Ui, controller: &Controller) -> bool {
    (0..controller.states.len()).any(|index| {
        let key = &controller.states[index].key;
        match power(controller, index, ui.now, ui.magi.nerv.down.get(key).copied()) {
            Some(Power::Berserk) => true,
            Some(Power::Internal(left)) => !left.is_zero(),
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_words_carry_the_time_and_the_japanese_only_decorates() {
        let japanese = Labels::default();
        assert_eq!(Power::Internal(Duration::from_millis(299_100)).words(japanese), "INTERNAL 05:00");
        assert_eq!(Power::Internal(Duration::from_secs(4)).words(japanese), "INTERNAL 00:04");
        assert_eq!(Power::Internal(Duration::ZERO).words(japanese), "INTERNAL 00:00");
        assert_eq!(Power::Main.words(japanese), "主電源 · MAIN POWER");
        assert_eq!(Power::Berserk.words(Labels { english: true }), "BERSERK");
    }
}
