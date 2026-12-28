//! `C` on a suite in `T` (#118): which worktree it's compared with, what each run is doing, the tests that differ with
//! both results of one side by side, what's said when nothing differs or both use one database, what stops it and
//! what it leaves alone, the motion and none with reduced motion, and the agent's `compare` with a suite. The other
//! worktree's lazyrunner is played on a real control channel.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use lazyrunner_core::changelog::VERSION;
use lazyrunner_core::run::Event;
use lazyrunner_core::run::gate::{self, Op, Slot};
use lazyrunner_core::run::instances;
use lazyrunner_core::run::suites::{Outcome, Status, Suite, TestResult};
use lazyrunner_core::run::worktree_db as db;
use lazyrunner_core::run::worktrees::{News, Worktree};
use lazyrunner_core::testing::other_side::{OtherSide, Script};
use lazyrunner_core::testing::{older_process, other_lazyrunner};
use serde_json::{Value, json};

use super::super::Overlay;
use super::super::compare_suites::{Ending, Over, Stage, View, begin, poll};
use super::super::mouse::Target;
use super::{Screen, agent, screen, with_suites};

const WIDE: (u16, u16) = (130, 24);
const SMALL: (u16, u16) = (60, 15);
const FIX: &str = "/work/sample-fix";
const KEY: &str = "dotnet:orders";
const COMPARE: &str = "compare";
const RESULT: &str = "compare_result";

/// The tests view open on Orders.Tests, this checkout being `main`; each of `others` another worktree with a
/// lazyrunner open.
fn opened_with(label: &str, others: &[&str], shared: bool) -> Screen {
    // Another worktree's build holds the only slot, so no real dotnet starts: the run here waits until a test ends it.
    let mut screen = screen(label, json!({ gate::PARALLEL_RUNS: 1, "testParallelism": 4 }));
    let state_dir = screen.controller.paths().state_dir.clone();
    let holder = Slot {
        pid: older_process(),
        owner: "elsewhere".into(),
        op: Op::Build,
        what: "build Orders".into(),
        worktree: "sample-old".into(),
        identity: None,
        since: gate::now_millis(),
    };
    gate::ask(&state_dir, holder, 1, false).unwrap();
    let tree =
        |path: &Path, branch: &str| Worktree { path: path.into(), branch: Some(branch.into()), ..Worktree::default() };
    let mut worktrees = vec![tree(&screen.controller.root.clone(), "main")];
    let mut open = Vec::new();
    for root in others {
        let there = other_lazyrunner(&state_dir, (root, &screen.controller.project.id, VERSION), &[]);
        open.push(json!(there));
        if shared {
            instances::set_databases(&state_dir, there.pid, vec![db::identity("localhost", "Shop")], None).unwrap();
        }
        worktrees.push(tree(Path::new(root), "fix/login"));
    }
    if others.len() > 1 {
        // They're one process here, and a process registers once.
        registry(&screen, |list| *list = open);
    }
    if shared {
        let secrets = screen.temp.join("secrets.json");
        let text = "{\n  \"ConnectionStrings:Shop\": \"Server=localhost;Database=Shop;Trusted_Connection=True\"\n}\n";
        std::fs::write(&secrets, text).unwrap();
        screen.controller.use_sql(std::sync::Arc::new(super::Silent), std::sync::Arc::new(super::Silent), secrets);
    }
    let generation = screen.controller.worktrees.generation;
    let news = News::Listed { worktrees: Some(worktrees), free: None };
    screen.controller.handle(Event::Worktrees { generation, news });
    with_suites(&mut screen);
    screen.press("T");
    screen
}

pub(super) fn opened(label: &str) -> Screen {
    opened_with(label, &[FIX], false)
}

/// Changes the list of the open lazyrunners.
fn registry(screen: &Screen, change: impl FnOnce(&mut Vec<Value>)) {
    let file = instances::file(&screen.controller.paths().state_dir);
    let mut open: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    change(open["instances"].as_array_mut().unwrap());
    std::fs::write(&file, open.to_string()).unwrap();
}

/// The other worktree's lazyrunner, answering on a channel of this test's own.
pub(super) fn answering(screen: &mut Screen, script: Script) -> OtherSide {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let channel = format!("compare-suites-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    registry(screen, |list| {
        for other in list.iter_mut().filter(|other| other["root"] == FIX) {
            other["channel"] = json!(channel);
        }
    });
    OtherSide::open(&channel, script)
}

pub(super) fn test(name: &str, outcome: Outcome, ms: f64) -> TestResult {
    let failed = outcome == Outcome::Failed;
    TestResult {
        name: format!("Orders.Tests.{name}"),
        outcome,
        ms,
        message: if failed { "Expected: 15\nActual:   12.5".into() } else { String::new() },
        stack: if failed { "at Orders.Tests.CartTests.Totals() in CartTests.cs:line 42".into() } else { String::new() },
    }
}

fn here() -> Vec<TestResult> {
    use Outcome::{Failed, Passed, Skipped};
    vec![
        test("CartTests.Totals", Passed, 12.0),
        test("CartTests.Discount", Failed, 9.0),
        test("CartTests.RoundsUp", Passed, 4.0),
        test("CartTests.Imports", Passed, 900.0),
        test("CartTests.Old", Failed, 3.0),
        test("CartTests.Later", Skipped, 0.0),
    ]
}

fn there() -> Vec<TestResult> {
    use Outcome::{Failed, Passed, Skipped};
    vec![
        test("CartTests.Totals", Failed, 14.0),
        test("CartTests.Discount", Passed, 8.0),
        test("CartTests.GiftWrap", Failed, 5.0),
        test("CartTests.Imports", Passed, 300.0),
        test("CartTests.Old", Failed, 3.0),
        test("CartTests.Later", Skipped, 0.0),
    ]
}

/// The suite's run here is over, with these results.
fn ran_here(screen: &mut Screen, tests: Vec<TestResult>, status: Status) {
    let suite = screen.controller.suites.as_mut().unwrap().iter_mut().find(|suite| suite.key == KEY).unwrap();
    (suite.tests, suite.status, suite.finished) = (tests, status, Some(Instant::now()));
    suite.note = if status == Status::Error { "build failed".into() } else { String::new() };
}

/// The run there is over, with these results in its folder.
fn ran_there(screen: &Screen, other: &OtherSide, tests: Vec<TestResult>) {
    let dir = screen.controller.tests_dir_in(Path::new(FIX));
    std::fs::create_dir_all(&dir).unwrap();
    let suite = screen.controller.suite(KEY).unwrap();
    let mut theirs = Suite::new(KEY, suite.name.clone(), suite.runner.clone());
    theirs.set_tests(tests);
    theirs.save_merged(&dir).unwrap();
    other.ends("failed", "failed");
}

fn until(screen: &mut Screen, done: impl Fn(&Screen) -> bool) {
    let started = Instant::now();
    while !done(screen) {
        assert!(started.elapsed() < Duration::from_secs(60), "it never came: {}", screen.last_log());
        std::thread::sleep(Duration::from_millis(20));
        poll(&mut screen.ui, &mut screen.controller);
    }
}

fn over(screen: &Screen) -> Option<&Over> {
    screen.ui.suites_compared.run.as_ref()?.over.as_ref()
}

fn view(screen: &Screen) -> &View {
    match &screen.ui.overlay {
        Some(Overlay::CompareSuites(view)) => view,
        _ => panic!("the comparison isn't open"),
    }
}

/// Orders.Tests compared, both runs over.
pub(super) fn compared(label: &str) -> (Screen, OtherSide) {
    let mut screen = opened(label);
    let other = answering(&mut screen, Script::default());
    screen.press("C");
    ran_here(&mut screen, here(), Status::Failed);
    until(&mut screen, |_| other.ops().contains(&"status".to_string()));
    ran_there(&screen, &other, there());
    until(&mut screen, |screen| over(screen).is_some());
    (screen, other)
}

#[tokio::test]
async fn a_suite_runs_in_both_worktrees_and_the_tests_that_differ_are_listed() {
    let mut screen = opened("suites-compare");
    let other = answering(&mut screen, Script { busy: 1, ..Script::default() });
    screen.press("C");
    assert!(matches!(view(&screen).stage, Stage::Watching), "one other worktree: nothing to ask");
    assert!(screen.controller.tests_active(), "a run like any other");
    until(&mut screen, |_| other.script().run.is_some());
    until(&mut screen, |screen| screen.ui.suites_compared.run.as_ref().unwrap().doing(&screen.controller)[1].is_some());
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("sample-fix") && frame.contains("Esc stops both"), "{frame}");
    ran_here(&mut screen, here(), Status::Failed);
    poll(&mut screen.ui, &mut screen.controller);
    assert!(screen.render(WIDE.0, WIDE.1).contains("done"), "this one is, the other isn't");
    ran_there(&screen, &other, there());
    until(&mut screen, |screen| over(screen).is_some());
    assert!(
        screen.last_log().contains("2 fail in one · 2 only in one · 1 much slower in one"),
        "{}",
        screen.last_log()
    );
    let frame = screen.render(WIDE.0, WIDE.1);
    insta::assert_snapshot!("compare_suites", frame);
    insta::assert_snapshot!("compare_suites_small", screen.render(SMALL.0, SMALL.1));
    assert_eq!(other.first("run_tests")["args"], json!({ "suite": KEY }));
    screen.press("Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { .. })), "back to the tests");
}

#[tokio::test]
async fn enter_shows_both_results_of_a_test_side_by_side() {
    let (mut screen, _other) = compared("suites-both");
    screen.render(WIDE.0, WIDE.1);
    screen.press("j Enter");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("Orders.Tests.CartTests.Totals") && frame.contains("Expected: 15"), "{frame}");
    insta::assert_snapshot!("compare_suites_both", frame);
    insta::assert_snapshot!("compare_suites_both_small", screen.render(SMALL.0, SMALL.1));
    screen.press("n");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("CartTests.GiftWrap") && frame.contains("not there"), "{frame}");
    screen.press("y");
    assert!(screen.last_log().contains("the test's two results"), "{}", screen.last_log());
    screen.press("Esc");
    assert!(view(&screen).detail.is_none());
    screen.press("y");
    assert!(screen.last_log().contains("the comparison"), "{}", screen.last_log());
    screen.click(Target::Item(4));
    assert_eq!(view(&screen).index, 4);
}

#[tokio::test]
async fn nothing_that_differs_is_said_in_green() {
    let mut screen = opened("suites-same");
    let other = answering(&mut screen, Script::default());
    screen.press("C");
    ran_here(&mut screen, here(), Status::Failed);
    until(&mut screen, |_| other.ops().contains(&"status".to_string()));
    ran_there(&screen, &other, here());
    until(&mut screen, |screen| over(screen).is_some());
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("nothing differs") && frame.contains("The same tests pass and fail in both"), "{frame}");
    assert!(frame.contains("not listed: 2 fail in both"), "{frame}");
    screen.press("Enter j G");
    assert!(view(&screen).detail.is_none(), "nothing to open");
}

#[tokio::test]
async fn with_one_database_for_both_the_runs_take_turns_and_it_says_so() {
    let mut screen = opened_with("suites-shared", &[FIX], true);
    let other = answering(&mut screen, Script::default());
    screen.press("C");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("Both use Shop, so they run one after the other."), "{frame}");
    assert!(frame.contains("waits for main"), "{frame}");
    let frame = screen.render(SMALL.0, SMALL.1);
    assert!(frame.contains("waits for main") && frame.contains("Both use Shop"), "on a small screen too: {frame}");
    std::thread::sleep(Duration::from_millis(50));
    poll(&mut screen.ui, &mut screen.controller);
    assert!(other.ops().is_empty(), "not asked before the run here is over");
    ran_here(&mut screen, here(), Status::Failed);
    until(&mut screen, |_| other.ops().contains(&"status".to_string()));
    ran_there(&screen, &other, there());
    until(&mut screen, |screen| over(screen).is_some());
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("Both use Shop: sample-fix ran on what main left there."), "{frame}");
    let frame = screen.render(SMALL.0, SMALL.1);
    assert!(frame.contains("Both use Shop") && frame.contains("CartTests.Discount"), "{frame}");
}

#[tokio::test]
async fn without_another_lazyrunner_it_says_how_to_open_one_and_with_several_it_asks_which() {
    let mut alone = opened_with("suites-alone", &[], false);
    alone.press("C");
    assert!(alone.last_log().contains("open one there first (Alt+w lists them)"), "{}", alone.last_log());
    assert!(matches!(alone.ui.overlay, Some(Overlay::Tests { .. })) && !alone.controller.tests_active());

    let mut screen = opened_with("suites-which", &[FIX, "/work/sample-other"], false);
    screen.press("k C");
    assert!(screen.last_log().contains("choose one"), "an app isn't a suite: {}", screen.last_log());
    screen.press("j C");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("Compare with which worktree?") && frame.contains("sample-other"), "{frame}");
    assert!(!screen.controller.tests_active(), "not before it's known");
    screen.press("Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { .. })));
    screen.press("C 2");
    assert_eq!(screen.ui.compared_with, Some(PathBuf::from("/work/sample-other")));
    assert_eq!(screen.ui.suites_compared.run.as_ref().unwrap().there.name, "sample-other");
}

#[tokio::test]
async fn esc_stops_both_and_h_leaves_it_going() {
    let mut screen = opened("suites-stop");
    let other = answering(&mut screen, Script::default());
    screen.press("C");
    until(&mut screen, |_| other.ops().contains(&"status".to_string()));
    screen.press("h");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { .. })));
    assert!(screen.ui.suites_compared.running().is_some() && screen.controller.tests_active(), "it goes on");
    screen.press("C");
    screen.press("Esc");
    assert!(!screen.controller.tests_active() && matches!(over(&screen).unwrap().ending, Ending::Stopped));
    until(&mut screen, |_| other.ops().last().is_some_and(|op| op == "stop_tests"));
    assert!(screen.render(WIDE.0, WIDE.1).contains("It was stopped"));
}

#[tokio::test]
async fn quitting_stops_the_run_in_the_other_worktree() {
    let mut screen = opened("suites-quit");
    let other = answering(&mut screen, Script::default());
    screen.press("C");
    until(&mut screen, |_| other.ops().contains(&"status".to_string()));
    drop(screen);
    assert_eq!(other.ops().last().map(String::as_str), Some("stop_tests"));
}

#[tokio::test]
async fn a_run_that_fails_here_or_a_lazyrunner_that_closes_ends_it_and_says_why() {
    let mut screen = opened("suites-error");
    let other = answering(&mut screen, Script::default());
    screen.press("C");
    until(&mut screen, |_| other.ops().contains(&"status".to_string()));
    ran_here(&mut screen, Vec::new(), Status::Error);
    poll(&mut screen.ui, &mut screen.controller);
    let Ending::Failed(why) = &over(&screen).unwrap().ending else { panic!("it goes on") };
    assert_eq!(why, "main: the suite didn't run: build failed");
    until(&mut screen, |_| other.ops().last().is_some_and(|op| op == "stop_tests"));

    let mut screen = opened("suites-closed");
    let mut other = answering(&mut screen, Script::default());
    screen.press("C");
    until(&mut screen, |_| other.ops().contains(&"status".to_string()));
    other.close();
    until(&mut screen, |screen| over(screen).is_some());
    let frame = screen.render(SMALL.0, SMALL.1);
    assert!(frame.contains("the lazyrunner in sample-fix closed"), "{frame}");
    assert!(!screen.controller.tests_active(), "the run here is stopped with it");
    poll(&mut screen.ui, &mut screen.controller);
    assert!(screen.last_log().contains("couldn't be compared"), "said once: {}", screen.last_log());
}

#[tokio::test]
async fn tests_that_run_already_go_first_and_a_stop_leaves_them_alone() {
    let mut screen = opened("suites-queued");
    let other = answering(&mut screen, Script { busy: usize::MAX, ..Script::default() });
    let billing = screen.controller.suites.as_mut().unwrap().iter_mut().find(|suite| suite.key != KEY).unwrap();
    billing.status = Status::Running;
    screen.press("C");
    until(&mut screen, |_| other.ops().contains(&"run_tests".to_string()));
    until(&mut screen, |screen| {
        let doing = screen.ui.suites_compared.run.as_ref().unwrap().doing(&screen.controller);
        format!("{doing:?}").contains("waits for the tests that run there")
    });
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("waits for the tests that run here"), "{frame}");
    screen.press("Esc");
    assert!(screen.controller.tests_active(), "somebody's own run goes on");
    std::thread::sleep(Duration::from_millis(50));
    assert!(!other.ops().contains(&"stop_tests".to_string()));
}

/// Whether a listed test's mark is between ✓ and ✗.
fn turning(frame: &str) -> bool {
    let listed = frame.lines().filter(|line| line.contains("Orders.Tests.CartTests."));
    listed.into_iter().any(|line| line.contains(['◐', '◓', '◑', '◒']))
}

#[tokio::test]
async fn a_failing_tests_mark_turns_and_with_reduced_motion_its_all_there_at_once() {
    let (mut screen, _other) = compared("suites-motion");
    screen.ui.motion.enabled = true;
    let started = screen.ui.now;
    let first = screen.render(WIDE.0, WIDE.1);
    assert!(super::super::compare_suites_paint::animating(&screen.ui), "it moves");
    assert!(turning(&first), "{first}");
    screen.ui.now = started + Duration::from_millis(60);
    assert_ne!(first, screen.render(WIDE.0, WIDE.1), "each frame is another");
    screen.ui.now = started + Duration::from_secs(1);
    let last = screen.render(WIDE.0, WIDE.1);
    assert!(!turning(&last) && !super::super::compare_suites_paint::animating(&screen.ui), "{last}");

    let (mut still, _other) = compared("suites-still");
    still.ui.motion.enabled = true;
    still.controller.config["reducedMotion"] = json!(true);
    assert!(!turning(&still.render(WIDE.0, WIDE.1)) && !super::super::compare_suites_paint::animating(&still.ui));
}

#[tokio::test]
async fn an_agent_compares_a_suite_and_asks_until_its_over() {
    let mut screen = opened("suites-agent");
    let other = answering(&mut screen, Script::default());
    screen.press("T");
    let args = json!({ "suite": "Orders.Tests", "with": "sample-fix" });
    let answer = agent(&mut screen, COMPARE, args.clone(), None);
    assert_eq!(answer["result"]["doing"], "compares Orders.Tests with sample-fix", "{answer}");
    let id = answer["result"]["id"].clone();
    assert_eq!(agent(&mut screen, COMPARE, args.clone(), None)["result"]["id"], id, "the one under way");
    let none = agent(&mut screen, COMPARE, json!({ "suite": "Orders.Tests", "with": "sample-old" }), None);
    assert_eq!(none["code"], "not_found", "{none}");
    let second = agent(&mut screen, COMPARE, json!({ "suite": "Billing.Tests" }), None);
    assert_eq!(second["code"], "busy", "{second}");
    until(&mut screen, |_| other.ops().contains(&"status".to_string()));
    let doing = agent(&mut screen, RESULT, json!({ "id": id }), None);
    assert_eq!(doing["result"]["running"], true, "{doing}");
    ran_here(&mut screen, here(), Status::Failed);
    ran_there(&screen, &other, there());
    until(&mut screen, |screen| over(screen).is_some());
    assert_eq!(agent(&mut screen, COMPARE, args.clone(), None)["result"]["id"], id, "over, but not read yet");
    screen.ui.now += Duration::from_secs(5);
    let answer = agent(&mut screen, RESULT, json!({ "id": id }), None)["result"].clone();
    assert!(answer["finished_s_ago"].as_u64().unwrap() >= 5, "{answer}");
    assert_eq!(answer["same"], false, "{answer}");
    assert_eq!(answer["flipped"][0]["test"], "Orders.Tests.CartTests.Discount");
    assert_eq!(answer["flipped"][0]["fails_in"], "main");
    assert_eq!(answer["flipped"][1]["message"], "Expected: 15\nActual:   12.5");
    assert_eq!(answer["only_in_one"][0]["in"], "sample-fix");
    assert_eq!((&answer["slower"][0]["here_ms"], &answer["fail_in_both"]), (&json!(900.0), &json!(1)), "{answer}");
    screen.ui.suites_compared.run.as_mut().unwrap().over.as_mut().unwrap().read = false;
    screen.ui.now += Duration::from_secs(120);
    let again = agent(&mut screen, COMPARE, args, None);
    assert_ne!(again["result"]["id"], id, "an old one says nothing of the code now: this is a new one");
    let gone = agent(&mut screen, RESULT, json!({ "id": id }), None);
    assert_eq!(gone["code"], "not_found");
}

#[tokio::test]
async fn one_that_lost_its_suite_or_its_checkout_ends() {
    let mut screen = opened("suites-switched");
    let _other = answering(&mut screen, Script::default());
    screen.controller.read_instances(Duration::ZERO);
    let there = screen.controller.suite_worktrees().unwrap().remove(0);
    begin(&mut screen.ui, &mut screen.controller, KEY, there, None);
    screen.controller.root = PathBuf::from("/work/sample-next");
    poll(&mut screen.ui, &mut screen.controller);
    let Ending::Failed(why) = &over(&screen).unwrap().ending else { panic!("it goes on") };
    assert_eq!(why, "lazyrunner switched away from main");
}
