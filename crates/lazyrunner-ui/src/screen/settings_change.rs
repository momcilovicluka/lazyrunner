//! What the settings editor's keys change (#115): a value set where it comes from - a machine setting saved at once,
//! a profile field added to the pending changes - reset to its default, undone, moved between the team and only me,
//! a list's items added, removed and reordered, the profile's changes saved, and a jump to a field. Each change sets
//! off its motion: a switch's knob, `●` popping in or fading, a field that won't take a value shaking.

use std::sync::LazyLock;

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::controller::settings::Scope;
use lazyrunner_core::settings::fields::{Field, Kind, Needs};
use lazyrunner_core::settings::place::{self, From};
use lazyrunner_core::settings::{Path, Step, checks, get, path_text, picks, set};
use regex::Regex;
use serde_json::{Map, Value, json};

use super::Ui;
use super::settings_rows::{self, Role, Row, Sources};
use super::settings_view::{self, Edit, Picker, Tab, Undo, View, view, view_mut};

/// The pick that names the themes (`x-pick`).
const THEMES: &str = "themes";
const THEME: &str = "theme";
/// A new item's name field, and what it's called until it's named.
const NAME_FIELDS: [&str; 3] = ["key", "name", "on"];
const NEW: &str = "new";
/// A database source's fields a pasted connection string fills.
const SERVER: &str = "server";
const DATABASE: &str = "database";
const USER: &str = "user";
const AUTH: &str = "auth";
/// Where the profile's database sources are, and a project's own settings.
const SOURCES: &str = "databaseSources";

/// The rows shown, as the keys see them.
pub fn shown(ui: &Ui, controller: &Controller) -> Vec<Row> {
    let sources = Sources::of(ui, controller);
    view(ui).map(|view| settings_rows::rows(view, &sources)).unwrap_or_default()
}

/// The row the bar is on.
pub fn selected(ui: &Ui, controller: &Controller) -> Option<Row> {
    let row = view(ui)?.row;
    shown(ui, controller).into_iter().nth(row)
}

/// Where a machine setting's change is saved: where its value is now, else every project's (this project's for one
/// only a project has, or one that overrides the profile).
pub(super) fn scope_of(controller: &Controller, top: &Field) -> Scope {
    let saved = controller.saved_settings();
    let places = place::Places { saved: &saved, project: &controller.project.id, profile: &Value::Null };
    match places.setting(top).from {
        From::Global => Scope::Global,
        From::Project => Scope::Project,
        _ if top.only_project || top.team.is_some() => Scope::Project,
        _ => Scope::Global,
    }
}

/// Sets the value of `row` (`None`: back to its default) where it comes from; what it needs is said.
pub fn put(ui: &mut Ui, controller: &mut Controller, row: &Row, value: Option<Value>) -> bool {
    let was = row.changed();
    let done = match row.tab {
        Tab::Machine => put_machine(ui, controller, row.top, &row.path, value),
        Tab::Project => put_profile(ui, controller, &row.path, value),
    };
    if !done {
        return false;
    }
    let now = ui.now;
    let after = shown(ui, controller).into_iter().find(|each| each.id == row.id);
    let is = after.as_ref().is_some_and(Row::changed);
    if let Some(view) = view_mut(ui) {
        view.needs = row.top.needs;
        match (was, is) {
            (false, true) => {
                view.motion.popped.insert(row.id.clone(), now);
            }
            (true, false) => {
                view.motion.faded.insert(row.id.clone(), now);
            }
            _ => {}
        }
        if row.kind == Kind::Switch {
            let on = after.and_then(|after| after.value).and_then(|value| value.as_bool()).unwrap_or_default();
            view.motion.flipped.insert(row.id.clone(), (now, on));
        }
    }
    settings_view::recheck(ui, controller);
    true
}

fn put_machine(ui: &mut Ui, controller: &mut Controller, top: &Field, path: &[Step], value: Option<Value>) -> bool {
    let scope = scope_of(controller, top);
    let shown = value.as_ref().map_or_else(|| "its default".to_string(), super::seg::text_of);
    let undo = match super::settings_move::write_machine(controller, top, path, value, scope) {
        Ok(Some(undo)) => undo,
        Ok(None) => return false,
        Err(why) => {
            controller.add_log(format!("✗ {why}"), Hue::Red);
            return false;
        }
    };
    if let Some(view) = view_mut(ui) {
        view.undo.push(undo);
    }
    took_effect(ui, controller, &top.key);
    let place = if scope == Scope::Project { "this project" } else { "every project" };
    controller.add_log(format!("{}: {shown} (saved for {place})", path_text(path)), Hue::Cyan);
    true
}

/// What a machine setting changes on the screen at once.
pub(super) fn took_effect(ui: &mut Ui, controller: &mut Controller, key: &str) {
    if key == THEME {
        let theme = controller.config[THEME].as_str().unwrap_or_default().to_string();
        ui.set_theme(&theme);
    }
    super::spinner::refresh(ui, controller);
}

fn put_profile(ui: &mut Ui, controller: &mut Controller, path: &[Step], value: Option<Value>) -> bool {
    let Some(draft) = ui.profile_draft.as_mut() else {
        controller.add_log("✗ The profile isn't open for editing", Hue::Red);
        return false;
    };
    if !draft.set(path, value) {
        return false;
    }
    if let Some(view) = view_mut(ui) {
        view.undo.push(Undo::Draft);
    }
    true
}

/// `Enter` or `Space`: a switch flips, a picker opens, text is typed, an object or list opens (or closes), an add
/// row adds.
pub fn act(ui: &mut Ui, controller: &mut Controller) {
    let Some(row) = selected(ui, controller) else { return };
    match (&row.role, &row.kind) {
        (Role::Add, _) => add(ui, controller, &row),
        (Role::Item(_), Kind::Object(_)) => toggle_open(ui, &row),
        (_, Kind::Switch) => {
            put(ui, controller, &row, Some(Value::Bool(!row.on())));
        }
        (_, Kind::Pick(choices)) => open_picker(ui, &row, choices.clone()),
        (_, kind) if kind.opens() => toggle_open(ui, &row),
        (_, Kind::Fixed(_)) => {}
        _ => start_edit(ui, controller, &row),
    }
}

fn toggle_open(ui: &mut Ui, row: &Row) {
    if let Some(view) = view_mut(ui)
        && !view.open.remove(&row.id)
    {
        view.open.insert(row.id.clone());
    }
}

fn open_picker(ui: &mut Ui, row: &Row, choices: Vec<String>) {
    let at =
        row.value.as_ref().and_then(Value::as_str).and_then(|value| choices.iter().position(|choice| choice == value));
    let now = ui.now;
    if let Some(view) = view_mut(ui) {
        view.picker = Some(Picker { path: row.path.clone(), choices, index: at.unwrap_or(0), opened: now });
    }
}

/// `Enter` in a picker: its choice, the picker folding back with it lit.
pub fn pick(ui: &mut Ui, controller: &mut Controller) {
    let Some(picker) = view_mut(ui).and_then(|view| view.picker.take()) else { return };
    let Some(row) = shown(ui, controller).into_iter().find(|row| row.path == picker.path) else { return };
    let Some(choice) = picker.choices.get(picker.index).cloned() else { return };
    put(ui, controller, &row, Some(Value::String(choice)));
    let now = ui.now;
    if let Some(view) = view_mut(ui) {
        view.motion.picked = Some((row.id, now));
    }
}

/// `◂ ▸` (`←` `→`, `-` `+`): a number by one within its range, a pick to the one before or after, a switch flipped.
pub fn step(ui: &mut Ui, controller: &mut Controller, by: i64) -> bool {
    let Some(row) = selected(ui, controller) else { return false };
    let value = match &row.kind {
        Kind::Number { least, most, whole, .. } => {
            let now = row.value.as_ref().and_then(Value::as_f64);
            let start = now.or(*least).or(row.default.as_ref().and_then(Value::as_f64)).unwrap_or_default();
            let next = if now.is_none() { start } else { start + by as f64 };
            let next = next.clamp(least.unwrap_or(f64::MIN), most.unwrap_or(f64::MAX));
            if *whole { json!(next as i64) } else { json!(next) }
        }
        Kind::Pick(choices) if !choices.is_empty() => {
            let at =
                row.value.as_ref().and_then(Value::as_str).and_then(|value| choices.iter().position(|c| c == value));
            let next = at.map_or(0, |at| (at as i64 + by).rem_euclid(choices.len() as i64) as usize);
            json!(choices[next])
        }
        Kind::Switch => json!(!row.on()),
        _ => return false,
    };
    put(ui, controller, &row, Some(value));
    true
}

/// Starts typing into a text, number or JSON field, with the repo's picks for it.
pub fn start_edit(ui: &mut Ui, controller: &Controller, row: &Row) {
    let text = match &row.value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(value) => value.to_string(),
    };
    let picks = picks_for(ui, controller, row);
    if let Some(view) = view_mut(ui) {
        view.edit = Some(Edit { tab: row.tab, path: row.path.clone(), text, picks, pick: None, problem: None });
    }
    refresh_edit(ui, controller);
}

fn picks_for(ui: &Ui, controller: &Controller, row: &Row) -> Vec<String> {
    if row.field.and_then(|field| field.pick.as_deref()) == Some(THEMES) {
        return ui.themes.iter().map(|theme| theme.id.clone()).collect();
    }
    let profile = ui.profile_draft.as_ref().map(|draft| draft.value.clone()).unwrap_or_default();
    let at = match row.tab {
        Tab::Project => Some(row.path.clone()),
        Tab::Machine => place::team_of(Tab::Machine.fields(), &row.path, &profile),
    };
    at.map_or_else(Vec::new, |at| picks::for_field(&controller.root, &profile, &at, &row.kind))
}

/// The edit's problem and its picks narrowed to what's typed.
pub fn refresh_edit(ui: &mut Ui, controller: &Controller) {
    let Some(row) = view(ui)
        .and_then(|view| view.edit.as_ref())
        .and_then(|edit| shown(ui, controller).into_iter().find(|row| row.path == edit.path && row.tab == edit.tab))
    else {
        return;
    };
    let Some(edit) = view_mut(ui).and_then(|view| view.edit.as_mut()) else { return };
    edit.problem = checks::typed(&row.kind, &edit.text).err();
    if let Some(pick) = edit.pick.filter(|pick| *pick >= edit.picks.len()) {
        edit.pick = Some(pick.saturating_sub(1));
    }
}

/// The picks that hold what's typed.
pub fn matching(edit: &Edit) -> Vec<String> {
    let typed = edit.text.to_lowercase();
    edit.picks.iter().filter(|pick| pick.to_lowercase().contains(&typed)).cloned().collect()
}

/// `Tab` while typing: a path completed as far as it goes, else the pick lit taken.
pub fn complete(ui: &mut Ui, controller: &Controller) {
    let Some(row) = view(ui)
        .and_then(|view| view.edit.as_ref())
        .and_then(|edit| shown(ui, controller).into_iter().find(|row| row.path == edit.path))
    else {
        return;
    };
    let Some(edit) = view_mut(ui).and_then(|view| view.edit.as_mut()) else { return };
    let matched = matching(edit);
    if let Some(pick) = edit.pick.and_then(|at| matched.get(at)).or(matched.first().filter(|_| matched.len() == 1)) {
        edit.text = pick.clone();
    } else if matches!(row.kind, Kind::Text { path: true, .. }) {
        let (found, common) = picks::complete(&controller.root, &edit.text);
        edit.text = common;
        edit.picks = found;
        edit.pick = None;
    }
    refresh_edit(ui, controller);
}

/// `Enter` while typing: the value taken when its type allows it, else the field shakes and says why. A pasted
/// value with a password is split: the password to the credential store, the rest to the field.
pub fn commit(ui: &mut Ui, controller: &mut Controller) {
    let Some(edit) = view(ui).and_then(|view| view.edit.clone()) else { return };
    let Some(row) = shown(ui, controller).into_iter().find(|row| row.path == edit.path) else {
        if let Some(view) = view_mut(ui) {
            view.edit = None;
        }
        return;
    };
    let matched = matching(&edit);
    let text = edit.pick.and_then(|at| matched.get(at).cloned()).unwrap_or(edit.text.clone());
    let text = match picks::split_secret(&text) {
        Some(split) => keep_password(ui, controller, &row, &split).unwrap_or(split.rest),
        None => text,
    };
    match checks::typed(&row.kind, &text) {
        Ok(value) => {
            let now = ui.now;
            if let Some(view) = view_mut(ui) {
                view.edit = None;
                if let Some((id, why, _)) = view.motion.folding.take() {
                    view.motion.folded = Some((id, why, now));
                }
            }
            let empty_optional = text.trim().is_empty() && row.field.is_some_and(|field| !field.required);
            put(ui, controller, &row, if empty_optional { None } else { Some(value) });
        }
        Err(why) => refuse(ui, &row.id, why),
    }
}

/// The field shakes once, its message unfolding under it.
pub fn refuse(ui: &mut Ui, id: &str, why: String) {
    let now = ui.now;
    if let Some(view) = view_mut(ui) {
        view.motion.shaken = Some((id.to_string(), now));
        view.motion.folding = Some((id.to_string(), why.clone(), now));
        if let Some(edit) = view.edit.as_mut() {
            edit.problem = Some(why);
        }
    }
}

/// A password split off a pasted value: a database source's goes to its server and login's place in the store, its
/// other parts to its fields (what the field typed into takes is returned); anything else's under the field.
fn keep_password(ui: &mut Ui, controller: &mut Controller, row: &Row, split: &picks::Split) -> Option<String> {
    let source_at = row.path.iter().position(|step| *step == Step::Key(SOURCES.into()));
    let item: Option<Path> = source_at.and_then(|at| row.path.get(..at + 2)).map(<[Step]>::to_vec);
    let source = item.as_ref().and_then(|item| {
        let profile = ui.profile_draft.as_ref()?.value.clone();
        let mut source = get(&profile, item).cloned()?;
        let pasted = &split.pasted;
        for (key, value) in [(SERVER, &pasted.server), (DATABASE, &pasted.database), (USER, &pasted.user)] {
            if let Some(value) = value {
                source[key] = json!(value);
            }
        }
        if let Some(auth) = pasted.auth {
            source[AUTH] = json!(auth.name());
        }
        Some(source)
    });
    if let (Some(item), Some(source)) = (&item, &source)
        && let Some(draft) = ui.profile_draft.as_mut()
    {
        draft.set(item, Some(source.clone()));
    }
    match controller.keep_pasted_password(source.as_ref(), &path_text(&row.path), &split.password) {
        Ok(store) => {
            controller.add_log(format!("The pasted password went to {store}; the rest to the fields"), Hue::Gray)
        }
        Err(why) => {
            controller.add_log(format!("✗ The pasted password wasn't kept ({why}) - nor written anywhere"), Hue::Red)
        }
    }
    match row.path.last() {
        Some(Step::Key(key)) => {
            source.as_ref().and_then(|source| source.get(key)).and_then(Value::as_str).map(String::from)
        }
        _ => None,
    }
}

/// `r`: the default back - a machine setting taken out where it's set, a profile field taken out (one it must have
/// put back as the file has it).
pub fn reset(ui: &mut Ui, controller: &mut Controller) {
    let Some(row) = selected(ui, controller) else { return };
    if !matches!(row.role, Role::Field) {
        return;
    }
    let value = match row.tab {
        Tab::Project if row.field.is_some_and(|field| field.required) => {
            ui.profile_draft.as_ref().and_then(|draft| get(&draft.base, &row.path).cloned())
        }
        _ => None,
    };
    if !put(ui, controller, &row, value) {
        controller.add_log(format!("{} is at its default already", row.label), Hue::DarkGray);
    }
}

/// `a`: a new item or name in the list or map the bar is in (or on).
pub fn add(ui: &mut Ui, controller: &mut Controller, row: &Row) {
    let list_path: Path = match &row.role {
        Role::Add | Role::Item(_) | Role::Entry(_) => row.path[..row.path.len() - 1].to_vec(),
        Role::Field if row.kind.opens() => row.path.clone(),
        Role::Field => return,
    };
    let sources = Sources::of(ui, controller);
    let current = settings_rows::value_at(&sources, row.tab, &list_path);
    let parent = shown(ui, controller).into_iter().find(|each| each.path == list_path && each.tab == row.tab);
    let Some(parent) = parent else { return };
    let new = match (&parent.inner, current.clone()) {
        (settings_rows::Inner::Shapes(shapes), list) => {
            let mut item = Map::new();
            if let Some(shape) = shapes.first() {
                if let Some((key, values)) = &shape.tag {
                    item.insert(key.clone(), json!(values.first()));
                }
                for field in shape.fields.iter().filter(|field| field.required && !matches!(field.kind, Kind::Fixed(_)))
                {
                    let blank = if NAME_FIELDS.contains(&field.key.as_str()) {
                        json!(NEW)
                    } else {
                        field.default.clone().unwrap_or(json!(""))
                    };
                    item.insert(field.key.clone(), blank);
                }
            }
            let mut items = list.and_then(|list| list.as_array().cloned()).unwrap_or_default();
            items.push(Value::Object(item));
            Value::Array(items)
        }
        (settings_rows::Inner::Words(_), list) => {
            let mut items = list.and_then(|list| list.as_array().cloned()).unwrap_or_default();
            items.push(json!(""));
            Value::Array(items)
        }
        (settings_rows::Inner::Of(of), map) => {
            let mut map = map.and_then(|map| map.as_object().cloned()).unwrap_or_default();
            let mut name = NEW.to_string();
            let mut n = 1;
            while map.contains_key(&name) {
                n += 1;
                name = format!("{NEW}{n}");
            }
            let blank = match of {
                Kind::Object(_) => json!({}),
                Kind::Number { .. } => json!(0),
                Kind::Switch => json!(false),
                _ => json!(""),
            };
            map.insert(name, blank);
            Value::Object(map)
        }
        _ => return,
    };
    let mut target = parent.clone();
    target.role = Role::Field;
    let added = match &parent.inner {
        settings_rows::Inner::Shapes(_) => new.as_array().map(|items| items.len().saturating_sub(1)),
        _ => None,
    };
    put_at(ui, controller, &target, &list_path, Some(new));
    if let Some(view) = view_mut(ui) {
        view.open.insert(parent.id.clone());
        if let Some(index) = added {
            let mut item = list_path.clone();
            item.push(Step::Index(index));
            view.open.insert(View::id(row.tab, &item));
        }
    }
    let rows = shown(ui, controller);
    let last = rows.iter().rposition(|each| {
        each.path.starts_with(&list_path) && each.path.len() == list_path.len() + 1 && each.role != Role::Add
    });
    if let (Some(last), Some(view)) = (last, view_mut(ui)) {
        view.row = last;
    }
}

/// Sets the value at `path` of a row's tab (a list or map as a whole).
fn put_at(ui: &mut Ui, controller: &mut Controller, row: &Row, path: &[Step], value: Option<Value>) {
    let mut at = row.clone();
    at.path = path.to_vec();
    put(ui, controller, &at, value);
}

/// `Del`: the item or name the bar is on taken out.
pub fn remove(ui: &mut Ui, controller: &mut Controller) {
    let Some(row) = selected(ui, controller) else { return };
    if !matches!(row.role, Role::Item(_) | Role::Entry(_)) {
        return;
    }
    let list_path = row.path[..row.path.len() - 1].to_vec();
    let sources = Sources::of(ui, controller);
    let Some(mut whole) = settings_rows::value_at(&sources, row.tab, &list_path) else { return };
    set(&mut whole, &row.path[row.path.len() - 1..], None);
    put_at(ui, controller, &row, &list_path, Some(whole));
    controller.add_log(format!("{} taken out", row.label), Hue::Cyan);
}

/// `Alt+j` / `Alt+k`: the item the bar is on moved down or up its list.
pub fn reorder(ui: &mut Ui, controller: &mut Controller, by: isize) {
    let Some(row) = selected(ui, controller) else { return };
    let Role::Item(index) = row.role else { return };
    let list_path = row.path[..row.path.len() - 1].to_vec();
    let sources = Sources::of(ui, controller);
    let Some(Value::Array(mut items)) = settings_rows::value_at(&sources, row.tab, &list_path) else { return };
    let Some(to) = index.checked_add_signed(by).filter(|to| *to < items.len()) else { return };
    items.swap(index, to);
    put_at(ui, controller, &row, &list_path, Some(Value::Array(items)));
    let mut moved = list_path.clone();
    moved.push(Step::Index(to));
    let at = shown(ui, controller).iter().position(|each| each.path == moved);
    if let (Some(at), Some(view)) = (at, view_mut(ui)) {
        view.row = at;
    }
}

/// `Ctrl+S`: the profile's changes written - only the changed keys - unless one has an error; the bar's count rolls
/// down and wipes away, the log says where they went. A new profile asks first where it goes.
pub fn save(ui: &mut Ui, controller: &mut Controller) {
    if super::settings_init::proposing(ui) {
        if let Some(view) = view_mut(ui) {
            view.asking = Some(settings_view::Asking::SaveNew);
        }
        return;
    }
    let Some(draft) = ui.profile_draft.as_ref() else { return };
    let count = draft.count();
    if count == 0 {
        controller.add_log("No changes to the profile to save", Hue::DarkGray);
        return;
    }
    let errors = view(ui).map_or(0, |view| view.problems.iter().filter(|problem| problem.error).count());
    if errors > 0 {
        let first = view(ui).and_then(|view| view.problems.iter().find(|problem| problem.error).cloned());
        controller.add_log(
            format!("✗ Not saved: {errors} error{} to fix first", if errors == 1 { "" } else { "s" }),
            Hue::Red,
        );
        if let Some(first) = first {
            jump(ui, controller, Tab::Project, &first.path);
            let id = View::id(Tab::Project, &first.path);
            refuse(ui, &id, first.message);
        }
        return;
    }
    let (written, file) = match draft.written() {
        Ok(written) => (written, draft.file_name()),
        Err(why) => return controller.add_log(format!("✗ {why}"), Hue::Red),
    };
    if let Err(why) = controller.write_profile(&written, &draft.text) {
        controller.add_log(format!("✗ Not saved: {why}"), Hue::Red);
        return;
    }
    if let Some(draft) = ui.profile_draft.as_mut() {
        draft.saved(written);
    }
    let now = ui.now;
    if let Some(view) = view_mut(ui) {
        view.motion.saved = Some((now, count));
        view.needs = Needs::Reload;
        view.diff = false;
        view.undo.retain(|undo| !matches!(undo, Undo::Draft));
    }
    controller.add_log(format!("✓ saved to {file} - p reloads the profile to use it"), Hue::Green);
}

/// `Esc` and a yes: the profile's changes dropped.
pub fn drop_changes(ui: &mut Ui, controller: &mut Controller) {
    let count = ui.profile_draft.as_ref().map_or(0, lazyrunner_core::settings::draft::Draft::count);
    ui.profile_draft = None;
    if count > 0 {
        controller.add_log(
            format!("Dropped {count} change{} to the profile", if count == 1 { "" } else { "s" }),
            Hue::Yellow,
        );
    }
}

/// Goes to the field at `path` on `tab`: its section, its parents open, the bar on its row, which pulses once.
pub fn jump(ui: &mut Ui, controller: &mut Controller, tab: Tab, path: &Path) {
    let top = match path.first() {
        Some(Step::Key(key)) => key.clone(),
        _ => return,
    };
    let Some(field) = Field::find(tab.fields(), &top) else { return };
    let section = tab.sections().iter().position(|section| *section == field.section).unwrap_or(0);
    let now = ui.now;
    let Some(view) = view_mut(ui) else { return };
    view.tab = tab;
    view.set_section(section, now);
    view.in_tree = false;
    for end in 1..path.len() {
        view.open.insert(View::id(tab, &path[..end]));
    }
    let rows = shown(ui, controller);
    let at = (0..=path.len()).rev().find_map(|len| rows.iter().position(|row| row.path == path[..len]));
    if let Some(view) = view_mut(ui) {
        view.row = at.unwrap_or(0);
        let id = rows.get(view.row).map(|row| row.id.clone()).unwrap_or_default();
        view.motion.jumped = Some((id, now));
    }
}

/// `y`: the row's key and value copied.
pub fn copy(ui: &mut Ui, controller: &mut Controller) {
    let Some(row) = selected(ui, controller) else { return };
    let value = row.value.as_ref().map_or_else(String::new, super::seg::text_of);
    let text = format!("{}: {value}", path_text(&row.path));
    match (ui.clipboard)(&text) {
        Ok(()) => controller.add_log(format!("Copied {text}"), Hue::Green),
        Err(why) => controller.add_log(format!("✗ Couldn't copy ({why})"), Hue::Red),
    }
}

/// The field a setting's key names, on whichever tab has it.
pub fn find(key: &str) -> Option<(Tab, Path)> {
    let path = lazyrunner_core::settings::parse_path(key);
    let Some(Step::Key(top)) = path.first() else { return None };
    // A path through a list's item is the profile's (`apps[0].project`); a setting's has names (`apps.orders.enabled`).
    let tabs = match path.iter().any(|step| matches!(step, Step::Index(_))) {
        true => [Tab::Project, Tab::Machine],
        false => [Tab::Machine, Tab::Project],
    };
    tabs.into_iter().find(|tab| Field::find(tab.fields(), top).is_some()).map(|tab| (tab, path))
}

/// A field named in a message (`keepPulled`, `apps[0] (orders).project`): where it is in the text. Only names a
/// person wouldn't write as a word - a key with a capital inside it, or a path into the profile's apps.
pub fn mention(text: &str) -> Option<(usize, usize)> {
    static NAMED: LazyLock<Regex> = LazyLock::new(|| {
        let keys: Vec<String> = [Tab::Machine, Tab::Project]
            .iter()
            .flat_map(|tab| tab.fields().iter())
            .map(|field| field.key.clone())
            .filter(|key| key.chars().any(char::is_uppercase))
            .map(|key| regex::escape(&key))
            .collect();
        Regex::new(&format!(r"\bapps\[\d+\](?: \(\w+\))?(?:\.\w+)+|\b(?:{})\b", keys.join("|")))
            .expect("a valid pattern")
    });
    NAMED.find(text).map(|found| (found.start(), found.end()))
}

/// Whether the profile has changes waiting.
pub fn pending(ui: &Ui) -> usize {
    ui.profile_draft.as_ref().map_or(0, lazyrunner_core::settings::draft::Draft::count)
}

/// What a row's top setting is called in the bar of what it needs.
pub fn needs_said(needs: Needs) -> Option<&'static str> {
    match needs {
        Needs::Nothing => None,
        Needs::Restart => Some("restart lazyrunner to use it · R"),
        Needs::App => Some("restart the apps to use it · R"),
        Needs::Reload => Some("reload the profile to use it · p"),
    }
}
