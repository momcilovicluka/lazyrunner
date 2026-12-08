//! What only a word typed whole in the palette finds: the divergence meter - its tubes flickering, then settling on
//! how far the checkout has drifted from the main line - and the network dive, the stack map as a wireframe.

use std::time::Duration;

use lazyrunner_core::run::divergence::Divergence;
use serde_json::json;

use super::super::Overlay;
use super::super::actions::{self, Run};
use super::super::{divergence, keys};
use super::{Screen, screen};

/// What the palette finds for `query`.
fn found(screen: &Screen, query: &str) -> Vec<Run> {
    actions::palette(&screen.ui, &screen.controller, query).into_iter().map(|action| action.run).collect()
}

/// The meter open on `1.048576`: 1 behind main, 4 ahead, HEAD 2180abc.
fn metered(config: serde_json::Value) -> Screen {
    let mut screen = screen("divergence", config);
    keys::run(&mut screen.ui, &mut screen.controller, &Run::Divergence);
    let reading = Divergence { base: "main".into(), behind: 1, ahead: 4, head: "2180abc".into() };
    screen.ui.overlay = Some(Overlay::Divergence { reading: Some(reading), opened: screen.ui.now });
    screen
}

#[tokio::test]
async fn the_divergence_meter_is_typed_whole_and_its_tubes_settle_on_the_reading() {
    let mut screen = metered(json!({}));
    assert!(found(&screen, "").iter().chain(&found(&screen, "diver")).all(|run| *run != Run::Divergence));
    assert_eq!(found(&screen, " Divergence "), [Run::Divergence], "only it, typed whole");
    let flickering = screen.frame();
    assert!(divergence::animating(&screen.ui), "the tubes flicker as it opens");
    screen.ui.now += Duration::from_secs(3);
    let settled = screen.frame();
    assert!(!divergence::animating(&screen.ui), "then hold");
    assert_ne!(flickering, settled);
    for said in ["W O R L D   L I N E", "1 behind main · 4 ahead · HEAD 2180abc", "╭───╮", "•", "Esc closes"]
    {
        assert!(settled.contains(said), "{said}: {settled}");
    }
    let tubes = settled.lines().filter(|line| line.contains("╭───╮")).map(|line| line.matches("╭───╮").count());
    assert_eq!(tubes.collect::<Vec<_>>(), [7], "a tube a digit, the point bare: {settled}");
    insta::assert_snapshot!("divergence_meter", settled);
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none());
}

#[tokio::test]
async fn with_reduced_motion_the_meter_shows_its_reading_at_once() {
    let mut still = metered(json!({ "reducedMotion": true }));
    let first = still.frame();
    assert!(!divergence::animating(&still.ui));
    still.ui.now += Duration::from_secs(3);
    assert_eq!(first, still.frame());
}

#[tokio::test]
async fn outside_git_the_meter_says_there_is_no_world_line() {
    let mut screen = screen("divergence-none", json!({}));
    screen.ui.overlay = Some(Overlay::Divergence { reading: None, opened: screen.ui.now });
    assert!(screen.frame().contains("no world line here"), "{}", screen.frame());
}

#[tokio::test]
async fn the_network_dive_is_typed_whole_and_turns_the_stack_map_into_a_wireframe() {
    let mut screen = screen("dive", json!({}));
    assert_eq!(found(&screen, "DIVE"), [Run::Dive], "only it, typed whole");
    assert!(found(&screen, "").iter().all(|run| *run != Run::Dive));
    keys::run(&mut screen.ui, &mut screen.controller, &Run::Dive);
    assert!(screen.ui.dive && matches!(screen.ui.overlay, Some(Overlay::Stack { .. })), "it opens the stack map");
    let frame = screen.frame();
    assert!(frame.contains("⌁ NETWORK DIVE") && frame.contains("Orders"), "{frame}");
    keys::run(&mut screen.ui, &mut screen.controller, &Run::Dive);
    assert!(!screen.ui.dive && !screen.frame().contains("NETWORK DIVE"), "the word again surfaces");
}
