//! An app's crashes (`Alt+x`) in NERV mode: the newest one's plate, 信号途絶 · SIGNAL LOST (暴走 · BERSERK once it's
//! held after a crash loop) with the app, its exit and when, in a `╔═╗` box - while the app stays down, 消失 · ORDERS
//! MISSING too; under it braille static that fizzes for a
//! moment as the box opens, then lies flat.

use std::time::{Duration, Instant};

use unicode_width::UnicodeWidthStr;

use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::super::{Overlay, Ui, stack};
use super::super::canvas::hue;
use super::super::nerv;
use super::super::sync::noise;
use super::{labels, pair};

const LOST: (&str, &str) = ("信号途絶", "SIGNAL LOST");
const BERSERK: (&str, &str) = ("暴走", "BERSERK");
const MISSING: (&str, &str) = ("消失", "MISSING");
/// The plate's box.
const BOX: [&str; 6] = ["╔", "═", "╗", "║", "╚", "╝"];
/// How long the static fizzes as the box opens, how often it changes, and the flat line after.
const FIZZ: Duration = Duration::from_millis(500);
const FRAME: Duration = Duration::from_millis(16);
const FLAT: char = '⠤';
const BRAILLE: u32 = 0x2800;
const DOTS: f64 = 255.0;

/// When the open crashes box opened.
fn opened(ui: &Ui) -> Option<Instant> {
    match ui.overlay {
        Some(Overlay::Crashes { opened, .. }) => Some(opened),
        _ => None,
    }
}

/// How long the static has fizzed, while it does: never with reduced motion.
fn fizzing(ui: &Ui) -> Option<Duration> {
    let since = ui.now.saturating_duration_since(opened(ui)?);
    (stack::moving(ui) && since < FIZZ).then_some(since)
}

/// Whether the static fizzes this frame.
pub fn moving(ui: &Ui) -> bool {
    labels(ui).is_some() && fizzing(ui).is_some()
}

/// The newest crash's plate `inner` cells wide - what it was, then `said` (the app, its exit, when), and the `missing`
/// app while it stays down - and the static under it; none outside NERV mode.
pub fn plate(ui: &Ui, berserk: bool, said: &str, inner: usize, missing: Option<&str>) -> Option<Vec<Vec<Seg>>> {
    let labels = labels(ui)?;
    let ink = nerv::style(ui, hue::bad(), true);
    let [left, level, right, side, bottom_left, bottom_right] = BOX;
    let words = format!(" {}   {said}", pair(labels, if berserk { BERSERK } else { LOST }));
    let gone =
        missing.map(|app| format!(" {}", pair(labels, (MISSING.0, &format!("{} {}", app.to_uppercase(), MISSING.1)))));
    let wide = inner.saturating_sub(2);
    let row = |words: &str| {
        let words = super::super::cut(words, wide);
        let pad = wide.saturating_sub(words.width());
        vec![styled(side, ink), styled(words, ink), seg(" ".repeat(pad), C::Gray), styled(side, ink)]
    };
    let fizz = fizzing(ui);
    let static_line: String = (0..inner)
        .map(|at| match fizz {
            Some(since) => {
                let frame = (since.as_millis() / FRAME.as_millis()) as i64;
                let dots = ((noise(frame * 1000 + at as i64) + 1.0) / 2.0 * DOTS) as u32;
                char::from_u32(BRAILLE + dots).unwrap_or(FLAT)
            }
            None => FLAT,
        })
        .collect();
    let rows = [
        Some(vec![styled(format!("{left}{}{right}", level.repeat(wide)), ink)]),
        Some(row(&words)),
        gone.as_deref().map(row),
        Some(vec![styled(format!("{bottom_left}{}{bottom_right}", level.repeat(wide)), ink)]),
        Some(vec![styled(static_line, nerv::style(ui, hue::accent_dim(), false))]),
    ];
    Some(rows.into_iter().flatten().collect())
}
