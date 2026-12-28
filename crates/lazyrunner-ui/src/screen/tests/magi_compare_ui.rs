//! One request compared with another worktree, and a suite's results, in NERV mode: the plate of the endpoints' phase
//! plot - by the same rule as there - and the `║` seam, how many tests are IN PHASE of those both have, every figure,
//! row and key of the plain screens kept, and nothing moving with reduced motion.

use std::time::Duration;

use lazyrunner_core::run::compare_suites::compare;
use lazyrunner_core::run::suites::{Outcome, TestResult};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Color;
use serde_json::json;

use super::super::compare::Stage;
use super::super::compare_suites::Ending;
use super::super::magi::canvas::{Palette, Rgb};
use super::super::magi::labels::Labels;
use super::super::theme::Theme;
use super::super::{compare_paint, compare_suites_paint};
use super::Screen;
use super::compare_suites_ui::{answering, compared, opened as suites, test};
use super::compare_ui::{answered, opened_with, orders, reply, view};
use super::magi_screens_ui::{nerv, no_new_pixels, shown};

const LARGE: (u16, u16) = (170, 44);
const MIDDLE: (u16, u16) = (120, 35);
const SMALL: (u16, u16) = (80, 24);
const OTHERS: [(u16, u16); 6] = [(60, 16), (60, 15), (40, 10), (12, 4), (170, 20), (250, 60)];

/// A request open to compare, before any answer.
fn asked(label: &str) -> Screen {
    let mut screen = opened_with(label, "up", json!({}));
    screen.press("C");
    screen
}

/// The frame in NERV mode; plain, the screen has nothing of it.
fn dressed(screen: &mut Screen, (width, height): (u16, u16)) -> String {
    nerv(screen, false);
    let plain = screen.render(width, height);
    assert!(!plain.contains("PHASE") && plain.contains("Compare "), "{plain}");
    nerv(screen, true);
    let frame = screen.render(width, height);
    no_new_pixels(&plain, &frame);
    frame
}

fn says(frame: &str, all: &[&str]) {
    for said in all {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
}

fn wears(screen: &mut Screen, (r, g, b): Rgb) -> bool {
    let mut terminal = Terminal::new(TestBackend::new(LARGE.0, LARGE.1)).unwrap();
    terminal.draw(|frame| super::super::draw(frame, &mut screen.ui, &screen.controller)).unwrap();
    terminal.backend().buffer().content.iter().any(|cell| cell.fg == Color::Rgb(r, g, b))
}

#[tokio::test]
async fn a_request_s_answers_stand_either_side_of_the_seam_with_the_plate_over_them() {
    let mut screen = asked("nerv-compare");
    orders(&mut screen);
    let frame = dressed(&mut screen, LARGE);
    says(&frame, &["位相差 · PHASE   main ║ sample-fix", "║  位相差 OUT OF PHASE", "GET /api/orders/43 · Orders"]);
    says(&frame, &["4 differences · 2 ignored", "12 ms ✓", "48 ms", "$.total", "12.5", "j k choose", "ignored"]);
    assert!(!frame.contains(['▌', '▐', '█']), "lines only: {frame}");
    let listed = frame.lines().find(|line| line.contains("~ $.total")).unwrap();
    assert!(listed.contains(" ║ 15"), "the seam between the values: {listed}");
    insta::assert_snapshot!("nerv_compare", frame);
    insta::assert_snapshot!("nerv_compare_120", dressed(&mut screen, MIDDLE));
    let small = dressed(&mut screen, SMALL);
    says(&small, &["位相差 OUT OF PHASE", "4 differences · 2 ignored", "$.total"]);
    insta::assert_snapshot!("nerv_compare_80", small);
    for (width, height) in OTHERS {
        screen.render(width, height);
        screen.press("Tab");
        screen.render(width, height);
        screen.press("Tab");
    }
}

#[tokio::test]
async fn the_plate_goes_by_the_rule_the_endpoints_go_by() {
    let mut screen = asked("nerv-compare-states");
    nerv(&mut screen, true);
    let body = json!({ "id": 42 });
    let mut plate = |here: (u16, f64), there: (u16, f64), cut: bool| {
        let mut mine = reply(here.0, here.1, &body);
        mine.cut = cut;
        answered(&mut screen, mine, reply(there.0, there.1, &body));
        screen.render(LARGE.0, LARGE.1)
    };
    let same = plate((200, 10.0), (200, 25.0), false);
    says(&same, &["同相 IN PHASE", "the same", "Status, headers and body are the same."]);
    assert!(!same.contains("SLOWER") && !same.contains(" SAME"), "15 ms more is chance: {same}");
    let slower = plate((200, 480.0), (200, 12.0), false);
    says(&slower, &["位相ずれ DRIFT", "the same", "40.0× SLOWER HERE"]);
    says(&plate((200, 12.0), (200, 480.0), false), &["位相ずれ DRIFT", "40.0× SLOWER THERE"]);
    says(&plate((401, 9.0), (401, 9.0), false), &["判定保留 UNDECIDED", "both answered 401"]);
    says(&plate((200, 9.0), (500, 9.0), false), &["位相差 OUT OF PHASE", "1 difference"]);
    let cut = plate((200, 9.0), (200, 9.0), true);
    says(&cut, &["判定保留 UNDECIDED", "the same as far as compared"]);
}

#[tokio::test]
async fn while_it_waits_its_measured_and_without_an_answer_it_stays_undecided_and_says_why() {
    let mut screen = asked("nerv-compare-lost");
    let asking = dressed(&mut screen, LARGE);
    says(&asking, &["測定中 MEASURING", "asking main, then sample-fix"]);
    view(&mut screen).stage = Stage::Failed("http://localhost:47301: nothing listens there".into());
    let failed = dressed(&mut screen, LARGE);
    says(&failed, &["判定保留 UNDECIDED", "✗ http://localhost:47301: nothing listens there"]);
    assert!(!failed.contains("IN PHASE"), "{failed}");
}

#[tokio::test]
async fn bodies_that_arent_json_and_long_ones_scroll_beside_the_seam() {
    let mut screen = asked("nerv-compare-bodies");
    nerv(&mut screen, true);
    let lines: String = (0..200).map(|at| format!("line {at}\n")).collect();
    let mut plain = reply(200, 9.0, &json!({}));
    plain.body = lines.into_bytes();
    let mut bytes = reply(200, 9.0, &json!({}));
    bytes.body = vec![0, 159, 146, 150];
    answered(&mut screen, plain, bytes);
    screen.press("Tab");
    let top = screen.render(LARGE.0, LARGE.1);
    says(&top, &["line 0", "║ (4 bytes that aren't text)", "位相差 OUT OF PHASE"]);
    screen.press("G");
    let end = screen.render(LARGE.0, LARGE.1);
    assert!(end.contains("line 199") && !end.contains("line 0 "), "{end}");
}

#[tokio::test]
async fn it_is_measured_until_the_halves_meet_and_decided_at_once_with_reduced_motion() {
    let mut screen = asked("nerv-compare-motion");
    nerv(&mut screen, true);
    screen.ui.motion.enabled = true;
    screen.render(LARGE.0, LARGE.1);
    screen.ui.now += Duration::from_secs(1);
    let body = json!({ "id": 42 });
    answered(&mut screen, reply(200, 10.0, &body), reply(200, 11.0, &body));
    says(&screen.render(LARGE.0, LARGE.1), &["測定中 MEASURING"]);
    assert!(compare_paint::animating(&screen.ui));
    screen.ui.now += Duration::from_millis(200);
    let landing = screen.render(LARGE.0, LARGE.1);
    says(&landing, &["同相 IN PHASE"]);
    assert!(compare_paint::animating(&screen.ui), "still lit");
    screen.ui.now += Duration::from_secs(2);
    says(&screen.render(LARGE.0, LARGE.1), &["同相 IN PHASE"]);
    assert!(!compare_paint::animating(&screen.ui));
    screen.controller.config["reducedMotion"] = json!(true);
    answered(&mut screen, reply(200, 10.0, &body), reply(200, 11.0, &body));
    screen.render(LARGE.0, LARGE.1);
    says(&screen.render(LARGE.0, LARGE.1), &["同相 IN PHASE"]);
    assert!(!compare_paint::animating(&screen.ui), "it stands at once");
}

/// The suite's comparison as if these had been its results.
fn found(screen: &mut Screen, here: &[TestResult], there: &[TestResult]) {
    let run = screen.ui.suites_compared.run.as_mut().unwrap();
    run.over.as_mut().unwrap().ending = Ending::Compared(compare(here, there));
}

#[tokio::test]
async fn a_suite_counts_the_tests_with_the_same_result_of_those_both_have() {
    let (mut screen, _other) = compared("nerv-suites");
    let frame = dressed(&mut screen, LARGE);
    says(&frame, &["位相差 · PHASE   main ║ sample-fix", "║  位相差 OUT OF PHASE", "Orders.Tests"]);
    says(
        &frame,
        &["IN PHASE 3/5", "2 fail in one · 2 only in one · 1 much slower in one", "not listed: 1 fail in both"],
    );
    says(&frame, &["PASS IN ONE, FAIL IN THE OTHER", "ONLY IN ONE", "MUCH SLOWER IN ONE", "CartTests.GiftWrap"]);
    insta::assert_snapshot!("nerv_suites", frame);
    insta::assert_snapshot!("nerv_suites_120", dressed(&mut screen, MIDDLE));
    let small = dressed(&mut screen, SMALL);
    says(&small, &["位相差 OUT OF PHASE", "IN PHASE 3/5", "CartTests.Discount"]);
    insta::assert_snapshot!("nerv_suites_80", small);
    screen.press("j Enter");
    let both = dressed(&mut screen, MIDDLE);
    says(&both, &["Orders.Tests.CartTests.Totals", "║ Expected: 15", "位相差 OUT OF PHASE"]);
    assert!(!both.contains(['▌', '▐']), "{both}");
    insta::assert_snapshot!("nerv_suites_both", both);
    for (width, height) in OTHERS {
        screen.render(width, height);
        screen.press("Esc");
        screen.render(width, height);
        screen.press("Enter");
    }
}

#[tokio::test]
async fn a_suite_s_plate_says_what_can_be_said() {
    use Outcome::{Failed, Passed, Skipped};
    let (mut screen, _other) = compared("nerv-suites-states");
    nerv(&mut screen, true);
    let adds = || test("CartTests.Adds", Passed, 5.0);
    let mut plate = |here: &[TestResult], there: &[TestResult]| {
        found(&mut screen, here, there);
        screen.render(LARGE.0, LARGE.1)
    };
    says(&plate(&[adds()], &[adds()]), &["同相 IN PHASE", "IN PHASE 1/1", "nothing differs"]);
    let slow = test("CartTests.Adds", Passed, 900.0);
    says(&plate(&[slow], &[adds()]), &["位相ずれ DRIFT", "IN PHASE 1/1", "1 much slower in one"]);
    let more = plate(&[adds(), test("CartTests.New", Passed, 5.0)], &[adds()]);
    says(&more, &["位相ずれ DRIFT", "IN PHASE 1/1", "1 only in one"]);
    let broken = plate(&[adds(), test("CartTests.New", Failed, 5.0)], &[adds()]);
    says(&broken, &["位相差 OUT OF PHASE", "IN PHASE 1/1"]);
    let skipped =
        plate(&[adds(), test("CartTests.Later", Skipped, 0.0)], &[adds(), test("CartTests.Later", Passed, 5.0)]);
    says(&skipped, &["判定保留 UNDECIDED", "IN PHASE 1/2", "1 skipped in one of them"]);
    let apart = plate(&[adds()], &[test("CartTests.Other", Passed, 5.0)]);
    says(&apart, &["判定保留 UNDECIDED", "IN PHASE –", "2 only in one"]);
}

#[tokio::test]
async fn a_suite_still_running_is_measured_and_a_stopped_one_has_no_plate() {
    let mut screen = suites("nerv-suites-running");
    let _other = answering(&mut screen, lazyrunner_core::testing::other_side::Script::default());
    screen.press("C");
    let frame = dressed(&mut screen, LARGE);
    says(&frame, &["測定中 MEASURING", "main ║ sample-fix", "Esc stops both"]);
    assert!(!frame.contains("IN PHASE"), "{frame}");
    assert!(compare_suites_paint::animating(&screen.ui) == super::super::stack::moving(&screen.ui));
    screen.press("Esc");
    let stopped = dressed(&mut screen, LARGE);
    says(&stopped, &["It was stopped"]);
    assert!(!stopped.contains('╔') && !stopped.contains("MEASURING"), "{stopped}");
}

#[tokio::test]
async fn both_in_english_without_colours_and_in_a_light_theme() {
    let mut request = asked("nerv-compare-colours");
    orders(&mut request);
    let (suite, _other) = compared("nerv-suites-colours");
    for mut screen in [request, suite] {
        nerv(&mut screen, true);
        screen.ui.set_theme("rei");
        let palette = Palette::of(&screen.ui.theme);
        assert!(wears(&mut screen, palette.bad) && wears(&mut screen, palette.accent), "in rei's");
        assert!(!wears(&mut screen, Palette::MAGI.accent), "never MAGI's own");
        screen.ui.magi.labels = Some(Labels { english: true });
        let english = screen.render(LARGE.0, LARGE.1);
        says(&english, &[" PHASE   main ║ sample-fix", "OUT OF PHASE"]);
        assert!(!english.contains(['位', '差', '相']), "{english}");
        screen.ui.theme = Theme::no_color();
        says(&screen.render(LARGE.0, LARGE.1), &["OUT OF PHASE", "║"]);
        assert!(!wears(&mut screen, palette.bad));
    }
}
