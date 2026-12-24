//! An app running outside lazyrunner (#52): the panel offers `a adopts · ! kills`, an adopted column is dashed with
//! an `ext` chip and shows its probe, CPU and memory where a console would be, `s` lets it go, it says `gone` once it
//! exits, and the port map offers `a` on a port held by the app itself, running elsewhere.

use std::time::Duration;

use lazyrunner_core::run::Event;
use lazyrunner_core::run::app::{External, Status};
use lazyrunner_core::run::controller::Conflict;
use lazyrunner_core::run::net::{Listening, Owner};
use serde_json::json;

use super::super::Overlay;
use super::super::actions::{self, Run};
use super::{Screen, screen};

const PID: u32 = 4120;
const VISUAL_STUDIO: &str = "Visual Studio";
const WIDE: (u16, u16) = (160, 40);

/// The second app with a port: its key and port.
fn second(screen: &Screen) -> (String, u16) {
    let controller = &screen.controller;
    let mut ported = controller.apps.iter().filter_map(|app| Some((app.key.clone(), controller.port(&app.key)?)));
    ported.nth(1).expect("two apps with ports")
}

fn adopted(screen: &mut Screen, gone: bool) {
    let (key, _) = second(screen);
    let index = screen.controller.index(&key).unwrap();
    let state = &mut screen.controller.states[index];
    state.status = if gone { Status::Exited(None) } else { Status::Running };
    state.started_at = Some(screen.ui.now - Duration::from_secs(5));
    let external = External { pid: PID, name: "Orders.Api.exe".into(), from: VISUAL_STUDIO.into(), gone, log: None };
    state.external = Some(external);
    state.cpu_history.extend([2.0, 4.0, 3.0]);
    screen.ui.focus = index;
}

fn runs(screen: &Screen) -> Vec<Run> {
    actions::defaults(&screen.ui, &screen.controller).into_iter().map(|action| action.run).collect()
}

#[tokio::test]
async fn the_panel_offers_to_adopt_an_app_running_outside_before_killing_it() {
    let mut screen = screen("adopt-offer", json!({}));
    let (key, port) = second(&screen);
    let name = screen.controller.app(&key).unwrap().name.clone();
    let from = Some(VISUAL_STUDIO.to_string());
    screen.controller.conflicts.push(Conflict {
        key,
        port,
        pid: PID,
        name: "Orders.Api.exe".into(),
        from,
        held_by: None,
    });
    let frame = screen.render(WIDE.0, WIDE.1);
    let said = format!("{name} is running outside lazyrunner ({VISUAL_STUDIO}, PID {PID})");
    assert!(frame.contains(&said) && frame.contains(" a  adopts") && frame.contains(" !  kills"), "{frame}");
    assert!(frame.find(" adopts") < frame.find(" kills"), "the safe choice first: {frame}");
    assert!(runs(&screen).contains(&Run::Adopt) && runs(&screen).contains(&Run::KillPortUser));
    screen.press("a");
    assert!(screen.controller.conflicts.is_empty(), "a took the offer");
    assert!(screen.last_log().contains("any more"), "nothing holds it here: {}", screen.last_log());
}

#[tokio::test]
async fn without_an_app_of_its_own_holding_the_port_there_is_nothing_to_adopt() {
    let mut screen = screen("adopt-none", json!({}));
    let (key, port) = second(&screen);
    screen.controller.conflicts.push(Conflict {
        key,
        port,
        pid: PID,
        name: "node.exe".into(),
        from: None,
        held_by: None,
    });
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("is used by node.exe (PID 4120)") && !frame.contains("adopts"), "{frame}");
    assert!(!runs(&screen).contains(&Run::Adopt));
}

#[tokio::test]
async fn an_adopted_column_is_dashed_says_ext_and_shows_what_is_known_instead_of_a_console() {
    let mut screen = screen("adopt-column", json!({ "nerdIcons": false }));
    adopted(&mut screen, false);
    let frame = screen.render(WIDE.0, WIDE.1);
    for said in ["◆ ext", "running outside lazyrunner · Visual Studio · PID 4120", "response", "cpu 3 %", "memory"]
    {
        assert!(frame.contains(said), "{said}: {frame}");
    }
    assert!(frame.contains('┇') && frame.contains('┅'), "its border dashed, heavy as it's focused: {frame}");
    assert!(frame.contains("let go"), "s lets it go: {frame}");
    insta::assert_snapshot!("adopted_column", frame);
}

#[tokio::test]
async fn once_it_exits_outside_the_column_says_gone_and_u_starts_it_here() {
    let mut screen = screen("adopt-gone", json!({ "nerdIcons": false }));
    adopted(&mut screen, true);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("✗ gone") && frame.contains("start here"), "{frame}");
    assert!(!frame.contains("◆ ext"), "{frame}");
}

#[tokio::test]
async fn the_port_map_offers_a_on_a_port_held_by_the_app_itself_running_elsewhere() {
    let mut screen = screen("adopt-ports", json!({}));
    let (_, port) = second(&screen);
    let mut listening = Listening::default();
    listening.ports.insert(port, Owner { pid: PID, name: "Orders.Api.exe".into() });
    listening.commands.insert(PID, "Orders.Api.exe".into());
    listening.from.insert(PID, VISUAL_STUDIO.into());
    screen.controller.handle(Event::Listening(listening));
    screen.press("P");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Ports { .. })));
    let frame = screen.render(150, 40);
    assert!(frame.contains("a adopt it · ! stop it"), "{frame}");
    assert!(frame.contains("a adopts it (from this repo)"), "the keys: {frame}");
    screen.press("a");
    // It looks again who holds the port: nobody, or a program that really does here (the sample's own app, in its test).
    let answers = [format!("Port {port}"), "doesn't run from this repo".into()];
    assert!(answers.iter().any(|answer| screen.last_log().contains(answer)), "{}", screen.last_log());
}
