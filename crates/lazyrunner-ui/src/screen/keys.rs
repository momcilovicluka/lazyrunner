//! Keys: vim-style navigation and search, the panel keys (from the action list), the overlays, the database
//! picker, and what each action does.

use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use lazyrunner_core::changelog;
use lazyrunner_core::output::Hue;
use lazyrunner_core::profile::{AppKind, services};
use lazyrunner_core::run::secrets;
use lazyrunner_core::run::{Command, Controller, Origin};
use serde_json::{Map, Value, json};

use super::actions::{self, Action, Run};
use super::checklist::{Checklist, Fix, WINNAT};
use super::columns;
use super::motion::{Motion, Spot};
use super::overlays::menu_items;
use super::{Exit, Overlay, Picker, Search, Ui};

/// The letter that with Alt opens the background jobs (#120).
const JOBS_KEY: &str = "j";
/// `Alt+h`, without its Alt: which lines a column hides.
const HIDE_KEY: &str = "h";
/// `Alt+o`, without its Alt: Seq's page.
const SEQ_KEY: &str = "o";
/// gg: the second g has to follow within this time.
pub(crate) const CHORD: Duration = Duration::from_millis(600);
const DEFAULT_WIDTH: f64 = 33.0;
const PICKER_PAGE: usize = 10;

/// A key as the actions name it: "a", "A", "/", "Space", "Ctrl+L", "Enter", "Escape", "UpArrow", "Shift+Tab".
pub fn key_name(key: &KeyEvent) -> String {
    if key.modifiers.contains(KeyModifiers::CONTROL)
        && let KeyCode::Char(c) = key.code
        && c.is_ascii_alphabetic()
    {
        return format!("Ctrl+{}", c.to_ascii_uppercase());
    }
    match key.code {
        KeyCode::Char(' ') => "Space".into(),
        KeyCode::Char(c) => c.to_string(),
        KeyCode::Enter => "Enter".into(),
        KeyCode::Esc => "Escape".into(),
        KeyCode::Tab => "Tab".into(),
        KeyCode::BackTab => "Shift+Tab".into(),
        KeyCode::Backspace => "Backspace".into(),
        KeyCode::Up => "UpArrow".into(),
        KeyCode::Down => "DownArrow".into(),
        KeyCode::Left => "LeftArrow".into(),
        KeyCode::Right => "RightArrow".into(),
        KeyCode::PageUp => "PageUp".into(),
        KeyCode::PageDown => "PageDown".into(),
        KeyCode::Home => "Home".into(),
        KeyCode::End => "End".into(),
        KeyCode::Insert => "Insert".into(),
        KeyCode::Delete => "Delete".into(),
        KeyCode::F(n) => format!("F{n}"),
        _ => String::new(),
    }
}

/// The user is in a prompt: the palette, a search, a filter, a note, the theme picker's search.
pub fn prompt(ui: &Ui) -> bool {
    ui.search.as_ref().is_some_and(|search| search.typing)
        || ui.picker.as_ref().is_some_and(|picker| picker.filtering || picker.new_name.is_some())
        || super::save_points::typing(ui)
        || super::database_files::typing(ui)
        || super::sources::typing(ui)
        || matches!(&ui.overlay, Some(Overlay::Pull(card)) if card.typing())
        || matches!(&ui.overlay, Some(Overlay::Palette { .. } | Overlay::Themes { .. }))
        || matches!(&ui.overlay, Some(Overlay::Marks { note: Some(_), .. } | Overlay::Marks { naming: Some(_), .. }))
        || matches!(&ui.overlay, Some(Overlay::Sheet { typing: Some(_), .. }))
        || matches!(&ui.overlay, Some(Overlay::Audit { typing: true, .. }))
        || matches!(&ui.overlay, Some(Overlay::Worktrees { filter, branch, .. }) if filter.typing || branch.filter.typing)
        || super::worktree_new::typing(ui)
        || matches!(&ui.overlay, Some(Overlay::Requests(view)) if view.typing || view.form.is_some())
        || super::events::typing(ui)
        || matches!(&ui.overlay, Some(Overlay::Timeline(view)) if view.typing)
        || (ui.tests_typing && matches!(ui.overlay, Some(Overlay::Tests { .. })))
        || super::code::typing(ui)
        || super::list_filter::typing(ui)
        || super::settings_view::typing(ui)
}

pub(super) fn typed(key: &KeyEvent) -> Option<char> {
    match key.code {
        // AltGr arrives as Ctrl+Alt on Windows: @ [ ] { } \ | on many layouts.
        KeyCode::Char(c)
            if (!key.modifiers.contains(KeyModifiers::CONTROL) || key.modifiers.contains(KeyModifiers::ALT))
                && !c.is_control() =>
        {
            Some(c)
        }
        _ => None,
    }
}

/// Handles one key.
pub fn press(ui: &mut Ui, controller: &mut Controller, key: KeyEvent) {
    ui.user_key_at = Some(ui.now);
    let before = super::jumps::before(ui, controller);
    press_key(ui, controller, key);
    super::jumps::noticed(ui, controller, before);
}

/// The id of an action, as the keymap knows it.
fn id_of(run: &Run) -> String {
    super::keymap::id(run)
}

fn press_key(ui: &mut Ui, controller: &mut Controller, key: KeyEvent) {
    // A key the keymap binds is named as it binds it (Alt+t, Ctrl+Shift+K); text being typed is text (#88).
    let bound = if prompt(ui) { None } else { super::key_names::of_event(&key) };
    let name = match key_name(&key) {
        _ if bound.as_deref().is_some_and(|bound| ui.keymap.claims(bound)) => bound.clone().unwrap_or_default(),
        // The Alt+letters that are actions of their own (a search's Alt+r and Alt+c are the search's).
        name if matches!(name.as_str(), "d" | "f" | "b" | "p" | "l" | "g" | "s" | "S" | "." | "q" | "x" | "w")
            && key.modifiers.contains(KeyModifiers::ALT)
            && !key.modifiers.contains(KeyModifiers::CONTROL) =>
        {
            format!("Alt+{name}")
        }
        // Alt+j opens the background jobs (#120), Alt+h hides lines and Alt+o opens Seq, but where a list moves with
        // one it still moves, and text being typed is text.
        name if matches!(name.as_str(), JOBS_KEY | HIDE_KEY | SEQ_KEY)
            && key.modifiers == KeyModifiers::ALT
            && !prompt(ui)
            && !matches!(ui.overlay, Some(Overlay::AllSettings(_))) =>
        {
            format!("Alt+{name}")
        }
        name => name,
    };
    let name = if name == "Enter" && key.modifiers.contains(KeyModifiers::CONTROL) && !prompt(ui) {
        ui.keymap.first(&id_of(&Run::OpenInEditor), "O").unwrap_or_default()
    } else {
        name
    };
    if name == "Ctrl+C" {
        ui.exit = Some(Exit::Quit);
        return;
    }
    if name == "Escape" && super::select::dragging(ui) {
        super::select::cancel(ui, controller);
        return;
    }
    if ui.follow.on {
        if ui.keymap.first(&id_of(&Run::Follow), "F").is_some_and(|follow| follow == name) {
            super::follow::toggle(ui, controller);
        } else if bound.as_deref().is_some_and(|bound| super::magi::keys(ui).iter().any(|key| key == bound)) {
            super::magi::toggle(ui, controller);
        } else {
            super::follow::refused(ui);
        }
        return;
    }
    // A key ends the reload show at once, and does what it does (Esc only ends it).
    if ui.reload.take().is_some() && name == "Escape" {
        return;
    }
    if name == "c" && matches!(&ui.overlay, Some(Overlay::Checklist(list)) if list.is_holding()) {
        copy_checklist(ui, controller);
        return;
    }
    if name == "Enter"
        && let Some(Overlay::Checklist(list)) = &mut ui.overlay
        && list.is_holding()
        && let Some(field) = list.items.get(list.selected).and_then(|item| {
            super::settings_change::mention(&item.detail).map(|(start, end)| item.detail[start..end].to_string())
        })
    {
        // The doctor's row names a field: the checklist closes and the settings editor opens on it (#115).
        list.skip = true;
        ui.open_field = Some(field);
        return;
    }
    if let Some(Overlay::Checklist(list)) = &mut ui.overlay {
        if list.is_holding()
            && checklist_key(list, controller, &name, &mut ui.replay, ui.clipboard, &mut ui.motion, ui.now)
        {
            return;
        }
        if name == "r" {
            // r is the checklist's own: it retries what failed, does nothing while checks run, else only closes it -
            // it never reaches the columns (pressed again during a retry it used to restart the focused app).
            if !list.retry(controller) && !list.is_checking() {
                list.skip = true;
            }
            return;
        }
        if list.manual && !matches!(name.as_str(), "Escape" | "q") {
            // Opened by hand, it closes only on its close keys: j k move through it while it still checks too.
            match name.as_str() {
                "j" | "DownArrow" | "k" | "UpArrow" => {
                    if list.select(if matches!(name.as_str(), "j" | "DownArrow") { 1 } else { -1 }) {
                        ui.motion.flash(Spot::Wrapped, ui.now);
                    }
                }
                _ => ui.shake_at = Some(ui.now),
            }
            return;
        }
        // Skips what's still running; the loop closes the checklist and runs the key right away.
        list.skip = true;
        if !matches!(name.as_str(), "Escape" | "Enter" | "Space") {
            ui.replay = Some(key);
        }
        return;
    }
    if super::magi::key(ui, controller, &name, bound.as_deref()) {
        return;
    }
    if let Some(back) = super::jumps::travel_key(ui, &key)
        && super::jumps::can_travel(ui)
    {
        super::jumps::travel(ui, controller, back);
        return;
    }
    if ui.overlay.is_some() {
        if name == "Enter" {
            ui.motion.chose();
        }
        overlay_key(ui, controller, &name, &key);
        return;
    }
    if ui.picker.is_some() {
        picker_key(ui, controller, &name, &key);
        return;
    }
    if ui.search.as_ref().is_some_and(|search| search.typing) {
        search_key(ui, controller, &name, &key);
        return;
    }
    if name == "Enter" && super::agent_chips::enter(ui) {
        return;
    }
    if ui.keymap.claims(&name) {
        ui.pending_g = None;
        action_key(ui, controller, &name);
        return;
    }
    let chord = ui.pending_g.is_some_and(|at| ui.now.saturating_duration_since(at) < CHORD);
    ui.pending_g = None;
    if name == "g" {
        if chord {
            scroll(ui, controller, isize::MAX / 2);
        } else {
            ui.pending_g = Some(ui.now);
        }
        return;
    }
    if navigation(ui, controller, &name) {
        return;
    }
    action_key(ui, controller, &name);
}

/// `c` while the checklist holds: copies it as a Markdown report for an issue, its rows flashing.
fn copy_checklist(ui: &mut Ui, controller: &mut Controller) {
    let Some(Overlay::Checklist(list)) = &ui.overlay else { return };
    let report = super::bundle::checklist_report(ui, controller, list);
    match (ui.clipboard)(&report) {
        Ok(()) => {
            let now = ui.now;
            if let Some(Overlay::Checklist(list)) = &mut ui.overlay {
                list.flashed = Some(now);
            }
            controller
                .add_log("Copied the startup checklist as a Markdown report - paste it into an issue", Hue::Green);
        }
        Err(why) => controller.add_log(format!("✗ Couldn't copy the startup checklist ({why})"), Hue::Red),
    }
}

/// The startup doctor's keys while the checklist holds: `j` `k` pick a check (the bar flashes going round the end),
/// `f` fixes it, `a` fixes the safe ones, `Esc` holds the countdown to the start. False for any other key: it
/// continues, as before.
fn checklist_key(
    list: &mut Checklist,
    controller: &mut Controller,
    name: &str,
    replay: &mut Option<KeyEvent>,
    clipboard: fn(&str) -> Result<(), String>,
    motion: &mut Motion,
    now: Instant,
) -> bool {
    match name {
        "j" | "DownArrow" | "k" | "UpArrow" => {
            if list.select(if matches!(name, "j" | "DownArrow") { 1 } else { -1 }) {
                motion.flash(Spot::Wrapped, now);
            }
        }
        "a" => list.fix_safe(controller),
        "n" | "N" => {
            list.next_problem(name == "n");
        }
        "i" => {
            if !list.set_aside(controller) {
                list.ignore();
            }
        }
        "f" => {
            if let Some(index) = list.fix_target() {
                fix_check(list, controller, index, replay, clipboard);
            }
        }
        "[" | "]" => return list.pick_session(controller, if name == "]" { 1 } else { -1 }),
        "Escape" => return list.hold(),
        _ => return false,
    }
    true
}

/// Runs check `index`'s fix (`f`, or a click on its `FIX` tag): the database picker once the checklist closes, the
/// copied commands that free reserved ports, or the fix itself.
pub(super) fn fix_check(
    list: &mut Checklist,
    controller: &mut Controller,
    index: usize,
    replay: &mut Option<KeyEvent>,
    clipboard: fn(&str) -> Result<(), String>,
) {
    match list.fix_of(index) {
        Some(Fix::Database) => {
            list.skip = true;
            *replay = Some(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE)); // the picker, once closed
        }
        Some(Fix::Winnat) => list.copied(index, clipboard(WINNAT)),
        Some(Fix::Sqlcmd) => list.copied(index, clipboard(lazyrunner_core::run::sql::INSTALL)),
        Some(Fix::Audit) => {
            list.skip = true;
            *replay = Some(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::NONE)); // the audit view, once closed
        }
        Some(fix) => list.start_fix(controller, index, fix),
        None => {}
    }
}

/// A key a view (tests, requests) doesn't use, run as on the columns; what it opens (settings, the key reference,
/// the database picker…) goes back to the view when it closes.
fn from_view(ui: &mut Ui, controller: &mut Controller, name: &str) {
    if actions::find(ui, controller, name).is_some_and(|action| action.run == Run::OpenSeq) {
        return action_key(ui, controller, name); // it opens on what the view has picked: the view stays
    }
    let view = ui.overlay.take();
    action_key(ui, controller, name);
    let opened = ui.overlay.is_some() || ui.picker.is_some() || ui.search.as_ref().is_some_and(|search| search.typing);
    if opened {
        ui.behind = view;
    } else {
        ui.overlay = view;
    }
}

/// The action a key runs, as the panel runs it: during a build only the safe ones (S cancels it, q quits).
fn action_key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let busy = controller.building.is_some();
    let found = actions::find(ui, controller, name);
    if busy && found.as_ref().is_some_and(|action| action.run == Run::StopAll) {
        controller.cancel_start(); // like the PowerShell version: cancels the build and stops this start's apps
        return;
    }
    if busy && found.as_ref().is_some_and(|action| action.run == Run::Quit) {
        ui.exit = Some(Exit::Quit);
        return;
    }
    if found.is_some() {
        *ui.key_counts.entry(name.to_string()).or_default() += 1;
    }
    let Some(action) = found else {
        if name.chars().count() == 1 {
            ui.shake_at = Some(ui.now);
        }
        return;
    };
    if busy && !action.safe {
        controller.add_log(format!("Building - press S to cancel it first, then: {}", action.label), Hue::Yellow);
        return;
    }
    ui.motion.flash(Spot::Hint(name.to_string()), ui.now);
    super::repeat::note(ui, controller, &action.run);
    run(ui, controller, &action.run);
}

/// Where an action shows it was done: the title of the app it's about, or every title, or the setting it flips.
fn flash_for(ui: &mut Ui, action: &Run) {
    let spot = match action {
        Run::Toggle | Run::StartFocused | Run::StopFocused | Run::RestartFocused | Run::BuildFocused => {
            Spot::Title(ui.focus)
        }
        Run::StartAll | Run::StopAll | Run::RestartAll | Run::BuildAll => Spot::Titles,
        Run::Setting { toggle, .. } => Spot::Setting(*toggle),
        _ => return,
    };
    ui.motion.flash(spot, ui.now);
}

fn page(ui: &Ui) -> isize {
    ui.height.saturating_sub(16).max(2) as isize
}

/// Moving around: h l Tab ← → change the column, 1-9 jump to one; j k, Ctrl+u d b f, PgUp PgDn, gg G, Home End
/// scroll; n N step through search matches; Esc clears the search.
fn navigation(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    let page = page(ui);
    match name {
        "l" | "Tab" | "RightArrow" => move_focus(ui, controller, 1),
        "h" | "Shift+Tab" | "LeftArrow" => move_focus(ui, controller, -1),
        "k" | "UpArrow" => scroll(ui, controller, 1),
        "j" | "DownArrow" => scroll(ui, controller, -1),
        "Ctrl+U" => scroll(ui, controller, page / 2),
        "Ctrl+D" => scroll(ui, controller, -(page / 2)),
        "Ctrl+B" | "PageUp" => scroll(ui, controller, page),
        "Ctrl+F" | "PageDown" => scroll(ui, controller, -page),
        "Home" | "<" => scroll(ui, controller, isize::MAX / 2),
        "G" | "End" | ">" => {
            if let Some(state) = controller.states.get_mut(ui.focus) {
                state.scroll = 0;
            }
        }
        "n" | "N" if super::diff::steps(ui, controller) => super::diff::step(ui, controller, name == "n"),
        "Enter" if super::diff::focused_on(ui, controller) => super::diff::toggle_fixed(ui, controller),
        "Enter" if super::parsed::focused(ui, controller) => super::parsed::fold_selected(ui, controller),
        "n" => find_match(ui, controller, true),
        "N" => find_match(ui, controller, false),
        "Escape" => ui.search = None,
        digit if digit.len() == 1 && ('1'..='9').contains(&digit.chars().next().unwrap_or('0')) => {
            let index = digit.parse::<usize>().unwrap_or(1) - 1;
            ui.count_prefix = Some((index as u32 + 1, ui.now)); // a count, should . come next
            if super::diff::chip(ui, controller, index).is_some() {
                super::diff::open_news(ui, controller, index); // as its chip says
            } else if index < controller.apps.len() {
                ui.focus = index;
            }
        }
        _ => return false,
    }
    true
}

fn move_focus(ui: &mut Ui, controller: &Controller, step: isize) {
    let count = controller.apps.len().max(1) as isize;
    ui.focus = ((ui.focus as isize + step).rem_euclid(count)) as usize;
}

fn scroll(ui: &Ui, controller: &mut Controller, lines: isize) {
    scroll_column(controller, ui.focus, lines, ui.search.as_ref());
}

/// Scrolls a column `lines` back (negative: towards the newest), through the lines it shows.
pub fn scroll_column(controller: &mut Controller, index: usize, lines: isize, search: Option<&Search>) {
    let Some(shown) = controller.states.get(index).map(|state| columns::shown_lines(state, search).len()) else {
        return;
    };
    if let Some(state) = controller.states.get_mut(index) {
        state.scroll = state.scroll.saturating_add_signed(lines).min(shown.saturating_sub(1));
    }
}

// ---------------------------------------------------------------- search (/ then n older, N newer)

/// Typing a search: the query; Tab filters the column to the matches, Alt+r makes it a regex, Alt+c minds case.
fn search_key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) {
    let Some(search) = ui.search.as_mut() else { return };
    let alt = key.modifiers == KeyModifiers::ALT;
    match name {
        "Escape" => ui.search = None,
        "Backspace" => {
            search.query.pop();
            search.refresh();
        }
        "Tab" => search.filter = !search.filter,
        "r" | "R" if alt => {
            search.regex = !search.regex;
            search.refresh();
        }
        "c" | "C" if alt => {
            search.case = !search.case;
            search.refresh();
        }
        "Enter" => {
            search.typing = false;
            if search.query.is_empty() {
                ui.search = None;
            } else {
                find_match(ui, controller, true);
            }
        }
        _ => {
            if let Some(c) = typed(key) {
                search.query.push(c);
                search.refresh();
            }
        }
    }
}

/// Steps to the next match above (older) or below (newer) the current one (the first time, from the bottom of
/// what the column shows), wrapping around at the ends, and scrolls it into the middle of the column. Only the lines
/// the column shows count (its level filter, a search that filters).
fn find_match(ui: &mut Ui, controller: &mut Controller, older: bool) {
    let focus_key = controller.apps.get(ui.focus).map(|app| app.key.clone()).unwrap_or_default();
    let (body_rows, cells) = (ui.body_rows, ui.focus_cells);
    let Some(search) = ui.search.as_mut().filter(|search| !search.query.is_empty()) else {
        controller.add_log("Press / to search the focused column first.", Hue::DarkGray);
        return;
    };
    if search.key != focus_key {
        search.key = focus_key;
        search.index = None;
    }
    let Some(state) = controller.states.get(ui.focus) else { return };
    let shown = columns::shown_lines(state, Some(search));
    let hits: Vec<usize> = shown
        .iter()
        .enumerate()
        .filter(|(_, item)| !item.context && item.matches(state, search))
        .map(|(at, _)| at)
        .collect();
    let (Some(&first), Some(&last)) = (hits.first(), hits.last()) else {
        search.note = "no match".into();
        search.total = 0;
        return;
    };
    let current = search.index.and_then(|index| shown.iter().position(|item| item.holds(state, index)));
    let start = current.map_or(if older { shown.len() as isize - state.scroll as isize } else { -1 }, |at| at as isize);
    let next = if older {
        hits.iter().rev().find(|&&at| (at as isize) < start)
    } else {
        hits.iter().find(|&&at| at as isize > start)
    };
    search.note.clear();
    let found = match next {
        Some(&at) => at,
        None => {
            search.note = "wrapped".into();
            if older { last } else { first }
        }
    };
    search.index = Some(shown[found].position);
    search.total = hits.len();
    search.position = hits.iter().filter(|&&at| at >= found).count(); // 1 = newest
    let scroll = columns::middle(&shown, found, cells, body_rows);
    let line = shown[found].position;
    if let Some(state) = controller.states.get_mut(ui.focus) {
        state.scroll = scroll;
    }
    ui.motion.flash(Spot::Match { app: ui.focus, line }, ui.now);
}

// ---------------------------------------------------------------- overlays

/// Scrolls a box of lines (the drawing keeps `top` in range). False: not a key that scrolls.
pub(super) fn scroll_box(top: &mut usize, name: &str) -> bool {
    match name {
        "j" | "DownArrow" => *top += 1,
        "k" | "UpArrow" => *top = top.saturating_sub(1),
        "Ctrl+D" | "PageDown" => *top += 10,
        "Ctrl+U" | "PageUp" => *top = top.saturating_sub(10),
        "g" | "Home" | "<" => *top = 0,
        "G" | "End" | ">" => *top = usize::MAX / 2,
        _ => return false,
    }
    true
}

fn overlay_key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) {
    let palette_len = match &ui.overlay {
        Some(Overlay::Palette { query, .. }) => actions::palette(ui, controller, query).len(),
        _ => 0,
    };
    if super::screens::switch_key(ui, controller, name) {
        return;
    }
    match &mut ui.overlay {
        Some(Overlay::Checklist(_)) => {} // press() has it
        Some(Overlay::Help) => super::key_reference::key(ui, name, key),
        Some(Overlay::Themes { .. }) => super::theme_picker::key(ui, controller, name, key),
        Some(Overlay::About { .. }) => super::about::key(ui, controller, name),
        Some(Overlay::Divergence { .. }) => super::divergence::key(ui, name),
        Some(Overlay::Changelog { top, .. }) => match name {
            "Escape" | "q" | "c" => ui.overlay = None,
            _ => _ = scroll_box(top, name),
        },
        Some(Overlay::Marks { .. }) => super::marks::key(ui, controller, name, key),
        Some(Overlay::Sheet { .. }) => super::sheet::key(ui, controller, name, key),
        Some(Overlay::Launch { .. }) => super::launch::key(ui, controller, name),
        Some(Overlay::LogLevels { .. }) => super::log_levels::key(ui, controller, name),
        Some(Overlay::HiddenLines(_)) => super::hidden_lines::key(ui, controller, name),
        Some(Overlay::Diagnostics(_)) => super::diagnostics::key(ui, controller, name),
        Some(Overlay::Repeats { .. }) => super::repeat::history_key(ui, controller, name),
        Some(Overlay::ShareQr { .. }) => super::share::key(ui, controller, name),
        Some(Overlay::Crashes { .. }) => super::crashes::key(ui, controller, name),
        Some(Overlay::Agents { .. }) => super::agent_chips::key(ui, name),
        Some(Overlay::BranchChanges { .. }) => super::branch_changes::key(ui, controller, name),
        Some(Overlay::Worktrees { .. }) => super::worktrees::key(ui, controller, name, key),
        Some(Overlay::Jobs(_)) => super::jobs::key(ui, controller, name),
        Some(Overlay::Lint(_)) => {
            if !super::lint::key(ui, controller, name) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Timeline(_)) => {
            if !super::timeline::key(ui, controller, name, key) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Durations { .. }) => {
            if !super::durations::key(ui, controller, name) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Faults(_)) => {
            super::faults::key(ui, controller, name, key);
        }
        Some(Overlay::Problems(_)) => {
            if !super::problems::key(ui, controller, name) {
                from_view(ui, controller, name);
            }
        }
        // The views' own keys first; the rest do what they do on the columns (, settings, ? keys, L git, ...).
        Some(Overlay::Tests { .. }) => {
            if !super::suites::typing_key(ui, name, key) && !super::suites::key(ui, controller, name) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Places { .. }) => super::editor::key(ui, controller, name),
        Some(Overlay::AllSettings(_)) => super::settings_keys::key(ui, controller, name, key),
        Some(Overlay::Copy { index }) => {
            use super::copy::PICKS;
            let pick = match name {
                "Escape" | "q" => {
                    ui.overlay = None;
                    None
                }
                "j" | "DownArrow" => {
                    *index = wrapped(*index, 1, PICKS.len());
                    None
                }
                "k" | "UpArrow" => {
                    *index = wrapped(*index, -1, PICKS.len());
                    None
                }
                "<" | "Home" => {
                    *index = 0;
                    None
                }
                ">" | "End" => {
                    *index = PICKS.len() - 1;
                    None
                }
                "Enter" | "Space" => PICKS.get(*index).map(|(pick, ..)| *pick),
                other => PICKS.iter().find(|(_, key, _)| *key == other).map(|(pick, ..)| *pick),
            };
            if let Some(pick) = pick {
                ui.overlay = None;
                super::copy::copy(ui, controller, pick);
            }
        }
        Some(Overlay::Install { index }) => match name {
            "Escape" | "q" | "i" => ui.overlay = None,
            "j" | "DownArrow" => *index = wrapped(*index, 1, 2),
            "k" | "UpArrow" => *index = wrapped(*index, -1, 2),
            ">" => *index = 1,
            "<" => *index = 0,
            "c" | "n" | "Enter" | "Space" => {
                let clean = name == "c" || (name != "n" && *index == 0);
                ui.overlay = None;
                run(ui, controller, if clean { &Run::NpmCi } else { &Run::NpmInstall });
            }
            _ => {}
        },
        Some(Overlay::Requests(_)) => {
            if !super::requests::key(ui, controller, name, key) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Events(_)) => {
            if !super::events::key(ui, controller, name, key) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Migrations { .. }) => {
            if !super::migrations::key(ui, controller, name) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Audit { .. }) => {
            if !super::audit::key(ui, controller, name, key) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Ports { .. }) => {
            if !super::ports::key(ui, controller, name) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Stack { .. }) => {
            if !super::stack::key(ui, controller, name) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Code(_)) => {
            if !super::code::key(ui, controller, name, key) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Health { .. }) => {
            if !super::health::key(ui, controller, name) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Compare(_)) => {
            if !super::compare::key(ui, controller, name) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::CompareAll(_)) => {
            if !super::compare_all::key(ui, controller, name) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Burst(_)) => {
            if !super::burst::key(ui, controller, name) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::CompareSuites(_)) => {
            if !super::compare_suites::key(ui, controller, name) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Flame(_)) => {
            if !super::flame::key(ui, controller, name, key) {
                from_view(ui, controller, name);
            }
        }
        Some(Overlay::Confirm(_)) => super::migrations::confirm_key(ui, controller, name),
        Some(Overlay::Pull(_)) => super::pull_view::card_key(ui, controller, name, key),
        Some(Overlay::Palette { query, index }) => match name {
            "Escape" => ui.overlay = None,
            _ if list_step(name, key).is_some() => {
                *index = wrapped(*index, list_step(name, key).unwrap_or_default(), palette_len);
            }
            "Backspace" => {
                query.pop();
                *index = 0;
            }
            "Enter" => {
                let (query, index) = (query.clone(), *index);
                let found = actions::palette(ui, controller, &query);
                if let Some(action) = found.get(index).cloned() {
                    let remembered = if action.key.is_empty() { &action.id } else { &action.key };
                    super::palette::remember(ui, controller, remembered);
                    ui.motion.close_palette(&query, index, ui.now);
                    run_from_overlay(ui, controller, &action, false);
                } else {
                    ui.overlay = None;
                }
            }
            _ => {
                if let Some(c) = typed(key) {
                    query.push(c);
                    *index = 0;
                }
            }
        },
        Some(Overlay::Menu { .. } | Overlay::Settings { .. }) => {
            let settings = matches!(ui.overlay, Some(Overlay::Settings { .. }));
            let items = menu_items(ui, controller);
            let close = if settings {
                ui.keymap.first(&id_of(&Run::Settings), ",")
            } else {
                ui.keymap.first(&id_of(&Run::Menu), "x")
            };
            let stop_all = ui.keymap.first(&id_of(&Run::StopAll), "S");
            let Some(Overlay::Menu { index } | Overlay::Settings { index }) = &mut ui.overlay else { return };
            *index = (*index).min(items.len().saturating_sub(1));
            match name {
                "Escape" | "q" => ui.overlay = None,
                _ if close.as_deref() == Some(name) => ui.overlay = None,
                _ if stop_all.as_deref() == Some(name) && controller.building.is_some() => controller.cancel_start(),
                "j" | "DownArrow" | "Ctrl+N" => *index = wrapped(*index, 1, items.len()),
                "<" | "Home" => *index = 0,
                ">" | "End" => *index = items.len().saturating_sub(1),
                "k" | "UpArrow" | "Ctrl+P" => *index = wrapped(*index, -1, items.len()),
                "Enter" | "Space" => {
                    if let Some(item) = items.get(*index).cloned() {
                        run_from_overlay(ui, controller, &item, settings);
                    }
                }
                _ => {
                    // The item a key runs gets the highlight too, as if chosen with j k (a setting stays in view).
                    if let Some(at) = items.iter().position(|item| item.key == name) {
                        *index = at;
                        run_from_overlay(ui, controller, &items[at], settings);
                    }
                }
            }
        }
        None => {}
    }
}

/// In a list you type into (the palette, the theme picker), the keys that move instead of typing: ↑ ↓, Ctrl+P / Ctrl+N,
/// and vim's j / k with Alt - or Ctrl, where the terminal sends Ctrl+J as itself and not as Enter.
pub fn list_step(name: &str, key: &KeyEvent) -> Option<isize> {
    let alt = key.modifiers == KeyModifiers::ALT;
    match name {
        "UpArrow" | "Ctrl+P" | "Ctrl+K" => Some(-1),
        "DownArrow" | "Ctrl+N" | "Ctrl+J" => Some(1),
        "k" if alt => Some(-1),
        "j" if alt => Some(1),
        _ => None,
    }
}

/// Moves `by` through a list of `len` items: one step down from the last goes to the first, one step up from the first
/// to the last; a bigger jump (a page, Home, End) stops at the end.
pub fn wrapped(at: usize, by: isize, len: usize) -> usize {
    let last = len.saturating_sub(1);
    match by {
        1 if at >= last => 0,
        -1 if at == 0 => last,
        _ => at.saturating_add_signed(by).min(last),
    }
}

fn run_from_overlay(ui: &mut Ui, controller: &mut Controller, action: &Action, keep_open: bool) {
    if !keep_open {
        ui.overlay = None;
    }
    if controller.building.is_some() && !action.safe {
        controller.add_log(format!("Building - press S to cancel it first, then: {}", action.label), Hue::Yellow);
        return;
    }
    if !keep_open {
        controller.add_log(format!("▸ {}", action.label), Hue::DarkGray);
    }
    super::repeat::note(ui, controller, &action.run);
    let over_database = ui.picker.is_some();
    run(ui, controller, &action.run);
    // Run from the database screen, a command that opens a view leaves it for that view.
    if over_database && ui.overlay.as_ref().is_some_and(|open| !matches!(open, Overlay::Pull(_) | Overlay::Confirm(_)))
    {
        ui.picker = None;
    }
}

// ---------------------------------------------------------------- actions

const SOURCE_CHECK: &str = "Checking for source changes…";

/// Does what an action does. One that fingerprints the source first (a start that builds) waits for a frame that
/// says so; the loop then calls `run_deferred`.
pub fn run(ui: &mut Ui, controller: &mut Controller, action: &Run) {
    if *action == Run::StartAll && ui.deferred.is_none() && super::low_memory::start_all(ui, controller) {
        return;
    }
    run_unasked(ui, controller, action);
}

/// Runs `action` without asking first whether there's memory for the stack: a yes to that.
pub fn run_unasked(ui: &mut Ui, controller: &mut Controller, action: &Run) {
    flash_for(ui, action);
    if ui.deferred.is_none() && checks_sources(ui, controller, action) {
        ui.busy = Some(SOURCE_CHECK);
        ui.deferred = Some(action.clone());
        return;
    }
    perform(ui, controller, action);
}

/// Runs the action that waited for the "Checking for source changes…" frame.
pub fn run_deferred(ui: &mut Ui, controller: &mut Controller) {
    ui.busy = None;
    if let Some(action) = ui.deferred.take() {
        perform(ui, controller, &action);
    }
}

/// Whether `action` builds an app, so lazyrunner fingerprints the source (git status) first.
fn checks_sources(ui: &Ui, controller: &Controller, action: &Run) -> bool {
    if controller.building.is_some() {
        return false;
    }
    let focused = controller.apps.get(ui.focus).map(|app| app.key.as_str());
    let all = || controller.apps.iter().any(|app| controller.builds(&app.key));
    match action {
        Run::Toggle => focused.is_some_and(|key| !controller.is_running(key) && controller.builds(key)),
        Run::StartFocused | Run::RestartFocused | Run::BuildFocused => {
            focused.is_some_and(|key| controller.builds(key))
        }
        Run::StartAll | Run::RestartAll | Run::BuildAll => all(),
        _ => false,
    }
}

/// Whether `action` needs a focused app (there is none in a project without apps).
fn needs_app(action: &Run) -> bool {
    matches!(
        action,
        Run::Toggle
            | Run::StartFocused
            | Run::StopFocused
            | Run::RestartFocused
            | Run::BuildFocused
            | Run::NpmCi
            | Run::NpmInstall
            | Run::OpenFocused
            | Run::OpenLog
            | Run::OpenInEditor
            | Run::Copy
            | Run::Search
            | Run::Widen
            | Run::Narrow
    )
}

fn perform(ui: &mut Ui, controller: &mut Controller, action: &Run) {
    let key = controller.apps.get(ui.focus).map(|app| app.key.clone()).unwrap_or_default();
    if key.is_empty() && needs_app(action) {
        return;
    }
    match action {
        Run::Toggle => execute(controller, Command::ToggleApp(key)),
        Run::StartFocused => execute(controller, Command::Start(key)),
        Run::StopFocused => execute(controller, Command::Stop(key)),
        Run::RestartFocused => execute(controller, Command::Restart(key)),
        Run::BuildFocused => execute(controller, Command::Build(key)),
        Run::StartAll => execute(controller, Command::StartAll),
        Run::StopAll => execute(controller, Command::StopAll),
        Run::RestartAll => execute(controller, Command::RestartAll),
        Run::BuildAll => execute(controller, Command::BuildAll),
        Run::KillPortUser => execute(controller, Command::KillPortUser),
        Run::Adopt => execute(controller, Command::Adopt),
        Run::Quit => ui.exit = Some(Exit::Quit),
        Run::Database => open_picker(ui, controller),
        Run::NpmCi => execute(controller, Command::NpmCi(key)),
        Run::NpmInstall => execute(controller, Command::NpmInstall(key)),
        Run::Install => ui.overlay = Some(Overlay::Install { index: 0 }),
        Run::OpenFocused => open_focused(ui, controller, &key),
        Run::OpenAll => open_all(ui, controller),
        Run::OpenSeq => super::seq_web::open(ui, controller),
        Run::OpenLog => open_log(ui, controller),
        Run::OpenInEditor => super::editor::column(ui, controller),
        Run::Copy => ui.overlay = Some(Overlay::Copy { index: 0 }),
        Run::Durations => super::durations::open(ui, controller),
        Run::Problems => super::seen::open(ui, controller, super::jumps::View::Problems),
        Run::Repeat => super::repeat::repeat(ui, controller),
        Run::RepeatHistory => super::repeat::open_history(ui, controller),
        Run::Tests => super::seen::open(ui, controller, super::jumps::View::Tests),
        Run::Requests => super::seen::open(ui, controller, super::jumps::View::Requests),
        Run::Events => super::events::open(ui, controller),
        Run::Migrations => super::seen::open(ui, controller, super::jumps::View::Migrations),
        Run::Audit => super::seen::open(ui, controller, super::jumps::View::Audit),
        Run::Ports => super::ports::open(ui, controller, None),
        Run::Stack => super::stack::reopen(ui, controller),
        Run::Code => super::code::open(ui, controller, None),
        Run::GitTool => ui.git_tool_wanted = true,
        Run::Menu => ui.overlay = Some(Overlay::Menu { index: 0 }),
        Run::Search => {
            // / again on the same column brings its last search back, switches and all.
            let last = ui.search.take().filter(|search| search.key == key);
            ui.search = Some(match last {
                Some(search) => Search { typing: true, index: None, ..search },
                None => Search { typing: true, key, ..Search::default() },
            });
        }
        Run::Zoom => ui.zoom = !ui.zoom,
        Run::JumpBack => super::jumps::travel(ui, controller, true),
        Run::JumpForward => super::jumps::travel(ui, controller, false),
        Run::Follow => super::follow::toggle(ui, controller),
        Run::Diagnostics => super::diagnostics::open(ui, controller),
        Run::Snapshot => super::snapshot::take(ui, controller),
        Run::Mark => super::marks::toggle(ui, controller),
        Run::PrevMark => super::marks::jump(ui, controller, true),
        Run::NextMark => super::marks::jump(ui, controller, false),
        Run::Marks => super::marks::open(ui, controller),
        Run::Sheet => super::sheet::open(ui, controller),
        Run::Launch => super::launch::open(ui, controller),
        Run::LogLevels => super::log_levels::open(ui, controller),
        Run::HiddenLines => super::hidden_lines::open(ui, controller),
        Run::BranchChanges => super::branch_changes::open(ui),
        Run::Worktrees => super::worktrees::open(ui, controller),
        Run::Jobs => super::jobs::open(ui, controller),
        Run::Lint => super::lint::open(ui, controller),
        database @ (Run::WorktreeDatabaseCopy | Run::WorktreeDatabaseShared) => {
            super::worktree_db::run(controller, database)
        }
        Run::Share(anonymous) => {
            if let Some(key) = controller.apps.get(ui.focus).map(|app| app.key.clone()) {
                controller.share(&key, *anonymous);
            }
        }
        Run::ShareQr => super::share::open(ui, controller),
        Run::Crashes => super::crashes::open(ui, controller),
        Run::Timeline => super::timeline::open(ui),
        Run::Diff => super::diff::toggle(ui, controller),
        Run::Profile if controller.profiling.is_some() => controller.stop_profile(),
        Run::Profile => {
            let key = controller.apps.get(ui.focus).map(|app| app.key.clone()).unwrap_or_default();
            super::flame::start(ui, controller, &key);
        }
        Run::BuildMap => {
            let focused = controller.apps.get(ui.focus).map(|app| app.key.clone());
            match controller.build_run_key(focused.as_deref()) {
                Some(key) => {
                    if !matches!(ui.overlay, Some(Overlay::Code(_))) {
                        ui.overlay = None;
                    }
                    super::code::open_build(ui, controller, key);
                }
                None => controller.add_log(super::code::NO_BUILD, Hue::DarkGray),
            }
        }
        Run::ParsedView => super::parsed::switch(ui, controller),
        Run::LevelFilter => {
            let Some(state) = controller.states.get(ui.focus) else { return };
            let (key, filter) = (state.key.clone(), state.filter.next());
            controller.set_level_filter(&key, filter);
            let name = controller.apps.get(ui.focus).map_or(key, |app| app.name.clone());
            controller.add_log(format!("{name}: {} (f: {})", filter.label(), filter.next().label()), Hue::Cyan);
        }
        Run::Widen => resize(controller, &key, 5.0),
        Run::Narrow => resize(controller, &key, -5.0),
        Run::EqualWidths => {
            controller.set_setting("columnWidths", json!({}));
            controller.add_log("Column widths reset to equal (saved)", Hue::Cyan);
        }
        Run::Layout => switch_layout(controller),
        Run::Reload => super::reload::start(ui, controller),
        Run::Clear => {
            for state in &mut controller.states {
                state.output.clear();
                state.scroll = 0;
            }
            controller.log.clear();
            ui.search = None;
        }
        Run::Theme => super::theme_picker::open(ui, controller),
        Run::Settings => ui.overlay = Some(Overlay::Settings { index: 0 }),
        Run::AllSettings => {
            let from_menu = matches!(ui.overlay, Some(Overlay::Settings { .. }));
            super::settings_view::open(ui, controller, super::settings_view::Tab::Machine, from_menu);
        }
        Run::KeyEditor => {
            let from_menu = matches!(ui.overlay, Some(Overlay::Settings { .. }));
            super::settings_view::open(ui, controller, super::settings_view::Tab::Machine, from_menu);
            super::key_editor::open(ui);
        }
        Run::Help => super::key_reference::open(ui),
        Run::Palette => {
            ui.recent_commands = super::palette::recent(controller);
            ui.overlay = Some(Overlay::Palette { query: String::new(), index: 0 });
        }
        Run::Setting { toggle, label } => {
            let on = !controller.setting(*toggle);
            execute(controller, Command::SetToggle { toggle: *toggle, on });
            controller.add_log(format!("{label}: {} (saved)", if on { "on" } else { "off" }), Hue::Cyan);
        }
        Run::Checklist => {
            ui.overlay = None;
            ui.overlay = Some(Overlay::Checklist(Box::new(Checklist::start(controller, true, &[], false))));
        }
        Run::Changelog => {
            const CHANGELOG_SEEN: &str = "changelogSeen";
            let lines = changelog::format(&changelog::entries(changelog::CHANGELOG, None, None));
            if lines.is_empty() {
                controller.add_log("No changelog in this lazyrunner.", Hue::DarkGray);
            } else {
                let seen = controller.config[CHANGELOG_SEEN].as_str().map(str::to_string);
                controller.set_setting(CHANGELOG_SEEN, serde_json::json!(changelog::VERSION));
                ui.overlay = Some(Overlay::Changelog { lines, top: 0, seen });
            }
        }
        Run::About => super::about::open(ui, controller),
        Run::Magi => super::magi::toggle(ui, controller),
        Run::Divergence => super::divergence::open(ui, controller),
        Run::Dive => super::dive::toggle(ui, controller),
        Run::OpenProfile => {
            let profile = controller.project.path.clone();
            super::links::open_file(ui, controller, &profile, None, None);
        }
        Run::Task(key) => controller.run_task(key),
        Run::ReloadProfile => {
            let start = controller.states.iter().any(|state| state.is_running());
            reopen(ui, controller, controller.root.clone(), start, "reloading the project profile");
        }
    }
}

/// A key's command (it names the focused app, which exists; anything refused goes to the log anyway).
fn execute(controller: &mut Controller, command: Command) {
    if let Err(why) = controller.execute(command, Origin::Panel) {
        controller.add_log(format!("✗ {why}"), Hue::Red);
    }
}

/// Asks to open lazyrunner again on `root` (another project, or this one's profile reloaded).
pub fn reopen(ui: &mut Ui, controller: &mut Controller, root: std::path::PathBuf, start: bool, reason: &str) {
    controller.add_log(format!("Reopening lazyrunner for {} ({reason})…", root.display()), Hue::Cyan);
    ui.exit = Some(Exit::Reopen { root, start });
}

/// The widths of every column (33 when not set), with the focused one changed by `delta` (5..90), saved.
fn resize(controller: &mut Controller, key: &str, delta: f64) {
    let current = controller.config["columnWidths"].clone();
    let mut widths = Map::new();
    for app in &controller.apps {
        let width = current.get(&app.key).and_then(Value::as_f64).unwrap_or(DEFAULT_WIDTH);
        let width = if app.key == key { (width + delta).clamp(5.0, 90.0) } else { width };
        widths.insert(app.key.clone(), json!(width));
    }
    controller.set_setting("columnWidths", Value::Object(widths));
}

/// `|`: auto (stacked when narrow) → columns → stacked → auto, saved.
fn switch_layout(controller: &mut Controller) {
    let now = columns::layout(&controller.config);
    let at = columns::LAYOUTS.iter().position(|layout| *layout == now).unwrap_or(0);
    let next = columns::LAYOUTS[(at + 1) % columns::LAYOUTS.len()];
    controller.set_setting("layout", json!(next));
    let what = match next {
        "columns" => "columns side by side".to_string(),
        "stacked" => "stacked top to bottom".to_string(),
        _ => format!("auto - stacked when narrower than {} cells", columns::STACK_BELOW),
    };
    controller.add_log(format!("Layout: {what} (saved)"), Hue::Cyan);
}

// ---------------------------------------------------------------- opening things

fn open(ui: &Ui, controller: &mut Controller, target: &str) -> bool {
    let opened = (ui.opener)(target);
    if !opened {
        controller.add_log(format!("✗ Couldn't open {target}"), Hue::Red);
    }
    opened
}

/// An app's address: its own port, or for a watch build the port of the app that serves it.
fn app_url(controller: &Controller, key: &str) -> String {
    let port = controller.port(key).or_else(|| {
        controller.mode(key).and_then(|mode| mode.served_by.as_deref()).and_then(|server| controller.port(server))
    });
    port.map_or_else(|| format!("http://{}:", controller.slot().host()), |port| controller.browser_url(port))
}

fn open_app_page(ui: &Ui, controller: &mut Controller, key: &str) {
    let Some(app) = controller.app(key).cloned() else { return };
    if controller.mode(key).is_none() {
        let reason = lazyrunner_core::apptypes::no_mode_reason(&controller.root, &app, &controller.apps);
        controller.add_log(format!("{} doesn't run on this branch ({reason}).", app.name), Hue::Gray);
        return;
    }
    let url = app_url(controller, key);
    if open(ui, controller, &url) {
        controller.add_log(format!("Opened {} ({url}).", app.name), Hue::Gray);
    }
}

fn open_focused(ui: &Ui, controller: &mut Controller, key: &str) {
    let Some(app) = controller.app(key).cloned() else { return };
    match &app.kind {
        AppKind::Command(_) if services::is_installed(&app) => super::seq_web::open(ui, controller),
        AppKind::Npm { .. } | AppKind::Command(_) => open_app_page(ui, controller, key),
        AppKind::Dotnet { swagger, .. } => {
            let url = format!("{}{}", app_url(controller, key), swagger.clone().unwrap_or_default());
            if open(ui, controller, &url) {
                controller.add_log(format!("Opened {url}"), Hue::Gray);
            }
        }
    }
}

fn open_all(ui: &Ui, controller: &mut Controller) {
    for app in controller.apps.clone() {
        if let AppKind::Dotnet { swagger: Some(swagger), .. } = &app.kind {
            let url = format!("{}{swagger}", app_url(controller, &app.key));
            open(ui, controller, &url);
        }
    }
    controller.add_log("Opened Swagger for the APIs.", Hue::Gray);
    for app in controller.apps.clone().iter().filter(|app| app.traits().variants) {
        open_app_page(ui, controller, &app.key);
    }
}

fn open_log(ui: &Ui, controller: &mut Controller) {
    let Some(state) = controller.states.get_mut(ui.focus) else { return };
    state.flush_log();
    let own = state.log_path.clone();
    let failed = controller.last_failed_log.clone().filter(|path| controller.last_build_failed && path.exists());
    let Some(path) = failed.or(own).filter(|path| path.exists()) else {
        controller.add_log("No log yet.", Hue::Gray);
        return;
    };
    if open(ui, controller, &path.display().to_string()) {
        controller.add_log(format!("Opened {}", path.display()), Hue::Gray);
    }
}

// ---------------------------------------------------------------- the database picker

fn open_picker(ui: &mut Ui, controller: &mut Controller) {
    let path = secrets::secrets_path(&controller.root, &controller.apps);
    let groups = path
        .as_ref()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| secrets::groups(&text))
        .unwrap_or_default();
    let Some(path) = path.filter(|_| !groups.is_empty()) else {
        let place = secrets::secrets_path(&controller.root, &controller.apps)
            .map_or("secrets.json".into(), |path| path.display().to_string());
        controller.add_log(format!("No SQL connection strings found in {place}"), Hue::Yellow);
        return;
    };
    let mut picker =
        Picker { path, groups, group: 0, index: 0, top: 0, filter: String::new(), filtering: false, new_name: None };
    picker.index = picker.active_index();
    let entries: Vec<secrets::Entry> = picker.groups.iter().flat_map(|(_, entries)| entries.iter().cloned()).collect();
    ui.db_reach = Some(super::database::check(&entries));
    ui.db_motion = super::database::Motion::opened(ui.now);
    ui.picker = Some(picker);
    super::save_points::opened(ui, controller);
    super::database_files::opened(ui, controller);
}

/// `Tab` while a new database's name is typed: the next of the server's databases missing from secrets.json - after
/// the one typed, else the first that has what's typed in its name.
fn next_spare<'a>(spare: &'a [String], typed: &str) -> Option<&'a String> {
    match spare.iter().position(|name| name.eq_ignore_ascii_case(typed)) {
        Some(at) => spare.get((at + 1) % spare.len()),
        None => {
            let typed = typed.to_lowercase();
            spare.iter().find(|name| name.to_lowercase().contains(&typed)).or_else(|| spare.first())
        }
    }
}

fn picker_key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) {
    picker_keys(ui, controller, name, key);
    super::save_points::follow_highlight(ui, controller);
}

fn picker_keys(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) {
    let typing = ui.picker.as_ref().is_some_and(|picker| picker.filtering || picker.new_name.is_some());
    if super::screens::switch_key(ui, controller, name) {
        return;
    }
    if !typing && super::sources::key(ui, controller, name, typed(key)) {
        return;
    }
    if !typing && !super::database_files::typing(ui) && super::pull_view::key(ui, controller, name) {
        return;
    }
    if !typing && super::database_files::key(ui, controller, name, typed(key)) {
        return;
    }
    if !typing && super::save_points::key(ui, controller, name, typed(key)) {
        return;
    }
    let Some(picker) = ui.picker.as_mut() else { return };
    let server = picker.entries().get(picker.index).map(|entry| entry.server.clone());
    if let Some(new_name) = picker.new_name.as_mut() {
        match name {
            "Escape" => picker.new_name = None,
            "Tab" => {
                let spare = server.map(|server| controller.not_listed(&server)).unwrap_or_default();
                if let Some(next) = next_spare(&spare, new_name) {
                    *new_name = next.to_string();
                }
            }
            "Backspace" => {
                new_name.pop();
            }
            "Enter" => {
                let name = new_name.trim().to_string();
                picker.new_name = None;
                let Some(source) = picker.entries().get(picker.index).cloned().filter(|_| !name.is_empty()) else {
                    return;
                };
                match secrets::add(&picker.path, &source, &name) {
                    Ok(()) => {
                        controller.add_log(
                            format!(
                                "Added {name} @ {} to secrets.json (inactive) - Enter switches to it",
                                source.server
                            ),
                            Hue::Cyan,
                        );
                        let text = std::fs::read_to_string(&picker.path).unwrap_or_default();
                        picker.groups = secrets::groups(&text);
                        picker.filter.clear();
                        picker.index =
                            picker.entries().iter().position(|entry| entry.line == source.line + 1).unwrap_or(0);
                    }
                    Err(error) => controller.add_log(format!("✗ {error}"), Hue::Red),
                }
            }
            _ => {
                if let Some(c) = typed(key) {
                    new_name.push(c);
                }
            }
        }
        return;
    }
    if picker.filtering {
        match name {
            "Escape" => {
                picker.filter.clear();
                picker.filtering = false;
                picker.index = picker.active_index();
            }
            "Enter" => picker.filtering = false,
            "Backspace" => {
                picker.filter.pop();
                picker.index = 0;
            }
            _ => {
                if let Some(c) = typed(key) {
                    picker.filter.push(c);
                    picker.index = 0;
                    picker.top = 0;
                }
            }
        }
        return;
    }
    let count = picker.entries().len();
    match name {
        "n" | "+" | "Insert" => picker.new_name = Some(String::new()),
        "a" => super::db_sync::open(ui, controller),
        "y" => {
            if let Some(entry) = picker.entries().get(picker.index).cloned() {
                let path = picker.path.clone();
                super::copy::copy_row(ui.clipboard, controller, &path, &entry);
            }
        }
        "/" => picker.filtering = true,
        "Escape" | "q" | "d" => {
            if picker.filter.is_empty() {
                ui.picker = None;
            } else {
                picker.filter.clear();
                picker.index = 0;
            }
        }
        "k" | "UpArrow" => picker.index = wrapped(picker.index, -1, count),
        "j" | "DownArrow" => picker.index = wrapped(picker.index, 1, count),
        "Ctrl+U" | "PageUp" => picker.index = picker.index.saturating_sub(PICKER_PAGE),
        "Ctrl+D" | "PageDown" => picker.index = (picker.index + PICKER_PAGE).min(count.saturating_sub(1)),
        "Home" | "<" => picker.index = 0,
        "G" | "End" | ">" => picker.index = count.saturating_sub(1),
        "h" | "l" | "LeftArrow" | "RightArrow" => {
            let groups = picker.groups.len().max(1);
            let step = if matches!(name, "l" | "RightArrow") { 1 } else { groups - 1 };
            picker.group = (picker.group + step) % groups;
            picker.filter.clear();
            picker.index = picker.active_index();
            picker.top = 0;
        }
        "Enter" => {
            if let Some(entry) = picker.entries().get(picker.index).cloned() {
                select_database(ui, controller, &entry);
            }
        }
        // The git tool, the key reference and the commands, as on every other screen.
        "L" | "?" | ":" | "Ctrl+P" => action_key(ui, controller, name),
        _ => {}
    }
}

fn select_database(ui: &mut Ui, controller: &mut Controller, entry: &secrets::Entry) {
    let Some(picker) = ui.picker.take() else { return };
    let text = std::fs::read_to_string(&picker.path).unwrap_or_default();
    let active_of_key =
        secrets::connections(&text).iter().filter(|other| other.key == entry.key && other.active).count();
    if entry.active && active_of_key == 1 {
        controller.add_log(format!("Already using {}.", entry.label), Hue::Gray);
        return;
    }
    controller.switch_database(entry);
}

#[cfg(test)]
mod tests {
    use super::wrapped;

    #[test]
    fn one_step_wraps_around_a_list_and_a_bigger_jump_stops_at_its_end() {
        assert_eq!(wrapped(0, -1, 5), 4, "up from the first: the last");
        assert_eq!(wrapped(4, 1, 5), 0, "down from the last: the first");
        assert_eq!(wrapped(2, 1, 5), 3);
        assert_eq!(wrapped(3, 10, 5), 4, "a page stops at the end");
        assert_eq!(wrapped(1, -10, 5), 0);
        assert_eq!(wrapped(9, -1, 5), 4, "past the end, as after the list got shorter");
        assert_eq!(wrapped(0, 1, 0), 0, "an empty list");
    }
}
