//! Agents together (#36, 1.158.0): follow mode follows one leader and `F` hands the lead on, other agents' calls move
//! nothing; a chip per agent in the panel, a click showing its calls; each agent's test results its own; a build
//! queued at the machine's run gate says so in its column; and a stack that would leave too little memory asks first.

use std::time::Duration;

use lazyrunner_core::run::gate::{self, Op, Slot};
use lazyrunner_core::testing::{ended_test_run, older_process};
use serde_json::{Value, json};

use super::super::mouse::Target;
use super::{Screen, screen, with_suites};

const REVIEWER: &str = "claude-code · sample · reviewer";
const CODEX: &str = "codex · sample";

/// An agent's request: `client`, with the label it gave itself (if any).
fn call(screen: &mut Screen, client: &str, label: Option<&str>, op: &str, args: Value) -> Value {
    let mut request = json!({ "v": crate::agent::PROTOCOL, "op": op, "args": args, "client": client });
    if let Some(label) = label {
        request[crate::agent::AGENT_LABEL] = json!(label);
    }
    crate::agent::handle(&mut screen.ui, &mut screen.controller, &request)
}

fn kind(screen: &Screen) -> Option<&'static str> {
    screen.ui.overlay.as_ref().map(|overlay| overlay.kind())
}

#[tokio::test]
async fn follow_mode_follows_its_leader_only_and_f_hands_the_lead_to_the_next_agent() {
    let mut screen = screen("agents-leader", json!({ "followAgent": true }));
    call(&mut screen, "claude-code", Some("reviewer"), "status", json!({}));
    assert!(screen.ui.follow.on, "followAgent: the first call starts following");
    assert_eq!(screen.ui.follow.client, REVIEWER, "the first to call leads");
    call(&mut screen, "codex", None, "ports", json!({}));
    assert_eq!(kind(&screen), None, "another agent's call moves nothing");
    call(&mut screen, "claude-code", Some("reviewer"), "ports", json!({}));
    assert_eq!(kind(&screen), Some("ports"), "the leader's does");
    assert!(screen.frame().contains("following claude-code · reviewer"), "{}", screen.frame());
    screen.press("F");
    assert!(screen.ui.follow.on && screen.ui.follow.client == CODEX, "F: the next agent leads");
    assert!(screen.frame().contains("following codex"), "{}", screen.frame());
    call(&mut screen, "claude-code", Some("reviewer"), "audit", json!({}));
    assert_ne!(kind(&screen), Some("audit"), "the old leader moves nothing now");
    screen.press("F");
    assert!(!screen.ui.follow.on, "each led once: F gives the keys back");
}

#[test]
fn a_new_leaders_name_rolls_in_like_an_odometer() {
    use super::super::follow::rolling;
    assert_eq!(rolling("codex", "cursor", 0.0), "codex");
    assert_eq!(rolling("codex", "cursor", 1.0), "cursor");
    let midway = rolling("codex", "cursor", 0.5);
    assert!(midway != "codex" && midway != "cursor", "{midway}");
}

#[tokio::test]
async fn each_agent_has_a_chip_whose_click_shows_its_calls_and_a_quiet_one_goes() {
    let mut screen = screen("agents-chips", json!({}));
    call(&mut screen, "claude-code", Some("reviewer"), "status", json!({}));
    call(&mut screen, "claude-code", Some("reviewer"), "no_such_op", json!({}));
    call(&mut screen, "codex", None, "ports", json!({}));
    let frame = screen.render(200, 30);
    assert!(frame.contains("● claude-code · reviewer no such op"), "{frame}");
    assert!(frame.contains("● codex ports"), "{frame}");
    call(&mut screen, "cursor", None, "status", json!({}));
    call(&mut screen, "gemini", None, "status", json!({}));
    assert!(screen.render(240, 30).contains("+1"), "three chips, then +N");
    screen.click(Target::Agent(0));
    assert_eq!(kind(&screen), Some("agents"));
    let calls = screen.render(200, 30);
    assert!(calls.contains("no such op") && calls.contains("unknown_op") && calls.contains("ok"), "{calls}");
    screen.press("Esc");
    screen.ui.now += Duration::from_secs(11 * 60);
    assert!(!screen.render(200, 30).contains("● codex"), "quiet for 10 minutes: gone");
}

#[tokio::test]
async fn an_agents_test_results_are_its_own_run_s_unless_it_asks_for_another() {
    use lazyrunner_core::run::suites::Status as SuiteStatus;
    let mut screen = screen("agents-results", json!({}));
    with_suites(&mut screen);
    let mine = ended_test_run(&mut screen.controller, Some(REVIEWER), &["dotnet:orders"]);
    let orders = &mut screen.controller.suites.as_mut().unwrap()[0];
    (orders.status, orders.failed, orders.passed) = (SuiteStatus::Passed, 0, 2);
    let theirs = ended_test_run(&mut screen.controller, Some(CODEX), &["dotnet:orders"]);
    let ask = |screen: &mut Screen, client: &str, label: Option<&str>, args: Value| {
        call(screen, client, label, "tests", args)["result"].clone()
    };
    let suite = json!({ "suite": "Orders.Tests", "run": "mine" });
    let reviewer = ask(&mut screen, "claude-code", Some("reviewer"), suite.clone());
    assert_eq!((reviewer["failed"].as_u64(), reviewer["run"]["id"].as_u64()), (Some(1), Some(mine)), "{reviewer}");
    assert_eq!(reviewer["run"]["by"], REVIEWER);
    assert!(reviewer["run"]["kept"].is_string(), "as it ended: {reviewer}");
    let codex = ask(&mut screen, "codex", None, suite.clone());
    assert_eq!((codex["failed"].as_u64(), codex["run"]["id"].as_u64()), (Some(0), Some(theirs)), "{codex}");
    let none = ask(&mut screen, "cursor", None, suite);
    assert!(none["note"].as_str().is_some_and(|note| note.contains("you started no test run")), "{none}");
    assert_eq!(none["run"]["id"].as_u64(), Some(theirs), "the latest, whoever ran it");
    let by_id = ask(&mut screen, "codex", None, json!({ "suite": "Orders.Tests", "run": mine }));
    assert_eq!(by_id["run"]["id"].as_u64(), Some(mine));
    let by_who = ask(&mut screen, "cursor", None, json!({ "suite": "Orders.Tests", "who": "reviewer" }));
    assert_eq!(by_who["run"]["id"].as_u64(), Some(mine));
    let all = ask(&mut screen, "claude-code", Some("reviewer"), json!({ "run": "mine" }));
    assert_eq!(all["suites"].as_array().map(Vec::len), Some(1), "without suite: the run's suites: {all}");
    let status = call(&mut screen, "claude-code", Some("reviewer"), "status", json!({}));
    assert_eq!(status["result"]["mine"]["tests"]["run"].as_u64(), Some(mine), "{status}");
}

#[tokio::test]
async fn a_build_waits_at_a_full_run_gate_its_column_saying_behind_whom() {
    let mut screen = screen("agents-gate", json!({ gate::PARALLEL_RUNS: 1 }));
    let state_dir = screen.controller.paths().state_dir.clone();
    let holder = Slot {
        pid: older_process(),
        owner: "elsewhere".into(),
        op: Op::Tests,
        what: "tests: Cart.Tests".into(),
        worktree: "shop-fix".into(),
        identity: Some("codex · shop-fix".into()),
        since: gate::now_millis(),
    };
    assert_eq!(gate::ask(&state_dir, holder, 1, false).unwrap(), gate::Turn::Go);
    screen.press("b");
    super::super::keys::run_deferred(&mut screen.ui, &mut screen.controller);
    assert!(screen.controller.build_waiting(), "{:?}", screen.controller.log.back());
    let frame = screen.render(400, 30);
    assert!(frame.contains("● queued behind shop-fix (codex · shop-fix): tests: Cart.Tests"), "{frame}");
    assert!(screen.controller.log.iter().any(|entry| entry.text.contains("queued behind shop-fix")));
    screen.press("S");
    assert!(!screen.controller.build_waiting(), "S cancels a queued build too");
    assert_eq!(gate::read(&state_dir).queued.len(), 0, "its place given back");
    gate::release_owner(&state_dir, "elsewhere").unwrap();
}

#[tokio::test]
async fn starting_every_app_with_too_little_memory_asks_first_with_the_floor_on_a_bar() {
    let mut screen = screen("agents-memory", json!({ "memoryFloorGb": 2, "reducedMotion": true }));
    screen.controller.free_memory = || 3072.0;
    lazyrunner_core::testing::peaked(&mut screen.controller, "orders", 1536.0);
    screen.press("U");
    assert_eq!(kind(&screen), Some("confirm"), "{:?}", screen.controller.log.back());
    let frame = screen.render(140, 30);
    assert!(frame.contains("Start every app with this little memory?"), "{frame}");
    assert!(frame.contains("Free 3 GB, the stack needs ~1.5 GB (last runs' peaks), the floor is 2 GB"), "{frame}");
    assert!(frame.contains("┃") && frame.contains("memoryFloorGb"), "the floor on the bar: {frame}");
    screen.press("n");
    assert!(screen.controller.states.iter().all(|state| !state.is_running()), "n starts nothing");
    let refused = call(&mut screen, "claude-code", None, "start", json!({}));
    assert_eq!(refused["code"], "low_memory", "{refused}");
    assert_eq!(refused["memory"]["floor_mb"], 2048.0, "{refused}");
}
