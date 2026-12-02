//! The settings editor's keys (#115). A screen's key still goes to its screen, unless text is being typed - then
//! every key is text. The keys and what they do are listed in `screen_keys::SETTINGS` for `?`.

use crossterm::event::{KeyEvent, KeyModifiers};
use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::settings::fields::Needs;

use super::actions::Run;
use super::keys::{list_step, typed, wrapped};
use super::mouse::Target;
use super::settings_change as change;
use super::settings_rows::Sources;
use super::settings_view::{self, Asking, Search, Spot, Tab, view, view_mut};
use super::{Ui, screens};

/// Handles a key while the editor is open.
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) {
    let Some(state) = view(ui) else { return };
    if state.keys.is_some() {
        return keys_tab_key(ui, controller, name, key);
    }
    if let Some(asking) = state.asking {
        return answer(ui, controller, asking, name);
    }
    if state.search.is_some() {
        return search_key(ui, controller, name, key);
    }
    if state.edit.is_some() {
        return edit_key(ui, controller, name, key);
    }
    if state.picker.is_some() {
        return picker_key(ui, controller, name);
    }
    if let Some(screen) = screens::Screen::by_bound(ui, name) {
        ui.overlay = None;
        screens::open_on(ui, controller, screen, None);
        return;
    }
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match name {
        "Escape" | "q" | "," => back(ui, controller),
        "Tab" | "Shift+Tab" => switch_tab(ui, controller),
        "/" => {
            if let Some(view) = view_mut(ui) {
                view.search = Some(Search::default());
            }
        }
        "j" if alt => change::reorder(ui, controller, 1),
        "k" if alt => change::reorder(ui, controller, -1),
        "j" | "DownArrow" => step_row(ui, controller, 1),
        "k" | "UpArrow" => step_row(ui, controller, -1),
        "g" | "Home" => go_end(ui, controller, false),
        "G" | "End" => go_end(ui, controller, true),
        "h" => to_tree(ui),
        "l" => to_fields(ui),
        "LeftArrow" | "RightArrow" | "-" | "+" => sideways(ui, controller, name),
        "Enter" | "Space" => enter(ui, controller, name),
        "a" => {
            if let Some(row) = change::selected(ui, controller) {
                change::add(ui, controller, &row);
            }
        }
        "Delete" => change::remove(ui, controller),
        "r" => change::reset(ui, controller),
        "u" => super::settings_move::undo(ui, controller),
        "m" => super::settings_move::move_value(ui, controller),
        "y" => change::copy(ui, controller),
        "c" => {
            let pending = change::pending(ui) > 0;
            if let Some(view) = view_mut(ui) {
                view.diff = pending && !view.diff;
            }
        }
        "Ctrl+S" => change::save(ui, controller),
        "R" => restart(ui, controller),
        "p" => reload(ui, controller),
        "?" => {
            ui.behind = ui.overlay.take();
            ui.overlay = Some(super::Overlay::Help);
        }
        _ => ui.shake_at = Some(ui.now),
    }
}

/// The Keys tab's keys (#88): its own first; then the tabs, the way back and `?` as on the other tabs.
fn keys_tab_key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) {
    if super::key_editor::key(ui, controller, name, key) {
        return;
    }
    match name {
        "Tab" | "Shift+Tab" => switch_tab(ui, controller),
        "Escape" | "q" | "," => ui.overlay = None,
        "?" => {
            ui.behind = ui.overlay.take();
            ui.overlay = Some(super::Overlay::Help);
        }
        _ => {
            if let Some(screen) = screens::Screen::by_bound(ui, name) {
                ui.overlay = None;
                screens::open_on(ui, controller, screen, None);
            } else {
                ui.shake_at = Some(ui.now);
            }
        }
    }
}

/// The answer to what the editor asked.
fn answer(ui: &mut Ui, controller: &mut Controller, asking: Asking, name: &str) {
    let clear = |ui: &mut Ui| {
        if let Some(view) = view_mut(ui) {
            view.asking = None;
        }
    };
    match (asking, name) {
        (Asking::Drop, "y") => {
            change::drop_changes(ui, controller);
            ui.overlay = None;
        }
        (Asking::SaveNew, "t") => {
            clear(ui);
            super::settings_init::save(ui, controller, true);
        }
        (Asking::SaveNew, "o") => {
            clear(ui);
            super::settings_init::save(ui, controller, false);
        }
        (_, "n" | "Escape" | "q") => clear(ui),
        _ => {}
    }
}

fn search_key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) {
    let query = view(ui).and_then(|view| view.search.as_ref()).map(|search| search.query.clone()).unwrap_or_default();
    let found = super::settings_search::search(&query, &Sources::of(ui, controller));
    let Some(state) = view_mut(ui).and_then(|view| view.search.as_mut()) else { return };
    match name {
        "Escape" => {
            if let Some(view) = view_mut(ui) {
                view.search = None;
            }
        }
        _ if list_step(name, key).is_some() => {
            state.index = wrapped(state.index, list_step(name, key).unwrap_or_default(), found.len());
        }
        "Backspace" => {
            state.query.pop();
            state.index = 0;
        }
        "Enter" => {
            let Some(hit) = found.get(state.index).cloned() else { return };
            if let Some(view) = view_mut(ui) {
                view.search = None;
            }
            change::jump(ui, controller, hit.tab, &hit.path);
        }
        _ => {
            if let Some(c) = typed(key) {
                state.query.push(c);
                state.index = 0;
            }
        }
    }
}

fn edit_key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) {
    match name {
        "Escape" => {
            if let Some(view) = view_mut(ui) {
                view.edit = None;
                view.motion.folding = None;
            }
            return;
        }
        "Enter" => return change::commit(ui, controller),
        "Tab" => return change::complete(ui, controller),
        "Ctrl+V" => {
            if let Ok(pasted) = (ui.paste)()
                && let Some(edit) = view_mut(ui).and_then(|view| view.edit.as_mut())
            {
                edit.text.push_str(pasted.trim_end_matches(['\r', '\n']));
            }
        }
        _ => {
            let Some(edit) = view_mut(ui).and_then(|view| view.edit.as_mut()) else { return };
            let picks = change::matching(edit).len();
            match name {
                "Backspace" => {
                    edit.text.pop();
                }
                "DownArrow" | "UpArrow" if picks > 0 => {
                    let by = if name == "DownArrow" { 1 } else { -1 };
                    edit.pick = Some(edit.pick.map_or(0, |at| wrapped(at, by, picks)));
                }
                _ => {
                    if let Some(c) = typed(key) {
                        edit.text.push(c);
                        edit.pick = None;
                    }
                }
            }
        }
    }
    change::refresh_edit(ui, controller);
}

fn picker_key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let Some(picker) = view_mut(ui).and_then(|view| view.picker.as_mut()) else { return };
    let count = picker.choices.len();
    match name {
        "j" | "DownArrow" => picker.index = wrapped(picker.index, 1, count),
        "k" | "UpArrow" => picker.index = wrapped(picker.index, -1, count),
        "Enter" | "Space" => change::pick(ui, controller),
        "Escape" | "q" => {
            if let Some(view) = view_mut(ui) {
                view.picker = None;
            }
        }
        _ => {}
    }
}

/// `Esc`: what's open closes first (the diff), then the editor - asked first while the profile has changes.
fn back(ui: &mut Ui, controller: &mut Controller) {
    let (pending, now) = (change::pending(ui), ui.now);
    let Some(view) = view_mut(ui) else { return };
    if view.diff {
        view.diff = false;
        return;
    }
    if !view.in_tree {
        view.in_tree = true;
        view.motion.back = Some(now);
        return;
    }
    if pending > 0 && view.init.is_none() {
        view.asking = Some(Asking::Drop);
        return;
    }
    if view.init.is_some() {
        ui.profile_draft = None;
    }
    let _ = controller;
    ui.overlay = None;
}

/// `Tab`: lazyrunner, Project, Keys and round again.
fn switch_tab(ui: &mut Ui, controller: &Controller) {
    let now = ui.now;
    let Some(view) = view_mut(ui) else { return };
    match (view.keys.is_some(), view.tab) {
        (true, _) => (view.keys, view.tab) = (None, Tab::Machine),
        (false, Tab::Project) => view.keys = Some(Box::default()),
        (false, tab) => view.tab = tab.other(),
    }
    view.row = 0;
    view.motion.section = Some(now);
    let _ = controller;
}

fn step_row(ui: &mut Ui, controller: &Controller, by: isize) {
    let count = change::shown(ui, controller).len();
    let now = ui.now;
    let Some(view) = view_mut(ui) else { return };
    if view.in_tree {
        let sections = view.tab.sections().len();
        let next = wrapped(view.section(), by, sections);
        view.set_section(next, now);
        return;
    }
    view.row = wrapped(view.row, by, count);
}

fn go_end(ui: &mut Ui, controller: &Controller, last: bool) {
    let count = change::shown(ui, controller).len();
    let now = ui.now;
    let Some(view) = view_mut(ui) else { return };
    if view.in_tree {
        let sections = view.tab.sections().len();
        view.set_section(if last { sections.saturating_sub(1) } else { 0 }, now);
    } else {
        view.row = if last { count.saturating_sub(1) } else { 0 };
    }
}

fn to_tree(ui: &mut Ui) {
    let now = ui.now;
    if let Some(view) = view_mut(ui).filter(|view| !view.in_tree) {
        view.in_tree = true;
        view.motion.back = Some(now);
    }
}

fn to_fields(ui: &mut Ui) {
    let now = ui.now;
    if let Some(view) = view_mut(ui).filter(|view| view.in_tree) {
        view.in_tree = false;
        view.motion.section = Some(now);
    }
}

/// `←` `→` (and `-` `+`): a number, pick or switch on the bar steps; else `←` goes back to the sections.
fn sideways(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let in_tree = view(ui).is_some_and(|view| view.in_tree);
    let by = if matches!(name, "RightArrow" | "+") { 1 } else { -1 };
    if in_tree {
        if by > 0 {
            to_fields(ui);
        }
        return;
    }
    if !change::step(ui, controller, by) && name == "LeftArrow" {
        to_tree(ui);
    }
}

/// `Enter` / `Space`: into the section's fields from the tree, else the field acts; `Space` on an app init found
/// keeps it or leaves it out.
fn enter(ui: &mut Ui, controller: &mut Controller, name: &str) {
    if view(ui).is_some_and(|view| view.in_tree) {
        to_fields(ui);
        return;
    }
    if name == "Space"
        && let Some(row) = change::selected(ui, controller)
        && let (Some(_), super::settings_rows::Role::Item(index)) = (row.kept, &row.role)
    {
        super::settings_init::toggle(ui, controller, *index);
        return;
    }
    change::act(ui, controller);
}

/// `R`: what the last change needs - the apps restarted, or lazyrunner opened again.
fn restart(ui: &mut Ui, controller: &mut Controller) {
    match view(ui).map(|view| view.needs) {
        Some(Needs::App) => super::keys::run(ui, controller, &Run::RestartAll),
        Some(Needs::Restart) => {
            let start = controller.states.iter().any(lazyrunner_core::run::app::AppState::is_running);
            let root = controller.root.clone();
            super::keys::reopen(ui, controller, root, start, "a setting that needs it");
        }
        _ => controller.add_log("Nothing waits for a restart", Hue::DarkGray),
    }
}

/// `p`: the profile read again (lazyrunner reopens on it) - once its changes are saved or dropped.
fn reload(ui: &mut Ui, controller: &mut Controller) {
    let pending = change::pending(ui);
    if pending > 0 {
        controller.add_log(
            format!(
                "Save (Ctrl+S) or drop (Esc) the {pending} pending change{} first",
                if pending == 1 { "" } else { "s" }
            ),
            Hue::Yellow,
        );
        return;
    }
    ui.overlay = None;
    super::keys::run(ui, controller, &Run::ReloadProfile);
}

/// Whether the editor has the screen keys: never while text is typed.
pub fn typing(ui: &Ui) -> bool {
    settings_view::typing(ui)
}

/// A click while the editor is open: on a tab, a section, a field (twice: as `Enter`), a switch (it flips), a
/// picker's choice or a pick (taken), the pending bar's diff, save or drop, a search result (gone to); a field's name
/// in the log opens it here. Anywhere else nothing happens - a click never closes the editor. False when it isn't
/// open.
pub fn click(ui: &mut Ui, controller: &mut Controller, target: Option<Target>, double: bool) -> bool {
    if view(ui).is_none() {
        return false;
    }
    let spot = match target {
        Some(Target::Settings(spot)) => spot,
        Some(Target::Field(link)) => {
            if let Some((tab, path)) = ui.field_links.get(link).and_then(|key| change::find(key)) {
                settings_view::open_at(ui, controller, tab, &path);
            }
            return true;
        }
        _ => return true,
    };
    let now = ui.now;
    match spot {
        Spot::Tab(tab) => {
            if let Some(view) = view_mut(ui)
                && (view.tab != tab || view.keys.is_some())
            {
                (view.keys, view.tab, view.row) = (None, tab, 0);
                view.motion.section = Some(now);
            }
        }
        Spot::Keys => {
            if view(ui).is_some_and(|view| view.keys.is_none()) {
                super::key_editor::open(ui);
            }
        }
        Spot::KeyRow(at) => super::key_editor::click_row(ui, controller, at, double),
        Spot::Section(at) => {
            if let Some(view) = view_mut(ui) {
                view.set_section(at, now);
                view.in_tree = true;
            }
        }
        Spot::Row(at) | Spot::Switch(at) => {
            if let Some(view) = view_mut(ui) {
                (view.row, view.in_tree) = (at, false);
            }
            if double || matches!(spot, Spot::Switch(_)) {
                change::act(ui, controller);
            }
        }
        Spot::Choice(at) => {
            if let Some(picker) = view_mut(ui).and_then(|view| view.picker.as_mut()) {
                picker.index = at;
            }
            change::pick(ui, controller);
        }
        Spot::Pick(at) => {
            if let Some(edit) = view_mut(ui).and_then(|view| view.edit.as_mut()) {
                edit.pick = Some(at);
            }
            change::commit(ui, controller);
        }
        Spot::Diff => {
            let pending = change::pending(ui) > 0;
            if let Some(view) = view_mut(ui) {
                view.diff = pending && !view.diff;
            }
        }
        Spot::Save => change::save(ui, controller),
        Spot::Drop => {
            if let Some(view) = view_mut(ui) {
                view.asking = Some(Asking::Drop);
            }
        }
        Spot::Found(at) => {
            let query = view(ui).and_then(|view| view.search.as_ref()).map(|search| search.query.clone());
            let found = super::settings_search::search(&query.unwrap_or_default(), &Sources::of(ui, controller));
            if let Some(hit) = found.get(at).cloned() {
                if let Some(view) = view_mut(ui) {
                    view.search = None;
                }
                change::jump(ui, controller, hit.tab, &hit.path);
            }
        }
    }
    true
}
