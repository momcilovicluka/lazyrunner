//! Whose runs (#36, 1.158.0): with several agents in one worktree, each one's results and waits are its own.
//! `get_test_results` answers the caller's latest test run (`"run": "mine"`, what `lazyrunner mcp` sends unless told
//! otherwise) - the latest anyone made when it made none, saying so - or the latest (`"latest"`), or one by its id;
//! `"who"` picks another's (`"you"`: the user's). The status says, under `mine`, how the caller's own build and test
//! run are doing, so `wait` waits for those.

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::controller::{RunRecord, TestRunResults};
use lazyrunner_core::run::gate::{Op, YOU};
use lazyrunner_core::run::suites::Outcome;
use serde_json::{Value, json};

use super::{Answer, CLIENT_CHARS, FAILURE_LINES, FAILURES_SHOWN, clean, find_suite};

const MINE: &str = "mine";
const LATEST: &str = "latest";
const NONE_OF_YOURS: &str = "you started no test run here - these are the latest results, whoever ran them";

/// Whose runs are asked for: the caller's, anyone's, or someone's (none: the user's).
enum Whose {
    Anyone,
    One(Option<String>),
}

impl Whose {
    fn takes(&self, by: Option<&str>) -> bool {
        match self {
            Self::Anyone => true,
            Self::One(None) => by.is_none(),
            Self::One(Some(who)) => by.is_some_and(|by| same_agent(by, who)),
        }
    }
}

/// Whether `identity` is the agent `who` names: all of it, or a part (`reviewer`, `codex`).
fn same_agent(identity: &str, who: &str) -> bool {
    let (identity, who) = (identity.to_lowercase(), who.to_lowercase());
    identity == who || identity.split(" · ").any(|part| part == who) || identity.contains(&who)
}

/// Who a run was for, as answers say it.
pub fn said(by: Option<&str>) -> &str {
    by.unwrap_or(YOU)
}

/// The run asked for, as `get_test_results` names it: `"mine"` (the default), `"latest"` or an id; `"who"` picks whose.
pub fn results(controller: &mut Controller, args: &Value, identity: &str) -> Answer {
    let suite = match args["suite"].as_str() {
        Some(wanted) => {
            let Some(suites) = &controller.suites else { return super::tests(controller, args) };
            Some(find_suite(suites, wanted)?.key.clone())
        }
        None => None,
    };
    let who = match args["who"].as_str() {
        None => None,
        Some(who) if who.eq_ignore_ascii_case(YOU) => Some(Whose::One(None)),
        Some(who) => Some(Whose::One(Some(clean(who, CLIENT_CHARS)))),
    };
    let wanted = match &args["run"] {
        Value::Number(id) => id.as_u64().map(|id| id.to_string()).unwrap_or_default(),
        Value::String(run) => run.to_lowercase(),
        _ => MINE.into(),
    };
    let has = |run: &&TestRunResults| suite.as_deref().is_none_or(|key| run.suite(key).is_some());
    let newest =
        |whose: &Whose| controller.test_runs_kept().rev().filter(has).find(|run| whose.takes(run.by.as_deref()));
    let mut note = None;
    let picked = match wanted.as_str() {
        LATEST => newest(who.as_ref().unwrap_or(&Whose::Anyone)),
        MINE => {
            let whose = who.unwrap_or_else(|| Whose::One(Some(identity.to_string())));
            if let Some(under_way) = under_way(controller, &whose) {
                return live(controller, args, suite.as_deref(), Some(under_way), None);
            }
            match newest(&whose) {
                Some(run) => Some(run),
                None => {
                    note = Some(NONE_OF_YOURS);
                    newest(&Whose::Anyone)
                }
            }
        }
        id => {
            let Ok(id) = id.parse::<u64>() else {
                return Err((
                    "bad_args",
                    "\"run\" is \"mine\", \"latest\" or a run's id (run_tests answers it)".into(),
                ));
            };
            let running = controller.run_record(id).filter(|run| run.op == Op::Tests && !run.state.is_over());
            if let Some(under_way) = running.cloned() {
                return live(controller, args, suite.as_deref(), Some(under_way), None);
            }
            let found = controller.test_runs_kept().find(|run| run.id == id);
            Some(found.ok_or_else(|| ("not_found", format!("no test run {id}: lazyrunner keeps the last 20")))?)
        }
    };
    let Some(run) = picked.cloned() else { return live(controller, args, suite.as_deref(), None, note) };
    let newest_overall = controller.test_runs_kept().rev().find(has).map(|run| run.id);
    if newest_overall == Some(run.id) && !controller.tests_active() {
        let record = RunRecord { id: run.id, op: Op::Tests, by: run.by.clone(), state: run_state(&run) };
        return live(controller, args, suite.as_deref(), Some(record), note);
    }
    Ok(kept(&run, suite.as_deref(), note))
}

/// The caller's (or `whose`) test run under way, or waiting at the run gate.
fn under_way(controller: &Controller, whose: &Whose) -> Option<RunRecord> {
    let run = controller.run_record(controller.test_run_id()?)?;
    whose.takes(run.by.as_deref()).then(|| run.clone())
}

fn run_state(run: &TestRunResults) -> lazyrunner_core::run::controller::RunState {
    use lazyrunner_core::run::controller::RunState;
    if run.suites.iter().any(|suite| suite.failed > 0) { RunState::Failed } else { RunState::Passed }
}

/// The suites' results as they are now (the run asked for is the latest): what `get_test_results` always answered,
/// with the run's id, whose it was and a note.
fn live(
    controller: &mut Controller,
    args: &Value,
    suite: Option<&str>,
    run: Option<RunRecord>,
    note: Option<&str>,
) -> Answer {
    let mut asked = args.clone();
    if let Some(fields) = asked.as_object_mut() {
        fields.remove("run");
        fields.remove("who");
    }
    if let Some(key) = suite {
        asked["suite"] = json!(key);
    }
    let mut answer = super::tests(controller, &asked)?;
    if let Some(run) = run {
        let gated = controller.gate_note(Op::Tests);
        answer["run"] = json!({
            "id": run.id,
            "by": said(run.by.as_deref()),
            "state": run.state.name(),
            "queued": (!gated.is_empty() && controller.test_run_id() == Some(run.id)).then_some(gated),
        });
    }
    if let Some(note) = note {
        answer["note"] = json!(note);
    }
    Ok(answer)
}

/// A run's results as they were when it ended (a later run changed them since).
fn kept(run: &TestRunResults, suite: Option<&str>, note: Option<&str>) -> Value {
    let first = |text: &str| text.lines().take(FAILURE_LINES).collect::<Vec<_>>().join("\n");
    let summary = |suite: &lazyrunner_core::run::controller::SuiteResults| {
        json!({
            "key": suite.key,
            "name": suite.name,
            "status": format!("{:?}", suite.status).to_lowercase(),
            "passed": suite.passed,
            "failed": suite.failed,
            "skipped": suite.skipped,
        })
    };
    let mut answer = match suite.and_then(|key| run.suite(key)) {
        Some(found) => {
            let mut answer = summary(found);
            let failures: Vec<Value> = found
                .failures
                .iter()
                .filter(|test| test.outcome == Outcome::Failed)
                .take(FAILURES_SHOWN)
                .map(|test| {
                    json!({
                        "name": test.name,
                        "ms": test.ms.round(),
                        "message": first(&test.message),
                        "stack": first(&test.stack),
                    })
                })
                .collect();
            answer["failures"] = json!(failures);
            answer
        }
        None => json!({ "suites": run.suites.iter().map(summary).collect::<Vec<_>>() }),
    };
    answer["run"] = json!({
        "id": run.id,
        "by": said(run.by.as_deref()),
        "ended": run.at,
        "seconds": run.seconds.round(),
        "state": run_state(run).name(),
        "kept": "as it ended: a later run changed the suites since",
    });
    if let Some(note) = note {
        answer["note"] = json!(note);
    }
    answer
}

/// How the caller's own build, test run and lint run are doing, for the status: each one's id, state and what it waits behind.
pub fn mine(controller: &Controller, identity: &str) -> Value {
    let one = |op: Op| {
        controller.latest_run(op, Some(identity)).map(|run| {
            let waiting = controller.gate_ask(op).is_some_and(|ask| ask.run == run.id && !ask.held);
            json!({
                "run": run.id,
                "state": run.state.name(),
                "over": run.state.is_over(),
                "queued": waiting.then(|| controller.gate_note(op)),
            })
        })
    };
    json!({ "build": one(Op::Build), "tests": one(Op::Tests), "lint": one(Op::Lint) })
}

/// What an action's answer adds when its build, test or lint run waits at the run gate, and the test or lint run's id.
pub fn gated(controller: &Controller, op: &str, answer: &mut Value) {
    let gate_op = match op {
        "build" | "start" | "restart" => Op::Build,
        "run_tests" => Op::Tests,
        "run_lint" => Op::Lint,
        _ => return,
    };
    let note = controller.gate_note(gate_op);
    if !note.is_empty() {
        answer["queued"] = json!(note);
    }
    match gate_op {
        Op::Tests => answer["run"] = json!(controller.test_run_id()),
        Op::Lint => answer["run"] = json!(controller.lint_run_id()),
        Op::Build => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_is_named_by_all_of_its_identity_or_a_part() {
        assert!(same_agent("claude-code · shop · reviewer", "reviewer"));
        assert!(same_agent("claude-code · shop · reviewer", "Claude-Code · shop · reviewer"));
        assert!(same_agent("codex · shop", "codex"));
        assert!(!same_agent("codex · shop", "claude-code"));
        assert!(Whose::One(None).takes(None) && !Whose::One(None).takes(Some("codex · shop")));
    }
}
