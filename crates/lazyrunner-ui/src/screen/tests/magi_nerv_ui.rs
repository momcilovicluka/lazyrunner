//! NERV mode: turning on with MAGI, outliving its screens left by `q`, ending only on them; the episode's title card
//! and a key skipping it alone; screen B's own opening; the PATTERN banner, the sync ratio and the activity limit on
//! screen B; the apps as EVA units, a build told as an activation, the doctor's vote and the columns in NERV's look.

use std::time::Duration;

use lazyrunner_core::run::Event;
use lazyrunner_core::run::app::Status as AppStatus;
use lazyrunner_core::run::checks::Status;
use lazyrunner_core::run::suites::Status as SuiteStatus;
use serde_json::json;
use unicode_width::UnicodeWidthChar;

use super::super::Overlay;
use super::super::checklist::{Checklist, Item};
use super::super::magi::{self, labels, motion, nerv, verdict::Deal};
use super::{Screen, screen, with_suites, with_test_history};

const BIG: (u16, u16) = (120, 36);

/// `text` as a frame shows it: each wide character followed by the blank of its second cell.
fn shown(text: &str) -> String {
    let text: String =
        text.chars().flat_map(|c| if c.width().unwrap_or(1) > 1 { vec![c, ' '] } else { vec![c] }).collect();
    text.trim_end().to_string()
}

fn big(screen: &mut Screen) -> String {
    screen.render(BIG.0, BIG.1)
}

fn up(screen: &mut Screen, apps: &[usize]) {
    for at in apps {
        let state = &mut screen.controller.states[*at];
        state.status = AppStatus::Running;
        state.generation = 1;
        state.up_generation = Some(1);
    }
}

/// NERV mode on over the columns: MAGI opened, then left by `q`.
fn nerv_on(label: &str) -> Screen {
    let mut screen = screen(label, json!({}));
    screen.press("Alt+3 q");
    assert!(screen.ui.magi.nerv.on && !screen.ui.magi.on, "q leaves MAGI, NERV mode stays");
    screen
}

/// Screen B with Orders' suite running `running` seconds.
fn defense(label: &str, running: u64) -> Screen {
    let mut screen = screen(label, json!({}));
    with_suites(&mut screen);
    with_test_history(&mut screen);
    up(&mut screen, &[0, 1]);
    screen.press("Alt+3 v");
    let now = screen.ui.now;
    let orders = &mut screen.controller.suites.as_mut().unwrap()[0];
    (orders.status, orders.started) = (SuiteStatus::Running, Some(now - Duration::from_secs(running)));
    screen
}

#[tokio::test]
async fn nerv_mode_turns_on_with_magi_outlives_q_and_ends_only_on_its_screens() {
    let mut screen = screen("nerv-mode", json!({}));
    let plain = screen.frame();
    assert!(!plain.contains(" MAGI") && !plain.contains("A P P S"), "{plain}");
    screen.press("Alt+3");
    assert!(screen.ui.magi.nerv.on && nerv::mark(&screen.ui).is_none(), "on with MAGI, no mark over it");
    screen.press("q");
    let frame = screen.frame();
    assert!(
        frame.contains(" MAGI") && frame.contains(&shown("A P P S  機体")) && frame.contains(&shown("L O G S  記録")),
        "{frame}"
    );
    assert!(frame.contains("╱╱╱╱"), "the focused title between hazard stripes: {frame}");

    screen.press("Alt+3");
    assert_eq!(magi::showing(&screen.ui), Some(motion::Face::Check), "Alt+3 brings MAGI back");
    assert_eq!(screen.ui.magi.episode, 2);
    screen.press("Esc");
    assert!(!screen.ui.magi.on && !screen.ui.magi.nerv.on, "Esc on screen A ends both");
    assert_eq!(screen.frame(), plain, "the columns as they were");

    screen.press("Alt+3 v Alt+3");
    assert!(!screen.ui.magi.nerv.on, "Alt+3 on screen B ends both");
    screen.press("Alt+3 v Esc");
    assert!(screen.ui.magi.on && screen.ui.magi.nerv.on, "Esc on screen B is the Tests screen's: back to A");
    screen.press("m");
    screen.ui.magi.pick = 0;
    screen.press("Enter");
    assert!(!screen.ui.magi.on && screen.ui.magi.nerv.on, "by app, Enter leaves for its column");
    assert_eq!(screen.ui.magi.deal, Deal::Apps);
}

#[tokio::test]
async fn the_title_card_counts_the_episodes_and_a_key_skips_it_without_doing_what_it_does() {
    let mut screen = screen("nerv-title", json!({}));
    screen.ui.motion.enabled = true;
    screen.press("Alt+3");
    let card = big(&mut screen);
    assert!(card.contains(&shown("第 壱 話")) && magi::animating(&screen.ui, &screen.controller), "{card}");
    insta::assert_snapshot!("nerv_title_card", card);
    screen.press("m");
    assert!(screen.ui.magi.moves.title.is_none() && screen.ui.magi.deal == Deal::Statements, "only skipped");
    assert!(!big(&mut screen).contains(&shown("第 壱 話")));
    screen.ui.now += motion::BOOT;
    big(&mut screen);
    screen.press("Esc");
    screen.ui.now += Duration::from_secs(1);
    screen.press("Alt+3");
    assert!(big(&mut screen).contains(&shown("第 弐 話")), "the next episode");
    screen.ui.now += motion::TITLE;
    assert!(!big(&mut screen).contains(&shown("第 弐 話")) && screen.ui.magi.moves.boot.is_some(), "then the opening");

    let mut still = screen_still("nerv-title-still");
    still.press("Alt+3");
    assert!(!big(&mut still).contains(&shown("第 壱 話")), "no card with reduced motion");
}

fn screen_still(label: &str) -> Screen {
    let mut screen = screen(label, json!({}));
    screen.ui.motion.enabled = true;
    screen.controller.set_setting(lazyrunner_core::config::Toggle::ReducedMotion.key(), json!(true));
    screen.frame();
    screen
}

#[tokio::test]
async fn screen_b_opened_straight_onto_unfolds_in_six_tenths_of_a_second() {
    let mut screen = screen("nerv-opening", json!({}));
    with_suites(&mut screen);
    screen.ui.motion.enabled = true;
    screen.press("T Alt+3 x");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { .. })), "x only skipped the card");
    let start = big(&mut screen);
    assert!(screen.ui.magi.moves.opening.is_some() && !start.contains(labels::REMAINING), "{start}");
    assert!(magi::animating(&screen.ui, &screen.controller));
    screen.ui.now += motion::OPENING / 2;
    let half = big(&mut screen);
    assert_ne!(half, start, "the rings and arms on their way");
    screen.ui.now += motion::OPENING;
    let settled = big(&mut screen);
    assert!(settled.contains(labels::REMAINING) && screen.ui.magi.moves.opening.is_none(), "{settled}");
}

#[tokio::test]
async fn a_suite_newly_failing_raises_pattern_blue_over_screen_b_and_the_sync_ratio_shows_how_it_goes() {
    let mut screen = defense("nerv-blue", 2);
    let before = big(&mut screen);
    assert!(!before.contains("PATTERN BLUE"));
    assert!(
        before.contains("SYNC RATIO") && before.chars().any(|c| ('\u{2801}'..='\u{28FF}').contains(&c)),
        "{before}"
    );
    let lines: Vec<&str> = before.lines().collect();
    let at = lines.iter().position(|line| line.contains("SYNC RATIO")).unwrap_or_default();
    let sync = &lines[at..at + magi::sync::WAVE.1];
    insta::assert_snapshot!("nerv_sync_ratio", sync.join("\n"));
    screen.controller.suites.as_mut().unwrap()[0].failed += 1;
    let frame = big(&mut screen);
    assert!(frame.contains(&shown("パターン青 · PATTERN BLUE")) && frame.contains("Orders.Tests"), "{frame}");
    insta::assert_snapshot!("nerv_pattern_blue", frame);
    screen.ui.now += motion::ALERT;
    assert!(!big(&mut screen).contains("PATTERN BLUE"), "gone after two seconds");
}

#[tokio::test]
async fn past_the_estimate_the_countdown_turns_to_the_activity_limit_and_counts_up() {
    let mut screen = defense("nerv-limit", 60);
    let frame = big(&mut screen);
    assert!(frame.contains(&shown("活動限界 · ACTIVITY LIMIT")) && !frame.contains(labels::REMAINING), "{frame}");
    let corner: Vec<&str> = frame.lines().take(5).collect();
    insta::assert_snapshot!("nerv_activity_limit", corner.join("\n"));
}

/// Orders up, Billing down, Shop crash-looping - the first three apps.
fn evas(label: &str) -> Screen {
    let mut screen = nerv_on(label);
    screen.controller.apps.truncate(3);
    screen.controller.states.truncate(3);
    screen.running();
    up(&mut screen, &[0]);
    screen.controller.states[1].status = AppStatus::Exited(Some(1));
    let key = screen.controller.apps[2].key.clone();
    screen.controller.apps[2].restart_on_crash = true;
    for _ in 0..3 {
        let state = &mut screen.controller.states[2];
        (state.status, state.generation) = (AppStatus::Running, 7);
        let tag = lazyrunner_core::run::Tag::App { key: key.clone(), generation: 7 };
        screen.controller.handle(Event::Exited { tag, code: Some(1) });
    }
    assert!(screen.controller.recovery(&key).is_some_and(|recovery| recovery.held));
    screen
}

#[tokio::test]
async fn the_apps_say_their_power_as_eva_units() {
    let mut screen = evas("nerv-eva");
    let frame = screen.render(150, 32);
    assert!(
        frame.contains("EXTERNAL") && frame.contains("INTERNAL 05:00") && frame.contains(&shown("暴走 · BERSERK")),
        "{frame}"
    );
    insta::assert_snapshot!("nerv_eva_states", frame);
    screen.ui.now += Duration::from_secs(61);
    assert!(screen.render(150, 32).contains("INTERNAL 03:59"), "the battery runs down");
    screen.ui.motion.enabled = true;
    assert!(magi::animating(&screen.ui, &screen.controller), "the clock and BERSERK move");
}

#[tokio::test]
async fn a_build_reads_as_an_activation_in_the_log_and_the_status_line() {
    use lazyrunner_core::run::Tag;
    use lazyrunner_core::run::child::{Child, Spec};
    use lazyrunner_core::run::controller::ToolJob;
    let mut screen = nerv_on("nerv-build");
    let (program, flag, wait) =
        if cfg!(windows) { ("cmd", "/C", "ping -n 30 127.0.0.1 > nul") } else { ("sh", "-c", "sleep 30") };
    let spec = Spec {
        program: program.into(),
        args: vec![flag.into(), wait.into()],
        dir: std::env::temp_dir(),
        env: Vec::new(),
    };
    let key = screen.controller.apps[0].key.clone();
    let (events, _keep) = tokio::sync::mpsc::unbounded_channel();
    let child = Child::spawn(&spec, Tag::Build { key: key.clone(), job: 9 }, events, None).unwrap();
    screen.controller.building = Some(ToolJob {
        key,
        id: 9,
        child,
        started: screen.ui.now,
        lines: Vec::new(),
        done: 0,
        total: 3,
        warnings: 0,
        start_after: false,
        what: "dotnet build",
    });
    nerv::tick(&mut screen.ui, &mut screen.controller);
    assert_eq!(screen.last_log(), "主電源接続 · MAIN POWER CONNECTED · Orders");
    assert!(screen.frame().contains(&shown("主電源接続 · MAIN POWER CONNECTED")), "{}", screen.frame());
    screen.controller.building.as_mut().unwrap().done = 1;
    nerv::tick(&mut screen.ui, &mut screen.controller);
    nerv::tick(&mut screen.ui, &mut screen.controller);
    assert_eq!(screen.last_log(), "起動 · ACTIVATION · Orders", "once");
    drop(screen.controller.building.take());
    screen.controller.last_build_end = Some((9, false));
    nerv::tick(&mut screen.ui, &mut screen.controller);
    assert_eq!(screen.last_log(), "起動失敗 · ACTIVATION FAILED");
    screen.controller.last_build_end = Some((10, true));
    nerv::tick(&mut screen.ui, &mut screen.controller);
    assert_eq!(screen.last_log(), "接続完了 · CONTACT");
    assert!(screen.frame().contains(&shown("接続完了 · CONTACT")));
    screen.ui.now += Duration::from_secs(9);
    let frame = screen.frame();
    let status = frame.lines().find(|line| line.contains(" lazyrunner ")).unwrap_or_default();
    assert!(!status.contains(&shown("接続完了 · CONTACT")), "the status line forgets it: {status}");
}

#[tokio::test]
async fn the_doctor_becomes_the_periodic_check_voted_on_by_the_three_magi() {
    let mut screen = nerv_on("nerv-doctor");
    let item = |name: &str, status, detail: &str| Item { name: name.into(), status, detail: detail.into() };
    let items = vec![
        item("git", Status::Ok, "2.50"),
        item(".NET SDK", Status::Ok, "10.0.100"),
        item("Ports", Status::Fail, "47201 is taken by another app"),
        item("Profile", Status::Ok, "Shop from this repo's lazyrunner.json"),
    ];
    let list = Checklist::fixed(items, Vec::new(), "");
    let votes = magi::doctor::votes(&list);
    assert_eq!(votes, [magi::verdict::Vote::Reject, magi::verdict::Vote::Approve, magi::verdict::Vote::Approve]);
    screen.ui.overlay = Some(Overlay::Checklist(Box::new(list)));
    let frame = screen.render(120, 40);
    assert!(frame.contains(&shown("定期検診 · PERIODIC CHECK")) && frame.contains(&shown("否決")), "{frame}");
    insta::assert_snapshot!("nerv_periodic_check", frame);
}

#[tokio::test]
async fn the_columns_wear_nervs_look_and_nothing_else_changes_once_it_ends() {
    let mut screen = nerv_on("nerv-columns");
    screen.running();
    let frame = screen.frame();
    insta::assert_snapshot!("nerv_columns", frame);
    let mut plain = super::screen("nerv-columns-plain", json!({}));
    plain.running();
    screen.press("Alt+3 Esc");
    assert_eq!(screen.frame(), plain.frame(), "off: not a cell different");
}
