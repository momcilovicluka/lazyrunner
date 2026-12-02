//! Foldable groups everywhere (#116): a header folds its group with `Enter` or `Space` on it or a click, `z` folds
//! every group of the screen, a folded header says how many rows it hides, `j` `k` never land in a folded group, the
//! folds stay while lazyrunner runs, and they move - but not with reduced motion.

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
