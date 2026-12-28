//! Every endpoint compared in NERV mode, as 位相差 · PHASE: the heading's figures and plate, a line for each endpoint
//! in view bending to its time difference - beside the list, over it on a narrower screen, none on a small one - with
//! every row, key and word of the plain list kept, the lines growing in and none moving with reduced motion.

use std::time::Duration;

use lazyrunner_core::run::compare_all::{Answers, Ending, Row, State as Progress};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::{Color, Modifier};
use serde_json::json;

use super::super::compare_all_paint::animating;
use super::super::magi::canvas::{Palette, Rgb};
use super::super::magi::labels::Labels;
use super::super::mouse::Target;
use super::super::theme::{C, Theme};
use super::Screen;
use super::compare_all_ui::{answered, endpoints, mixed, run, same};
use super::magi_screens_ui::{nerv, no_new_pixels, shown};

const LARGE: (u16, u16) = (170, 44);
const MIDDLE: (u16, u16) = (120, 35);
const SMALL: (u16, u16) = (80, 24);
const ENDS: &str = "◀ LONGER HERE";

/// The sample's endpoints compared, those that answer the same listed too.
fn compared(label: &str) -> Screen {
    let mut screen = endpoints(label, json!({}));
    screen.press("C");
    mixed(&mut screen);
    screen.press("v");
    screen
}

fn dressed(screen: &mut Screen, (width, height): (u16, u16)) -> String {
    nerv(screen, false);
    let plain = screen.render(width, height);
    assert!(!plain.contains("PHASE") && plain.contains("Every endpoint"), "{plain}");
    nerv(screen, true);
    let frame = screen.render(width, height);
    no_new_pixels(&plain, &frame);
    frame
}

fn line<'a>(frame: &'a str, text: &str) -> &'a str {
    frame.lines().find(|line| line.contains(text)).unwrap_or_else(|| panic!("{text}: {frame}"))
}

/// `count` endpoints compared, each `ms` here and there.
fn many(screen: &mut Screen, count: usize, ms: impl Fn(usize) -> (f64, f64)) {
    let run = run(screen);
    let first = run.now.rows[0].clone();
    run.now.rows = (0..count)
        .map(|at| {
            let mut target = (*first.target).clone();
            target.request.endpoint = format!("/api/things/{at:02}");
            target.request.path = target.request.endpoint.clone();
            let differs = Answers { counted: 1, first: Some("$.total".into()), ..same(ms(at)) };
            Row { target: target.into(), state: Progress::Done(differs) }
        })
        .collect();
    run.landed = vec![None; count];
}

/// No answer yet, however quickly the sample's port refused.
fn waiting(screen: &mut Screen) {
    let run = run(screen);
    run.now.rows.iter_mut().for_each(|row| row.state = Progress::Waiting);
    run.now.ending = None;
    run.landed.fill(None);
}

#[tokio::test]
async fn each_endpoint_s_line_bends_to_its_time_difference_beside_the_list() {
    let mut screen = compared("phase-large");
    let frame = dressed(&mut screen, LARGE);
    for said in ["位相差 · PHASE   main ║ sample-fix", "位相差 OUT OF PHASE", "╔", ENDS] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    assert!(frame.contains("IN PHASE 2/4   WORST 40.0× SLOWER HERE   LOST 1"), "{frame}");
    assert!(line(&frame, "/api/products").contains(" ───╳ "), "no answer: {frame}");
    assert!(line(&frame, "/api/stock/{id}").contains('◀'), "past eight times: {frame}");
    assert!(line(&frame, "/api/customers").contains('┐'), "{frame}");
    for kept in [
        "2 differ · 1 didn't answer · 1 slower here · 1 the same",
        "5 endpoints compared in 1.4 s",
        "$.items[id=4]",
        "31 ms",
        "DELETE /api/orders/{id}",
        "a download",
        "Billing isn't running here",
        "Enter in full",
    ] {
        assert!(frame.contains(kept), "{kept}: {frame}");
    }
    insta::assert_snapshot!("nerv_phase", frame);
}

#[tokio::test]
async fn a_narrower_screen_has_the_worst_lines_over_the_list_and_a_small_one_only_the_figures() {
    let mut screen = compared("phase-middle");
    let frame = dressed(&mut screen, MIDDLE);
    assert!(frame.contains(ENDS) && frame.contains(&shown("位相差 OUT OF PHASE")), "{frame}");
    assert_eq!(frame.matches("/api/customers ").count(), 2, "over the list and in it: {frame}");
    insta::assert_snapshot!("nerv_phase_120", frame);
    let small = dressed(&mut screen, SMALL);
    assert!(!small.contains(ENDS) && small.contains("IN PHASE 2/4"), "{small}");
    assert!(small.contains(&shown("位相差 OUT OF PHASE")) && small.contains("/api/customers"), "{small}");
    insta::assert_snapshot!("nerv_phase_80", small);
    for (width, height) in [(60, 15), (40, 10), (138, 24), (250, 60), (170, 20)] {
        screen.press("g");
        for _ in 0..10 {
            let frame = screen.render(width, height);
            assert!(frame.contains("/api/") || width < 60, "{width}x{height}: {frame}");
            screen.press("j");
        }
    }
}

#[tokio::test]
async fn only_the_endpoints_in_view_get_a_line_and_the_ruler_stays() {
    let mut screen = compared("phase-many");
    many(&mut screen, 60, |at| (20.0, 20.0 * f64::from(u32::try_from(at % 6).unwrap() + 1) / 2.0));
    nerv(&mut screen, true);
    for keys in ["g", "Ctrl+d Ctrl+d", "G"] {
        screen.press(keys);
        let frame = screen.render(LARGE.0, LARGE.1);
        assert!(frame.contains(ENDS), "after {keys}: {frame}");
        let bends = |line: &&str| line.contains(['┐', '┤']) && !line.contains("/api/things/");
        assert_eq!(frame.lines().filter(bends).count(), 0, "a line leaves its own row: {frame}");
    }
    screen.press("g");
    insta::assert_snapshot!("nerv_phase_many", screen.render(LARGE.0, LARGE.1));
}

#[tokio::test]
async fn a_line_is_red_for_its_rank_and_never_for_its_length() {
    let mut screen = compared("phase-colours");
    answered(&mut screen, &[("/api/customers", Progress::Done(same((31.0, 12.0))))]);
    nerv(&mut screen, true);
    let frame = screen.render(LARGE.0, LARGE.1);
    assert!(!frame.contains("WORST") && frame.contains("IN PHASE 5/5"), "2.6 times but only 19 ms: {frame}");
    assert!(frame.contains(&shown("同相 IN PHASE")), "{frame}");
    let mut terminal = Terminal::new(TestBackend::new(LARGE.0, LARGE.1)).unwrap();
    terminal.draw(|frame| super::super::draw(frame, &mut screen.ui, &screen.controller)).unwrap();
    let cells = terminal.backend().buffer().clone();
    let bends: Vec<Option<Color>> = cells
        .content
        .iter()
        .filter(|cell| cell.symbol() == "┐" || cell.symbol() == "┤")
        .map(|cell| cell.style().fg)
        .collect();
    let good = |back| screen.ui.theme.style(C::Green, back).fg;
    assert_eq!(bends.len(), 5, "{frame}");
    assert!(bends.iter().all(|fg| *fg == good(None) || *fg == good(Some(C::FocusBack))), "{bends:?}");
}

#[tokio::test]
async fn the_selection_bar_runs_on_through_the_plot_and_a_click_there_picks_the_endpoint() {
    let mut screen = compared("phase-bar");
    nerv(&mut screen, true);
    screen.press("j j");
    let mut terminal = Terminal::new(TestBackend::new(LARGE.0, LARGE.1)).unwrap();
    terminal.draw(|frame| super::super::draw(frame, &mut screen.ui, &screen.controller)).unwrap();
    let cells = terminal.backend().buffer().clone();
    let row = (0..LARGE.1)
        .find(|y| (0..LARGE.0).map(|x| cells[(x, *y)].symbol()).collect::<String>().contains("~ /api/orders/{id}"))
        .unwrap();
    let bar = cells[(10, row)].bg;
    assert!(bar != Color::Reset && (0..LARGE.0 - 1).all(|x| cells[(x, row)].bg == bar), "one bar");
    let hit = screen.ui.hits.iter().find(|hit| hit.y == row && hit.x > 120).map(|hit| hit.target);
    assert_eq!(hit, Some(Target::Item(2)));
}

#[tokio::test]
async fn all_the_same_is_in_phase_and_nothing_compared_says_nothing() {
    let mut screen = endpoints("phase-same", json!({}));
    screen.press("C");
    answered(&mut screen, &[]);
    let frame = dressed(&mut screen, LARGE);
    assert!(frame.contains(&shown("同相 IN PHASE")) && frame.contains("✓ All 5 endpoints answer the same"), "{frame}");
    assert!(!frame.contains(ENDS), "no endpoint listed, no plot: {frame}");
    let run = run(&mut screen);
    run.now.rows.iter_mut().for_each(|row| row.state = Progress::Waiting);
    run.now.ending = Some(Ending::Stopped);
    let frame = screen.render(LARGE.0, LARGE.1);
    assert!(frame.contains("IN PHASE –") && !frame.contains('╔') && frame.contains("None was compared"), "{frame}");
}

#[tokio::test]
async fn a_line_grows_out_of_its_row_as_its_answer_comes_and_stands_at_once_with_reduced_motion() {
    let mut screen = endpoints("phase-motion", json!({}));
    nerv(&mut screen, true);
    screen.ui.motion.enabled = true;
    screen.press("C");
    screen.render(LARGE.0, LARGE.1);
    screen.ui.now += Duration::from_secs(1);
    waiting(&mut screen);
    let going = screen.render(LARGE.0, LARGE.1);
    assert!(going.contains(&shown("測定中 MEASURING")) && going.contains("╎"), "{going}");
    mixed(&mut screen);
    let bent = |frame: &str| line(frame, "~ /api/orders/{id}").contains('┐');
    let mut before = String::new();
    for _ in 0..3 {
        screen.ui.now += Duration::from_millis(50);
        let frame = screen.render(LARGE.0, LARGE.1);
        assert!(animating(&screen.ui) && !bent(&frame) && frame != before, "on its way: {frame}");
        before = frame;
    }
    screen.ui.now += Duration::from_secs(1);
    let settled = screen.render(LARGE.0, LARGE.1);
    assert!(bent(&settled) && !animating(&screen.ui), "{settled}");

    let mut still = endpoints("phase-still", json!({ "reducedMotion": true }));
    nerv(&mut still, true);
    still.ui.motion.enabled = true;
    still.press("C");
    mixed(&mut still);
    assert!(!animating(&still.ui) && bent(&still.render(LARGE.0, LARGE.1)), "there at once");
}

#[tokio::test]
async fn english_labels_and_no_color_say_the_same() {
    let mut screen = compared("phase-english");
    nerv(&mut screen, true);
    screen.ui.magi.labels = Some(Labels { english: true });
    let english = screen.render(LARGE.0, LARGE.1);
    assert!(english.contains(" PHASE   main ║ sample-fix") && english.contains("OUT OF PHASE"), "{english}");
    assert!(!english.contains('位'), "{english}");
    screen.ui.theme = Theme::no_color();
    let mut terminal = Terminal::new(TestBackend::new(LARGE.0, LARGE.1)).unwrap();
    terminal.draw(|frame| super::super::draw(frame, &mut screen.ui, &screen.controller)).unwrap();
    let cells = terminal.backend().buffer().clone();
    let above = |frame: &str| frame.lines().take_while(|line| !line.contains("L O G S")).collect::<Vec<_>>().join("\n");
    assert_eq!(above(&crate::dump::text(&cells)), above(&english), "the same glyphs");
    assert!(cells.content.iter().all(|cell| !matches!(cell.fg, Color::Rgb(..))), "no colour of its own");
    let bar = cells.content.iter().filter(|cell| cell.modifier.contains(Modifier::REVERSED)).count();
    assert!(bar >= usize::from(LARGE.0) - 1, "the picked line in reverse video, plot and all: {bar}");
}

#[tokio::test]
async fn it_wears_a_light_theme_s_colours_and_paints_no_background() {
    let mut screen = compared("phase-light");
    screen.ui.set_theme("rei");
    nerv(&mut screen, true);
    let palette = Palette::of(&screen.ui.theme);
    let mut terminal = Terminal::new(TestBackend::new(LARGE.0, LARGE.1)).unwrap();
    terminal.draw(|frame| super::super::draw(frame, &mut screen.ui, &screen.controller)).unwrap();
    let cells = terminal.backend().buffer().clone();
    let wears = |(r, g, b): Rgb| cells.content.iter().any(|cell| cell.fg == Color::Rgb(r, g, b));
    assert!(wears(palette.accent) && wears(palette.accent_dim) && wears(palette.bad), "in rei's");
    assert!(!wears(Palette::MAGI.accent) && !wears(Palette::MAGI.accent_dim), "never MAGI's own");
    assert!(cells.content.iter().all(|cell| cell.bg != Color::Rgb(0, 0, 0)));
}
