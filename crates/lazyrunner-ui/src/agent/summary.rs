//! `summary`: what a glance needs, in one answer - each app's state in a word, the tests, the builds, the requests of
//! the last minutes, the migrations pending and the branch with its ticket number. For a dashboard that asks every
//! few seconds: it doesn't start following, and nothing in it is slow to work out.

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::app::Status;
use lazyrunner_core::run::calls::p95;
use lazyrunner_core::run::history::Kind;
use lazyrunner_core::run::requests::endpoints;
use serde_json::{Value, json};

/// The stretch of requests summed up.
const RECENT: jiff::SignedDuration = jiff::SignedDuration::from_mins(5);
const SERVER_ERROR: u16 = 500;

/// App `index`'s state in a word: up, starting, building, stopped or crashed.
fn state(controller: &Controller, index: usize) -> &'static str {
    let state = &controller.states[index];
    match &state.status {
        _ if controller.building.as_ref().is_some_and(|job| job.key == controller.apps[index].key) => "building",
        Status::Running if state.is_up() => "up",
        Status::Running => "starting",
        Status::Stopped | Status::Exited(Some(0)) => "stopped",
        Status::Exited(_) | Status::Error(_) => "crashed",
    }
}

fn apps(controller: &Controller) -> Vec<Value> {
    (0..controller.apps.len())
        .map(|index| {
            let (app, run) = (&controller.apps[index], &controller.states[index]);
            json!({
                "key": app.key,
                "name": app.name,
                "state": state(controller, index),
                "port": controller.port(&app.key),
                "errors": run.errors,
            })
        })
        .collect()
}

fn tests(controller: &Controller) -> Value {
    let mut tests = controller.tests_json();
    let last = controller.suites.iter().flatten().filter_map(|suite| suite.last_run.as_ref()).max();
    tests["last_run_at"] = json!(last.map(|at| at.timestamp().to_string()));
    tests.as_object_mut().map(|fields| fields.remove("type"));
    tests
}

/// The build under way, and how the last one went and when.
fn build(controller: &Controller) -> Value {
    let last = controller
        .durations
        .grouped()
        .into_iter()
        .filter(|(kind, _)| *kind == Kind::Build)
        .flat_map(|(_, items)| items)
        .flat_map(|item| item.runs.iter())
        .filter_map(|run| Some((run.at.parse::<jiff::Timestamp>().ok()?, run.ok)))
        .max_by_key(|(at, _)| *at);
    json!({
        "state": if controller.building.is_some() { "running" } else { "idle" },
        "app": controller.building.as_ref().map(|job| job.key.clone()),
        "last_result": last.map(|(_, ok)| if ok { "passed" } else { "failed" }),
        "last_at": last.map(|(at, _)| at.to_string()),
    })
}

/// The requests of the last minutes: the server errors, the p95 and the slowest endpoint.
fn requests(controller: &Controller) -> Value {
    let since = jiff::Timestamp::now() - RECENT;
    let recent: Vec<_> = controller.requests.items.iter().filter(|request| request.at.timestamp() >= since).collect();
    let mut times: Vec<f64> = recent.iter().map(|request| request.ms).collect();
    let slowest = endpoints(recent.iter().copied()).into_iter().max_by(|a, b| a.p95.total_cmp(&b.p95));
    json!({
        "count_5m": recent.len(),
        "errors_5m": recent.iter().filter(|request| request.status >= SERVER_ERROR).count(),
        "p95_ms": p95(&mut times).map(|ms| ms.round() as u64),
        "slowest": slowest.map(|endpoint| {
            json!({ "endpoint": format!("{} {}", endpoint.method, endpoint.endpoint), "ms": endpoint.p95.round() as u64 })
        }),
    })
}

/// The migrations pending, as last checked (none checked yet: null).
fn migrations(controller: &Controller) -> Value {
    let pending = controller.contexts.as_ref().map(|contexts| {
        contexts.iter().filter(|context| context.known()).map(|context| context.pending().len()).sum::<usize>()
    });
    json!({ "pending": pending })
}

pub fn summary(controller: &Controller) -> Value {
    json!({
        "apps": apps(controller),
        "tests": tests(controller),
        "build": build(controller),
        "requests": requests(controller),
        "migrations": migrations(controller),
        "branch": controller.branch,
        "ticket": super::watch::ticket(&controller.branch),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_glance_says_each_apps_state_in_a_word_and_the_branchs_ticket() {
        let (_temp, mut controller) = super::super::testing::controller("summary");
        controller.states[0].status = Status::Running;
        controller.states[1].status = Status::Exited(Some(1));
        controller.states[2].status = Status::Exited(Some(0));
        controller.branch = "feature/31337-totals".into();
        let glance = summary(&controller);
        let states: Vec<&str> =
            glance["apps"].as_array().unwrap().iter().filter_map(|app| app["state"].as_str()).collect();
        assert_eq!(&states[..3], ["starting", "crashed", "stopped"]);
        assert_eq!(glance["ticket"], 31337);
        assert_eq!(glance["tests"]["state"], "not_run");
        assert!(glance["tests"].get("type").is_none());
        assert_eq!(glance["build"], json!({ "state": "idle", "app": null, "last_result": null, "last_at": null }));
        assert_eq!(glance["requests"]["errors_5m"], 0);
        assert_eq!(glance["requests"]["p95_ms"], Value::Null);
        assert_eq!(glance["migrations"]["pending"], Value::Null, "not checked yet");
    }
}
