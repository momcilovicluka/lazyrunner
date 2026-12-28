//! `C` on `H`'s endpoints (#118): the endpoints that differ listed the worst first, those of other methods only sent one
//! by one, `Enter` in full and back, `v`, `Esc` stopping it, what's said without another worktree or when all are the
//! same, the motion and none with reduced motion, and the agent's `compare` with `endpoints`.

use std::sync::Arc;
use std::time::Duration;

use lazyrunner_core::run::compare::Failure;
use lazyrunner_core::run::compare_all::{Answers, Ending, State as Progress};
use lazyrunner_core::run::controller::compare::Elsewhere;
use lazyrunner_core::run::instances;
use lazyrunner_core::run::requests::Finished;
use serde_json::{Value, json};

use super::super::Overlay;
use super::super::compare_all::{Item, Run, Stage, View, place};
use super::super::compare_all_paint::animating;
use super::super::mouse::Target;
use super::compare_ui::opened_with;
use super::{Screen, agent};

const WIDE: (u16, u16) = (130, 24);
const MORE: [(&str, &str, &str); 6] = [
    ("GET", "/api/customers?page=2", "application/json"),
    ("GET", "/api/products", "application/json"),
    ("GET", "/api/stock/7", "application/json"),
    ("GET", "/api/me", "application/json"),
    ("GET", "/api/reports/export", "application/pdf"),
    ("DELETE", "/api/orders/42", ""),
];

/// The requests open with more endpoints served, on the endpoints.
pub(super) fn endpoints(label: &str, settings: Value) -> Screen {
    let mut screen = opened_with(label, "up", settings);
    let at = screen.controller.requests.items[0].at.clone();
    for (method, path, content) in MORE {
        let (method, path, content) = (method.to_string(), path.to_string(), content.to_string());
        let request = Finished { method, path, content, status: 200, ms: Some(10.0), ..Finished::default() };
        screen.controller.requests.add("orders", request, at.clone());
    }
    screen.press("Tab");
    screen
}

fn view(screen: &Screen) -> &View {
    match &screen.ui.overlay {
        Some(Overlay::CompareAll(view)) => view,
        _ => panic!("the endpoints aren't compared"),
    }
}

pub(super) fn run(screen: &mut Screen) -> &mut Run {
    screen.ui.compare_all.run.as_mut().expect("the endpoints compared")
}

fn picked(screen: &mut Screen) -> String {
    let run = screen.ui.compare_all.run.as_ref().unwrap();
    let view = view(screen);
    let item: Item = run.items(view.all)[place(run, view).unwrap()];
    run.request(item).endpoint.clone()
}

pub(super) fn same(ms: (f64, f64)) -> Answers {
    Answers { statuses: (200, 200), ms, counted: 0, ignored: 0, first: None, cut: false, refused: false }
}

/// It's over, with these answers: what isn't in `answered` is the same.
pub(super) fn answered(screen: &mut Screen, answered: &[(&str, Progress)]) {
    let now = screen.ui.now;
    let run = run(screen);
    run.now.ending = Some(Ending::Complete);
    run.now.elapsed = Duration::from_millis(1400);
    for row in &mut run.now.rows {
        let found = answered.iter().find(|(endpoint, _)| row.target.request.endpoint == *endpoint);
        row.state = found.map_or_else(|| Progress::Done(same((9.0, 11.0))), |(_, state)| state.clone());
    }
    run.landed.fill(Some(now));
}

pub(super) fn mixed(screen: &mut Screen) {
    let differs = Answers { counted: 3, ignored: 1, first: Some("$.items[id=4].total".into()), ..same((12.0, 14.0)) };
    let failure = Failure { here: Some(200), why: "connection refused".into() };
    let of = Progress::Done;
    answered(
        screen,
        &[
            ("/api/customers", of(Answers { statuses: (500, 200), counted: 2, ..same((31.0, 12.0)) })),
            ("/api/orders/{id}", of(differs)),
            ("/api/products", Progress::Failed(Arc::new(failure))),
            ("/api/stock/{id}", of(same((480.0, 12.0)))),
        ],
    );
}

#[tokio::test]
async fn the_endpoints_that_differ_are_listed_the_worst_first() {
    let mut screen = endpoints("compare-all", json!({}));
    assert!(screen.render(WIDE.0, WIDE.1).contains("C compare every one"));
    screen.press("C");
    assert!(matches!(view(&screen).stage, Stage::Listed), "one other worktree: nothing to ask");
    assert!(screen.last_log().contains("Comparing 5 endpoints with sample-fix…"), "{}", screen.last_log());
    assert!(screen.render(WIDE.0, WIDE.1).contains("of 5 endpoints"), "how far it is");
    mixed(&mut screen);
    let frame = screen.render(WIDE.0, WIDE.1);
    insta::assert_snapshot!("compare_all", frame);
    let line =
        |text: &str| frame.lines().position(|line| line.contains(text)).unwrap_or_else(|| panic!("{text}: {frame}"));
    let order = ["/api/customers ", "/api/products ", "/api/orders/{id} ", "/api/stock/{id} ", "POST /api/orders"];
    assert!(order.map(line).is_sorted(), "{frame}");
    assert!(!frame.contains("/api/me"), "what's the same is only counted: {frame}");
    screen.press("v");
    assert!(screen.render(WIDE.0, WIDE.1).contains("/api/me"), "v shows it");
    screen.press("G");
    let end = screen.render(WIDE.0, WIDE.1);
    assert!(end.contains("/api/reports/export") && end.contains("a download"), "{end}");
    screen.press("y");
    assert!(screen.last_log().contains("the comparison"), "{}", screen.last_log());
}

#[tokio::test]
async fn enter_compares_the_picked_one_in_full_and_asks_before_one_that_changes_data() {
    let mut screen = endpoints("compare-all-enter", json!({}));
    screen.press("C");
    mixed(&mut screen);
    screen.press("j j");
    assert_eq!(picked(&mut screen), "/api/orders/{id}");
    screen.press("Enter");
    let Some(Overlay::Compare(full)) = &screen.ui.overlay else { panic!("it isn't compared in full") };
    assert_eq!((full.request.path.as_str(), full.other().name.as_str()), ("/api/orders/43", "sample-fix"));
    screen.press("Esc");
    assert_eq!(picked(&mut screen), "/api/orders/{id}", "back on it");
    screen.press("G Enter");
    assert!(screen.last_log().contains("/api/reports/export isn't compared: it's a download"), "{}", screen.last_log());
    screen.press("k Enter");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("in main, then in sample-fix?") && frame.contains("It changes data"), "{frame}");
    assert!(frame.contains("Every endpoint"), "over the list: {frame}");
    screen.press("n Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))), "back to the endpoints");
}

#[tokio::test]
async fn esc_stops_it_and_h_leaves_it_going() {
    let mut screen = endpoints("compare-all-stop", json!({}));
    screen.press("C h");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))));
    assert!(run(&mut screen).now.ending.is_none(), "it goes on");
    screen.press("C");
    assert!(matches!(view(&screen).stage, Stage::Listed), "shown again, not started again");
    screen.press("Esc");
    assert_eq!(run(&mut screen).now.ending, Some(Ending::Stopped));
    assert!(screen.last_log().contains("compared with sample-fix") && screen.last_log().ends_with("- stopped"));
    assert!(screen.render(WIDE.0, WIDE.1).contains("stopped: 0 of 5 endpoints compared"));
    screen.press("Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))));
}

#[tokio::test]
async fn it_says_why_it_cant_and_when_every_answer_is_the_same() {
    let mut screen = endpoints("compare-all-alone", json!({}));
    let file = instances::file(&screen.controller.paths().state_dir);
    std::fs::remove_file(file).unwrap();
    screen.press("C");
    assert!(screen.last_log().contains("no other worktree has a lazyrunner open"), "{}", screen.last_log());
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))));

    let mut screen = endpoints("compare-all-same", json!({}));
    screen.press("C");
    answered(&mut screen, &[]);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("✓ All 5 endpoints answer the same"), "{frame}");
}

#[tokio::test]
async fn with_more_than_one_worktree_it_asks_which() {
    let mut screen = endpoints("compare-all-which", json!({}));
    screen.press("C Esc");
    let Some(Overlay::CompareAll(open)) = &mut screen.ui.overlay else { panic!("the endpoints aren't compared") };
    let tax = Elsewhere { root: "/work/sample-tax".into(), name: "sample-tax".into(), ..open.others[0].clone() };
    open.others.insert(0, tax);
    open.stage = Stage::Picking(0);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("Compare with which worktree?") && frame.contains("sample-tax  Orders"), "{frame}");
    screen.press("1");
    assert!(screen.last_log().contains("no longer runs in"), "it closed meanwhile: {}", screen.last_log());
    assert!(matches!(view(&screen).stage, Stage::Listed), "back to what was compared");
    assert_eq!(run(&mut screen).there.name, "sample-fix");
}

#[tokio::test]
async fn it_fits_a_small_terminal() {
    let mut screen = endpoints("compare-all-small", json!({}));
    screen.press("C");
    mixed(&mut screen);
    for (width, height) in [(60, 15), (80, 24), (40, 10)] {
        for _ in 0..8 {
            let frame = screen.render(width, height);
            let shown = picked(&mut screen);
            let shown = shown.rsplit('/').next().unwrap();
            assert!(width < 60 || frame.contains(shown), "{width}x{height}, the picked one stays seen: {frame}");
            screen.press("j");
        }
        screen.press("g");
    }
    insta::assert_snapshot!("compare_all_small", screen.render(60, 15));
}

#[tokio::test]
async fn a_line_that_differs_nudges_as_it_lands_and_nothing_moves_with_reduced_motion() {
    let mut screen = endpoints("compare-all-motion", json!({}));
    screen.ui.motion.enabled = true;
    screen.press("C");
    screen.render(WIDE.0, WIDE.1);
    screen.ui.now += Duration::from_secs(1);
    screen.render(WIDE.0, WIDE.1);
    mixed(&mut screen);
    screen.ui.now += Duration::from_millis(45);
    assert!(animating(&screen.ui));
    let landing = screen.render(WIDE.0, WIDE.1);
    assert!(landing.contains("\n   ✗ /api/customers"), "aside as it lands: {landing}");
    screen.ui.now += Duration::from_secs(1);
    let settled = screen.render(WIDE.0, WIDE.1);
    assert!(!animating(&screen.ui) && settled.contains("\n ✗ /api/customers"), "{settled}");
    let mut screen = endpoints("compare-all-still", json!({ "reducedMotion": true }));
    screen.ui.motion.enabled = true;
    screen.press("C");
    mixed(&mut screen);
    assert!(!animating(&screen.ui));
    assert!(screen.render(WIDE.0, WIDE.1).contains("\n ✗ /api/customers"), "there at once");
}

#[tokio::test]
async fn an_agent_is_told_every_endpoint_and_what_isnt_sent() {
    let mut screen = endpoints("compare-all-agent", json!({}));
    let said = agent(&mut screen, "compare", json!({ "endpoints": true }), None);
    let plan = &said["result"];
    let targets = plan["targets"].as_array().unwrap_or_else(|| panic!("{said}"));
    assert_eq!(targets.len(), 5, "{said}");
    let orders = targets.iter().find(|target| target["path"] == "/api/orders/43").expect("by its last request");
    assert_eq!(orders["here"], "http://localhost:47201/api/orders/43");
    assert_eq!(orders["there"], "http://localhost:47301/api/orders/43");
    let methods: Vec<&Value> = plan["others"].as_array().unwrap().iter().map(|other| &other["method"]).collect();
    assert_eq!(methods, ["DELETE", "POST"], "named, not sent");
    assert_eq!(plan["skipped"][0]["why"], "a download");
    assert_eq!(plan["left_out"][0]["app"], "billing", "it doesn't run here: {said}");
    let unknown = agent(&mut screen, "compare", json!({ "endpoints": true, "with": "elsewhere" }), None);
    assert_eq!(unknown["code"], "not_found", "{unknown}");
}

#[tokio::test]
async fn results_stay_until_asked_for_again_and_then_nothing_is_picked() {
    let mut screen = endpoints("compare-all-again", json!({}));
    screen.press("C");
    mixed(&mut screen);
    screen.press("j j h");
    screen.ui.now += Duration::from_secs(300);
    let file = instances::file(&screen.controller.paths().state_dir);
    let open = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    screen.press("C");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("3 differences") && frame.contains("5m"), "kept, and how old: {frame}");
    screen.press("C");
    assert!(screen.last_log().contains("Can't compare"), "{}", screen.last_log());
    assert!(matches!(view(&screen).stage, Stage::Listed) && run(&mut screen).now.ending.is_some(), "still there");
    std::fs::write(&file, open).unwrap();
    screen.press("j j .");
    assert!(run(&mut screen).now.ending.is_none(), "started again");
    assert!(view(&screen).picked.is_none(), "a place in the old list says nothing of the new one");
    screen.press("Esc");
}

#[tokio::test]
async fn an_agents_keys_cant_say_yes_for_one_that_changes_data() {
    let mut screen = endpoints("compare-all-keys", json!({}));
    screen.press("C");
    mixed(&mut screen);
    let pressed = agent(&mut screen, "press_keys", json!({ "keys": "j j j j Enter y" }), None);
    assert_eq!(pressed["ok"], false, "{pressed}");
    assert!(pressed["error"].as_str().unwrap().contains("DELETE /api/orders/42 in both worktrees?"), "{pressed}");
    assert!(screen.ui.comparing.is_empty(), "nothing was sent");
}

#[tokio::test]
async fn a_finished_run_is_said_in_the_log_with_its_view_closed_and_the_requests_cleared() {
    let mut screen = opened_with("compare-all-log", "up", json!({}));
    screen.press("Tab C H");
    screen.controller.requests.items.clear();
    let until = std::time::Instant::now() + Duration::from_secs(30);
    while run(&mut screen).now.ending.is_none() && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
        super::super::compare_all::poll(&mut screen.ui, &mut screen.controller);
    }
    assert_eq!(run(&mut screen).now.ending, Some(Ending::Complete));
    assert_eq!(screen.last_log(), "Δ 1 endpoint compared with sample-fix: 1 didn't answer", "no app listens there");
}

#[tokio::test]
async fn a_click_picks_one_and_a_second_compares_it_in_full() {
    let mut screen = endpoints("compare-all-click", json!({}));
    screen.press("C");
    mixed(&mut screen);
    screen.render(WIDE.0, WIDE.1);
    screen.click(Target::Item(2));
    assert_eq!(picked(&mut screen), "/api/orders/{id}");
    screen.click(Target::Item(2));
    assert!(matches!(screen.ui.overlay, Some(Overlay::Compare(_))), "in full");
}
