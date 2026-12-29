//! A drag over a column's text: what it copies, what it lights, and how the column holds still and scrolls for it.

use std::time::Duration;

use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use lazyrunner_core::output::{ColumnView, Hue};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Color;
use serde_json::json;

use super::super::{draw, mouse, select};
use super::{NEWLINE, Screen, copied, screen};

const SIZE: (u16, u16) = (130, 40);

/// Orders' column, alone on the screen, with `lines`.
fn printed(name: &str, lines: &[&str]) -> Screen {
    let mut screen = screen(name, json!({}));
    print(&mut screen, lines);
    screen.press("z");
    screen.render(SIZE.0, SIZE.1);
    screen
}

fn print(screen: &mut Screen, lines: &[&str]) {
    let at = screen.ui.now - Duration::from_secs(5);
    lines.iter().for_each(|line| screen.controller.states[0].add_line(line, Hue::Gray, at));
}

fn frame(screen: &mut Screen) -> String {
    select::step(&mut screen.ui, &mut screen.controller);
    screen.render(SIZE.0, SIZE.1)
}

/// Where `text` starts on the screen.
fn at(screen: &mut Screen, text: &str) -> (u16, u16) {
    let frame = screen.render(SIZE.0, SIZE.1);
    let (y, line) = frame.lines().enumerate().find(|(_, line)| line.contains(text)).expect(text);
    let before = line.split(text).next().unwrap_or_default();
    (unicode_width::UnicodeWidthStr::width(before) as u16, y as u16)
}

fn event(screen: &mut Screen, kind: MouseEventKind, (column, row): (u16, u16)) -> bool {
    let event = MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE };
    mouse::wanted(&event) && mouse::handle(&mut screen.ui, &mut screen.controller, event)
}

fn down(screen: &mut Screen, at: (u16, u16)) {
    event(screen, MouseEventKind::Down(MouseButton::Left), at);
}

fn drag(screen: &mut Screen, at: (u16, u16)) -> bool {
    event(screen, MouseEventKind::Drag(MouseButton::Left), at)
}

fn up(screen: &mut Screen, at: (u16, u16)) -> bool {
    event(screen, MouseEventKind::Up(MouseButton::Left), at)
}

/// Selects from the first character of `from` to the last of `to`, and lets go.
fn select(screen: &mut Screen, from: &str, to: &str) -> Option<String> {
    let count = copied().len();
    let (start, end) = (at(screen, from), at(screen, to));
    let end = (end.0 + unicode_width::UnicodeWidthStr::width(to) as u16 - 1, end.1);
    down(screen, start);
    drag(screen, end);
    up(screen, end);
    copied().into_iter().nth(count)
}

/// The text on `background` in the frame as it's drawn now.
fn lit(screen: &mut Screen, background: Color) -> String {
    let mut terminal = Terminal::new(TestBackend::new(SIZE.0, SIZE.1)).unwrap();
    terminal.draw(|frame| draw(frame, &mut screen.ui, &screen.controller)).unwrap();
    let cells = terminal.backend().buffer().content().iter();
    cells.filter(|cell| cell.bg == background).map(ratatui::buffer::Cell::symbol).collect()
}

fn background(screen: &Screen, color: super::super::theme::C) -> Color {
    screen.ui.theme.style(super::super::theme::C::Black, Some(color)).bg.expect("a background")
}

#[tokio::test]
async fn a_drag_copies_what_it_covers_and_lights_it_until_a_moment_after() {
    use super::super::theme::C;
    let mut screen = printed("select", &["Order 41 shipped to Novi Sad", "Order 42 is waiting"]);
    let (start, end) = (at(&mut screen, "shipped"), at(&mut screen, "42 is"));
    down(&mut screen, start);
    assert!(!drag(&mut screen, (start.0 + 1, start.1)), "a cell is a shaky click");
    assert!(drag(&mut screen, (end.0 + 1, end.1)));
    let selection = background(&screen, C::FocusBack);
    assert!(lit(&mut screen, selection).contains("shipped to Novi SadOrder 42"));
    assert!(copied().is_empty(), "not before it's let go");
    assert!(up(&mut screen, (end.0 + 1, end.1)));
    assert_eq!(copied(), [format!("shipped to Novi Sad{NEWLINE}Order 42")]);
    assert_eq!(screen.last_log(), "Copied 2 lines from Orders to the clipboard");
    let done = background(&screen, C::Cyan);
    assert!(lit(&mut screen, done).contains("shipped to Novi SadOrder 42"), "copied: lit as y's");
    screen.ui.now += Duration::from_secs(1);
    frame(&mut screen);
    assert!(screen.ui.selection.is_none() && screen.controller.states[0].held.is_none());

    assert_eq!(select(&mut screen, "41", "shipped").as_deref(), Some("41 shipped"));
    assert_eq!(screen.last_log(), "Copied 10 characters from Orders to the clipboard");
}

#[tokio::test]
async fn a_drag_upwards_copies_the_same_and_a_click_or_esc_copies_nothing() {
    let mut screen = printed("select-up", &["first of them", "", "last of them"]);
    let (top, bottom) = (at(&mut screen, "of them"), at(&mut screen, "last"));
    down(&mut screen, (bottom.0 + 3, bottom.1));
    drag(&mut screen, top);
    up(&mut screen, top);
    assert_eq!(copied(), [format!("of them{NEWLINE}{NEWLINE}last")], "the empty line between them too");

    down(&mut screen, top);
    assert!(!up(&mut screen, top), "a click");
    down(&mut screen, top);
    drag(&mut screen, bottom);
    screen.press("Esc");
    assert!(screen.ui.selection.is_none() && !up(&mut screen, bottom), "Esc lets go");
    assert_eq!(copied().len(), 1);

    down(&mut screen, (top.0 + 60, top.1));
    drag(&mut screen, (bottom.0 + 1, bottom.1));
    event(&mut screen, MouseEventKind::Moved, bottom);
    assert_eq!(copied()[1], "la", "from past a line's end: none of it; and a release that never came");
}

#[tokio::test]
async fn a_wrapped_line_and_wide_characters_come_in_one_piece_without_the_next_column() {
    let long = format!("start {} end of it", "word 注文 ".repeat(30));
    let mut screen = printed("select-wrap", &[&long, "see http://localhost:5001/orders now"]);
    screen.controller.states[1].add_line("Billing's own line", Hue::Gray, screen.ui.now);
    screen.press("z");
    assert_eq!(select(&mut screen, "start", "end of it").as_deref(), Some(long.as_str()));
    let link = select(&mut screen, "http://", "http://").expect("a drag from a link selects too");
    assert_eq!(link, "http://");
    let from = at(&mut screen, "see http");
    down(&mut screen, from);
    drag(&mut screen, (SIZE.0 - 2, from.1));
    up(&mut screen, (SIZE.0 - 2, from.1));
    assert!(!copied().last().unwrap().contains("Billing"), "{:?}", copied().last());
}

#[tokio::test]
async fn the_column_holds_still_while_lines_come_and_follows_again_after() {
    let lines: Vec<String> = (1..=60).map(|n| format!("line {n}.")).collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let mut screen = printed("select-held", &lines);
    let (from, to) = (at(&mut screen, "line 58."), at(&mut screen, "line 59."));
    down(&mut screen, from);
    drag(&mut screen, (to.0 + 7, to.1));
    print(&mut screen, &["new 1", "new 2", "new 3"]);
    let held = frame(&mut screen);
    assert!(held.contains("line 60.") && !held.contains("new 1"), "{held}");
    assert_eq!(at(&mut screen, "line 58."), from);
    up(&mut screen, (to.0 + 7, to.1));
    assert_eq!(copied(), [format!("line 58.{NEWLINE}line 59.")]);
    screen.ui.now += Duration::from_secs(1);
    assert!(frame(&mut screen).contains("new 3"), "it follows its newest line again");
    assert_eq!(screen.controller.states[0].scroll, 0);
}

#[tokio::test]
async fn a_pointer_past_the_top_scrolls_the_column_and_stops_at_its_oldest_line() {
    let lines: Vec<String> = (1..=60).map(|n| format!("line {n}.")).collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let mut screen = printed("select-scroll", &lines);
    let from = at(&mut screen, "line 60.");
    down(&mut screen, from);
    drag(&mut screen, (from.0, 0));
    for _ in 0..200 {
        screen.ui.now += Duration::from_millis(50);
        frame(&mut screen);
    }
    let top = frame(&mut screen);
    assert!(top.contains("line 1.") && top.contains("line 20."), "the oldest at the top, no further: {top}");
    up(&mut screen, (from.0, 0));
    let all = copied().pop().expect("copied");
    assert!(all.starts_with("line 1.") && all.ends_with(&format!("line 59.{NEWLINE}l")), "{all}");
    screen.ui.now += Duration::from_secs(1);
    assert!(frame(&mut screen).contains("line 1."), "scrolled there, it stays there");
}

#[tokio::test]
async fn a_parsed_column_copies_the_log_s_own_lines() {
    let mut screen = printed(
        "select-parsed",
        &[
            "info: Orders.Api.Poller[0]",
            "      Polled 3 orders",
            "info: Orders.Api.Poller[0]",
            "      Polled 4 orders",
            "fail: Orders.Api.Payments[1]",
            "      Payment 9 was declined",
            "      System.TimeoutException: gateway",
            "         at Orders.Pay() in Pay.cs:line 4",
            "         at Orders.Main() in Main.cs:line 9",
            "info: Orders.Api.Boot[0]",
            "      Ready to go",
        ],
    );
    let key = screen.controller.states[0].key.clone();
    screen.controller.set_column_view(&key, ColumnView::Parsed);
    assert_eq!(select(&mut screen, "9 was", "9 was").as_deref(), Some("9 was"));
    let all = select(&mut screen, "4 orders", "Ready").expect("copied");
    let expected = [
        "4 orders",
        "fail: Orders.Api.Payments[1]",
        "      Payment 9 was declined",
        "      System.TimeoutException: gateway",
        "         at Orders.Pay() in Pay.cs:line 4",
        "         at Orders.Main() in Main.cs:line 9",
        "info: Orders.Api.Boot[0]",
        "      Ready",
    ];
    assert_eq!(all, expected.join(NEWLINE), "with the frames it folds; a repeated one once");
}

#[tokio::test]
async fn an_sql_command_is_copied_as_a_whole() {
    let sql = [
        "info: Microsoft.EntityFrameworkCore.Database.Command[20101]",
        "      Executed DbCommand (12ms) [Parameters=[], CommandType='Text', CommandTimeout='30']",
        "      SELECT [o].[Id]",
        "      FROM [Orders] AS [o]",
    ];
    let mut screen = printed("select-sql", &sql);
    let key = screen.controller.states[0].key.clone();
    screen.controller.set_column_view(&key, ColumnView::Parsed);
    assert_eq!(select(&mut screen, "SELECT", "FROM"), Some(sql.join(NEWLINE)));
}

#[tokio::test]
async fn hidden_lines_stay_out_and_a_box_or_a_link_that_opens_ends_it() {
    let mut screen = printed("select-hidden", &[]);
    let at_first = screen.ui.now - Duration::from_secs(5);
    for (line, hue) in [("warn: one", Hue::Yellow), ("plain", Hue::Gray), ("warn: two", Hue::Yellow)] {
        screen.controller.states[0].add_line(line, hue, at_first);
    }
    screen.press("f f");
    assert_eq!(select(&mut screen, "one", "two").as_deref(), Some(format!("one{NEWLINE}warn: two").as_str()));
    screen.press("f f");
    let (from, to) = (at(&mut screen, "plain"), at(&mut screen, "two"));
    down(&mut screen, from);
    drag(&mut screen, to);
    screen.press("?");
    frame(&mut screen);
    assert!(screen.ui.selection.is_none() && screen.controller.states[0].held.is_none());
    assert_eq!(copied().len(), 1);
}

#[tokio::test]
async fn a_compose_apps_lines_come_without_their_service_as_the_gutter_has_it() {
    let mut screen = super::composed("select-compose");
    print(&mut screen, &["db-1  | ready for connections", "db-1  | checkpoint starting", "cache-1  | * Ready"]);
    screen.press("z");
    let all = select(&mut screen, "ready for", "* Ready").expect("copied");
    assert_eq!(all, ["ready for connections", "checkpoint starting", "* Ready"].join(NEWLINE));
}

/// A column of 60 lines with a drag from line 58 to 59 under way, where the button is.
fn dragging(name: &str) -> (Screen, (u16, u16)) {
    let lines: Vec<String> = (1..=60).map(|n| format!("line {n}.")).collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let mut screen = printed(name, &lines);
    let (from, to) = (at(&mut screen, "line 58."), at(&mut screen, "line 59."));
    down(&mut screen, from);
    drag(&mut screen, to);
    (screen, to)
}

fn later(screen: &mut Screen, ms: u64) {
    screen.ui.now += Duration::from_millis(ms);
    frame(screen);
}

#[tokio::test]
async fn a_drag_past_the_bottom_reaches_the_newest_line_and_the_column_still_follows_after() {
    let (mut screen, to) = dragging("select-bottom");
    let below = (to.0, to.1 + 4);
    drag(&mut screen, below);
    later(&mut screen, 200);
    print(&mut screen, &["new 1", "new 2"]);
    later(&mut screen, 200);
    later(&mut screen, 200);
    up(&mut screen, below);
    assert!(copied()[0].ends_with(&format!("line 60.{NEWLINE}new 1{NEWLINE}new 2")), "{:?}", copied());
    print(&mut screen, &["new 3"]);
    later(&mut screen, 1000);
    assert_eq!(screen.controller.states[0].scroll, 0);
}

#[tokio::test]
async fn a_scroll_of_your_own_stays_and_one_of_another_column_changes_nothing() {
    let (mut screen, to) = dragging("select-scrolled");
    print(&mut screen, &["new 1", "new 2"]);
    screen.press("PageUp");
    let scroll = screen.controller.states[0].scroll;
    assert!(scroll > 2);
    up(&mut screen, to);
    later(&mut screen, 1000);
    assert_eq!(screen.controller.states[0].scroll, scroll, "where PageUp went");

    let (mut screen, to) = dragging("select-other-column");
    print(&mut screen, &["new 1", "new 2"]);
    super::super::keys::scroll_column(&mut screen.controller, 1, 3, None);
    up(&mut screen, to);
    later(&mut screen, 1000);
    assert_eq!(screen.controller.states[0].scroll, 0, "it follows again");
}

#[tokio::test]
async fn following_an_agent_ends_a_drag_and_the_column_follows_after() {
    let (mut screen, _) = dragging("select-follow");
    print(&mut screen, &["new 1", "new 2"]);
    screen.press("F");
    assert!(screen.ui.follow.on && screen.ui.selection.is_none());
    screen.press("F");
    assert_eq!((screen.ui.follow.on, screen.controller.states[0].scroll), (false, 0));
}

#[tokio::test]
async fn an_indented_line_that_repeats_is_copied_once() {
    let mut screen =
        printed("select-repeat", &["start", "  waiting for db", "  waiting for db", "  waiting for db", "go"]);
    let key = screen.controller.states[0].key.clone();
    screen.controller.set_column_view(&key, ColumnView::Parsed);
    let all = select(&mut screen, "start", "go").expect("copied");
    assert_eq!(all, ["start", "  waiting for db", "go"].join(NEWLINE));
}

#[tokio::test]
async fn a_pointer_past_the_top_goes_on_to_the_start_of_a_wrapped_oldest_line() {
    let long = format!("the very start {}", "word ".repeat(200));
    let lines: Vec<String> = std::iter::once(long).chain((2..=60).map(|n| format!("line {n}."))).collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let mut screen = printed("select-wrapped-top", &lines);
    let from = at(&mut screen, "line 60.");
    down(&mut screen, from);
    drag(&mut screen, (from.0, 0));
    (0..200).for_each(|_| later(&mut screen, 50));
    assert!(frame(&mut screen).contains("the very start"));
}
