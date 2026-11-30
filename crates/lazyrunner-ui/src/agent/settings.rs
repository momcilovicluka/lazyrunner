//! The settings editor for an agent (#115): `set_setting` sets any setting by its key - typed and checked as the
//! editor checks it - at the top of the settings file (`"scope": "global"`, every project) or in this project's
//! section (`"project"`); a profile field (`"profile"`) never gets written by the agent: it lands among the profile's
//! pending changes, in the editor's bar, for the user to look at and save. `get_view` `settings` reads every field:
//! its value, where it comes from, what it overrides, its default.

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::controller::settings::Scope;
use lazyrunner_core::settings::draft::Draft;
use lazyrunner_core::settings::fields::{Field, Kind, field_at};
use lazyrunner_core::settings::place::Places;
use lazyrunner_core::settings::{Path, Step, checks, get, path_text, set as set_at};
use serde_json::{Value, json};

use super::{CLIENT_CHARS, Refusal, clean};
use crate::screen::Ui;
use crate::screen::settings_view::{self, Tab};

const GLOBAL: &str = "global";
const PROJECT: &str = "project";
const PROFILE: &str = "profile";
const LAZYRUNNER: &str = "lazyrunner";
const PROJECTS: &str = "projects";
const THEME: &str = "theme";

/// What the kind of a field is called for an agent.
fn kind_name(kind: &Kind) -> &'static str {
    match kind {
        Kind::Switch => "boolean",
        Kind::Pick(_) => "choice",
        Kind::Number { .. } => "number",
        Kind::Text { .. } => "text",
        Kind::Words { .. } => "list of text",
        Kind::Map(_) => "map",
        Kind::Object(_) => "object",
        Kind::Items(_) => "list of objects",
        Kind::Fixed(_) => "fixed",
        Kind::Json => "json",
    }
}

/// `set_setting`: a setting by its key (`frameRate`, `apps.orders.enabled`, `keepPulled`...), its value (`on` for
/// a switch, as before), where (`scope`). What it did, in words.
pub fn set(ui: &mut Ui, controller: &mut Controller, args: &Value) -> Result<String, Refusal> {
    let wanted = args["setting"].as_str().unwrap_or_default();
    let value = match (args.get("value"), args["on"].as_bool()) {
        (Some(value), _) if !value.is_null() => value.clone(),
        (_, Some(on)) => Value::Bool(on),
        _ => return Err(("bad_args", "\"value\": the setting's new value (\"on\" for a switch)".into())),
    };
    let scope = args["scope"].as_str().unwrap_or_default().to_lowercase();
    let path = lazyrunner_core::settings::parse_path(wanted);
    let Some(Step::Key(top)) = path.first().cloned() else {
        return Err(("bad_args", "\"setting\": a setting's key (get_view settings lists them)".into()));
    };
    if scope == PROFILE {
        let profile = profile_now(ui, controller);
        let path = lazyrunner_core::settings::place::team_of(Tab::Machine.fields(), &path, &profile).unwrap_or(path);
        let Some(Step::Key(team)) = path.first() else { return Err(unknown(wanted, Tab::Project)) };
        Field::find(Tab::Project.fields(), team).ok_or_else(|| unknown(wanted, Tab::Project))?;
        return set_profile(ui, controller, &path, value);
    }
    let field = Field::find(Tab::Machine.fields(), &top).ok_or_else(|| unknown(wanted, Tab::Machine))?;
    let scope = match scope.as_str() {
        GLOBAL if field.only_project => {
            return Err(("bad_args", format!("{top} is a project's own: \"scope\": \"project\"")));
        }
        GLOBAL => Scope::Global,
        PROJECT => Scope::Project,
        "" => where_now(controller, field),
        other => {
            return Err((
                "bad_args",
                format!("\"scope\" is global, project or profile, not '{}'", clean(other, CLIENT_CHARS)),
            ));
        }
    };
    let value = checked(Tab::Machine.fields(), &path, &Value::Null, value)?;
    let whole = if path.len() == 1 {
        value
    } else {
        let saved = controller.saved_settings();
        let places = Places { saved: &saved, project: &controller.project.id, profile: &Value::Null };
        let mut whole = places.setting(field).value.unwrap_or_else(|| json!({}));
        set_at(&mut whole, &path[1..], Some(value));
        whole
    };
    controller.put_setting(&top, Some(whole), scope).map_err(|why| ("refused", why))?;
    if top == THEME {
        let theme = controller.config[THEME].as_str().unwrap_or_default().to_string();
        ui.set_theme(&theme);
    }
    let shown = get(&controller.saved_settings(), &place_path(controller, scope, &path))
        .map_or_else(String::new, Value::to_string);
    let place = if scope == Scope::Project { "this project" } else { "every project" };
    Ok(format!("set {} to {shown} (saved for {place})", path_text(&path)))
}

fn unknown(wanted: &str, tab: Tab) -> Refusal {
    let keys: Vec<&str> = tab.fields().iter().map(|field| field.key.as_str()).collect();
    ("not_found", format!("no setting '{}' - there are: {}", clean(wanted, CLIENT_CHARS), keys.join(", ")))
}

/// Where a setting is saved when the call doesn't say: where it's set now, else every project's (this project's for
/// one only a project has).
fn where_now(controller: &Controller, field: &Field) -> Scope {
    let saved = controller.saved_settings();
    let places = Places { saved: &saved, project: &controller.project.id, profile: &Value::Null };
    match places.setting(field).from {
        lazyrunner_core::settings::place::From::Project => Scope::Project,
        _ if field.only_project => Scope::Project,
        _ => Scope::Global,
    }
}

fn place_path(controller: &Controller, scope: Scope, path: &[Step]) -> Path {
    let mut at = match scope {
        Scope::Global => Vec::new(),
        Scope::Project => lazyrunner_core::settings::keys(&[PROJECTS, &controller.project.id]),
    };
    at.extend(path.iter().cloned());
    at
}

/// The value checked against its field's type (a number or a choice given as text taken as typed).
fn checked(fields: &[Field], path: &[Step], whole: &Value, value: Value) -> Result<Value, Refusal> {
    let Some(field) = field_at(fields, path, whole) else {
        return Err(("not_found", format!("no field {}", path_text(path))));
    };
    let value = match (&field.kind, &value) {
        (Kind::Number { .. } | Kind::Switch, Value::String(text)) => {
            checks::typed(&field.kind, text).map_err(|why| ("bad_args", format!("{}: {why}", field.key)))?
        }
        _ => value,
    };
    match checks::problem(&field.kind, &value) {
        Some(why) => Err(("bad_args", format!("{}: {why}", field.key))),
        None => Ok(value),
    }
}

/// The profile as it stands: with its pending changes, else as written.
fn profile_now(ui: &Ui, controller: &Controller) -> Value {
    ui.profile_draft.as_ref().map_or_else(
        || lazyrunner_core::json::read(&controller.project.path).unwrap_or_default(),
        |draft| draft.value.clone(),
    )
}

/// A profile field set by an agent: a pending change in the editor's bar, never written by the agent.
fn set_profile(ui: &mut Ui, controller: &mut Controller, path: &[Step], value: Value) -> Result<String, Refusal> {
    let value = checked(Tab::Project.fields(), path, &profile_now(ui, controller), value)?;
    if ui.profile_draft.is_none() {
        let draft = Draft::read(controller.project.path.clone())
            .map_err(|why| ("refused", format!("the profile can't be read: {why}")))?;
        ui.profile_draft = Some(draft);
    }
    let Some(draft) = ui.profile_draft.as_mut() else { return Err(("refused", "no profile to change".into())) };
    draft.set(path, Some(value));
    let at = path_text(path);
    if !draft.by_agent.contains(&at) {
        draft.by_agent.push(at.clone());
    }
    let (count, file) = (draft.count(), draft.file_name());
    settings_view::recheck(ui, controller);
    controller.add_log(
        format!("An agent's change to {file} waits for you: {at} (, Tab shows it; Ctrl+S saves)"),
        Hue::Yellow,
    );
    Ok(format!("pending change to {file}: {at} - {count} waiting; the user saves them (never written by an agent)"))
}

/// Each app's own settings that pair with its profile's fields (`apps.<key>.launchProfile`), where one is set.
fn app_settings(places: &Places) -> Vec<Value> {
    let settings = Tab::Machine.fields();
    let mut found = Vec::new();
    for field in settings.iter().filter(|field| field.team_by.is_some()) {
        let (Some(team), Some(by)) = (&field.team, &field.team_by) else { continue };
        let Kind::Map(of) = &field.kind else { continue };
        let Kind::Object(children) = of.as_ref() else { continue };
        let names = places.profile.get(team).and_then(Value::as_array).into_iter().flatten();
        for name in names.filter_map(|item| item.get(by).and_then(Value::as_str)) {
            for child in children.iter().filter(|child| child.team.is_some()) {
                let path = lazyrunner_core::settings::keys(&[&field.key, name, &child.key]);
                let placed = places.setting_at(settings, &path, child.default.as_ref());
                if placed.from == lazyrunner_core::settings::place::From::Default {
                    continue;
                }
                let overrides: Vec<Value> =
                    placed.others.iter().map(|(from, value)| json!({ "from": from.name(), "value": value })).collect();
                found.push(json!({
                    "tab": LAZYRUNNER,
                    "key": path_text(&path),
                    "section": field.section,
                    "type": kind_name(&child.kind),
                    "value": placed.value,
                    "from": placed.from.name(),
                    "overrides": (!overrides.is_empty()).then_some(overrides),
                    "default": child.default,
                }));
            }
        }
    }
    found
}

/// `get_view` `settings`: every setting and profile field, its value, where it comes from, what it overrides and its
/// default; the profile's pending changes.
pub fn view(ui: &Ui, controller: &Controller) -> Value {
    let saved = controller.saved_settings();
    let profile_file = lazyrunner_core::json::read(&controller.project.path).unwrap_or_else(|| json!({}));
    let places = Places { saved: &saved, project: &controller.project.id, profile: &profile_file };
    let mut fields: Vec<Value> = Tab::Machine
        .fields()
        .iter()
        .map(|field| {
            let placed = places.setting(field);
            let overrides: Vec<Value> =
                placed.others.iter().map(|(from, value)| json!({ "from": from.name(), "value": value })).collect();
            json!({
                "tab": LAZYRUNNER,
                "key": field.key,
                "section": field.section,
                "type": kind_name(&field.kind),
                "value": placed.value,
                "from": placed.from.name(),
                "overrides": (!overrides.is_empty()).then_some(overrides),
                "default": field.default,
            })
        })
        .collect();
    fields.extend(app_settings(&places));
    let draft = ui.profile_draft.as_ref();
    fields.extend(Tab::Project.fields().iter().map(|field| {
        let path = vec![Step::Key(field.key.clone())];
        let written = profile_file.get(&field.key);
        let pending = draft.filter(|draft| draft.changed(&path)).map(|draft| get(&draft.value, &path).cloned());
        json!({
            "tab": PROFILE,
            "key": field.key,
            "section": field.section,
            "type": kind_name(&field.kind),
            "value": written,
            "pending": pending.flatten(),
            "default": field.default,
        })
    }));
    json!({
        "fields": fields,
        "pending": draft.map_or(0, Draft::count),
        "profile": controller.project.path.display().to_string(),
        "hint": "set_setting sets one: scope global (every project), project (this one), profile (a pending change the user saves)",
    })
}
