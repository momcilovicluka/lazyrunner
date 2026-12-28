//! The operation map with a crashed app: the lines into it and out of it cut - only while NERV mode is on, never for an
//! app stopped by hand, whole again once it restarts, every figure kept.

use std::time::Duration;

use lazyrunner_core::run::app::Status;
use lazyrunner_core::run::{Event, Tag};

use super::super::magi::labels::Labels;
use super::super::theme::Theme;
use super::Screen;
use super::magi_screens_ui::{both, map, nerv, shown};

const WIDE: (u16, u16) = (170, 44);
const MIDDLE: (u16, u16) = (120, 35);
const SMALL: (u16, u16) = (80, 24);
const CUT: &str = "╴ ╳ ╶";

/// The map with Orders - which Shop calls and which calls Billing - exited with `code`.
fn exited(code: i32) -> Screen {
    let mut screen = map();
    let (key, generation) = (screen.controller.apps[0].key.clone(), screen.controller.states[0].generation);
    screen.controller.handle(Event::Exited { tag: Tag::App { key, generation }, code: Some(code) });
    screen
}

#[tokio::test]
async fn a_crashed_app_s_lines_are_cut_both_ways() {
    let mut screen = exited(1);
    let (plain, frame, narrow) = both(&mut screen);
    assert!(!plain.contains('╳') && !plain.contains('╴'), "{plain}");
    assert!(frame.contains("INTERNAL") && frame.contains(CUT), "Shop's line into it: {frame}");
    assert_eq!(frame.matches('╳').count(), 2, "and its own to Billing, crossed once: {frame}");
    assert!(narrow.contains(CUT), "{narrow}");
    for figure in ["3/min", "p95 48 ms", "1 failed", "dependsOn · no call seen yet", &shown("補給線 · SUPPLY LINES")]
    {
        assert!(frame.contains(figure), "every figure stays - {figure}: {frame}");
    }
    insta::assert_snapshot!("nerv_map_cut", frame);
    insta::assert_snapshot!("nerv_map_cut_80", narrow);
    insta::assert_snapshot!("nerv_map_cut_120", screen.render(MIDDLE.0, MIDDLE.1));
    insta::assert_snapshot!("nerv_map_cut_170", screen.render(WIDE.0, WIDE.1));
    assert!(screen.render(SMALL.0, SMALL.1).contains('╳'), "{}", screen.render(SMALL.0, SMALL.1));
}

#[tokio::test]
async fn an_app_stopped_by_hand_or_exited_cleanly_keeps_its_lines() {
    for mut screen in [map(), exited(0)] {
        if screen.controller.states[0].is_running() {
            screen.controller.states[0].status = Status::Stopped;
        }
        nerv(&mut screen, true);
        let frame = screen.frame();
        assert!(!frame.contains(CUT) && !frame.contains(" ╳ "), "{frame}");
        assert!(frame.contains("┄┄┄┄┄┄▶"), "{frame}");
    }
}

#[tokio::test]
async fn its_line_to_the_database_is_cut_but_not_another_app_s() {
    let mut screen = exited(1);
    for state in &mut screen.controller.states[..2] {
        state.sql.seen = true;
    }
    nerv(&mut screen, true);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert_eq!(frame.matches('╳').count(), 3, "Shop's, Billing's and the database's: {frame}");
    screen.controller.states[0].status = Status::Stopped;
    let whole = screen.render(WIDE.0, WIDE.1);
    assert!(whole.contains("BILLING") && !whole.contains(CUT), "{whole}");
    insta::assert_snapshot!("nerv_map_cut_database_170", frame);
}

#[tokio::test]
async fn it_is_whole_again_once_it_restarts() {
    let mut screen = exited(1);
    nerv(&mut screen, true);
    assert!(screen.frame().contains(CUT));
    screen.controller.states[0].status = Status::Running;
    assert!(!screen.frame().contains(CUT), "{}", screen.frame());
}

#[tokio::test]
async fn no_packet_crosses_a_cut_and_the_cut_stands_still() {
    let packets = |screen: &mut Screen| {
        nerv(screen, true);
        (screen.ui.motion.enabled, screen.ui.reduced_motion) = (true, false);
        screen.controller.config["reducedMotion"] = serde_json::json!(false);
        screen.frame();
        let mut most = 0;
        for _ in 0..40 {
            screen.ui.now += Duration::from_millis(50);
            most = most.max(screen.frame().matches('◆').count());
        }
        most
    };
    let (flowing, cut) = (packets(&mut map()), packets(&mut exited(1)));
    assert_eq!(flowing, cut + 1, "the call's packet, besides the map's own marks");
}

#[tokio::test]
async fn the_cut_reads_without_colour_and_in_english() {
    let mut screen = exited(1);
    nerv(&mut screen, true);
    screen.ui.theme = Theme::no_color();
    screen.ui.magi.labels = Some(Labels { english: true });
    let frame = screen.frame();
    assert!(frame.contains(CUT) && frame.contains(" SUPPLY LINES"), "{frame}");
}
