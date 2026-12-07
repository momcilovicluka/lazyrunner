//! The health (`K` Tab Tab) in NERV mode, as 生命維持 · LIFE SUPPORT: the machine's bars as segmented gauges (`┃`
//! filled, `╎` empty), each app a `UNIT` card with cut corners saying its EVA power - a stopped one's chart LCL PLANT ·
//! LOCKED, a well one OPEN - its chart brighter where it rises; the targets stamped 承認 or 否決 under 目標 · TARGETS, and
//! the alerts headed 警告 · WARNING, between hazard stripes while one waits.

use lazyrunner_core::run::Controller;

use super::super::super::Ui;
use super::super::super::seg::{EIGHTHS, Seg, seg};
use super::super::super::theme::C;
use super::super::canvas::{hue, mix};
use super::super::labels::Labels;
use super::super::nerv;
use super::{labels, map, pair};

const UNIT: &str = "UNIT · ";
const LOCKED: &str = "LCL PLANT · LOCKED";
const OPEN: &str = "OPEN · ";
const TARGETS: (&str, &str) = ("目標", "TARGETS");
const WARNING: (&str, &str) = ("警告", "WARNING");
const STRIPES: &str = "╱╱╱";
/// A gauge's filled segment and its empty one; the empty cells it was drawn with.
const FILLED: &str = "┃";
const EMPTY: &str = "╎";
const SHADE: &str = "░";
/// A card's corners: round, and cut.
const ROUND: [&str; 4] = ["╭", "╮", "╰", "╯"];
const CUT: [&str; 4] = ["╱", "╲", "╲", "╱"];
/// The not-responding probe.
const NOT_RESPONDING: &str = " · not responding";

/// The machine's bars (the first two of `capacity`'s lines) as segmented gauges in NERV mode.
pub fn gauges(ui: &Ui, lines: Vec<Vec<Seg>>) -> Vec<Vec<Seg>> {
    if labels(ui).is_none() {
        return lines;
    }
    lines
        .into_iter()
        .enumerate()
        .map(|(row, line)| match row {
            0 | 1 => segmented(line),
            _ => line,
        })
        .collect()
}

/// A bar's cells between its label and its figures: a filled one `┃`, an empty one `╎`.
fn segmented(line: Vec<Seg>) -> Vec<Seg> {
    let last = line.len().saturating_sub(1);
    line.into_iter()
        .enumerate()
        .map(|(at, part)| match at {
            0 => part,
            _ if at == last => part,
            _ => {
                let text = part
                    .text
                    .chars()
                    .map(|cell| match cell.to_string().as_str() {
                        SHADE => EMPTY,
                        filled if EIGHTHS.contains(&filled) => FILLED,
                        _ => " ",
                    })
                    .collect();
                Seg { text, ..part }
            }
        })
        .collect()
}

/// A card's corners.
pub fn corners(ui: &Ui) -> [&'static str; 4] {
    if labels(ui).is_some() { CUT } else { ROUND }
}

/// A card's name in NERV mode: `UNIT · ORDERS`.
pub fn unit(ui: &Ui, name: &str) -> Option<String> {
    labels(ui).map(|_| format!("{UNIT}{}", name.to_uppercase()))
}

/// A card's state after its name in NERV mode, while the app has a power: its words, and what its probe said.
pub fn state(ui: &Ui, controller: &Controller, index: usize) -> Option<Vec<Seg>> {
    let (words, color) = map::power(ui, controller, index)?;
    let mut said = vec![seg(words, color)];
    let probe = controller.last_probe(&controller.apps[index].key).filter(|_| controller.states[index].is_up());
    match probe {
        Some(probe) if probe.ok => said.push(seg(format!(" · {} ms", probe.ms), C::Green)),
        Some(_) => said.push(seg(NOT_RESPONDING, C::Red)),
        None => {}
    }
    Some(said)
}

/// A stopped card's chart in NERV mode.
pub fn locked(ui: &Ui) -> Option<&'static str> {
    labels(ui).map(|_| LOCKED)
}

/// What leads a well card's last line in NERV mode.
pub fn open(ui: &Ui) -> &'static str {
    if labels(ui).is_some() { OPEN } else { "" }
}

/// A card's chart in NERV mode: each cell brighter the higher its values, a cell over the target left red.
pub fn lit(ui: &Ui, rows: Vec<Vec<Seg>>, values: &[f32]) -> Vec<Vec<Seg>> {
    if labels(ui).is_none() || values.is_empty() {
        return rows;
    }
    let highest = values.iter().copied().fold(f32::EPSILON, f32::max);
    rows.into_iter()
        .map(|row| {
            let cells = row.len().max(1);
            row.into_iter()
                .enumerate()
                .map(|(cell, part)| {
                    if part.fg == C::Red {
                        return part;
                    }
                    let at = (cell * values.len() / cells).min(values.len() - 1);
                    let next = ((cell + 1) * values.len() / cells).clamp(at + 1, values.len());
                    let most = values[at..next].iter().copied().fold(0.0, f32::max);
                    let shade = mix(hue::good_dim(), hue::pale(), f64::from(most / highest));
                    Seg { style: Some(nerv::style(ui, shade, false)), ..part }
                })
                .collect()
        })
        .collect()
}

/// The targets' heading for `app` in NERV mode.
pub fn targets(labels: Option<Labels>, app: &str) -> Option<String> {
    labels.map(|labels| format!(" {} · {app}", pair(labels, TARGETS)))
}

/// A target's stamp in NERV mode: 承認 within it, 否決 over it.
pub fn stamp(labels: Option<Labels>, over: bool) -> Option<Seg> {
    let labels = labels?;
    Some(if over {
        seg(format!(" {}", labels.rejected()), C::Red)
    } else {
        seg(format!(" {}", labels.approve()), C::Green)
    })
}

/// The alerts' heading in NERV mode: between hazard stripes while one is waiting.
pub fn warning(labels: Option<Labels>, waiting: bool) -> Option<(String, C)> {
    let said = pair(labels?, WARNING);
    Some(if waiting { (format!(" {STRIPES} {said} {STRIPES}"), C::Red) } else { (format!(" {said}"), C::DarkCyan) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_becomes_segments_and_keeps_its_label_and_figures() {
        let bar =
            vec![seg(" memory ▕", C::DarkGray), seg("██▌", C::Cyan), seg("░░", C::DarkGray), seg("▏ 2 GB", C::Gray)];
        let texts: Vec<String> = segmented(bar).into_iter().map(|part| part.text).collect();
        assert_eq!(texts, [" memory ▕", "┃┃┃", "╎╎", "▏ 2 GB"]);
    }

    #[test]
    fn stamps_and_headings_drop_the_japanese_when_asked() {
        let english = Some(Labels { english: true });
        assert_eq!(stamp(english, true).map(|stamp| stamp.text), Some(" REJECTED".into()));
        assert_eq!(stamp(Some(Labels::default()), false).map(|stamp| stamp.text), Some(" 承認".into()));
        assert_eq!(warning(english, true).map(|(said, _)| said), Some(" ╱╱╱ WARNING ╱╱╱".into()));
        assert_eq!(targets(Some(Labels::default()), "Orders"), Some(" 目標 · TARGETS · Orders".into()));
        assert!(stamp(None, true).is_none() && targets(None, "Orders").is_none());
    }
}
