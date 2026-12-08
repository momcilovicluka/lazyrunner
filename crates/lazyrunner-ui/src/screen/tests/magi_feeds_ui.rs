//! NERV mode beyond its screens: a screen change switches feeds - a scanline sweeping the new screen in - where the
//! plain screens slide, and never with reduced motion; the apps' panes record, an error or a warning marked in the
//! gutter; the settings are the operational parameters.

use std::time::Duration;

use lazyrunner_core::run::app::Status as AppStatus;
use serde_json::json;

use super::super::magi::{self, labels::Labels};
use super::magi_screens_ui::{nerv, shown};
use super::{Screen, screen};

/// Problems open, then Requests asked for: the change starts on the next frame.
fn switching(config: serde_json::Value) -> Screen {
    let mut screen = screen("nerv-feeds", config);
    screen.ui.motion.enabled = true;
    screen.press("E");
    screen.frame();
    screen.press("H");
    screen.frame();
    screen
}

fn scanlines(frame: &str) -> usize {
    frame.lines().filter(|line| line.contains("━━━━━━━━━━━━━━━━━━━━")).count()
}

#[tokio::test]
async fn a_screen_change_switches_feeds_in_nerv_mode() {
    let mut screen = switching(json!({}));
    nerv(&mut screen, true);
    screen.ui.now += Duration::from_millis(100);
    let halfway = screen.frame();
    assert_eq!(scanlines(&halfway), 1, "one scanline sweeping: {halfway}");
    let line = halfway.lines().position(|line| line.contains("━━━━━━━━━━━━━━━━━━━━")).unwrap_or_default();
    assert!(
        halfway.lines().skip(line + 1).take(5).all(|row| row.trim().is_empty() || row.contains("L O G S")),
        "nothing under it yet: {halfway}"
    );
    screen.ui.now += Duration::from_millis(60);
    let later = screen.frame();
    let moved = later.lines().position(|line| line.contains("━━━━━━━━━━━━━━━━━━━━")).unwrap_or_default();
    assert!(moved > line, "it sweeps down every frame: {line} then {moved}");
    screen.ui.now += Duration::from_millis(200);
    assert_eq!(scanlines(&screen.frame()), 0, "then the screen, whole");
}

#[tokio::test]
async fn plainly_the_screens_slide_and_with_reduced_motion_nothing_moves() {
    let mut screen = switching(json!({}));
    screen.ui.now += Duration::from_millis(100);
    assert_eq!(scanlines(&screen.frame()), 0, "plain screens slide");
    let mut still = switching(json!({ "reducedMotion": true }));
    nerv(&mut still, true);
    still.ui.now += Duration::from_millis(100);
    assert_eq!(scanlines(&still.frame()), 0, "no feed switching with reduced motion");
}

#[tokio::test]
async fn in_nerv_mode_the_panes_record_with_their_alerts_in_the_gutter() {
    let mut screen = screen("nerv-recorder", json!({}));
    let now = screen.ui.now;
    let state = &mut screen.controller.states[0];
    state.status = AppStatus::Running;
    for line in ["12:00:00.000 ERR  boom", "12:00:00.000 WRN  slow", "12:00:00.000 INF  GET /"] {
        state.output.push(line, now);
    }
    let plain = screen.frame();
    assert!(!plain.contains("RECORDING") && plain.contains("12:00:00.000 ERR  boom"), "{plain}");
    nerv(&mut screen, true);
    let frame = screen.frame();
    assert!(frame.contains("● RECORDING"), "{frame}");
    for said in ["警告 12:00:00.000 ERR  boom", "注意 12:00:00.000 WRN  slow"] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    assert!(!frame.contains(&shown("警告 12:00:00.000 INF")), "info isn't marked: {frame}");
    assert!(magi::screens::animating(&screen.ui, &screen.controller), "the dot breathes while lines arrive");
    screen.ui.now += Duration::from_secs(3);
    assert!(!magi::screens::animating(&screen.ui, &screen.controller), "and rests when they stop");
    screen.ui.magi.labels = Some(Labels { english: true });
    assert!(screen.frame().contains("ALERT 12:00:00.000 ERR  boom"), "{}", screen.frame());
}

#[tokio::test]
async fn in_nerv_mode_the_settings_are_the_operational_parameters() {
    let mut screen = super::settings_ui::settings_screen("nerv-settings", json!({ "frameRate": 144 }));
    screen.press(", Tab j j l");
    let plain = screen.frame();
    assert!(!plain.contains("OPERATIONAL") && plain.contains("●━━ off") && plain.contains("━━● on"), "{plain}");
    nerv(&mut screen, true);
    let frame = screen.frame();
    let said = ["作戦 · OPERATIONAL PARAMETERS", "STARTUP", "▸ DISPLAY", "●━━ 無効 DISABLED", "━━● 有効 ENABLED"];
    for said in said.into_iter().chain(["Frame rate", "144"]) {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    screen.ui.magi.labels = Some(Labels { english: true });
    let frame = screen.frame();
    assert!(frame.contains(" OPERATIONAL PARAMETERS ") && frame.contains("━━● ENABLED"), "{frame}");
}
