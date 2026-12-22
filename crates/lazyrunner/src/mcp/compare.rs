//! compare (#118): a request from get_requests answered by this worktree's app and by another worktree's. lazyrunner
//! says where both go (and asks first when it changes data); they're sent from here, with the headers and body the
//! agent gives, and the answer is where the two differ - each value short, the ones that differ every time only counted.

use lazyrunner_core::run::compare::{Asked, Change, Comparison, Difference, Failure, compare};
use lazyrunner_core::run::compare_path::Pattern;
use lazyrunner_core::run::requests::REPLAYABLE;
use serde_json::{Value, json};

use super::replay::{Along, along, headers, ms, told};
use super::{Channel, Server};

/// The differences an answer lists, and the characters of each value.
const LISTED: usize = 40;
const VALUE_CHARS: usize = 200;

fn short(value: Option<&String>) -> Value {
    let Some(value) = value else { return Value::Null };
    match value.char_indices().nth(VALUE_CHARS) {
        Some((at, _)) => json!(format!("{}…", &value[..at])),
        None => json!(value),
    }
}

fn listed(difference: &Difference) -> Value {
    let change = match difference.change {
        Change::Added => "added",
        Change::Removed => "removed",
        Change::Changed => "changed",
    };
    json!({
        "at": difference.at,
        "change": change,
        "here": short(difference.here.as_ref()),
        "there": short(difference.there.as_ref()),
    })
}

/// What the answer notes: that being the same says little, or what wasn't sent or compared.
fn notes(comparison: &Comparison, along: &Along, recorded_body: &str) -> Vec<String> {
    let mut notes = Vec::new();
    if comparison.both_refused() {
        notes.push("both refused who's asking: pass headers with an Authorization the user gives you".to_string());
    } else if along.headers.is_empty() {
        notes.push("headers aren't recorded, so none were sent".to_string());
    }
    if along.body.is_none() && recorded_body.parse::<u64>().is_ok_and(|bytes| bytes > 0) {
        notes.push(format!("its {recorded_body}-byte body isn't recorded, so none was sent: pass body"));
    }
    if comparison.cut() {
        notes.push("a body was too long to compare: only its start is known to be the same or not".to_string());
    }
    notes
}

fn answer(plan: &Value, comparison: &Comparison, notes: &[String]) -> Value {
    let counted: Vec<&Difference> = comparison.differences.iter().filter(|each| !each.ignored).collect();
    let side = |name: &str, reply: &lazyrunner_core::run::compare::Reply| json!({ "worktree": plan[name]["worktree"], "status": reply.status, "ms": ms(reply.ms) });
    let mut answer = json!({
        "same": comparison.same(),
        "here": side("here", &comparison.here),
        "there": side("there", &comparison.there),
        "count": comparison.counted,
        "differences": counted.iter().take(LISTED).map(|each| listed(each)).collect::<Vec<_>>(),
        "more": comparison.counted > LISTED,
        "ignored": comparison.ignored,
    });
    if !plan["shared_database"].is_null() {
        answer["shared_database"] = plan["shared_database"].clone();
    }
    if !notes.is_empty() {
        answer["note"] = json!(notes.join("; "));
    }
    answer
}

/// Why there's no comparison. Once this worktree's app answered, sending it again would do it twice there.
fn failed(failure: &Failure, plan: &Value) -> String {
    let (method, here) = (&plan["method"], &plan["here"]["worktree"]);
    let (method, here) = (method.as_str().unwrap_or_default(), here.as_str().unwrap_or_default());
    let writes = !REPLAYABLE.contains(&method);
    let (said, at) = match failure.here {
        Some(status) => (format!("sent_here_only: {here} answered {status}, then {}", failure.why), "either"),
        None => (format!("no_answer: {} - nothing was sent to the other worktree", failure.why), here),
    };
    let again = format!("; {at} may have done what the {method} asks: compare again only if doing it twice is fine");
    if writes { said + &again } else { said }
}

impl<C: Channel> Server<C> {
    /// compare: asks lazyrunner where both go, sends them one after the other, and answers with what differs.
    pub(super) async fn compare(&self, args: Value) -> Result<Value, String> {
        let along = along(&args)?;
        let mut asked = told(&args, &along);
        asked["with"] = args["with"].clone();
        let plan = self.agent("compare", asked).await?;
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        let request = Asked {
            method: text(&plan["method"]),
            headers: headers(&along, plan["content_type"].as_str().unwrap_or_default()),
            body: along.body.clone(),
        };
        let urls = (text(&plan["here"]["url"]), text(&plan["there"]["url"]));
        let ignore = plan["ignore"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let ignore: Vec<Pattern> = ignore.filter_map(|path| Pattern::parse(path).ok()).collect();
        let comparison = tokio::task::spawn_blocking(move || compare(&request, (&urls.0, &urls.1), &ignore))
            .await
            .map_err(|error| format!("not_sent: {error}"))?
            .map_err(|failure| failed(&failure, &plan))?;
        let notes = notes(&comparison, &along, plan["recorded_body"].as_str().unwrap_or_default());
        Ok(answer(&plan, &comparison, &notes))
    }
}
