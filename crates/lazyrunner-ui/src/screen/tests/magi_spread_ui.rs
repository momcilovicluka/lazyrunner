//! What a change to the code map's picked box affects, spreading a step of the graph a beat in NERV mode: the boxes and
//! lines it reaches, the count in the DAMAGE FORECAST, a cycle's parts once, nothing for a change that affects nothing,
//! what a filter hides said, one working-out per pick - all of it at once with reduced motion, none of it plainly.

use std::time::Duration;

use lazyrunner_core::run::code::Link;

use super::super::Overlay;
use super::super::magi::labels::Labels;
use super::super::theme::Theme;
use super::Screen;
use super::magi_code_ui::coded;
use super::magi_screens_ui::{nerv, no_new_pixels, shown};
use super::magi_ui::buffer;

const KERNEL: &str = "dotnet:src/Shared.Kernel/Shared.Kernel.csproj";
const API: &str = "dotnet:src/Orders.Api/Orders.Api.csproj";
const WIDE: (u16, u16) = (170, 44);
const MIDDLE: (u16, u16) = (120, 35);
const BEAT: Duration = Duration::from_millis(350);
const SETTLED: Duration = Duration::from_secs(5);

fn pick(screen: &mut Screen, id: &str) {
    match &mut screen.ui.overlay {
        Some(Overlay::Code(view)) => view.picked = Some(id.into()),
        _ => panic!("no code map"),
    }
}

/// The projects in NERV mode with Shared.Kernel picked, which six use: three directly, three a step further.
fn kernel() -> Screen {
    let mut screen = coded();
    pick(&mut screen, KERNEL);
    nerv(&mut screen, true);
    screen
}

/// The same with motion on, its level's own opening motion over and the spread just set off.
fn spreading() -> Screen {
    let mut screen = kernel();
    screen.ui.motion.enabled = true;
    pick(&mut screen, API);
    wide(&mut screen);
    screen.ui.now += SETTLED;
    pick(&mut screen, KERNEL);
    wide(&mut screen);
    screen
}

fn wide(screen: &mut Screen) -> String {
    screen.render(WIDE.0, WIDE.1)
}

fn animating(screen: &Screen) -> bool {
    super::super::code::animating(&screen.ui, &screen.controller)
}

/// How many boxes are tagged with `step`.
fn tagged(frame: &str, step: usize) -> usize {
    frame.matches(&format!("┤ +{step} ├")).count()
}

#[tokio::test]
async fn with_reduced_motion_all_a_change_affects_shows_at_once_and_only_in_nerv_mode() {
    let mut screen = kernel();
    nerv(&mut screen, false);
    let plain = wide(&mut screen);
    nerv(&mut screen, true);
    let frame = wide(&mut screen);
    no_new_pixels(&plain, &frame);
    assert!(plain.contains("a change here affects 6 projects, 1 test project ·") && !plain.contains("┤ +"), "{plain}");
    assert!(frame.contains(&shown("被害予測 · DAMAGE FORECAST: 6 projects · 1 test project · 2 steps")), "{frame}");
    assert_eq!((tagged(&frame, 1), tagged(&frame, 2)), (3, 3), "{frame}");
    assert!(screen.render(MIDDLE.0, MIDDLE.1).contains("╱─+2───╲"), "a small box's tag is short");
    assert!(!frame.contains('◆') && !animating(&screen), "it stands still: {frame}");
    insta::assert_snapshot!("nerv_spread_170", frame);
    insta::assert_snapshot!("nerv_spread_120", screen.render(MIDDLE.0, MIDDLE.1));
    insta::assert_snapshot!("nerv_spread_80", screen.render(80, MIDDLE.1));
    let small = screen.render(80, 24);
    assert!(small.contains("6 projects"), "{small}");
}

#[tokio::test]
async fn it_spreads_a_step_each_beat_and_then_stands_still() {
    let mut screen = spreading();
    let mut seen = Vec::new();
    for _ in 0..4 {
        let frame = wide(&mut screen);
        let said = frame.split("FORECAST: ").nth(1).and_then(|rest| rest.split(" · src").next()).unwrap_or_default();
        seen.push((tagged(&frame, 1), tagged(&frame, 2), said.to_string(), animating(&screen)));
        screen.ui.now += BEAT;
    }
    let expected = [
        (0, 0, "0/6 projects · 1 test project · step 0/2", true),
        (3, 0, "3/6 projects · 1 test project · step 1/2", true),
        (3, 3, "6 projects · 1 test project · 2 steps", true),
        (3, 3, "6 projects · 1 test project · 2 steps", false),
    ];
    assert_eq!(seen, expected.map(|(one, two, said, moves)| (one, two, said.to_string(), moves)));
    let settled = wide(&mut screen);
    screen.ui.reduced_motion = true;
    assert_eq!(settled, wide(&mut screen), "where it ends is what reduced motion shows");
    assert!(!settled.contains('◆'), "no head is left on a line: {settled}");
}

#[tokio::test]
async fn between_the_beats_it_moves_every_frame() {
    let mut screen = spreading();
    screen.ui.now += BEAT / 4;
    let first = wide(&mut screen);
    assert_eq!(first.matches('◆').count(), 1, "data's line; Orders.Core's is behind its plate: {first}");
    screen.ui.now += Duration::from_millis(33);
    assert_ne!(first, wide(&mut screen));
    insta::assert_snapshot!("nerv_spread_under_way_170", {
        screen.ui.now += BEAT;
        wide(&mut screen)
    });
}

#[tokio::test]
async fn a_change_that_affects_nothing_says_so_and_nothing_moves() {
    let mut screen = spreading();
    pick(&mut screen, API);
    let frame = wide(&mut screen);
    assert!(frame.contains("DAMAGE FORECAST: 0 projects · 0 test projects · src"), "{frame}");
    assert!(!frame.contains("┤ +") && !frame.contains('◆') && !animating(&screen), "{frame}");
}

#[tokio::test]
async fn what_a_filter_hides_is_counted_and_a_filter_or_a_zoom_does_not_set_it_off_again() {
    let mut screen = spreading();
    screen.ui.now += SETTLED;
    screen.press("t");
    let frame = wide(&mut screen);
    assert!(frame.contains("6 projects · 1 test project · 2 steps · 1 not shown"), "still over, one hidden: {frame}");
    screen.ui.now += SETTLED;
    screen.press("z z");
    screen.ui.now += SETTLED;
    let names = wide(&mut screen);
    assert!(names.contains("2 steps") && !animating(&screen), "{names}");
}

#[tokio::test]
async fn what_it_reaches_is_amber_on_the_map_and_its_minimap_and_a_cycle_stays_red() {
    let mut screen = kernel();
    let cells = buffer(&mut screen, WIDE);
    let row = |y: u16| (0..WIDE.0).map(|x| cells[(x, y)].symbol()).collect::<String>();
    // The colour of the border left of the box that says `name`.
    let border = |name: &str| {
        let y = (0..WIDE.1).find(|&y| row(y).contains(name)).expect("its row");
        let at = row(y).split(name).next().map_or(0, |before| before.chars().count()) as u16;
        (0..at).rev().map(|x| &cells[(x, y)]).find(|cell| matches!(cell.symbol(), "│" | "┆")).expect("its side").fg
    };
    let amber = cells.content.iter().find(|cell| cell.symbol() == "┤").expect("a tag").fg;
    assert_eq!((border("■ Orders.Api"), border("■ Orders.Tests")), (amber, amber));
    assert!(border("▲ data") == border("▲ ui") && border("▲ data") != amber, "their cycle is still told");
    let mini = |screen: &mut Screen| {
        let cells = buffer(screen, (80, MIDDLE.1));
        cells.content.iter().filter(|cell| matches!(cell.symbol(), "▪" | "■") && cell.fg == amber).count()
    };
    assert!(mini(&mut screen) > 0, "the boxes out of view too");
    nerv(&mut screen, false);
    assert_eq!(mini(&mut screen), 0);
}

#[tokio::test]
async fn it_is_worked_out_once_until_the_map_changes() {
    let mut screen = kernel();
    wide(&mut screen);
    let steps = |screen: &Screen| screen.ui.magi.nerv.spread.as_ref().map(|spread| spread.links.as_ptr());
    let before = steps(&screen);
    screen.ui.now += SETTLED;
    wide(&mut screen);
    assert_eq!(before, steps(&screen), "the same one, frames on");
    let mut map = screen.controller.code_map().cloned().unwrap_or_default();
    map.links.retain(|link: &Link| link.to != 1);
    screen.controller.set_code_map(map);
    let frame = wide(&mut screen);
    assert!(frame.contains("DAMAGE FORECAST: 5 projects · 0 test projects"), "Orders.Tests no longer: {frame}");
}

#[tokio::test]
async fn it_reads_without_colour_and_in_english() {
    let mut screen = kernel();
    screen.ui.theme = Theme::no_color();
    screen.ui.magi.labels = Some(Labels { english: true });
    let frame = wide(&mut screen);
    assert!(frame.contains(" DAMAGE FORECAST: 6 projects") && tagged(&frame, 2) == 3, "{frame}");
}
