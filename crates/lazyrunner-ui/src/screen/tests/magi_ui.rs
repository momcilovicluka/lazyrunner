//! MAGI mode: `Alt+3` turning it on over the columns and the Tests screen and off again, the verdict screen's
//! votes by statement and by app, the defense screen with the Tests screen's keys, what stays hidden (the hints, `?`,
//! the palette's list, the key editor until it was opened), what never opens it (a prompt, following the agent), and
//! how it looks: all green, a majority, rejected with the mosaic, deliberating, standby, by app, the defense screen
//! mid-run, the compact layout, too small and without colours.

use std::time::Duration;

use lazyrunner_core::config::Toggle;
use lazyrunner_core::run::app::Status as AppStatus;
use lazyrunner_core::run::suites::{Outcome, Status as SuiteStatus};
use serde_json::json;

use super::super::Overlay;
use super::super::actions::{self, Run};
use super::super::key_editor;
use super::super::keymap::{self, Preset};
use super::super::magi::{self, labels, motion::Face};
use super::super::theme::Theme;
use super::{Screen, screen, with_suites, with_test_history};

/// The full layout's size, as the plan's frames have it.
const BIG: (u16, u16) = (120, 36);

fn up(screen: &mut Screen, apps: &[usize]) {
    for at in apps {
        let state = &mut screen.controller.states[*at];
        state.status = AppStatus::Running;
        state.generation = 1;
        state.up_generation = Some(1);
    }
}

/// The sample's suites with Orders' failure fixed.
fn passing(screen: &mut Screen) {
    with_suites(screen);
    let orders = &mut screen.controller.suites.as_mut().unwrap()[0];
    for test in &mut orders.tests {
        if test.outcome == Outcome::Failed {
            test.outcome = Outcome::Passed;
        }
    }
    (orders.passed, orders.failed, orders.status) = (2, 0, SuiteStatus::Passed);
}

fn magi_on(label: &str) -> Screen {
    let mut screen = screen(label, json!({}));
    screen.press("Alt+3");
    assert!(screen.ui.magi.on, "Alt+3 turns it on");
    screen
}

fn big(screen: &mut Screen) -> String {
    screen.render(BIG.0, BIG.1)
}

#[tokio::test]
async fn alt_3_turns_it_on_over_the_columns_and_off_again_and_3_still_focuses_the_third_column() {
    let mut screen = magi_on("magi-toggle");
    assert_eq!(magi::showing(&screen.ui), Some(Face::Check));
    assert!(screen.frame().contains(labels::BALTHASAR), "{}", screen.frame());
    screen.press("Alt+3");
    assert!(!screen.ui.magi.on && magi::showing(&screen.ui).is_none());
    assert!(!screen.frame().contains(labels::BALTHASAR), "the columns again");

    screen.press("3");
    assert_eq!((screen.ui.focus, screen.ui.magi.on), (2, false), "3 alone is the third column, as before");
    screen.press("Alt+3 Esc");
    assert!(!screen.ui.magi.on, "Esc turns it off on screen A");
}

#[tokio::test]
async fn it_stays_on_between_the_columns_and_the_tests_screen_and_the_tests_keys_work_on_screen_b() {
    let mut screen = magi_on("magi-mode");
    with_suites(&mut screen);
    screen.frame();
    screen.press("v");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { .. })), "v raises screen B: the Tests screen");
    assert_eq!(magi::showing(&screen.ui), Some(Face::Defense));
    assert!(screen.frame().contains(labels::REMAINING), "{}", screen.frame());

    let index = |screen: &Screen| match &screen.ui.overlay {
        Some(Overlay::Tests { index, .. }) => *index,
        _ => usize::MAX - 1,
    };
    let before = index(&screen);
    screen.press("j");
    assert_ne!(index(&screen), before, "j picks the next suite");
    screen.press("v");
    assert_eq!(screen.ui.tests_only, super::super::suites::Only::Failed, "v narrows the list as on the Tests screen");
    screen.press("v v v z");
    assert!(screen.ui.folds.folded("tests", "backend"), "z folds them all");
    screen.press("z / O r");
    assert_eq!((screen.ui.tests_query.as_str(), screen.ui.magi.on), ("Or", true), "the filter takes text");
    screen.press("Alt+3");
    assert!(screen.ui.magi.on, "typed into the filter, Alt+3 doesn't turn it off");
    screen.press("Enter Esc Esc");
    assert_eq!(magi::showing(&screen.ui), Some(Face::Check), "Esc leaves the Tests screen: back to screen A");

    screen.press("Alt+3");
    assert!(!screen.ui.magi.on);
    screen.press("T Alt+3");
    assert_eq!(magi::showing(&screen.ui), Some(Face::Defense), "Alt+3 on the Tests screen too");
    screen.press("Alt+3");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { .. })) && !screen.ui.magi.on, "off: the Tests screen");
}

#[tokio::test]
async fn its_hidden_from_the_hints_help_and_the_palette_but_magi_typed_whole_finds_it() {
    let mut screen = screen("magi-hidden", json!({}));
    let frame = screen.frame();
    assert!(!frame.contains(labels::KEY) && !frame.contains(labels::MAGI), "{frame}");
    assert!(actions::defaults(&screen.ui, &screen.controller).iter().all(|action| action.run != Run::Magi));
    screen.press("?");
    let help = screen.frame();
    assert!(!help.contains(labels::KEY) && !help.contains(labels::SYSTEM), "{help}");
    screen.press("Esc");

    let palette = |query: &str| actions::palette(&screen.ui, &screen.controller, query);
    assert!(palette("").iter().chain(&palette("mag")).all(|action| action.run != Run::Magi));
    let found = palette(" MAGI ");
    assert_eq!(found.len(), 1, "only MAGI");
    assert_eq!((found[0].label.as_str(), found[0].key.as_str()), (labels::SYSTEM, labels::KEY));
}

#[tokio::test]
async fn alt_3_is_free_in_every_preset_and_the_key_editor_names_it_only_once_opened() {
    let mut screen = screen("magi-keys", json!({}));
    assert!(!keymap::reserved(labels::KEY));
    for preset in Preset::ALL {
        let keymap = screen.ui.keymap.on_preset(preset);
        assert!(!keymap.claims(labels::KEY), "{preset:?} binds Alt+3");
        assert_eq!(keymap.keys(labels::ACTION, &[labels::KEY]).0, [labels::KEY], "{preset:?}");
    }
    let entry = |screen: &Screen| {
        key_editor::entries_with(&screen.ui, &screen.controller, &screen.ui.keymap)
            .into_iter()
            .find(|entry| entry.id == labels::ACTION)
            .expect("its row")
    };
    let unknown = entry(&screen);
    assert_eq!((unknown.group, unknown.label.as_str()), (labels::UNKNOWN, labels::UNKNOWN));
    screen.press("Alt+3 Alt+3");
    let known = entry(&screen);
    assert_eq!((known.label.as_str(), known.keys), (labels::SYSTEM, vec![labels::KEY.to_string()]));
}

#[tokio::test]
async fn following_the_agent_or_typing_never_opens_it() {
    let mut screen = screen("magi-never", json!({}));
    screen.ui.follow.on = true;
    screen.press("Alt+3");
    super::super::keys::run(&mut screen.ui, &mut screen.controller, &Run::Magi);
    assert!(!screen.ui.magi.on, "following the agent");
    screen.ui.follow.on = false;
    screen.press("/ Alt+3");
    assert!(!screen.ui.magi.on, "a search being typed");
}

#[tokio::test]
async fn with_reduced_motion_nothing_moves_else_it_boots_and_a_key_skips_that() {
    let mut screen = screen("magi-motion", json!({}));
    screen.ui.motion.enabled = true;
    screen.press("Alt+3");
    let booting = screen.frame();
    assert!(!booting.contains(labels::BALTHASAR) && magi::animating(&screen.ui, &screen.controller), "{booting}");
    screen.press("x");
    assert!(screen.ui.magi.moves.boot.is_none() && screen.ui.magi.on, "a key skips the opening only");
    screen.ui.now += Duration::from_secs(2);
    assert!(screen.frame().contains(labels::BALTHASAR));

    screen.press("Alt+3");
    screen.controller.set_setting(Toggle::ReducedMotion.key(), json!(true));
    screen.frame();
    screen.press("Alt+3");
    let still = screen.frame();
    assert!(still.contains(labels::BALTHASAR), "no opening: {still}");
    assert!(!magi::animating(&screen.ui, &screen.controller));
    screen.press("Alt+3");
    assert!(magi::showing(&screen.ui).is_none(), "no power-down either");
}

#[tokio::test]
async fn the_picked_magi_moves_round_and_enter_opens_what_it_watches() {
    let mut screen = magi_on("magi-pick");
    with_suites(&mut screen);
    big(&mut screen);
    let start = screen.ui.magi.pick;
    screen.press("Right");
    assert_ne!(screen.ui.magi.pick, start);
    screen.press("Right Right");
    assert_eq!(screen.ui.magi.pick, start, "round the ends");
    screen.ui.magi.pick = 1;
    screen.press("Enter");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { .. })), "BALTHASAR opens the tests");
    screen.press("Esc");
    screen.ui.magi.pick = 2;
    screen.press("Enter");
    assert!(screen.ui.overlay.is_some() && magi::showing(&screen.ui).is_none(), "CASPER the problems, not MAGI's");

    screen.press("Esc m");
    up(&mut screen, &[1]);
    big(&mut screen);
    screen.ui.magi.pick = 1;
    screen.press("Enter");
    assert_eq!((screen.ui.focus, screen.ui.magi.on), (1, false), "by app: its column");
}

#[tokio::test]
async fn the_same_failure_lands_in_the_same_place_every_frame() {
    let mut screen = magi_on("magi-seed");
    with_suites(&mut screen);
    up(&mut screen, &[0, 1]);
    let first = big(&mut screen);
    assert_eq!(first, big(&mut screen));
    let mut again = magi_on("magi-seed-again");
    with_suites(&mut again);
    up(&mut again, &[0, 1]);
    assert_eq!(first, big(&mut again), "another session: the same mosaic");
}

#[tokio::test]
async fn a_test_run_raises_screen_b_and_its_end_brings_screen_a_back() {
    let mut screen = magi_on("magi-run");
    with_suites(&mut screen);
    screen.frame();
    screen.controller.suites.as_mut().unwrap()[1].status = SuiteStatus::Running;
    screen.frame();
    assert_eq!(magi::showing(&screen.ui), Some(Face::Defense));
    screen.controller.suites.as_mut().unwrap()[1].status = SuiteStatus::Passed;
    screen.frame();
    assert_eq!(magi::showing(&screen.ui), Some(Face::Check));
}

/// All green: the tests pass, Orders and Billing up.
fn fixture_green() -> Screen {
    let mut screen = magi_on("magi-green");
    passing(&mut screen);
    up(&mut screen, &[0, 1]);
    screen
}

/// Screen B with Orders' suite running two seconds, one of its tests failed.
fn fixture_defense() -> Screen {
    let mut screen = magi_on("magi-defense");
    with_suites(&mut screen);
    with_test_history(&mut screen);
    up(&mut screen, &[0, 1]);
    screen.press("v");
    let now = screen.ui.now;
    let orders = &mut screen.controller.suites.as_mut().unwrap()[0];
    (orders.status, orders.started) = (SuiteStatus::Running, Some(now - Duration::from_secs(2)));
    screen
}

#[tokio::test]
async fn screen_a_all_green() {
    let mut screen = fixture_green();
    let frame = big(&mut screen);
    assert!(frame.contains("ALL GREEN"), "{frame}");
    insta::assert_snapshot!("magi_all_green", frame);
}

#[tokio::test]
async fn screen_a_majority() {
    let mut screen = magi_on("magi-majority");
    with_suites(&mut screen);
    up(&mut screen, &[0, 1]);
    let frame = big(&mut screen);
    assert!(frame.contains("MAJORITY 2 OF 3") && frame.contains("DISSENT · BALTHASAR"), "{frame}");
    insta::assert_snapshot!("magi_majority", frame);
}

fn rejected(label: &str) -> Screen {
    let mut screen = magi_on(label);
    with_suites(&mut screen);
    up(&mut screen, &[0, 1]);
    screen.controller.states[2].status = AppStatus::Exited(Some(1));
    screen
}

#[tokio::test]
async fn screen_a_rejected_with_the_mosaic() {
    let mut screen = rejected("magi-rejected");
    let frame = big(&mut screen);
    assert!(frame.contains("REJECTED") && frame.contains("AGAINST · BALTHASAR, CASPER"), "{frame}");
    insta::assert_snapshot!("magi_rejected", frame);
}

#[tokio::test]
async fn screen_a_deliberating() {
    let mut screen = magi_on("magi-deliberating");
    passing(&mut screen);
    up(&mut screen, &[0]);
    screen.controller.states[1].status = AppStatus::Running;
    let frame = big(&mut screen);
    assert!(frame.contains("UNDER DELIBERATION"), "{frame}");
    insta::assert_snapshot!("magi_deliberating", frame);
}

#[tokio::test]
async fn screen_a_standby() {
    let mut screen = magi_on("magi-standby");
    let frame = big(&mut screen);
    insta::assert_snapshot!("magi_standby", frame);
}

/// The sample's apps, as many as `count` (copies of them past five).
fn apps(screen: &mut Screen, count: usize) {
    let controller = &mut screen.controller;
    controller.apps.truncate(count);
    controller.states.truncate(count);
    while controller.apps.len() < count {
        let at = controller.apps.len();
        let mut app = controller.apps[at % 5].clone();
        (app.key, app.name) = (format!("{}{at}", app.key), format!("{} {at}", app.name));
        controller.states.push(lazyrunner_core::run::app::AppState::new(&app.key));
        controller.apps.push(app);
    }
}

fn by_app(label: &str, count: usize) -> Screen {
    let mut screen = magi_on(label);
    with_suites(&mut screen);
    apps(&mut screen, count);
    up(&mut screen, &(0..count).collect::<Vec<_>>());
    screen.press("m");
    assert_eq!(screen.ui.magi.deal, magi::verdict::Deal::Apps);
    screen
}

#[tokio::test]
async fn screen_a_by_app_three() {
    let mut screen = by_app("magi-apps-3", 3);
    let frame = big(&mut screen);
    insta::assert_snapshot!("magi_apps_3", frame);
}

#[tokio::test]
async fn screen_a_by_app_five() {
    let mut screen = by_app("magi-apps-5", 5);
    let frame = big(&mut screen);
    assert!(frame.contains("4 OF 5"), "the verdict counts apps: {frame}");
    insta::assert_snapshot!("magi_apps_5", frame);
}

#[tokio::test]
async fn screen_a_by_app_eight() {
    let mut screen = by_app("magi-apps-8", 8);
    let frame = big(&mut screen);
    assert!(frame.contains("SHOP 7") && frame.contains("AGAINST · BACKEND"), "clusters by side: {frame}");
    insta::assert_snapshot!("magi_apps_8", frame);
}

#[tokio::test]
async fn screen_b_mid_run_with_a_failure() {
    let mut screen = fixture_defense();
    let frame = big(&mut screen);
    assert!(frame.contains(labels::PROTECT) && frame.contains("Orders.Tests"), "{frame}");
    insta::assert_snapshot!("magi_defense", frame);
}

#[tokio::test]
async fn compact_below_100_by_30_and_a_line_below_60_by_16() {
    let mut screen = rejected("magi-compact");
    let compact = screen.render(80, 24);
    assert!(compact.contains(labels::CASPER) && compact.contains("REJECTED"), "{compact}");
    insta::assert_snapshot!("magi_compact", compact);
    let small = screen.render(59, 20);
    assert!(small.contains(labels::TOO_SMALL), "{small}");
    insta::assert_snapshot!("magi_too_small", small);
}

#[tokio::test]
async fn without_colours_the_red_and_the_pale_blue_still_show() {
    let mut screen = rejected("magi-no-color");
    screen.ui.theme = Theme::no_color();
    let frame = big(&mut screen);
    assert!(frame.contains('▒'), "the mosaic struck through: {frame}");
    insta::assert_snapshot!("magi_no_color", frame);
}
