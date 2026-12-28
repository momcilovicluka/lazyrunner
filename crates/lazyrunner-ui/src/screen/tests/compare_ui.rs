//! `C` on a request in `H` (#118): which worktree it's compared with, the question before a request that changes data -
//! naming the database both write to - the differences with the picked one in full, `n` `N` `Tab` `y`, what's said when
//! nothing differs or both refused, the motion and none with reduced motion, and the agent's `compare`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lazyrunner_core::changelog::VERSION;
use lazyrunner_core::run::app::Status;
use lazyrunner_core::run::compare::{Comparison, Reply};
use lazyrunner_core::run::compare_rules::Rules;
use lazyrunner_core::run::controller::compare::There;
use lazyrunner_core::run::instances;
use lazyrunner_core::run::worktree_db as db;
use lazyrunner_core::run::worktrees::{News, Worktree};
use lazyrunner_core::run::{Event, compare_path::Pattern};
use lazyrunner_core::testing::other_lazyrunner;
use serde_json::{Value, json};

use super::super::Overlay;
use super::super::compare::{Answers, Stage, View};
use super::super::mouse::Target;
use super::{Screen, Silent, agent, screen, with_requests};

const WIDE: (u16, u16) = (130, 24);
const FIX: &str = "/work/sample-fix";
const SECRETS: &str =
    "{\n  \"ConnectionStrings:Shop\": \"Server=localhost;Database=Shop;Trusted_Connection=True\"\n}\n";

/// The requests open with Orders running here, this checkout being `main`; another lazyrunner on `FIX` whose Orders is
/// in `state`.
fn opened(label: &str, state: &str) -> Screen {
    opened_with(label, state, json!({}))
}

pub(super) fn opened_with(label: &str, state: &str, settings: Value) -> Screen {
    let mut screen = screen(label, settings);
    let secrets = screen.temp.join("secrets.json");
    std::fs::write(&secrets, SECRETS).unwrap();
    screen.controller.use_sql(Arc::new(Silent), Arc::new(Silent), secrets);
    let state_dir = screen.controller.paths().state_dir.clone();
    let here = (FIX, screen.controller.project.id.as_str(), VERSION);
    let there = other_lazyrunner(&state_dir, here, &[("orders", state, 47301)]);
    instances::set_databases(&state_dir, there.pid, vec![db::identity("localhost", "Shop")], None).unwrap();
    let tree =
        |path: &Path, branch: &str| Worktree { path: path.into(), branch: Some(branch.into()), ..Worktree::default() };
    let worktrees = vec![tree(&screen.controller.root.clone(), "main"), tree(Path::new(FIX), "fix/login")];
    let generation = screen.controller.worktrees.generation;
    let news = News::Listed { worktrees: Some(worktrees), free: None };
    screen.controller.handle(Event::Worktrees { generation, news });
    with_requests(&mut screen);
    let orders = screen.controller.apps.iter().position(|app| app.key == "orders").unwrap();
    screen.controller.states[orders].status = Status::Running;
    screen.press("H");
    screen
}

pub(super) fn view(screen: &mut Screen) -> &mut View {
    match &mut screen.ui.overlay {
        Some(Overlay::Compare(view)) => view,
        _ => panic!("the comparison isn't open"),
    }
}

pub(super) fn reply(status: u16, ms: f64, body: &Value) -> Reply {
    Reply { status, ms, headers: Vec::new(), body: body.to_string().into_bytes(), cut: false }
}

/// The comparison shown as if both had just answered.
pub(super) fn answered(screen: &mut Screen, here: Reply, there: Reply) {
    let now = screen.ui.now;
    let rules = Rules { ignore: vec![Pattern::parse("$.version").unwrap()], ..Rules::default() };
    view(screen).stage = Stage::Done(Box::new(Answers::of(Comparison::of(here, there, &rules))), now);
}

pub(super) fn orders(screen: &mut Screen) {
    let here = json!({ "id": 42, "total": 12.5, "version": 3, "placedAt": "2026-10-22T09:41:07Z",
        "lines": [{ "id": 1, "qty": 2 }, { "id": 2, "qty": 1 }], "discount": 5 });
    let there = json!({ "id": 42, "total": 15, "version": 4, "placedAt": "2026-10-22T09:41:08Z",
        "lines": [{ "id": 1, "qty": 3 }, { "id": 2, "qty": 1 }], "note": "gift" });
    answered(screen, reply(200, 12.4, &here), reply(200, 48.0, &there));
}

#[tokio::test]
async fn a_request_is_compared_with_the_only_other_worktree_and_its_differences_are_listed() {
    let mut screen = opened("compare", "up");
    screen.press("C");
    assert!(matches!(view(&mut screen).stage, Stage::Sending(_)), "one other worktree: nothing to ask");
    assert_eq!(view(&mut screen).other().name, "sample-fix");
    assert!(screen.render(WIDE.0, WIDE.1).contains("asking main, then sample-fix"));
    orders(&mut screen);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("4 differences · 2 ignored"), "{frame}");
    insta::assert_snapshot!("compare", frame);
    screen.press("n");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains(" $.lines[id=1].qty\n") || frame.contains(" $.lines[id=1].qty "), "{frame}");
    assert_eq!(view(&mut screen).index, 3, "over the two ignored ones");
    screen.press("N N");
    assert_eq!(view(&mut screen).index, 5, "from the first to the last");
    screen.press("g y");
    assert!(screen.last_log().contains("the comparison"), "{}", screen.last_log());
    screen.press("Tab");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("\"total\": 12.5") && frame.contains("\"total\": 15"), "both bodies: {frame}");
    screen.press("Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))), "back to the requests");
}

#[tokio::test]
async fn a_request_that_changes_data_is_asked_about_and_the_shared_database_is_named() {
    let mut screen = opened("compare-post", "up");
    let post = screen.controller.requests.items.iter_mut().find(|request| request.method == "POST").unwrap();
    post.sent_length = "52".into();
    screen.press("j j C");
    assert!(matches!(view(&mut screen).stage, Stage::Asking));
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("Send POST /api/orders in main, then in sample-fix?"), "{frame}");
    assert!(frame.contains("Both write to Shop - the second call sees the first one's data."), "{frame}");
    assert!(frame.contains("Its 52-byte body isn't in the log, so it's sent without one."), "{frame}");
    insta::assert_snapshot!("compare_asks", frame);
    screen.press("Enter");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))), "Enter isn't a yes");
    screen.press("C y");
    assert!(matches!(view(&mut screen).stage, Stage::Sending(_)));
}

#[tokio::test]
async fn it_isnt_sent_once_the_other_lazyrunner_closed_and_one_left_while_sending_still_reports() {
    let mut screen = opened("compare-closed", "up");
    screen.press("j j C");
    let state_dir = screen.controller.paths().state_dir.clone();
    std::fs::remove_file(instances::file(&state_dir)).unwrap();
    screen.press("y");
    let Stage::Failed(why) = &view(&mut screen).stage else { panic!("it was sent") };
    assert!(why.contains("no other worktree has a lazyrunner open"), "{why}");
    assert!(screen.ui.comparing.is_empty());

    let mut screen = opened("compare-left", "up");
    screen.press("C Esc");
    assert_eq!(screen.ui.comparing.len(), 1);
    for _ in 0..500 {
        super::super::compare::poll(&mut screen.ui, &mut screen.controller);
        if screen.ui.comparing.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(screen.last_log().contains("couldn't be compared"), "no app is there: {}", screen.last_log());
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))));
}

#[tokio::test]
async fn answers_that_come_while_another_box_is_open_over_it_are_there_when_it_closes() {
    let mut screen = opened("compare-behind", "up");
    screen.press("C ?");
    assert!(!matches!(screen.ui.overlay, Some(Overlay::Compare(_))), "the keys are over it");
    for _ in 0..500 {
        super::super::compare::poll(&mut screen.ui, &mut screen.controller);
        if screen.ui.comparing.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    screen.press("Esc");
    screen.render(WIDE.0, WIDE.1);
    assert!(matches!(view(&mut screen).stage, Stage::Failed(_)), "not still sending");
}

#[tokio::test]
async fn what_the_spec_tab_remembers_is_said_before_its_sent() {
    let mut screen = opened("compare-remembered", "up");
    screen.press("j j C");
    let asked = &mut view(&mut screen).asked;
    asked.headers = vec![("Authorization".into(), "Bearer abc".into())];
    asked.body = Some("{\"qty\":2}".into());
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("It goes with Authorization, a 9-byte body, as last sent from the spec tab."), "{frame}");
    assert!(!frame.contains("abc"));
    answered(&mut screen, reply(401, 1.0, &json!({})), reply(401, 1.0, &json!({})));
    assert!(screen.render(WIDE.0, WIDE.1).contains("both answered 401 to who the spec tab last said is asking"));
}

#[tokio::test]
async fn with_more_than_one_worktree_it_asks_which_and_the_last_one_is_the_default() {
    let mut screen = opened("compare-which", "up");
    screen.press("C");
    let other = There {
        root: PathBuf::from("/work/sample-old"),
        name: "sample-old".into(),
        port: 47401,
        shared_database: None,
    };
    view(&mut screen).others.push(other);
    orders(&mut screen);
    screen.press("C");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("1 ● sample-fix  Orders on :47301"), "{frame}");
    assert!(frame.contains("2 ● sample-old  Orders on :47401"), "{frame}");
    screen.press("2");
    assert_eq!(view(&mut screen).other().name, "sample-old");
    assert_eq!(screen.ui.compared_with.as_deref(), Some(Path::new("/work/sample-old")));
    orders(&mut screen);
    screen.press("C");
    assert!(matches!(view(&mut screen).stage, Stage::Picking(1)), "the last one picked");
    screen.click(Target::Item(0));
    assert_eq!(view(&mut screen).other().name, "sample-fix");
}

#[tokio::test]
async fn why_it_cant_compare_is_in_the_log() {
    let mut screen = opened("compare-stopped", "stopped");
    screen.press("C");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))));
    assert_eq!(screen.last_log(), "Can't compare: Orders is stopped in sample-fix - start it there first.");
    let mut alone = super::screen("compare-alone", json!({}));
    with_requests(&mut alone);
    alone.press("H C");
    assert!(alone.last_log().starts_with("Can't compare: no other worktree has a lazyrunner open"));
}

#[tokio::test]
async fn the_same_answers_are_stamped_and_two_refusals_say_little() {
    let mut screen = opened("compare-same", "up");
    screen.press("C");
    let body = json!({ "id": 42 });
    answered(&mut screen, reply(200, 10.0, &body), reply(200, 10.0, &body));
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains(" SAME") && frame.contains("Status, headers and body are the same."), "{frame}");
    answered(&mut screen, reply(401, 10.0, &json!({})), reply(401, 11.0, &json!({})));
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("both answered 401: the app's log keeps no Authorization header"), "{frame}");
}

#[tokio::test]
async fn the_halves_meet_the_bars_race_and_nothing_moves_with_reduced_motion() {
    use super::super::compare_paint::animating;
    let mut screen = opened("compare-motion", "up");
    screen.ui.motion.enabled = true;
    screen.press("C");
    orders(&mut screen);
    let first = screen.render(WIDE.0, WIDE.1);
    assert!(animating(&screen.ui));
    assert!(!first.contains("~ $.total"), "its left half is still off the edge: {first}");
    assert!(!first.contains('✓'), "neither bar is there yet: {first}");
    screen.ui.now += Duration::from_millis(180);
    assert!(screen.render(WIDE.0, WIDE.1).contains("~ $.total"), "they met");
    screen.ui.now += Duration::from_secs(1);
    let settled = screen.render(WIDE.0, WIDE.1);
    assert!(!animating(&screen.ui) && settled.contains("12 ms ✓"), "{settled}");
    let mut screen = opened_with("compare-still", "up", json!({ "reducedMotion": true }));
    screen.ui.motion.enabled = true;
    screen.press("C");
    screen.render(WIDE.0, WIDE.1);
    orders(&mut screen);
    assert!(!animating(&screen.ui));
    let above_the_status_line = |frame: &str| frame.lines().take(16).collect::<Vec<_>>().join("\n");
    let still = screen.render(WIDE.0, WIDE.1);
    assert_eq!(above_the_status_line(&still), above_the_status_line(&settled), "all of it at once");
}

#[tokio::test]
async fn it_fits_a_narrow_terminal() {
    let mut screen = opened("compare-narrow", "up");
    screen.press("C");
    orders(&mut screen);
    for (width, height) in [(60, 16), (60, 15), (30, 8), (12, 4)] {
        let frame = screen.render(width, height);
        assert!(width < 60 || height < 15 || frame.contains("Compare"), "its title stays: {frame}");
        screen.press("Tab");
        screen.render(width, height);
        screen.press("Tab");
    }
}

#[tokio::test]
async fn an_agent_is_told_where_both_go_and_asked_to_confirm_what_changes_data() {
    let mut screen = opened("compare-agent", "up");
    let get = agent(&mut screen, "compare", json!({ "id": 1, "headers": ["Authorization"] }), None);
    let plan = &get["result"];
    assert_eq!(plan["here"], json!({ "worktree": "main", "url": "http://localhost:47201/api/orders/42" }), "{get}");
    assert_eq!(plan["there"], json!({ "worktree": "sample-fix", "url": "http://localhost:47301/api/orders/42" }));
    assert_eq!(plan["shared_database"], "Shop");
    let logged = "▸ claude-code · sample: compare GET /api/orders/42 with sample-fix (headers Authorization)";
    assert_eq!(screen.last_log(), logged);
    let post = agent(&mut screen, "compare", json!({ "id": 2, "with": "SAMPLE-FIX" }), None);
    assert_eq!(post["code"], "needs_confirm", "{post}");
    let said = post["error"].as_str().unwrap();
    assert!(said.contains("both write to Shop - the second call sees the first one's data"), "{said}");
    let confirmed = agent(&mut screen, "compare", json!({ "id": 2, "with": FIX, "confirm": true }), None);
    assert_eq!(confirmed["result"]["method"], "POST", "by its folder too: {confirmed}");
    let unknown = agent(&mut screen, "compare", json!({ "id": 1, "with": "elsewhere" }), None);
    assert_eq!(unknown["code"], "not_found", "{unknown}");
}
