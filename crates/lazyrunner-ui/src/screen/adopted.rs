//! An app running outside lazyrunner, adopted (#52): its column's dashed border - wiped in as it's adopted, filled
//! in to a solid one once it starts here - its `ext` chip (`gone` once it exits) and the log file it tails, the
//! panel's offer (`a adopts · ! kills`), and a body without a console: the probe's response time, CPU and memory.

use std::time::{Duration, Instant};

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::app::AppState;

use super::Ui;
use super::actions::Run;
use super::icons::{self, Icon};
use super::seg::{Seg, keycaps, on, seg};
use super::theme::C;

/// How long the dashes take to wipe in as it's adopted, and to fill in once it starts here.
const WIPE_IN: Duration = Duration::from_millis(240);
const FILL_IN: Duration = Duration::from_millis(300);
const DASH: &str = "┄";
const HEAVY_DASH: &str = "┅";
const SOLID: &str = "─";
const HEAVY_SOLID: &str = "━";
const DASHED_SIDE: &str = "┆";
const HEAVY_DASHED_SIDE: &str = "┇";
const EXT: &str = "ext";
const GONE: &str = "gone";
const ADOPT_KEY: &str = "a";
const KILL_KEY: &str = "!";

fn moving(ui: &Ui) -> bool {
    ui.motion.enabled && !ui.reduced_motion
}

/// How far `over` has run since `since`: done at once without motion.
fn progress(ui: &Ui, since: Option<Instant>, over: Duration) -> f64 {
    match since.filter(|_| moving(ui)) {
        Some(at) => (ui.now.saturating_duration_since(at).as_secs_f64() / over.as_secs_f64()).min(1.0),
        None => 1.0,
    }
}

/// How much of its border is dashed, 0 to 1.
pub fn dashed(ui: &Ui, state: &AppState) -> f64 {
    match &state.external {
        Some(external) if external.gone => 1.0,
        Some(_) => progress(ui, state.started_at, WIPE_IN),
        None => state.taken_over.map_or(0.0, |at| 1.0 - progress(ui, Some(at), FILL_IN)),
    }
}

/// Its title's rule: the dashed share first, solid after.
pub fn rule(ui: &Ui, state: &AppState, focused: bool, length: usize) -> String {
    let dashes = ((dashed(ui, state) * length as f64).round() as usize).min(length);
    let (dash, solid) = if focused { (HEAVY_DASH, HEAVY_SOLID) } else { (DASH, SOLID) };
    format!("{}{}", dash.repeat(dashes), solid.repeat(length - dashes))
}

/// The side between columns `left` and `right`: dashed while either one's border mostly is.
pub fn side(ui: &Ui, controller: &Controller, (left, right): (usize, usize), focused: bool) -> Option<&'static str> {
    let either = [left, right].iter().any(|&index| dashed(ui, &controller.states[index]) >= 0.5);
    either.then_some(if focused { HEAVY_DASHED_SIDE } else { DASHED_SIDE })
}

/// Its title's chip: `ext`, lit once as it's adopted, or `gone` once it exits - and the log file it tails.
pub fn chip(ui: &Ui, controller: &Controller, index: usize) -> Vec<Seg> {
    let state = &controller.states[index];
    let Some(external) = &state.external else { return Vec::new() };
    if external.gone {
        return vec![seg(format!(" {} {GONE}", icons::icon(ui.nerd, Icon::Exited)), C::DarkGray)];
    }
    let text = format!(" {} {EXT}", icons::icon(ui.nerd, Icon::External));
    let lit = progress(ui, state.started_at, super::motion::FLASH) < 1.0;
    let mut segs = vec![if lit { on(text, C::Black, C::Cyan) } else { seg(text, C::Cyan) }];
    if let Some(name) = external.log.as_ref().and_then(|log| log.path.file_name()) {
        let icon = icons::icon(ui.nerd, Icon::LogFile);
        segs.push(seg(format!(" {icon} {}", name.to_string_lossy()), C::DarkGray));
    }
    segs
}

/// The panel's offer when an app's port is held by itself, running outside lazyrunner: `a` first, the safe choice,
/// then `!` in red.
pub fn offer(ui: &Ui, controller: &Controller) -> Option<Vec<Seg>> {
    let conflict = controller.conflicts.iter().find(|conflict| conflict.from.is_some())?;
    let adopt = ui.keymap.first(&super::keymap::id(&Run::Adopt), ADOPT_KEY)?;
    let name = controller.app(&conflict.key).map_or(conflict.key.as_str(), |app| app.name.as_str());
    let from = conflict.from.as_deref().unwrap_or_default();
    let said = format!(" {name} is running outside lazyrunner ({from}, PID {}) · ", conflict.pid);
    let mut segs = vec![seg(said, C::Yellow)];
    segs.extend(keycaps(&adopt, C::Black, C::FocusBorder));
    segs.push(seg(" adopts", C::White));
    if let Some(kill) = ui.keymap.first(&super::keymap::id(&Run::KillPortUser), KILL_KEY) {
        segs.push(seg(" · ", C::DarkGray));
        segs.extend(keycaps(&kill, C::Black, C::Red));
        segs.push(seg(" kills", C::Red));
    }
    let more = controller.conflicts.len() - 1;
    if more > 0 {
        segs.push(seg(format!(" · {more} more held"), C::DarkGray));
    }
    Some(segs)
}

/// An adopted app with no log file to tail: what is known of it, large - the probe's response time, CPU and memory
/// as braille charts - under where it runs.
pub fn body(controller: &Controller, index: usize, cells: usize, rows: usize) -> Option<Vec<Vec<Seg>>> {
    let state = &controller.states[index];
    let external = state.external.as_ref().filter(|external| !external.gone && external.log.is_none())?;
    let mut lines = vec![
        vec![seg(format!(" running outside lazyrunner · {} · PID {}", external.from, external.pid), C::DarkGray)],
        vec![seg(" no console to read here - \"logFile\" in its profile names one to tail", C::DarkGray)],
    ];
    let charts = [
        ("response", &state.response_history, "ms", C::Cyan),
        ("cpu", &state.cpu_history, "%", C::Green),
        ("memory", &state.memory_history, "MB", C::Magenta),
    ];
    let each = rows.saturating_sub(lines.len()) / charts.len();
    let width = cells.saturating_sub(1);
    for (label, history, unit, color) in charts {
        let series: Vec<f32> = history.iter().copied().collect();
        let now = series.last().map_or_else(|| "-".to_string(), |value| format!("{value:.0} {unit}"));
        lines.push(vec![seg(format!(" {label} "), C::Gray), seg(now, color)]);
        if each > 1 {
            for row in super::health_draw::area(&series, None, (width, each - 1), color) {
                let mut line = vec![seg(" ", C::Gray)];
                line.extend(row);
                lines.push(line);
            }
        }
    }
    lines.truncate(rows);
    Some(lines.into_iter().map(|line| super::columns::fit(line, cells)).collect())
}

/// Whether a border is wiping in or filling in, or the `ext` chip is lit.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    let changing = |state: &AppState| {
        let share = dashed(ui, state);
        let lit = state.external.is_some() && progress(ui, state.started_at, super::motion::FLASH) < 1.0;
        (share > 0.0 && share < 1.0) || lit
    };
    moving(ui) && controller.states.iter().any(changing)
}
