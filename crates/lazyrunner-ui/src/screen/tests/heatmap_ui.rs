//! H's heatmap tab (#122): the endpoints over time with their marks on the axis, the cursor and the line about its
//! cell, `v` `s` `+` `-`, `Enter` to a cell's requests and back, `y`'s table, the mouse, `get_view heatmap`, and the
//! motion - each part of it, and none with reduced motion.

use std::time::{Duration, Instant};

use jiff::Timestamp;
use lazyrunner_core::run::heatmap::{Metric, Sort};
use lazyrunner_core::run::moments::{Kind, Moment};
use lazyrunner_core::run::requests::Finished;
use ratatui::style::Color;
use serde_json::json;

use super::super::Overlay;
use super::super::mouse::{Target, click_at};
use super::super::requests::Tab;
use super::{Screen, agent, screen};

const WIDE: (u16, u16) = (160, 26);
/// The sample's clock: the grid's last column starts at 09:41:20.
pub(super) const NOW: (i8, i8, i8) = (9, 41, 27);

pub(super) fn at((hour, minute, second): (i8, i8, i8)) -> Timestamp {
    let day = jiff::civil::date(2026, 10, 22).at(hour, minute, second, 0);
    day.to_zoned_datetime(jiff::tz::TimeZone::system()).unwrap().timestamp()
}

pub(super) fn serve(screen: &mut Screen, app: &str, path: &str, (status, ms): (u16, f64), when: Timestamp) {
    let request = Finished { method: "GET".into(), path: path.into(), status, ms: Some(ms), ..Finished::default() };
    screen.controller.requests.add(app, request, when.to_zoned_datetime(jiff::tz::TimeZone::system()));
}

pub(super) fn note(screen: &mut Screen, kind: Kind, app: Option<&str>, text: &str, when: Timestamp, seen: Instant) {
    let moment = Moment { at: when, seen, kind, app: app.map(str::to_string), text: text.into() };
    screen.controller.moments.items.push_back(moment);
}

/// Orders serving steadily, slower after its restart, and Billing failing as an alert fires; the tab open.
pub(super) fn served() -> Screen {
    served_with(json!({}))
}

fn served_with(config: serde_json::Value) -> Screen {
    let mut screen = screen("heatmap", config);
    assert!(screen.controller.moments.items.is_empty(), "opening isn't on the axis");
    let now = at(NOW);
    screen.ui.heatmap.clock = Some((screen.ui.now, now));
    for back in 0..30 {
        let when = now - Duration::from_secs(20 * back + 4);
        let ms = if back < 6 { 1200.0 } else { 10.0 + back as f64 * 6.0 };
        serve(&mut screen, "orders", "/api/orders/42", (200, ms), when);
    }
    for back in 0..3 {
        let when = now - Duration::from_secs(10 * back + 12);
        serve(&mut screen, "billing", "/api/invoices/7", (500, 40.0), when);
        serve(&mut screen, "billing", "/api/invoices/8", (200, 90.0), when);
    }
    let long_ago = screen.ui.started;
    let ago = |seconds| now - Duration::from_secs(seconds);
    note(&mut screen, Kind::Branch, None, "branch main → fix", ago(300), long_ago);
    note(&mut screen, Kind::Built, Some("orders"), "Orders built in 9s", ago(125), long_ago);
    note(&mut screen, Kind::Restarted, Some("orders"), "Orders started again", ago(122), long_ago);
    note(&mut screen, Kind::Alert, Some("billing"), "Billing 5xx 50%, over its 5% target", ago(12), long_ago);
    screen.press("H Tab Tab Tab");
    screen
}

fn tab(screen: &Screen) -> Option<Tab> {
    match &screen.ui.overlay {
        Some(Overlay::Requests(view)) => Some(view.tab),
        _ => None,
    }
}

fn row(frame: &str, wanted: &str) -> String {
    frame.lines().find(|line| line.contains(wanted)).unwrap_or_default().to_string()
}

/// The line about the cursor's cell.
fn cell_line(frame: &str) -> String {
    row(frame, "–")
}

/// Motion on, once the view's own opening is over.
fn motion(screen: &mut Screen) {
    screen.ui.motion.enabled = true;
    screen.frame();
    screen.ui.now += Duration::from_secs(1);
    screen.frame();
}

#[tokio::test]
async fn the_heatmap_shows_every_endpoint_over_time_with_what_happened_on_the_axis() {
    let mut screen = served();
    assert_eq!(tab(&screen), Some(Tab::Heatmap));
    let frame = screen.render(WIDE.0, WIDE.1);
    insta::assert_snapshot!("heatmap", frame);
    assert!(frame.contains("p95 ms · 10 s a column · the last 10 minutes"), "{frame}");
    let (orders, invoices) = (row(&frame, "GET    /api/orders/{id}"), row(&frame, "GET    /api/invoices/{id}"));
    assert!(orders.contains('█') && orders.contains('░') && orders.contains('▒'), "{orders}");
    assert!(invoices.contains("▒▒▒▒▒▒"), "three columns, two cells each: {invoices}");
    assert!(frame.find("/api/orders/{id}") < frame.find("/api/invoices/{id}"), "the busiest first");
    let axis = frame.lines().find(|line| line.contains("────")).unwrap();
    assert!(axis.contains('⎇') && axis.contains('▸') && axis.contains('!'), "{axis}");
    assert!(!axis.contains('⚒'), "a restart says more than the build in its column: {axis}");
    insta::assert_snapshot!("heatmap_80", screen.render(80, 24));
}

#[tokio::test]
async fn tab_goes_round_the_four_tabs() {
    let mut screen = screen("heatmap-tabs", json!({}));
    screen.press("H");
    for wanted in [Tab::Requests, Tab::Endpoints, Tab::Spec, Tab::Heatmap, Tab::Requests] {
        assert_eq!(tab(&screen), Some(wanted));
        screen.press("Tab");
    }
    screen.press("Tab Tab");
    assert_eq!(tab(&screen), Some(Tab::Heatmap));
    assert!(screen.frame().contains("No requests yet"), "{}", screen.frame());
    screen.press("j l Enter y Esc");
    assert!(screen.ui.overlay.is_none(), "nothing to move over, and Esc closes");
}

#[tokio::test]
async fn the_cursor_moves_over_the_cells_and_the_line_under_the_grid_says_the_one_its_on() {
    let mut screen = served();
    let line = cell_line(&screen.render(WIDE.0, WIDE.1));
    assert!(line.contains("GET /api/orders/{id} · Orders · 09:41:20–09:41:30 · 1 request · p50 1200"), "{line}");
    screen.press("j h");
    let frame = screen.render(WIDE.0, WIDE.1);
    let line = cell_line(&frame);
    assert!(line.contains("/api/invoices/{id} · Billing · 09:41:10–09:41:20 · 2 requests"), "{line}");
    assert!(line.contains("p50 90 ms · p95 90 ms · 1 5xx"), "{line}");
    assert!(frame.contains("! 09:41:15 Billing 5xx 50%, over its 5% target"), "what happened then: {frame}");
    screen.press("Home");
    assert!(cell_line(&screen.render(WIDE.0, WIDE.1)).contains("09:31:30–09:31:40 · no requests"));
    screen.press("End k");
    assert!(cell_line(&screen.render(WIDE.0, WIDE.1)).contains("/api/orders/{id} · Orders · 09:41:20"));
}

#[tokio::test]
async fn the_cursor_stays_on_its_endpoint_and_its_time_as_the_grid_moves_on() {
    let mut screen = served();
    screen.render(WIDE.0, WIDE.1);
    screen.press("j h");
    let before = cell_line(&screen.render(WIDE.0, WIDE.1));
    let now = at((9, 41, 36));
    for _ in 0..40 {
        serve(&mut screen, "billing", "/api/invoices/9", (200, 10.0), now);
    }
    screen.ui.now += Duration::from_secs(10);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert_eq!(cell_line(&frame), before, "the same cell, though Billing is the busiest now and a column has come");
    assert!(frame.find("/api/invoices/{id}") < frame.find("/api/orders/{id}"), "{frame}");
    screen.press("End");
    screen.ui.now += Duration::from_secs(10);
    assert!(cell_line(&screen.render(WIDE.0, WIDE.1)).contains("09:41:40–09:41:50"), "the newest column stays it");
}

#[tokio::test]
async fn v_s_and_the_zoom_change_what_the_grid_shows() {
    let mut screen = served();
    screen.press("v");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("error rate % · 10 s a column"), "{frame}");
    assert!(row(&frame, "GET    /api/invoices/{id}").contains("██████"), "half of them fail: {frame}");
    let orders = row(&frame, "GET    /api/orders/{id}");
    assert!(orders.contains('·') && !orders.contains('█'), "none fails: {orders}");
    screen.press("v");
    assert!(screen.render(WIDE.0, WIDE.1).contains("requests · 10 s a column"));
    assert_eq!(screen.ui.heatmap.metric, Metric::Count);
    screen.press("s s");
    assert_eq!(screen.ui.heatmap.sort, Sort::MostErrors);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.find("/api/invoices/{id}") < frame.find("/api/orders/{id}"), "{frame}");
    screen.press("- -");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("60 s a column · the last 60 minutes"), "{frame}");
    screen.press("-");
    assert!(screen.render(WIDE.0, WIDE.1).contains("60 s a column"), "no further out");
    screen.press("+ + + + + +");
    assert!(screen.render(WIDE.0, WIDE.1).contains("1 s a column · the last minute"));
}

#[tokio::test]
async fn enter_lists_the_cells_requests_and_h_goes_back() {
    let mut screen = served();
    screen.render(WIDE.0, WIDE.1);
    screen.press("j h Enter");
    assert_eq!(tab(&screen), Some(Tab::Requests));
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("2 shown · 1 error"), "{frame}");
    assert!(frame.contains("GET /api/invoices/{id} · Billing · 09:41:10–09:41:20"), "{frame}");
    assert!(frame.contains("h heatmap"), "{frame}");
    assert!(frame.contains("/api/invoices/7") && !frame.contains("/api/orders/42"), "{frame}");
    screen.press("h");
    assert_eq!(tab(&screen), Some(Tab::Heatmap));
    assert!(cell_line(&screen.render(WIDE.0, WIDE.1)).contains("/api/invoices/{id} · Billing · 09:41:10"));
    screen.press("Tab");
    assert!(screen.render(WIDE.0, WIDE.1).contains("36 shown"), "every request again");
    screen.press("Tab Tab Tab Home Enter");
    assert_eq!(tab(&screen), Some(Tab::Heatmap), "an empty cell has nothing to list");
    assert!(screen.last_log().contains("No requests there from 09:31:30 to 09:31:40"), "{}", screen.last_log());
}

#[tokio::test]
async fn a_filter_and_an_app_narrow_the_rows() {
    let mut screen = served();
    screen.press("/ i n v Enter");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("/api/invoices/{id}") && !frame.contains("/api/orders/{id}"), "{frame}");
    screen.press("Esc");
    assert!(screen.render(WIDE.0, WIDE.1).contains("/api/orders/{id}"), "Esc drops the filter first");
    screen.press("a");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("/api/orders/{id}") != frame.contains("/api/invoices/{id}"), "one app: {frame}");
    screen.press("/ z z z Enter");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("No requests that match the filters in the last 10 minutes"), "{frame}");
}

#[tokio::test]
async fn y_copies_the_grid_as_a_table() {
    let mut screen = served();
    screen.press("y");
    let copied = super::copied().pop().unwrap();
    assert!(copied.starts_with("p95 ms, 10 s a column\n"), "{copied}");
    assert!(copied.contains("GET /api/invoices/{id}  Billing"), "{copied}");
    assert!(copied.lines().nth(1).unwrap().contains("09:41:10"), "{copied}");
}

#[tokio::test]
async fn a_click_picks_a_cell_and_a_double_click_lists_it() {
    let mut screen = served();
    let frame = screen.render(WIDE.0, WIDE.1);
    let y = frame.lines().position(|line| line.contains("GET    /api/invoices/{id}")).unwrap() as u16;
    let line: Vec<char> = frame.lines().nth(usize::from(y)).unwrap().chars().collect();
    let x = line.iter().position(|cell| *cell == '▒').unwrap() as u16;
    let now = screen.ui.now;
    click_at(&mut screen.ui, &mut screen.controller, x, y, now);
    assert!(cell_line(&screen.render(WIDE.0, WIDE.1)).contains("/api/invoices/{id} · Billing · 09:40:50"));
    click_at(&mut screen.ui, &mut screen.controller, x, y, now + Duration::from_millis(100));
    assert_eq!(tab(&screen), Some(Tab::Requests));
    screen.press("h");
    screen.render(WIDE.0, WIDE.1);
    super::super::heatmap::click(&mut screen.ui, &mut screen.controller, Some(Target::Item(0)), false);
    assert!(cell_line(&screen.render(WIDE.0, WIDE.1)).contains("/api/orders/{id}"), "a row by its name");
}

#[tokio::test]
async fn an_agent_reads_the_heatmap_as_a_matrix() {
    let mut screen = served();
    screen.press("Esc");
    screen.ui.follow.on = true;
    let answer = agent(&mut screen, "heatmap", json!({ "kind": "errors" }), None);
    assert_eq!(answer["ok"], true, "{answer}");
    let result = &answer["result"];
    assert_eq!((&result["metric"], &result["seconds"]), (&json!("errors"), &json!(10)));
    let columns = result["columns"].as_array().unwrap().len();
    let invoices = &result["rows"][0];
    assert_eq!(invoices["endpoint"], "GET /api/invoices/{id}");
    assert_eq!(invoices["values"].as_array().unwrap().len(), columns);
    assert_eq!(invoices["errors"], 3);
    let kinds: Vec<&str> =
        result["moments"].as_array().unwrap().iter().filter_map(|moment| moment["kind"].as_str()).collect();
    assert_eq!(kinds, ["branch", "built", "restarted", "alert"]);
    assert_eq!(tab(&screen), Some(Tab::Heatmap), "following, the screen goes to it");
    let minute = agent(&mut screen, "heatmap", json!({ "seconds": 60 }), None);
    assert_eq!(minute["result"]["metric"], "p95");
    for wrong in [json!({ "kind": "weather" }), json!({ "seconds": 7 })] {
        assert_eq!(agent(&mut screen, "heatmap", wrong, None)["ok"], false);
    }
}

/// `count` more endpoints of Orders than the screen has rows for, each served once in the newest column.
fn many(screen: &mut Screen, count: usize) {
    for each in 0..count {
        let name: String = [each / 26, each % 26].map(|letter| (b'a' + letter as u8) as char).iter().collect();
        serve(screen, "orders", &format!("/api/of-{name}"), (200, 5.0), at(NOW));
    }
}

#[tokio::test]
async fn a_double_click_lists_the_cell_under_it_in_a_list_longer_than_the_screen() {
    let mut screen = served();
    many(&mut screen, 60);
    let frame = screen.render(WIDE.0, WIDE.1);
    let rows = |frame: &str| frame.lines().filter(|line| line.contains("GET    /api/")).count();
    let y = frame.lines().enumerate().filter(|(_, line)| line.contains("GET    /api/of-")).last().unwrap().0;
    let line: Vec<char> = frame.lines().nth(y).unwrap().chars().collect();
    let x = line.iter().rposition(|cell| *cell == '░').unwrap() as u16;
    let clicked: String = line.iter().collect::<String>().split_whitespace().nth(2).unwrap().into();
    let now = screen.ui.now;
    click_at(&mut screen.ui, &mut screen.controller, x, y as u16, now);
    let after = screen.render(WIDE.0, WIDE.1);
    assert_eq!(after.lines().nth(y).unwrap(), frame.lines().nth(y).unwrap(), "the list stays under the pointer");
    click_at(&mut screen.ui, &mut screen.controller, x, y as u16, now + Duration::from_millis(100));
    let Some(Overlay::Requests(view)) = &screen.ui.overlay else { panic!("closed") };
    assert_eq!(view.endpoint.as_ref().map(|(.., endpoint)| endpoint.clone()), Some(clicked));
    screen.press("h G");
    let last = screen.render(WIDE.0, WIDE.1);
    assert_eq!(rows(&last), rows(&frame), "the last ones, without a gap");
    assert!(!last.contains("GET    /api/orders/{id}"), "{last}");
}

#[tokio::test]
async fn an_agent_gets_the_worst_endpoints_and_how_many_there_are() {
    let mut screen = served();
    many(&mut screen, 60);
    let answer = agent(&mut screen, "heatmap", json!({}), None);
    let result = &answer["result"];
    assert_eq!((result["rows"].as_array().unwrap().len(), &result["endpoints"]), (40, &json!(62)));
    assert_eq!(result["rows"][0]["endpoint"], "GET /api/orders/{id}", "the slowest first");
}

#[tokio::test]
async fn the_line_under_the_grid_says_the_most_telling_moment_first_and_how_many_more() {
    let mut screen = served();
    let long_ago = screen.ui.started;
    for app in 0..9 {
        note(&mut screen, Kind::Restarted, None, &format!("Service number {app} started again"), at(NOW), long_ago);
    }
    note(&mut screen, Kind::Alert, None, "Orders p95 over its target", at((9, 41, 21)), long_ago);
    for width in [80, 160] {
        let frame = screen.render(width, 26);
        let line = row(&frame, "Orders p95 over its target");
        assert!(line.trim_start().starts_with("! 09:41:21"), "{line}");
        assert!(line.trim_end().ends_with(" more"), "{line}");
    }
    let frame = screen.render(80, 24);
    assert!(frame.contains("· 09:41:20 · 1 request · p50 1200 ms · p95 1200 ms · 0 5xx"), "it all fits: {frame}");
}

#[tokio::test]
async fn a_restart_keeps_the_cell_whose_requests_are_listed() {
    let mut screen = served();
    screen.render(WIDE.0, WIDE.1);
    screen.press("j h Enter");
    let listed = |screen: &Screen| match &screen.ui.overlay {
        Some(Overlay::Requests(view)) => (view.endpoint.clone(), view.window),
        _ => panic!("closed"),
    };
    let before = listed(&screen);
    assert!(before.1.is_some());
    let view = super::super::session::snapshot(&screen.ui, &screen.controller);
    screen.press("Esc Esc Esc");
    super::resume(&mut screen, &[], view);
    super::super::session::restore(&mut screen.ui, &mut screen.controller, false);
    assert_eq!(listed(&screen), before);
    screen.press("h");
    assert_eq!(tab(&screen), Some(Tab::Heatmap), "back to the grid it came from");
}

#[tokio::test]
async fn a_slow_cell_says_seconds_and_an_empty_grid_asks_for_no_frames() {
    let mut screen = served();
    serve(&mut screen, "orders", "/api/slow", (200, 15_000.0), at(NOW));
    screen.press("s g");
    let line = cell_line(&screen.render(WIDE.0, WIDE.1));
    assert!(line.contains("p50 15.0s · p95 15.0s · 0 5xx"), "{line}");
    screen.ui.motion.enabled = true;
    assert!(super::super::heatmap_motion::animating(&screen.ui));
    screen.press("/ z z z Enter");
    screen.render(WIDE.0, WIDE.1);
    assert!(!super::super::heatmap_motion::animating(&screen.ui), "nothing in it moves");
}

/// The cells of the grid's row of `endpoint`: what each shows and its colour.
fn painted(screen: &mut Screen, endpoint: &str) -> Vec<(String, Color)> {
    let frame = screen.frame();
    let y = frame.lines().position(|line| line.contains(endpoint) && !line.contains('–')).unwrap() as u16;
    let (buffer, area) = screen.cells();
    let cells = (0..area.width).map(|x| &buffer[(x, y)]);
    cells.map(|cell| (cell.symbol().to_string(), cell.fg)).collect()
}

fn shaded(cells: &[(String, Color)]) -> usize {
    cells.iter().filter(|(symbol, _)| ["░", "▒", "▓", "█"].contains(&symbol.as_str())).count()
}

#[tokio::test]
async fn the_grid_develops_from_blank_the_hottest_cells_last() {
    let mut screen = served();
    let all = shaded(&painted(&mut screen, "/api/orders/{id}"));
    motion(&mut screen);
    screen.press("Tab Tab Tab Tab");
    let opened = screen.ui.now;
    assert_eq!(shaded(&painted(&mut screen, "/api/orders/{id}")), 0, "blank at first");
    screen.ui.now = opened + Duration::from_millis(160);
    let some = painted(&mut screen, "/api/orders/{id}");
    assert!(shaded(&some) > 0 && shaded(&some) < all, "some of them: {some:?}");
    assert!(!some.iter().any(|(symbol, _)| symbol == "█"), "the hottest are still to come: {some:?}");
    screen.ui.now = opened + Duration::from_millis(300);
    assert_eq!(shaded(&painted(&mut screen, "/api/orders/{id}")), all, "developed");
}

#[tokio::test]
async fn a_new_5xx_flares_and_settles_and_a_mark_drops_onto_the_axis() {
    let mut screen = served();
    motion(&mut screen);
    let now = screen.ui.now;
    serve(&mut screen, "billing", "/api/invoices/7", (500, 40.0), at((9, 41, 15)));
    note(&mut screen, Kind::BuildFailed, Some("billing"), "Billing build failed: 2 errors", at((9, 40, 0)), now);
    let find = |cells: Vec<(String, Color)>| cells.into_iter().rev().find(|(symbol, _)| symbol == "▒").unwrap().1;
    let lit = find(painted(&mut screen, "/api/invoices/{id}"));
    let marks = |screen: &mut Screen| {
        let frame = screen.frame();
        frame.lines().position(|line| line.contains('⚒'))
    };
    let falling = marks(&mut screen);
    screen.ui.now = now + Duration::from_millis(260);
    let settled = find(painted(&mut screen, "/api/invoices/{id}"));
    assert_ne!(lit, settled, "bright red, then its own shade");
    let Color::Rgb(red, ..) = lit else { panic!("{lit:?}") };
    assert!(red > 200, "{lit:?}");
    screen.ui.now = now + Duration::from_millis(400);
    assert_eq!(marks(&mut screen), falling.map(|row| row + 1), "it landed a row lower");
}

#[tokio::test]
async fn v_recolours_the_cells_from_the_top_left_to_the_bottom_right() {
    let mut screen = served();
    motion(&mut screen);
    let now = screen.ui.now;
    screen.press("v");
    screen.ui.now = now + Duration::from_millis(125);
    let cells = painted(&mut screen, "/api/orders/{id}");
    let (old, new) = (cells.iter().rposition(|(symbol, _)| symbol == "░"), cells.iter().rposition(|(s, _)| s == "·"));
    let clean: Vec<usize> =
        cells.iter().enumerate().filter(|(_, (symbol, _))| symbol == "·").map(|(at, _)| at).collect();
    assert!(!clean.is_empty() && shaded(&cells) > 0, "halfway: {cells:?}");
    assert!(new < cells.iter().rposition(|(symbol, _)| symbol == "█"), "the right still shows p95: {old:?} {cells:?}");
    screen.ui.now = now + Duration::from_millis(260);
    assert_eq!(shaded(&painted(&mut screen, "/api/orders/{id}")), 0, "none of them fails");
}

#[tokio::test]
async fn the_cursor_glides_with_its_crosshair_a_cell_at_a_time() {
    let mut screen = served();
    motion(&mut screen);
    let now = screen.ui.now;
    let (_, area) = screen.cells();
    // The cursor's cell stands out from the row's crosshair; where it is drawn is where the row's background peaks.
    let at_column = |screen: &mut Screen| {
        let frame = screen.frame();
        let y = frame.lines().position(|line| line.contains("GET    /api/orders/{id}")).unwrap() as u16;
        let (buffer, _) = screen.cells();
        let focused = buffer[(1, y)].bg;
        (0..area.width).rev().find(|x| buffer[(*x, y)].bg == focused).unwrap()
    };
    let start = at_column(&mut screen);
    screen.press("h h");
    assert_eq!(at_column(&mut screen), start, "it starts from where it was");
    screen.ui.now = now + super::super::motion::BAR_STEP;
    assert_eq!(at_column(&mut screen), start - 1);
    screen.ui.now = now + super::super::motion::BAR_STEP * 2;
    assert_eq!(at_column(&mut screen), start - 2);
    let (buffer, _) = screen.cells();
    let crossed = buffer.content.iter().any(|cell| cell.symbol() == " " && matches!(cell.bg, Color::Rgb(..)));
    assert!(crossed, "the crosshair glows on its row and column");
}

#[tokio::test]
async fn with_reduced_motion_the_cells_take_their_colour_at_once() {
    let mut screen = served_with(json!({ "reducedMotion": true }));
    let still = screen.frame();
    motion(&mut screen);
    screen.press("Tab Tab Tab Tab");
    assert_eq!(screen.frame(), still, "no development");
    screen.press("v v v h l");
    assert_eq!(screen.frame(), still, "no wave, no glide");
    let now = screen.ui.now;
    note(&mut screen, Kind::Alert, None, "now", at(NOW), now);
    assert!(screen.frame().lines().any(|line| line.contains("──!")), "it's on the axis at once");
    assert!(!super::super::heatmap_motion::animating(&screen.ui), "and nothing asks for frames");
    screen.ui.reduced_motion = false;
    assert!(super::super::heatmap_motion::animating(&screen.ui));
    assert_eq!(screen.ui.next_change(&screen.controller), Some(screen.ui.now), "every frame while it's open");
}

#[tokio::test]
async fn without_colours_the_shades_still_tell() {
    let mut screen = served();
    let grid = |screen: &mut Screen| {
        let frame = screen.frame();
        [row(&frame, "GET    /api/orders/{id}"), row(&frame, "GET    /api/invoices/{id}")]
    };
    let coloured = grid(&mut screen);
    screen.ui.theme = super::super::theme::Theme::no_color();
    assert_eq!(grid(&mut screen), coloured);
}
