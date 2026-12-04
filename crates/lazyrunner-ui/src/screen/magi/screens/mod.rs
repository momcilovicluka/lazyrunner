//! The screens outside MAGI as NERV has them, while NERV mode is on: the requests as harmonics ([`requests`]), the
//! problems as a contamination alert ([`problems`]), the stack map as an operation map ([`map`]), the health as life
//! support ([`health`]). They only add - a title, a band, plates, a frame - and every figure, row and key stays.

pub mod health;
pub mod map;
pub mod problems;
pub mod requests;

use lazyrunner_core::run::Controller;

use super::super::screens::Screen;
use super::super::{Overlay, Ui};
use super::labels::Labels;
use super::nerv;

/// The screens' names in the bar.
const REQUESTS: (&str, &str) = ("通信記録", "REQUESTS");
const PROBLEMS: (&str, &str) = ("汚染警報", "PROBLEMS");
const MAP: (&str, &str) = ("作戦行動予想図", "OPERATION MAP");
const HEALTH: (&str, &str) = ("生命維持", "LIFE SUPPORT");

/// The decoration while NERV mode is on, else none.
pub fn labels(ui: &Ui) -> Option<Labels> {
    nerv::is_on(ui).then(|| ui.magi.labels.unwrap_or_default())
}

/// `japanese · ENGLISH`, or the English alone.
pub fn pair(labels: Labels, (japanese, english): (&str, &str)) -> String {
    if labels.english { english.into() } else { format!("{japanese} · {english}") }
}

/// A plate's words: `japanese ENGLISH`, or the English alone.
pub fn plate(labels: Labels, (japanese, english): (&str, &str)) -> String {
    if labels.english { english.into() } else { format!("{japanese} {english}") }
}

/// The open screen's name in the bar in NERV mode, for the screens that have one.
pub fn title(ui: &Ui, screen: Screen) -> Option<String> {
    let labels = labels(ui)?;
    let name = match (screen, &ui.overlay) {
        (Screen::Requests, _) => REQUESTS,
        (Screen::Problems, _) => PROBLEMS,
        (Screen::Stack, Some(Overlay::Stack { .. })) => MAP,
        (Screen::Stack, Some(Overlay::Health { .. })) => HEALTH,
        _ => return None,
    };
    Some(pair(labels, name))
}

/// Whether a NERV screen moves this frame: the harmonics running, the BORDER LINE marching.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    requests::moving(ui, controller) || problems::moving(ui)
}
