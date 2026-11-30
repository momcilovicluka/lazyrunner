//! `m` and `u` in the settings editor (#115): a value moved between the team (the profile) and only me (this
//! machine) - or between every project and this one - wherever the schema pairs two places for it (`x-team`: a
//! setting that overrides a profile field, an app's own `enabled`, `launchProfile` or `restart` over its profile's),
//! and every change taken back one step at a time, a move's two sides in one step.

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::controller::settings::Scope;
use lazyrunner_core::settings::fields::{Field, PROJECTS, field_at};
use lazyrunner_core::settings::place::{self, From, mine_of, team_of};
use lazyrunner_core::settings::{Path, Step, get, keys, path_text, set};
use serde_json::{Value, json};

use super::Ui;
use super::settings_change::{selected, took_effect};
use super::settings_rows::{Role, Sources};
use super::settings_view::{self, Tab, Undo, view_mut};

/// Writes a machine setting at `path` (from its key) where `scope` says - `None` takes it out there - and returns
/// what undoes it; nothing when it was that already.
pub fn write_machine(
    controller: &mut Controller,
    top: &Field,
    path: &[Step],
    value: Option<Value>,
    scope: Scope,
) -> Result<Option<Undo>, String> {
    let saved = controller.saved_settings();
    let before = match scope {
        Scope::Global => saved.get(&top.key).cloned(),
        Scope::Project => get(&saved, &keys(&[PROJECTS, &controller.project.id, &top.key])).cloned(),
    };
    let new = if path.len() <= 1 {
        value
    } else {
        let mut whole = before.clone().unwrap_or_else(|| json!({}));
        set(&mut whole, &path[1..], value);
        Some(whole).filter(|whole| whole.as_object().is_none_or(|object| !object.is_empty()))
    };
    if before == new {
        return Ok(None);
    }
    controller.put_setting(&top.key, new, scope)?;
    Ok(Some(Undo::Machine { key: top.key.clone(), scope, before }))
}

fn scope(from: From) -> Scope {
    if from == From::Project { Scope::Project } else { Scope::Global }
}

/// `u`: the last change taken back, as many times as there were changes.
pub fn undo(ui: &mut Ui, controller: &mut Controller) {
    let Some(last) = view_mut(ui).and_then(|view| view.undo.pop()) else {
        controller.add_log("Nothing to undo", Hue::DarkGray);
        return;
    };
    let said = match &last {
        Undo::Machine { key, .. } => format!("Undone: {key}"),
        Undo::Draft => "Undone (the profile's change)".to_string(),
        Undo::Many(_) => "Undone: the move".to_string(),
    };
    take_back(ui, controller, last);
    controller.add_log(said, Hue::Cyan);
    settings_view::recheck(ui, controller);
}

fn take_back(ui: &mut Ui, controller: &mut Controller, undo: Undo) {
    match undo {
        Undo::Machine { key, scope, before } => {
            if let Err(why) = controller.put_setting(&key, before, scope) {
                controller.add_log(format!("✗ {why}"), Hue::Red);
            }
            took_effect(ui, controller, &key);
        }
        Undo::Draft => {
            if let Some(draft) = ui.profile_draft.as_mut() {
                draft.undo();
            }
        }
        Undo::Many(all) => {
            for each in all.into_iter().rev() {
                take_back(ui, controller, each);
            }
        }
    }
}

/// `m`: the value moved between the team (the profile) and only me (this machine), or between every project and
/// this one; the old place dims to what it is now. A field the profile must have stays there too (copied, not
/// moved).
pub fn move_value(ui: &mut Ui, controller: &mut Controller) {
    let Some(row) = selected(ui, controller).filter(|row| row.role == Role::Field) else { return };
    let sources = Sources::of(ui, controller);
    let settings = Tab::Machine.fields();
    let (mine, team): (Option<Path>, Option<Path>) = match row.tab {
        Tab::Machine => (Some(row.path.clone()), team_of(settings, &row.path, &sources.profile)),
        Tab::Project => (mine_of(settings, &row.path, &sources.profile), Some(row.path.clone())),
    };
    let Some(mine) = mine else {
        controller.add_log(format!("{} is the team's only: it can't be set for only you", row.label), Hue::DarkGray);
        return;
    };
    let Some(Step::Key(key)) = mine.first() else { return };
    let Some(top) = Field::find(settings, key) else { return };
    let places = sources.places();
    let placed = places.setting_at(settings, &mine, row.default.as_ref());
    let from = match row.tab {
        Tab::Project if team.as_ref().is_some_and(|team| get(&sources.profile, team).is_some()) => From::Profile,
        _ => placed.from,
    };
    let value = match from {
        From::Profile => team.as_ref().and_then(|team| get(&sources.profile, team)).cloned(),
        From::Project => places.own_at(&mine).cloned(),
        From::Global => places.global_at(&mine).cloned(),
        From::Default => None,
    };
    let (Some(to), Some(value)) = (place::move_to(from, team.is_some(), top.only_project), value) else {
        controller.add_log(format!("{} has nothing set to move", row.label), Hue::DarkGray);
        return;
    };
    let mut undos = Vec::new();
    let required = team
        .as_ref()
        .and_then(|team| field_at(Tab::Project.fields(), team, &sources.profile))
        .is_some_and(|field| field.required);
    let mut put = |undos: &mut Vec<Undo>, ui: &mut Ui, at: From, value: Option<Value>| match (at, &team) {
        (From::Profile, Some(team)) => {
            if let Some(draft) = ui.profile_draft.as_mut()
                && draft.set(team, value)
            {
                undos.push(Undo::Draft);
            }
        }
        _ => match write_machine(controller, top, &mine, value, scope(at)) {
            Ok(Some(undo)) => undos.push(undo),
            Ok(None) => {}
            Err(why) => controller.add_log(format!("✗ {why}"), Hue::Red),
        },
    };
    if !(from == From::Profile && required) {
        put(&mut undos, ui, from, None);
    }
    put(&mut undos, ui, to, Some(value));
    took_effect(ui, controller, &top.key);
    let now = ui.now;
    if let Some(view) = view_mut(ui) {
        view.motion.moved = Some((row.id.clone(), now, to.team()));
        view.undo.push(Undo::Many(undos));
    }
    let kept = if from == From::Profile && required { " (the profile keeps its own: it must have one)" } else { "" };
    let said = if to.team() { "the team (pending in the profile)" } else { to.name() };
    controller.add_log(format!("{} moved to {said}{kept}", path_text(&mine)), Hue::Cyan);
    settings_view::recheck(ui, controller);
}
