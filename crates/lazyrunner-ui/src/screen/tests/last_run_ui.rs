//! Health's memory charts with the last run's memory behind them: a dim line over the area, dark through it, in words
//! under the chart and at the pointer - and nothing at all without a last run, on another chart, or past its end.

use std::time::Duration;

use lazyrunner_core::testing::ran_before;

use super::super::last_run;
use super::super::mouse::Target;
use super::super::theme::C;
use super::Screen;
use super::magi_screens_ui::{health, nerv};

/// Orders' age: 30 samples, two seconds apart, behind it.
const AGE: Duration = Duration::from_secs(60);
/// The last run's memory all along: over the most Orders has now.
const HIGH: f32 = 4000.0;
/// Under what it has now, and over none of it.
const LOW: f32 = 600.0;

/// Health's memory charts, Orders' last run having had `mb` for `samples` of them.
fn after(mb: f32, samples: usize) -> Screen {
    let mut screen = health();
    ran_before(&mut screen.controller, "orders", &vec![mb; samples], AGE);
    screen.press("v");
    screen
}

/// The chart cells of the picked card's rows in the line's dim colour.
fn dim(screen: &mut Screen) -> usize {
    let line = screen.ui.theme.style(last_run::LINE, None).fg;
    let (buffer, area) = screen.cells();
    let is_dot = |symbol: &str| symbol.chars().next().is_some_and(|glyph| ('\u{2801}'..='\u{28ff}').contains(&glyph));
    let cells = (0..area.height).flat_map(|y| (0..area.width).map(move |x| (x, y)));
    cells.filter(|&at| is_dot(buffer[at].symbol()) && Some(buffer[at].fg) == line).count()
}

#[tokio::test]
async fn a_last_run_that_took_more_is_a_dim_line_over_the_area() {
    let mut screen = after(HIGH, 60);
    let frame = screen.render(130, 40);
    assert!(frame.contains("memory · ┄ 2048 MB · ╌ last run"), "what the line is: {frame}");
    assert!(dim(&mut screen) > 20, "along the whole chart: {frame}");
}

#[tokio::test]
async fn a_last_run_that_took_less_is_left_out_of_the_area() {
    let mut screen = health();
    screen.press("v");
    let before = screen.render(130, 40);
    let mut screen = after(LOW, 60);
    let frame = screen.render(130, 40);
    assert_eq!(dim(&mut screen), 0);
    let dots = |frame: &str| frame.chars().filter(|glyph| *glyph == '⣿').count();
    assert!(dots(&frame) + 20 < dots(&before), "a line through it: {frame}");
}

#[tokio::test]
async fn without_a_last_run_or_past_its_end_or_on_another_chart_nothing_changes() {
    let mut plain = health();
    plain.press("v");
    let before = plain.render(130, 40);
    assert!(before.contains("memory · last 60 s · ┄ 2048 MB") && !before.contains("last run"), "{before}");
    let short = after(HIGH, 1).render(130, 40);
    assert!(!short.contains("last run"), "it was over before this minute: {short}");
    let mut other = after(HIGH, 60);
    other.press("v");
    assert!(!other.render(130, 40).contains("last run"), "only the memory is kept");
}

#[tokio::test]
async fn the_pointer_says_what_the_last_run_had_then() {
    let mut screen = after(HIGH, 60);
    screen.ui.hover = Some(Target::Chart { app: 0, cell: 30 });
    let frame = screen.render(130, 40);
    assert!(frame.contains("2.7 GB · 8 s ago · last run 3.9 GB"), "{frame}");
}

#[tokio::test]
async fn nerv_mode_keeps_the_line_dim() {
    let mut screen = after(HIGH, 60);
    nerv(&mut screen, true);
    let frame = screen.render(130, 40);
    assert!(frame.contains("╌ last run"), "{frame}");
    let (buffer, area) = screen.cells();
    let line = screen.ui.theme.style(C::DarkGray, None).fg;
    let is_line = |at: (u16, u16)| "⠉⠒⠤⣀".contains(buffer[at].symbol()) && Some(buffer[at].fg) == line;
    let cells = (0..area.height).flat_map(|y| (0..area.width).map(move |x| (x, y)));
    assert!(cells.filter(|&at| is_line(at)).count() > 20, "{frame}");
}
