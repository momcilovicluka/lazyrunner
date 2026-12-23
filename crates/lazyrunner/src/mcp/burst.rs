//! burst (#121): a request from get_requests sent many times over to its app on this machine, and to another
//! worktree's when it's asked for. lazyrunner says where it goes (and asks first when it changes data); it's sent from
//! here, with the headers and body the agent gives, while lazyrunner says how busy the app is - and the answer is how
//! long the answers took, and how that compares with the endpoint's earlier bursts, which lazyrunner keeps.

use std::sync::Arc;
use std::time::Duration;

use lazyrunner_core::run::burst::{Burst, Settings, Target};
use lazyrunner_core::run::burst_summary::Summary;
use serde_json::{Value, json};

use super::replay::{Along, along, headers, ms, told};
use super::{Channel, Server};

/// How often the app's CPU and memory are asked for: as often as lazyrunner measures them.
const LOAD_EVERY: Duration = Duration::from_secs(2);
const REFUSED: [u16; 2] = [401, 403];

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// A burst's figures as an answer says them.
fn figures(summary: &Summary) -> Value {
    let mut said = json!({
        "answered": summary.done,
        "errors": summary.errors,
        "per_second": ms(summary.rate),
        "seconds": ms(summary.elapsed_ms / 1000.0),
        "statuses": summary.statuses,
        "ended": summary.ending,
    });
    if let Some(latency) = summary.latency {
        said["ms"] = json!({
            "p50": ms(latency.p50), "p95": ms(latency.p95), "p99": ms(latency.p99), "max": ms(latency.max)
        });
    }
    if let Some(load) = summary.load {
        said["cpu"] = json!(ms(load.cpu));
        said["memory_mb"] = json!(load.memory_max.round());
    }
    if let Some(why) = &summary.first_failure {
        said["no_answer"] = json!({ "kinds": summary.failures, "first": why });
    }
    said
}

/// What the answer notes: refused answers, and what wasn't sent.
fn notes(summary: &Summary, along: &Along, recorded_body: &str) -> Vec<String> {
    let refused: usize = REFUSED.iter().filter_map(|status| summary.statuses.get(status)).sum();
    let mut notes = Vec::new();
    if refused > 0 && refused < summary.done {
        notes.push(format!("{refused} answers refused who's asking: the sign-in may have ended meanwhile"));
    } else if refused > 0 {
        notes.push("every answer refused who's asking: pass headers with an Authorization the user gives you".into());
    } else if along.headers.is_empty() {
        notes.push("headers aren't recorded, so none were sent".into());
    }
    if along.body.is_none() && recorded_body.parse::<u64>().is_ok_and(|bytes| bytes > 0) {
        notes.push(format!("its {recorded_body}-byte body isn't recorded, so none was sent: pass body"));
    }
    notes
}

impl<C: Channel> Server<C> {
    /// Sends a burst and waits for its end; lazyrunner hears meanwhile that it goes on, and says how busy `app` is.
    async fn sent(&self, target: Target, settings: Settings, app: &Value) -> Result<Summary, String> {
        let burst = Arc::new(Burst::start(target, settings).map_err(|why| format!("not_sent: {why}"))?);
        loop {
            let waiting = Arc::clone(&burst);
            tokio::task::spawn_blocking(move || waiting.wait(LOAD_EVERY))
                .await
                .map_err(|error| format!("not_sent: {error}"))?;
            if let Some(summary) = burst.summary() {
                return Ok(summary);
            }
            // Without an answer the burst goes on: it only lacks this sample.
            let load = self.agent("burst_load", json!({ "app": app })).await.unwrap_or_default();
            if let (Some(cpu), Some(memory)) = (load["cpu"].as_f64(), load["memory"].as_f64()) {
                burst.sample(cpu as f32, memory as f32);
            }
        }
    }

    /// burst: asks lazyrunner where it goes, sends it, and answers with its figures and how they compare.
    pub(super) async fn burst(&self, args: Value) -> Result<Value, String> {
        let along = along(&args)?;
        let mut asked = told(&args, &along);
        for name in ["requests", "seconds", "at_once", "ramp_up", "with"] {
            asked[name] = args[name].clone();
        }
        let plan = self.agent("burst", asked).await?;
        let settings: Settings =
            serde_json::from_value(plan["settings"].clone()).map_err(|error| format!("not_sent: {error}"))?;
        let target = |url: &Value| Target {
            method: text(&plan["method"]),
            url: text(url),
            headers: headers(&along, plan["content_type"].as_str().unwrap_or_default()),
            body: along.body.clone(),
        };
        let both = async {
            let here = self.sent(target(&plan["url"]), settings, &plan["app"]).await?;
            let there = match &plan["there"] {
                Value::Null => None,
                there => Some(self.sent(target(&there["url"]), settings, &Value::Null).await?),
            };
            Ok::<_, String>((here, there))
        };
        let (here, there) = match both.await {
            Ok(both) => both,
            Err(why) => {
                // Lets the next one start; without it lazyrunner waits a moment longer.
                let _ = self.agent("burst_done", json!({})).await;
                return Err(why);
            }
        };
        let done = json!({
            "app": plan["app"], "method": plan["method"], "path": plan["path"],
            "summary": here, "there": there, "with": plan["there"]["worktree"],
        });
        let mut answer = figures(&here);
        if let Some(there) = &there {
            answer["there"] = figures(there);
        }
        let mut notes = notes(&here, &along, plan["recorded_body"].as_str().unwrap_or_default());
        match self.agent("burst_done", done).await {
            Ok(kept) => answer["compared"] = kept["compared"].clone(),
            Err(why) => notes.push(format!("lazyrunner didn't keep or compare it: {why}")),
        }
        if !notes.is_empty() {
            answer["note"] = json!(notes.join("; "));
        }
        Ok(answer)
    }
}
