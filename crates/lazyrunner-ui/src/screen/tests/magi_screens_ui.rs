//! The screens outside MAGI in NERV mode: the requests' harmonics, plates and strip; the problems' contamination meter
//! and plates; the stack map as an operation map; the health as life support - only while NERV mode is on, every
//! figure kept, no pixel drawn that the screen didn't have, English alone when asked, and still with reduced motion.

use std::time::{Duration, Instant};

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::health::Metric;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use serde_json::json;
use unicode_width::UnicodeWidthChar;

use super::super::Overlay;
use super::super::magi::{self, labels::Labels};
use super::{SIZE, Screen, fail, screen, with_requests};

const NARROW: (u16, u16) = (80, SIZE.1);

/// `text` as a frame shows it: each wide character followed by the blank of its second cell.
fn shown(text: &str) -> String {
    let text: String =
        text.chars().flat_map(|c| if c.width().unwrap_or(1) > 1 { vec![c, ' '] } else { vec![c] }).collect();
    text.trim_end().to_string()
}

fn nerv(screen: &mut Screen, on: bool) {
    screen.ui.magi.nerv.on = on;
}

/// The block elements and sextants in a frame: the pixels.
fn pixels(frame: &str) -> Vec<char> {
    let mut found: Vec<char> = frame
        .chars()
        .filter(|c| ('\u{2580}'..='\u{259F}').contains(c) || ('\u{1FB00}'..='\u{1FB3B}').contains(c))
        .collect();
    found.sort_unstable();
    found
}

/// NERV mode draws no pixel the screen didn't have: its block cells are some of the plain frame's, never more.
fn no_new_pixels(plain: &str, dressed: &str) {
    let (mut had, drawn) = (pixels(plain), pixels(dressed));
    for pixel in &drawn {
        let Some(at) = had.iter().position(|each| each == pixel) else {
            panic!("NERV mode drew {pixel:?} ({:X}) the screen didn't have:\n{dressed}", u32::from(*pixel));
        };
        had.remove(at);
    }
}

/// The frame plain and in NERV mode, at the screen's size and 80 columns.
fn both(screen: &mut Screen) -> (String, String, String) {
    nerv(screen, false);
    let plain = screen.frame();
    nerv(screen, true);
    let dressed = screen.frame();
    no_new_pixels(&plain, &dressed);
    nerv(screen, false);
    let plain_narrow = screen.render(NARROW.0, NARROW.1);
    nerv(screen, true);
    let narrow = screen.render(NARROW.0, NARROW.1);
    no_new_pixels(&plain_narrow, &narrow);
    (plain, dressed, narrow)
}

/// The sample's requests, ended a few seconds apart up to two seconds ago: Billing's 500 among them.
fn served(screen: &mut Screen) {
    with_requests(screen);
    let now = screen.ui.now;
    for (back, request) in screen.controller.requests.items.iter_mut().rev().enumerate() {
        request.ended = Some(now - Duration::from_secs(2 + back as u64 * 5));
    }
}

fn requests() -> Screen {
    requests_with(json!({}))
}

fn requests_with(config: serde_json::Value) -> Screen {
    let mut screen = screen("nerv-requests", config);
    served(&mut screen);
    screen.press("H");
    screen
}

#[tokio::test]
async fn the_requests_run_as_harmonics_with_plates_and_a_strip_only_in_nerv_mode() {
    let mut screen = requests();
    let (plain, frame, narrow) = both(&mut screen);
    assert!(!plain.contains("HARMONICS") && !plain.contains("危険"), "{plain}");
    for said in ["通信記録 · REQUESTS", "高調波 · HARMONICS", "異常 · ABNORMAL", "危険 DANGER", "╔", "║", "╚"]
    {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    assert!(frame.contains("NORMAL") && frame.contains("ORDERS") && frame.contains("BILLING"), "{frame}");
    let lanes =
        frame.lines().filter(|line| line.contains('│') && line.chars().any(|c| ('\u{2801}'..='\u{28FF}').contains(&c)));
    assert_eq!(lanes.count(), 4, "two lanes of two rows: {frame}");
    for row in ["/api/orders/43", "/api/invoices/7", "/api/orders/42", "4 shown · 1 error · avg 400 ms"] {
        assert!(frame.contains(row) && narrow.contains(row), "every row stays - {row}: {frame}");
    }
    insta::assert_snapshot!("nerv_requests", frame);
    insta::assert_snapshot!("nerv_requests_80", narrow);
}

#[tokio::test]
async fn a_short_screen_keeps_one_row_a_lane_then_none() {
    let mut screen = requests();
    nerv(&mut screen, true);
    let braille =
        |frame: &str| frame.lines().filter(|line| line.chars().any(|c| ('\u{2801}'..='\u{28FF}').contains(&c))).count();
    let short = screen.render(SIZE.0, 26);
    assert!(short.contains(&shown("高調波")), "{short}");
    assert_eq!(braille(&short), 2, "a row a lane: {short}");
    let tiny = screen.render(SIZE.0, 22);
    assert!(!tiny.contains(&shown("高調波")), "{tiny}");
}

#[tokio::test]
async fn the_harmonics_run_every_frame_but_never_with_reduced_motion() {
    let mut screen = requests();
    nerv(&mut screen, true);
    screen.ui.motion.enabled = true;
    assert!(magi::animating(&screen.ui, &screen.controller));
    let first = screen.frame();
    screen.ui.now += Duration::from_millis(250);
    assert_ne!(first, screen.frame(), "the waves run on");
    let mut screen = requests_with(json!({ "reducedMotion": true }));
    nerv(&mut screen, true);
    screen.ui.motion.enabled = true;
    let still = screen.frame();
    assert!(!magi::animating(&screen.ui, &screen.controller));
    screen.ui.now += Duration::from_millis(250);
    assert_eq!(still, screen.frame());
}

#[tokio::test]
async fn english_alone_when_asked() {
    let mut screen = requests();
    nerv(&mut screen, true);
    screen.ui.magi.labels = Some(Labels { english: true });
    let frame = screen.frame();
    assert!(frame.contains("HARMONICS") && frame.contains("ABNORMAL") && frame.contains(" DANGER"), "{frame}");
    assert!(
        !frame.contains('高') && !frame.contains('危') && !frame.contains('異') && !frame.contains('通'),
        "{frame}"
    );
}

#[tokio::test]
async fn nerv_mode_comes_to_the_screens_from_magi_and_leaves_with_it() {
    let mut screen = screen("nerv-screens", json!({}));
    served(&mut screen);
    screen.press("Alt+3 q H");
    assert!(screen.ui.magi.nerv.on && matches!(screen.ui.overlay, Some(Overlay::Requests(_))));
    assert!(screen.frame().contains(&shown("高調波")));
    screen.ui.magi.nerv = magi::nerv::Nerv::default();
    assert!(!screen.frame().contains(&shown("高調波")));
}

fn problems() -> Screen {
    let mut screen = screen("nerv-problems", json!({}));
    for (app, id) in [(0, 7), (0, 8), (1, 9)] {
        fail(&mut screen, app, id);
    }
    let at = screen.ui.now;
    screen.controller.states[1].output.push_hued("warn: a slow query", Some(Hue::Yellow), at);
    screen.controller.states[2].output.push_hued("warn: a slow page", Some(Hue::Yellow), at);
    screen.press("E");
    screen
}

#[tokio::test]
async fn the_problems_rise_past_the_border_line_with_plates_and_a_damage_report() {
    let mut screen = problems();
    let (plain, frame, narrow) = both(&mut screen);
    assert!(!plain.contains("BORDER LINE"), "{plain}");
    for said in [
        "汚染警報 · PROBLEMS",
        "汚染度 · CONTAMINATION",
        "BORDER LINE",
        "危険 DANGER",
        "注意 CAUTION",
        "被害報告 · DAMAGE REPORT",
    ] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    assert!(frame.contains('╂'), "an app with errors crosses the line: {frame}");
    assert!(frame.contains("fail: Api.Orders[9]") && frame.contains("warn: a slow query"), "{frame}");
    insta::assert_snapshot!("nerv_problems", frame);
    insta::assert_snapshot!("nerv_problems_80", narrow);
}

#[tokio::test]
async fn a_new_problem_marches_the_border_line_for_a_moment() {
    let mut screen = problems();
    nerv(&mut screen, true);
    screen.ui.motion.enabled = true;
    screen.frame();
    screen.ui.now += Duration::from_secs(1);
    let at = screen.ui.now;
    screen.controller.states[0].output.push_hued("fail: the disk is full", Some(Hue::Red), at);
    screen.frame();
    screen.ui.now += Duration::from_millis(100);
    assert!(magi::animating(&screen.ui, &screen.controller), "marching");
    screen.ui.now += Duration::from_secs(2);
    assert!(!magi::animating(&screen.ui, &screen.controller), "then still");
}

fn map() -> Screen {
    use lazyrunner_core::run::calls::Call;
    let mut screen = screen("nerv-map", json!({}));
    let now = Instant::now();
    let call = |path: &str, ms: Option<f64>, status: Option<u16>| Call {
        from: "orders".into(),
        method: "GET".into(),
        url: format!("http://localhost:47202{path}"),
        at: now,
        ms,
        status,
    };
    let calls = vec![
        call("/api/invoices", Some(12.0), Some(200)),
        call("/api/invoices", Some(48.0), Some(200)),
        call("/api/tax", None, None),
    ];
    screen.controller.calls.add(calls, now);
    let shop = screen.controller.apps.iter().position(|app| app.key == "shop").expect("the sample's shop");
    screen.controller.apps[shop].depends_on = vec!["orders".into()];
    screen.running();
    screen.press("K");
    screen
}

#[tokio::test]
async fn the_stack_map_becomes_an_operation_map() {
    let mut screen = map();
    let (plain, frame, narrow) = both(&mut screen);
    assert!(!plain.contains('╳') && !plain.contains('═'), "{plain}");
    for said in ["作戦行動予想図 · OPERATION MAP", "補給線 · SUPPLY LINES", "EXTERNAL", "ORDERS", "BILLING"]
    {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    assert!(frame.contains("═3/min═") && frame.contains('╳') && frame.contains('╱') && frame.contains('┼'), "{frame}");
    assert!(frame.contains("Orders → Billing") && frame.contains("p95 48 ms") && frame.contains("1 failed"), "{frame}");
    insta::assert_snapshot!("nerv_map", frame);
    insta::assert_snapshot!("nerv_map_80", narrow);
}

fn health() -> Screen {
    let mut screen = screen("nerv-health", json!({}));
    screen.running();
    let state = &mut screen.controller.states[0];
    (state.memory_mb, state.cpu) = (Some(3000.0), Some(12.0));
    for at in 0..30 {
        state.memory_history.push_back(1800.0 + at as f32 * 40.0);
        state.cpu_history.push_back(10.0 + (at % 5) as f32);
    }
    let now = screen.ui.now;
    screen.controller.health.step("orders", Metric::Memory, Some((3000.0, 2048.0)), now - Duration::from_secs(90));
    screen.controller.health.step("orders", Metric::Memory, Some((3000.0, 2048.0)), now - Duration::from_secs(30));
    screen.press("K Tab Tab");
    screen
}

#[tokio::test]
async fn the_health_reads_as_life_support() {
    let mut screen = health();
    let (plain, frame, narrow) = both(&mut screen);
    assert!(!plain.contains("UNIT ·"), "{plain}");
    for said in [
        "生命維持 · LIFE SUPPORT",
        "UNIT · ORDERS",
        "EXTERNAL",
        "目標 · TARGETS · Orders",
        "否決",
        "承認",
        "╱╱╱ 警告 · WARNING ╱╱╱",
    ] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    assert!(frame.contains("┃") && frame.contains("╎") && frame.contains("2.9 GB of 16.0 GB"), "the gauges: {frame}");
    assert!(frame.contains("memory 3000 MB for 1m30s (a)"), "the alert on its card: {frame}");
    let tall = screen.render(SIZE.0, 70);
    assert!(tall.contains("LCL PLANT · LOCKED"), "a stopped unit: {tall}");
    insta::assert_snapshot!("nerv_health", frame);
    insta::assert_snapshot!("nerv_health_80", narrow);
}

/// How long a frame of each screen takes at 200 × 60, moving, with NERV mode off and on.
#[tokio::test]
#[ignore = "a measurement: cargo test --release -p lazyrunner-ui nerv_frame_time -- --ignored --nocapture"]
async fn nerv_frame_time() {
    const FRAMES: u32 = 200;
    let time = |screen: &mut Screen, on: bool| {
        nerv(screen, on);
        screen.ui.motion.enabled = true;
        let mut terminal = Terminal::new(TestBackend::new(200, 60)).unwrap();
        terminal.draw(|frame| super::super::draw(frame, &mut screen.ui, &screen.controller)).unwrap();
        let started = Instant::now();
        for _ in 0..FRAMES {
            screen.ui.now += Duration::from_millis(16);
            terminal.draw(|frame| super::super::draw(frame, &mut screen.ui, &screen.controller)).unwrap();
        }
        started.elapsed().as_secs_f64() * 1000.0 / f64::from(FRAMES)
    };
    for (name, make) in
        [("requests", requests as fn() -> Screen), ("problems", problems), ("map", map), ("health", health)]
    {
        let (plain, dressed) = (time(&mut make(), false), time(&mut make(), true));
        println!("{name}: {plain:.3} ms, in NERV mode {dressed:.3} ms");
    }
}
