//! Drawing the key editor (#88): its keys, then every action under its group with its keys as keycaps - `●` on the
//! user's, `◦` on the preset's, `—` dim on an unbound one - and on the picked row what it's doing: `press a key…`
//! pulsing slowly while it listens, `conflicts with …` in red, a clash in amber `⚠`. A preset's preview lists what it
//! changes. Its motion (none with reduced motion): the conflicting row nudges a cell right and back, a saved row
//! flashes green once, a preset applied rolls the changed keycaps over, row after row.

use std::time::Instant;

use lazyrunner_core::run::Controller;

use super::columns::fit;
use super::icons::{self, Icon};
use super::key_clash::{self, Clash};
use super::key_editor::{
    BREATH, Change, Editor, Entry, LISTEN, NUDGE, Pending, REFUSED, ROLL, SAVED, STAGGER, editor, shown, tick,
};
use super::keymap::Source;
use super::mouse::Target;
use super::seg::{Seg, aim, band, focus_row, on, seg, width};
use super::settings_view::{Spot, moving, progress};
use super::theme::C;
use super::{Ui, viewbar};

/// The labels' column.
const LABEL: usize = 46;
/// What an unbound action shows, and what the listening keycap says.
const UNBOUND: &str = "—";
const LISTENING: &str = "press a key…";
/// The keys while the list is picked, while it listens or asks, while the filter is typed, while a preset shows.
const LIST_KEYS: &str = "j k action · Enter rebind · a add a key · Del unbind · r default · R every default · u undo · p presets · / filter · Tab other tab · Esc back";
const LISTEN_KEYS: &str = "press the key to bind · Esc cancels";
const CONFLICT_KEYS: &str = "Enter swaps the two · Esc leaves both";
const CLASH_KEYS: &str = "Enter keeps it anyway · Esc picks another";
const FILTER_KEYS: &str = "type to filter · Enter keep · Esc clear";
const PREVIEW_KEYS: &str = "Enter applies · Esc leaves things as they are · p the next preset · j k scroll";

/// The tab's rows below the editor's header, `cells` wide and `rows` high.
pub fn rows(ui: &mut Ui, controller: &Controller, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    tick(ui);
    let Some(editor) = editor(ui).cloned() else { return Vec::new() };
    let mut lines: Vec<Vec<Seg>> = viewbar::keys(keys_said(&editor), cells);
    lines.push(filter_line(ui, &editor, cells));
    let room = rows.saturating_sub(lines.len());
    let body = match &editor.preview {
        Some(_) => preview_rows(ui, &editor, cells, room),
        None => list_rows(ui, controller, &editor, cells, room),
    };
    lines.extend(body);
    lines
}

fn keys_said(editor: &Editor) -> &'static str {
    match (&editor.listening, &editor.pending, &editor.preview) {
        (Some(_), ..) => LISTEN_KEYS,
        (_, Some(pending), _) if pending.conflict.is_some() => CONFLICT_KEYS,
        (_, Some(_), _) => CLASH_KEYS,
        (_, _, Some(_)) => PREVIEW_KEYS,
        _ if editor.filtering => FILTER_KEYS,
        _ => LIST_KEYS,
    }
}

fn filter_line(ui: &Ui, editor: &Editor, cells: usize) -> Vec<Seg> {
    if editor.filtering || !editor.filter.is_empty() {
        let cursor = if editor.filtering { ui.cursor() } else { "" };
        return fit(vec![seg(format!(" /{}{cursor}", editor.filter), C::Cyan)], cells);
    }
    let mine = ui.keymap.mine.len();
    let said = format!(" {} of yours on the {} preset", mine, ui.keymap.preset.name());
    fit(vec![seg(said, C::DarkGray)], cells)
}

fn list_rows(ui: &mut Ui, controller: &Controller, editor: &Editor, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let entries = shown(ui, controller);
    let grouped = editor.filter.trim().is_empty();
    let mut lines: Vec<Vec<Seg>> = Vec::new();
    let mut bar_line = 0;
    let mut group = "";
    for (at, entry) in entries.iter().enumerate() {
        if grouped && entry.group != group {
            group = entry.group;
            lines.push(vec![seg(format!(" {group}"), C::Cyan)]);
        }
        let picked = at == editor.row;
        if picked {
            bar_line = lines.len();
        }
        let row = entry_row(ui, editor, (entry, at), picked, cells);
        lines.push(aim(row, Target::Settings(Spot::KeyRow(at))));
        if let Some(clash) =
            editor.pending.as_ref().filter(|pending| pending.id == entry.id).and_then(|pending| pending.clash.as_ref())
        {
            let said = format!("     {} {}", icons::icon(ui.nerd, Icon::Clash), clash.said());
            lines.push(fit(vec![seg(said, C::Yellow)], cells));
        }
    }
    if entries.is_empty() {
        lines.push(vec![seg(format!("  No action matches '{}'.", editor.filter), C::DarkGray)]);
    }
    let top = bar_line.saturating_sub(rows.saturating_sub(3));
    lines.into_iter().skip(top).take(rows).collect()
}

fn entry_row(ui: &Ui, editor: &Editor, (entry, at): (&Entry, usize), picked: bool, cells: usize) -> Vec<Seg> {
    let (mark, mark_color) = match entry.source {
        Source::Mine => ("●", C::Cyan),
        Source::Preset => ("◦", C::DarkCyan),
        Source::Default => (" ", C::Gray),
    };
    let pending = editor.pending.as_ref();
    let conflicting = pending.and_then(|pending| pending.conflict.as_ref()).is_some_and(|(id, _)| *id == entry.id);
    let label_color = if conflicting { C::Red } else { C::White };
    let mut segs = vec![seg(format!(" {mark} "), mark_color), seg(label_cell(&entry.label), label_color)];
    let listening = editor.listening.as_ref().filter(|listening| listening.id == entry.id);
    match (listening, pending.filter(|pending| pending.id == entry.id)) {
        (Some(listening), _) => {
            if listening.adding {
                segs.extend(caps(ui, &entry.keys));
                segs.push(seg(" ", C::Gray));
            }
            segs.extend(listening_cap(ui, listening.since));
        }
        (None, Some(pending)) => segs.extend(pending_segs(ui, entry, pending)),
        (None, None) => segs.extend(rolled(ui, editor, entry, at).unwrap_or_else(|| bound_segs(ui, entry))),
    }
    if let Some((id, why, when)) = &editor.motion.refused
        && *id == entry.id
        && ui.now.saturating_duration_since(*when) < REFUSED
    {
        segs.push(seg(format!("  {why}"), C::Red));
    }
    let source = match entry.source {
        Source::Mine => "yours".to_string(),
        Source::Preset => ui.keymap.preset.name().to_string(),
        Source::Default => String::new(),
    };
    if !source.is_empty() && width(&segs) + source.len() + 2 < cells {
        segs.push(seg(" ".repeat(cells - width(&segs) - source.len() - 1), C::Gray));
        segs.push(seg(source, C::DarkGray));
    }
    let mut segs = fit(segs, cells);
    if picked {
        segs = focus_row(segs, cells);
    }
    if let Some((id, when)) = &editor.motion.saved
        && *id == entry.id
        && progress(ui, *when, SAVED) < 1.0
    {
        segs = band(segs, 0, cells, C::Black, C::Green);
    }
    if conflicting && let Some(pending) = pending {
        segs = nudged(ui, segs, pending.at, cells);
    }
    segs
}

/// The keycaps of an action's keys, each with what takes it: `⚠` amber where it's taken here (dim once kept
/// anyway), "elsewhere" dim where another terminal takes it; `—` dim when there are none.
fn bound_segs(ui: &Ui, entry: &Entry) -> Vec<Seg> {
    if entry.keys.is_empty() {
        return vec![seg(UNBOUND, C::DarkGray)];
    }
    let mut segs = caps(ui, &entry.keys);
    let clashes: Vec<Clash> = entry.keys.iter().filter_map(|key| key_clash::clash(&ui.keymap.place, key)).collect();
    if let Some(clash) = clashes.iter().find(|clash| clash.here) {
        let kept = ui.keymap.acknowledged.contains(&clash.key);
        let color = if kept { C::DarkYellow } else { C::Yellow };
        segs.push(seg(format!(" {}", icons::icon(ui.nerd, Icon::Clash)), color));
        if !kept {
            segs.push(seg(format!(" {}", clash.said()), C::Yellow));
        }
    } else if let Some(clash) = clashes.first() {
        segs.push(seg(format!("  {}", clash.said()), C::DarkGray));
    }
    segs
}

fn caps(ui: &Ui, keys: &[String]) -> Vec<Seg> {
    let _ = ui;
    let mut segs = Vec::new();
    for key in keys {
        if !segs.is_empty() {
            segs.push(seg(" ", C::Gray));
        }
        segs.push(on(format!(" {key} "), C::Black, C::Gray));
    }
    segs
}

/// `press a key…`, pulsing slowly while it listens, and the seconds left.
fn listening_cap(ui: &Ui, since: Instant) -> Vec<Seg> {
    let held = ui.now.saturating_duration_since(since);
    let breath = (held.as_secs_f64() / BREATH.as_secs_f64() * std::f64::consts::TAU).cos();
    let bright = !moving(ui) || breath > 0.0;
    let back = if bright { C::Cyan } else { C::DarkCyan };
    let left = LISTEN.saturating_sub(held).as_secs_f64().ceil() as u64;
    vec![on(format!(" {LISTENING} "), C::Black, back), seg(format!(" {left} s"), C::DarkGray)]
}

/// The key pressed, and what it needs: the action that has it, in red; the terminal or the OS that takes it, amber.
fn pending_segs(ui: &Ui, entry: &Entry, pending: &Pending) -> Vec<Seg> {
    let mut segs = Vec::new();
    if pending.adding {
        segs.extend(caps(ui, &entry.keys));
        segs.push(seg(" ", C::Gray));
    }
    segs.push(on(format!(" {} ", pending.key), C::Black, C::Cyan));
    if let Some((_, label)) = &pending.conflict {
        segs.push(seg(format!("  conflicts with {label}"), C::Red));
    }
    if let Some(clash) = &pending.clash {
        segs.push(seg(format!("  {} taken here", icons::icon(ui.nerd, Icon::Clash)), C::Yellow));
        let _ = clash;
    }
    segs
}

/// A label in its column, cut with `…` where it's longer, a space after it.
fn label_cell(label: &str) -> String {
    let room = LABEL - 1;
    let cut: String = if label.chars().count() > room {
        label.chars().take(room - 1).chain(std::iter::once('…')).collect()
    } else {
        label.to_string()
    };
    super::seg::pad(&cut, LABEL)
}

/// A row a preset just changed: its old keycaps, then - its turn come, a row after the one above - the new ones.
fn rolled(ui: &Ui, editor: &Editor, entry: &Entry, at: usize) -> Option<Vec<Seg>> {
    let (when, _, changes) = editor.motion.rolled.as_ref().filter(|_| moving(ui))?;
    let place = changes.iter().position(|change| change.id == entry.id)?;
    let start = *when + STAGGER * u32::try_from(place).unwrap_or(0);
    let _ = at;
    if ui.now < start {
        return Some(dim_caps(&changes[place].before));
    }
    let t = progress(ui, start, ROLL);
    if t >= 1.0 {
        return None;
    }
    Some(if t < 0.5 { dim_caps(&changes[place].before) } else { lit_caps(&changes[place].after) })
}

fn dim_caps(keys: &[String]) -> Vec<Seg> {
    if keys.is_empty() {
        return vec![seg(UNBOUND, C::DarkGray)];
    }
    keys.iter().map(|key| on(format!(" {key} "), C::Gray, C::DarkGray)).collect()
}

fn lit_caps(keys: &[String]) -> Vec<Seg> {
    if keys.is_empty() {
        return vec![seg(UNBOUND, C::Cyan)];
    }
    keys.iter().map(|key| on(format!(" {key} "), C::Black, C::Cyan)).collect()
}

/// The conflicting row moves a cell right and back, then stays.
fn nudged(ui: &Ui, segs: Vec<Seg>, at: Instant, cells: usize) -> Vec<Seg> {
    let t = progress(ui, at, NUDGE);
    if t >= 1.0 || !(0.15..0.85).contains(&t) {
        return segs;
    }
    let mut shifted = vec![seg(" ", C::Gray)];
    shifted.extend(segs);
    fit(shifted, cells)
}

/// What the next preset changes: how many keys, how many of the user's it keeps, a key it sets that's taken here,
/// then the rows it changes, before and after.
fn preview_rows(ui: &Ui, editor: &Editor, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(shown) = &editor.preview else { return Vec::new() };
    let count = shown.changes.len();
    let plural = if count == 1 { "key changes" } else { "keys change" };
    let title = icons::titled(ui.nerd, Icon::Keyboard, shown.preset.name());
    let mut lines = vec![fit(
        vec![
            seg(format!(" {title}: "), C::White),
            seg(format!("{count} {plural} · {} of yours kept", shown.kept), C::Cyan),
        ],
        cells,
    )];
    for clash in &shown.clashes {
        let said = format!("   {} {}", icons::icon(ui.nerd, Icon::Clash), clash.said());
        lines.push(fit(vec![seg(said, C::Yellow)], cells));
    }
    lines.push(Vec::new());
    if shown.changes.is_empty() {
        lines.push(vec![seg("  Nothing changes.", C::DarkGray)]);
    }
    let room = rows.saturating_sub(lines.len());
    let top = shown.row.saturating_sub(room.saturating_sub(1));
    for (at, change) in shown.changes.iter().enumerate().skip(top).take(room) {
        let row = change_row(change, cells);
        lines.push(if at == shown.row { focus_row(row, cells) } else { row });
    }
    lines.truncate(rows);
    lines
}

fn change_row(change: &Change, cells: usize) -> Vec<Seg> {
    let mut segs = vec![seg("   ", C::Gray), seg(label_cell(&change.label), C::White)];
    segs.extend(dim_caps(&change.before));
    segs.push(seg(" → ", C::DarkGray));
    segs.extend(lit_caps(&change.after));
    fit(segs, cells)
}
