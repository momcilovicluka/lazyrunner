//! The audit as an Angel scan and the faults as an experiment, in NERV mode: the patterns, the BLOOD TYPE card, the
//! SIGMA UNITS with their POLLUTED AREA, the strand while a scan runs, TARGET SILENCED; the faults' plates, BERSERK
//! chaos and the stripes while any is set - only while NERV mode is on, every figure kept, English alone when asked.

use lazyrunner_core::profile::AppKind;
use lazyrunner_core::run::Event;
use lazyrunner_core::run::audit::{Advisory, Fix, Package, Severity};
use serde_json::json;

use super::super::Overlay;
use super::super::magi::{self, labels::Labels};
use super::magi_screens_ui::{both, nerv, no_new_pixels, shown};
use super::{Screen, screen};

fn package(name: &str, current: &str, latest: &str, severity: Option<Severity>) -> Package {
    Package {
        name: name.into(),
        current: current.into(),
        wanted: Some(current.into()),
        latest: Some(latest.into()),
        direct: true,
        severity,
        advisories: Vec::new(),
        fix: None,
        ..Package::default()
    }
}

/// Billing with a high finding and an outdated package, Orders with the outdated one only; the audit open on
/// Billing's packages.
pub(super) fn audited() -> Screen {
    let mut screen = screen("nerv-audit", json!({}));
    let mut json_lib = package("Example.Json", "12.0.1", "13.0.4", Some(Severity::High));
    json_lib.advisories = vec![Advisory {
        id: "GHSA-aaaa-bbbb-cccc".into(),
        url: "https://github.com/advisories/GHSA-aaaa-bbbb-cccc".into(),
        title: String::new(),
        severity: Severity::High,
        range: String::new(),
    }];
    json_lib.fix = Some(Fix { package: "Example.Json".into(), version: "13.0.4".into(), major: true });
    let old = package("Example.Old", "1.0.0", "1.2.0", None);
    let (first, second) = (screen.controller.apps[0].key.clone(), screen.controller.apps[1].key.clone());
    screen.controller.handle(Event::Audit { key: first, result: Ok(vec![old.clone()].into()) });
    screen.controller.handle(Event::Audit { key: second, result: Ok(vec![json_lib, old].into()) });
    screen.press("A l");
    screen
}

#[tokio::test]
async fn the_audit_is_an_angel_scan_only_in_nerv_mode() {
    let mut screen = audited();
    let (plain, frame, narrow) = both(&mut screen);
    assert!(!plain.contains(&shown("青")) && plain.contains("▕HIGH▏") && plain.contains(" APPS"), "{plain}");
    for said in [
        "使徒識別 · AUDIT",
        "青 · HIGH",
        "旧式 · OUTDATED",
        "SIGMA UNITS",
        "POLLUTED AREA",
        "BLOOD TYPE : BLUE",
        "使徒 · ANGEL IDENTIFIED",
        "GHSA-aaaa-bbbb-cccc · HIGH",
        "╔",
        "╚",
    ] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    for kept in ["Example.Json", "Example.Old", "12.0.1", "13.0.4", "direct dependency of Billing", "1 high"] {
        assert!(frame.contains(kept), "every figure stays - {kept}: {frame}");
    }
    let polluted = frame.lines().position(|line| line.contains("POLLUTED AREA")).unwrap();
    assert!(frame.lines().nth(polluted - 1).is_some_and(|line| line.contains("Billing")), "under the worst: {frame}");
    insta::assert_snapshot!("nerv_audit", frame);
    insta::assert_snapshot!("nerv_audit_80", narrow);

    let key = screen.controller.apps[1].key.clone();
    screen
        .controller
        .handle(Event::Audit { key, result: Ok(vec![package("Example.Old", "1.0.0", "1.2.0", None)].into()) });
    let frame = screen.frame();
    assert!(frame.contains(&shown("目標沈黙 · TARGET SILENCED")) && frame.contains("Example.Json"), "{frame}");
    assert!(!frame.contains("POLLUTED AREA"), "nothing high left: {frame}");
}

#[tokio::test]
async fn a_scan_reads_a_strand_down_the_edge_every_frame_but_never_with_reduced_motion() {
    let mut screen = audited();
    let key = screen.controller.apps[0].key.clone();
    screen.controller.pretend_auditing(&key);
    nerv(&mut screen, false);
    let plain = screen.frame();
    assert!(plain.contains("scanning") && !plain.contains("ANALYZING"), "{plain}");
    nerv(&mut screen, true);
    let frame = screen.frame();
    assert!(frame.contains(&shown("解析中 · ANALYZING")), "{frame}");
    let edge: String = frame.lines().skip(1).take(6).filter_map(|line| line.trim_end().chars().last()).collect();
    assert_eq!(edge, "GATTAC", "the strand down the right edge: {frame}");
    no_new_pixels(&plain, &frame);
    screen.ui.motion.enabled = true;
    assert!(magi::animating(&screen.ui, &screen.controller));
    let first = screen.frame();
    screen.ui.now += std::time::Duration::from_millis(250);
    assert_ne!(first, screen.frame(), "the strand reads on");
    screen.ui.reduced_motion = true;
    assert!(!magi::animating(&screen.ui, &screen.controller));
}

#[tokio::test]
async fn english_alone_drops_the_patterns_japanese() {
    let mut screen = audited();
    nerv(&mut screen, true);
    screen.ui.magi.labels = Some(Labels { english: true });
    let frame = screen.frame();
    assert!(frame.contains(" HIGH") && frame.contains("ANGEL IDENTIFIED") && frame.contains("OUTDATED"), "{frame}");
    assert!(!frame.contains(&shown("青")) && !frame.contains(&shown("旧式")), "{frame}");
}

#[tokio::test]
async fn the_faults_are_an_experiment_with_plates_and_stripes() {
    let mut screen = screen("nerv-faults", json!({}));
    let npm = screen.controller.apps.iter().position(|app| matches!(app.kind, AppKind::Npm { .. })).unwrap();
    screen.ui.overlay = Some(Overlay::Stack { index: npm, opened: screen.ui.now });
    screen.press("f");
    nerv(&mut screen, true);
    let empty = screen.render(160, 40);
    assert!(!empty.contains("╱╱╱"), "no stripes before a fault is set: {empty}");
    screen.press("Down Down Backspace Backspace Backspace 5 0 3 Enter");
    nerv(&mut screen, false);
    let plain = screen.render(160, 40);
    nerv(&mut screen, true);
    let frame = screen.render(160, 40);
    no_new_pixels(&plain, &frame);
    assert!(!plain.contains("REFUSED") && plain.contains("503"), "{plain}");
    for said in ["拒絶 REFUSED 503", "╱╱╱ ", " ╱╱╱", "503"] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    insta::assert_snapshot!("nerv_faults", frame);
    screen.press("Up Up Up Right Right Right Right");
    let chaos = screen.render(160, 40);
    assert!(chaos.contains(&shown("chaos · 暴走 BERSERK")), "{chaos}");
    screen.press("Esc");
    let map = screen.render(160, 40);
    assert!(map.contains(&shown("実験中 · EXPERIMENT")), "{map}");
    screen.press("F");
    assert!(!screen.render(160, 40).contains(&shown("実験中")), "none set, no experiment");
}
