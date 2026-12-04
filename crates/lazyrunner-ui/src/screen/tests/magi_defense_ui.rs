//! MAGI's defense screen (screen B): three slanted arm frames whatever they hold, every suite on an arm whatever the
//! Tests list folds, the biggest arm in the main slot, each arm scrolling inside its frame, the hub and the last line
//! naming what `r` runs, the by-app deal finding a suite's app; no half-block pixels on either screen; and how long a
//! frame takes.

use std::time::{Duration, Instant};

use lazyrunner_core::run::app::Status as AppStatus;
use lazyrunner_core::run::suites::{Outcome, Runner, Status as SuiteStatus, Suite, TestResult};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use serde_json::json;

use super::super::magi::verdict::Deal;
use super::super::magi::{self, labels};
use super::super::{Overlay, mouse};
use super::{Screen, screen, with_suites, with_test_history};

const BIG: (u16, u16) = (120, 36);
/// The characters that draw half-block "pixels": none may show on either screen.
const PIXELS: [char; 14] = ['▀', '▄', '▌', '▐', '▖', '▗', '▘', '▝', '▙', '▛', '▜', '▟', '▚', '▞'];

fn pixel(c: char) -> bool {
    PIXELS.contains(&c) || ('\u{1FB00}'..='\u{1FB3B}').contains(&c)
}

fn magi_on(label: &str) -> Screen {
    let mut screen = screen(label, json!({}));
    screen.press("Alt+3");
    screen
}

fn big(screen: &mut Screen) -> String {
    screen.render(BIG.0, BIG.1)
}

fn tested(mut suite: Suite, tests: usize, failed: usize) -> Suite {
    let name = suite.name.clone();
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
    suite.status = if failed > 0 { SuiteStatus::Failed } else { SuiteStatus::Passed };
    suite
}

fn dotnet(name: &str, app: Option<&str>) -> Suite {
    let runner = Runner::Dotnet { project: format!("/work/sample/tests/{name}/{name}.csproj").into() };
    let mut suite = Suite::new(format!("dotnet:{}", name.to_lowercase()), name, runner);
    suite.app = app.map(Into::into);
    tested(suite, 4, 0)
}

fn npm(name: &str) -> Suite {
    let runner = Runner::Npm { dir: "/work/sample/web/shop".into(), vitest: true };
    let mut suite = Suite::new(format!("npm:{}", name.to_lowercase()), name, runner);
    suite.app = Some("shop".into());
    tested(suite, 6, usize::from(name.ends_with('7')))
}

/// Screen B by app over three apps with every suite on Shop: one big arm, two empty.
fn one_big_arm(label: &str) -> Screen {
    let mut screen = magi_on(label);
    let controller = &mut screen.controller;
    controller.apps.truncate(3);
    controller.states.truncate(3);
    controller.suites = Some((0..28).map(|at| npm(&format!("Web{at:02}.spec"))).collect());
    screen.press("m v");
    assert_eq!(screen.ui.magi.deal, Deal::Apps);
    screen
}

/// The suites on each of the two big arms.
const MANY: usize = 60;

/// Screen B by statement with [`MANY`] .NET suites on MELCHIOR and as many frontend ones on BALTHASAR.
fn two_big_arms(label: &str) -> Screen {
    let mut screen = magi_on(label);
    let backend = (0..MANY).map(|at| dotnet(&format!("Service{at:02}.Tests"), Some("orders")));
    let frontend = (0..MANY).map(|at| npm(&format!("Page{at:02}.spec")));
    screen.controller.suites = Some(backend.chain(frontend).collect());
    screen.press("v");
    screen
}

fn empty_rows(frame: &str) -> usize {
    frame.lines().filter(|line| line.contains("— EMPTY")).count()
}

#[tokio::test]
async fn there_are_always_three_slanted_arm_frames_an_empty_one_saying_so() {
    let mut screen = magi_on("magi-b-three");
    with_suites(&mut screen);
    screen.press("v");
    let frame = big(&mut screen);
    for name in [labels::MELCHIOR, labels::BALTHASAR, labels::CASPER] {
        assert!(frame.contains(&format!("{name}-")), "{name}: {frame}");
    }
    assert_eq!(empty_rows(&frame), 1, "CASPER has no suites: {frame}");
    assert!(frame.contains("CASPER-3 · NO SUITES"), "{frame}");
    assert!(!frame.lines().any(|line| line.contains('│') && line.contains("— EMPTY")), "no straight ends");

    screen.press("/ O r d e r s Enter");
    let two = big(&mut screen);
    assert_eq!(empty_rows(&two), 2, "the filter leaves one arm: {two}");
    screen.controller.suites = Some(Vec::new());
    let none = big(&mut screen);
    assert_eq!(empty_rows(&none), 3, "{none}");
    for arm in 0..3 {
        assert!(screen.ui.magi.arms.spans.iter().any(|span| span.arm == arm), "arm {arm} drawn");
    }
}

#[tokio::test]
async fn a_folded_group_still_shows_its_suites_on_the_arms() {
    let mut screen = magi_on("magi-b-folds");
    with_suites(&mut screen);
    screen.press("v z");
    assert!(screen.ui.folds.folded("tests", "backend"), "z folds the Tests list");
    let frame = big(&mut screen);
    for name in ["Orders.Tests", "Billing.Tests", "Shop"] {
        assert!(frame.contains(name), "{name} folded away: {frame}");
    }
    screen.press("j");
    assert!(big(&mut screen).contains("r ▸ Billing.Tests"), "j still steps through the folded suites");
}

#[tokio::test]
async fn the_hub_and_the_last_line_name_what_r_runs_and_j_k_go_in_y_order() {
    let mut screen = magi_on("magi-b-target");
    with_suites(&mut screen);
    screen.press("v");
    let frame = big(&mut screen);
    assert!(frame.contains("r ▸ Orders.Tests") && frame.contains("r RUN Orders.Tests"), "{frame}");
    let picked =
        frame.lines().find(|line| line.contains("Orders.Tests") && line.contains('▸') && !line.contains("r ▸"));
    assert!(picked.is_some(), "a ▸ at the picked row: {frame}");
    screen.press("j");
    assert!(big(&mut screen).contains("r RUN Billing.Tests"));
    screen.press("j");
    assert!(big(&mut screen).contains("r ▸ Shop"), "past the main arm: round to the upper one");
    screen.press("k k");
    assert!(big(&mut screen).contains("r ▸ Orders.Tests"));
    let index = match &screen.ui.overlay {
        Some(Overlay::Tests { index, .. }) => *index,
        _ => usize::MAX,
    };
    assert_eq!(index, 2, "the Tests screen's pick follows: Orders.Tests' row");
}

#[tokio::test]
async fn the_biggest_arm_takes_the_main_slot_and_the_empty_ones_only_their_row() {
    let mut screen = one_big_arm("magi-b-big");
    let frame = big(&mut screen);
    let slots = screen.ui.magi.arms.slots;
    assert_eq!((slots.main, slots.mirrored), (2, false), "SHOP's 28 suites take the main slot, on the right");
    assert_eq!(empty_rows(&frame), 2, "{frame}");
    let rooms = screen.ui.magi.arms.scroll.each_ref().map(|scroll| scroll.room);
    assert_eq!((rooms[0], rooms[1]), (1, 1), "the empty arms: one row each");
    assert!(rooms[2] >= 20, "the big arm: the rest, {rooms:?}");
    let title = frame.lines().find(|line| line.contains("SHOP · 28 SUITES")).unwrap_or("");
    assert!(title.find("SHOP").unwrap_or(0) > title.find('┐').unwrap_or(usize::MAX).min(60), "on the right: {title}");
    insta::assert_snapshot!("magi_defense_one_big_arm", frame);
}

#[tokio::test]
async fn an_arm_scrolls_inside_its_frame_by_its_own_keys_and_the_wheel() {
    let mut screen = two_big_arms("magi-b-scroll");
    let first = big(&mut screen);
    let room = screen.ui.magi.arms.scroll[0].room;
    assert!(room < MANY && first.contains('┃'), "more suites than rows: a scroll mark");
    assert!(first.contains("✓ Service00.Tests") && first.contains("▼"), "{first}");
    screen.press("PageDown");
    let paged = big(&mut screen);
    assert_eq!(screen.ui.magi.arms.scroll[0].shown, room - 2, "a page");
    assert!(paged.contains("▲") && !paged.contains("✓ Service00.Tests"), "{paged}");
    assert_eq!(screen.ui.magi.arms.scroll[0].room, room, "the frame keeps its size");
    screen.press("G");
    let bottom = big(&mut screen);
    assert!(bottom.contains("✓ Service59.Tests") && screen.ui.magi.arms.scroll[0].shown == MANY - room, "{bottom}");
    screen.press("g");
    big(&mut screen);
    assert_eq!(screen.ui.magi.arms.scroll[0].shown, 0);

    let span = *screen.ui.magi.arms.spans.iter().find(|span| span.arm == 1 && span.right > span.left + 4).unwrap();
    mouse::wheel_at(&mut screen.ui, &mut screen.controller, (span.left + 3) as u16, span.y as u16, false);
    big(&mut screen);
    let shown = screen.ui.magi.arms.scroll.each_ref().map(|scroll| scroll.shown);
    assert_eq!((shown[0], shown[1]), (0, 3), "the wheel scrolls the arm under it, each keeps its own");
}

#[tokio::test]
async fn j_keeps_the_pick_a_row_from_either_end_of_its_window() {
    let mut screen = two_big_arms("magi-b-pick");
    big(&mut screen);
    for _ in 0..40 {
        screen.press("j");
        big(&mut screen);
        let arm = screen.ui.magi.arms.picked;
        let scroll = &screen.ui.magi.arms.scroll[arm];
        let stage =
            magi::defense::stage(&screen.ui, &screen.controller, Deal::Statements, screen.ui.now, screen.ui.now);
        let at = stage.arms[arm].lines.iter().position(|line| line.picked).unwrap();
        let row = at as isize - scroll.shown as isize;
        let (room, most) = (scroll.room as isize, scroll.count.saturating_sub(scroll.room));
        assert!(row >= 1 || scroll.shown == 0, "suite {at}: row {row}");
        assert!(row <= room - 2 || scroll.shown == most, "suite {at}: row {row} of {room}");
    }
}

#[tokio::test]
async fn during_a_run_an_arm_follows_its_running_suite_unless_it_was_just_scrolled() {
    let mut screen = two_big_arms("magi-b-follow");
    big(&mut screen);
    screen.press("G");
    big(&mut screen);
    let (slots, bottom) = (screen.ui.magi.arms.slots, screen.ui.magi.arms.scroll[0].shown);
    let now = screen.ui.now;
    let suites = screen.controller.suites.as_mut().unwrap();
    (suites[40].status, suites[40].started) = (SuiteStatus::Running, Some(now));
    big(&mut screen);
    assert_eq!(screen.ui.magi.arms.scroll[0].shown, bottom, "scrolled a moment ago: it stays");
    screen.ui.now += Duration::from_secs(6);
    let following = big(&mut screen);
    assert_eq!(screen.ui.magi.arms.scroll[0].shown, 0, "the running suite sorts to the top and the arm follows it");
    let row = following.lines().find(|line| line.contains("Service40.Tests") && line.contains("RUNNING"));
    assert!(row.is_some(), "{following}");
    screen.controller.suites.as_mut().unwrap()[40].status = SuiteStatus::Passed;
    big(&mut screen);
    assert_eq!(screen.ui.magi.arms.slots, slots, "starting or finishing a run never moves an arm");
}

#[tokio::test]
async fn by_app_a_dotnet_suite_without_an_app_reaches_the_api_it_tests() {
    let mut screen = magi_on("magi-b-apps");
    let controller = &mut screen.controller;
    controller.apps.truncate(3);
    controller.states.truncate(3);
    controller.suites = Some(vec![dotnet("Billing.Tests", None), dotnet("Gateway.Tests", None), npm("Cart.spec")]);
    screen.press("m v");
    let stage = magi::defense::stage(&screen.ui, &screen.controller, Deal::Apps, screen.ui.now, screen.ui.now);
    let names = |arm: usize| stage.arms[arm].lines.iter().map(|line| line.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(1), ["Billing.Tests"], "its project's name: Billing's");
    assert_eq!(names(0), ["Gateway.Tests"], "no match: the first .NET app, not the last arm");
    assert_eq!(names(2), ["Cart.spec"]);
}

/// Every frame worth looking at, on both screens: as they boot, switch, run, scroll and shrink.
fn frames() -> Vec<String> {
    let mut frames = Vec::new();
    let mut screen = magi_on("magi-pixels-a");
    with_suites(&mut screen);
    with_test_history(&mut screen);
    screen.controller.states[2].status = AppStatus::Exited(Some(1));
    for (width, height) in [BIG, (100, 30), (80, 24), (200, 60), (60, 16)] {
        frames.push(screen.render(width, height));
    }
    screen.ui.theme = super::super::theme::Theme::no_color();
    frames.push(big(&mut screen));
    screen.press("m");
    frames.push(big(&mut screen));
    let mut moving = screen_moving("magi-pixels-moving");
    for _ in 0..30 {
        moving.ui.now += Duration::from_millis(50);
        frames.push(big(&mut moving));
    }
    moving.press("v");
    for _ in 0..12 {
        moving.ui.now += Duration::from_millis(40);
        frames.push(big(&mut moving));
    }
    let mut b = two_big_arms("magi-pixels-b");
    for (width, height) in [BIG, (100, 30), (80, 24), (200, 60)] {
        frames.push(b.render(width, height));
    }
    let mut one = one_big_arm("magi-pixels-one");
    frames.push(big(&mut one));
    frames.extend(nerv_frames());
    frames
}

/// NERV mode's own: the title card, a PATTERN banner and the sync ratio over screen B, the doctor's vote, and the
/// columns' header and stripes (the doctor's and the columns' own marks aren't MAGI's drawings).
fn nerv_frames() -> Vec<String> {
    let mut frames = Vec::new();
    let mut titled = screen("magi-pixels-title", json!({}));
    titled.ui.motion.enabled = true;
    titled.press("Alt+3");
    for (width, height) in [BIG, (60, 16), (200, 60)] {
        frames.push(titled.render(width, height));
    }
    let mut b = two_big_arms("magi-pixels-banner");
    b.render(BIG.0, BIG.1);
    for suite in b.controller.suites.iter_mut().flatten() {
        suite.failed += 1;
    }
    for (width, height) in [BIG, (100, 30), (80, 24), (200, 60)] {
        frames.push(b.render(width, height));
    }
    let mut doctor = screen("magi-pixels-doctor", json!({}));
    doctor.press("Alt+3 q");
    let item = |name: &str, status| super::super::checklist::Item { name: name.into(), status, detail: String::new() };
    use lazyrunner_core::run::checks::Status;
    let items = vec![item("git", Status::Ok), item("Ports", Status::Fail), item("Profile", Status::Running)];
    let list = super::super::checklist::Checklist::fixed(items, Vec::new(), "");
    for inner in [60, 96, 140] {
        let rows = magi::doctor::rows(&doctor.ui, &list, inner);
        frames.push(
            rows.iter()
                .map(|row| {
                    row.iter().map(|part| part.text.as_str()).collect::<String>()
                        + "
"
                })
                .collect(),
        );
    }
    for (width, height) in [BIG, (80, 24)] {
        let frame = doctor.render(width, height);
        let ours = |line: &&str| line.contains('╱') || line.contains("A P P S") || line.contains("L O G S");
        frames.push(frame.lines().filter(ours).collect::<Vec<_>>().join(
            "
",
        ));
    }
    frames
}

fn screen_moving(label: &str) -> Screen {
    let mut screen = screen(label, json!({}));
    screen.ui.motion.enabled = true;
    with_suites(&mut screen);
    screen.press("Alt+3");
    screen.ui.magi.moves.title = None;
    screen
}

#[tokio::test]
async fn neither_screen_draws_a_half_block_pixel() {
    for frame in frames() {
        let found: Vec<char> = frame.chars().filter(|c| pixel(*c)).collect();
        assert!(found.is_empty(), "{found:?} in {frame}");
    }
}

/// How long a frame takes at 200 × 60, on screen A with red on it and on screen B mid-run, moving; and the columns
/// with NERV mode off and on.
#[tokio::test]
#[ignore = "a measurement: cargo test --release -p lazyrunner-ui frame_time -- --ignored --nocapture"]
async fn frame_time() {
    const FRAMES: u32 = 200;
    let time = |screen: &mut Screen| {
        let mut terminal = Terminal::new(TestBackend::new(200, 60)).unwrap();
        terminal.draw(|frame| super::super::draw(frame, &mut screen.ui, &screen.controller)).unwrap();
        let started = Instant::now();
        for _ in 0..FRAMES {
            screen.ui.now += Duration::from_millis(16);
            terminal.draw(|frame| super::super::draw(frame, &mut screen.ui, &screen.controller)).unwrap();
        }
        started.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES)
    };
    let mut a = screen_moving("magi-time-a");
    with_test_history(&mut a);
    a.controller.states[2].status = AppStatus::Exited(Some(1));
    let a_ms = time(&mut a);
    let mut b = screen_moving("magi-time-b");
    with_test_history(&mut b);
    let now = b.ui.now;
    let suites = b.controller.suites.as_mut().unwrap();
    (suites[0].status, suites[0].started) = (SuiteStatus::Running, Some(now));
    b.press("v");
    let b_ms = time(&mut b);
    let mut columns = screen("magi-time-columns", json!({}));
    columns.running();
    let columns_ms = time(&mut columns);
    let mut nerv = screen("magi-time-nerv", json!({}));
    nerv.running();
    nerv.press("Alt+3 q");
    let nerv_ms = time(&mut nerv);
    println!("frame time at 200x60: screen A {a_ms:.3} ms, screen B {b_ms:.3} ms");
    println!("the columns: {columns_ms:.3} ms, in NERV mode {nerv_ms:.3} ms");
}
