//! `Alt+h`: the kinds of lines in the focused column, the loudest first, to leave some of them out (`run::hidden_lines`)
//! – the picked one is the line at the column's bottom, or the search match's. `Enter` hides every line like it and
//! closes, `Space` hides or shows and stays, `a` shows them all again. The ones hidden are on top.

use std::collections::HashMap;

use lazyrunner_core::output::{Hue, Level};
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::app::AppState;
use lazyrunner_core::run::entries::{Entry, level_name, short_category};
use lazyrunner_core::run::hidden_lines::{HiddenLines, can_hide};

use super::actions::Run;
use super::icons::{self, Icon};
use super::overlays::{box_inner, boxed};
use super::seg::{Seg, aim, ellipsis, focus_row, pad, seg};
use super::theme::C;
use super::{Overlay, Ui, keys, parsed};

const KEY: &str = "Alt+h";
const INNER: usize = 116;
/// The rows of the list at most, and those the box needs beside it.
const MOST_ROWS: usize = 16;
const OTHER_ROWS: usize = 8;
const COUNT_CELLS: usize = 8;
/// How much of a line the log repeats.
const LOGGED_CELLS: usize = 60;
const FOOTER: &str = "j k pick · Enter hides it and closes · Space hides or shows · a shows all · Esc closes";

/// A kind of lines in the box: what tells it, its level, and its newest line (what it's named by, when none is left).
#[derive(Clone, Debug)]
pub struct Kind {
    lines: HiddenLines,
    level: Option<Level>,
    text: String,
}

/// The open box: its column, the kinds in the order they had as it opened, the picked one, and whether the line it was
/// opened on is one that always shows.
#[derive(Clone, Debug)]
pub struct View {
    app: usize,
    kinds: Vec<Kind>,
    pub index: usize,
    always_shown: bool,
}

/// An entry on one line, without its time: its category's last parts, then its message or its SQL.
fn text_of(entry: &Entry) -> String {
    let said = entry.sql.as_ref().map_or(entry.message.as_str(), |sql| sql.command.as_str());
    let category = entry.category.as_deref().map(short_category).unwrap_or_default();
    format!("{category} {said}").trim().to_string()
}

/// How many times each kind that can be hidden came, of what the column keeps.
fn counts(state: &AppState) -> HashMap<u64, usize> {
    let mut counts = HashMap::new();
    for entry in state.output.entries().iter().filter(|entry| can_hide(entry)) {
        *counts.entry(entry.kind()).or_default() += entry.repeats;
    }
    counts
}

/// The kinds of `state`'s lines: the hidden ones, then the loudest first.
fn kinds(state: &AppState) -> Vec<Kind> {
    let mut newest: HashMap<u64, &Entry> = HashMap::new();
    for entry in state.output.entries().iter().filter(|entry| can_hide(entry)) {
        newest.insert(entry.kind(), entry);
    }
    let hidden = state.hidden.iter().map(|lines| Kind {
        lines: lines.clone(),
        level: newest.get(&lines.kind).map(|entry| entry.level),
        text: newest.get(&lines.kind).map_or(lines.text.clone(), |entry| text_of(entry)),
    });
    let counts = counts(state);
    let mut others: Vec<&Entry> = newest
        .values()
        .filter(|entry| !entry.message.is_empty() && !state.hidden.iter().any(|lines| lines.kind == entry.kind()))
        .copied()
        .collect();
    others.sort_by_key(|entry| (std::cmp::Reverse(counts[&entry.kind()]), entry.first));
    let others = others.into_iter().map(|entry| {
        let text = text_of(entry);
        Kind { lines: HiddenLines::new(entry.kind(), &text), level: Some(entry.level), text }
    });
    hidden.chain(others).collect()
}

/// Alt+h: the focused column's kinds of lines, on its bottom line's (or the search match's).
pub fn open(ui: &mut Ui, controller: &mut Controller) {
    let Some(state) = controller.states.get(ui.focus) else { return };
    let kinds = kinds(state);
    if kinds.is_empty() {
        controller
            .add_log("Nothing to hide yet: the column has no lines but errors, which always show.", Hue::DarkGray);
        return;
    }
    let picked = super::marks::picked(ui, state);
    let entry = picked.and_then(|position| state.output.entries().of(state.output.number_at(position)));
    let index = entry.and_then(|entry| kinds.iter().position(|kind| kind.lines.kind == entry.kind())).unwrap_or(0);
    let always_shown = entry.is_some_and(|entry| !can_hide(entry));
    ui.overlay = Some(Overlay::HiddenLines(Box::new(View { app: ui.focus, kinds, index, always_shown })));
}

pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let Some(Overlay::HiddenLines(view)) = &mut ui.overlay else { return };
    let Some(app) = controller.apps.get(view.app).map(|app| (app.key.clone(), app.name.clone())) else { return };
    match name {
        "Escape" | "q" | "Alt+h" => ui.overlay = None,
        "j" | "DownArrow" => view.index = keys::wrapped(view.index, 1, view.kinds.len()),
        "k" | "UpArrow" => view.index = keys::wrapped(view.index, -1, view.kinds.len()),
        "Enter" | "Space" => {
            let Some(kind) = view.kinds.get(view.index).cloned() else { return };
            if name == "Enter" {
                ui.overlay = None;
            }
            let again = key_said(ui);
            toggle(controller, &app, &kind, &again);
        }
        "a" => {
            controller.set_hidden_lines(&app.0, Vec::new());
            controller.add_log(format!("{}: every line shows again", app.1), Hue::Cyan);
        }
        _ => {}
    }
}

fn toggle(controller: &mut Controller, (key, name): &(String, String), kind: &Kind, again: &str) {
    let hides = controller.toggle_hidden_lines(key, kind.lines.clone());
    let text = ellipsis(&kind.text, LOGGED_CELLS).trim_end().to_string();
    let said = if hides {
        format!("{name} hides lines like: {text}  ({again} lists them)")
    } else {
        format!("{name} shows lines like: {text}")
    };
    controller.add_log(said, Hue::Cyan);
}

/// What opens the box, as the user bound it; a click on the column's top row does too.
pub fn key_said(ui: &Ui) -> String {
    ui.keymap.first(&super::keymap::id(&Run::HiddenLines), KEY).unwrap_or_else(|| "a click".into())
}

/// What a column that leaves lines out says about it on its top row.
pub fn note(state: &AppState) -> Option<String> {
    match state.hidden.len() {
        0 => None,
        1 => Some("1 kind left out".into()),
        kinds => Some(format!("{kinds} kinds left out")),
    }
}

pub fn rows(ui: &mut Ui, controller: &Controller, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(Overlay::HiddenLines(view)) = &ui.overlay else { return Vec::new() };
    let view = view.as_ref().clone();
    let (Some(app), Some(state)) = (controller.apps.get(view.app), controller.states.get(view.app)) else {
        return Vec::new();
    };
    let counts = counts(state);
    let inner = box_inner(cells, INNER);
    let room = rows.saturating_sub(OTHER_ROWS).clamp(1, MOST_ROWS);
    let from = view.index.saturating_sub(room / 2).min(view.kinds.len().saturating_sub(room));
    let bar = ui.motion.bar(view.index, ui.now);
    let mut lines: Vec<Vec<Seg>> = Vec::new();
    for (at, kind) in view.kinds.iter().enumerate().skip(from).take(room) {
        let hidden = state.hidden.iter().any(|lines| lines.kind == kind.lines.kind);
        let count = counts.get(&kind.lines.kind).copied().unwrap_or(0);
        let count = if count == 0 { "-".into() } else { format!("{}×", parsed::grouped(count)) };
        let level = kind.level.map_or("   ", level_name);
        let tone = if kind.level == Some(Level::Warn) { C::Yellow } else { C::DarkGray };
        let head = vec![
            seg(if hidden { " hidden " } else { "        " }, C::Cyan),
            seg(format!("{count:>COUNT_CELLS$} "), C::Gray),
            seg(format!("{level} "), tone),
        ];
        let room = inner.saturating_sub(super::seg::width(&head));
        let mut row = head;
        row.push(seg(pad(&ellipsis(&kind.text, room), room), if hidden { C::DarkGray } else { C::White }));
        let row = if at == bar { focus_row(row, inner) } else { row };
        lines.push(aim(row, super::mouse::Target::Item(at)));
    }
    lines.push(Vec::new());
    let always = " Errors, exceptions and failed answers always show.";
    lines.push(if view.always_shown {
        vec![seg(" The line at the bottom can't be hidden.", C::Yellow), seg(always, C::DarkGray)]
    } else {
        vec![seg(always, C::DarkGray)]
    });
    lines.push(vec![seg(
        " What's hidden stays in the log file and the timeline (~), and agents still read it.",
        C::DarkGray,
    )]);
    let title = icons::titled(ui.nerd, Icon::Filter, &format!("{} · hide lines like this", app.name));
    boxed(&title, lines, FOOTER, cells, rows, inner)
}
