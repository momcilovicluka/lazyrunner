//! Foldable groups everywhere (#116): a header folds its group with `Enter` or `Space` on it or a click, `z` folds
//! every group of the screen, a folded header says how many rows it hides, `j` `k` never land in a folded group, the
//! folds stay while lazyrunner runs, and they move - but not with reduced motion. The theme picker's groups too
//! (#117), where `Alt+z` folds them all, as a plain `z` types.

use std::time::Duration;

use lazyrunner_core::output::Hue;
use serde_json::json;

use super::super::fold;
use super::super::mouse::Target;
use super::super::{Overlay, Ui};
use super::{Screen, fail, payment_lines, screen, with_requests, with_suites};

/// Two problems by app: an error in the first app, a warning in the second.
fn problems_by_app(label: &str) -> Screen {
    let mut screen = screen(label, json!({}));
    for id in [7, 8] {
        fail(&mut screen, 0, id);
    }
    let at = screen.ui.now;
    screen.controller.states[1].output.push_hued("warn: a slow query", Some(Hue::Yellow), at);
    screen.press("E a");
    screen
}

fn picked(ui: &Ui) -> usize {
    match &ui.overlay {
        Some(Overlay::Problems(view)) => view.index,
        Some(Overlay::Tests { index, .. }) => *index,
        _ => usize::MAX,
    }
}

#[tokio::test]
async fn problems_by_app_fold_under_their_headers_by_key_click_and_z_and_stay_folded() {
    let mut screen = problems_by_app("folds-problems");
    let (first, second) =
        (screen.controller.apps[0].name.to_uppercase(), screen.controller.apps[1].name.to_uppercase());
    let frame = screen.render(160, 30);
    assert!(frame.contains(&format!("▾ {first}")) && frame.contains(&format!("▾ {second}")), "{frame}");
    assert_eq!(picked(&screen.ui), 0, "on the first header");

    screen.press("Enter");
    let frame = screen.render(160, 30);
    assert!(frame.contains(&format!("▸ {first} · 1")), "folded, with what it hides: {frame}");
    assert!(!frame.contains("fail: Api.Orders"), "its rows are gone: {frame}");
    insta::assert_snapshot!("problems_folded_by_app", frame);
    screen.press("j");
    assert_eq!(picked(&screen.ui), 1, "j steps over the folded rows onto the next header");
    screen.press("j");
    assert!(screen.render(160, 30).contains("warn: a slow query"), "then into the open group");

    screen.press("E E a");
    assert!(screen.render(160, 30).contains(&format!("▸ {first} · 1")), "still folded when it opens again");

    screen.press("z");
    let frame = screen.render(160, 30);
    assert!(frame.contains(&format!("▸ {second} · 1")) && !frame.contains("warn: a slow query"), "z: all: {frame}");
    screen.press("z");
    let frame = screen.render(160, 30);
    assert!(frame.contains(&format!("▾ {first}")) && frame.contains(&format!("▾ {second}")), "z again: {frame}");

    screen.click(Target::Item(0));
    assert!(screen.render(160, 30).contains(&format!("▸ {first} · 1")), "a click on a header folds it");
    screen.press("Enter");
    assert!(screen.render(160, 30).contains(&format!("▾ {first}")), "Enter on it opens it");
}

#[tokio::test]
async fn the_tests_sides_and_apps_fold_with_space_or_enter_z_folds_them_all_and_r_still_runs_one() {
    let mut screen = screen("folds-tests", json!({}));
    with_suites(&mut screen);
    screen.press("T");
    screen.press("k");
    let frame = screen.frame();
    assert!(frame.contains("▾ 1 Orders") && frame.contains("▾ Backend"), "{frame}");

    screen.press("Space");
    let frame = screen.frame();
    assert!(frame.contains("▸ 1 Orders") && frame.contains("1 suite · "), "folded, saying what it hides: {frame}");
    let index = picked(&screen.ui);
    screen.press("j");
    assert!(screen.frame().contains("▸ 1 Orders"), "j skips its suite");
    assert_eq!(picked(&screen.ui), index + 2, "onto the next app");
    screen.press("k");
    screen.press("Enter");
    assert!(screen.frame().contains("▾ 1 Orders"), "Enter on a header opens it, it doesn't run it");

    screen.press("z");
    let frame = screen.frame();
    assert!(frame.contains("▸ Backend") && frame.contains("▸ Frontend"), "z folds every side and app: {frame}");
    assert!(!frame.contains("1 Orders"), "an app of a folded side is hidden too: {frame}");
    insta::assert_snapshot!("tests_all_folded", frame);
    screen.press("T T");
    assert!(screen.frame().contains("▸ Backend"), "kept when the view opens again");
    screen.press("z");
    assert!(screen.frame().contains("▾ 1 Orders"), "z again opens them all");
}

#[tokio::test]
async fn z_folds_every_durations_group_and_opens_them_again() {
    use lazyrunner_core::run::history::Kind;
    let mut screen = screen("folds-durations", json!({}));
    for seconds in [20.0, 21.0, 19.0] {
        screen.controller.durations.add(Kind::Build, "orders", "Orders", seconds, true);
        screen.controller.durations.add(Kind::Start, "orders", "Orders", seconds / 2.0, true);
    }
    screen.press("D");
    screen.press("z");
    let frame = screen.render(140, 30);
    assert!(frame.contains("▸ Builds (1)") && frame.contains("▸ Starts (1)"), "{frame}");
    assert!(frame.contains("BUILDS · 1 item"), "the pick goes to its group's title: {frame}");
    screen.press("z");
    let frame = screen.render(140, 30);
    assert!(frame.contains("▾ Builds (1)") && frame.contains("▾ Starts (1)"), "{frame}");
}

#[tokio::test]
async fn a_group_folds_up_and_unfolds_down_its_triangle_turning_and_its_count_fading_in() {
    let mut screen = problems_by_app("folds-motion");
    screen.ui.motion.enabled = true;
    let start = screen.ui.now;
    screen.ui.folds.toggle("motion", "group", start);
    assert!(fold::animating(&screen.ui));
    assert_eq!(fold::shown(&screen.ui, "motion", "group", 4), 4, "it starts open");
    assert_eq!(fold::mark(&screen.ui, "motion", "group"), "▾");
    let blank = fold::header(&screen.ui, "motion", "group", "FILES", super::super::theme::C::DarkCyan, 12);
    assert_eq!(blank[1].text.trim(), "", "the count isn't there yet");

    screen.ui.now = start + Duration::from_millis(30);
    assert!(fold::shown(&screen.ui, "motion", "group", 4) < 4, "its rows fold up");
    assert_eq!(fold::mark(&screen.ui, "motion", "group"), "◢", "the triangle turns");

    screen.ui.now = start + Duration::from_millis(400);
    assert!(!fold::animating(&screen.ui));
    assert_eq!(fold::shown(&screen.ui, "motion", "group", 4), 0);
    assert_eq!(fold::mark(&screen.ui, "motion", "group"), "▸");
    let header = fold::header(&screen.ui, "motion", "group", "FILES", super::super::theme::C::DarkCyan, 12);
    assert_eq!(header.iter().map(|part| part.text.as_str()).collect::<String>(), " ▸ FILES · 12");

    screen.ui.reduced_motion = true;
    let now = screen.ui.now;
    screen.ui.folds.toggle("motion", "group", now);
    assert!(!fold::animating(&screen.ui), "with reduced motion nothing moves");
    assert_eq!(fold::shown(&screen.ui, "motion", "group", 4), 4, "it's open at once");
    assert_eq!(fold::mark(&screen.ui, "motion", "group"), "▾");
}

#[tokio::test]
async fn the_marks_box_folds_its_bookmarks_and_this_runs_marks() {
    let mut screen = screen("folds-marks", json!({}));
    payment_lines(&mut screen);
    screen.controller.states[0].scroll = 2;
    screen.press("m");
    screen.controller.states[0].scroll = 0;
    screen.press("2 m 1 '");
    screen.press("b P a y Enter");
    let frame = screen.frame();
    assert!(frame.contains("▾ Bookmarks") && frame.contains("▾ This run's marks"), "{frame}");
    screen.press("k");
    screen.press("Enter");
    let frame = screen.frame();
    assert!(frame.contains("▸ Bookmarks · 1") && !frame.contains("▌ Pay "), "folded: {frame}");
    insta::assert_snapshot!("marks_bookmarks_folded", frame);
    screen.press("z");
    assert!(screen.frame().contains("▸ This run's marks · 1"), "z folds both");
    screen.press("z");
    assert!(screen.frame().contains("▾ Bookmarks"), "and opens both");
}

/// The Spec tab on Orders' document: two endpoints tagged Orders, one tagged Health, and a POST only in the log.
fn spec_tab(label: &str) -> Screen {
    let mut screen = screen(label, json!({}));
    with_requests(&mut screen);
    let id = json!([{ "name": "id", "in": "path", "required": true, "schema": { "type": "integer" } }]);
    let document = json!({ "paths": {
        "/api/orders/{id}": {
            "get": { "tags": ["Orders"], "summary": "One order", "parameters": id },
            "delete": { "tags": ["Orders"], "summary": "Cancel it", "parameters": id }
        },
        "/health": { "get": { "tags": ["Health"], "summary": "Alive?" } }
    } });
    let operations = lazyrunner_core::run::openapi::parse(&document);
    let ready = super::super::spec::Loaded::Ready { from: "/swagger/v1/swagger.json".into(), operations };
    screen.ui.specs.insert("orders".into(), ready);
    screen.press("H Tab Tab");
    screen
}

/// The row a line holding `text` is: its click target.
fn row_of(screen: &mut Screen, text: &str) -> Target {
    let frame = screen.render(160, 30);
    let y = frame.lines().position(|line| line.contains(text)).unwrap_or_else(|| panic!("no {text}: {frame}"));
    let hit = screen.ui.hits.iter().find(|hit| hit.y as usize == y && matches!(hit.target, Target::Item(_)));
    hit.map(|hit| hit.target).unwrap_or_else(|| panic!("{text} can't be clicked"))
}

fn spec_index(ui: &Ui) -> usize {
    match &ui.overlay {
        Some(Overlay::Requests(view)) => view.spec_index,
        _ => usize::MAX,
    }
}

#[tokio::test]
async fn the_spec_tabs_apps_and_tags_fold_by_key_click_and_z_and_stay_folded() {
    let mut screen = spec_tab("folds-spec");
    let frame = screen.render(160, 30);
    assert!(frame.contains(" ▾ Orders · 3 endpoints") && frame.contains("   ▾ Orders"), "{frame}");
    assert!(frame.contains("▾ Health") && frame.contains("▾ in the log, not in the document"), "{frame}");
    let first = spec_index(&screen.ui);

    screen.press("k Enter");
    let frame = screen.render(160, 30);
    assert!(frame.contains("▸ Health · 1") && !frame.contains("Alive?"), "Enter on a tag folds it: {frame}");
    screen.press("j");
    assert!(spec_index(&screen.ui) > first, "j steps over the folded endpoint onto the next tag");
    screen.press("k");
    assert_eq!(spec_index(&screen.ui), first - 1, "k back onto the folded tag's header, past its hidden row");

    let tag = row_of(&mut screen, "in the log, not in the document");
    screen.click(tag);
    let frame = screen.render(160, 30);
    assert!(frame.contains("▸ in the log, not in the document · 1"), "a click folds it: {frame}");
    assert!(!frame.contains("× in the log"), "its rows are gone: {frame}");

    screen.press("g Space");
    let frame = screen.render(160, 30);
    assert!(frame.contains("hidden") && !frame.contains("▸ Health"), "an app folds its tags away: {frame}");
    insta::assert_snapshot!("spec_app_folded", frame);
    screen.press("j");
    assert_eq!(spec_index(&screen.ui), 0, "nothing to step into: the app's header stays picked");
    screen.press("Esc H Tab Tab");
    assert!(screen.render(160, 30).contains("hidden"), "still folded when the tab opens again");

    screen.press("g Enter z");
    let frame = screen.render(160, 30);
    assert!(frame.contains("hidden") && !frame.contains("▾"), "z folds every app and tag: {frame}");
    screen.press("z");
    let frame = screen.render(160, 30);
    assert!(frame.contains("▾ Health") && frame.contains("Alive?") && !frame.contains("▸"), "z opens all: {frame}");
    screen.press("j Enter");
    assert!(screen.render(160, 30).contains("needs a value") || screen.ui.overlay.is_some(), "Enter on a row fills");
}

fn theme_picked(ui: &Ui) -> (usize, String) {
    match &ui.overlay {
        Some(Overlay::Themes { index, query, .. }) => (*index, query.clone()),
        _ => (usize::MAX, String::new()),
    }
}

#[tokio::test]
async fn the_theme_pickers_headings_are_picked_and_fold_with_enter_or_space_and_the_preview_follows_the_themes() {
    let mut screen = screen("folds-themes", json!({}));
    screen.press("t Down");
    let frame = screen.frame();
    assert!(frame.contains("▾ Dark ─") && !screen.ui.folds.folded("themes", "Light"), "{frame}");
    assert_eq!(theme_picked(&screen.ui).0, 1, "Down from Default: the Dark heading");
    assert_eq!(screen.ui.theme.id, "default", "a heading previews nothing");
    insta::assert_snapshot!("themes_heading_picked", frame);

    screen.press("Enter");
    let frame = screen.frame();
    assert!(matches!(screen.ui.overlay, Some(Overlay::Themes { .. })), "Enter on a heading keeps no theme");
    assert!(frame.contains("▸ Dark · ") && !frame.contains("Dracula"), "folded, saying how many it hides: {frame}");
    insta::assert_snapshot!("themes_dark_folded", frame);
    screen.press("Down");
    assert_eq!(theme_picked(&screen.ui).0, 2, "Down steps over the folded themes onto the Light heading");
    screen.press("Down");
    assert!(screen.ui.theme.light, "then onto a light theme, previewed");
    screen.press("Up Space");
    assert!(screen.frame().contains("▸ Light · "), "Space on a heading folds it");
    screen.press("Esc t");
    let frame = screen.frame();
    assert!(frame.contains("▸ Dark · ") && frame.contains("▸ Light · "), "still folded when it opens again: {frame}");

    screen.press("Down Enter Down");
    assert!(screen.frame().contains("▾ Dark ─"), "Enter on it opens it again");
    let previewed = screen.ui.theme.id.clone();
    assert!(previewed != "default" && !screen.ui.theme.light, "the first dark theme, previewed");
    screen.press("Space");
    assert_eq!(theme_picked(&screen.ui).1, " ", "Space on a theme types");
}

#[tokio::test]
async fn alt_z_folds_every_theme_group_and_opens_them_again_while_a_plain_z_types() {
    let mut screen = screen("folds-themes-all", json!({}));
    screen.press("t Down Down");
    let previewed = screen.ui.theme.id.clone();
    screen.press("Alt+z");
    let frame = screen.frame();
    assert!(frame.contains("▸ Dark · ") && frame.contains("▸ Light · "), "{frame}");
    assert_eq!(theme_picked(&screen.ui), (1, String::new()), "the pick goes to its group's heading, nothing typed");
    assert_eq!(screen.ui.theme.id, previewed, "the preview stays");
    insta::assert_snapshot!("themes_all_folded", frame);

    screen.press("Alt+z");
    let frame = screen.frame();
    assert!(frame.contains("▾ Dark ─") && !screen.ui.folds.folded("themes", "Light"), "Alt+z again opens all: {frame}");
    screen.press("z");
    assert_eq!(theme_picked(&screen.ui).1, "z", "a plain z types, as for Zero Two");
}

#[tokio::test]
async fn a_click_on_a_theme_heading_folds_it_one_on_a_theme_previews_it_and_a_double_click_keeps_it() {
    let mut screen = screen("folds-themes-click", json!({}));
    screen.press("t");
    let dark = row_of(&mut screen, "▾ Dark ─");
    screen.click(dark);
    let frame = screen.frame();
    assert!(frame.contains("▸ Dark · ") && matches!(screen.ui.overlay, Some(Overlay::Themes { .. })), "{frame}");
    assert_eq!(screen.ui.theme.id, "default", "a heading previews nothing");
    screen.click(dark);
    assert!(screen.frame().contains("▾ Dark ─"), "a click again opens it");

    screen.click(Target::Item(2));
    let previewed = screen.ui.theme.id.clone();
    assert!(previewed != "default" && screen.ui.overlay.is_some(), "a click on a theme previews it");
    screen.click(Target::Item(2));
    assert!(screen.ui.overlay.is_none(), "a double click keeps it");
    assert_eq!(screen.controller.config["theme"], json!(previewed));
}

#[tokio::test]
async fn typing_in_the_theme_picker_counts_the_matches_a_folded_group_hides() {
    let mut screen = screen("folds-themes-filter", json!({}));
    screen.press("t Down Enter n o r d");
    let themes = &screen.ui.themes;
    let dark = super::super::theme_picker::matches(themes, "nord")
        .into_iter()
        .filter(|&at| themes[at].id != "default" && !themes[at].light && !themes[at].custom)
        .count();
    let frame = screen.frame();
    assert!(dark > 0 && frame.contains(&format!("▸ Dark · {dark}")), "{frame}");
    assert!(!frame.contains("Nord "), "a folded group's matches stay folded: {frame}");
    screen.press("Home Enter");
    assert!(screen.frame().contains("Nord "), "and show once it opens: {}", screen.frame());
}
