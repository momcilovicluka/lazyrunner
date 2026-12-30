//! A Rust or Java app's build over the code map (#95): what had nothing to compile, what it stopped at, and what its
//! tool didn't say, each in words of its own; and any build's boxes filling against their usual time.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::json;

use lazyrunner_core::run::build_map::{BuildRun, ProjectRun, Tool};
use lazyrunner_core::run::history::Kind;
use ratatui::style::Color;

use super::magi_screens_ui::nerv;
use super::{Screen, agent, screen, with_code};

/// Orders.Api -> Orders.Core -> Shared.Kernel built by `tool`: when each started and was done.
fn built(tool: Tool, times: [(Option<f64>, Option<f64>); 3]) -> BuildRun {
    let named = [("Orders.Api", vec![1]), ("Orders.Core", vec![2]), ("Shared.Kernel", Vec::new())];
    let projects = named.into_iter().zip(times).map(|((name, references), (started_at, done_at))| ProjectRun {
        name: name.into(),
        path: PathBuf::from(format!("/work/sample/src/{name}/{name}.csproj")),
        references,
        started_at,
        done_at,
        ..ProjectRun::default()
    });
    BuildRun::of("orders", "Orders", tool, projects.collect())
}

fn shown(screen: &mut Screen, run: BuildRun) -> String {
    screen.controller.build_runs.insert("orders".into(), run);
    screen.frame()
}

#[tokio::test]
async fn a_build_says_what_was_up_to_date_and_what_it_didnt_finish() {
    let mut screen = screen("build-map-languages", json!({ "layout": "stacked" }));
    with_code(&mut screen);
    let mut run = built(Tool::Cargo, [(None, None), (Some(1.0), None), (None, Some(1.0))]);
    run.projects[2].is_up_to_date = true;
    screen.controller.build_runs.insert("orders".into(), run.clone());
    screen.press("Alt+b w");
    let frame = screen.frame();
    assert!(frame.contains("✓ up to date") && frame.contains("building") && frame.contains("queued"), "{frame}");
    run.finish(5.0, false);
    let frame = shown(&mut screen, run);
    assert!(frame.contains("Orders build failed after 5.0s (1/3 built)"), "{frame}");
    assert!(frame.contains("■ not finished") && frame.contains("– not built"), "{frame}");
    let answer = agent(&mut screen, "build_map", json!({ "app": "Orders" }), None);
    let states: Vec<&str> =
        answer["result"]["projects"].as_array().unwrap().iter().filter_map(|own| own["state"].as_str()).collect();
    assert_eq!(states, ["skipped", "unfinished", "up_to_date"], "{answer}");
}

#[tokio::test]
async fn modules_built_one_after_another_have_no_critical_path() {
    let mut screen = screen("build-map-modules", json!({ "layout": "stacked" }));
    with_code(&mut screen);
    let mut run = built(Tool::Gradle, [(Some(6.0), Some(7.0)), (Some(2.0), Some(5.0)), (Some(0.5), Some(2.0))]);
    run.finish(8.0, true);
    screen.controller.build_runs.insert("orders".into(), run);
    screen.press("Alt+b");
    let frame = screen.frame();
    assert!(frame.contains("Orders built in 8.0s") && frame.contains("✓ 3.0s"), "{frame}");
    assert!(!frame.contains("critical path"), "{frame}");
}

const KERNEL: &str = "Shared.Kernel";

/// Orders' build, begun `ago`, only Shared.Kernel able to compile yet; it usually takes `usual` seconds.
fn building(label: &str, ago: Duration, usual: Option<f64>) -> Screen {
    let mut screen = screen(label, json!({ "layout": "stacked" }));
    with_code(&mut screen);
    for _ in 0..usual.map_or(0, |_| 2) {
        let seconds = usual.unwrap_or_default();
        screen.controller.durations.add(Kind::Project, "orders/Shared.Kernel", KERNEL, seconds, true);
    }
    screen.controller.builds_began.insert("orders".into(), screen.ui.now - ago);
    screen.controller.build_runs.insert("orders".into(), built(Tool::Dotnet, [(None, None); 3]));
    screen.press("Alt+b");
    screen
}

/// The backgrounds of Shared.Kernel's box on the line of its name, between its borders; of its name alone when bare.
fn inside(screen: &mut Screen) -> Vec<Color> {
    let (buffer, area) = screen.cells();
    let symbol = |x: u16, y: u16| buffer[(x, y)].symbol();
    let row = |y: u16| (0..area.width).map(|x| symbol(x, y)).collect::<Vec<_>>();
    let name: Vec<String> = KERNEL.chars().map(String::from).collect();
    let (x, y) = (5..area.height)
        .find_map(|y| row(y).windows(name.len()).position(|cells| cells == name).map(|x| (x as u16, y)))
        .unwrap_or_else(|| panic!("its box: {}", (0..area.height).map(|y| row(y).concat() + "\n").collect::<String>()));
    let end = x + KERNEL.len() as u16;
    let side = |mut at: u16, step: i32| {
        while symbol(at, y) != "│" {
            at = at.checked_add_signed(step as i16).filter(|at| *at < area.width)?;
        }
        Some(at)
    };
    let boxed = (y > 0 && symbol(x, y - 1) == "─").then(|| side(x, -1).zip(side(end, 1))).flatten();
    let (from, to) = boxed.map_or((x, end), |(left, right)| (left + 1, right));
    (from..to).map(|x| buffer[(x, y)].bg).collect()
}

fn filled(cells: &[Color]) -> usize {
    cells.iter().filter(|back| matches!(back, Color::Rgb(..))).count()
}

fn green((r, g, b): (u8, u8, u8)) -> bool {
    g > r && g > b
}

fn rgb(color: Color) -> (u8, u8, u8) {
    match color {
        Color::Rgb(r, g, b) => (r, g, b),
        other => panic!("not filled: {other:?}"),
    }
}

#[tokio::test]
async fn a_building_box_fills_against_its_usual_time_and_its_edge_moves_within_a_cell() {
    let mut screen = building("fill", Duration::from_secs(4), Some(8.0));
    let half = inside(&mut screen);
    assert_eq!(filled(&half), half.len().div_ceil(2), "four seconds of eight: {half:?}");
    assert!(matches!(half[0], Color::Rgb(..)) && green(rgb(half[0])), "from its left: {half:?}");
    let edge = filled(&half) - 1;
    screen.ui.now += Duration::from_millis(100);
    let later = inside(&mut screen);
    assert_eq!(half[0], later[0]);
    assert_ne!(half[edge..], later[edge..], "a tenth of a second moves its edge");
    let frame = screen.frame();
    assert!(frame.contains("building · 4.1s · usual 8.0s"), "and in words under the map: {frame}");
}

#[tokio::test]
async fn past_its_usual_time_a_box_is_amber_and_says_so_as_wide_as_before() {
    let mut screen = building("fill-over", Duration::from_secs(7), Some(8.0));
    let before = screen.frame();
    let wide = inside(&mut screen).len();
    screen.ui.now += Duration::from_secs(5);
    let frame = screen.frame();
    let cells = inside(&mut screen);
    assert!(before.contains("building") && !before.contains("overtime"), "{before}");
    assert!(frame.contains("overtime · 12s · usual 8.0s"), "{frame}");
    assert_eq!((cells.len(), filled(&cells)), (wide, wide), "all of it, and no wider: {frame}");
    let (r, g, b) = rgb(cells[0]);
    assert!(r >= g && g > b, "amber: {cells:?}");
}

#[tokio::test]
async fn without_a_usual_time_a_box_does_not_fill() {
    let mut screen = building("fill-new", Duration::from_secs(4), None);
    assert_eq!(filled(&inside(&mut screen)), 0);
    let frame = screen.frame();
    assert!(frame.contains("building · 4.0s") && !frame.contains("usual"), "its time so far alone: {frame}");
}

/// The screen with motion on, two seconds later: its opening is over.
fn moving(mut screen: Screen) -> Screen {
    (screen.ui.motion.enabled, screen.ui.reduced_motion) = (true, false);
    screen.frame();
    screen.ui.now += Duration::from_secs(2);
    screen
}

#[tokio::test]
async fn a_done_boxs_tint_fades_and_a_failed_ones_goes_at_once() {
    let mut screen = moving(building("fill-done", Duration::from_secs(2), Some(8.0)));
    let full = rgb(inside(&mut screen)[0]);
    let run = screen.controller.build_runs.get_mut("orders").unwrap();
    run.built(KERNEL, 4.0);
    run.finish(4.0, true);
    screen.ui.now += Duration::from_millis(200);
    let half = rgb(inside(&mut screen)[0]);
    assert!(half.1 < full.1 && green(half), "{full:?} then {half:?}");
    assert!(super::super::code::animating(&screen.ui, &screen.controller), "over, but still fading");
    assert!(screen.frame().contains("✓ 4.0s"), "{}", screen.frame());
    screen.ui.now += Duration::from_secs(5);
    assert_eq!(filled(&inside(&mut screen)), 0);
    assert!(!super::super::code::animating(&screen.ui, &screen.controller), "then it stands still");

    let mut screen = moving(building("fill-failed", Duration::from_secs(2), Some(8.0)));
    screen.controller.build_runs.get_mut("orders").unwrap().projects[2].failed = true;
    assert_eq!(filled(&inside(&mut screen)), 0);
}

#[tokio::test]
async fn with_reduced_motion_a_box_still_fills_but_does_not_fade() {
    let mut screen = building("fill-still", Duration::from_secs(4), Some(8.0));
    screen.ui.reduced_motion = true;
    assert!(filled(&inside(&mut screen)) > 0);
    assert!(!super::super::code::animating(&screen.ui, &screen.controller));
    screen.controller.build_runs.get_mut("orders").unwrap().built(KERNEL, 4.0);
    assert_eq!(filled(&inside(&mut screen)), 0);
}

#[tokio::test]
async fn the_overviews_names_fill_too_and_nothing_does_in_nerv_mode() {
    let mut screen = building("fill-bare", Duration::from_secs(4), Some(8.0));
    screen.press("h z z");
    assert!(screen.frame().contains("overview (Z)"), "{}", screen.frame());
    let bare = inside(&mut screen);
    assert!(filled(&bare) > 0 && filled(&bare) < bare.len(), "{bare:?}");
    screen.ui.now += Duration::from_secs(8);
    assert!(screen.frame().contains("▲ "), "past its usual, by its mark: {}", screen.frame());
    nerv(&mut screen, true);
    screen.press("Z Z");
    let frame = screen.frame();
    assert!(frame.contains("ENTRY PLUG") && !frame.contains("overtime"), "the plug says it: {frame}");
}
