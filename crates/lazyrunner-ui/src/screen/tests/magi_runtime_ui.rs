//! A .NET app's runtime in LIFE SUPPORT: its heap in segments, its exceptions in braille, its four readings after the
//! other LIFE bars once they're read, and 枯渇 · STARVING on the card while its thread pool starves - only while NERV
//! mode is on, every figure kept, still with reduced motion.

use std::time::Duration;

use lazyrunner_core::run::health::Metric;
use lazyrunner_core::run::runtime::Reach;
use ratatui::style::Color;
use serde_json::json;

use super::super::magi::labels::Labels;
use super::super::theme::Theme;
use super::magi_screens_ui::{NARROW, both, nerv, shown};
use super::{Screen, runtime_seconds, screen};

const WIDE: (u16, u16) = (170, 44);
const MIDDLE: (u16, u16) = (120, 35);
/// The smallest usual terminal, and one tall enough for the whole panel under the cards.
const SMALL: (u16, u16) = (80, 24);
const TALL: (u16, u16) = (80, 110);
const FIVE: &str = " p95 5xx mem cpu grw 生命 · LIFE";
const NINE: &str = " p95 5xx mem cpu grw tp gc hp ex 生命 · LIFE";

/// Orders' runtime read for a minute, its thread pool's queue rising from `starving_from` on; Billing's refused.
fn runtime(starving_from: usize) -> Screen {
    let mut screen = screen("nerv-runtime", json!({}));
    screen.running();
    screen.controller.states[1].up_generation = Some(1);
    screen.controller.pretend_runtime("orders", Reach::Reading(4100), &runtime_seconds(starving_from));
    screen.controller.pretend_runtime("billing", Reach::Refused(4242), &[]);
    (screen.controller.states[0].memory_mb, screen.controller.states[0].cpu) = (Some(1300.0), Some(12.0));
    screen.press("K Tab Tab");
    screen
}

fn well() -> Screen {
    runtime(usize::MAX)
}

fn starving() -> Screen {
    let mut screen = runtime(50);
    let now = screen.ui.now;
    screen.controller.health.step("orders", Metric::Starvation, Some((54.0, 0.0)), now);
    screen
}

/// The line of `frame` that has `said`.
fn line<'a>(frame: &'a str, said: &str) -> &'a str {
    frame.lines().find(|line| line.contains(said)).unwrap_or_else(|| panic!("{said}: {frame}"))
}

#[tokio::test]
async fn the_runtime_joins_the_life_bars_and_its_heap_is_a_gauge() {
    let mut screen = well();
    let (plain, _, _) = both(&mut screen);
    assert!(plain.contains("heap ▕█") && !plain.contains("LIFE") && !plain.contains("heap ▕┃"), "{plain}");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("heap ▕┃┃┃┃┃┃┃┃┃┃╎╎▏  179 MB  gc 3%"), "{frame}");
    assert!(frame.contains("8t 0q  ex 4/s ⣶⣶⣶⣶⣶"), "{frame}");
    assert!(frame.contains(&shown(NINE)) && frame.contains("╌ SAFETY LINE"), "{frame}");
    assert!(!frame.contains("STARVING"), "{frame}");
    insta::assert_snapshot!("nerv_runtime_170", frame);
    insta::assert_snapshot!("nerv_runtime_120", screen.render(MIDDLE.0, MIDDLE.1));
    insta::assert_snapshot!("nerv_runtime_80", screen.render(NARROW.0, NARROW.1));
    assert!(screen.render(TALL.0, TALL.1).contains(&shown(NINE)), "under the cards too");
}

#[tokio::test]
async fn a_starving_thread_pool_is_plated_on_its_card_and_passes_the_safety_line() {
    let mut screen = starving();
    let (plain, _, _) = both(&mut screen);
    assert!(!plain.contains("STARVING"), "{plain}");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains(&shown("─┤ 枯渇 · STARVING ├─")), "{frame}");
    assert!(frame.contains("tp ·••••••▸ 17t 54q"), "the beads and every figure stay: {frame}");
    assert!(frame.contains("! thread pool 54 queued for 0s (a)"), "{frame}");
    let bars: Vec<&str> = frame.lines().filter(|line| line.trim_end().ends_with("SAFETY LINE")).collect();
    assert!(bars.len() == 1 && bars[0].matches('┃').count() == 1, "only the pool reaches the line: {frame}");
    insta::assert_snapshot!("nerv_runtime_starving_170", frame);
    let small = screen.render(SMALL.0, SMALL.1);
    assert!(small.contains(&shown("枯渇 · STARVING")), "on the card's top edge, so it's seen first: {small}");

    screen.ui.magi.labels = Some(Labels { english: true });
    let english = screen.render(WIDE.0, WIDE.1);
    assert!(english.contains("─┤ STARVING ├─") && !english.contains('枯') && !english.contains('生'), "{english}");
}

#[tokio::test]
async fn a_passing_queue_is_neither_plated_nor_over_the_line() {
    let mut screen = well();
    let queued = runtime_seconds(usize::MAX).into_iter().map(|second| {
        let mut second = second;
        second.queue = 14.0;
        second
    });
    screen.controller.pretend_runtime("orders", Reach::Reading(4100), &queued.collect::<Vec<_>>());
    nerv(&mut screen, true);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("8t 14q") && !frame.contains("STARVING"), "{frame}");
    assert!(!line(&frame, "SAFETY LINE").trim_end_matches(|c| c != '╌').contains('┃'), "{frame}");
}

#[tokio::test]
async fn five_bars_until_the_runtime_is_read_and_for_an_app_without_one() {
    let mut screen = well();
    nerv(&mut screen, true);
    screen.controller.pretend_runtime("orders", Reach::Looking, &[]);
    let waiting = screen.render(WIDE.0, WIDE.1);
    assert!(waiting.contains(&shown(FIVE)) && waiting.contains("looking for its .NET process"), "{waiting}");
    screen.controller.pretend_runtime("orders", Reach::Reading(4100), &runtime_seconds(usize::MAX)[..1]);
    assert!(screen.render(WIDE.0, WIDE.1).contains(&shown(NINE)), "the first second read");
    screen.press("l l");
    let shop = screen.render(WIDE.0, WIDE.1);
    assert!(shop.contains("Shop") && shop.contains(&shown(FIVE)), "not a .NET app: {shop}");
}

#[tokio::test]
async fn the_starving_card_throbs_but_never_with_reduced_motion_and_reads_without_colour() {
    let mut screen = starving();
    nerv(&mut screen, true);
    let edge = |screen: &mut Screen| -> Color {
        let (buffer, _) = screen.cells();
        buffer.content.iter().find(|cell| cell.symbol() == "┤").map(|cell| cell.fg).expect("the plate")
    };
    let still = edge(&mut screen);
    screen.ui.now += Duration::from_millis(250);
    assert_eq!(still, edge(&mut screen), "still");
    (screen.ui.motion.enabled, screen.ui.reduced_motion) = (true, false);
    screen.controller.config["reducedMotion"] = json!(false);
    screen.cells();
    screen.ui.now += Duration::from_millis(1000);
    let first = edge(&mut screen);
    screen.ui.now += Duration::from_millis(125);
    assert_ne!(first, edge(&mut screen), "the plate throbs with the card's edge");

    let mut screen = starving();
    nerv(&mut screen, true);
    screen.ui.theme = Theme::no_color();
    assert!(screen.render(WIDE.0, WIDE.1).contains(&shown("枯渇 · STARVING")));
}
