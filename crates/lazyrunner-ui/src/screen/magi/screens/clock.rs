//! NERV mode's clocks: a time in a `┃ ┃` frame with words beside it - in three rows of line digits
//! ([`line_digits`](super::super::super::line_digits)), or spaced out in one row where there's no room for them.

use ratatui::style::Style;

use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::super::{Ui, line_digits};
use super::super::canvas::hue;
use super::super::{letter_spaced, nerv};

const FRAME: &str = "┃";
pub const MINUTE: u64 = 60;
pub const HOUR: u64 = 60 * MINUTE;

/// `seconds` as a clock reads it: `mm:ss`, or `h:mm:ss` from an hour.
pub fn face(seconds: f64) -> String {
    let whole = seconds.round().max(0.0) as u64;
    match whole >= HOUR {
        true => format!("{}:{:02}:{:02}", whole / HOUR, whole % HOUR / MINUTE, whole % MINUTE),
        false => format!("{:02}:{:02}", whole / MINUTE, whole % MINUTE),
    }
}

fn frame(ui: &Ui) -> Seg {
    styled(FRAME, nerv::style(ui, hue::accent(), false))
}

/// `face` in line digits, `lead` before its middle row, `beside` a row each.
pub fn big(ui: &Ui, (lead, face): (&str, &str), ink: Style, beside: [Seg; line_digits::ROWS]) -> Vec<Vec<Seg>> {
    let blank = " ".repeat(lead.chars().count());
    line_digits::face(face)
        .into_iter()
        .zip(beside)
        .enumerate()
        .map(|(row, (digits, said))| {
            let lead = if row == line_digits::ROWS / 2 { lead } else { &blank };
            let digits = styled(format!(" {lead}{digits} "), ink);
            vec![seg(" ", C::Gray), frame(ui), digits, frame(ui), seg("  ", C::Gray), said]
        })
        .collect()
}

/// `face` spaced out in a row, `lead` before it, `beside` after it.
pub fn small(ui: &Ui, (lead, face): (&str, &str), ink: Style, beside: Seg) -> Vec<Seg> {
    let face = styled(format!("  {lead}{}  ", letter_spaced(face)), ink);
    vec![seg(" ", C::Gray), frame(ui), face, frame(ui), seg("  ", C::Gray), beside]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_reads_minutes_and_seconds_then_hours() {
        assert_eq!(face(55.0), "00:55");
        assert_eq!(face(125.4), "02:05");
        assert_eq!(face(3725.0), "1:02:05");
    }
}
