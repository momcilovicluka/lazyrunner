//! The code map as a schematic and the flame chart as a heat analysis, in NERV mode: cut corners, LAYER down the side,
//! the picked box's path lit, the cycle's and the broken rule's plates, DAMAGE FORECAST and LINKS; the capture's sight,
//! the frames segmented, OVERHEAT, the level bars over the SAFETY LINE and the compared captures' band - only while
//! NERV mode is on, every figure kept, English alone when asked.

use std::time::Duration;

use serde_json::json;

use super::super::Overlay;
use super::super::magi::{self, labels::Labels};
use super::magi_screens_ui::{nerv, no_new_pixels, shown};
use super::{Screen, capture, screen, with_code};

pub(super) fn coded() -> Screen {
    let mut screen = screen("nerv-code", json!({}));
    with_code(&mut screen);
    screen.press("K Tab a");
    screen
}

#[tokio::test]
async fn the_code_map_is_a_schematic_only_in_nerv_mode() {
    let mut screen = coded();
    nerv(&mut screen, false);
    let plain = screen.frame();
    nerv(&mut screen, true);
    let frame = screen.frame();
    no_new_pixels(&plain, &frame);
    assert!(!plain.contains("DAMAGE") && plain.contains("→ uses Orders.Core, Shared.Kernel"), "{plain}");
    for said in [
        "系統図 · CODE MAP",
        "被害予測 · DAMAGE FORECAST: 0 projects · 0 test projects",
        "接続 · LINKS → Orders.Core, Shared.Kernel",
        "╱",
        "╲",
    ] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    for kept in ["Orders.Api", "Orders.Core", "Shared.Kernel", "depends on 2 (2 in all) · used by 0 (0 in all)"] {
        assert!(frame.contains(kept), "every figure stays - {kept}: {frame}");
    }
    let side: String =
        frame.lines().filter_map(|line| line.chars().next().filter(char::is_ascii_alphanumeric)).collect();
    assert!(side.contains("LAYER2"), "LAYER down the left edge: {side:?}\n{frame}");
    insta::assert_snapshot!("nerv_code", frame);
    let wide = screen.render(200, 40);
    assert!(wide.contains(&shown("循環 · CYCLE")) || wide.contains(&shown("違反 · RULE BREAK")), "{wide}");
    insta::assert_snapshot!("nerv_code_200", wide);
}

#[tokio::test]
async fn english_alone_drops_the_schematic_s_japanese() {
    let mut screen = coded();
    nerv(&mut screen, true);
    screen.ui.magi.labels = Some(Labels { english: true });
    let frame = screen.frame();
    assert!(frame.contains("DAMAGE FORECAST: 0 projects") && frame.contains("LINKS → Orders.Core"), "{frame}");
    assert!(!frame.contains(&shown("被害予測")) && !frame.contains(&shown("接続")), "{frame}");
}

pub(super) fn flamed() -> Screen {
    let mut screen = screen("nerv-flame", json!({}));
    let kept = vec![capture("2026-11-12T12:00:00+01:00", 600, 200), capture("2026-11-12T12:05:00+01:00", 900, 100)];
    screen.controller.profiles.insert("orders".into(), kept);
    screen.controller.last_profiled = Some(("orders".into(), screen.ui.now));
    screen.frame();
    screen
}

#[tokio::test]
async fn the_flame_chart_is_a_heat_analysis_only_in_nerv_mode() {
    let mut screen = flamed();
    assert!(matches!(screen.ui.overlay, Some(Overlay::Flame(_))));
    nerv(&mut screen, false);
    let plain = screen.render(150, 40);
    nerv(&mut screen, true);
    let frame = screen.render(150, 40);
    no_new_pixels(&plain, &frame);
    assert!(!plain.contains("OVERHEAT") && !plain.contains('┊'), "{plain}");
    for said in ["熱源分析 · FLAME", "過熱 OVERHEAT", "┊", "╌ SAFETY LINE", "┃"] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    for kept in ["Quote.Total", "Shop.Pricing 100%", "TOP FRAMES BY SELF TIME", "1000 ms on the CPU"] {
        assert!(frame.contains(kept), "every figure stays - {kept}: {frame}");
    }
    insta::assert_snapshot!("nerv_flame", frame);

    screen.press("c");
    let compared = screen.render(150, 40);
    let quote =
        compared.lines().find(|line| line.contains("Quote.Total") && line.contains("OVERHEAT")).unwrap_or_default();
    assert!(quote.contains(&shown("過熱 OVERHEAT  ▲ +300 ms")), "at its right end: {compared}");
    for said in [" + 1000 ms ", " − 800 ms", "▲ +300 ms"] {
        assert!(compared.contains(&shown(said)), "{said}: {compared}");
    }
    insta::assert_snapshot!("nerv_flame_compared", compared);
}

/// The contour's row: the one right over the chart's top frames, as wide as the chart.
fn contour(frame: &str, cells: usize) -> String {
    let lines: Vec<&str> = frame.lines().collect();
    let top = lines.iter().position(|line| line.contains("Program.Main")).expect("the chart") - 2;
    lines[top].chars().take(cells).collect()
}

#[tokio::test]
async fn the_contour_rises_over_a_frame_that_got_slower_and_falls_over_a_faster_one() {
    let mut screen = flamed();
    nerv(&mut screen, true);
    screen.press("c");
    let chart = 102;
    let frame = screen.render(150, 40);
    let expected = format!("{}{}", "⠉".repeat(92), "⣀".repeat(10));
    assert_eq!(contour(&frame, chart), expected, "Quote.Total +300 ms, Rules.Tax −100 ms: {frame}");
    assert!(frame.contains("⠉ slower  ⣀ faster  ─ the same"), "{frame}");
    screen.press("k k l Enter");
    let zoomed = screen.render(150, 40);
    assert!(zoomed.lines().any(|line| line.starts_with(&"⣀".repeat(chart))), "Rules.Tax alone: {zoomed}");
    nerv(&mut screen, false);
    assert!(!screen.render(150, 40).contains("⣀⣀"), "none outside NERV mode");
}

#[tokio::test]
async fn a_contour_over_what_did_not_change_is_flat_and_never_moves_by_itself() {
    let mut screen = flamed();
    let kept = vec![capture("2026-11-12T12:00:00+01:00", 900, 100), capture("2026-11-12T12:05:00+01:00", 920, 100)];
    screen.controller.profiles.insert("orders".into(), kept);
    nerv(&mut screen, true);
    screen.press("c");
    let frame = screen.render(150, 40);
    let flat = contour(&frame, 102);
    assert!(flat.starts_with("⠒⠒⠒") && flat.ends_with("───"), "a little slower, and the same: {frame}");
    screen.ui.motion.enabled = true;
    screen.ui.now += Duration::from_secs(5);
    let first = screen.render(150, 40);
    assert!(!magi::animating(&screen.ui, &screen.controller), "nothing drifts");
    screen.ui.now += Duration::from_millis(500);
    assert_eq!(first, screen.render(150, 40));
}

#[tokio::test]
async fn at_eighty_columns_the_contour_has_the_chart_s_width_and_both_totals_stay() {
    let mut screen = flamed();
    nerv(&mut screen, true);
    screen.press("c");
    let frame = screen.render(80, 40);
    assert_eq!(contour(&frame, 79).chars().filter(|c| "⠉⣀".contains(*c)).count(), 79, "{frame}");
    assert!(frame.contains(" + 1000 ms ") && frame.contains(" − 800 ms"), "{frame}");
    insta::assert_snapshot!("nerv_flame_compared_80", frame);
}

#[tokio::test]
async fn a_capture_under_way_shows_its_sight_in_the_column() {
    let mut screen = screen("nerv-capture", json!({}));
    let started = screen.ui.now - Duration::from_secs(4);
    screen.controller.pretend_profiling("orders", started, 10);
    nerv(&mut screen, false);
    let plain = screen.render(320, 40);
    assert!(plain.contains("◉ profiling") && !plain.contains("CAPTURE"), "{plain}");
    nerv(&mut screen, true);
    let frame = screen.render(320, 40);
    assert!(frame.contains(&shown("⌖ 捕捉 CAPTURE ⢎⡱")) && frame.contains("6 s"), "{frame}");
}

/// A build over the code map in NERV mode: every project an entry plug, full once built, empty while queued; the
/// critical path the ACTIVITY LIMIT; none of it once the build is over, nor plainly.
#[tokio::test]
async fn a_build_fills_entry_plugs_in_nerv_mode() {
    use lazyrunner_core::run::build_map::{BuildRun, ProjectRun};
    use std::path::PathBuf;
    let mut screen = screen("nerv-plugs", json!({ "layout": "stacked" }));
    with_code(&mut screen);
    let project = |name: &str, references: Vec<usize>, done_at: Option<f64>| ProjectRun {
        name: name.into(),
        path: PathBuf::from(format!("/work/sample/src/{name}/{name}.csproj")),
        references,
        done_at,
        ..ProjectRun::default()
    };
    let run = BuildRun {
        key: "orders".into(),
        app: "Orders".into(),
        at: "2026-11-10T09:41:07+01:00".into(),
        projects: vec![
            project("Orders.Api", vec![1], None),
            project("Orders.Core", vec![2], None),
            project("Shared.Kernel", Vec::new(), Some(4.0)),
        ],
        ..BuildRun::default()
    };
    screen.controller.build_runs.insert("orders".into(), run);
    screen.press("Alt+b");
    nerv(&mut screen, false);
    let plain = screen.frame();
    nerv(&mut screen, true);
    let frame = screen.frame();
    no_new_pixels(&plain, &frame);
    assert!(!plain.contains("ENTRY PLUG") && plain.contains("· queued"), "{plain}");
    assert!(frame.contains(&shown("挿入 · ENTRY PLUG ▱▱▱▱▱▱ · queued")), "{frame}");
    assert!(frame.lines().any(|line| line.contains("▱▱▱▱▱▱") && line.contains("building")), "{frame}");
    screen.controller.build_runs.get_mut("orders").unwrap().built("Orders.Core", 9.0);
    let frame = screen.frame();
    assert!(frame.contains(&shown("挿入 · ENTRY PLUG ▰▰▰▰▰▰ ✓ 5.0s")), "built, the plug's full: {frame}");
    let built = screen.controller.build_runs.get_mut("orders").unwrap();
    built.built("Orders.Api", 11.0);
    built.finish(12.0, true);
    let frame = screen.frame();
    assert!(!frame.contains("ENTRY PLUG"), "the plugs go with the build: {frame}");
    assert!(frame.contains(&shown("活動限界 · ACTIVITY LIMIT")) && !frame.contains("critical path"), "{frame}");
    screen.ui.magi.labels = Some(Labels { english: true });
    assert!(screen.frame().contains("ACTIVITY LIMIT"), "{}", screen.frame());
}
