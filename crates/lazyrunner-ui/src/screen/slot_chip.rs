//! A column title's port chip in a worktree's slot (#36): `wt1 :5100 +100` - the slot and the port it listens on in
//! the worktree's colour, what it moved by dimmed. As the slot is taken the port rolls from its own to its moved one,
//! digit by digit like an odometer, then the `+100` fades in; with reduced motion it's there at once.

use std::time::{Duration, Instant};

use lazyrunner_core::run::Controller;
use ratatui::style::{Color, Modifier, Style};

use super::Ui;
use super::seg::{Seg, seg, styled};
use super::theme::C;

/// How long the port rolls, then how long its `+100` takes to fade in.
const ROLL: Duration = Duration::from_millis(250);
const FADE: Duration = Duration::from_millis(250);
/// Where a fade starts when the theme gives no background: black.
const DARK: (u8, u8, u8) = (0, 0, 0);
const RADIX: u32 = 10;

/// The port chip of app `key`'s title: ` :5000  ` in the main checkout, ` wt1 :5100 +100  ` in a slot.
pub fn chip(ui: &Ui, controller: &Controller, key: &str) -> Vec<Seg> {
    let Some(port) = controller.port(key) else { return vec![seg("  ", C::DarkGray)] };
    let slot = controller.slot();
    let (Some(name), Some(base)) = (slot.name(), controller.base_port(key)) else {
        return vec![seg(format!(" :{port}  "), C::DarkGray)];
    };
    if base == port {
        return vec![seg(format!(" :{port}  "), C::DarkGray)];
    }
    let color = super::worktrees::color(&controller.root);
    let since = ui.slot_chip.filter(|(number, _)| *number == slot.number).map(|(_, at)| at);
    let (rolled, faded) = progress(ui, since);
    let shown = rolling(base, port, rolled);
    let moved = format!(" +{}", port - base);
    vec![seg(format!(" {name} :{shown}"), color), fading(ui, moved, faded), seg("  ", C::DarkGray)]
}

/// How far the roll and then the fade have gone, each 0 to 1: both done without motion.
fn progress(ui: &Ui, since: Option<Instant>) -> (f64, f64) {
    let Some(at) = since.filter(|_| moving(ui)) else { return (1.0, 1.0) };
    let gone = ui.now.saturating_duration_since(at);
    let rolled = (gone.as_secs_f64() / ROLL.as_secs_f64()).min(1.0);
    let faded = (gone.saturating_sub(ROLL).as_secs_f64() / FADE.as_secs_f64()).min(1.0);
    (rolled, faded)
}

fn moving(ui: &Ui) -> bool {
    ui.motion.enabled && !ui.reduced_motion
}

/// The port `share` of the way from `from` to `to`: each digit turns on its own towards its new one, as an
/// odometer's wheels do.
pub fn rolling(from: u16, to: u16, share: f64) -> String {
    let (from, to) = (from.to_string(), to.to_string());
    let width = from.len().max(to.len());
    let (from, to) = (format!("{from:0>width$}"), format!("{to:0>width$}"));
    let digits = from.chars().zip(to.chars()).map(|(old, new)| {
        let (old, new) = (old.to_digit(RADIX).unwrap_or(0), new.to_digit(RADIX).unwrap_or(0));
        let turns = (new + RADIX - old) % RADIX;
        let turned = (f64::from(turns) * share).floor() as u32;
        char::from_digit((old + turned) % RADIX, RADIX).unwrap_or('0')
    });
    let shown: String = digits.collect();
    let lead = shown.len() - shown.trim_start_matches('0').len();
    shown[lead.min(shown.len() - 1)..].to_string()
}

/// `text` dimmed, `share` of the way from the background: a colour of its own while it fades, the theme's once in.
fn fading(ui: &Ui, text: String, share: f64) -> Seg {
    let target = ui.theme.rgb(C::DarkGray);
    let Some(target) = target.filter(|_| share < 1.0) else {
        return styled(text, ui.theme.style(C::DarkGray, None).add_modifier(Modifier::DIM));
    };
    let from = ui.theme.background().unwrap_or(DARK);
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * share).round() as u8;
    let color = Color::Rgb(mix(from.0, target.0), mix(from.1, target.1), mix(from.2, target.2));
    styled(text, Style::new().fg(color).add_modifier(Modifier::DIM))
}

/// Each tick: a slot taken (as lazyrunner opens on a worktree, or moves to one) starts the chip's roll.
pub fn tick(ui: &mut Ui, controller: &Controller) {
    let number = controller.slot().number;
    if number > 0 && ui.slot_chip.is_none_or(|(shown, _)| shown != number) {
        ui.slot_chip = Some((number, ui.now));
    }
}

/// Whether a chip rolls or fades in.
pub fn animating(ui: &Ui) -> bool {
    moving(ui) && ui.slot_chip.is_some_and(|(_, at)| ui.now.saturating_duration_since(at) < ROLL + FADE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_port_rolls_digit_by_digit_from_its_own_to_its_moved_one() {
        assert_eq!(rolling(5000, 5100, 0.0), "5000");
        assert_eq!(rolling(5000, 5100, 1.0), "5100");
        assert_eq!(rolling(4200, 4500, 0.5), "4300", "each wheel turns its share of the way");
        assert_eq!(rolling(5090, 5190, 0.99), "5090", "a wheel turns whole steps");
        assert_eq!(rolling(9950, 10050, 1.0), "10050", "a port that gains a digit");
        assert_eq!(rolling(9950, 10050, 0.0), "9950");
    }
}
