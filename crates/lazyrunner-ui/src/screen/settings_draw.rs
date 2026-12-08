//! Drawing the settings editor (#115): its header with the two tabs (a red count on one with errors), its keys, the
//! sections on the left, the section's fields on the right - each marked `●` when it isn't its default, its value
//! edited as its type wants, where it comes from and what it overrides - and the pending bar of the profile's
//! changes, its diff, the search. Its motion: it grows out of the `,` menu, a section's fields slide in, numbers roll,
//! a switch's knob glides, a picker unfolds, a refused value shakes its field with the message unfolding, `●` pops in
//! and fades, `m` glides a value between the team's column and yours, a save rolls the count down and wipes the bar
//! with a glint, a jump pulses its row. With reduced motion everything steps.

use std::path::Path;

use lazyrunner_core::run::Controller;
use lazyrunner_core::settings::fields::Kind;
use lazyrunner_core::settings::picks;
use lazyrunner_core::settings::place::From;
use serde_json::Value;
use unicode_width::UnicodeWidthStr;

use super::columns::fit;
use super::icons::Icon;
use super::motion::ease;
use super::mouse::Target;
use super::seg::aim;
use super::seg::{Seg, band, focus_row, on, seg, sweep, take_cells, text_of};
use super::settings_change::{matching, needs_said, pending};
use super::settings_rows::{self, Role, Row, Sources};
use super::settings_search::search;
use super::settings_view::Spot;
use super::settings_view::{
    FADE, GLIDE, GROW, MOVE, POP, PULSE, ROLL_DOWN, ROLLING, SHAKE, SLIDE, Tab, UNFOLD, View, WIPE, progress, view,
};
use super::theme::C;
use super::{Ui, viewbar};

/// The sections' column, and the fields' name and value columns.
const TREE: usize = 22;
const LABEL: usize = 22;
const VALUE: usize = 32;
/// How far a section's fields slide in from and out to, as a share of their width.
const SLIDE_SHARE: f64 = 0.3;
/// The `,` menu's width, which the editor grows out of.
const MENU_CELLS: usize = 70;
/// How a refused field shakes, cell by cell.
const SHAKE_CELLS: [usize; 6] = [2, 0, 2, 1, 1, 0];
/// The switch's track, and how many cells its knob crosses.
const TRACK: usize = 3;
/// How far `m` glides a value's place.
const GLIDE_CELLS: f64 = 14.0;
/// What a value too long for its room ends with, and an object with nothing set says.
const MORE: &str = "…";
const NOT_SET: &str = "(not set)";
/// The pending bar's rolling count.
const PENDING: &str = "pending";
/// The keys while the sections are picked, while a field is, while one is typed.
const TREE_KEYS: &str = "j k section · l Enter its fields · Tab lazyrunner / Project · g G first / last · / search · u undo · c diff · Ctrl+S save · R restart · p reload · Esc back";
const FIELD_KEYS: &str = "j k field · Enter edit / open · ◂ ▸ - + step · r default · u undo · m team / only me · a add · Del remove · Alt+j Alt+k move · y copy · / search · c diff · Ctrl+S save · R restart · p reload · g G first / last · Tab other tab · h sections · Esc back";
const TYPE_KEYS: &str = "type · Enter keep · Tab complete · ↑ ↓ a pick · Esc cancel";

/// The Keys tab's name (#88).
const KEYS_TAB: &str = "Keys";

/// The editor's rows, `cells` wide and `rows` high.
pub fn rows(ui: &mut Ui, controller: &Controller, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    super::settings_view::look_at_file(ui, controller);
    let sources = Sources::of(ui, controller);
    let Some(view) = view(ui).cloned() else { return Vec::new() };
    let mut lines = vec![header(ui, &view, &sources, cells)];
    if view.keys.is_some() {
        let head = lines.len();
        lines.extend(super::key_editor_draw::rows(ui, controller, cells, rows.saturating_sub(head)));
        let end = lines.len();
        return grow(ui, &view, lines, (cells, head..end));
    }
    let keys = if view.edit.is_some() || view.search.is_some() {
        TYPE_KEYS
    } else if view.in_tree {
        TREE_KEYS
    } else {
        FIELD_KEYS
    };
    lines.extend(viewbar::keys(keys, cells).into_iter().map(|row| super::screens::shaken(ui, row)));
    let head = lines.len();
    let bar = bar(ui, &view, cells);
    let body_rows = rows.saturating_sub(lines.len() + bar.len());
    let fields = if view.diff {
        super::settings_diff::rows(ui, cells.saturating_sub(TREE + 1), body_rows)
    } else {
        field_rows(ui, (&view, &controller.root), &sources, cells.saturating_sub(TREE + 1), body_rows)
    };
    let tree = tree_rows(ui, &view, &sources, body_rows);
    for index in 0..body_rows {
        let mut row = fit(tree.get(index).cloned().unwrap_or_default(), TREE);
        row.push(seg("│", C::DarkGray));
        row.extend(fit(fields.get(index).cloned().unwrap_or_default(), cells.saturating_sub(TREE + 1)));
        lines.push(row);
    }
    let body_end = lines.len();
    lines.extend(bar);
    if let Some(search) = &view.search {
        // The box over a clean page: only the header stays behind it, dimmed.
        let mut behind: Vec<Vec<Seg>> = lines
            .into_iter()
            .enumerate()
            .map(|(at, line)| if at < head { super::seg::dim(line) } else { Vec::new() })
            .collect();
        overlay_search(ui, (&mut behind, &sources), &search.query, search.index, cells);
        lines = behind;
    }
    grow(ui, &view, lines, (cells, head..body_end))
}

fn header(ui: &Ui, view: &View, sources: &Sources, cells: usize) -> Vec<Seg> {
    let mut segs = vec![viewbar::chip(ui.nerd, Icon::Settings, "Settings"), seg(" ", C::Gray)];
    for (at, tab) in [Tab::Machine, Tab::Project].into_iter().enumerate() {
        if at > 0 {
            segs.push(seg("│", C::DarkGray));
        }
        let lit = tab == view.tab && view.keys.is_none();
        let tab_segs = viewbar::tab(ui.nerd, (Icon::Settings, C::Cyan), tab.name(), lit);
        segs.extend(aim(tab_segs, Target::Settings(Spot::Tab(tab))));
        let errors: usize = settings_rows::errors(view, sources, tab).iter().sum();
        if errors > 0 {
            segs.push(seg(format!("{errors}✗ "), C::Red));
        }
    }
    segs.push(seg("│", C::DarkGray));
    let keys_tab = viewbar::tab(ui.nerd, (Icon::Keyboard, C::Cyan), KEYS_TAB, view.keys.is_some());
    segs.extend(aim(keys_tab, Target::Settings(Spot::Keys)));
    let preset =
        format!(" {} ", super::icons::titled(ui.nerd, Icon::Keyboard, &format!("preset {}", ui.keymap.preset.name())));
    let right = if view.keys.is_some() { preset.as_str() } else { " / search · Ctrl+S save · Esc back " };
    let heading = super::magi::screens::settings::heading(ui);
    if let Some(heading) =
        heading.filter(|heading| super::seg::width(&segs) + heading.text.width() + right.width() <= cells)
    {
        segs.push(heading);
    }
    let room = cells.saturating_sub(super::seg::width(&segs) + right.width());
    segs.push(seg(" ".repeat(room), C::Gray));
    segs.push(seg(right, C::DarkGray));
    fit(segs, cells)
}

fn tree_rows(ui: &Ui, view: &View, sources: &Sources, rows: usize) -> Vec<Vec<Seg>> {
    let errors = settings_rows::errors(view, sources, view.tab);
    let mut lines = vec![Vec::new()];
    for (at, section) in view.tab.sections().iter().enumerate() {
        let picked = at == view.section();
        let marker = if picked { "▸ " } else { "  " };
        let count = errors.get(at).copied().unwrap_or(0);
        let name = super::magi::screens::settings::section(ui, marker, section, picked)
            .unwrap_or_else(|| seg(format!(" {marker}{section}"), if picked { C::White } else { C::Gray }));
        let mut row = vec![name];
        if count > 0 {
            row.push(seg(format!(" {count}✗"), C::Red));
        }
        let row = if picked && view.in_tree { focus_row(row, TREE) } else { row };
        lines.push(aim(fit(row, TREE), Target::Settings(Spot::Section(at))));
    }
    if view.tab == Tab::Project && view.init.is_some() {
        lines.push(Vec::new());
        lines.push(vec![seg(" No profile yet:", C::Yellow)]);
        lines.push(vec![seg(" pick the apps found,", C::DarkGray)]);
        lines.push(vec![seg(" then Ctrl+S", C::DarkGray)]);
    }
    lines.truncate(rows);
    lines
}

/// The section's fields, sliding in when it was just picked.
fn field_rows(
    ui: &mut Ui,
    (view, root): (&View, &Path),
    sources: &Sources,
    cells: usize,
    rows: usize,
) -> Vec<Vec<Seg>> {
    let shown = settings_rows::rows(view, sources);
    let mut lines: Vec<Vec<Seg>> = vec![Vec::new()];
    let mut bar_line = 0;
    for (at, row) in shown.iter().enumerate() {
        let selected = at == view.row && !view.in_tree;
        if selected {
            bar_line = lines.len();
        }
        lines.push(aim(field_row(ui, (view, root), (row, at), selected, cells), Target::Settings(Spot::Row(at))));
        lines.extend(under_row(ui, view, row, cells));
    }
    if shown.is_empty() {
        lines.push(vec![seg("  Nothing in this section.", C::DarkGray)]);
    }
    let top = bar_line.saturating_sub(rows.saturating_sub(3));
    let mut lines: Vec<Vec<Seg>> = lines.into_iter().skip(top).take(rows).collect();
    if view.in_tree {
        lines = lines.into_iter().map(dimmed).collect();
    }
    // Going back to the sections slides the fields out to the right (where they wait, dimmed); going into them, or
    // to another section's, slides them in.
    let out = if view.in_tree {
        view.motion.back.map_or(1.0, |at| ease(progress(ui, at, SLIDE)))
    } else {
        1.0 - view.motion.section.map_or(1.0, |at| ease(progress(ui, at, SLIDE)))
    };
    let shift = (out * cells as f64 * SLIDE_SHARE).round() as usize;
    if shift == 0 {
        return lines;
    }
    lines
        .into_iter()
        .map(|line| {
            let mut shifted = vec![seg(" ".repeat(shift), C::Gray)];
            shifted.extend(line);
            fit(shifted, cells)
        })
        .collect()
}

fn field_row(
    ui: &mut Ui,
    (view, root): (&View, &Path),
    (row, at): (&Row, usize),
    selected: bool,
    cells: usize,
) -> Vec<Seg> {
    let indent = "  ".repeat(row.depth);
    let mut segs = vec![seg(" ", C::Gray), mark(ui, view, row), seg(format!(" {indent}"), C::Gray)];
    let check = match row.kept {
        Some(true) => "[x] ",
        Some(false) => "[ ] ",
        None => "",
    };
    let opener =
        match (row.kind.opens() || matches!(row.role, Role::Item(_)) && row.kind == Kind::Object(Vec::new()), row.open)
        {
            (true, true) => "▾ ",
            (true, false) => "▸ ",
            _ => "",
        };
    let label_color = match (&row.role, row.kept) {
        (Role::Add, _) => C::DarkCyan,
        (_, Some(false)) => C::DarkGray,
        _ => C::White,
    };
    let label = format!("{check}{opener}{}", row.label);
    let label_cells = LABEL.saturating_sub(indent.width());
    segs.push(seg(super::seg::pad(&short(&label, label_cells.saturating_sub(1)), label_cells), label_color));
    let named = segs.len();
    let value = value_segs(ui, (view, root), row, selected);
    segs.extend(if row.kind == Kind::Switch { aim(value, Target::Settings(Spot::Switch(at))) } else { value });
    let used = super::seg::width(&segs);
    let after = LABEL + 3 + VALUE;
    if used < after {
        segs.push(seg(" ".repeat(after - used), C::Gray));
    }
    segs.extend(place_segs(ui, view, row));
    let mut segs = ellipsis(segs, cells);
    if selected {
        segs = super::overlays::on_bar(ui, segs, (named, named), cells);
    }
    let pulsed = [&view.motion.jumped, &view.motion.picked]
        .into_iter()
        .flatten()
        .any(|(id, at)| *id == row.id && progress(ui, *at, PULSE) < 1.0);
    if pulsed {
        segs = band(segs, 0, cells, C::Black, C::Cyan);
    }
    if let Some((id, at)) = &view.motion.shaken
        && *id == row.id
        && progress(ui, *at, SHAKE) < 1.0
    {
        let step = (progress(ui, *at, SHAKE) * SHAKE_CELLS.len() as f64) as usize;
        let shift = SHAKE_CELLS[step.min(SHAKE_CELLS.len() - 1)];
        let mut shifted = vec![seg(" ".repeat(shift), C::Gray)];
        shifted.extend(segs);
        segs = fit(shifted, cells);
    }
    segs
}

/// A row dimmed while the sections are picked: grey, still a click away.
fn dimmed(segs: Vec<Seg>) -> Vec<Seg> {
    segs.into_iter().map(|part| Seg { fg: C::DarkGray, bg: None, style: None, ..part }).collect()
}

/// `●` when a value isn't its default: popping in as it leaves it, fading as `r` puts it back.
fn mark(ui: &Ui, view: &View, row: &Row) -> Seg {
    if let Some(at) = view.motion.faded.get(&row.id).filter(|at| progress(ui, **at, FADE) < 1.0) {
        return seg(if progress(ui, *at, FADE) < 0.5 { "●" } else { "·" }, C::DarkGray);
    }
    if !row.changed() {
        return seg(" ", C::Gray);
    }
    match view.motion.popped.get(&row.id).filter(|at| progress(ui, **at, POP) < 1.0) {
        Some(_) => on("●", C::Black, C::Yellow),
        None => seg("●", C::Yellow),
    }
}

/// The value as its type shows it.
fn value_segs(ui: &mut Ui, (view, root): (&View, &Path), row: &Row, selected: bool) -> Vec<Seg> {
    if let Some(edit) = view.edit.as_ref().filter(|edit| edit.path == row.path && edit.tab == row.tab) {
        let mut segs = vec![seg(format!("{}{}", edit.text, ui.cursor()), C::White)];
        if matches!(row.kind, Kind::Text { path: true, .. }) {
            segs.push(path_mark(root, &edit.text));
        }
        return segs;
    }
    let value = row.value.clone().unwrap_or(Value::Null);
    match (&row.role, &row.kind) {
        (Role::Add, _) => vec![seg("a adds one", C::DarkGray)],
        (Role::Item(_), Kind::Object(_)) => vec![seg(row.about.clone(), C::DarkGray)],
        (_, Kind::Switch) => switch(ui, view, row, row.on()),
        (_, Kind::Pick(_)) if value.is_null() => {
            vec![seg(format!("{} ▾", row.default.as_ref().map_or_else(String::new, text_of)), C::DarkGray)]
        }
        (_, Kind::Pick(_)) => vec![seg(format!("{} ▾", text_of(&value)), C::Cyan)],
        (_, Kind::Number { whole, .. }) => number(ui, row, &value, *whole, selected),
        (_, Kind::Text { path: true, .. }) => {
            let text = text_of(&value);
            vec![seg(short(&text, VALUE - 2), C::White), path_mark(root, &text)]
        }
        (_, Kind::Fixed(fixed)) => vec![seg(text_of(fixed), C::DarkGray)],
        (_, Kind::Object(_) | Kind::Map(_)) => match value.as_object().map_or(0, serde_json::Map::len) {
            0 => vec![seg(NOT_SET, C::DarkGray)],
            count => vec![seg(format!("{count} set"), C::Gray)],
        },
        (_, Kind::Items(_) | Kind::Words { .. }) => {
            let items = value.as_array().map_or(0, Vec::len);
            let shown = if items == 0 {
                NOT_SET.to_string()
            } else if matches!(row.kind, Kind::Words { .. }) && !row.open {
                let words: Vec<String> = value.as_array().into_iter().flatten().map(text_of).collect();
                short(&words.join(", "), VALUE)
            } else {
                format!("{items} item{}", if items == 1 { "" } else { "s" })
            };
            vec![seg(shown, C::Gray)]
        }
        _ => {
            let text = text_of(&value);
            vec![seg(short(&text, VALUE), if value.is_null() { C::DarkGray } else { C::White })]
        }
    }
}

/// A row in `cells`: what doesn't fit cut with `…`.
fn ellipsis(segs: Vec<Seg>, cells: usize) -> Vec<Seg> {
    if super::seg::width(&segs) <= cells {
        return fit(segs, cells);
    }
    let mut cut = super::seg::cells(&segs, 0, cells.saturating_sub(1));
    cut.push(seg(MORE, C::DarkGray));
    fit(cut, cells)
}

fn short(text: &str, cells: usize) -> String {
    if text.width() <= cells {
        text.to_string()
    } else {
        format!("{}{MORE}", take_cells(text, cells.saturating_sub(1)))
    }
}

/// `✓` when a path is there, `✗` when it isn't.
fn path_mark(root: &Path, text: &str) -> Seg {
    match (text.trim().is_empty(), picks::exists(root, text)) {
        (true, _) => seg("", C::Gray),
        (false, true) => seg(" ✓", C::Green),
        (false, false) => seg(" ✗", C::Red),
    }
}

/// A switch: its knob gliding across the track as it flips.
fn switch(ui: &Ui, view: &View, row: &Row, on_now: bool) -> Vec<Seg> {
    let glide = view.motion.flipped.get(&row.id).map_or(1.0, |(at, _)| progress(ui, *at, GLIDE));
    let share = if on_now { ease(glide) } else { 1.0 - ease(glide) };
    let knob = (share * (TRACK - 1) as f64).round() as usize;
    let track: String = (0..TRACK).map(|at| if at == knob { '●' } else { '━' }).collect();
    let color = if on_now { C::Green } else { C::DarkGray };
    let said = super::magi::screens::settings::switch(ui, on_now)
        .unwrap_or_else(|| seg(if on_now { " on" } else { " off" }, color));
    vec![seg(track, color), said]
}

/// A number rolling to its value, `◂ ▸` on the bar.
fn number(ui: &mut Ui, row: &Row, value: &Value, whole: bool, selected: bool) -> Vec<Seg> {
    let mut segs = match value.as_f64() {
        Some(target) => {
            let (shown, tint) = ui.roll(&format!("{ROLLING}{}", row.id), target, false, false);
            let text = if whole {
                format!("{}", shown.round() as i64)
            } else {
                format!("{:.2}", shown).trim_end_matches('0').trim_end_matches('.').to_string()
            };
            vec![seg(text, tint.unwrap_or(C::White))]
        }
        None => vec![seg(text_of(value), if value.is_null() { C::DarkGray } else { C::White })],
    };
    if selected {
        segs.push(seg("  ◂ ▸", C::DarkCyan));
    }
    segs
}

/// Where the value comes from, what it overrides, its default - gliding when `m` just moved it.
fn place_segs(ui: &Ui, view: &View, row: &Row) -> Vec<Seg> {
    let mut segs = Vec::new();
    if let Some(placed) = row.placed.as_ref().filter(|_| matches!(row.role, Role::Field)) {
        let others: Vec<String> = placed
            .others
            .iter()
            .map(|(from, value)| format!("{}: {}", from.name(), short(&text_of(value), 12)))
            .collect();
        if !others.is_empty() {
            let verb = if placed.wins() { "" } else { " wins" };
            segs.push(seg(format!("({}{verb}) ", others.join(", ")), C::DarkGray));
        }
        let tag = match placed.from {
            From::Default => String::new(),
            _ if row.tab == Tab::Project && others.is_empty() => String::new(),
            From::Profile => "team".to_string(),
            From::Project if row.top.team.is_some() => "only mine".to_string(),
            other => other.name().to_string(),
        };
        if !tag.is_empty() {
            let glide = view
                .motion
                .moved
                .as_ref()
                .filter(|(id, ..)| *id == row.id)
                .map(|(_, at, to_team)| (progress(ui, *at, MOVE), *to_team));
            let offset = glide.filter(|(t, _)| *t < 1.0).map_or(0, |(t, _)| ((1.0 - ease(t)) * GLIDE_CELLS) as usize);
            segs.push(seg(" ".repeat(offset), C::Gray));
            segs.push(seg(tag, if placed.from == From::Profile { C::Magenta } else { C::Cyan }));
            segs.push(seg(" ", C::Gray));
        }
    }
    if row.changed()
        && let Some(default) = &row.default
    {
        segs.push(seg(format!("(default: {}) ", short(&text_of(default), 16)), C::DarkGray));
    } else if !row.about.is_empty() && matches!(row.role, Role::Field) {
        segs.push(seg(row.about.clone(), C::DarkGray));
    }
    segs
}

/// What's under a row: its problem (unfolding), the picker open on it, the picks for what's typed.
fn under_row(ui: &Ui, view: &View, row: &Row, cells: usize) -> Vec<Vec<Seg>> {
    let mut lines = Vec::new();
    let indent = 4 + row.depth * 2;
    let typing = view.edit.as_ref().filter(|edit| edit.path == row.path && edit.tab == row.tab);
    let problem = typing.and_then(|edit| edit.problem.clone()).map(|why| (why, true)).or(row.problem.clone());
    if let Some((why, error)) = problem {
        let unfold = view
            .motion
            .folding
            .as_ref()
            .filter(|(id, ..)| *id == row.id)
            .map_or(1.0, |(_, _, at)| progress(ui, *at, UNFOLD));
        let shown = take_cells(&why, ((why.width() as f64) * ease(unfold)).ceil() as usize);
        lines.push(vec![
            seg(" ".repeat(indent), C::Gray),
            seg(format!("✗ {shown}"), if error { C::Red } else { C::Yellow }),
        ]);
    } else if let Some((_, why, at)) = view.motion.folded.as_ref().filter(|(id, ..)| *id == row.id) {
        let left = 1.0 - ease(progress(ui, *at, UNFOLD));
        if left > 0.0 {
            let shown = take_cells(why, ((why.width() as f64) * left).ceil() as usize);
            lines.push(vec![seg(" ".repeat(indent), C::Gray), seg(format!("✗ {shown}"), C::DarkGray)]);
        }
    }
    if let Some(picker) = view.picker.as_ref().filter(|picker| picker.path == row.path) {
        let opened = progress(ui, picker.opened, UNFOLD);
        let count = ((picker.choices.len() as f64) * ease(opened)).ceil() as usize;
        for (at, choice) in picker.choices.iter().enumerate().take(count) {
            let line = vec![seg(" ".repeat(indent + LABEL - 2), C::Gray), seg(format!(" {choice} "), C::White)];
            let line = if at == picker.index { focus_row(line, cells.min(indent + LABEL + VALUE)) } else { line };
            lines.push(aim(line, Target::Settings(Spot::Choice(at))));
        }
    }
    if let Some(edit) = typing {
        for (at, pick) in matching(edit).iter().take(6).enumerate() {
            let lit = edit.pick == Some(at);
            let line = vec![
                seg(" ".repeat(indent + LABEL - 2), C::Gray),
                seg(format!(" {pick} "), if lit { C::Black } else { C::Gray }),
            ];
            let line = if lit { band(line, indent + LABEL - 2, cells, C::Black, C::Cyan) } else { line };
            lines.push(aim(line, Target::Settings(Spot::Pick(at))));
        }
    }
    lines
}

/// The pending bar: the profile's changes, what a change needs, or what the editor asks; wiping away after a save.
fn bar(ui: &mut Ui, view: &View, cells: usize) -> Vec<Vec<Seg>> {
    let mut lines = Vec::new();
    let count = pending(ui);
    let file = ui.profile_draft.as_ref().map(lazyrunner_core::settings::draft::Draft::file_name).unwrap_or_default();
    if let Some(asking) = view.asking {
        let ask = match asking {
            super::settings_view::Asking::Drop => format!(" Drop {count} change{} to {file}? y drops · n keeps them ", plural(count)),
            super::settings_view::Asking::SaveNew => " Save the new profile for t the team (.lazyrunner.json in the repo) · o only me (your profiles folder) · Esc not yet ".to_string(),
        };
        lines.push(fit(vec![on(ask, C::Black, C::Yellow)], cells));
        return lines;
    }
    if let Some(init) = &view.init {
        let kept = init.kept.iter().filter(|kept| **kept).count();
        let text = format!(
            " New {file}: {kept} of {} apps found kept · Space keeps or leaves one out · Ctrl+S save · Esc leave ",
            init.found.len()
        );
        lines.push(fit(vec![on(text, C::Black, C::Yellow)], cells));
        return lines;
    }
    let (shown, _) = ui.roll(&format!("{ROLLING}{PENDING}"), count as f64, false, true);
    let saving = view.motion.saved.filter(|(at, _)| progress(ui, *at, ROLL_DOWN + WIPE) < 1.0);
    if count > 0 || saving.is_some() {
        let shown = shown.round() as usize;
        let agent = ui
            .profile_draft
            .as_ref()
            .filter(|draft| !draft.by_agent.is_empty())
            .map_or(String::new(), |_| " (an agent's among them)".into());
        let conflicts = ui
            .profile_draft
            .as_ref()
            .filter(|draft| !draft.conflicts.is_empty())
            .map_or(String::new(), |draft| format!(" · changed on disk too: {}", draft.conflicts.join(", ")));
        let text = format!(" {shown} change{} to {file}{agent}{conflicts}", plural(shown));
        let actions = [(" · c diff", Spot::Diff), (" · Ctrl+S save", Spot::Save), (" · Esc drop ", Spot::Drop)];
        let mut parts = vec![on(text, C::Black, C::Yellow)];
        parts.extend(actions.map(|(said, spot)| on(said, C::Black, C::Yellow).at(Target::Settings(spot))));
        let mut line = fit(parts, cells);
        if let Some((at, _)) = saving {
            let wiping = ui.now.saturating_duration_since(at).saturating_sub(ROLL_DOWN);
            let through = wiping.as_secs_f64() / WIPE.as_secs_f64();
            if !wiping.is_zero() {
                let left = ((1.0 - ease(through)) * cells as f64) as usize;
                line = sweep(super::seg::cells(&line, 0, left), through, cells, C::Black, C::White);
            }
        }
        lines.push(line);
    } else if let Some(said) = needs_said(view.needs) {
        lines.push(vec![seg(format!(" ↻ {said}"), C::Cyan)]);
    }
    lines
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

/// `/`: a box of the fields found, the letters that matched lit.
fn overlay_search(ui: &Ui, (lines, sources): (&mut [Vec<Seg>], &Sources), query: &str, index: usize, cells: usize) {
    let found = search(query, sources);
    let inner = (cells.saturating_sub(8)).min(90);
    let left = (cells.saturating_sub(inner + 2)) / 2;
    let edge = |text: String| {
        let mut row = vec![seg(text.clone(), C::Cyan)];
        row.push(seg("─".repeat((inner + 1).saturating_sub(text.width())), C::Cyan));
        row.push(seg(if text.starts_with('┌') { "┐" } else { "┘" }, C::Cyan));
        row
    };
    let mut boxed = vec![edge(format!("┌ / {query}{} ", ui.cursor()))];
    for (at, hit) in found.iter().enumerate() {
        let mut row = vec![seg(" ", C::Gray)];
        for (position, c) in hit.label.chars().enumerate() {
            row.push(seg(c.to_string(), if hit.lit.contains(&position) { C::Yellow } else { C::White }));
        }
        row.push(seg(format!("  {}  ", hit.trail), C::DarkCyan));
        row.push(seg(hit.about.clone(), C::DarkGray));
        let row = ellipsis(row, inner);
        let row = if at == index { focus_row(row, inner) } else { row };
        let mut framed = vec![seg("│", C::Cyan)];
        framed.extend(row);
        framed.push(seg("│", C::Cyan));
        boxed.push(aim(framed, Target::Settings(Spot::Found(at))));
    }
    if found.is_empty() {
        boxed.push(vec![
            seg("│", C::Cyan),
            seg(super::seg::pad(" no field matches", inner), C::DarkGray),
            seg("│", C::Cyan),
        ]);
    }
    boxed.push(edge("└ Enter goes to it · ↑ ↓ · Esc ".to_string()));
    for (at, row) in boxed.into_iter().enumerate() {
        if let Some(line) = lines.get_mut(at + 2) {
            let mut over = vec![seg(" ".repeat(left), C::Gray)];
            over.extend(row);
            *line = super::seg::splice(std::mem::take(line), over);
        }
    }
}

/// Opened from the `,` menu: the editor grows out of the menu's box to the whole screen, the menu's group titles
/// gliding from their rows in the menu to the sections' places on the left as they become the sections.
fn grow(ui: &Ui, view: &View, lines: Vec<Vec<Seg>>, (cells, body): (usize, std::ops::Range<usize>)) -> Vec<Vec<Seg>> {
    let head = body.start;
    let Some(at) = view.motion.opened.filter(|_| view.motion.from_menu) else { return lines };
    let t = progress(ui, at, GROW);
    if t >= 1.0 {
        return lines;
    }
    let grown = ease(t);
    let height = lines.len();
    let (box_w, box_h) = (MENU_CELLS.min(cells) as f64, (height / 2) as f64);
    let width = (box_w + (cells as f64 - box_w) * grown) as usize;
    let rows = (box_h + (height as f64 - box_h) * grown) as usize;
    let (left, top) = ((cells - width.min(cells)) / 2, (height - rows.min(height)) / 2);
    let mut grown_lines: Vec<Vec<Seg>> = lines
        .into_iter()
        .enumerate()
        .map(|(at, line)| {
            if at < top || at >= top + rows {
                return Vec::new();
            }
            // The sections' column is the menu's titles' to fill as they glide in.
            let in_body = body.contains(&at);
            let line = if in_body { super::seg::cells(&line, TREE, usize::MAX) } else { line };
            let pad = if in_body { TREE } else { 0 };
            let mut kept = vec![seg(" ".repeat(left.max(pad)), C::Gray)];
            kept.extend(super::seg::cells(&line, left.saturating_sub(pad), (left + width).saturating_sub(pad)));
            kept
        })
        .collect();
    let sections = view.tab.sections();
    let menu_top = (height / 2).saturating_sub(sections.len());
    let menu_left = (cells.saturating_sub(MENU_CELLS)) / 2 + 1;
    for (index, section) in sections.iter().enumerate() {
        let from = (menu_left as f64, (menu_top + index * 2) as f64);
        let to = (0.0, (head + 1 + index) as f64);
        let (x, y) = (from.0 + (to.0 - from.0) * grown, from.1 + (to.1 - from.1) * grown);
        let title = if grown < 0.5 { section.to_uppercase() } else { section.clone() };
        let color = if grown < 0.5 { C::DarkCyan } else { C::Gray };
        if let Some(line) = grown_lines.get_mut(y.round() as usize) {
            let over = vec![seg(" ".repeat(x.round() as usize), C::Gray), seg(format!("   {title}"), color)];
            *line = super::seg::splice(std::mem::take(line), over);
        }
    }
    grown_lines
}
