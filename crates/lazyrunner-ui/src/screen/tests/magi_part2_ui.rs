//! The NERV screens sharpened: the shaft's floors as LEVEL gauges and the lift framed by hazard stripes, DANGER · ELEVATOR, while it moves;
//! the health's RESERVE ENERGY REMAINING with its BORDER LINE and the targets as LIFE bars; the most contaminated app's
//! POLLUTED AREA · ALERT; a start under way counting up on the ELAPSED readout; and an app that crashed and stays down
//! MISSING - only while NERV mode is on, every figure kept.

use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Color;

use lazyrunner_core::run::app::Status;
use lazyrunner_core::run::migrations::Run;

use super::super::magi::canvas::Palette;
use super::super::magi::{self, labels::Labels};
use super::super::motion;
use super::magi_screens_ui::{both, crashed, durations, health, masked, migrations, nerv, problems, shown};

#[tokio::test]
async fn the_shaft_s_floors_are_level_gauges() {
    let mut screen = migrations();
    let (plain, frame, narrow) = both(&mut screen);
    let gauge = regex::Regex::new(r"─ LEVEL +\d+ ║").unwrap();
    assert!(!gauge.is_match(&plain), "{plain}");
    assert_eq!(gauge.find_iter(&frame).count(), 3, "a floor a month, its level at the right: {frame}");
    assert!(gauge.is_match(&narrow), "{narrow}");
    assert!(!frame.contains("DANGER"), "only while the lift moves: {frame}");
}

/// The migrations with `u` moving the lift from Orders to Invoices.
fn lifting(reduced: bool) -> super::Screen {
    let mut screen = migrations();
    screen.controller.config["reducedMotion"] = serde_json::json!(reduced);
    let now = screen.ui.now;
    let run = Run {
        from: Some("20260201000000_Orders".into()),
        back: false,
        planned: vec!["20260301000000_Invoices".into()],
        began: vec![now],
        ended: None,
    };
    screen.controller.contexts.as_mut().expect("the fixture's context")[0].run = Some(run);
    screen
}

fn floor(frame: &str) -> String {
    frame.lines().find(|line| line.contains("╚")).unwrap_or_default().to_string()
}

#[tokio::test]
async fn a_moving_lift_is_framed_by_marching_hazard_stripes() {
    let mut screen = lifting(false);
    let (plain, frame, _) = both(&mut screen);
    assert!(!plain.contains("DANGER") && !plain.contains("LEVEL"), "{plain}");
    assert!(floor(&frame).contains(&shown("╝  危険 · DANGER · ELEVATOR")) && floor(&frame).contains('╱'), "{frame}");
    let side = frame.lines().filter(|line| line.contains("LEVEL")).any(|line| line.trim_end().ends_with('╱'));
    assert!(side, "the walls are striped: {frame}");
    assert!(frame.contains("Invoices") && frame.contains("Orders"), "every row stays: {frame}");
    insta::assert_snapshot!("nerv_lift_moving", masked(frame));

    screen.ui.motion.enabled = true;
    screen.frame();
    screen.ui.now += motion::REVEAL + Duration::from_millis(50);
    let first = floor(&screen.frame());
    screen.ui.now += Duration::from_millis(250);
    assert_ne!(first, floor(&screen.frame()), "the stripes march every frame");

    let mut still = lifting(true);
    nerv(&mut still, true);
    still.ui.motion.enabled = true;
    still.frame();
    still.ui.now += motion::REVEAL + Duration::from_millis(50);
    let first = floor(&still.frame());
    still.ui.now += Duration::from_millis(250);
    assert_eq!(first, floor(&still.frame()), "but not with reduced motion");

    still.ui.magi.labels = Some(Labels { english: true });
    let english = floor(&still.frame());
    assert!(english.contains("╝  DANGER · ELEVATOR") && !english.contains(&shown("危険")), "{english}");
}

#[tokio::test]
async fn the_health_reads_its_reserve_energy_and_its_targets_as_life() {
    let mut screen = health();
    let (plain, frame, _) = both(&mut screen);
    assert!(!plain.contains("RESERVE") && !plain.contains("LIFE"), "{plain}");
    for said in ["予備電力 · RESERVE ENERGY REMAINING", "╂", "╂ BORDER LINE"] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    assert!(frame.contains("2.9 GB of 16.0 GB") && frame.contains(&shown("目標")), "every figure stays: {frame}");
    let tall = screen.render(super::SIZE.0, 70);
    for said in ["╌ SAFETY LINE", " p95 5xx mem cpu grw 生命 · LIFE"] {
        assert!(tall.contains(&shown(said)), "the panel ends with the LIFE bars - {said}: {tall}");
    }
    let memory = frame.lines().find(|line| line.contains("2.9 GB of 16.0 GB")).unwrap_or_default();
    assert!(memory.contains("╂") && memory.contains("free · ╂ BORDER LINE"), "crossed, and named: {memory}");
    screen.ui.magi.labels = Some(Labels { english: true });
    let english = screen.frame();
    assert!(english.contains(" RESERVE ENERGY REMAINING") && !english.contains(&shown("予備電力")), "{english}");
}

#[tokio::test]
async fn the_app_with_the_most_errors_is_a_polluted_area() {
    let mut screen = problems();
    let (plain, frame, narrow) = both(&mut screen);
    assert!(!plain.contains("POLLUTED"), "{plain}");
    let alert = shown("▲ 汚染区域 · POLLUTED AREA · ALERT");
    assert!(narrow.contains(&alert), "{narrow}");
    let lines: Vec<&str> = frame.lines().collect();
    let at = lines.iter().position(|line| line.contains(&alert)).unwrap_or_else(|| panic!("{frame}"));
    let name = lines[at - 1].find("ORDERS");
    assert_eq!(lines[at].find('▲'), name, "under the app with the most errors:\n{}\n{}", lines[at - 1], lines[at]);
}

/// The durations with Orders starting for 12 seconds, its start picked.
fn starting() -> super::Screen {
    let mut screen = durations();
    let started = screen.ui.now - Duration::from_secs(12);
    let state = &mut screen.controller.states[0];
    (state.status, state.generation, state.started_at) = (Status::Running, 1, Some(started));
    nerv(&mut screen, true);
    for _ in 0..12 {
        if screen.frame().contains(&shown("経過時間")) {
            break;
        }
        screen.press("j");
    }
    screen
}

#[tokio::test]
async fn a_start_under_way_counts_up_against_its_usual() {
    let mut screen = starting();
    let (plain, frame, _) = both(&mut screen);
    assert!(!plain.contains("ELAPSED"), "{plain}");
    assert!(frame.contains(&shown("経過時間 · ELAPSED")), "{frame}");
    assert!(frame.contains("0 0 : 1 2") && frame.contains("USUAL 00:09"), "12 s against a usual 9: {frame}");
    insta::assert_snapshot!("nerv_elapsed", masked(frame));

    screen.ui.motion.enabled = true;
    assert!(magi::animating(&screen.ui, &screen.controller), "it counts every frame");
    let first = screen.frame();
    screen.ui.now += Duration::from_millis(30);
    assert_ne!(first, screen.frame(), "to the hundredth");
    screen.controller.config["reducedMotion"] = serde_json::json!(true);
    screen.frame();
    assert!(!magi::animating(&screen.ui, &screen.controller), "but never with reduced motion");
    let whole = screen.frame();
    assert!(whole.contains("0 0 : 1 2  ┃"), "whole seconds then: {whole}");

    screen.controller.states[0].up_generation = Some(1);
    assert!(!screen.frame().contains(&shown("経過時間")), "gone once it's up");
}

#[tokio::test]
async fn an_app_that_crashed_and_stays_down_is_missing() {
    let mut screen = crashed();
    let (plain, frame, narrow) = both(&mut screen);
    assert!(!plain.contains("MISSING"), "{plain}");
    assert!(frame.contains(&shown("消失 · ORDERS MISSING")) && narrow.contains("MISSING"), "{frame}");
    assert!(frame.contains("exit 1"), "the crash's row stays: {frame}");
    screen.ui.magi.labels = Some(Labels { english: true });
    assert!(screen.frame().contains(" ORDERS MISSING"), "English alone");
    let state = &mut screen.controller.states[0];
    (state.status, state.started_at) = (Status::Running, Some(Instant::now()));
    assert!(!screen.frame().contains("MISSING"), "not once it's up again");
}

/// A screen's name and how to make it.
type Fixture = (&'static str, fn() -> super::Screen);

#[tokio::test]
async fn the_nerv_screens_wear_a_light_theme_s_colours() {
    let fixtures: [Fixture; 11] = [
        ("health", health),
        ("migrations", migrations),
        ("problems", problems),
        ("durations", durations),
        ("crashes", crashed),
        ("database", super::magi_database_ui::saved),
        ("audit", super::magi_audit_ui::audited),
        ("code map", super::magi_code_ui::coded),
        ("flame", super::magi_code_ui::flamed),
        ("events", super::magi_events_ui::cart),
        ("lint", super::magi_lint_ui::linted),
    ];
    for (name, make) in fixtures {
        let mut screen = make();
        screen.ui.set_theme("rei");
        nerv(&mut screen, true);
        let palette = Palette::of(&screen.ui.theme);
        let mut terminal = Terminal::new(TestBackend::new(super::SIZE.0, super::SIZE.1)).unwrap();
        terminal.draw(|frame| super::super::draw(frame, &mut screen.ui, &screen.controller)).unwrap();
        let cells = terminal.backend().buffer().clone();
        let wears = |(r, g, b): magi::canvas::Rgb| cells.content.iter().any(|cell| cell.fg == Color::Rgb(r, g, b));
        assert!(wears(palette.accent) || wears(palette.accent_dim), "{name}: in rei's accent");
        let own = Palette::MAGI;
        assert!(!wears(own.accent) && !wears(own.accent_dim), "{name}: never MAGI's own orange");
        assert!(cells.content.iter().all(|cell| cell.bg != Color::Rgb(0, 0, 0)), "{name}: no background painted");
    }
}
