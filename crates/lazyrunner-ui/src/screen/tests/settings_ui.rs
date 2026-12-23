//! The settings editor (#115): the lazyrunner tab and the Project tab with an app open, a value its type refuses,
//! the profile's pending changes and their diff, the search, and no profile yet - plus what the keys change: machine
//! settings saved at once where they come from, profile changes kept until Ctrl+S and then written with the file's
//! shape, undo, reset, `m` between the team and only me, and the agent's `set_setting` and `get_view` settings.

use std::time::Duration;

use lazyrunner_core::run::credentials::Memory;
use serde_json::{Value, json};

use super::super::Overlay;
use super::super::settings_view::{self, Tab};
use super::{Screen, agent, screen};

/// The sample project with its profile in a copy of its own (the editor writes it) and the sample repo as its root
/// (the checks look at the checkout).
pub(super) fn settings_screen(label: &str, config: Value) -> Screen {
    let mut screen = screen(label, config);
    let repo = screen.temp.join("repo");
    let profile = repo.join("sample.json");
    std::fs::copy(lazyrunner_core::testing::sample_profile(), &profile).unwrap();
    screen.controller.project.path = profile;
    screen.controller.root = repo;
    screen
}

pub(super) fn editor(screen: &Screen) -> &settings_view::View {
    match screen.ui.overlay.as_ref() {
        Some(Overlay::AllSettings(view)) => view,
        _ => panic!("the settings editor is open"),
    }
}

pub(super) fn saved(screen: &Screen) -> Value {
    screen.controller.saved_settings()
}

fn profile_text(screen: &Screen) -> String {
    std::fs::read_to_string(&screen.controller.project.path).unwrap()
}

#[tokio::test]
async fn settings_lazyrunner_tab() {
    let mut screen = settings_screen("settings-machine", json!({ "frameRate": 144, "keepPulled": 2 }));
    screen.press(", Tab");
    assert_eq!(editor(&screen).tab, Tab::Machine, "All settings… grows out of the , menu");
    screen.press("j j l");
    let frame = screen.frame();
    for expected in
        ["SETTINGS", "lazyrunner", "Project", "Display", "Frame rate", "144", "(default: auto)", "every project"]
    {
        assert!(frame.contains(expected), "{expected}: {frame}");
    }
    insta::assert_snapshot!("settings_lazyrunner_tab", frame);
}

#[tokio::test]
async fn a_machine_setting_saves_at_once_where_it_comes_from_and_undoes_and_resets() {
    let mut screen =
        settings_screen("settings-machine-save", json!({ "projects": { "sample": { "panelLogLines": 7 } } }));
    screen.press(", Tab j j l");
    let at = super::super::settings_change::shown(&screen.ui, &screen.controller)
        .iter()
        .position(|row| row.label == "Panel log lines")
        .unwrap();
    super::super::settings_view::view_mut(&mut screen.ui).unwrap().row = at;
    screen.press("+ +");
    assert_eq!(saved(&screen)["projects"]["sample"]["panelLogLines"], 9, "saved at once, in this project's section");
    assert!(saved(&screen).get("panelLogLines").is_none(), "not at the top");
    screen.press("u");
    assert_eq!(saved(&screen)["projects"]["sample"]["panelLogLines"], 8, "one step back");
    screen.press("m");
    assert_eq!(saved(&screen)["panelLogLines"], 8, "m: moved to every project");
    assert!(saved(&screen)["projects"]["sample"].get("panelLogLines").is_none());
    screen.press("r");
    assert!(saved(&screen).get("panelLogLines").is_none(), "r: the default back");
    assert_eq!(screen.controller.config["panelLogLines"], 5);
}

#[tokio::test]
async fn a_value_its_type_refuses_shakes_and_says_why_and_is_never_saved() {
    let mut screen = settings_screen("settings-invalid", json!({}));
    screen.press(", Tab j j l");
    let at = super::super::settings_change::shown(&screen.ui, &screen.controller)
        .iter()
        .position(|row| row.label == "Frame rate")
        .unwrap();
    super::super::settings_view::view_mut(&mut screen.ui).unwrap().row = at;
    screen.press("Enter");
    screen.press("Backspace Backspace Backspace Backspace 1 0 Enter");
    let frame = screen.frame();
    assert!(frame.contains("a whole number from 30 to 480, or auto"), "{frame}");
    assert!(saved(&screen).get("frameRate").is_none(), "never saved");
    insta::assert_snapshot!("settings_validation_error", frame);
    screen.press("Backspace Backspace 1 4 4 Enter");
    assert_eq!(saved(&screen)["frameRate"], 144);
}

#[tokio::test]
async fn settings_project_tab_with_an_app_open() {
    let mut screen = settings_screen("settings-project", json!({}));
    screen.press(", Tab Tab j l Enter j Enter");
    let frame = screen.frame();
    for expected in ["Orders (dotnet)", "Launch profile", "services/Orders/Orders.csproj ✓", "Swagger"] {
        assert!(frame.contains(expected), "{expected}: {frame}");
    }
    insta::assert_snapshot!("settings_project_app_open", frame);
}

#[tokio::test]
async fn an_app_of_a_languages_type_opens_into_its_fields_and_another_language_is_picked_for_it() {
    let mut screen = settings_screen("settings-language", json!({}));
    let mut profile: Value = serde_json::from_str(&profile_text(&screen)).unwrap();
    let pricing = json!({ "key": "pricing", "name": "Pricing", "type": "python", "run": "python -m pricing" });
    profile["apps"].as_array_mut().unwrap().insert(0, pricing);
    std::fs::write(&screen.controller.project.path, serde_json::to_string_pretty(&profile).unwrap()).unwrap();
    screen.press(", Tab Tab j l Enter j Enter");
    let frame = screen.frame();
    for expected in ["Pricing (python)", "python -m pricing", "Install from"] {
        assert!(frame.contains(expected), "{expected}: {frame}");
    }
    assert!(!frame.contains("Launch profile"), "not taken for a .NET app: {frame}");
    let kind = super::super::settings_change::shown(&screen.ui, &screen.controller)
        .iter()
        .position(|row| row.label == "Type")
        .unwrap();
    super::super::settings_view::view_mut(&mut screen.ui).unwrap().row = kind;
    screen.press("+");
    assert!(screen.frame().contains("Pricing (go)"), "{}", screen.frame());
}

#[tokio::test]
async fn profile_changes_wait_in_the_bar_show_as_a_diff_and_save_with_the_files_shape() {
    let mut screen = settings_screen("settings-pending", json!({}));
    let before = profile_text(&screen);
    screen.press(", Tab Tab j l Enter j Enter");
    let launch = super::super::settings_change::shown(&screen.ui, &screen.controller)
        .iter()
        .position(|row| row.label == "Swagger")
        .unwrap();
    super::super::settings_view::view_mut(&mut screen.ui).unwrap().row = launch;
    screen
        .press("Enter Backspace Backspace Backspace Backspace Backspace Backspace Backspace Backspace / d o c s Enter");
    assert_eq!(profile_text(&screen), before, "nothing written yet");
    assert!(screen.frame().contains("1 change to sample.json"));
    screen.press("c");
    let frame = screen.frame();
    assert!(frame.contains("apps[0] (Orders).swagger: /swagger → /docs"), "which app and key: {frame}");
    assert!(frame.contains("\"swagger\": \"/docs\" },") && !frame.contains(" - …"), "whole lines, wrapped: {frame}");
    insta::assert_snapshot!("settings_pending_diff", frame);
    screen.press("c Ctrl+S");
    let after = profile_text(&screen);
    assert_eq!(after, before.replace("\"swagger\": \"/swagger\"", "\"swagger\": \"/docs\""), "only that key rewritten");
    assert!(screen.controller.log.iter().any(|entry| entry.text.starts_with("✓ saved to sample.json")));
    assert_eq!(super::super::settings_change::pending(&screen.ui), 0);
}

#[tokio::test]
async fn esc_asks_before_dropping_the_profiles_changes_and_undo_goes_back_step_by_step() {
    let mut screen = settings_screen("settings-drop", json!({}));
    screen.press(", Tab Tab j j j j j l j j");
    screen.press("+ + +");
    assert_eq!(screen.ui.profile_draft.as_ref().unwrap().value["keepPulled"], 3, "from 1, three steps");
    screen.press("u");
    assert_eq!(screen.ui.profile_draft.as_ref().unwrap().value["keepPulled"], 2);
    screen.press("Esc Esc");
    assert_eq!(editor(&screen).asking, Some(settings_view::Asking::Drop));
    screen.press("n");
    assert!(editor(&screen).asking.is_none(), "kept");
    screen.press("Esc y");
    assert!(screen.ui.overlay.is_none() && screen.ui.profile_draft.is_none(), "dropped");
}

#[tokio::test]
async fn settings_search_finds_fields_on_both_tabs_and_enter_goes_there() {
    let mut screen = settings_screen("settings-search", json!({}));
    screen.press(", Tab / k e e p");
    let frame = screen.frame();
    assert!(frame.contains("Keep pulled"), "{frame}");
    insta::assert_snapshot!("settings_search", frame);
    screen.press("Enter");
    let view = editor(&screen);
    assert!(!view.in_tree && view.search.is_none());
    assert!(view.motion.jumped.is_some(), "the row pulses");
}

#[tokio::test]
async fn m_moves_keep_pulled_between_the_team_and_only_me() {
    let mut screen = settings_screen("settings-move", json!({ "keepPulled": 2 }));
    screen.ui.profile_draft = None;
    let mut data: Value = serde_json::from_str(&profile_text(&screen)).unwrap();
    data["keepPulled"] = json!(3);
    std::fs::write(&screen.controller.project.path, serde_json::to_string_pretty(&data).unwrap()).unwrap();
    screen.press(", Tab");
    super::super::settings_change::jump(
        &mut screen.ui,
        &mut screen.controller,
        Tab::Machine,
        &lazyrunner_core::settings::keys(&["keepPulled"]),
    );
    let frame = screen.frame();
    assert!(frame.contains("(profile: 3)"), "2 wins over the profile's 3: {frame}");
    screen.press("m");
    assert!(saved(&screen).get("keepPulled").is_none(), "taken off this machine");
    assert_eq!(screen.ui.profile_draft.as_ref().unwrap().value["keepPulled"], 2, "pending for the team");
}

#[tokio::test]
async fn a_pasted_password_goes_to_the_store_and_the_rest_to_the_field() {
    let mut screen = settings_screen("settings-secret", json!({}));
    let store = std::sync::Arc::new(Memory::default());
    screen.controller.use_credentials(store.clone());
    screen.press(", Tab Tab j j j j j l");
    let rows = super::super::settings_change::shown(&screen.ui, &screen.controller);
    let at = rows.iter().position(|row| row.label == "Database sources").unwrap();
    super::super::settings_view::view_mut(&mut screen.ui).unwrap().row = at;
    screen.press("Enter j a");
    let server = super::super::settings_change::shown(&screen.ui, &screen.controller)
        .iter()
        .position(|row| row.label == "Server")
        .expect("the new source opens into its fields");
    super::super::settings_view::view_mut(&mut screen.ui).unwrap().row = server;
    screen.press("Enter");
    for c in "Server=qa-sql.example.com;Database=Shop;User ID=reader;Password=s3cret".chars() {
        let code = crossterm::event::KeyCode::Char(c);
        super::super::keys::press(&mut screen.ui, &mut screen.controller, super::key(code));
    }
    screen.press("Enter");
    let draft = screen.ui.profile_draft.as_ref().unwrap();
    let text = serde_json::to_string(&draft.value).unwrap();
    assert!(!text.contains("s3cret"), "never in the profile: {text}");
    let source = &draft.value["databaseSources"][0];
    assert_eq!((source["server"].clone(), source["user"].clone()), (json!("qa-sql.example.com"), json!("reader")));
    assert!(!screen.frame().contains("s3cret"));
    let kept =
        lazyrunner_core::run::credentials::Store::get(store.as_ref(), "lazyrunner/sample/reader@qa-sql.example.com");
    assert_eq!(kept.unwrap().map(|password| password.expose().to_string()), Some("s3cret".into()));
}

#[tokio::test]
async fn settings_no_profile_offers_init_in_the_editor() {
    let mut screen = settings_screen("settings-init", json!({}));
    screen.controller.project.path = screen.controller.root.join(".lazyrunner.json");
    screen.press(", Tab");
    assert_eq!(editor(&screen).tab, Tab::Project);
    screen.press("j l Enter");
    let frame = screen.frame();
    assert!(frame.contains("No profile yet") && frame.contains("[x]"), "{frame}");
    insta::assert_snapshot!("settings_no_profile_init", frame);
    screen.press("j Space");
    assert!(screen.frame().contains("[ ]"), "left out");
    screen.press("Ctrl+S");
    assert_eq!(editor(&screen).asking, Some(settings_view::Asking::SaveNew));
}

#[tokio::test]
async fn an_agent_sets_any_setting_by_key_typed_and_validated_and_its_profile_change_waits_in_the_bar() {
    let mut screen = settings_screen("settings-agent", json!({}));
    let set = agent(&mut screen, "set_setting", json!({ "setting": "frameRate", "value": 144 }), None);
    assert_eq!(set["ok"], true, "{set}");
    assert_eq!(saved(&screen)["frameRate"], 144);
    let refused = agent(&mut screen, "set_setting", json!({ "setting": "frameRate", "value": 5 }), None);
    assert_eq!(refused["ok"], false, "{refused}");
    assert!(refused["error"].as_str().unwrap().contains("30 to 480"), "{refused}");
    let own =
        agent(&mut screen, "set_setting", json!({ "setting": "theme", "value": "nord", "scope": "project" }), None);
    assert_eq!(own["ok"], true, "{own}");
    assert_eq!(saved(&screen)["projects"]["sample"]["theme"], "nord");
    let old = agent(&mut screen, "set_setting", json!({ "setting": "mouse", "on": false }), None);
    assert_eq!(old["ok"], true, "the toggles as before: {old}");
    assert_eq!(saved(&screen)["mouse"], false);

    let before = profile_text(&screen);
    let team =
        agent(&mut screen, "set_setting", json!({ "setting": "keepPulled", "value": 4, "scope": "profile" }), None);
    assert_eq!(team["ok"], true, "{team}");
    assert_eq!(profile_text(&screen), before, "never written by the agent");
    assert_eq!(super::super::settings_change::pending(&screen.ui), 1, "a pending change in the bar");

    let view = agent(&mut screen, "settings", json!({}), None);
    let fields = view["result"]["fields"].as_array().expect("every field");
    let rate = fields.iter().find(|field| field["key"] == "frameRate").unwrap();
    assert_eq!(
        (rate["value"].clone(), rate["from"].clone(), rate["default"].clone()),
        (json!(144), json!("every project"), json!("auto"))
    );
    let keep = fields.iter().find(|field| field["tab"] == "profile" && field["key"] == "keepPulled").unwrap();
    assert_eq!(keep["pending"], 4);
    assert_eq!(view["result"]["pending"], 1);
}

#[tokio::test]
async fn follow_mode_opens_the_editor_on_the_setting_an_agent_set() {
    let mut screen = settings_screen("settings-follow", json!({ "followAgent": true }));
    screen.ui.terminal_focused = Some(true);
    agent(&mut screen, "set_setting", json!({ "setting": "panelLogLines", "value": 8 }), None);
    assert!(screen.ui.follow.on, "following the agent");
    let view = editor(&screen);
    assert_eq!(view.tab, Tab::Machine);
    assert!(view.motion.jumped.is_some(), "on the setting it set");
    screen.ui.now += Duration::from_secs(1);
}

#[tokio::test]
async fn the_editor_grows_out_of_the_menu_every_frame_and_not_at_all_with_reduced_motion() {
    let mut screen = settings_screen("settings-motion", json!({}));
    screen.ui.motion.enabled = true;
    screen.press(", Tab");
    assert!(settings_view::animating(&screen.ui), "it grows, drawn every frame");
    assert!(screen.ui.is_animating(&screen.controller));
    let growing = screen.frame();
    assert!(!growing.lines().next().unwrap_or_default().contains("SETTINGS"), "the header isn't out yet: {growing}");
    screen.ui.now += settings_view::GROW + Duration::from_millis(10);
    assert!(!settings_view::animating(&screen.ui), "and settles");
    assert!(screen.frame().contains("SETTINGS"));

    let mut still = settings_screen("settings-still", json!({ "reducedMotion": true }));
    still.ui.motion.enabled = true;
    still.press(", Tab");
    assert!(!settings_view::animating(&still.ui), "nothing moves with reduced motion");
    assert!(still.frame().contains("SETTINGS"));
}
