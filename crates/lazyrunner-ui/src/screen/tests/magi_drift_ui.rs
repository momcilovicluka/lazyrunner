//! H's endpoints in NERV mode: each one's p95 over the last ten minutes against its own median then, and whether it's
//! in lock, drifts or is out of phase now - what the reference is said on the screen, unknown times and few requests
//! said as such, every column of the plain table kept, and worked out again only when a request or a stretch is new.

use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use lazyrunner_core::run::requests::Finished;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Color;
use serde_json::json;

use super::super::magi::canvas::Palette;
use super::super::magi::labels::Labels;
use super::super::magi::screens::drift::fresh;
use super::super::theme::Theme;
use super::magi_screens_ui::{nerv, no_new_pixels, shown};
use super::{Screen, screen};

const LARGE: (u16, u16) = (170, 44);
const MIDDLE: (u16, u16) = (120, 35);
const SMALL: (u16, u16) = (80, 24);
const MINUTE: u64 = 60;

/// Halfway through a stretch of 30 s.
fn now() -> Timestamp {
    let day = jiff::civil::date(2026, 10, 22).at(9, 41, 15, 0);
    day.to_zoned_datetime(jiff::tz::TimeZone::system()).unwrap().timestamp()
}

/// A request served `ago` seconds before the screen's own time.
fn serve(screen: &mut Screen, (app, path): (&str, &str), ms: Option<f64>, ago: u64) {
    let request = Finished { method: "GET".into(), path: path.into(), status: 200, ms, ..Finished::default() };
    let at = now() - Duration::from_secs(ago);
    screen.controller.requests.add(app, request, at.to_zoned_datetime(jiff::tz::TimeZone::system()));
}

/// Served every 20 s from ten minutes to three ago in `usual` ms, then three times in `lately` ms.
fn usually(screen: &mut Screen, of: (&str, &str), usual: f64, lately: f64) {
    (9..29).rev().for_each(|at| serve(screen, of, Some(usual), at * 20));
    [50, 30, 10].into_iter().for_each(|ago| serve(screen, of, Some(lately), ago));
}

/// The endpoints tab open over an endpoint of every kind.
fn endpoints(label: &str) -> Screen {
    let mut screen = screen(label, json!({}));
    screen.ui.heatmap.clock = Some((screen.ui.now, now()));
    (0..6).for_each(|_| serve(&mut screen, ("billing", "/api/regions"), Some(20.0), 12 * MINUTE));
    usually(&mut screen, ("orders", "/api/orders/42"), 120.0, 900.0);
    usually(&mut screen, ("orders", "/api/stock/7"), 100.0, 250.0);
    usually(&mut screen, ("billing", "/api/invoices/7"), 40.0, 45.0);
    [40, 5].into_iter().for_each(|ago| serve(&mut screen, ("billing", "/api/reports"), Some(3000.0), ago));
    (0..8).for_each(|at| serve(&mut screen, ("orders", "/api/me"), None, at * 40));
    screen.press("H Tab");
    screen
}

fn dressed(screen: &mut Screen, (width, height): (u16, u16)) -> String {
    nerv(screen, false);
    let plain = screen.render(width, height);
    assert!(plain.contains("ENDPOINT") && !plain.contains("PHASE") && !plain.contains("LOCK"), "{plain}");
    nerv(screen, true);
    let frame = screen.render(width, height);
    no_new_pixels(&plain, &frame);
    // Every column and name of the plain table is still there, a mark at most in the gap before the method.
    for row in plain.lines().filter_map(|line| line.split_once(" GET ")) {
        let kept =
            |line: &str| line.starts_with(row.0.trim_end()) && line.contains(&format!(" GET {}", row.1.trim_end()));
        assert!(frame.lines().any(kept), "{row:?}: {frame}");
    }
    frame
}

/// The endpoint's row, after its name.
fn row<'a>(frame: &'a str, endpoint: &str) -> &'a str {
    let line = frame.lines().find(|line| line.contains(" GET ") && line.contains(endpoint));
    line.and_then(|line| line.split_once(endpoint)).unwrap_or_else(|| panic!("{endpoint}: {frame}")).1.trim()
}

#[tokio::test]
async fn each_endpoint_says_how_it_does_against_its_own_median() {
    let mut screen = endpoints("nerv-drift");
    let frame = dressed(&mut screen, LARGE);
    let orders = row(&frame, "/api/orders/{id}");
    assert!(orders.ends_with(&shown("位相差 OUT OF PHASE")) && orders.contains("───···╂╂╂"), "{orders}");
    assert!(row(&frame, "/api/stock/{id}").ends_with(&shown("位相ずれ DRIFT")), "{frame}");
    let invoices = row(&frame, "/api/invoices/{id}");
    assert!(invoices.ends_with(&shown("位相同期 LOCK")) && !invoices.contains(['┴', '╂']), "{invoices}");
    assert!(row(&frame, "/api/reports").ends_with("TOO FEW"), "two slow ones say nothing: {frame}");
    let unknown = row(&frame, "/api/me");
    assert!(unknown.ends_with("TIME UNKNOWN") && unknown.contains('?') && !unknown.contains('─'), "{unknown}");
    assert!(row(&frame, "/api/regions").ends_with("QUIET"), "before the window: {frame}");
    assert!(frame.contains(&shown("位相 · PHASE")), "{frame}");
    assert!(frame.contains("each 30 s's p95 against the endpoint's own median of the last 10 min"), "{frame}");
    assert!(frame.contains("nothing stored") && frame.contains("DRIFT from 2×"), "{frame}");
    insta::assert_snapshot!("nerv_drift", frame);
}

#[tokio::test]
async fn a_narrower_table_keeps_its_names_whole_and_says_less_beside_them() {
    let mut screen = endpoints("nerv-drift-narrow");
    let middle = dressed(&mut screen, MIDDLE);
    assert!(row(&middle, "/api/orders/{id}").contains("OUT OF PHASE") && middle.contains("own median"), "{middle}");
    insta::assert_snapshot!("nerv_drift_120", middle);
    let small = dressed(&mut screen, SMALL);
    let marked = |frame: &str, row: &str| frame.lines().any(|line| line.contains(row));
    assert!(marked(&small, " Orders  ╂ GET ") && marked(&small, " Billing ╌ GET "), "its state's mark: {small}");
    assert!(small.contains("p95 to its own 10 min median") && small.contains("╂ OUT"), "what it means: {small}");
    insta::assert_snapshot!("nerv_drift_80", small);
    let english = dressed(&mut screen, (112, 35));
    let orders = row(&english, "/api/orders/{id}");
    assert!(orders.contains("╂╂╂  OUT OF PHASE") && !orders.contains('位'), "{orders}");
    let words = dressed(&mut screen, (92, 35));
    assert_eq!(row(&words, "/api/orders/{id}"), "OUT OF PHASE", "{words}");
    for size in [(60, 15), (40, 10), (12, 4), (250, 60), (170, 14)] {
        screen.render(size.0, size.1);
        screen.press("Enter");
        screen.render(size.0, size.1);
        screen.press("Enter");
    }
    let long = "/api/customers/addresses/history/of/every/change/made/since";
    serve(&mut screen, ("orders", long), Some(5.0), 5);
    let frame = dressed(&mut screen, MIDDLE);
    assert!(frame.contains("/api/customers/addresses/history/of/every/change"), "{frame}");
}

#[tokio::test]
async fn its_details_name_the_median_it_goes_by() {
    let mut screen = endpoints("nerv-drift-details");
    screen.press("Enter");
    nerv(&mut screen, true);
    let index = |screen: &mut Screen, endpoint: &str| {
        screen.press("g");
        for _ in 0..6 {
            let frame = screen.render(LARGE.0, LARGE.1);
            if frame.contains(&format!("│ GET {endpoint}")) {
                return frame;
            }
            screen.press("j");
        }
        panic!("{endpoint} isn't there");
    };
    let orders = index(&mut screen, "/api/orders/{id}");
    assert!(orders.contains("its own median of the last 10 min: 120 ms (23 requests)"), "{orders}");
    assert!(
        orders.contains(&shown("───···╂╂╂  位相差 OUT OF PHASE")) && orders.contains(" Orders  ╂ GET "),
        "{orders}"
    );
    insta::assert_snapshot!("nerv_drift_details", orders);
    let unknown = index(&mut screen, "/api/me");
    assert!(unknown.contains("no time known in the last 10 min"), "{unknown}");
    let few = index(&mut screen, "/api/reports");
    assert!(few.contains("2 requests with a time in the last 10 min: its median takes 5"), "{few}");
    let quiet = index(&mut screen, "/api/regions");
    assert!(quiet.contains("no request in the last 10 min"), "{quiet}");
}

#[tokio::test]
async fn the_errors_filter_leaves_the_reference_alone_and_no_requests_say_nothing() {
    let mut screen = endpoints("nerv-drift-filter");
    let failed = Finished {
        method: "GET".into(),
        path: "/api/orders/42".into(),
        status: 500,
        ms: Some(900.0),
        ..Finished::default()
    };
    let at = now().to_zoned_datetime(jiff::tz::TimeZone::system());
    screen.controller.requests.add("orders", failed, at);
    nerv(&mut screen, true);
    screen.press("v");
    let frame = screen.render(LARGE.0, LARGE.1);
    assert!(row(&frame, "/api/orders/{id}").ends_with(&shown("位相差 OUT OF PHASE")), "by all its requests: {frame}");
    screen.controller.requests.items.clear();
    let none = screen.render(LARGE.0, LARGE.1);
    assert!(none.contains("No requests yet") && !none.contains("own median"), "{none}");
}

#[tokio::test]
async fn it_is_worked_out_again_only_for_a_new_request_or_the_next_stretch() {
    let mut screen = endpoints("nerv-drift-cache");
    assert!(fresh(&mut screen.ui, &screen.controller).is_none(), "nothing to do outside NERV mode");
    nerv(&mut screen, true);
    let first = fresh(&mut screen.ui, &screen.controller).unwrap();
    screen.ui.now += Duration::from_secs(10);
    assert!(Arc::ptr_eq(&first, &fresh(&mut screen.ui, &screen.controller).unwrap()), "ten seconds of frames");
    screen.ui.now += Duration::from_secs(10);
    let next = fresh(&mut screen.ui, &screen.controller).unwrap();
    assert!(!Arc::ptr_eq(&first, &next), "the next stretch");
    serve(&mut screen, ("orders", "/api/orders/42"), Some(100.0), 0);
    assert!(!Arc::ptr_eq(&next, &fresh(&mut screen.ui, &screen.controller).unwrap()), "a new request");
    screen.press("Tab");
    assert!(fresh(&mut screen.ui, &screen.controller).is_none(), "another tab");
}

#[tokio::test]
async fn english_no_color_and_a_light_theme() {
    let mut screen = endpoints("nerv-drift-colours");
    nerv(&mut screen, true);
    screen.ui.set_theme("rei");
    let drawn = |screen: &mut Screen| {
        let mut terminal = Terminal::new(TestBackend::new(LARGE.0, LARGE.1)).unwrap();
        terminal.draw(|frame| super::super::draw(frame, &mut screen.ui, &screen.controller)).unwrap();
        terminal.backend().buffer().clone()
    };
    let (r, g, b) = Palette::MAGI.accent;
    assert!(drawn(&mut screen).content.iter().all(|cell| cell.fg != Color::Rgb(r, g, b)), "never MAGI's own");
    screen.ui.magi.labels = Some(Labels { english: true });
    let english = screen.render(LARGE.0, LARGE.1);
    assert!(english.contains(" PHASE   each 30 s's") && english.contains("  OUT OF PHASE"), "{english}");
    assert!(!english.contains(['位', '相']), "{english}");
    screen.ui.theme = Theme::no_color();
    let text = crate::dump::text(&drawn(&mut screen));
    assert!(text.contains('╂') && text.contains("OUT OF PHASE"), "{text}");
}
