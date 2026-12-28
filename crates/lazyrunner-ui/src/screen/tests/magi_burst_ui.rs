//! A burst in NERV mode, as 出力試験 · OUTPUT TEST: the figures in tiles, shots between two walls, the answers' times
//! as columns with the percentiles' limit lines, and the plate that approves or rejects it - every figure of the plain
//! screen kept, no plate with nothing to compare it with, nothing flying or stamping with reduced motion.

use std::time::{Duration, Instant};

use lazyrunner_core::run::burst_figures::{Latency, Outcome};
use lazyrunner_core::run::burst_summary::Summary;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Color;
use serde_json::json;

use super::super::burst_motion::Dot;
use super::super::burst_paint::animating;
use super::super::magi::canvas::{Palette, Rgb};
use super::super::magi::labels::Labels;
use super::super::magi::screens::burst::trail;
use super::super::theme::Theme;
use super::Screen;
use super::burst_ui::{finish, opened, opened_with, run, serve, shown as over, summary, with_another};
use super::magi_screens_ui::{nerv, no_new_pixels, shown};

const LARGE: (u16, u16) = (170, 44);
const MIDDLE: (u16, u16) = (120, 35);
const SMALL: (u16, u16) = (80, 24);
const PATIENCE: Duration = Duration::from_secs(20);

/// A burst that's over, its p95 182 ms: 12% faster than the baseline, slower than the last one.
fn faster(label: &str) -> Screen {
    let mut screen = opened(label, serve(Some(200)));
    screen.press("b Enter");
    finish(&mut screen);
    screen.controller.log.clear();
    over(&mut screen, summary(3, 182.0, 0), Some(&summary(1, 207.0, 0)), Some(&summary(2, 150.0, 0)));
    screen
}

fn dressed(screen: &mut Screen, (width, height): (u16, u16)) -> String {
    nerv(screen, false);
    let plain = screen.render(width, height);
    assert!(!plain.contains("OUTPUT TEST") && !plain.contains("APPROVED") && plain.contains("Burst"), "{plain}");
    nerv(screen, true);
    let frame = screen.render(width, height);
    no_new_pixels(&plain, &frame);
    frame
}

fn cells(screen: &mut Screen, (width, height): (u16, u16)) -> ratatui::buffer::Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| super::super::draw(frame, &mut screen.ui, &screen.controller)).unwrap();
    terminal.backend().buffer().clone()
}

#[tokio::test]
async fn a_burst_that_did_better_is_approved_with_every_figure_kept() {
    let mut screen = faster("nerv-burst-large");
    let frame = dressed(&mut screen, LARGE);
    for said in ["出力試験 · OUTPUT TEST", "承認 · APPROVED", "║ 12% FASTER", "┌ RATE ", "┌ IN FLIGHT "] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    for kept in [
        "GET /api/orders/43",
        "200 requests, 10 at once",
        "109/s",
        "61 ms",
        "182 ms",
        "273 ms",
        "293 ms",
        "0 of 200",
        "200 ×200",
        "p95 182 ms · 12% faster than the baseline",
        "p95 182 ms · 21% slower than the last burst",
        "290 → 290",
        "CPU 34%, 61% at most",
        "│p50",
        "╎p95",
        "║p99",
    ] {
        assert!(frame.contains(kept), "{kept}: {frame}");
    }
    insta::assert_snapshot!("nerv_burst", frame);
    insta::assert_snapshot!("nerv_burst_120", dressed(&mut screen, MIDDLE));
    let small = dressed(&mut screen, SMALL);
    assert!(small.contains(&shown("承認 APPROVED   p95 182 ms")) && small.contains("max 293 ms"), "{small}");
    insta::assert_snapshot!("nerv_burst_80", small);
    for (width, height) in [(60, 15), (40, 10), (100, 28), (250, 60), (170, 20)] {
        let frame = screen.render(width, height);
        assert!(frame.contains("p95 182 ms") || width < 60, "{width}x{height}: {frame}");
    }
}

#[tokio::test]
async fn a_slower_burst_or_one_that_fails_more_is_rejected_and_the_same_is_approved() {
    let mut screen = faster("nerv-burst-worse");
    nerv(&mut screen, true);
    let last = summary(2, 150.0, 0);
    let mut plate = |now: Summary, before: Option<&Summary>| {
        over(&mut screen, now, None, before);
        screen.render(LARGE.0, LARGE.1)
    };
    let slower = plate(summary(3, 182.0, 0), Some(&last));
    assert!(slower.contains(&shown("否決 · REJECTED")) && slower.contains("║ 21% SLOWER"), "{slower}");
    let failing = plate(summary(3, 90.0, 30), Some(&last));
    assert!(failing.contains(&shown("否決 · REJECTED")) && failing.contains("║ ERRORS 15%, WERE 0%"), "{failing}");
    assert!(failing.contains("30 of 200") && !failing.contains("FASTER"), "quick to fail isn't faster: {failing}");
    let same = plate(summary(3, 152.0, 0), Some(&last));
    assert!(same.contains(&shown("承認 · APPROVED")) && same.contains("║ THE SAME"), "{same}");
    let first = plate(summary(3, 152.0, 0), None);
    assert!(first.contains("The first burst of this endpoint here") && !first.contains('╔'), "{first}");
}

#[tokio::test]
async fn against_another_worktree_the_plate_says_its_about_the_burst_here() {
    let mut screen = opened("nerv-burst-there", serve(Some(200)));
    with_another(&mut screen, serve(Some(200)));
    screen.press("b Enter");
    finish(&mut screen);
    screen.press("C");
    finish(&mut screen);
    nerv(&mut screen, true);
    let mut plate = |now: Summary| {
        over(&mut screen, now, None, Some(&summary(2, 150.0, 0)));
        screen.render(LARGE.0, LARGE.1)
    };
    let slower = plate(summary(3, 182.0, 0));
    assert!(slower.contains("here: p95 ") && slower.contains("║ 21% SLOWER HERE"), "{slower}");
    let failing = plate(summary(3, 90.0, 30));
    assert!(failing.contains("║ ERRORS 15%, THERE 0%"), "{failing}");
}

#[tokio::test]
async fn a_limit_line_stands_where_its_time_is_on_the_scale() {
    let mut screen = faster("nerv-burst-limits");
    nerv(&mut screen, true);
    let mut at = |p95: f64| {
        let latency = Latency { avg: 60.0, p50: 60.0, p95, p99: 450.0, max: 460.0 };
        let now = Summary { latency: Some(latency), ..summary(3, 182.0, 0) };
        over(&mut screen, now, None, None);
        let frame = screen.render(LARGE.0, LARGE.1);
        let named = frame.lines().position(|line| line.contains("╎p95")).unwrap_or_else(|| panic!("{frame}"));
        let place = |line: &str| line.chars().position(|c| c == '╎');
        let lines: Vec<&str> = frame.lines().collect();
        assert_eq!(place(lines[named]), place(lines[named + 1]), "its name over it: {frame}");
        place(lines[named]).unwrap()
    };
    let (early, late, next) = (at(155.0), at(195.0), at(205.0));
    assert!(early + 5 < late && late < next, "one bucket, 150 to 200 ms, and the one after: {early} {late} {next}");
}

/// A burst under way whose answers never come, once every request of it is out.
fn flying(label: &str, settings: serde_json::Value) -> Screen {
    let mut screen = opened_with(label, serve(None), settings);
    nerv(&mut screen, true);
    screen.ui.motion.enabled = true;
    screen.press("b Enter");
    let started = Instant::now();
    while run(&mut screen).figures.in_flight < 10 {
        assert!(started.elapsed() < PATIENCE, "they never went out");
        screen.render(LARGE.0, LARGE.1);
    }
    screen.ui.now += Duration::from_secs(1);
    screen
}

#[tokio::test]
async fn shots_wait_at_the_app_s_wall_and_none_fly_with_reduced_motion() {
    let mut screen = flying("nerv-burst-flight", json!({}));
    std::thread::sleep(Duration::from_millis(150));
    let frame = screen.render(LARGE.0, LARGE.1);
    assert!(frame.contains("●║") && frame.contains("ORDERS") && !frame.contains('•'), "{frame}");
    assert!(frame.contains("0 of 0") && frame.contains(" –"), "nothing answered yet: {frame}");
    assert!(!frame.contains('╔') && !frame.contains("│p50"), "nor to judge: {frame}");

    assert!(animating(&screen.ui), "every frame is drawn");
    for (width, height) in [MIDDLE, SMALL, (60, 15)] {
        assert!(screen.render(width, height).contains("in flight") || width == MIDDLE.0);
    }
    let mut still = flying("nerv-burst-still", json!({ "reducedMotion": true }));
    let frame = still.render(LARGE.0, LARGE.1);
    assert!(
        !frame.contains("●║") && !frame.contains("ORDERS") && !animating(&still.ui) && frame.contains("IN FLIGHT"),
        "{frame}"
    );
}

#[tokio::test]
async fn a_shot_trails_a_line_behind_it_out_and_back_but_not_while_it_waits() {
    const NONE: [usize; 0] = [];
    let mut screen = opened("nerv-burst-trail", 1);
    let dot = |at: f64, answer: Option<u16>| Dot { at, answer: answer.map(Outcome::Answered), waited: Duration::ZERO };
    let room = 20;
    assert_eq!(trail(&screen.ui, &dot(0.5, None), (10, room)), NONE, "only in NERV mode");
    nerv(&mut screen, true);
    assert_eq!(trail(&screen.ui, &dot(0.5, None), (10, room)), [9, 8], "on its way out");
    assert_eq!(trail(&screen.ui, &dot(0.5, Some(200)), (10, room)), [11, 12], "on its way back");
    assert_eq!(trail(&screen.ui, &dot(0.0, None), (0, room)), NONE, "just out");
    assert_eq!(trail(&screen.ui, &dot(1.0, None), (19, room)), NONE, "waiting at the app");
    assert_eq!(trail(&screen.ui, &dot(1.0, Some(200)), (19, room)), NONE, "just answered");
}

#[tokio::test]
async fn the_plate_stamps_in_once_and_stands_at_once_with_reduced_motion() {
    let mut screen = faster("nerv-burst-stamp");
    nerv(&mut screen, true);
    screen.ui.motion.enabled = true;
    screen.render(LARGE.0, LARGE.1);
    screen.ui.now += Duration::from_secs(2);
    over(&mut screen, summary(3, 182.0, 0), None, Some(&summary(2, 150.0, 0)));
    let wide = |frame: &str| frame.lines().find(|line| line.contains('╔')).unwrap().matches('═').count();
    let left = |frame: &str| frame.lines().find_map(|line| line.chars().position(|c| c == '╔')).unwrap();
    let stamping = screen.render(LARGE.0, LARGE.1);
    assert!(animating(&screen.ui));
    screen.ui.now += Duration::from_millis(50);
    for width in 98..106 {
        screen.render(width, MIDDLE.1);
    }
    let shaking = screen.render(LARGE.0, LARGE.1);
    screen.ui.now += Duration::from_secs(1);
    screen.render(LARGE.0, LARGE.1);
    screen.ui.now += Duration::from_secs(1);
    let settled = screen.render(LARGE.0, LARGE.1);
    assert!(wide(&stamping) > wide(&settled) && !animating(&screen.ui), "{stamping}{settled}");
    assert_ne!(left(&shaking), left(&settled), "a refused one shakes: {shaking}");

    screen.controller.config["reducedMotion"] = json!(true);
    over(&mut screen, summary(3, 182.0, 0), None, Some(&summary(2, 150.0, 0)));
    let still = screen.render(LARGE.0, LARGE.1);
    assert!(!animating(&screen.ui));
    assert_eq!(wide(&still), wide(&settled));
}

#[tokio::test]
async fn english_no_color_and_a_light_theme() {
    let mut screen = faster("nerv-burst-colours");
    nerv(&mut screen, true);
    screen.ui.set_theme("rei");
    let palette = Palette::of(&screen.ui.theme);
    let drawn = cells(&mut screen, LARGE);
    let wears = |(r, g, b): Rgb| drawn.content.iter().any(|cell| cell.fg == Color::Rgb(r, g, b));
    assert!(wears(palette.accent) && wears(palette.accent_dim) && wears(palette.good), "in rei's");
    assert!(!wears(Palette::MAGI.accent) && !wears(Palette::MAGI.good), "never MAGI's own");
    screen.ui.magi.labels = Some(Labels { english: true });
    let english = screen.render(LARGE.0, LARGE.1);
    assert!(english.contains(" OUTPUT TEST   GET") && english.contains("║ APPROVED"), "{english}");
    assert!(!english.contains('出') && !english.contains('承'), "{english}");
    screen.ui.theme = Theme::no_color();
    let drawn = cells(&mut screen, LARGE);
    assert!(drawn.content.iter().all(|cell| !matches!(cell.fg, Color::Rgb(..))));
    let text = crate::dump::text(&drawn);
    assert!(text.contains("║ APPROVED") && text.contains("╎p95") && text.contains('┃'), "{text}");
}
