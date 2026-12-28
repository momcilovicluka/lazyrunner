//! The durations' big clock: what's under way in line digits over a strip from NORMAL through RACING to DANGER, the
//! picked one's last run in them when nothing is, and the text clock on a short screen - only while NERV mode is on,
//! every figure kept.

use std::time::Duration;

use lazyrunner_core::run::app::Status;
use lazyrunner_core::run::history::Kind;
use serde_json::json;

use super::super::magi::{self, labels::Labels};
use super::super::{line_digits, theme::Theme};
use super::Screen;
use super::magi_screens_ui::{NARROW, both, durations, masked, nerv, shown};

const WIDE: (u16, u16) = (170, 44);
const MIDDLE: (u16, u16) = (120, 35);
const SHORT: (u16, u16) = (120, 24);
const SMALL: (u16, u16) = (80, 24);
const TALL: (u16, u16) = (80, 50);

/// Whether `frame` shows `clock` in line digits, its frame's side right after them.
pub(super) fn reads(frame: &str, clock: &str) -> bool {
    line_digits::face(clock).iter().all(|row| frame.contains(&format!("┃ {row} ┃")))
}

/// The durations with app `index` starting for `seconds`, its start picked.
fn starting(index: usize, seconds: f64) -> Screen {
    let mut screen = durations();
    screen.controller.durations.add(Kind::Start, "billing", "Billing", 7.0, true);
    let started = screen.ui.now - Duration::from_secs_f64(seconds);
    let state = &mut screen.controller.states[index];
    (state.status, state.generation, state.started_at) = (Status::Running, 1, Some(started));
    nerv(&mut screen, true);
    for _ in 0..12 {
        if screen.frame().contains(&shown("経過時間")) {
            return screen;
        }
        screen.press("j");
    }
    panic!("no start under way: {}", screen.frame());
}

#[tokio::test]
async fn a_start_under_way_runs_on_the_big_clock_through_its_tempos() {
    for (seconds, clock, tempo) in
        [(5.0, "00:05", "[ NORMAL ]"), (12.0, "00:12", "[ RACING ]"), (30.0, "00:30", "[ DANGER ]")]
    {
        let mut screen = starting(0, seconds);
        let (plain, ..) = both(&mut screen);
        let frame = screen.render(MIDDLE.0, MIDDLE.1);
        assert!(plain.contains("◉ running") && !plain.contains("RACING") && !plain.contains('╶'), "{plain}");
        assert!(reads(&frame, clock) && frame.contains(tempo), "{clock} {tempo}: {frame}");
        assert!(frame.contains("USUAL") && frame.contains("00:09") && !frame.contains("SLOW"), "{frame}");
        assert!(frame.contains("┃  0 0 : 0 9  ┃"), "its last run stays, in a row: {frame}");
    }
}

#[tokio::test]
async fn the_big_clock_at_the_usual_sizes_and_the_text_clock_on_a_short_screen() {
    let mut screen = starting(0, 12.0);
    for (name, (width, height)) in [("nerv_clock_170", WIDE), ("nerv_clock_120", MIDDLE), ("nerv_clock_80", TALL)] {
        let frame = screen.render(width, height);
        assert!(reads(&frame, "00:12") && frame.contains("[ RACING ]"), "{name}: {frame}");
        insta::assert_snapshot!(name, masked(frame));
    }
    for (width, height) in [SHORT, SMALL, NARROW] {
        let frame = screen.render(width, height);
        assert!(!reads(&frame, "00:12") && !frame.contains("RACING"), "{width}x{height}: {frame}");
        assert!(frame.contains("┃  0 0 : 1 2  ┃  USUAL 00:09"), "{width}x{height}: {frame}");
    }
}

#[tokio::test]
async fn without_a_usual_there_is_no_tempo_and_an_hour_fits() {
    let mut screen = starting(1, 40.0);
    let frame = screen.render(MIDDLE.0, MIDDLE.1);
    assert!(reads(&frame, "00:40") && frame.contains("BILLING · Starts"), "{frame}");
    assert!(!frame.contains("NORMAL") && !frame.contains("DANGER"), "one run is no usual: {frame}");

    let mut screen = starting(0, 3725.0);
    screen.ui.motion.enabled = true;
    screen.render(MIDDLE.0, MIDDLE.1);
    screen.ui.now += Duration::from_millis(500);
    let frame = screen.render(MIDDLE.0, MIDDLE.1);
    assert!(reads(&frame, "1:02:05") && frame.contains("[ DANGER ]") && frame.contains("00:09"), "{frame}");
}

#[tokio::test]
async fn the_last_run_is_on_the_big_clock_while_nothing_is_under_way() {
    let mut screen = durations();
    let (plain, frame, _) = both(&mut screen);
    assert!(!plain.contains('╶') && plain.contains("last 2m05s"), "{plain}");
    assert!(reads(&frame, "02:05") && frame.contains("00:10") && !frame.contains("NORMAL"), "{frame}");
    let short = screen.render(SHORT.0, SHORT.1 - 4);
    assert!(short.contains("┃  0 2 : 0 5  ┃  USUAL 00:10"), "{short}");
}

#[tokio::test]
async fn the_clock_and_its_strip_run_on_but_by_whole_seconds_with_reduced_motion() {
    let mut screen = starting(0, 12.0);
    let durations = |screen: &mut Screen| {
        let frame = screen.render(MIDDLE.0, MIDDLE.1);
        frame.split("L O G S").next().map(str::to_string)
    };
    let still = durations(&mut screen);
    screen.ui.now += Duration::from_millis(250);
    assert_eq!(still, durations(&mut screen), "whole seconds, above the logs and their spinner");
    screen.ui.motion.enabled = true;
    assert!(magi::animating(&screen.ui, &screen.controller));
    screen.render(MIDDLE.0, MIDDLE.1);
    screen.ui.now += Duration::from_millis(500);
    let (first, passed) = (screen.render(MIDDLE.0, MIDDLE.1), |frame: &str| frame.matches('━').count());
    screen.ui.now += Duration::from_millis(16);
    let next = screen.render(MIDDLE.0, MIDDLE.1);
    assert_ne!(first, next, "a frame on, the hundredths moved");
    assert!(reads(&first, "00:12:75") && first.contains("┃  USUAL"), "with its usual beside it: {first}");
    screen.ui.now += Duration::from_secs(4);
    assert!(passed(&screen.render(MIDDLE.0, MIDDLE.1)) > passed(&next), "the way to DANGER fills");
}

#[tokio::test]
async fn it_reads_in_english_alone_and_without_colour() {
    let mut screen = starting(0, 30.0);
    screen.ui.magi.labels = Some(Labels { english: true });
    screen.ui.theme = Theme::no_color();
    screen.controller.config["reducedMotion"] = json!(true);
    let frame = screen.render(MIDDLE.0, MIDDLE.1);
    assert!(frame.contains(" ELAPSED") && !frame.contains('経'), "{frame}");
    assert!(reads(&frame, "00:30") && frame.contains("[ DANGER ]"), "the brackets tell the tempo: {frame}");
}
