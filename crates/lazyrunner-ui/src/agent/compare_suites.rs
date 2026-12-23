//! `compare` with a `suite` (#118): a test suite run in this worktree and in another one, and where they differ. It's
//! the comparison `C` starts in the tests view, so the user sees it there and there's one at a time: an agent asks for
//! it, then for how it went (`compare_result`) until it's over. Asked for again meanwhile - or once it's over, before
//! its answer was read - the same one answers.

use std::time::Duration;

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::compare_all::Side;
use lazyrunner_core::run::compare_suites::{Counts, Flipped, Only, SuiteComparison, Timed};
use lazyrunner_core::run::suite_there::Doing;
use lazyrunner_core::run::suites::TestResult;
use lazyrunner_core::run::worktrees::same_path;
use serde_json::{Value, json};

use super::compare::one_of;
use super::{Answer, find_suite, find_suites};
use crate::screen::Ui;
use crate::screen::compare_suites::{Ending, Over, Run, begin};

/// The tests listed at most of each kind, and the lines of a failure's message and stack.
const LISTED: usize = 40;
const MESSAGE_LINES: usize = 6;
const STACK_LINES: usize = 6;
/// A comparison over for longer than this is made again: the code may have changed since.
const FRESH: Duration = Duration::from_secs(120);

/// Starts it, or answers with the one there is.
pub fn start(ui: &mut Ui, controller: &mut Controller, args: &Value, client: &str) -> Answer {
    find_suites(controller);
    let Some(suites) = &controller.suites else {
        return Err(("busy", "lazyrunner is finding the test suites - try again in a moment".into()));
    };
    let (key, name) = find_suite(suites, args["suite"].as_str().unwrap_or_default())
        .map(|suite| (suite.key.clone(), suite.name.clone()))?;
    controller.read_instances(Duration::ZERO);
    let others = controller.suite_worktrees().map_err(|why| ("refused", why))?;
    let there = one_of(others, args["with"].as_str(), |other| (other.name.clone(), other.root.clone()))?;
    let (root, now) = (controller.root.clone(), ui.now);
    let same = |run: &Run| run.key == key && run.root == root && same_path(&run.there.root, &there.root);
    let fresh = |over: &Over| !over.read && now.saturating_duration_since(over.at) < FRESH;
    let unread = |run: &Run| run.over.as_ref().is_none_or(|over| fresh(over) && run.by.as_deref() == Some(client));
    let id = match &ui.suites_compared.run {
        Some(run) if same(run) && unread(run) => run.id,
        Some(run) if run.over.is_none() => {
            let why = format!("{} is being compared with {}: try again once it's over", run.suite, run.there.name);
            return Err(("busy", why));
        }
        _ => {
            let doing = format!("compare {name} with {}", there.name);
            controller.add_log(format!("▸ {client}: {doing}"), Hue::Magenta);
            begin(ui, controller, &key, there.clone(), Some(client.to_string()))
        }
    };
    Ok(json!({ "id": id, "doing": format!("compares {name} with {}", there.name) }))
}

/// How comparison `id` went; `running` with what each run is doing until it's over.
pub fn result(ui: &mut Ui, controller: &Controller, args: &Value, client: &str) -> Answer {
    let now = ui.now;
    let run = ui.suites_compared.run.as_mut().filter(|run| Some(run.id) == args["id"].as_u64());
    let Some(run) = run else { return Err(("not_found", "that comparison was replaced by another one".into())) };
    let asked = run.by.as_deref() == Some(client);
    if let Some(over) = &mut run.over {
        over.read |= asked;
    }
    let Some(over) = &run.over else {
        let (here, there) = (&run.here, &run.there.name);
        let [mine, theirs] = run.doing(controller).map(|doing| doing.map_or("done".to_string(), said));
        return Ok(json!({ "running": true, "doing": format!("{here}: {mine} · {there}: {theirs}") }));
    };
    match &over.ending {
        Ending::Stopped => Err(("stopped", "the user stopped the comparison".into())),
        Ending::Failed(why) => Err(("failed", why.clone())),
        Ending::Compared(found) => {
            let mut answer = answer(run, found);
            answer["finished_s_ago"] = json!(now.saturating_duration_since(over.at).as_secs());
            Ok(answer)
        }
    }
}

fn said(doing: Doing) -> String {
    match doing {
        Doing::Asking => "asking".into(),
        Doing::Waiting(what) => what,
        Doing::Testing(Some((done, total))) => format!("{done}/{total} tests"),
        Doing::Testing(None) => "testing".into(),
    }
}

fn answer(run: &Run, found: &SuiteComparison) -> Value {
    let side = |side: Side, counts: Counts| {
        json!({ "worktree": run.name(side), "passed": counts.passed, "failed": counts.failed,
            "skipped": counts.skipped })
    };
    let mut answer = json!({
        "suite": run.key,
        "same": found.same(),
        "here": side(Side::Here, found.here),
        "there": side(Side::There, found.there),
        "flipped": found.flipped.iter().take(LISTED).map(|test| flipped(run, test)).collect::<Vec<_>>(),
        "only_in_one": found.only.iter().take(LISTED).map(|only| one(run, only)).collect::<Vec<_>>(),
        "slower": found.timed.iter().take(LISTED).map(|test| timed(run, test)).collect::<Vec<_>>(),
        "fail_in_both": found.fail_in_both,
    });
    let most = [found.flipped.len(), found.only.len(), found.timed.len()].into_iter().max().unwrap_or_default();
    if most > LISTED {
        answer["note"] = json!(format!(
            "only the first {LISTED} of each: {} flipped, {} only in one, {} slower",
            found.flipped.len(),
            found.only.len(),
            found.timed.len()
        ));
    }
    if let Some(database) = &run.there.shared_database {
        answer["shared_database"] = json!(database);
    }
    answer
}

fn flipped(run: &Run, test: &Flipped) -> Value {
    let failed = if test.fails == Side::Here { &test.here } else { &test.there };
    let mut said = json!({ "test": test.name, "fails_in": run.name(test.fails) });
    add_failure(&mut said, failed);
    said
}

fn one(run: &Run, only: &Only) -> Value {
    let mut said = json!({ "test": only.test.name, "in": run.name(only.side), "outcome": only.test.outcome });
    add_failure(&mut said, &only.test);
    said
}

fn timed(run: &Run, test: &Timed) -> Value {
    json!({ "test": test.name, "slower_in": run.name(test.slower), "here_ms": test.here_ms.round(),
        "there_ms": test.there_ms.round() })
}

/// A failure's message and stack, their first lines.
fn add_failure(said: &mut Value, test: &TestResult) {
    for (field, text, most) in [("message", &test.message, MESSAGE_LINES), ("stack", &test.stack, STACK_LINES)] {
        if !text.is_empty() {
            said[field] = json!(text.lines().take(most).collect::<Vec<_>>().join("\n"));
        }
    }
}
