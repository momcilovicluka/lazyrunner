//! MAGI mode: `Alt+3` turning it on over the columns and the Tests screen and off again, the verdict screen's
//! votes by statement and by app, the defense screen with the Tests screen's keys, what stays hidden (the hints, `?`,
//! the palette's list, the key editor until it was opened), what never opens it (a prompt, following the agent), and
//! how it looks: all green, a majority, rejected with the mosaic, deliberating, standby, by app, the defense screen
//! mid-run, the compact layout, too small and without colours.

use std::time::Duration;

use lazyrunner_core::config::Toggle;
use lazyrunner_core::run::app::Status as AppStatus;
use lazyrunner_core::run::suites::{Outcome, Status as SuiteStatus};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::{Buffer, Cell};
use ratatui::style::Color;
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

/// A panel's name as screen A spells it: spaced out.
fn spelled(name: &str) -> String {
    magi::letter_spaced(name)
}

fn big(screen: &mut Screen) -> String {
    screen.render(BIG.0, BIG.1)
}

#[tokio::test]
async fn alt_3_turns_it_on_over_the_columns_and_off_again_and_3_still_focuses_the_third_column() {
    let mut screen = magi_on("magi-toggle");
    assert_eq!(magi::showing(&screen.ui), Some(Face::Check));
    assert!(screen.frame().contains(&spelled(labels::BALTHASAR)), "{}", screen.frame());
    screen.press("Alt+3");
    assert!(!screen.ui.magi.on && magi::showing(&screen.ui).is_none());
    assert!(!screen.frame().contains(&spelled(labels::BALTHASAR)), "the columns again");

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
async fn typing_never_opens_it_but_following_the_agent_does() {
    let mut screen = screen("magi-never", json!({}));
    screen.press("/ Alt+3");
    assert!(!screen.ui.magi.on, "a search being typed");
    screen.press("Esc");
    screen.ui.follow.on = true;
    screen.press("Alt+3");
    assert!(screen.ui.magi.on && screen.ui.magi.nerv.on, "following the agent, its key still works");
    screen.press("Alt+3");
    assert!(!screen.ui.magi.on && !screen.ui.magi.nerv.on, "and turns it off again");
    super::super::keys::run(&mut screen.ui, &mut screen.controller, &Run::Magi);
    assert!(screen.ui.magi.on && screen.ui.follow.on, "as the action, and the agent is still followed");
}

#[tokio::test]
async fn screen_a_leaves_the_keys_it_has_no_use_for_to_the_columns() {
    let mut screen = screen("magi-a-keys", json!({}));
    screen.press("Alt+3 ,");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Settings { .. })), "the settings open over it");
    screen.press("Esc E");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Problems(_))), "and the screens' own letters work");
    assert!(screen.ui.magi.nerv.on, "NERV mode kept");
    screen.press("Esc");
    assert!(screen.ui.magi.on && screen.ui.overlay.is_none(), "back on screen A");
    screen.press("m");
    assert!(screen.ui.overlay.is_none(), "its own keys stay its own");
}

#[tokio::test]
async fn while_it_is_on_the_tests_screen_is_always_its_own_even_after_q() {
    let mut screen = screen("magi-global", json!({}));
    screen.press("Alt+3 q");
    assert_eq!(magi::showing(&screen.ui), None, "q: the columns, MAGI kept");
    screen.press("T");
    assert_eq!(magi::showing(&screen.ui), Some(Face::Defense), "T: its tests screen, not the plain one");
    screen.press("Esc");
    assert_eq!(magi::showing(&screen.ui), None, "back on the columns as they were left");
    screen.press("T Alt+3");
    assert!(!screen.ui.magi.nerv.on && magi::showing(&screen.ui).is_none(), "Alt+3 there turns it all off");
    screen.press("Alt+3");
    assert_eq!(magi::showing(&screen.ui), Some(Face::Defense), "and on again, over the Tests screen");
}

#[tokio::test]
async fn over_any_other_screen_its_key_turns_nerv_mode_on_and_off_right_there() {
    let mut screen = screen("magi-elsewhere", json!({}));
    screen.press("E Alt+3");
    assert!(screen.ui.magi.nerv.on && !screen.ui.magi.on, "on, the screen kept");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Problems(_))));
    screen.press("H Alt+3");
    assert!(!screen.ui.magi.nerv.on && matches!(screen.ui.overlay, Some(Overlay::Requests(_))), "and off again");
}

#[tokio::test]
async fn a_short_screen_leaves_the_panel_at_the_bottom() {
    let mut screen = screen("problems-short", json!({}));
    screen.press("E");
    let shown = screen.render(110, 40);
    let lines: Vec<&str> = shown.lines().collect();
    let panel = lines.iter().position(|line| line.contains("lazyrunner ")).expect("the panel");
    assert!(panel > 30, "the panel sits low, not under the screen's last row:\n{shown}");
}

#[tokio::test]
async fn with_reduced_motion_nothing_moves_else_it_boots_and_a_key_skips_that() {
    let mut screen = screen("magi-motion", json!({}));
    screen.ui.motion.enabled = true;
    screen.press("Alt+3");
    let booting = screen.frame();
    assert!(
        !booting.contains(&spelled(labels::BALTHASAR)) && magi::animating(&screen.ui, &screen.controller),
        "{booting}"
    );
    screen.press("x");
    assert!(screen.ui.magi.moves.title.is_none() && screen.ui.magi.on, "a key skips the title card only");
    assert!(!screen.frame().contains(&spelled(labels::BALTHASAR)) && screen.ui.magi.moves.boot.is_some());
    screen.press("x");
    assert!(screen.ui.magi.moves.boot.is_none() && screen.ui.magi.on, "a key skips the opening only");
    screen.ui.now += Duration::from_secs(2);
    assert!(screen.frame().contains(&spelled(labels::BALTHASAR)));

    screen.press("Alt+3");
    screen.controller.set_setting(Toggle::ReducedMotion.key(), json!(true));
    screen.frame();
    screen.press("Alt+3");
    let still = screen.frame();
    assert!(still.contains(&spelled(labels::BALTHASAR)), "no opening: {still}");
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

/// The frame's cells, colours and all, at `size`.
pub(super) fn buffer(screen: &mut Screen, (width, height): (u16, u16)) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| super::super::draw(frame, &mut screen.ui, &screen.controller)).unwrap();
    terminal.backend().buffer().clone()
}

/// The cells with a background that isn't part of something drawn: blank, and no drawn cell of that background
/// beside them in their row.
fn painted_blanks(buffer: &Buffer) -> Vec<(u16, u16, Color)> {
    let area = buffer.area;
    let mut found = Vec::new();
    for y in 0..area.height {
        let row: Vec<&Cell> = (0..area.width).map(|x| &buffer[(x, y)]).collect();
        for (x, cell) in row.iter().enumerate() {
            if cell.symbol() != " " || cell.bg == Color::Reset {
                continue;
            }
            let drawn = |other: &&&Cell| other.symbol() != " " && other.bg == cell.bg;
            let near = row[x.saturating_sub(40)..(x + 40).min(row.len())].iter().any(|other| drawn(&other));
            if !near {
                found.push((x as u16, y, cell.bg));
            }
        }
    }
    found
}

/// Whether a cell on the screen is in `color`.
fn wears(cells: &Buffer, (r, g, b): magi::canvas::Rgb) -> bool {
    cells.content.iter().any(|cell| cell.fg == Color::Rgb(r, g, b))
}

#[tokio::test]
async fn it_and_nerv_mode_wear_the_theme_s_colours_not_their_own() {
    use magi::canvas::Palette;
    let mut screen = rejected("magi-theme");
    screen.ui.set_theme("evangelion");
    let palette = Palette::of(&screen.ui.theme);
    let cells = buffer(&mut screen, BIG);
    assert!(wears(&cells, palette.accent), "the theme's focus border is the accent");
    assert!(!wears(&cells, Palette::MAGI.accent), "never MAGI's own orange");
    assert_eq!(magi::canvas::worn(), Palette::MAGI, "the frame's palette is put back after it");
    screen.press("q");
    assert!(screen.ui.magi.nerv.on && !screen.ui.magi.on);
    let cells = buffer(&mut screen, BIG);
    assert!(wears(&cells, palette.accent_dim), "NERV's rules in the theme's dim accent");
    assert!(!wears(&cells, Palette::MAGI.accent) && !wears(&cells, Palette::MAGI.accent_dim));
}

#[tokio::test]
async fn nothing_paints_the_empty_space_on_either_screen() {
    let black = Color::Rgb(0, 0, 0);
    let mut screen = rejected("magi-clear");
    for size in [BIG, (100, 30), (80, 24), (59, 20)] {
        let cells = buffer(&mut screen, size);
        assert!(cells.content.iter().all(|cell| cell.bg != black), "{size:?}: a black background");
        assert_eq!(painted_blanks(&cells), [], "{size:?}: screen A");
        assert_eq!(cells[(0, size.1 - 2)].bg, Color::Reset, "{size:?}");
    }
    let mut screen = fixture_running();
    for size in [BIG, (100, 30), (80, 24)] {
        let cells = buffer(&mut screen, size);
        assert!(cells.content.iter().all(|cell| cell.bg != black), "{size:?}: a black background");
        assert_eq!(painted_blanks(&cells), [], "{size:?}: screen B");
    }
}

/// Screen B mid-run: suites running on every arm, some queued, one failed, others passed.
fn fixture_running() -> Screen {
    use lazyrunner_core::run::suites::{Runner, Suite, TestResult};
    let mut screen = magi_on("magi-running");
    with_suites(&mut screen);
    with_test_history(&mut screen);
    up(&mut screen, &[0, 1]);
    let now = screen.ui.now;
    let dotnet = |name: &str| Runner::Dotnet { project: format!("/work/sample/tests/{name}/{name}.csproj").into() };
    let npm = |name: &str| Runner::Npm { dir: format!("/work/sample/web/{name}").into(), vitest: true };
    let suite = |name: &str, runner: Runner, app: &str, tests: usize, failed: usize| {
        let mut suite = Suite::new(format!("sample:{}", name.to_lowercase()), name, runner);
        suite.set_tests(
            (0..tests)
                .map(|at| TestResult {
                    name: format!("{name}.Case{at}"),
                    outcome: if at < failed { Outcome::Failed } else { Outcome::Passed },
                    ms: 20.0,
                    message: String::new(),
                    stack: String::new(),
                })
                .collect(),
        );
        suite.app = Some(app.into());
        suite
    };
    let running = |mut suite: Suite, done: usize, seconds: u64| {
        (suite.status, suite.done, suite.started) =
            (SuiteStatus::Running, done, Some(now - Duration::from_secs(seconds)));
        suite
    };
    let finished = |mut suite: Suite, status, seconds: f64| {
        (suite.status, suite.seconds, suite.finished) = (status, seconds, Some(now - Duration::from_secs(1)));
        suite
    };
    let queued = |mut suite: Suite| {
        suite.status = SuiteStatus::Queued;
        suite
    };
    let added = [
        running(suite("Catalog.Tests", dotnet("Catalog.Tests"), "orders", 40, 0), 17, 6),
        queued(suite("Payments.Tests", dotnet("Payments.Tests"), "billing", 25, 0)),
        finished(suite("Inventory.Tests", dotnet("Inventory.Tests"), "orders", 30, 2), SuiteStatus::Failed, 8.2),
        finished(suite("Accounts.Tests", dotnet("Accounts.Tests"), "billing", 18, 0), SuiteStatus::Passed, 3.1),
        running(suite("Shop.E2E", npm("shop-e2e"), "shop", 12, 0), 3, 4),
        queued(suite("Cart.E2E", npm("cart-e2e"), "shop", 9, 0)),
        finished(suite("Search", npm("search"), "shop", 22, 0), SuiteStatus::Passed, 1.4),
    ];
    let suites = screen.controller.suites.as_mut().unwrap();
    let orders = &mut suites[0];
    (orders.status, orders.done, orders.started) = (SuiteStatus::Running, 1, Some(now - Duration::from_secs(2)));
    suites.extend(added);
    screen.press("v");
    screen
}

#[tokio::test]
async fn screen_b_mid_run_shows_what_runs_each_rows_state_and_the_failures() {
    let mut screen = fixture_running();
    let frame = big(&mut screen);
    assert!(frame.contains("NOW RUNNING") && frame.contains("SUITES 3/8"), "the run's progress: {frame}");
    let rows = |state: &str| frame.lines().filter(|line| line.contains(state)).count();
    assert!(rows("RUNNING") >= 3 && rows("QUEUED") == 2 && rows("PASSED") >= 2, "a state on every row: {frame}");
    let catalog = frame.lines().find(|line| line.contains("Catalog.Tests") && line.contains("RUNNING")).unwrap_or("");
    assert!(catalog.contains('▶') && catalog.contains("17/40") && catalog.contains('╌'), "running: {catalog}");
    let accounts = frame.lines().find(|line| line.contains("Accounts.Tests")).unwrap_or("");
    assert!(accounts.contains('✓') && accounts.contains("18/0/18") && !accounts.contains('╌'), "done: {accounts}");
    assert!(frame.contains("FAILURES 2") && frame.contains("Inventory.Tests · Inventory.Tests.Case0"), "{frame}");
    insta::assert_snapshot!("magi_defense_running", frame);
}

#[tokio::test]
async fn screen_b_spins_and_sweeps_while_suites_run_and_stands_still_with_reduced_motion() {
    let mut screen = fixture_running();
    screen.ui.motion.enabled = true;
    screen.ui.now += Duration::from_secs(1);
    let figures = |frame: String| frame.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect::<String>();
    let first = big(&mut screen);
    screen.ui.now += Duration::from_millis(130);
    assert_ne!(figures(first), figures(big(&mut screen)), "the spinners turn");
    screen.controller.set_setting(Toggle::ReducedMotion.key(), json!(true));
    let still = big(&mut screen);
    screen.ui.now += Duration::from_millis(130);
    assert_eq!(figures(still.clone()), figures(big(&mut screen)), "reduced motion: only the clocks count on");
    assert!(still.contains('▶'), "a fixed mark for running: {still}");
}

#[tokio::test]
async fn a_frame_reads_the_facts_again_only_when_something_changed() {
    let mut screen = rejected("magi-cache");
    big(&mut screen);
    let first = screen.ui.magi.known();
    assert!(first.is_some());
    big(&mut screen);
    assert_eq!(screen.ui.magi.known(), first, "nothing changed: the same facts");
    screen.ui.now += Duration::from_secs(3);
    big(&mut screen);
    assert_eq!(screen.ui.magi.known(), first, "time passing alone changes nothing");
    screen.controller.suites.as_mut().unwrap()[1].failed = 4;
    big(&mut screen);
    assert_ne!(screen.ui.magi.known(), first, "a suite's result changed: read again");
}
