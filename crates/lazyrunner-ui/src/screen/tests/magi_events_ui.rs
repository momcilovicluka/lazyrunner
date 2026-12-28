//! The events (`V`) in NERV mode: a level's plate on the list, and a followed request's way through the apps in lanes,
//! each row's mark under its app and a line to the next event's app - right for the rows in view, honest about what a
//! line means, drawn from the first event on, and nothing of it outside NERV mode.

use std::time::Duration;

use lazyrunner_core::run::log_events::parse;
use serde_json::{Value, json};

use super::super::Overlay;
use super::super::magi::{self, labels::Labels};
use super::super::theme::{C, Theme};
use super::magi_screens_ui::{both, masked, nerv, shown};
use super::{Screen, screen};

const WIDE: (u16, u16) = (170, 44);
const MIDDLE: (u16, u16) = (120, 35);
const SMALL: (u16, u16) = (80, 24);
/// Past the whole path's drawing.
const DRAWN: Duration = Duration::from_secs(3);
/// What a line is said to mean, long and short.
const MEANS: &str = "the next event shown came from another app - not proof of a call";
const MEANS_SHORT: &str = "next event, no proven call";

/// An event of request t1: when (ms), its app, its level and its message.
type Told = (u64, &'static str, &'static str, &'static str);

/// A cart that times out in Billing, by way of Orders.
const CART: [Told; 7] = [
    (0, "shop", "Information", "GET /cart/7"),
    (4, "orders", "Information", "Loading order 43"),
    (11, "orders", "Information", "Asking for invoice 7"),
    (13, "billing", "Information", "GET /api/invoices/7"),
    (52, "billing", "Warning", "Retry 1 of 3"),
    (198, "billing", "Error", "Timeout expired"),
    (201, "orders", "Error", "Billing answered 500"),
];

fn add(screen: &mut Screen, trace: &str, told: &[Told]) {
    screen.controller.logs.port = Some(1);
    for (ms, app, level, message) in told {
        let at = format!("2026-12-23T09:00:{:02}.{:03}Z", ms / 1000, ms % 1000);
        let line = json!({ "@t": at, "@mt": message, "@l": level, "@tr": trace });
        screen.controller.logs.events.add(parse(&line.to_string(), app, 1).remove(0));
    }
}

fn listening_with(config: Value, told: &[Told]) -> Screen {
    let mut screen = screen("nerv-events", config);
    add(&mut screen, "t1", told);
    screen.press("V");
    let Some(Overlay::Events(view)) = &mut screen.ui.overlay else { panic!("the events") };
    view.narrowed.app = None;
    screen
}

/// Every app's events, `f` pressed on the newest of the request told.
fn followed(told: &[Told]) -> Screen {
    let mut screen = listening_with(json!({}), told);
    screen.press("f");
    screen
}

pub(super) fn cart() -> Screen {
    followed(&CART)
}

/// The row of a frame that says `message`, up to its level's letters: its time and its lanes.
fn way<'a>(frame: &'a str, message: &str) -> &'a str {
    let row = frame.lines().find(|line| line.contains(message)).unwrap_or_else(|| panic!("{message}: {frame}"));
    let end = ["INF", "WRN", "ERR", "DBG"].iter().filter_map(|badge| row.find(badge)).min().unwrap();
    row[..end].trim_end()
}

/// The cell a row's first `mark` is in.
fn cell(row: &str, mark: char) -> usize {
    row.chars().position(|c| c == mark).unwrap_or_else(|| panic!("no {mark} in {row:?}"))
}

#[tokio::test]
async fn a_followed_request_runs_through_a_lane_for_each_app() {
    let mut screen = cart();
    let (plain, frame, narrow) = both(&mut screen);
    for lane in ['┊', '╳', '┐', '●'] {
        let list: String = plain.lines().filter(|line| line.contains(" ms ")).collect();
        assert!(!list.contains(lane), "{lane}: {plain}");
    }
    for said in ["傍受記録 · INTERCEPT", "one request · 7 events · 3 apps · 201 ms", "SHOP", "BILLING"] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    for (_, _, _, message) in CART {
        assert!(frame.contains(message) && narrow.contains(message), "every row stays - {message}: {frame}");
    }
    insta::assert_snapshot!("nerv_events", frame);
    insta::assert_snapshot!("nerv_events_80", narrow);
    insta::assert_snapshot!("nerv_events_80x24", screen.render(SMALL.0, SMALL.1));
    insta::assert_snapshot!("nerv_events_120", screen.render(MIDDLE.0, MIDDLE.1));
    insta::assert_snapshot!("nerv_events_170", screen.render(WIDE.0, WIDE.1));
}

#[tokio::test]
async fn a_line_leaves_a_row_only_when_the_next_event_is_another_app_s_and_comes_down_in_its_lane() {
    let mut screen = cart();
    nerv(&mut screen, true);
    let frame = screen.render(WIDE.0, WIDE.1);
    let names = frame.lines().find(|line| line.contains("SHOP") && line.contains("BILLING")).unwrap();
    let lane = |name: &str| names[..names.find(name).unwrap()].chars().count();
    let (shop, orders, billing) = (lane("SHOP"), lane("ORDERS"), lane("BILLING"));
    let first = way(&frame, "GET /cart/7");
    assert_eq!((cell(first, '●'), cell(first, '┐')), (shop, orders), "{frame}");
    assert!(!way(&frame, "Loading order 43").contains(['─', '┐', '┌']), "the next is Orders' too: {frame}");
    assert_eq!(cell(way(&frame, "Asking for invoice 7"), '┐'), billing, "{frame}");
    let failed = way(&frame, "Timeout expired");
    assert_eq!((cell(failed, '╳'), cell(failed, '┌')), (billing, orders), "back to who asked: {frame}");
    let last = way(&frame, "Billing answered 500");
    assert_eq!(cell(last, '╳'), orders);
    assert!(!last.contains('─'), "nothing after the last: {frame}");
}

#[tokio::test]
async fn it_says_that_a_line_is_not_proof_of_a_call_wherever_a_line_is() {
    let mut screen = cart();
    nerv(&mut screen, true);
    assert!(screen.render(WIDE.0, WIDE.1).contains(MEANS));
    for (width, height) in [SMALL, (80, 32), (96, 28), (110, 32), MIDDLE] {
        let frame = screen.render(width, height);
        assert!(!frame.contains('┐') || frame.contains(MEANS) || frame.contains(MEANS_SHORT), "{frame}");
    }
    screen.press("Enter");
    let beside = screen.render(MIDDLE.0, MIDDLE.1);
    assert!(beside.contains('┐') && beside.contains(MEANS_SHORT), "beside the details too: {beside}");
}

#[tokio::test]
async fn a_request_that_stays_in_one_app_has_its_lane_and_no_line() {
    let alone: [Told; 3] = [
        (0, "orders", "Information", "Loading order 43"),
        (2, "orders", "Warning", "A slow query"),
        (9, "orders", "Information", "Order 43 loaded"),
    ];
    let mut screen = followed(&alone);
    nerv(&mut screen, true);
    let frame = screen.frame();
    assert!(frame.contains("one request · 3 events · 1 app · 9 ms"), "{frame}");
    assert!(!frame.contains('┐') && !frame.contains(MEANS) && !frame.contains(MEANS_SHORT), "{frame}");
    assert!(way(&frame, "A slow query").contains('●'), "{frame}");
}

/// Twelve apps, each heard after the one before: more than there's room for.
fn crowd() -> Screen {
    const NAMES: [&str; 12] = ["a01", "a02", "a03", "a04", "a05", "a06", "a07", "a08", "a09", "a10", "a11", "a12"];
    let told: Vec<Told> =
        NAMES.iter().enumerate().map(|(at, app)| (at as u64, *app, "Information", "passing it on")).collect();
    followed(&told)
}

#[tokio::test]
async fn apps_past_the_room_share_the_last_lane_and_their_rows_still_name_them() {
    let mut screen = crowd();
    nerv(&mut screen, true);
    let wide = screen.render(WIDE.0, WIDE.1);
    assert!(wide.contains("12 apps") && wide.contains("A12 ─┐"), "room for each: {wide}");
    let narrow = screen.render(80, 32);
    let names = narrow.lines().find(|line| line.contains(MEANS_SHORT)).unwrap();
    assert!(names.contains(" +"), "how many share it: {narrow}");
    assert!(narrow.contains('○') && narrow.contains("a12"), "a hollow mark, the app in its column: {narrow}");
    insta::assert_snapshot!("nerv_events_crowd_80", narrow);
}

/// Orders asks Billing over and over: 60 events, the 40th an error.
fn long() -> Screen {
    let mut told: Vec<Told> =
        (0..60).map(|at| (at, if at % 4 < 2 { "orders" } else { "billing" }, "Information", "step")).collect();
    told.insert(0, (0, "shop", "Information", "it starts"));
    followed(&told)
}

#[tokio::test]
async fn scrolled_the_lanes_stay_where_they_are_and_right_for_the_rows_in_view() {
    let mut screen = long();
    nerv(&mut screen, true);
    screen.press("g");
    let top = screen.frame();
    screen.press("G");
    let end = screen.frame();
    let names = |frame: &str| frame.lines().find(|line| line.contains("BILLING")).unwrap().to_string();
    assert_eq!(names(&top), names(&end), "the lanes hold still");
    assert!(top.contains("it starts") && !end.contains("it starts"), "{end}");
    let names = names(&end);
    let lane = |name: &str| names[..names.find(name).unwrap()].chars().count();
    let rows = end.lines().filter(|line| line.contains(" step"));
    let mut seen = 0;
    for row in rows {
        let app = if row.contains("Orders") { "ORDERS" } else { "BILLING" };
        assert_eq!(cell(row, '●'), lane(app), "{row}");
        assert!(row.chars().nth(lane("SHOP")) == Some(' '), "Shop said nothing more: {row}");
        seen += 1;
    }
    assert!(seen > 5, "{end}");
}

#[tokio::test]
async fn a_filter_leaves_the_lanes_of_what_shows_and_says_how_much_that_is() {
    let mut screen = cart();
    nerv(&mut screen, true);
    screen.press("v v");
    let frame = screen.frame();
    assert!(frame.contains("one request · 3 of 7 events · 2 of 3 apps · 201 ms"), "{frame}");
    assert!(!frame.contains("SHOP") && frame.contains("BILLING"), "{frame}");
    assert!(way(&frame, "Timeout expired").contains('┌'), "{frame}");
    screen.press("/ z z z");
    let none = screen.frame();
    assert!(none.contains("No event passes") && !none.contains("one request"), "{none}");
}

#[tokio::test]
async fn the_path_is_drawn_from_the_first_event_on_and_an_error_turns_red_when_it_gets_there() {
    let mut screen = listening_with(json!({}), &CART);
    nerv(&mut screen, true);
    screen.ui.motion.enabled = true;
    screen.frame();
    screen.ui.now += DRAWN;
    screen.press("f");
    let begun = screen.frame();
    assert!(magi::animating(&screen.ui, &screen.controller), "drawing");
    assert!(way(&begun, "GET /cart/7").contains('●'), "the first event: {begun}");
    assert!(!begun.contains('╳'), "not the error yet: {begun}");
    assert!(begun.contains("Timeout expired"), "its row all the while: {begun}");
    screen.ui.now += Duration::from_millis(300);
    let later = screen.frame();
    assert!(later.matches('●').count() > begun.matches('●').count() && !later.contains('╳'), "{later}");
    screen.ui.now += DRAWN;
    let drawn = screen.frame();
    assert_eq!(drawn.matches('╳').count(), 2, "{drawn}");
    assert!(!magi::screens::events::moving(&screen.ui), "then still");

    add(&mut screen, "t1", &[(230, "shop", "Error", "The cart is empty")]);
    let came = screen.frame();
    assert!(magi::screens::events::moving(&screen.ui), "one that comes is drawn too");
    assert!(came.contains("The cart is empty") && came.matches('╳').count() >= 2, "{came}");
    screen.ui.now += DRAWN;
    assert_eq!(screen.frame().matches('╳').count(), 3);
    add(&mut screen, "t2", &[(240, "shop", "Information", "Another request")]);
    screen.frame();
    assert!(!magi::screens::events::moving(&screen.ui), "another request's isn't this one's");
}

#[tokio::test]
async fn with_reduced_motion_the_whole_path_stands_from_the_start() {
    let mut still = listening_with(json!({ "reducedMotion": true }), &CART);
    nerv(&mut still, true);
    still.ui.motion.enabled = true;
    still.press("f");
    let first = still.frame();
    assert_eq!(first.matches('╳').count(), 2, "{first}");
    assert!(!magi::screens::events::moving(&still.ui));
    still.ui.now += Duration::from_millis(250);
    assert_eq!(first, still.frame());
}

#[tokio::test]
async fn the_list_gets_a_plate_for_a_level_that_warns() {
    let mut screen = listening_with(json!({}), &CART);
    let (plain, frame, narrow) = both(&mut screen);
    assert!(plain.contains("ERR Orders") && !plain.contains('危'), "{plain}");
    for said in ["危険 ERR Orders", "注意 WRN Billing", "INF Shop"] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    assert!(!frame.contains("one request"), "nobody is followed: {frame}");
    insta::assert_snapshot!("nerv_events_list", masked(frame));
    insta::assert_snapshot!("nerv_events_list_80", masked(narrow));
}

#[tokio::test]
async fn it_speaks_english_alone_when_asked() {
    let mut screen = listening_with(json!({}), &CART);
    nerv(&mut screen, true);
    screen.ui.magi.labels = Some(Labels { english: true });
    let list = screen.frame();
    screen.press("f");
    for frame in [list, screen.frame()] {
        assert!(frame.contains("INTERCEPT") && frame.contains("ERR Orders"), "{frame}");
        assert!(!frame.contains(['傍', '受', '危', '注']), "{frame}");
    }
}

#[tokio::test]
async fn without_colours_a_mark_still_tells_an_error_and_the_bar_covers_the_lanes() {
    let mut screen = cart();
    nerv(&mut screen, true);
    let (cells, area) = screen.cells();
    let bar = screen.ui.theme.style(C::FocusText, Some(C::FocusBack)).bg;
    let on_bar = |y: u16| (0..area.width).all(|x| Some(cells[(x, y)].bg) == bar);
    assert_eq!((0..area.height).filter(|y| on_bar(*y)).count(), 1, "the picked row, without a hole");
    screen.ui.theme = Theme::no_color();
    let frame = screen.frame();
    assert_eq!(frame.matches('╳').count(), 2, "{frame}");
}

#[tokio::test]
async fn beside_an_event_s_details_the_lanes_stay_while_they_fit() {
    let mut screen = cart();
    nerv(&mut screen, true);
    screen.press("Enter");
    let wide = screen.render(WIDE.0, WIDE.1);
    assert!(wide.contains('╳') && wide.contains("Error · Orders"), "{wide}");
    let middle = screen.render(MIDDLE.0, MIDDLE.1);
    assert!(middle.contains("ERR Orders     Billing answered"), "the message still reads: {middle}");
    insta::assert_snapshot!("nerv_events_details_120", masked(middle));
}
