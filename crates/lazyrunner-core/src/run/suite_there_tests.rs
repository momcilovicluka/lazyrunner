//! A suite run in another worktree, against a lazyrunner played on a real control channel.

use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::time::Instant;

use super::*;
use crate::run::suites::{Outcome, Runner};
use crate::testing::TempDir;
use crate::testing::other_side::{OtherSide, Script};

const KEY: &str = "npm:cart";
const LABEL: &str = "compare 1-1";
const SOON: Duration = Duration::from_millis(10);

fn suite() -> Suite {
    Suite::new(KEY, "Cart", Runner::Npm { dir: PathBuf::from("web/cart"), vitest: false })
}

fn channel_name() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!("suite-there-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

fn opened(temp: &TempDir, script: Script) -> (OtherSide, RunThere) {
    let channel = channel_name();
    let other = OtherSide::open(&channel, script);
    let ask = Ask {
        worktree: "sample-fix".into(),
        channel,
        suite: suite(),
        results: temp.join("tests"),
        state_dir: temp.join("state"),
        label: LABEL.into(),
    };
    (other, RunThere::every(ask, SOON))
}

/// The suite's results as its lazyrunner leaves them.
fn leaves(temp: &TempDir, name: &str) -> PathBuf {
    let dir = temp.join("tests");
    std::fs::create_dir_all(&dir).unwrap();
    let test = TestResult {
        name: name.into(),
        outcome: Outcome::Failed,
        ms: 4.0,
        message: "expected 5".into(),
        stack: String::new(),
    };
    let theirs = Suite { tests: vec![test], ..suite() };
    theirs.save_merged(&dir).unwrap();
    theirs.merged_file(&dir)
}

fn until<T>(mut found: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = found() {
            return found;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "it never came");
        std::thread::sleep(SOON);
    }
}

fn why(run: &RunThere) -> String {
    match until(|| run.over()) {
        Err(Failure::Why(why)) => why,
        other => panic!("{other:?}"),
    }
}

fn running(run: &RunThere) {
    until(|| matches!(run.doing(), Doing::Testing(_)).then_some(()));
}

#[test]
fn it_waits_its_turn_follows_its_own_run_and_reads_the_results_it_left() {
    let temp = TempDir::new("suite-there");
    let (other, run) = opened(&temp, Script { busy: usize::MAX, ..Script::default() });
    until(|| matches!(run.doing(), Doing::Waiting(_)).then_some(()));
    other.script().busy = 1;
    running(&run);
    assert!(run.over().is_none());
    leaves(&temp, "Cart adds");
    other.ends("failed", "failed");
    let tests = until(|| run.over()).unwrap();
    assert_eq!(tests[0].message, "expected 5", "whole, from its file");
    let asked = other.first("run_tests");
    assert_eq!((&asked["v"], &asked["args"]), (&json!(1), &json!({ "suite": KEY })));
    assert_eq!((&asked["agent"], &asked["follow"]), (&json!(LABEL), &json!(false)));
    assert_eq!(other.first("status")["poll"], true);
    assert!(other.ops().iter().filter(|op| *op == "run_tests").count() > 2, "asked again while it was busy");
    assert!(!other.ops().contains(&"stop_tests".to_string()));
}

#[test]
fn results_from_an_earlier_run_are_never_taken_for_this_ones() {
    let temp = TempDir::new("suite-there-old");
    let file = leaves(&temp, "Cart old");
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(long_ago).unwrap();
    let (other, run) = opened(&temp, Script::default());
    running(&run);
    other.ends("passed", "passed");
    assert_eq!(why(&run), "sample-fix: the results there are an earlier run's");

    leaves(&temp, "Cart old");
    let (other, run) = opened(&temp, Script::default());
    running(&run);
    let mut script = other.script();
    (script.state, script.status) = ("passed".into(), "passed".into());
    script.last_run = "2026-10-22T09:41:07+02:00".into();
    drop(script);
    assert_eq!(why(&run), "sample-fix: the results there are an earlier run's", "by the lazyrunner's own word too");
}

#[test]
fn a_run_that_left_no_results_says_why() {
    let temp = TempDir::new("suite-there-none");
    leaves(&temp, "Cart old");
    let ended = |state: &str, status: &str, note: &str| {
        let (other, run) = opened(&temp, Script { note: note.into(), ..Script::default() });
        running(&run);
        other.ends(state, status);
        why(&run)
    };
    assert_eq!(ended("failed", "error", "build failed"), "sample-fix: the suite didn't run there: build failed");
    assert_eq!(ended("cancelled", "cancelled", ""), "sample-fix: the run was stopped there");
    assert_eq!(
        ended("passed", "running", ""),
        "sample-fix: it was run again there before its results were read",
        "somebody started it again"
    );
    let refuses = Some(("nothing_to_run".to_string(), "no tests started (why) - list_tests shows them".to_string()));
    let (_other, run) = opened(&temp, Script { refuses, ..Script::default() });
    assert_eq!(why(&run), "sample-fix: no tests started (why)");
}

#[test]
fn the_other_lazyrunner_closing_midway_is_said() {
    let temp = TempDir::new("suite-there-closed");
    let (mut other, run) = opened(&temp, Script::default());
    running(&run);
    other.close();
    let why = why(&run);
    assert!(why.starts_with("the lazyrunner in sample-fix closed, or doesn't answer"), "{why}");

    let (other, run) = opened(&temp, Script::default());
    running(&run);
    other.script().run = Some(1);
    assert!(self::why(&run).contains("was closed or switched to another worktree"), "another one answers there now");
}

#[test]
fn giving_up_or_a_stop_before_its_known_stops_the_run_there() {
    let temp = TempDir::new("suite-there-leave");
    let (other, run) = opened(&temp, Script::default());
    running(&run);
    other.script().mute = vec![("status".into(), MISSES)];
    let why = why(&run);
    assert!(why.contains("closed, or doesn't answer"), "{why}");
    assert_eq!(other.ops().last().map(String::as_str), Some("stop_tests"), "it answered again");

    let (other, run) = opened(&temp, Script { mute: vec![("run_tests".into(), 1)], ..Script::default() });
    let mut script = until(|| Some(other.script()).filter(|script| script.run.is_some()));
    script.mute.push(("run_tests".into(), usize::MAX));
    run.stop();
    drop(script);
    assert_eq!(until(|| run.over()), Err(Failure::Stopped));
    assert_eq!(other.ops().last().map(String::as_str), Some("stop_tests"), "it had started all the same");
}

#[test]
fn a_stop_stops_the_tests_there_only_while_theyre_its_own() {
    let temp = TempDir::new("suite-there-stop");
    let (other, run) = opened(&temp, Script::default());
    running(&run);
    run.stop();
    assert_eq!(until(|| run.over()), Err(Failure::Stopped));
    assert_eq!(other.ops().last().map(String::as_str), Some("stop_tests"));

    let stopped = |script: Script, change: &dyn Fn(&mut Script)| {
        let (other, run) = opened(&temp, script);
        if other.script().busy == 0 {
            running(&run);
        }
        // Held while it's changed and stopped, so the next answer is after both.
        let mut script = other.script();
        change(&mut script);
        run.stop();
        drop(script);
        let said = until(|| run.over());
        assert!(!other.ops().contains(&"stop_tests".to_string()), "somebody else's tests go on");
        said
    };
    let waiting = Script { busy: usize::MAX, ..Script::default() };
    assert_eq!(stopped(waiting, &|_| ()), Err(Failure::Stopped), "it never started: others' tests run there");
    let joined = stopped(Script::default(), &|script| script.joined = true);
    assert_eq!(joined, Err(Failure::Why("sample-fix: the suite goes on there: other suites run with it".into())));
}
