//! The screens outside MAGI as NERV has them, while NERV mode is on: the requests as harmonics ([`requests`]), the
//! problems as a contamination alert ([`problems`]), the stack map as an operation map ([`map`]), the health as life
//! support ([`health`]), the migrations as TERMINAL DOGMA ([`migrations`]), the durations as operation time
//! ([`durations`]), the ports as a honeycomb ([`ports`]), the timeline as a forecast ([`timeline`]), a crash as a lost
//! signal ([`crashes`]), the database as the data banks ([`database`]), the audit as an Angel scan ([`audit`]), the
//! faults as an experiment ([`faults`]), the code map as a schematic ([`code`]), the flame chart as a heat analysis
//! ([`flame`]) and the palette as a SOUND ONLY monolith ([`palette`]). They only add - a title, a band,
//! plates, a frame - and every figure, row and key stays.

pub mod audit;
pub mod code;
pub mod crashes;
pub mod database;
pub mod durations;
pub mod faults;
pub mod flame;
pub mod health;
pub mod map;
pub mod migrations;
pub mod palette;
pub mod ports;
pub mod problems;
pub mod requests;
pub mod timeline;

use lazyrunner_core::run::Controller;
use unicode_width::UnicodeWidthStr;

use super::super::screens::Screen;
use super::super::seg::{Seg, seg, styled};
use super::super::theme::C;
use super::super::{Overlay, Ui};
use super::labels::Labels;
use super::nerv;

/// The screens' names in the bar.
const REQUESTS: (&str, &str) = ("通信記録", "REQUESTS");
const PROBLEMS: (&str, &str) = ("汚染警報", "PROBLEMS");
const MAP: (&str, &str) = ("作戦行動予想図", "OPERATION MAP");
const HEALTH: (&str, &str) = ("生命維持", "LIFE SUPPORT");
const DATABASE: (&str, &str) = ("記憶装置", "DATABASE");
const AUDIT: (&str, &str) = ("使徒識別", "AUDIT");
const CODE: (&str, &str) = ("系統図", "CODE MAP");
const FLAME: (&str, &str) = ("熱源分析", "FLAME");
const DURATIONS: (&str, &str) = ("活動時間", "DURATIONS");
const TIMELINE: (&str, &str) = ("予想図", "TIMELINE");
/// The migrations' name, the same in either language.
const MIGRATIONS: &str = "TERMINAL DOGMA · MIGRATIONS";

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

/// `words` in a `╔═╗` plate `inner` cells wide, in `color` (bold): cut to fit, padded to the right edge.
pub fn plate_box(ui: &Ui, words: &str, color: super::canvas::Rgb, inner: usize) -> Vec<Vec<Seg>> {
    plate_lines(ui, &[words], color, inner)
}

/// Lines of words in a `╔═╗` plate `inner` cells wide, in `color` (bold): each cut to fit, padded to the right edge.
pub fn plate_lines(ui: &Ui, lines: &[impl AsRef<str>], color: super::canvas::Rgb, inner: usize) -> Vec<Vec<Seg>> {
    let ink = nerv::style(ui, color, true);
    let wide = inner.saturating_sub(2);
    let mut plate = vec![vec![styled(format!("╔{}╗", "═".repeat(wide)), ink)]];
    for words in lines {
        let words = super::cut(words.as_ref(), wide);
        let pad = wide.saturating_sub(words.width());
        plate.push(vec![styled("║", ink), styled(words, ink), seg(" ".repeat(pad), C::Gray), styled("║", ink)]);
    }
    plate.push(vec![styled(format!("╚{}╝", "═".repeat(wide)), ink)]);
    plate
}

/// The open screen's name in the bar in NERV mode, for the screens that have one.
pub fn title(ui: &Ui, screen: Screen) -> Option<String> {
    let labels = labels(ui)?;
    let name = match (screen, &ui.overlay) {
        (Screen::Requests, _) => REQUESTS,
        (Screen::Problems, _) => PROBLEMS,
        (Screen::Stack, Some(Overlay::Stack { .. })) => MAP,
        (Screen::Stack, Some(Overlay::Health { .. })) => HEALTH,
        (Screen::Stack, Some(Overlay::Code(_))) => CODE,
        (Screen::Stack, Some(Overlay::Flame(_))) => FLAME,
        (Screen::Durations, _) => DURATIONS,
        (Screen::Timeline, _) => TIMELINE,
        (Screen::Database, _) => DATABASE,
        (Screen::Audit, _) => AUDIT,
        (Screen::Migrations, _) => return Some(MIGRATIONS.into()),
        _ => return None,
    };
    Some(pair(labels, name))
}

/// Whether a NERV screen moves this frame: the harmonics running, the BORDER LINE marching, a lost signal's static.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    requests::moving(ui, controller)
        || problems::moving(ui)
        || crashes::moving(ui)
        || audit::moving(ui, controller)
        || flame::moving(ui, controller)
}
