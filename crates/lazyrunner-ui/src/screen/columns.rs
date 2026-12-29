//! The columns: one per app (title, live numbers, output), side by side, with borders in the state colour of the
//! column on their left, and heavy ones in the theme's focus colour beside the focused column.

use std::time::{Duration, Instant};
use unicode_segmentation::UnicodeSegmentation;

use lazyrunner_core::links;
use lazyrunner_core::output::{ColumnView, Hue, Level, LevelFilter, OutputLine};
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::app::{AppState, Status};
use lazyrunner_core::run::browser;
use lazyrunner_core::run::compose::{self as services_of, State};
use lazyrunner_core::run::controller::compose;
use lazyrunner_core::run::entries::Entry;
use lazyrunner_core::run::{format_age, format_duration};
use serde_json::Value;
use unicode_width::UnicodeWidthStr;

use super::Ui;
use super::icons::{self, Icon};
use super::magi::{self, nerv};
use super::mouse::Target;
use super::seg::{Seg, aim, on, pad, seg, styled, take_cells, width};
use super::theme::C;

const ORBIT: [char; 4] = ['◐', '◓', '◑', '◒'];
pub const SPARKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
const DEFAULT_WIDTH: f64 = 33.0;
const MIN_WIDTH: usize = 12;
const SLOW_RESPONSE_MS: u64 = 1000;
/// Fresh output is white this long, then a brighter shade of its colour until this.
pub(super) const FRESH: Duration = Duration::from_millis(400);
pub(super) const SETTLING: Duration = Duration::from_millis(1000);
const SPARK_WIDTH: usize = 10;
/// A sparkline's braille: its left and right columns' dots from the bottom up.
const SPARK_BRAILLE: u32 = 0x2800;
const SPARK_LEFT: [u32; 4] = [0x40, 0x04, 0x02, 0x01];
const SPARK_RIGHT: [u32; 4] = [0x80, 0x20, 0x10, 0x08];
/// In NERV mode: the rows a stripe takes above and below the titles, and the title's row below the first.
const STRIPES: usize = 2;
const TITLE_ROW: usize = 2;
/// A stopped app's state breathes once in this many ticks.
const IDLE_BREATH: u64 = 16;
/// Narrower than this, `"layout": "auto"` stacks the apps top to bottom.
pub const STACK_BELOW: usize = 120;
/// A stacked app's fewest rows: its title, its numbers and a line of output.
const MIN_BAND: usize = 3;
/// The `"layout"` setting's values, in the order `|` goes through them.
pub const LAYOUTS: [&str; 3] = ["auto", "columns", "stacked"];

/// How fast the glint runs along a progress bar: a cell every 50 ms.
const GLINT_CELLS_PER_SECOND: f64 = 20.0;

/// The spinner's frame now: `"spinner"` in the settings, or lazyrunner's own.
pub fn spinner(ui: &Ui) -> &str {
    ui.spinner.frame(ui.now.saturating_duration_since(ui.started))
}

/// The `"layout"` setting: auto, columns or stacked.
pub fn layout(config: &Value) -> &'static str {
    let saved = config["layout"].as_str().unwrap_or_default();
    LAYOUTS.into_iter().find(|layout| *layout == saved).unwrap_or(LAYOUTS[0])
}

/// Whether the apps stack top to bottom at this width.
pub fn stacks(config: &Value, width: usize) -> bool {
    match layout(config) {
        "stacked" => true,
        "columns" => false,
        _ => width < STACK_BELOW,
    }
}

/// The relative sizes from `columnWidths` (33 each by default), as cells adding up to `total`, each `min` at least;
/// what rounding leaves over goes to the one at `spare`.
fn shares(controller: &Controller, keys: &[usize], total: usize, min: usize, spare: usize) -> Vec<usize> {
    let configured = &controller.config["columnWidths"];
    let weights: Vec<f64> = keys
        .iter()
        .map(|&i| configured.get(&controller.apps[i].key).and_then(serde_json::Value::as_f64).unwrap_or(DEFAULT_WIDTH))
        .collect();
    let sum: f64 = weights.iter().sum::<f64>().max(1.0);
    let mut widths: Vec<usize> =
        weights.iter().map(|weight| ((total as f64 * weight / sum).floor() as usize).max(min)).collect();
    let used: usize = widths.iter().sum();
    if let Some(share) = widths.get_mut(spare) {
        *share = (*share + total).saturating_sub(used).max(1);
    }
    widths
}

/// The building or npm ci progress for this app (both can run at once).
fn tool<'a>(
    controller: &'a Controller,
    key: &str,
) -> Option<(&'static str, &'a lazyrunner_core::run::controller::ToolJob)> {
    if let Some(job) = controller.building.as_ref().filter(|job| job.key == key) {
        return Some(("build", job));
    }
    let job = controller.npm_ci.as_ref().filter(|job| job.key == key)?;
    Some((if job.what == "npm ci" { "npmci" } else { "npminstall" }, job))
}

/// The app's colour for its title chip. An error line, an alert or a crash holds it red for a moment when nothing
/// moves; otherwise the title lights red and drains back to this (`Spot::Errored`).
pub fn tone(ui: &Ui, controller: &Controller, index: usize) -> C {
    let state = &controller.states[index];
    let still = ui.reduced_motion || !ui.motion.enabled;
    if still && state.flash_until.is_some_and(|until| ui.now < until) {
        return C::Red;
    }
    if tool(controller, &state.key).is_some() || controller.is_held(&state.key) {
        return C::Yellow;
    }
    match state.status {
        Status::Running if state.is_up() => C::Green,
        Status::Running => C::Yellow,
        Status::Exited(_) | Status::Error(_) => C::Red,
        Status::Stopped => C::DarkGray,
    }
}

/// The border colour: the state colour, dimmed (never flashes, so borders stay calm).
pub fn border(controller: &Controller, index: usize) -> C {
    let state = &controller.states[index];
    let alerts: Vec<bool> =
        controller.health.of(&state.key).filter(|breach| breach.alert()).map(|breach| breach.acknowledged).collect();
    if alerts.iter().any(|acknowledged| !acknowledged) {
        return C::Red;
    }
    if !alerts.is_empty() {
        return C::Yellow;
    }
    if tool(controller, &state.key).is_some() || controller.is_held(&state.key) {
        return C::DarkYellow;
    }
    match state.status {
        Status::Running if state.is_up() => C::DarkGreen,
        Status::Running => C::DarkYellow,
        Status::Exited(_) if state.external.is_some() => C::DarkGray,
        Status::Exited(_) | Status::Error(_) => C::DarkRed,
        Status::Stopped => C::DarkGray,
    }
}

/// A row cut or padded to exactly `cells`.
pub fn fit(segs: Vec<Seg>, cells: usize) -> Vec<Seg> {
    let mut out = Vec::new();
    let mut used = 0;
    for seg in segs {
        if used >= cells {
            break;
        }
        let text = if used + seg.text.width() > cells { take_cells(&seg.text, cells - used) } else { seg.text.clone() };
        used += text.width();
        out.push(Seg { text, ..seg });
    }
    if used < cells {
        out.push(seg(" ".repeat(cells - used), C::Gray));
    }
    out
}

/// The body rows, `rows` high: the apps side by side, or top to bottom (`"layout"`); in NERV mode under a header.
pub fn rows(ui: &mut Ui, controller: &Controller, total: usize, rows: usize) -> Vec<Vec<Seg>> {
    if !nerv::is_on(ui) || controller.apps.is_empty() {
        return columns(ui, controller, total, rows, false);
    }
    let mut lines = vec![nerv::header(ui, nerv::APPS, total)];
    lines.extend(columns(ui, controller, total, rows.saturating_sub(1), true));
    lines
}

/// The apps in `rows`, side by side or top to bottom; side by side in NERV mode, a row above and below the titles - a
/// hazard stripe round the focused one's.
fn columns(ui: &mut Ui, controller: &Controller, total: usize, rows: usize, nerv: bool) -> Vec<Vec<Seg>> {
    super::session::step(ui, controller);
    let panes = if nerv { rows.saturating_sub(STRIPES) } else { rows };
    ui.body_rows = panes.saturating_sub(2);
    let count = controller.apps.len();
    if count == 0 {
        return vec![Vec::new(); rows];
    }
    ui.focus = ui.focus.min(count - 1);
    let all: Vec<usize> = (0..count).collect();
    if count > 1 && stacks(&controller.config, total) {
        ui.body_rows = rows.saturating_sub(2);
        return stacked(ui, controller, &all, total, rows);
    }
    // Zoomed, the others are 0 wide: the focused one glides to the whole width, and back.
    let room = total.saturating_sub(count - 1);
    let slim = if ui.zoom {
        vec![false; count]
    } else {
        super::slim::of(controller, &all, room, MIN_WIDTH, super::slim::CELLS)
    };
    let target = if ui.zoom {
        all.iter().map(|&index| if index == ui.focus { room } else { 0 }).collect()
    } else {
        let share = |keys: &[usize], total: usize, spare: usize| shares(controller, keys, total, MIN_WIDTH, spare);
        super::slim::sizes(&all, &slim, room, super::slim::CELLS, share)
    };
    let glided = ui.motion.widths(&all, target, ui.now);
    let keys: Vec<usize> = all.iter().copied().filter(|&index| glided[index] > 0).collect();
    let mut widths: Vec<usize> = keys.iter().map(|&index| glided[index]).collect();
    // A column gone takes its border with it: the focused one (else the last) gets its cell.
    let wide = keys.iter().position(|&index| index == ui.focus).unwrap_or(keys.len().saturating_sub(1));
    if let Some(width) = widths.get_mut(wide) {
        *width += count - keys.len();
    }
    if let Some(cells) = keys.iter().position(|&index| index == ui.focus).map(|at| widths[at]) {
        ui.focus_cells = text_cells(controller, ui.focus, cells, panes);
    }
    let base = ui.links.len();
    let mut found = Vec::new();
    let mut columns: Vec<Vec<Vec<Seg>>> = keys
        .iter()
        .zip(&widths)
        .map(|(&index, &cells)| {
            if slim[index] {
                super::slim::pane(ui, controller, index, cells, panes)
            } else {
                pane(ui, controller, index, cells, panes, &mut found, base)
            }
        })
        .collect();
    ui.links.extend(found);
    if nerv {
        for ((column, &index), &cells) in columns.iter_mut().zip(&keys).zip(&widths) {
            let stripe = nerv::stripe(ui, cells, index == ui.focus);
            column.insert(0, magi::screens::recorder::stripe(ui, &controller.states[index], stripe.clone(), cells));
            column.insert(TITLE_ROW.min(column.len()), stripe);
        }
    }
    // Each border takes the state colour of the column on its left; both borders of the focused column are heavy
    // lines in the theme's focus colour. In NERV mode the others are dim orange.
    let separators: Vec<(Seg, Seg)> = (0..keys.len().saturating_sub(1))
        .map(|i| {
            let focused = ui.focus == keys[i] || ui.focus == keys[i + 1];
            let dashed = super::adopted::side(ui, controller, (keys[i], keys[i + 1]), focused);
            if focused {
                (seg(dashed.unwrap_or("┃"), C::FocusBorder), seg("┳", C::FocusBorder))
            } else if nerv {
                (nerv::border(ui, dashed.unwrap_or("│")), nerv::border(ui, "┬"))
            } else {
                let color = super::crashes::border(ui, controller, keys[i]);
                (seg(dashed.unwrap_or("│"), color), seg("┬", color))
            }
        })
        .collect();
    (0..rows)
        .map(|row| {
            let mut line = Vec::new();
            for (c, column) in columns.iter().enumerate() {
                if c > 0 {
                    let (side, top) = &separators[c - 1];
                    line.push(if row == 0 { top.clone() } else { side.clone() });
                }
                line.extend(column.get(row).cloned().unwrap_or_else(|| vec![seg(" ".repeat(widths[c]), C::Gray)]));
            }
            line
        })
        .collect()
}

/// The apps one below the other, the full width, sharing the height as columns share the width (the focused one
/// gets what's left over); when not all fit, the ones up to the focused one. Zoomed, the others are 0 high: the
/// focused one glides to the whole height, and back.
fn stacked(ui: &mut Ui, controller: &Controller, keys: &[usize], total: usize, rows: usize) -> Vec<Vec<Seg>> {
    let fits = (rows / MIN_BAND).max(1);
    let at = keys.iter().position(|&index| index == ui.focus).unwrap_or(0);
    let first = (at + 1).saturating_sub(fits).min(keys.len().saturating_sub(fits));
    let shown = &keys[first..keys.len().min(first + fits)];
    let slim = if ui.zoom {
        vec![false; shown.len()]
    } else {
        super::slim::of(controller, shown, rows, MIN_BAND, super::slim::BAND)
    };
    let target = if ui.zoom {
        shown.iter().map(|&index| if index == ui.focus { rows } else { 0 }).collect()
    } else if slim.contains(&true) {
        let share = |keys: &[usize], total: usize, spare: usize| {
            // The focused app gets the spare rows, else the last that isn't slim.
            let spare = keys.iter().position(|&index| index == ui.focus).unwrap_or(spare);
            shares(controller, keys, total, MIN_BAND, spare)
        };
        super::slim::sizes(shown, &slim, rows, super::slim::BAND, share)
    } else {
        shares(controller, shown, rows, MIN_BAND, at - first) // the focused app gets the spare rows
    };
    let heights = ui.motion.heights(shown, target, ui.now);
    let base = ui.links.len();
    let mut found = Vec::new();
    let mut lines = Vec::with_capacity(rows);
    for (&index, &band) in shown.iter().zip(&heights).filter(|(_, band)| **band > 0) {
        if index == ui.focus {
            ui.body_rows = band.saturating_sub(2);
            ui.focus_cells = text_cells(controller, index, total, band);
        }
        lines.extend(pane(ui, controller, index, total, band, &mut found, base));
    }
    ui.links.extend(found);
    lines.truncate(rows);
    lines.resize(rows, vec![seg(" ".repeat(total), C::Gray)]);
    lines
}

/// An app's title, numbers and output, `cells` wide and `rows` high.
fn pane(
    ui: &mut Ui,
    controller: &Controller,
    index: usize,
    cells: usize,
    rows: usize,
    found: &mut Vec<links::Target>,
    base: usize,
) -> Vec<Vec<Seg>> {
    let mut pane = vec![
        aim(title(ui, controller, index, cells), Target::Title(index)),
        aim(info(ui, controller, index, cells), Target::Title(index)),
    ];
    if super::select::holds(ui, index) {
        ui.motion.jump_scroll(index); // what's selected stays where it is as lines come
    }
    let scroll = ui.motion.scroll(index, controller.states[index].scroll, ui.now);
    let output = body(ui, controller, index, cells, rows.saturating_sub(2), scroll, found, base);
    let output = super::session::faded(ui, &controller.states[index].key, output);
    pane.extend(output.into_iter().map(|row| aim(row, Target::Output(index))));
    pane.truncate(rows);
    pane
}

/// The width of an app's text in a pane: a scrollbar takes the last cell.
fn text_cells(controller: &Controller, index: usize, cells: usize, rows: usize) -> usize {
    let scrollable = controller.states[index].output.len() > rows.saturating_sub(2);
    cells.saturating_sub(usize::from(scrollable))
}

fn title(ui: &mut Ui, controller: &Controller, index: usize, cells: usize) -> Vec<Seg> {
    let app = &controller.apps[index];
    let focused = index == ui.focus;
    let tone = tone(ui, controller, index);
    let marker = if focused { "▸ " } else { "" };
    let icon = icons::app(ui.nerd, app, controller.framework(&app.key));
    let (chip_fg, chip_bg) = if ui.motion.title_lit(index, ui.now) {
        (C::Black, C::White) // an action on it, or the focus just moved to it
    } else if tone == C::DarkGray {
        (C::White, tone)
    } else {
        (C::Black, tone)
    };
    let mut name = match controller.launch_choice(&app.key) {
        Some(choice) => format!("{} · {choice}", app.name),
        None => app.name.clone(),
    };
    if !controller.env_overrides(&app.key).is_empty() {
        name.push_str(" · env*"); // what it gets on this machine differs (the start sheet)
    }
    let levels = controller.log_levels(&app.key);
    match levels.iter().find(|level| level.category == lazyrunner_core::run::controller::DEFAULT) {
        Some(default) => name.push_str(&format!(" · {}", default.level)),
        None if !levels.is_empty() => name.push_str(" · log*"),
        None => {}
    }
    super::phases::note(ui, &app.key, super::phases::Phase::of(&controller.states[index]));
    super::phases::note_error(ui, index, &app.key, controller.states[index].flash_until);
    // Without Nerd Font icons a command app's language is a chip beside the plain icon: `■ py Pricing`.
    let chip = lazyrunner_core::apptypes::language(app)
        .filter(|_| !ui.nerd && app.icon.is_none())
        .map_or(String::new(), |language| format!("{} ", icons::language_chip(language)));
    let name = super::session::typed(ui, &app.key, name);
    let text = format!(" {marker}{icon} {chip}{name} ");
    // An action's flash wins, then an error's; else the chip moves as the app changes state.
    let mut segs = if ui.motion.title_lit(index, ui.now) {
        vec![on(text, chip_fg, chip_bg)]
    } else if let Some(lit) = ui.motion.lit(&super::motion::Spot::Errored(index), ui.now) {
        super::phases::errored(&text, lit, chip_fg, chip_bg)
    } else {
        super::phases::chip(ui, &app.key, text, chip_fg, chip_bg)
    };
    let chip_parts = segs.len();
    segs.extend(super::parsed::title(ui, &controller.states[index]));
    if super::diff::is_on(ui, &app.key) {
        segs.push(seg(format!(" {}", icons::icon(ui.nerd, Icon::Diff)), C::Cyan));
    }
    if let Some(recovery) = controller.recovery(&app.key) {
        segs.push(recovery_chip(ui, recovery));
    }
    segs.extend(live_chip(ui, controller, &app.key));
    segs.extend(super::adopted::chip(ui, controller, index));
    if let Some(tunnel) = controller.tunnel(&app.key) {
        segs.extend(super::share::chip(ui, controller, &app.key, tunnel));
    }
    let status = status(ui, controller, index);
    let status = magi::eva::dressed(ui, controller, index, status);
    segs.extend(services(ui, controller, &app.key, cells.saturating_sub(width(&segs) + width(&status) + 2)));
    let port = super::slot_chip::chip(ui, controller, &app.key);
    // A title that doesn't fit drops its port before its state is cut.
    let fits = width(&segs) + width(&port) + width(&status) <= cells;
    if fits {
        segs.extend(port);
    } else {
        segs.push(seg("  ", C::DarkGray));
    }
    segs.extend(status);
    let mut segs = ui.scrolling_row(segs, chip_parts + 1, cells);
    let used = width(&segs);
    let rule = if focused { "━" } else { "─" };
    let length = cells.saturating_sub(used + 1);
    // While it waits to start again after a crash, the rule drains with the wait.
    let drained = controller.recovery(&app.key).and_then(|recovery| recovery.left(ui.now));
    let drained = drained.map(|(_, share)| ((share * length as f64).ceil() as usize).min(length));
    let mut pulsing = 0;
    match drained {
        Some(lit) => {
            segs.extend([seg(format!(" {}", rule.repeat(lit)), C::Yellow), seg(rule.repeat(length - lit), C::DarkGray)])
        }
        None => {
            let rule = super::adopted::rule(ui, &controller.states[index], focused, length);
            let color = super::crashes::border(ui, controller, index);
            let rule = super::gate_motion::rule(ui, controller, &app.key, rule, color);
            pulsing = rule.len().saturating_sub(1);
            segs.push(seg(" ", color));
            segs.extend(rule);
        }
    }
    if focused {
        // The focused pane's whole title bar takes the theme's focus colours (the state chip and a draining rule keep
        // their own).
        let keep = if drained.is_some() { 2 } else { 0 };
        let count = segs.len();
        for (at, seg) in segs.iter_mut().enumerate().skip(chip_parts) {
            if at + keep < count {
                seg.fg = C::FocusText;
            }
            seg.bg = Some(C::FocusBack);
        }
        if let Some(pulse) = segs.len().checked_sub(2).filter(|_| pulsing > 0) {
            segs[pulse].fg = C::White;
        }
    }
    fit(segs, cells)
}

/// An app that starts again after a crash (#99): held after a loop (red), the wait to its next start draining with
/// the seconds left, or how many times it started again.
fn recovery_chip(ui: &Ui, recovery: &lazyrunner_core::run::controller::Recovery) -> Seg {
    let icon = icons::icon(ui.nerd, Icon::Reload);
    if recovery.held {
        return seg(format!(" {icon} held"), C::Red);
    }
    match recovery.left(ui.now) {
        Some((left, _)) => seg(format!(" {icon} {} · {}s", recovery.restarts, left.as_secs_f64().ceil()), C::Yellow),
        None => seg(format!(" {icon} {}", recovery.restarts), C::DarkYellow),
    }
}

/// A log category at another level for a while (#112): `± log Debug 9m` - with `+1` when there are more, and the
/// minutes of the one that ends first.
fn live_chip(ui: &Ui, controller: &Controller, key: &str) -> Option<Seg> {
    let live: Vec<_> = controller.live_levels().iter().filter(|live| live.app == key).collect();
    let first = live.first()?;
    let left = live.iter().map(|live| live.minutes_left(ui.now)).min().unwrap_or_default();
    let more = if live.len() > 1 { format!(" +{}", live.len() - 1) } else { String::new() };
    let icon = icons::icon(ui.nerd, Icon::Loud);
    Some(seg(format!(" {icon} log {}{more} {left}m", first.level), C::Magenta))
}

/// When a new line's colour next changes (white, then brighter than its own, then its own), while one still fades.
pub fn next_shade(output: &lazyrunner_core::output::Output, now: Instant) -> Option<Instant> {
    output
        .newest_first(0)
        .map(|line| (line.born, now.saturating_duration_since(line.born)))
        .take_while(|(_, age)| *age < SETTLING)
        .map(|(born, age)| born + if age < FRESH { FRESH } else { SETTLING })
        .min()
}

/// A progress bar that glides towards its target and shimmers while it waits; `id` keeps its position.
pub fn bar(ui: &mut Ui, fraction: f64, id: &str, animated: bool) -> String {
    const WIDTH: usize = 10;
    let target = fraction.clamp(0.0, 1.0);
    let shown = if animated { ui.glide(id, target) } else { target };
    let mut cells: Vec<char> = super::seg::eighths(shown, WIDTH).chars().collect();
    let full = cells.iter().take_while(|cell| **cell == '█').count();
    if animated && full > 1 && shown < 1.0 {
        cells[(ui.seconds() * GLINT_CELLS_PER_SECOND) as usize % full] = '▓'; // a light glint runs along the bar
    }
    format!("▕{}▏ ", cells.into_iter().collect::<String>())
}

fn status(ui: &mut Ui, controller: &Controller, index: usize) -> Vec<Seg> {
    let state = &controller.states[index];
    let key = state.key.clone();
    if let Some(profiling) = super::flame::title(ui, controller, &key) {
        return profiling;
    }
    let tick = ui.tick();
    let animated = !ui.reduced_motion;
    if let Some((kind, job)) = tool(controller, &key) {
        let elapsed = ui.now.saturating_duration_since(job.started).as_secs_f64();
        if kind == "build" && job.total > 0 {
            let done = job.done.min(job.total);
            let bar = bar(ui, done as f64 / job.total as f64, &format!("build:{key}"), animated);
            return vec![seg(
                format!(
                    "{} building {bar}{done}/{} · {}",
                    if animated { spinner(ui) } else { "●" },
                    job.total,
                    format_duration(elapsed)
                ),
                C::Yellow,
            )];
        }
        let estimate = controller.timing_estimate(kind, &key);
        let frame = if !animated {
            "●".to_string()
        } else if kind != "build" && !ui.spinner.custom {
            ORBIT[tick as usize % ORBIT.len()].to_string()
        } else {
            spinner(ui).to_string()
        };
        let verb = if kind == "build" {
            "building".to_string()
        } else if job.start_after {
            format!("{} → start", job.what)
        } else {
            job.what.to_string()
        };
        let bar =
            estimate.map_or(String::new(), |estimate| bar(ui, elapsed / estimate, &format!("{kind}:{key}"), animated));
        let eta = estimate.map_or(String::new(), |estimate| format!(" / ~{}", format_duration(estimate)));
        return vec![seg(format!("{frame} {verb} {bar}{}{eta}", format_duration(elapsed)), C::Yellow)];
    }
    if let Some(queued) = super::gate_motion::queued(ui, controller, &key) {
        return queued;
    }
    if let Some((left, settle)) =
        controller.rebuild_in(ui.now).filter(|_| controller.apps[index].traits().builds && state.is_running())
    {
        // Saving was noticed: the rebuild starts once it has been quiet for a moment.
        let waited = 1.0 - left.as_secs_f64() / settle.as_secs_f64();
        let bar = bar(ui, waited, &format!("rebuild:{key}"), animated);
        let reload = icons::icon(ui.nerd, Icon::Reload);
        return vec![seg(format!("{reload} change noticed {bar}rebuilding in {:.1}s", left.as_secs_f64()), C::Yellow)];
    }
    if let Some(waits) = controller.waiting_for(&key) {
        let dot = if animated && tick % 6 >= 3 { "○" } else { "◌" };
        return vec![seg(format!("{dot} waiting for {waits}"), C::DarkYellow)];
    }
    match &state.status {
        Status::Running if state.is_up() => {
            let up = format!("  up in {}", format_duration(state.up_after.unwrap_or_default()));
            if controller.port(&key).is_none() && controller.apps[index].traits().variants {
                let watching = icons::icon(ui.nerd, Icon::Watching);
                return vec![seg(format!("{watching} built, watching"), C::Green), seg(up, C::DarkGray)];
            }
            if controller.is_compose(&key) {
                // Its services' dots say how each is: the title keeps room for them.
                let up = up.trim_start().to_string();
                return vec![seg(format!("{} ", icons::icon(ui.nerd, Icon::Up)), C::Green), seg(up, C::DarkGray)];
            }
            if controller.port(&key).is_none() {
                // A worker: nothing to ask how fast it answers.
                return vec![
                    seg(format!("{} {RUNNING}", icons::icon(ui.nerd, Icon::Up)), C::Green),
                    seg(up, C::DarkGray),
                ];
            }
            let probe = controller.last_probe(&key);
            // Until its first answer the spinner stands where the up dot will.
            let mark = match probe {
                None if animated => spinner(ui).to_string(),
                _ => icons::icon(ui.nerd, Icon::Up).to_string(),
            };
            let mut segs = vec![seg(format!("{mark} "), C::Green)];
            segs.push(match probe {
                None => seg("checking…", C::DarkGray),
                Some(probe) if !probe.ok => {
                    seg(format!("{} not responding", icons::icon(ui.nerd, Icon::Exited)), C::Red)
                }
                Some(probe) => {
                    let code = if probe.code >= 400 { format!(" HTTP {}", probe.code) } else { String::new() };
                    let (ms, tint) = ui.roll(&format!("response:{key}"), probe.ms as f64, false, true);
                    if probe.ms >= SLOW_RESPONSE_MS {
                        seg(format!("slow {:.1}s{code}", ms / 1000.0), tint.unwrap_or(C::Yellow))
                    } else {
                        seg(format!("{ms:.0} ms{code}"), tint.unwrap_or(C::Green))
                    }
                }
            });
            segs.push(seg(up, C::DarkGray));
            segs
        }
        Status::Running => {
            // Not up yet: the dot pulses (a spinner of your own spins) and the bar fills against the usual startup
            // time.
            let elapsed =
                state.started_at.map_or(0.0, |started| ui.now.saturating_duration_since(started).as_secs_f64());
            let estimate = controller.timing_estimate("start", &key);
            let dot = match animated {
                true if ui.spinner.custom => spinner(ui).to_string(),
                true if tick % 6 >= 3 => "○".to_string(),
                _ => "●".to_string(),
            };
            let verb = controller.apps[index].traits().start_verb;
            let bar = estimate
                .map_or(String::new(), |estimate| bar(ui, elapsed / estimate, &format!("start:{key}"), animated));
            let eta = estimate.map_or(String::new(), |estimate| format!(" / ~{}", format_duration(estimate)));
            vec![seg(format!("{dot} {verb} {bar}{}{eta}", format_duration(elapsed)), C::Yellow)]
        }
        Status::Exited(code) => {
            let exited = icons::icon(ui.nerd, Icon::Exited);
            vec![seg(format!("{exited} exited (code {})", code.map_or("?".into(), |c| c.to_string())), C::Red)]
        }
        Status::Error(error) => vec![seg(format!("{} {error}", icons::icon(ui.nerd, Icon::Exited)), C::Red)],
        Status::Stopped => {
            // A stopped app's state breathes, faintly and slowly (not with reduced motion).
            let lit = animated && tick % IDLE_BREATH < IDLE_BREATH / 4;
            vec![seg(
                format!("{} stopped", icons::icon(ui.nerd, Icon::Stopped)),
                if lit { C::Gray } else { C::DarkGray },
            )]
        }
    }
}

/// A sparkline of the newest values in braille, two to a cell, each a bar of one to four dots from the bottom; `floor`
/// keeps small values small (3% CPU is a low bar, not a full one).
pub fn sparkline<'a>(values: impl DoubleEndedIterator<Item = &'a f32> + ExactSizeIterator, floor: f32) -> String {
    let recent: Vec<f32> = values.rev().take(SPARK_WIDTH).copied().collect::<Vec<_>>().into_iter().rev().collect();
    let max = recent.iter().copied().fold(floor, f32::max);
    let dots = |value: f32, column: &[u32; 4]| {
        let height = 1 + ((value / max * 3.999).floor() as usize).min(column.len() - 1);
        column[..height].iter().fold(0, |dots, dot| dots | dot)
    };
    // An odd number of values: the oldest cell has its right column only.
    let padded: Vec<Option<f32>> =
        std::iter::repeat_n(None, recent.len() % 2).chain(recent.iter().copied().map(Some)).collect();
    padded
        .chunks(2)
        .map(|pair| {
            let left = pair[0].map_or(0, |value| dots(value, &SPARK_LEFT));
            let right = pair.get(1).copied().flatten().map_or(0, |value| dots(value, &SPARK_RIGHT));
            char::from_u32(SPARK_BRAILLE + left + right).unwrap_or(' ')
        })
        .collect()
}

/// Its memory grew more than a fifth over the last minute (an alert of its own, #35).
fn memory_growing(state: &AppState) -> bool {
    state.memory_growth().is_some_and(|growth| growth > lazyrunner_core::run::health::GROWTH)
}

/// Second title line: live CPU and memory with sparklines, a .NET app's runtime (first when it's abnormal), the
/// response-time trend, requests, errors, the variant.
fn info(ui: &mut Ui, controller: &Controller, index: usize, cells: usize) -> Vec<Seg> {
    let nerd = ui.nerd;
    let state = &controller.states[index];
    let mut segs = vec![seg(" ", C::Gray)];
    let runtime = super::health_runtime::compact(ui, controller, index);
    if let Some((said, true)) = &runtime {
        segs.extend(said.iter().cloned());
        segs.push(seg("  ", C::Gray));
    }
    if state.scroll > 0 {
        let pause = icons::icon(nerd, Icon::Pause);
        segs.push(seg(format!("{pause} ↑{} · G follows  ", state.scroll), C::Magenta));
    }
    let running = state.is_running();
    if running && let Some(cpu) = state.cpu {
        let color = if cpu >= 80.0 {
            C::Red
        } else if cpu >= 40.0 {
            C::Yellow
        } else {
            C::Green
        };
        segs.push(seg("cpu ", C::DarkGray));
        let (cpu, tint) = ui.roll(&format!("column:{}:cpu", state.key), f64::from(cpu), false, true);
        segs.push(seg(format!("{cpu:>3.0}%"), tint.unwrap_or(color)));
        segs.push(seg(format!(" {}", sparkline(state.cpu_history.iter(), 25.0)), C::DarkCyan));
        segs.push(seg("  mem ", C::DarkGray));
        let memory = f64::from(state.memory_mb.unwrap_or_default());
        let (memory, tint) = ui.roll(&format!("column:{}:memory", state.key), memory, false, true);
        segs.push(seg(format!("{memory:.0} MB"), tint.unwrap_or(C::Gray)));
        if memory_growing(state) {
            segs.push(seg(format!(" {}", icons::icon(nerd, Icon::Growing)), C::Yellow));
        }
    }
    if let Some((said, false)) = runtime {
        segs.push(seg("  ", C::Gray));
        segs.extend(said);
    }
    if running && controller.port(&state.key).is_some() && !state.response_history.is_empty() {
        let slow = state.response_history.back().is_some_and(|ms| *ms >= SLOW_RESPONSE_MS as f32);
        segs.push(seg("  resp ", C::DarkGray));
        segs.push(seg(sparkline(state.response_history.iter(), 200.0), if slow { C::Yellow } else { C::DarkCyan }));
    }
    if running && !state.request_history.is_empty() {
        let last = state.request_history.back().copied().unwrap_or_default();
        segs.push(seg("  req ", C::DarkGray));
        segs.push(seg(format!("{} ", trim_number(last)), C::Gray));
        segs.push(seg(sparkline(state.request_history.iter(), 5.0), C::DarkMagenta));
    }
    if state.errors > 0 {
        segs.push(seg(format!("  {} {}", icons::icon(nerd, Icon::Fail), state.errors), C::Red));
    }
    if state.warnings > 0 {
        segs.push(seg(format!("  {} {}", icons::icon(nerd, Icon::Warnings), state.warnings), C::Yellow));
    }
    if state.filter != LevelFilter::All {
        segs.push(seg(format!("  {} {}", icons::icon(nerd, Icon::Filter), state.filter.label()), C::Cyan));
    }
    if let Some(mode) = controller.mode(&state.key) {
        segs.push(seg(format!("  {} · {}", mode.label, mode.script), C::DarkGray));
    }
    let keep = segs.len().saturating_sub(1);
    fit(ui.scrolling_row(segs, keep, cells), cells)
}

/// "1.5/s", "2/s".
/// One decimal, rounded half away from zero like PowerShell's '{0:0.#}' (1.25 is 1.3, not 1.2).
fn trim_number(value: f32) -> String {
    let text = format!("{:.1}", (value * 10.0).round() / 10.0);
    format!("{}/s", text.trim_end_matches('0').trim_end_matches('.'))
}

/// A line's own colour.
pub fn line_color(line: &OutputLine) -> C {
    match line.hue {
        Some(hue) => hue_color(hue),
        None => match line.level {
            Level::Error => C::Red,
            Level::Warn => C::Yellow,
            Level::Debug => C::DarkGray,
            Level::Info => C::Gray,
        },
    }
}

/// What an app that's up says when it has no port to answer on.
const RUNNING: &str = "running";
/// How slowly a starting service's dot breathes.
const BREATH: Duration = Duration::from_millis(1600);
/// How long the line that made a command app up stays outlined.
pub(super) const READY_OUTLINE: Duration = Duration::from_secs(3);
/// A bookmark's line found again flashes once, this long (#84).
pub(super) const FOUND_FLASH: Duration = Duration::from_millis(400);
/// The colours a compose app's services' lines are told apart by, in the order of its services.
const SERVICE_COLORS: [C; 8] =
    [C::Cyan, C::Magenta, C::Blue, C::Green, C::DarkCyan, C::DarkMagenta, C::DarkBlue, C::DarkGreen];

/// A service's state colour: a starting one breathes.
pub fn service_color(ui: &Ui, state: State) -> C {
    let breath = ui.now.saturating_duration_since(ui.started).as_millis() % BREATH.as_millis();
    match state {
        State::Starting if !ui.reduced_motion && breath >= BREATH.as_millis() / 2 => C::DarkYellow,
        state => hue_color(compose::hue(state)),
    }
}

/// Whether an app that's up waits for its first answer: its title's spinner says it's checking.
pub fn checking(controller: &Controller) -> bool {
    controller.states.iter().any(|state| {
        state.is_up() && controller.port(&state.key).is_some() && controller.last_probe(&state.key).is_none()
    })
}

/// Whether a column moves: a compose service's dot breathing, a ready line's outline going.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    let breathing = |key: &str| {
        controller.compose_services(key).is_some_and(|services| services.iter().any(|s| s.state == State::Starting))
    };
    let outlined =
        |state: &AppState| state.ready_at.is_some_and(|(_, at)| ui.now.saturating_duration_since(at) < READY_OUTLINE);
    controller.states.iter().any(outlined)
        || controller.states.iter().any(|state| found_flash(ui, state).is_some())
        || super::parsed::animating(ui)
        || controller.restarting()
        || (!ui.reduced_motion && controller.apps.iter().any(|app| breathing(&app.key)))
}

/// A marked line's edge: magenta, a bookmark's in the accent (dissolving into it just after it was kept).
pub(super) fn mark_color(ui: &Ui, state: &AppState, index: usize, number: u64) -> C {
    if state.bookmarked.contains_key(&number) { super::bookmarks::edge(ui, index, number) } else { C::Magenta }
}

/// The line a bookmark just found again, while it flashes (not with reduced motion).
pub(super) fn found_flash(ui: &Ui, state: &AppState) -> Option<u64> {
    let moving = ui.motion.enabled && !ui.reduced_motion;
    let (number, at) = state.found_at.filter(|_| moving)?;
    (ui.now.saturating_duration_since(at) < FOUND_FLASH).then_some(number)
}

/// The compose service a line of a compose app's is from.
fn line_service(composed: bool, text: &str) -> Option<&str> {
    if composed { services_of::split_line(text).map(|(service, _)| service) } else { None }
}

/// A compose service's colour in its column's gutter: by its place among the app's services.
fn service_tone(controller: &Controller, index: usize, service: &str) -> C {
    let app = &controller.apps[index];
    let named = app.command().and_then(|command| command.compose.as_ref()).map_or(&[][..], |compose| &compose.services);
    let polled = controller.compose_services(&app.key).unwrap_or_default();
    let at = named
        .iter()
        .position(|name| name == service)
        .or_else(|| polled.iter().position(|polled| polled.name == service).map(|at| at + named.len()))
        .unwrap_or_else(|| service.bytes().map(usize::from).sum());
    SERVICE_COLORS[at % SERVICE_COLORS.len()]
}

/// A compose app's services in its title, named when there's `room`, else just their dots: ● up, ◌ starting,
/// ✗ down, ✓ done.
fn services(ui: &Ui, controller: &Controller, key: &str, room: usize) -> Vec<Seg> {
    let Some(services) = controller.compose_services(key) else { return Vec::new() };
    let color = |state| service_color(ui, state);
    let named: Vec<Seg> = services
        .iter()
        .map(|service| seg(format!(" {} {}", compose::symbol(service.state), service.name), color(service.state)))
        .collect();
    if width(&named) <= room {
        return named;
    }
    let mut dots = vec![seg(" ", C::DarkGray)];
    dots.extend(services.iter().map(|service| seg(compose::symbol(service.state), color(service.state))));
    if width(&dots) <= room { dots } else { Vec::new() }
}

pub fn hue_color(hue: Hue) -> C {
    match hue {
        Hue::Gray => C::Gray,
        Hue::DarkGray => C::DarkGray,
        Hue::Cyan => C::Cyan,
        Hue::DarkCyan => C::DarkCyan,
        Hue::Green => C::Green,
        Hue::DarkGreen => C::DarkGreen,
        Hue::Yellow => C::Yellow,
        Hue::DarkYellow => C::DarkYellow,
        Hue::Red => C::Red,
        Hue::Magenta => C::Magenta,
        Hue::White => C::White,
    }
}

/// The brighter shade a fresh line settles through.
pub(super) fn bright(color: C) -> C {
    match color {
        C::Gray => C::White,
        C::DarkGray => C::Gray,
        C::DarkCyan => C::Cyan,
        C::DarkYellow => C::Yellow,
        C::DarkGreen => C::Green,
        C::DarkRed => C::Red,
        C::DarkMagenta => C::Magenta,
        other => other,
    }
}

/// How long ago an RFC 3339 time was, as the panel says durations.
fn ago(at: &str) -> Option<String> {
    let at = at.parse::<jiff::Timestamp>().ok()?;
    let seconds = jiff::Timestamp::now().duration_since(at).as_secs().max(0) as f64;
    Some(format_age(seconds))
}

/// A stopped app's last runs, from the durations: its last start and how long it took, its last build against its
/// usual, and its port - free, or who holds it.
fn last_runs(controller: &Controller, index: usize) -> Vec<String> {
    use lazyrunner_core::run::history::Kind;
    let key = &controller.apps[index].key;
    let mut lines = Vec::new();
    let last = |kind: Kind| controller.durations.item(kind, key).and_then(|item| item.runs.last().cloned());
    if let Some(run) = last(Kind::Start) {
        let when = ago(&run.at).map_or(String::new(), |ago| format!("{ago} ago"));
        lines.push(format!("last start {when} · up in {}", format_duration(run.sec)));
    }
    if let Some(run) = last(Kind::Build) {
        let when = ago(&run.at).map_or(String::new(), |ago| format!("{ago} ago"));
        let usual = controller
            .durations
            .usual(Kind::Build, key)
            .map_or(String::new(), |usual| format!(" (usual {})", format_duration(usual)));
        let said = if run.ok { format!("in {}{usual}", format_duration(run.sec)) } else { "failed".to_string() };
        lines.push(format!("last build {when} · {said}"));
    }
    if let Some(port) = controller.port(key) {
        let row = controller.port_map().rows.iter().find(|row| row.port == port);
        let holder = row.and_then(|row| row.holder.as_ref());
        lines.push(match holder {
            Some(holder) if let Some(from) = &holder.from => {
                format!("port {port} · held by {} ({from}, {}) - a in P adopts it", holder.name, holder.pid)
            }
            Some(holder) => format!("port {port} · held by {} ({}) - ! in P frees it", holder.name, holder.pid),
            None => format!("port {port} · free"),
        });
    }
    lines
}

/// What an empty column says, centred: a stopped app's keys as keycaps (in the focused column, where they act), how
/// it exited in red, or what hides every line and how to show them again.
fn empty_hint(
    ui: &Ui,
    controller: &Controller,
    index: usize,
    cells: usize,
    search: Option<&super::Search>,
) -> Vec<Vec<Seg>> {
    let state = &controller.states[index];
    let said = |text: String| vec![seg(text, C::DarkGray)];
    if state.output.is_empty() {
        // What the app is, in an empty column; the focused one's says what starts it too.
        let exited = icons::icon(ui.nerd, Icon::Exited);
        let line = match &state.status {
            Status::Stopped => said(match state.started_wall {
                _ if controller.is_held(&state.key) => "it starts once what it waits for is up".to_string(),
                None => "not started yet".to_string(),
                Some(at) => {
                    let at = jiff::ZonedDateTime::try_from(at).map(|at| at.strftime("%H:%M").to_string());
                    format!("stopped · started {}", at.unwrap_or_default())
                }
            }),
            Status::Exited(code) => {
                let code = code.map_or("?".into(), |code| code.to_string());
                vec![seg(format!("{exited} exited · code {code}"), C::Red)]
            }
            Status::Error(_) => vec![seg(format!("{exited} couldn't start"), C::Red)],
            Status::Running => return Vec::new(),
        };
        if !matches!(state.status, Status::Stopped) {
            return vec![line];
        }
        let mut hint = vec![line, Vec::new()];
        hint.extend(last_runs(controller, index).into_iter().map(said));
        if ui.focus != index {
            return hint;
        }
        let roomy = cells >= KEYCAP_ROOM;
        hint.extend([Vec::new(), key_hint("u", "starts it", roomy)]);
        if controller.apps[index].traits().builds {
            hint.push(key_hint("b", "builds it", roomy));
        }
        if controller.apps.len() > 1 {
            hint.push(key_hint("U", "starts all", roomy));
        }
        return hint;
    }
    let noun = match state.filter {
        LevelFilter::All => "",
        LevelFilter::Errors => "errors",
        LevelFilter::Warnings => "warnings or errors",
        LevelFilter::Info => "info, warnings or errors",
    };
    let lines = match (noun.is_empty(), search) {
        (false, Some(search)) => {
            vec![format!("No {noun}"), format!("match /{}", search.query), "f, Esc show all".into()]
        }
        (false, None) => vec![format!("No {noun}"), "f shows all".into()],
        (true, Some(search)) => vec!["Nothing matches".into(), format!("/{}", search.query), "Esc shows all".into()],
        (true, None) if !state.hidden.is_empty() => {
            vec!["Every line is hidden".into(), format!("{} lists them", super::hidden_lines::key_said(ui))]
        }
        (true, None) => Vec::new(),
    };
    lines.into_iter().map(said).collect()
}

/// The narrowest column whose keys get whole keycaps; a narrower one's are a cell each.
const KEYCAP_ROOM: usize = 16;

/// A key and what it does, as an empty column says it: the key a keycap, as the panel's hints have it (`roomy`), else
/// only the key's cell lit, so the hint still fits.
fn key_hint(key: &str, what: &str, roomy: bool) -> Vec<Seg> {
    let mut segs = if roomy { super::seg::keycaps(key, C::Black, C::Gray) } else { vec![on(key, C::Black, C::Gray)] };
    segs.push(seg(format!(" {what}"), C::DarkGray));
    segs
}

/// Output rows, newest at the bottom, wrapped to the width. New lines fade in; search matches are highlighted
/// (the current one in the focus colours, the others yellow).
#[allow(clippy::too_many_arguments)]
fn body(
    ui: &Ui,
    controller: &Controller,
    index: usize,
    column: usize,
    rows: usize,
    scroll: usize,
    found: &mut Vec<links::Target>,
    base: usize,
) -> Vec<Vec<Seg>> {
    if let Some(known) = super::adopted::body(controller, index, column, rows) {
        return known;
    }
    let state = &controller.states[index];
    let search = ui.search.as_ref().filter(|search| !search.query.is_empty() && search.key == state.key);
    let total = state.output.len();
    let list = shown_lines(state, search);
    let searching = search.is_some_and(|search| search.filter);
    // A filtered column (f, or a search that filters) says on its top row what it hides.
    let hidden = total - list.iter().map(|item| item.entry.map_or(1, |entry| entry.lines() as usize)).sum::<usize>();
    let left_out = super::hidden_lines::note(state).filter(|_| hidden > 0);
    let filtered = state.filter != LevelFilter::All || searching || left_out.is_some();
    let diff = super::diff::view(ui, state);
    let shown = list.len();
    let listed = diff.as_ref().map_or(0, |diff| 1 + diff.fixed_rows());
    let rows = rows.saturating_sub(usize::from(filtered) + listed);
    // More lines than rows: the last cells are the rail, a map of them.
    let rail = if shown > rows && rows > 0 && column > 1 { super::rail::width(column) } else { 0 };
    let cells = column - rail;
    let scroll = scroll.min(shown.saturating_sub(1));
    let copied = ui.motion.copied(index, ui.now);
    let just_found = found_flash(ui, state);
    let looked = ui.motion.looked(index, ui.now);
    let composed = controller.apps[index].command().is_some_and(|command| command.compose.is_some());
    let mut result: Vec<Vec<Seg>> = Vec::with_capacity(rows);
    // A parsed column draws its entries; the loop below draws a raw one's lines.
    let raw: &[Shown] = if state.view == ColumnView::Parsed {
        let frame = super::parsed::Frame { cells, rows, scroll, search, diff: diff.as_ref() };
        result = super::parsed::rows(ui, controller, index, &list, &frame, found, base);
        &[]
    } else {
        &list
    };
    for (at, item) in raw.iter().enumerate().rev().skip(scroll) {
        if result.len() >= rows {
            break;
        }
        let (position, line) = (item.position, item.line); // position: 0 = the oldest line kept
        let mut color = if item.context { C::DarkGray } else { line_color(line) };
        if links::library_frame(&line.text, state.frames()) {
            color = C::DarkGray; // a library's frame: the app's own stand out
        }
        let mut back = None;
        let age = ui.now.saturating_duration_since(line.born);
        if ui.reduced_motion {
            // New lines show in their own colour at once, no white flash fading out.
        } else if age < FRESH {
            color = C::White;
        } else if age < SETTLING {
            color = bright(color);
        }
        let number = state.output.number_at(position);
        let kind = diff.as_ref().and_then(|diff| diff.kind(number));
        if let (Some(diff), Some(kind)) = (&diff, kind) {
            color = diff.shade(kind, color);
        }
        if let Some(search) = search
            && search.matches(&line.text)
        {
            if search.index == Some(position) {
                let jumped =
                    ui.motion.lit(&super::motion::Spot::Match { app: index, line: position }, ui.now).is_some();
                (color, back) = if jumped { (C::Black, Some(C::White)) } else { (C::FocusText, Some(C::FocusBack)) };
            } else {
                (color, back) = (C::Black, Some(C::Yellow));
            }
        }
        if diff.as_ref().is_some_and(|diff| diff.at == Some(number))
            && ui.motion.lit(&super::motion::Spot::Match { app: index, line: position }, ui.now).is_some()
        {
            (color, back) = (C::Black, Some(C::White)); // n N just went to it
        }
        let ready = state
            .ready_at
            .filter(|(ready, since)| *ready == number && ui.now.saturating_duration_since(*since) < READY_OUTLINE);
        if ready.is_some() {
            (color, back) = (C::Black, Some(C::Green)); // what made it up
        }
        if looked.is_some_and(|lines| lines.contains(&line.text)) {
            (color, back) = (C::Black, Some(C::Magenta)); // an agent read it (follow mode)
        }
        if copied.is_some_and(|lines| lines.contains(&line.text)) {
            (color, back) = (C::Black, Some(C::Cyan)); // just copied
        }
        if just_found == Some(number) {
            (color, back) = (C::Black, Some(super::bookmarks::ACCENT)); // a bookmark found its line again
        }
        // A compose service's line: its prefix becomes a gutter in its colour, its name shown where it changes.
        let split = if composed { services_of::split_line(&line.text) } else { None };
        let (service, text) = split.map_or((None, line.text.as_str()), |(service, text)| (Some(service), text));
        let before = at.checked_sub(1).and_then(|before| line_service(composed, &list[before].line.text));
        let named = service.filter(|service| before != Some(*service));
        let tone = service.map(|service| service_tone(controller, index, service));
        // A page's error (#112): a globe before its first line.
        let globe = text.starts_with(browser::PREFIX).then(|| format!("{} ", icons::icon(ui.nerd, Icon::Globe)));
        let globe_room = globe.as_ref().map_or(0, |globe| globe.width());
        // NERV mode: an error's or a warning's mark in the gutter.
        let alert = (!item.context).then(|| magi::screens::recorder::alert(ui, line.level)).flatten();
        let alert_room = alert.as_ref().map_or(0, |(word, _)| word.width());
        let line_links = if back.is_none() { links::find_with(text, state.frames()) } else { Vec::new() };
        let ids: Vec<usize> = line_links
            .iter()
            .map(|link| {
                found.push(link.target.clone());
                base + found.len() - 1
            })
            .collect();
        let marked = state.marks.binary_search(&number).is_ok();
        let gutter = diff.as_ref().filter(|diff| diff.has_gutter());
        let service_room = service.map_or(0, |_| 1) + named.map_or(0, |name| name.width() + 1);
        let room = cells.saturating_sub(
            usize::from(marked) + usize::from(gutter.is_some()) + service_room + globe_room + alert_room,
        );
        let chunks = chunk(text, room);
        let starts: Vec<usize> = chunks
            .iter()
            .scan(0, |at, text| {
                let start = *at;
                *at += text.len();
                Some(start)
            })
            .collect();
        let whole = text;
        for (text, &start) in chunks.iter().zip(&starts).rev() {
            let length = text.len();
            if result.len() >= rows {
                break;
            }
            let mut segs = if line_links.is_empty() {
                let text = if back.is_some() { pad(text, room) } else { text.clone() };
                vec![Seg {
                    text,
                    fg: color,
                    bg: back,
                    style: None,
                    target: None,
                    underline: false,
                    strike: false,
                    source: None,
                }]
            } else {
                linked(text, start, &line_links, &ids, color, index)
            };
            let from = line.text.len() - whole.len() + start;
            segs = super::select::sourced(segs, number, from, from + length);
            if let Some(globe) = &globe {
                segs.insert(0, seg(if start == 0 { globe.clone() } else { " ".repeat(globe_room) }, color));
            }
            if let Some((word, style)) = &alert {
                segs.insert(0, styled(if start == 0 { word.clone() } else { " ".repeat(alert_room) }, *style));
            }
            if let Some(tone) = tone {
                let name = named.filter(|_| start == 0).map_or(" ".repeat(service_room - 1), |name| format!("{name} "));
                segs.insert(0, seg(name, tone));
                segs.insert(0, seg("▎", tone));
            }
            if marked {
                segs.insert(0, seg("▌", mark_color(ui, state, index, number)));
            }
            if let Some(diff) = gutter {
                segs.insert(0, diff.gutter(kind, start == 0));
            }
            result.push(fit(segs, cells));
        }
    }
    if shown == 0 {
        let mut hint = empty_hint(ui, controller, index, cells, search.filter(|_| searching));
        let blank = || vec![seg(" ".repeat(cells), C::Gray)];
        // The lines start together, the block centred by its widest; an app's own empty column has its icon over it,
        // when there's room.
        let widest = hint.iter().map(|segs| width(segs)).max().unwrap_or(0);
        let left = cells.saturating_sub(widest) / 2;
        if state.output.is_empty() && !hint.is_empty() && hint.len() + 2 <= rows {
            let app = &controller.apps[index];
            let icon = icons::app(ui.nerd, app, controller.framework(&app.key)).to_string();
            let centred = " ".repeat(widest.saturating_sub(icon.width()) / 2);
            hint.splice(0..0, [vec![seg(format!("{centred}{icon}"), C::Gray)], Vec::new()]);
        }
        let top = rows.saturating_sub(hint.len()) / 2;
        let mut block: Vec<Vec<Seg>> = (0..top).map(|_| blank()).collect();
        block.extend(hint.into_iter().take(rows - top).map(|segs| {
            let mut row = vec![seg(" ".repeat(left), C::Gray)];
            row.extend(segs);
            fit(row, cells)
        }));
        block.resize_with(rows, blank);
        result = block.into_iter().rev().collect();
    }
    while result.len() < rows {
        result.push(vec![seg(" ".repeat(cells), C::Gray)]);
    }
    result.reverse();
    super::parsed::reveal(ui, index, &mut result);
    super::select::paint(ui, index, &mut result);
    if rail > 0 {
        super::rail::add(ui, state, index, &list, search, diff.as_ref(), &mut result, scroll, rail);
        super::rail::preview(ui, state, index, &mut result, cells, rail);
    }
    if filtered {
        let lines = if hidden == 1 { "line" } else { "lines" };
        let level = state.filter != LevelFilter::All;
        let mut what = Vec::new();
        if level {
            what.push(format!("{} {}", icons::icon(ui.nerd, Icon::Filter), state.filter.label()));
        }
        if let Some(search) = search.filter(|_| searching) {
            what.push(format!("{} /{} and a line either side", icons::icon(ui.nerd, Icon::Search), search.query));
        }
        let lists = super::hidden_lines::key_said(ui);
        let undo = [(level, "f"), (left_out.is_some(), lists.as_str()), (searching, "Esc")];
        let undo: Vec<&str> = undo.into_iter().filter_map(|(on, key)| on.then_some(key)).collect();
        let undo = match undo.as_slice() {
            [key] if left_out.is_some() => format!("{key} lists them"),
            [key] => format!("{key} shows all"),
            keys => format!("{} show all", keys.join(", ")),
        };
        let opens = left_out.is_some();
        what.extend(left_out);
        let note = seg(format!(" {} · {hidden} {lines} hidden - {undo}", what.join(" · ")), C::DarkCyan);
        let note = if opens { note.at(Target::HiddenLines(index)) } else { note };
        result.insert(0, fit(vec![note], column));
    }
    if let Some(diff) = &diff {
        let mut top = vec![super::diff::summary(ui, state, diff, column)];
        top.extend(fixed_rows(diff, index, column, found, base));
        result.splice(0..0, top);
    }
    result
}

/// Under diff mode's top row while `Enter` lists them: the last run's errors and warnings that didn't come back,
/// dimmed behind a tick, their links clickable.
fn fixed_rows(
    view: &super::diff::View,
    index: usize,
    cells: usize,
    found: &mut Vec<links::Target>,
    base: usize,
) -> Vec<Vec<Seg>> {
    let mut rows = Vec::new();
    for (text, error) in view.gone.iter().take(super::diff::FIXED_SHOWN) {
        let line_links = links::find(text);
        let ids: Vec<usize> = line_links
            .iter()
            .map(|link| {
                found.push(link.target.clone());
                base + found.len() - 1
            })
            .collect();
        let mut segs = vec![seg("  ✓ ", if *error { C::Green } else { C::DarkGreen })];
        segs.extend(linked(text, 0, &line_links, &ids, C::DarkGray, index));
        rows.push(fit(segs, cells));
    }
    if view.gone.len() > super::diff::FIXED_SHOWN {
        let more = format!("  … and {} more", view.gone.len() - super::diff::FIXED_SHOWN);
        rows.push(fit(vec![seg(more, C::DarkGray)], cells));
    }
    rows
}

/// How far back to scroll so `found` (an index into `shown`) sits in the middle of a column `rows` tall and `cells`
/// wide, counting the rows its newer lines wrap to.
pub fn middle(shown: &[Shown], found: usize, cells: usize, rows: usize) -> usize {
    let mut rows_below = 0;
    let mut scroll = shown.len() - 1 - found;
    for item in shown[found + 1..].iter().rev() {
        let wrapped = if item.entry.is_some() { 1 } else { chunk(&item.line.text, cells).len() };
        if rows_below + wrapped > rows / 2 {
            break;
        }
        rows_below += wrapped;
        scroll -= 1;
    }
    scroll
}

/// A line a column shows: where it is among the lines kept (0 = the oldest), and whether it's only there as context
/// around a match (a search that filters). In a parsed view it stands for an entry, and `line` is its first.
pub struct Shown<'a> {
    pub position: usize,
    pub line: &'a OutputLine,
    pub context: bool,
    pub entry: Option<&'a Entry>,
}

impl Shown<'_> {
    /// Whether the line at `position` (0 = the oldest kept) is this one, or one of its entry's.
    pub fn holds(&self, state: &AppState, position: usize) -> bool {
        match self.entry {
            Some(entry) => entry.holds(state.output.number_at(position)),
            None => self.position == position,
        }
    }

    /// How serious it is: its entry's level, else the line's.
    pub fn severity(&self) -> Level {
        self.entry.map_or_else(|| self.line.severity(), |entry| entry.level)
    }

    /// Whether `test` holds for the line, or for any of its entry's.
    pub fn any_line(&self, state: &AppState, test: impl Fn(&OutputLine) -> bool) -> bool {
        match self.entry {
            Some(entry) => super::parsed::lines(state, entry).any(test),
            None => test(self.line),
        }
    }

    /// Whether a search matches it.
    pub fn matches(&self, state: &AppState, search: &super::Search) -> bool {
        self.any_line(state, |line| search.matches(&line.text))
    }

    /// The bookmarked line it holds (#84): the line, or one of its entry's.
    pub fn bookmarked(&self, state: &AppState) -> Option<u64> {
        let Some(entry) = self.entry else {
            let number = state.output.number_at(self.position);
            return state.bookmarked.contains_key(&number).then_some(number);
        };
        state.bookmarked.range(entry.first..=entry.last).next().map(|(number, _)| *number)
    }

    /// Whether it's marked (`m`): the line, or one of its entry's.
    pub fn marked(&self, state: &AppState) -> bool {
        let Some(entry) = self.entry else {
            return state.marks.binary_search(&state.output.number_at(self.position)).is_ok();
        };
        let from = state.marks.partition_point(|number| *number < entry.first);
        state.marks.get(from).is_some_and(|number| *number <= entry.last)
    }
}

/// The lines a column shows, oldest first: those its level filter (f) lets through that aren't of a kind it leaves
/// out (Alt+h), and while its search filters (Tab), only the matches among them, with a line either side.
pub fn shown_lines<'a>(state: &'a AppState, search: Option<&super::Search>) -> Vec<Shown<'a>> {
    if state.view == ColumnView::Parsed {
        return super::parsed::shown(state, search);
    }
    let kept = state.column_lines();
    let filtering = search.filter(|search| search.filter && !search.query.is_empty() && search.key == state.key);
    let Some(search) = filtering else {
        return kept
            .into_iter()
            .map(|(position, line)| Shown { position, line, context: false, entry: None })
            .collect();
    };
    let hits: Vec<bool> = kept.iter().map(|(_, line)| search.matches(&line.text)).collect();
    kept.into_iter()
        .enumerate()
        .filter_map(|(at, (position, line))| {
            let near = (at > 0 && hits[at - 1]) || hits.get(at + 1).copied().unwrap_or(false);
            (hits[at] || near).then_some(Shown { position, line, context: !hits[at], entry: None })
        })
        .collect()
}

/// A piece of a line (its bytes `start..` in the line) in segments: its links underlined and clickable.
pub(super) fn linked(
    text: &str,
    start: usize,
    links: &[links::Link],
    ids: &[usize],
    color: C,
    column: usize,
) -> Vec<Seg> {
    let end = start + text.len();
    let mut segs = Vec::new();
    let mut at = start;
    for (link, &id) in links.iter().zip(ids) {
        let (from, to) = (link.start.max(at), link.end.min(end));
        if from >= to {
            continue;
        }
        let (Some(before), Some(inside)) = (text.get(at - start..from - start), text.get(from - start..to - start))
        else {
            return vec![seg(text, color)];
        };
        if !before.is_empty() {
            segs.push(seg(before, color));
        }
        let mut part = seg(inside, color).at(Target::Link { column, link: id });
        part.underline = true;
        segs.push(part);
        at = to;
    }
    if let Some(rest) = text.get(at - start..).filter(|rest| !rest.is_empty()) {
        segs.push(seg(rest, color));
    }
    segs
}

/// Cuts text into pieces of `cells` cells at most, which join back into it: a piece ends after a space or punctuation
/// when one is in its last third, so words stay whole, else where it's full.
pub fn chunk(text: &str, cells: usize) -> Vec<String> {
    let cells = cells.max(1);
    if text.width() <= cells {
        return vec![text.to_string()];
    }
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut used = 0;
    for c in text.graphemes(true) {
        let w = c.width();
        if used + w > cells && !current.is_empty() {
            // Break after the last space or punctuation in the piece's last third, else where it's full.
            match last_break(&current).filter(|(_, before)| used - before <= cells / 3) {
                Some((at, before)) => {
                    let rest = current.split_off(at);
                    chunks.push(std::mem::replace(&mut current, rest));
                    used -= before;
                }
                None => {
                    chunks.push(std::mem::take(&mut current));
                    used = 0;
                }
            }
        }
        current.push_str(c);
        used += w;
    }
    chunks.push(current);
    chunks
}

/// Where a wrapped line may break: after one of these.
const BREAKS: &str = " \t/\\.,;:-_)]}>|=&?";

/// The last place `piece` may break: the byte after its last space or punctuation, and the cells before it.
fn last_break(piece: &str) -> Option<(usize, usize)> {
    let mut cells = 0;
    let mut found = None;
    for (at, grapheme) in piece.grapheme_indices(true) {
        cells += grapheme.width();
        if grapheme.len() == 1 && BREAKS.contains(grapheme) && at + 1 < piece.len() {
            found = Some((at + 1, cells));
        }
    }
    found
}

pub fn contains_ignore_case(text: &str, query: &str) -> bool {
    text.to_lowercase().contains(&query.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparklines_and_chunks() {
        assert_eq!(sparkline([0.0f32, 50.0, 100.0].iter(), 1.0), "⢀⣼", "two to a cell, the oldest one alone");
        assert_eq!(
            sparkline([1.0f32; 12].iter(), 1.0).chars().count(),
            SPARK_WIDTH / 2,
            "the newest ten in five cells"
        );
        assert_eq!(chunk("abcdefg", 3), ["abc", "def", "g"]);
        let line = "info: Microsoft.Hosting.Lifetime[14]";
        assert_eq!(chunk(line, 20), ["info: Microsoft.", "Hosting.Lifetime[14]"], "at a word, when one is near");
        assert_eq!(chunk(line, 20).concat(), line, "the pieces join back into the line");
        assert_eq!(
            chunk("aaaa bbbbbbbbbbbbbbbbbbbb", 10),
            ["aaaa bbbbb", "bbbbbbbbbb", "bbbbb"],
            "else where it's full"
        );
        assert_eq!(trim_number(1.25), "1.3/s");
        assert_eq!(trim_number(2.0), "2/s");
    }
}
