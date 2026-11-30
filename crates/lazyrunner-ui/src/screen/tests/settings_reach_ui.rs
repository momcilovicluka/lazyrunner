//! Reaching every field of the settings editor (#115): an app's own settings on this machine over its profile's
//! (`x (profile: y)`, `m` and one `u` for both sides), the search into each list item, a field's name in the doctor
//! and from `lazyrunner settings`, the mouse, the motion as it grows and as the fields slide out, and init's problems
//! on the right app once some are left out.

use std::time::Duration;

use lazyrunner_core::run::checks::Status;
use lazyrunner_core::settings::{Step, get, keys, parse_path};
use serde_json::json;

use super::super::Overlay;
use super::super::checklist::{Checklist, Item};
use super::super::mouse::Target;
use super::super::settings_change::{jump, selected, shown};
use super::super::settings_view::{self, Spot, Tab};
use super::settings_ui::{editor, saved, settings_screen};

const OWN: &str = "projects.sample.apps.orders.launchProfile";

#[tokio::test]
async fn an_apps_own_launch_profile_wins_over_the_profiles_and_m_moves_it_and_one_u_undoes_both_sides() {
    let config = json!({ "projects": { "sample": { "apps": { "orders": { "launchProfile": "Mine" } } } } });
    let mut screen = settings_screen("settings-app-own", config);
    screen.press(", Tab");
    jump(&mut screen.ui, &mut screen.controller, Tab::Machine, &parse_path("apps.orders.launchProfile"));
    let frame = screen.frame();
    assert!(frame.contains("Mine") && frame.contains("(profile: Orders)"), "{frame}");
    insta::assert_snapshot!("settings_app_own_override", frame);
    jump(&mut screen.ui, &mut screen.controller, Tab::Project, &parse_path("apps[0].launchProfile"));
    assert!(screen.frame().contains("(this project: Mine wins)"), "and the other way round");
    jump(&mut screen.ui, &mut screen.controller, Tab::Machine, &parse_path("apps.orders.launchProfile"));
    screen.press("m");
    assert_eq!(get(&saved(&screen), &parse_path(OWN)), None, "off this machine");
    let draft = || screen.ui.profile_draft.as_ref().unwrap().value["apps"][0]["launchProfile"].clone();
    assert_eq!(draft(), json!("Mine"), "for the team, pending");
    screen.press("u");
    assert_eq!(get(&saved(&screen), &parse_path(OWN)), Some(&json!("Mine")), "back on this machine");
    assert_eq!(screen.ui.profile_draft.as_ref().unwrap().value["apps"][0]["launchProfile"], "Orders", "one u: both");
}

#[tokio::test]
async fn the_search_reaches_each_items_fields_and_enter_opens_the_item() {
    let mut screen = settings_screen("settings-search-items", json!({}));
    screen.press(", Tab / l a u n c h p r o f i l e");
    let sources = super::super::settings_rows::Sources::of(&screen.ui, &screen.controller);
    let found = super::super::settings_search::search("launchprofile", &sources);
    let at = found
        .iter()
        .position(|hit| hit.tab == Tab::Project && hit.path == parse_path("apps[1].launchProfile"))
        .expect("Billing's launch profile is found");
    assert!(found[at].trail.contains("Billing"), "{:?}", found[at].trail);
    settings_view::view_mut(&mut screen.ui).unwrap().search.as_mut().unwrap().index = at;
    screen.press("Enter");
    let row = selected(&screen.ui, &screen.controller).unwrap();
    assert_eq!((row.tab, row.path), (Tab::Project, parse_path("apps[1].launchProfile")));
    assert!(editor(&screen).open.contains(&settings_view::View::id(Tab::Project, &parse_path("apps[1]"))));
}

#[tokio::test]
async fn a_field_named_in_the_doctor_opens_in_the_editor_with_enter() {
    let mut screen = settings_screen("settings-doctor", json!({}));
    let named = "Sample from sample.json - apps[0] (orders).launchProfile: 'Ordres' is not in launchSettings.json";
    let item = |name: &str, status, detail: &str| Item { name: name.into(), status, detail: detail.into() };
    let items = vec![item("Ports", Status::Fail, "47201 is taken"), item("Profile", Status::Warn, named)];
    let mut list = Checklist::fixed(items, Vec::new(), "");
    list.update(screen.ui.now, &mut screen.controller);
    list.selected = 1;
    screen.ui.overlay = Some(Overlay::Checklist(Box::new(list)));
    screen.frame();
    assert!(screen.ui.hits.iter().any(|hit| matches!(hit.target, Target::Field(_))), "the field is a link");
    screen.press("Enter");
    assert_eq!(screen.ui.open_field.as_deref(), Some("apps[0] (orders).launchProfile"));
    screen.ui.overlay = None;
    settings_view::open_wanted(&mut screen.ui, &mut screen.controller);
    let row = selected(&screen.ui, &screen.controller).unwrap();
    assert_eq!((row.tab, row.path), (Tab::Project, parse_path("apps[0].launchProfile")));
}

#[tokio::test]
async fn lazyrunner_settings_opens_the_editor_on_a_setting_or_a_profile_field() {
    let mut screen = settings_screen("settings-cli", json!({}));
    screen.ui.open_field = Some("frameRate".into());
    settings_view::open_wanted(&mut screen.ui, &mut screen.controller);
    let row = selected(&screen.ui, &screen.controller).unwrap();
    assert_eq!((row.tab, row.path), (Tab::Machine, keys(&["frameRate"])));
    screen.ui.open_field = Some("nowhere".into());
    settings_view::open_wanted(&mut screen.ui, &mut screen.controller);
    assert_eq!(editor(&screen).tab, Tab::Machine, "an unknown field: the first page");
    assert!(screen.last_log().contains("No field 'nowhere'"));
}

#[tokio::test]
async fn the_mouse_picks_tabs_sections_and_fields_flips_switches_and_saves() {
    let mut screen = settings_screen("settings-mouse", json!({}));
    screen.press(", Tab");
    screen.click(Target::Settings(Spot::Tab(Tab::Project)));
    assert_eq!(editor(&screen).tab, Tab::Project);
    screen.click(Target::Settings(Spot::Tab(Tab::Machine)));
    screen.click(Target::Settings(Spot::Section(2)));
    assert_eq!(editor(&screen).section_name(), "Display");
    let links = shown(&screen.ui, &screen.controller).iter().position(|row| row.label == "Links on alt click").unwrap();
    screen.click(Target::Settings(Spot::Switch(links)));
    assert_eq!(saved(&screen)["linksOnAltClick"], false, "a click on a switch flips it");
    super::super::mouse::wheel_at(&mut screen.ui, &mut screen.controller, 40, 10, false);
    assert_eq!(editor(&screen).row, links + 1, "the wheel moves down the fields");

    screen.click(Target::Settings(Spot::Tab(Tab::Project)));
    screen.click(Target::Settings(Spot::Section(5)));
    assert_eq!(editor(&screen).section_name(), "Database");
    screen.press("l j j +");
    assert_eq!(super::super::settings_change::pending(&screen.ui), 1);
    screen.click(Target::Settings(Spot::Diff));
    assert!(editor(&screen).diff, "the bar's diff");
    screen.click(Target::Settings(Spot::Save));
    assert_eq!(super::super::settings_change::pending(&screen.ui), 0, "the bar's save");
    screen.press("/ k e e p");
    screen.click(Target::Settings(Spot::Found(0)));
    assert!(editor(&screen).search.is_none() && editor(&screen).motion.jumped.is_some(), "a result goes there");
}

#[tokio::test]
async fn the_menus_titles_become_the_sections_as_it_grows_and_the_fields_slide_out_and_back() {
    let mut screen = settings_screen("settings-grow", json!({}));
    screen.ui.motion.enabled = true;
    screen.press(", Tab");
    let first = screen.frame();
    assert!(first.contains("STARTUP") && first.contains("DISPLAY"), "the menu's titles: {first}");
    screen.ui.now += settings_view::GROW / 2 + Duration::from_millis(40);
    let later = screen.frame();
    assert!(later.contains("Startup") && !later.contains("STARTUP"), "becoming the sections: {later}");
    screen.ui.now += settings_view::GROW;
    screen.press("l");
    assert!(settings_view::animating(&screen.ui), "the fields slide in");
    screen.ui.now += settings_view::SLIDE;
    assert!(!settings_view::animating(&screen.ui));
    screen.press("h");
    assert!(settings_view::animating(&screen.ui), "and out again");
    screen.ui.now += settings_view::SLIDE;
    assert!(!settings_view::animating(&screen.ui));
}

#[tokio::test]
async fn init_problems_land_on_the_app_they_are_about_after_some_are_left_out() {
    let mut screen = settings_screen("settings-init-shift", json!({}));
    screen.controller.project.path = screen.controller.root.join(".lazyrunner.json");
    screen.press(", Tab j l Enter j Space");
    let found = screen.ui.profile_draft.as_ref().unwrap().value["apps"].as_array().unwrap().clone();
    let npm = found.iter().rposition(|app| app["type"] == "npm").expect("an npm app found");
    assert!(npm > 0);
    screen.ui.profile_draft.as_mut().unwrap().set(&parse_path(&format!("apps[{npm}].dir")), Some(json!("nowhere")));
    settings_view::recheck(&mut screen.ui, &screen.controller);
    let on = |index: usize| {
        editor(&screen)
            .problems
            .iter()
            .any(|problem| problem.path.get(..2) == Some(&[Step::Key("apps".into()), Step::Index(index)][..]))
    };
    assert!(on(npm), "on the app found at {npm}: {:?}", editor(&screen).problems);
    assert!(!on(npm - 1), "not the one before it, which the left-out app would shift it to");
}
