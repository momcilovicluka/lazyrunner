//! An installed update waits for a quiet moment, then lazyrunner switches to it: what is in its way, and what isn't.

use std::time::Duration;

use lazyrunner_core::run::app::Status;
use serde_json::json;

use super::super::{Exit, Overlay};
use super::{Screen, screen};
use crate::project_run::{notice_update, switch_when_idle};

/// Orders runs, and v9.9.9 is installed.
fn updated(name: &str) -> Screen {
    let mut screen = screen(name, json!({}));
    screen.controller.states[0].status = Status::Running;
    screen.ui.switch_to = Some("9.9.9".into());
    screen
}

fn tick(screen: &mut Screen) {
    screen.frame(); // a view waiting behind a closed box comes back
    switch_when_idle(&mut screen.ui, &mut screen.controller);
}

fn reopens(screen: &Screen) -> bool {
    matches!(screen.ui.exit, Some(Exit::Reopen { .. }))
}

#[tokio::test]
async fn a_view_left_open_doesnt_hold_an_update_back() {
    for key in ["T", "E", "H", "~", "P"] {
        let mut screen = updated(&format!("switch-view-{}", key.as_bytes()[0]));
        screen.press(key);
        assert!(super::super::screens::Screen::of(screen.ui.overlay.as_ref()).is_some(), "{key} opens a view");
        tick(&mut screen);
        assert!(!reopens(&screen), "{key}: not under a key just pressed");
        screen.ui.now += Duration::from_secs(5);
        tick(&mut screen);
        assert!(reopens(&screen), "{key}: {}", screen.last_log());
    }
}

#[tokio::test]
async fn the_view_behind_a_closed_checklist_doesnt_hold_it_back() {
    let mut screen = updated("switch-behind");
    screen.press("T");
    screen.ui.behind = screen.ui.overlay.take(); // , r over the tests, and the checklist just closed
    screen.ui.now += Duration::from_secs(5);
    tick(&mut screen);
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { .. })), "the tests are back");
    assert!(reopens(&screen), "{}", screen.last_log());
}

#[tokio::test]
async fn a_box_or_a_prompt_holds_it_back_and_the_log_says_so_once() {
    let mut screen = updated("switch-box");
    screen.press(", A");
    screen.ui.now += Duration::from_secs(5);
    let before = screen.controller.log.len();
    for _ in 0..3 {
        tick(&mut screen);
    }
    assert!(!reopens(&screen));
    assert_eq!(screen.controller.log.len(), before + 1, "said once");
    assert_eq!(
        screen.last_log(),
        "lazyrunner v9.9.9 is installed - it opens by itself once nothing is in the way (the about box is open)"
    );
    screen.press("Esc");
    screen.ui.now += Duration::from_secs(5);
    tick(&mut screen);
    assert!(reopens(&screen));

    let mut screen = updated("switch-typing");
    screen.press("T /");
    screen.ui.now += Duration::from_secs(60);
    tick(&mut screen);
    assert!(!reopens(&screen), "what is being typed would be lost");
    assert!(screen.last_log().ends_with("(you're typing)"), "{}", screen.last_log());
}

#[tokio::test]
async fn an_install_the_checklist_didnt_wait_for_is_switched_to() {
    let mut screen = screen("switch-lost", json!({}));
    screen.controller.states[0].status = Status::Running;
    let installed = || Some("9.9.9".to_string());
    notice_update(&mut screen.ui, &mut screen.controller, None);
    assert!(screen.ui.switch_to.is_none() && !reopens(&screen), "nothing was installed");
    for _ in 0..3 {
        notice_update(&mut screen.ui, &mut screen.controller, installed());
        tick(&mut screen);
    }
    if cfg!(windows) {
        assert!(reopens(&screen), "{}", screen.last_log());
    } else {
        let said = screen.controller.log.iter().filter(|entry| entry.text.contains("v9.9.9 is installed")).count();
        assert_eq!(said, 1, "the apps would restart: it says how, once");
    }
}
