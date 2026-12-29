//! `Alt+h`: the box that leaves kinds of lines out of a column, the column's top row, and what still sees them.

use std::time::Duration;

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::hidden_lines::HiddenLines;
use serde_json::json;

use super::super::Overlay;
use super::super::mouse::Target;
use super::{Screen, agent, screen};

const POLL: &str = "      Polled 3 orders in 12 ms";

/// Orders' column: it polls all the time, warned once and failed once.
fn polling(name: &str) -> Screen {
    let mut screen = screen(name, json!({}));
    let at = screen.ui.now - Duration::from_secs(5);
    let state = &mut screen.controller.states[0];
    for _ in 0..2 {
        for (line, hue) in [("info: Orders.Api.Poller[0]", Hue::Cyan), (POLL, Hue::Gray)] {
            state.add_line(line, hue, at);
        }
        state.add_line("warn: Orders.Api.Cache[2] Cache is cold", Hue::Yellow, at);
    }
    state.add_line("fail: Orders.Api.Payments[1] Payment gateway timed out", Hue::Red, at);
    state.add_line("info: Orders.Api.Poller[0]", Hue::Cyan, at);
    state.add_line("      Polled 41 orders in 9 ms", Hue::Gray, at);
    screen
}

#[tokio::test]
async fn alt_h_hides_every_line_like_the_one_at_the_bottom_and_says_so() {
    let mut screen = polling("hide-lines");
    let key = screen.controller.states[0].key.clone();
    screen.press("z Alt+h");
    assert!(matches!(screen.ui.overlay, Some(Overlay::HiddenLines(_))));
    let frame = screen.render(130, 40);
    insta::assert_snapshot!("hidden_lines_box", frame);
    assert!(frame.contains("3× INF Orders.Api.Poller Polled 41 orders in 9 ms"), "the loudest first: {frame}");
    assert!(!frame.contains("ERR"), "an error isn't one to hide: {frame}");

    screen.press("Enter");
    assert!(screen.ui.overlay.is_none(), "Enter hides it and closes");
    let frame = screen.render(130, 40);
    assert!(!frame.contains("Orders.Api.Poller[0]"), "the header went with its message: {frame}");
    assert!(frame.contains("Cache is cold") && frame.contains("Payment gateway timed out"), "{frame}");
    assert!(frame.contains("1 kind left out · 6 lines hidden - Alt+h lists them"), "{frame}");
    let kept = &screen.controller.config["apps"][&key]["hidden"][0]["text"];
    assert_eq!(kept, "Orders.Api.Poller Polled # orders in # ms", "kept for next time, without the numbers");

    let logs = agent(&mut screen, "logs", json!({ "app": key }), None).to_string();
    assert!(logs.contains("Polled 41 orders"), "an agent still reads them: {logs}");
    screen.press("~");
    assert!(screen.render(130, 40).contains("Polled 41 orders"), "so does the timeline");
}

#[tokio::test]
async fn the_box_hides_several_shows_them_again_and_says_an_error_always_shows() {
    let mut screen = polling("hide-several");
    let at = screen.ui.now - Duration::from_secs(4);
    screen.controller.states[0].add_line("fail: Orders.Api.Payments[1] Payment gateway timed out", Hue::Red, at);
    screen.press("z Alt+h");
    assert!(screen.render(130, 40).contains("The line at the bottom can't be hidden."));
    screen.press("Space j Space");
    let frame = screen.render(130, 40);
    assert_eq!(frame.matches("│  hidden  ").count(), 2, "both, and the box stays: {frame}");
    screen.press("Esc f");
    let frame = screen.render(130, 40);
    assert!(frame.contains("errors only · 2 kinds left out · 8 lines hidden - f, Alt+h show all"), "{frame}");
    screen.press("f f f");
    let note = screen.ui.hits.iter().find(|hit| hit.target == Target::HiddenLines(0)).copied();
    screen.click(note.expect("the top row is a link").target);
    assert!(matches!(screen.ui.overlay, Some(Overlay::HiddenLines(_))), "a click on the note lists them");
    screen.press("a Esc");
    assert!(screen.controller.states[0].hidden.is_empty());
    let frame = screen.render(130, 40);
    assert!(frame.contains("Polled 41 orders") && !frame.contains("left out"), "{frame}");
}

/// The column's top row and the log name the key as it's bound, or the click when it isn't; a search's match that got
/// hidden isn't what the next key acts on.
#[tokio::test]
async fn the_hint_says_the_users_key_and_a_hidden_match_is_not_acted_on() {
    let mut screen = polling("hide-key");
    screen.press("z / P o l l e d Enter Alt+h Enter");
    let state = &screen.controller.states[0];
    let picked = super::super::marks::picked(&screen.ui, state).and_then(|position| state.output.at(position));
    assert!(picked.is_some_and(|line| line.text.starts_with("fail:")), "the bottom line: {picked:?}");
    screen.press("Esc");
    screen.ui.keymap.set("hidden-lines", vec!["Alt+k".into()]);
    assert!(screen.render(130, 40).contains("hidden - Alt+k lists them"));
    screen.ui.keymap.set("hidden-lines", Vec::new());
    assert!(screen.render(130, 40).contains("hidden - a click lists them"));
}

#[tokio::test]
async fn a_parsed_column_hides_them_too_and_one_with_nothing_left_says_why() {
    let mut screen = polling("hide-parsed");
    screen.press("z v Alt+h Enter");
    let frame = screen.render(130, 40);
    assert!(!frame.contains("Poller      ") && frame.matches("Cache is cold").count() == 2, "{frame}");
    assert!(frame.contains("1 kind left out · 6 lines hidden"), "lines, not entries: {frame}");

    let state = &mut screen.controller.states[0];
    state.output.clear();
    state.add_line("info: Orders.Api.Poller[0]", Hue::Cyan, screen.ui.now);
    state.add_line(POLL, Hue::Gray, screen.ui.now);
    let frame = screen.render(130, 40);
    assert!(frame.contains("Every line is hidden") && frame.contains("Alt+h lists them"), "{frame}");
    screen.controller.states[0].output.clear();
    screen.controller.states[0].hidden.clear();
    screen.press("Alt+h");
    assert!(screen.ui.overlay.is_none() && screen.last_log().contains("Nothing to hide yet"), "{}", screen.last_log());
}

#[tokio::test]
async fn stepping_through_what_is_new_passes_a_hidden_line_by() {
    let mut screen = screen("hide-diff", json!({}));
    let from = super::two_runs(&mut screen);
    let state = &screen.controller.states[0];
    let warning = state.output.entries().of(from + 1).expect("the warning").kind();
    let key = state.key.clone();
    screen.controller.toggle_hidden_lines(&key, HiddenLines::new(warning, "The cache is cold"));
    screen.press("z Alt+d");
    let at =
        |screen: &Screen| super::super::diff::view(&screen.ui, &screen.controller.states[0]).and_then(|view| view.at);
    screen.press("n");
    assert_eq!(at(&screen), Some(from + 2), "Billing's error");
    screen.press("n");
    assert_eq!(at(&screen), Some(from + 2), "round again: the warning before it is hidden");
    screen.controller.set_hidden_lines(&key, Vec::new());
    screen.press("n");
    assert_eq!(at(&screen), Some(from + 1), "until it shows again");
}
