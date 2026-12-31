//! The health (`K` Tab Tab) in NERV mode, as 生命維持 · LIFE SUPPORT: the machine's bars as segmented gauges (`┃`
//! filled, `╎` empty) with 予備電力 · RESERVE ENERGY REMAINING after their legend, the memory's crossed `╂` at the
//! running apps' memory targets - the BORDER LINE; the picked app's targets as 生命 · LIFE level bars over a SAFETY LINE at the target, at the panel's end; each app a `UNIT` card with cut corners saying its EVA power - a stopped one's chart LCL PLANT ·
//! LOCKED, a well one OPEN - its chart brighter where it rises; the targets stamped 承認 or 否決 under 目標 · TARGETS, and
//! the alerts headed 警告 · WARNING, between hazard stripes while one waits.

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::health::Metric;

use super::super::super::Ui;
use super::super::super::last_run::LINE;
use super::super::super::seg::{EIGHTHS, Seg, seg, styled};
use super::super::super::theme::C;
use super::super::canvas::{hue, mix};
use super::super::labels::Labels;
use super::super::nerv;
use super::{health_runtime, labels, map, pair};

const UNIT: &str = "UNIT · ";
const LOCKED: &str = "LCL PLANT · LOCKED";
const OPEN: &str = "OPEN · ";
const TARGETS: (&str, &str) = ("目標", "TARGETS");
const WARNING: (&str, &str) = ("警告", "WARNING");
const STRIPES: &str = "╱╱╱";
const RESERVE: (&str, &str) = ("予備電力", "RESERVE ENERGY REMAINING");
/// Where the memory gauge crosses the running apps' memory targets, and what that is.
const BORDER: &str = "╂";
const BORDER_LINE: &str = "BORDER LINE";
const LIFE: (&str, &str) = ("生命", "LIFE");
/// The LIFE bars: their rows, each this share of a target (to half as much again), the SAFETY LINE at the target; the
/// first bar's cells in and each one's after the last; the metrics' names under them, in `Metric::ALL`'s order (the
/// runtime's, [`health_runtime::life`], come after them).
const LIFE_ROWS: usize = 3;
const LIFE_STEP: f64 = 0.5;
const TARGET: f64 = 1.0;
const LIFE_SPACING: (usize, usize) = (2, 4);
const SHORT_NAMES: [&str; 5] = ["p95", "5xx", "mem", "cpu", "grw"];
/// A gauge's filled segment and its empty one; the empty cells it was drawn with.
pub const FILLED: &str = "┃";
pub const EMPTY: &str = "╎";
const SHADE: &str = "░";
/// A card's corners: round, and cut.
const ROUND: [&str; 4] = ["╭", "╮", "╰", "╯"];
const CUT: [&str; 4] = ["╱", "╲", "╲", "╱"];
/// The not-responding probe.
const NOT_RESPONDING: &str = " · not responding";

/// The machine's bars (the first two of `capacity`'s lines) as segmented gauges in NERV mode, RESERVE ENERGY REMAINING
/// at the end of their legend, the memory's crossed where `border` falls.
pub fn gauges(ui: &Ui, lines: Vec<Vec<Seg>>, border: Option<f64>) -> Vec<Vec<Seg>> {
    let Some(labels) = labels(ui) else { return lines };
    let heading = styled(format!("  {}", pair(labels, RESERVE)), nerv::style(ui, hue::accent(), true));
    lines
        .into_iter()
        .enumerate()
        .map(|(row, line)| match row {
            0 => bordered(ui, segmented(line), border),
            1 => segmented(line),
            _ => line.into_iter().chain(std::iter::once(heading.clone())).collect(),
        })
        .collect()
}

/// Where the memory gauge's BORDER LINE falls: the running apps' memory targets, a share of the machine's memory.
pub fn border(controller: &Controller, machine_memory: f32) -> Option<f64> {
    let running = controller.apps.iter().zip(&controller.states).filter(|(_, state)| state.is_running());
    let targets: f64 = running.map(|(app, _)| Metric::Memory.target(&app.health)).sum();
    (targets > 0.0).then(|| targets / f64::from(machine_memory).max(1.0))
}

/// The memory gauge crossed `╂` where `border` (a share of it) falls, and the BORDER LINE named after its figures.
fn bordered(ui: &Ui, line: Vec<Seg>, border: Option<f64>) -> Vec<Seg> {
    let last = line.len().saturating_sub(1);
    let cells: usize = line.iter().take(last).skip(1).map(|part| part.text.chars().count()).sum();
    let Some(share) = border.filter(|_| cells > 0) else { return line };
    let at = ((share * cells as f64).round() as usize).min(cells - 1);
    let ink = nerv::style(ui, hue::bad(), true);
    let mut seen = 0;
    let crossed = line.into_iter().enumerate().flat_map(|(index, part)| {
        let count = if index > 0 && index < last { part.text.chars().count() } else { 0 };
        let cell = (seen..seen + count).contains(&at).then(|| at - seen);
        seen += count;
        match cell {
            Some(cell) => {
                let chars: Vec<char> = part.text.chars().collect();
                let (before, after) = (chars[..cell].iter().collect(), chars[cell + 1..].iter().collect());
                vec![Seg { text: before, ..part.clone() }, styled(BORDER, ink), Seg { text: after, ..part }]
            }
            None => vec![part],
        }
    });
    crossed.chain(std::iter::once(styled(format!(" · {BORDER} {BORDER_LINE}"), ink))).collect()
}

/// App `index`'s targets as LIFE level bars - each reading a share of its target, the SAFETY LINE at the target - the
/// metrics named under them beside LIFE, a .NET app's runtime's after the rest; none outside NERV mode.
pub fn life(ui: &Ui, controller: &Controller, index: usize) -> Vec<Vec<Seg>> {
    let Some(labels) = labels(ui) else { return Vec::new() };
    let health = &controller.apps[index].health;
    let share = |metric: Metric| {
        controller.reading(index, metric).map_or(0.0, |(value, _)| value / metric.target(health).max(f64::EPSILON))
    };
    let (lead, every) = LIFE_SPACING;
    let machine = Metric::ALL.into_iter().filter(|metric| !metric.runtime()).map(|metric| (share(metric), every));
    let named = SHORT_NAMES.iter().map(|&name| (name, every));
    let runtime = health_runtime::life(controller, index);
    let names: String = named
        .chain(runtime.iter().map(|&(name, _, cells)| (name, cells)))
        .map(|(name, cells)| format!("{name:<cells$}"))
        .collect();
    let shares: Vec<(f64, usize)> = machine.chain(runtime.iter().map(|&(_, share, cells)| (share, cells))).collect();
    let named = vec![
        styled(format!("{}{names}", " ".repeat(lead - 1)), nerv::style(ui, hue::accent_dim(), false)),
        styled(pair(labels, LIFE), nerv::style(ui, hue::accent(), true)),
    ];
    let bars = super::spaced_bars(ui, &shares, (LIFE_ROWS, LIFE_STEP, TARGET), lead);
    [bars, vec![named]].concat()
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

/// A card's chart in NERV mode: each cell brighter the higher its values, a cell over the target left red and the last
/// run's line dim.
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
                    if matches!(part.fg, C::Red | LINE) {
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
