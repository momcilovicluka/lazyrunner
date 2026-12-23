//! compare with `endpoints` (#118): every GET endpoint the apps served in this run, answered by this worktree's apps
//! and by another's. lazyrunner says where each goes; they're sent from here, a few at a time, with the headers the
//! agent gives, and the answer lists those that differ, the worst first - the ones that answer the same only counted.

use std::sync::Arc;
use std::time::Duration;

use lazyrunner_core::run::compare_all::{CompareAll, Ending, Rank, Row, Snapshot, State, Target};
use lazyrunner_core::run::compare_path::Pattern;
use serde_json::{Value, json};

use super::replay::{along, ms, told};
use super::{Channel, Server};

/// How long they get altogether: what isn't compared by then is said.
const LONGEST: Duration = Duration::from_secs(90);
/// The endpoints an answer lists, of those that differ and of the others.
const LISTED: usize = 40;

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

fn named(rank: Rank) -> &'static str {
    match rank {
        Rank::Status => "status",
        Rank::Failed => "no_answer",
        Rank::Differs => "differs",
        Rank::Slower => "slower_here",
        Rank::Faster => "slower_there",
        Rank::Unsure => "too_long_to_compare_whole",
        Rank::Refused => "both_refused",
        Rank::Same => "same",
    }
}

/// An endpoint that differs, by its request's id: what `compare` with that `id` shows in full.
fn listed(planned: &Value, row: &Row, rank: Rank) -> Value {
    let mut said =
        json!({ "id": planned["id"], "app": planned["app"], "path": planned["path"], "verdict": named(rank) });
    match &row.state {
        State::Done(answers) => {
            said["here"] = json!({ "status": answers.statuses.0, "ms": ms(answers.ms.0) });
            said["there"] = json!({ "status": answers.statuses.1, "ms": ms(answers.ms.1) });
            if answers.counted > 0 {
                said["differences"] = json!(answers.counted);
                said["first"] = json!(answers.first.as_deref());
            }
        }
        State::Failed(failure) => {
            said["no_answer_from"] = json!(if failure.here.is_some() { "there" } else { "here" });
            said["why"] = json!(failure.why);
        }
        State::Waiting | State::Asking => {}
    }
    said
}

/// What the answer notes: that being refused says little, what wasn't compared in time, and where data may differ.
fn notes(plan: &Value, seen: &Snapshot, no_headers: bool, differing: usize) -> Vec<String> {
    let mut notes = Vec::new();
    let refused = seen.rows.iter().filter(|row| row.rank() == Some(Rank::Refused)).count();
    if refused > 0 {
        let pass = "pass headers with an Authorization the user gives you";
        notes.push(format!("{refused} refused who's asking in both: {pass}"));
    } else if no_headers {
        notes.push("headers aren't recorded, so none were sent".into());
    }
    let left = seen.rows.len() - seen.finished();
    if seen.ending == Some(Ending::Stopped) && left > 0 {
        notes.push(format!("{left} weren't compared: {} s were over", LONGEST.as_secs()));
    }
    if plan["shared_database"].is_null() && differing > 0 {
        notes.push("the worktrees may not use the same database: other data shows as differences too".into());
    }
    notes
}

fn answer(plan: &Value, seen: &Snapshot, no_headers: bool) -> Value {
    let planned = plan["targets"].as_array().map_or(&[][..], Vec::as_slice);
    let differing: Vec<Value> = seen
        .ranked()
        .into_iter()
        .filter_map(|place| {
            let (row, planned) = (&seen.rows[place], planned.get(place)?);
            let rank = row.rank().filter(|rank| *rank != Rank::Same)?;
            Some(listed(planned, row, rank))
        })
        .collect();
    let mut said = json!({
        "here": plan["here"],
        "there": plan["there"],
        "compared": seen.finished(),
        "same": seen.rows.iter().filter(|row| row.rank() == Some(Rank::Same)).count(),
        "endpoints": differing.iter().take(LISTED).collect::<Vec<_>>(),
        "more": differing.len() > LISTED,
    });
    let others = plan["others"].as_array().map_or(&[][..], Vec::as_slice);
    if !others.is_empty() {
        said["not_sent"] = json!({
            "why": "they may change data: compare one by its id",
            "count": others.len(),
            "requests": others.iter().take(LISTED).collect::<Vec<_>>(),
        });
    }
    for name in ["skipped", "left_out"] {
        if plan[name].as_array().is_some_and(|list| !list.is_empty()) {
            said[name] = plan[name].clone();
        }
    }
    if !plan["shared_database"].is_null() {
        said["shared_database"] = plan["shared_database"].clone();
    }
    let notes = notes(plan, seen, no_headers, differing.len());
    if !notes.is_empty() {
        said["note"] = json!(notes.join("; "));
    }
    said
}

impl<C: Channel> Server<C> {
    /// compare with `endpoints`: asks lazyrunner where each goes, sends them, and answers with those that differ.
    pub(super) async fn compare_all(&self, args: Value) -> Result<Value, String> {
        if !args["id"].is_null() || !args["body"].is_null() {
            return Err("bad_args: either \"endpoints\", without a body, or one request's \"id\"".into());
        }
        let along = along(&args)?;
        let mut asked = told(&args, &along);
        (asked["endpoints"], asked["with"]) = (json!(true), args["with"].clone());
        let plan = self.agent("compare", asked).await?;
        let planned = plan["targets"].as_array().into_iter().flatten();
        let targets = planned.map(|planned| {
            let urls = (text(&planned["here"]), text(&planned["there"]));
            Target::get(&text(&planned["app"]), text(&planned["path"]), along.headers.clone(), urls)
        });
        let targets: Vec<Target> = targets.collect();
        let ignore = plan["ignore"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let ignore: Vec<Pattern> = ignore.filter_map(|path| Pattern::parse(path).ok()).collect();
        let all = Arc::new(CompareAll::start(targets, ignore).map_err(|why| format!("not_sent: {why}"))?);
        let waiting = Arc::clone(&all);
        tokio::task::spawn_blocking(move || waiting.wait(LONGEST))
            .await
            .map_err(|error| format!("not_sent: {error}"))?;
        all.stop();
        Ok(answer(&plan, &all.snapshot(), along.headers.is_empty()))
    }
}
