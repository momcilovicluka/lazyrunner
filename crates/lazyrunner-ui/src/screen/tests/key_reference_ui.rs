//! The key reference (`?`): nothing cut off at any size, scrolling when it's longer than the screen.

use serde_json::json;

use super::super::{Overlay, actions, mouse};
use super::{Screen, screen};

/// A small terminal, the tests' own, and the two that cut it off.
const SIZES: [(u16, u16); 4] = [(80, 24), (110, 32), (156, 44), (173, 42)];
const LAST: &str = "on a screen: its own keys, listed first";

fn is_open(screen: &Screen) -> bool {
    matches!(screen.ui.overlay, Some(Overlay::Help))
}

#[tokio::test]
async fn every_key_can_be_read_whole_at_any_size() {
    for (width, height) in SIZES {
        let mut screen = screen("keys-whole", json!({}));
        screen.press("?");
        let mut seen = String::new();
        for _ in 0..200 {
            let frame = screen.render(width, height);
            let list = frame.lines().filter(|line| !line.contains("/ filters")).collect::<Vec<_>>().join("\n");
            assert!(!list.contains('…'), "{width}x{height}: {frame}");
            seen.push_str(&list);
            let top = screen.ui.help_top;
            if !screen.ui.help_scrolls {
                break;
            }
            screen.press("j");
            screen.render(width, height);
            if screen.ui.help_top == top {
                break;
            }
        }
        assert!(seen.contains(LAST), "{width}x{height}: it ends with the last key");
        for action in actions::actions(&screen.ui, &screen.controller) {
            // Twins share a line, and say it shorter.
            let is_said = seen.contains(&action.label) || seen.contains(&format!("{} ", action.key));
            assert!(is_said, "{width}x{height}: {} {}", action.key, action.label);
        }
    }
}

#[tokio::test]
async fn it_scrolls_when_its_longer_than_the_screen_and_opens_at_its_top_again() {
    let mut screen = screen("keys-scroll", json!({}));
    screen.press("?");
    let first = screen.render(80, 24);
    assert!(first.contains("1-20 of") && first.contains("j k scroll"), "{first}");
    screen.press("G");
    assert!(screen.render(80, 24).contains(LAST) && is_open(&screen), "G: its end");
    screen.press("g j j");
    assert!(screen.render(80, 24).contains("3-22 of"), "from the top, two down");
    mouse::wheel_at(&mut screen.ui, &mut screen.controller, 40, 10, false);
    screen.render(80, 24);
    assert!(is_open(&screen) && screen.ui.help_top > 2, "the wheel scrolls it too");
    screen.press("x");
    assert!(!is_open(&screen), "any other key closes it");
    screen.press("?");
    assert!(screen.render(80, 24).contains("1-20 of"), "back at its top");
}

#[tokio::test]
async fn where_it_all_fits_any_key_closes_it() {
    let mut screen = screen("keys-fit", json!({}));
    screen.press("?");
    let frame = screen.render(160, 60);
    assert!(frame.contains("any key closes") && frame.contains(LAST), "{frame}");
    screen.press("j");
    assert!(!is_open(&screen));
}

#[tokio::test]
async fn a_filter_starts_at_the_top_and_what_it_finds_scrolls() {
    let mut screen = screen("keys-filter", json!({}));
    screen.press("?");
    screen.render(80, 24);
    screen.press("G / o");
    let typing = screen.render(80, 24);
    assert!(typing.contains("Enter keeps it") && screen.ui.help_top == 0, "{typing}");
    screen.press("Enter");
    assert!(screen.render(80, 24).contains("1-20 of"), "a common letter finds more than fits");
    screen.press("j");
    assert!(screen.render(80, 24).contains("2-21 of"));
}

#[tokio::test]
async fn a_description_longer_than_a_small_terminal_goes_on_under_itself() {
    let mut screen = screen("keys-wrap", json!({}));
    screen.press("?");
    screen.render(80, 24);
    screen.press("/ v a r i a n t Enter");
    let frame = screen.render(80, 24);
    assert!(frame.contains("  p           Run the focused app on another launch profile or npm"), "{frame}");
    assert!(frame.lines().any(|line| line.trim_matches(['│', ' ']) == "variant"), "{frame}");
}
