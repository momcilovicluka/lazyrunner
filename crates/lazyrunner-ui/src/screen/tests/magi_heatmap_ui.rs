//! The heat map in NERV mode, as LOAD FIELD: its shades the weight of a line, each said in the legend whatever the width,
//! what happened tagged on the axis without two tags meeting, the picked cell in a plate with its load - an unknown
//! time said and never a zero, an empty cell quiet - and none of it outside NERV mode.

use std::time::Duration;

use jiff::Timestamp;
use lazyrunner_core::run::moments::Kind;
use lazyrunner_core::run::requests::Finished;
use ratatui::style::Color;

use super::super::magi::labels::Labels;
use super::super::theme::Theme;
use super::Screen;
use super::heatmap_ui::{NOW, at, note, serve, served};
use super::magi_screens_ui::{nerv, no_new_pixels, shown};
use super::magi_ui::buffer;

const WIDE: (u16, u16) = (170, 44);
const MIDDLE: (u16, u16) = (120, 35);
const NARROW: (u16, u16) = (80, 35);
const SMALL: (u16, u16) = (80, 24);
const SHADES: [char; 4] = ['░', '▒', '▓', '█'];
const WEIGHTS: [char; 4] = ['┊', '│', '┃', '║'];

fn row(frame: &str, wanted: &str) -> String {
    frame.lines().find(|line| line.contains(wanted)).unwrap_or_default().to_string()
}

fn axis(frame: &str) -> String {
    row(frame, "────")
}

fn field() -> Screen {
    let mut screen = served();
    nerv(&mut screen, true);
    screen
}

fn wide(screen: &mut Screen) -> String {
    screen.render(WIDE.0, WIDE.1)
}

/// The picked cell's plate, its three rows.
fn plate(screen: &mut Screen) -> String {
    let frame = wide(screen);
    let top = frame.lines().position(|line| line.contains('╔')).unwrap_or_else(|| panic!("no plate: {frame}"));
    frame.lines().skip(top).take(3).collect::<Vec<_>>().join("\n")
}

#[tokio::test]
async fn the_shades_are_line_weights_in_the_same_cells_only_in_nerv_mode() {
    let mut screen = served();
    let (plain, plain_wide) = (screen.render(MIDDLE.0, MIDDLE.1), wide(&mut screen));
    nerv(&mut screen, true);
    let (frame, frame_wide) = (screen.render(MIDDLE.0, MIDDLE.1), wide(&mut screen));
    no_new_pixels(&plain, &frame);
    assert!(frame.contains(&shown("負荷分布 · LOAD FIELD")) && !plain.contains("LOAD"), "{frame}");
    let weighed = |line: String| -> String {
        line.chars().map(|c| SHADES.iter().position(|shade| *shade == c).map_or(c, |at| WEIGHTS[at])).collect()
    };
    for endpoint in ["GET    /api/orders/{id}", "GET    /api/invoices/{id}"] {
        assert_eq!(weighed(row(&plain, endpoint)), row(&frame, endpoint), "every cell where it was: {frame}");
        let once: String = row(&plain_wide, endpoint).replace("▒▒", "│ ").replace("░░", "┊ ").replace("██", "║ ");
        assert_eq!(once.trim_end(), row(&frame_wide, endpoint).trim_end(), "a line once a cell: {frame_wide}");
    }
    assert!(!frame.contains(SHADES) && !frame_wide.contains(SHADES), "{frame}");
    insta::assert_snapshot!("nerv_heatmap_170", frame_wide);
    insta::assert_snapshot!("nerv_heatmap_120", frame);
    insta::assert_snapshot!("nerv_heatmap_80", screen.render(NARROW.0, NARROW.1));
    insta::assert_snapshot!("nerv_heatmap_80x24", screen.render(SMALL.0, SMALL.1));
}

#[tokio::test]
async fn a_thin_line_is_drawn_brighter_than_its_shade_and_a_hotter_one_brighter_still() {
    let mut screen = served();
    let light = |screen: &mut Screen, glyph: char| {
        let cells = buffer(screen, MIDDLE);
        let glyph = glyph.to_string();
        // The legend's sample, the first of them: the grid's cells may be under the cursor.
        match cells.content.iter().find(|cell| cell.symbol() == glyph).expect("in the legend").fg {
            Color::Rgb(r, g, b) => u32::from(r) + u32::from(g) + u32::from(b),
            other => panic!("{other:?}"),
        }
    };
    let shades = SHADES.map(|glyph| light(&mut screen, glyph));
    nerv(&mut screen, true);
    let lines = WEIGHTS.map(|glyph| light(&mut screen, glyph));
    assert!(lines[0] > shades[0] && lines.is_sorted(), "{lines:?} {shades:?}");
}

#[tokio::test]
async fn the_legend_says_what_each_weight_means_at_every_width() {
    let mut screen = field();
    let odd = Finished { method: "GET".into(), path: "/api/odd".into(), status: 200, ms: None, ..Finished::default() };
    screen.controller.requests.add("orders", odd, at(NOW).to_zoned_datetime(jiff::tz::TimeZone::system()));
    for _ in 0..7 {
        serve(&mut screen, "orders", "/api/orders/42", (200, 10.0), at(NOW));
    }
    let metrics = [
        "? not logged  ┊ <50  │ <200  ┃ <1000  ║ slower",
        "· none  ┊ <10  │ <25  ┃ <50  ║ more",
        "┊ <2  │ <4  ┃ <6  ║ 8 at most",
    ];
    for said in metrics {
        for (cells, rows) in [WIDE, MIDDLE, SMALL] {
            let frame = screen.render(cells, rows);
            assert!(frame.contains(said), "{said} at {cells}: {frame}");
        }
        assert!(wide(&mut screen).contains(" 10 s a column · the last 10 minutes "), "with room for it all");
        screen.press("v");
    }
}

#[tokio::test]
async fn what_happened_is_tagged_beside_its_mark() {
    let mut screen = served();
    let plain = axis(&wide(&mut screen));
    nerv(&mut screen, true);
    let tagged = axis(&wide(&mut screen));
    for tag in ["⎇ BRANCH ├─", "─┤ RESTARTED +1 ▸", "─┤ ALERT !"] {
        assert!(tagged.contains(tag), "{tag}: {tagged}");
    }
    let place = |line: &str, mark| line.chars().position(|c| c == mark);
    for mark in ['⎇', '▸', '!'] {
        assert_eq!(place(&plain, mark), place(&tagged, mark), "{mark} stays in its column");
    }
    assert_eq!(plain.chars().count(), tagged.chars().count());
}

#[tokio::test]
async fn many_moments_keep_their_marks_and_their_tags_never_meet() {
    let mut screen = served();
    let long_ago = screen.ui.started;
    let ago = |seconds| at(NOW) - Duration::from_secs(seconds);
    for seconds in [15, 32, 45, 62, 200, 210, 220, 230] {
        note(&mut screen, Kind::Built, Some("orders"), "Orders built in 9s", ago(seconds), long_ago);
    }
    note(&mut screen, Kind::BuildFailed, Some("shop"), "Shop build failed: 2 errors", ago(62), long_ago);
    let marks = |line: &str| line.chars().filter(|c| ['⚒', '⎇', '▸', '!'].contains(c)).count();
    for (cells, rows) in [WIDE, MIDDLE, SMALL] {
        nerv(&mut screen, false);
        let plain = axis(&screen.render(cells, rows));
        nerv(&mut screen, true);
        let tagged = axis(&screen.render(cells, rows));
        assert_eq!(marks(&plain), marks(&tagged), "{tagged}");
        assert!(tagged.contains(" BRANCH ") && !tagged.contains("ALERT"), "none where there's no room: {tagged}");
        assert!(!["├┤", "├⚒", "├!", "⚒┤", "!┤"].iter().any(|met| tagged.contains(met)), "{tagged}");
    }
    insta::assert_snapshot!("nerv_heatmap_moments_170", wide(&mut screen));
}

#[tokio::test]
async fn the_picked_cell_has_a_plate_with_its_load_and_every_figure() {
    let mut screen = field();
    let hot = plate(&mut screen);
    assert!(hot.contains(&shown("負荷 LOAD 4/4")), "{hot}");
    for kept in ["GET /api/orders/{id}", "1 request ·", "p95 1200 ms", "0 5xx", "09:41:20–09:41:30"] {
        assert!(hot.contains(kept), "a single request is told as it is - {kept}: {hot}");
    }
    screen.press("j h");
    assert!(plate(&mut screen).contains("LOAD 2/4"));
    assert!(wide(&mut screen).contains("! 09:41:15 Billing 5xx 50%"), "what happened then stays under it");
    screen.press("v");
    assert!(plate(&mut screen).contains("LOAD 4/4"), "half of them failed");
    screen.press("k l");
    assert!(plate(&mut screen).contains("LOAD 0/4"), "none of these did");
}

#[tokio::test]
async fn a_narrow_plate_keeps_every_figure_of_the_line() {
    let mut screen = served();
    let said = |frame: &str| row(frame, "p50 1200 ms");
    let plain = screen.render(SMALL.0, SMALL.1);
    nerv(&mut screen, true);
    let frame = screen.render(SMALL.0, SMALL.1);
    assert!(said(&frame).trim_end().ends_with("p95 1200 ms · 0 5xx") && frame.contains("LOAD 4/4"), "{frame}");
    assert_eq!(said(&plain), said(&frame));
}

#[tokio::test]
async fn an_empty_cell_is_quiet_and_a_fast_one_is_not() {
    let mut screen = field();
    screen.press("Home");
    let empty = plate(&mut screen);
    assert!(
        empty.contains(&shown("空白 QUIET")) && empty.contains("no requests") && !empty.contains("LOAD"),
        "{empty}"
    );
    serve(&mut screen, "orders", "/api/fast", (200, 0.0), at(NOW));
    screen.press("G End");
    let fast = plate(&mut screen);
    assert!(fast.contains("/api/fast") && fast.contains("LOAD 1/4"), "{fast}");
    assert!(row(&wide(&mut screen), "GET    /api/fast").contains('┊'));
}

#[tokio::test]
async fn a_time_nobody_logged_stays_unknown_and_is_no_zero() {
    let mut screen = field();
    let odd = Finished { method: "GET".into(), path: "/api/odd".into(), status: 200, ms: None, ..Finished::default() };
    screen.controller.requests.add("orders", odd, at(NOW).to_zoned_datetime(jiff::tz::TimeZone::system()));
    screen.press("G");
    let line = row(&wide(&mut screen), "GET    /api/odd");
    assert!(line.contains('?') && !line.contains(WEIGHTS), "{line}");
    let odd = plate(&mut screen);
    assert!(odd.contains(&shown("不明 UNKNOWN")) && odd.contains("time not logged"), "{odd}");
    assert!(!odd.contains("LOAD") && !odd.contains("0 ms"), "{odd}");
    screen.press("v v");
    assert!(plate(&mut screen).contains("LOAD 3/4"), "how many there were is known: one, of two at most");
}

#[tokio::test]
async fn the_plate_never_takes_a_short_screens_rows() {
    let mut screen = served();
    for each in 0..12 {
        serve(&mut screen, "orders", &format!("/api/of-{}", (b'a' + each) as char), (200, 5.0), at(NOW));
    }
    let listed = |frame: &str| frame.lines().filter(|line| line.contains("GET    /api/")).count();
    let plain = screen.render(SMALL.0, SMALL.1);
    nerv(&mut screen, true);
    let frame = screen.render(SMALL.0, SMALL.1);
    assert_eq!(listed(&plain), listed(&frame), "{frame}");
    assert!(!frame.contains('╔') && frame.contains("1 request · p50 1200 ms"), "{frame}");
    assert!(listed(&wide(&mut screen)) == 14 && wide(&mut screen).contains('╔'));
}

#[tokio::test]
async fn it_holds_at_every_zoom_with_a_filter_and_with_nothing_to_show() {
    let mut screen = field();
    screen.press("- - -");
    for seconds in [60, 30, 10, 5, 2, 1] {
        for (cells, rows) in [WIDE, SMALL] {
            let frame = screen.render(cells, rows);
            assert!(frame.contains(&format!("{seconds} s a column")) && !frame.contains(SHADES), "{frame}");
        }
        screen.press("+");
    }
    screen.press("- - - / i n v Enter");
    let frame = wide(&mut screen);
    assert!(frame.contains("/api/invoices/{id}") && !frame.contains("/api/orders/{id}"), "{frame}");
    assert!(plate(&mut screen).contains("/api/invoices/{id}"));
    screen.press("Esc / z z z Enter");
    let none = wide(&mut screen);
    assert!(none.contains("No requests that match the filters in the last 10 minutes"), "{none}");
    assert!(none.contains("LOAD FIELD") && !none.contains('╔') && !none.contains('├'), "{none}");
}

#[tokio::test]
async fn a_mark_drops_onto_the_axis_beside_a_tag_that_stands_still() {
    let mut screen = field();
    screen.ui.motion.enabled = true;
    wide(&mut screen);
    screen.ui.now += Duration::from_secs(1);
    let (now, when): (_, Timestamp) = (screen.ui.now, at((9, 36, 0)));
    note(&mut screen, Kind::BuildFailed, Some("billing"), "Billing build failed: 2 errors", when, now);
    for millis in [0, 100, 160, 210, 400] {
        screen.ui.now = now + Duration::from_millis(millis);
        let frame = wide(&mut screen);
        assert!(axis(&frame).contains("─┤ BUILD FAILED "), "{millis} ms: {frame}");
    }
    screen.ui.reduced_motion = true;
    assert!(!super::super::heatmap_motion::animating(&screen.ui), "and with reduced motion nothing asks for frames");
}

#[tokio::test]
async fn it_reads_in_english_alone_and_without_colours() {
    let mut screen = field();
    screen.ui.magi.labels = Some(Labels { english: true });
    let frame = wide(&mut screen);
    assert!(frame.contains("LOAD FIELD") && frame.contains(" LOAD 4/4 "), "{frame}");
    assert!(!frame.contains(['負', '空', '不']), "{frame}");
    screen.ui.theme = Theme::no_color();
    let (bare, body) = (wide(&mut screen), |frame: &str| frame.split("L O G S").next().map(str::to_string));
    assert_eq!(body(&bare), body(&frame), "the weights say it alone");
}
