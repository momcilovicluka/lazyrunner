//! No profile yet (#115): lazyrunner opened in a repo without one shows the settings editor's Project tab with what
//! `lazyrunner profile init` found - the apps as a checklist (`Space` keeps or leaves one out), each with what it
//! would run and its fields editable before anything is written - then `Ctrl+S` saves it to the repo
//! (`.lazyrunner.json`, for the team) or to your own profiles folder (only you), and lazyrunner opens on it.

use lazyrunner_core::output::Hue;
use lazyrunner_core::profile::{REPO_PROFILE_FILE, Source};
use lazyrunner_core::run::Controller;
use lazyrunner_core::settings::Step;
use lazyrunner_core::settings::checks::Problem;
use lazyrunner_core::settings::draft::Draft;
use serde_json::{Value, json};

use super::Ui;
use super::settings_view::{Init, Tab, View};

const APPS: &str = "apps";
const DETECT: &str = "detect";
const ANY_FILE: &str = "anyFile";
const ID: &str = "id";
const JSON: &str = "json";

/// Fills the editor with what init finds in the repo: a draft of the new profile, every app found kept.
pub fn start(ui: &mut Ui, controller: &mut Controller, view: &mut View) {
    let (profile, notes) = lazyrunner_core::profiletools::init::scaffold(&controller.root);
    let found: Vec<Value> = profile.get(APPS).and_then(Value::as_array).cloned().unwrap_or_default();
    view.tab = Tab::Project;
    view.init = Some(Init { kept: vec![true; found.len()], found, notes });
    ui.profile_draft = Some(Draft::new_file(controller.root.join(REPO_PROFILE_FILE), Value::Object(profile)));
}

/// Whether the editor proposes a profile not written yet.
pub fn proposing(ui: &Ui) -> bool {
    super::settings_view::view(ui).is_some_and(|view| view.init.is_some())
}

/// The profile as it would be saved: init's apps left out where unticked.
pub fn kept(ui: &Ui, draft: &Draft) -> Value {
    let Some(init) = super::settings_view::view(ui).and_then(|view| view.init.as_ref()) else {
        return draft.value.clone();
    };
    let mut value = draft.value.clone();
    if let Some(apps) = value.get_mut(APPS).and_then(Value::as_array_mut) {
        let mut at = 0;
        apps.retain(|_| {
            let keep = init.kept.get(at).copied().unwrap_or(true);
            at += 1;
            keep
        });
    }
    value
}

/// A problem with the profile as it would be saved, on the app init found: the kept apps' places counted among
/// every app found, the ones left out too.
pub fn found_path(init: &Init, mut problem: Problem) -> Problem {
    if let [Step::Key(apps), Step::Index(index), ..] = problem.path.as_slice()
        && apps == APPS
    {
        let kept = init.kept.iter().enumerate().filter(|(_, kept)| **kept).map(|(at, _)| at).nth(*index);
        if let Some(found) = kept {
            problem.path[1] = Step::Index(found);
        }
    }
    problem
}

/// The text the profile is checked as.
pub fn checked_text(ui: &Ui, draft: &Draft) -> Option<String> {
    if proposing(ui) {
        return serde_json::to_string_pretty(&kept(ui, draft)).ok();
    }
    draft.written().ok()
}

/// `Space` on an app the init found: kept or left out.
pub fn toggle(ui: &mut Ui, controller: &Controller, index: usize) {
    if let Some(init) = super::settings_view::view_mut(ui).and_then(|view| view.init.as_mut())
        && let Some(kept) = init.kept.get_mut(index)
    {
        *kept = !*kept;
    }
    super::settings_view::recheck(ui, controller);
}

/// Saves the new profile for the team (the repo) or only you (your profiles folder), then opens lazyrunner on it.
pub fn save(ui: &mut Ui, controller: &mut Controller, team: bool) {
    let errors =
        super::settings_view::view(ui).map_or(0, |view| view.problems.iter().filter(|problem| problem.error).count());
    if errors > 0 {
        let plural = if errors == 1 { "" } else { "s" };
        controller
            .add_log(format!("✗ Not saved: {errors} error{plural} to fix first (their sections show them)"), Hue::Red);
        return;
    }
    let Some(draft) = ui.profile_draft.as_ref() else { return };
    let mut value = kept(ui, draft);
    let id = value.get(ID).and_then(Value::as_str).unwrap_or_default().to_string();
    let (path, source) = if team {
        (controller.root.join(REPO_PROFILE_FILE), Source::Repo)
    } else {
        if value.get(DETECT).is_none() {
            value[DETECT] = json!({ ANY_FILE: [marker(controller)] });
        }
        (controller.own_profiles().join(format!("{id}.{JSON}")), Source::User)
    };
    let text = match serde_json::to_string_pretty(&value) {
        Ok(text) => format!("{text}\n"),
        Err(why) => return controller.add_log(format!("✗ {why}"), Hue::Red),
    };
    if let Err(why) = controller.write_new_profile(&path, &text, source) {
        controller.add_log(format!("✗ Couldn't save the profile: {why}"), Hue::Red);
        return;
    }
    ui.profile_draft = None;
    controller.add_log(format!("✓ saved to {}", path.display()), Hue::Green);
    let root = controller.root.clone();
    super::keys::reopen(ui, controller, root, false, "its new profile");
}

/// A file only this repo has, for a profile of your own to recognise it by: its solution, else its first file.
fn marker(controller: &Controller) -> String {
    let files = std::fs::read_dir(&controller.root).into_iter().flatten().filter_map(Result::ok);
    let mut names: Vec<String> = files
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.iter().find(|name| name.to_lowercase().ends_with(".sln")).or(names.first()).cloned().unwrap_or_default()
}
