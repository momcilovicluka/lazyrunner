//! The background jobs for an agent (#120): `get_view jobs` - the recurring jobs, the jobs processing, failed and
//! scheduled, the queues and the servers, as the `Alt+j` overlay shows them - and two actions only agents run, both
//! needing `"confirm": true` and an `"id"`: `jobs-trigger` runs a recurring job now, `jobs-requeue` enqueues a failed
//! one again, through the app's own Hangfire dashboard (lazyrunner never writes Hangfire's tables).

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::jobs::{Job, Recurring, Server, State};
use lazyrunner_core::run::jobs_dashboard::Kind;
use serde_json::{Value, json};

use super::Refusal;
use super::drive::{confirm_first, confirmed};

pub const TRIGGER: &str = "jobs-trigger";
pub const REQUEUE: &str = "jobs-requeue";
const GROUP: &str = "Tools";
const HINT: &str = "reading: a read is under way, ask again in a moment; seconds are as of the read (read_seconds_ago \
                    before now); a server is dead past Hangfire's 5 min heartbeat timeout; to run a recurring job now \
                    or requeue a failed one, run_action jobs-trigger / jobs-requeue with its id and confirm true \
                    (after asking the user) - the app's own Hangfire dashboard does it, it must be running";

/// The jobs as last read, a read started when none is under way.
pub fn view(controller: &mut Controller) -> Value {
    match controller.jobs.hosted {
        None => controller.find_jobs(),
        Some(_) if controller.jobs.reads() && !controller.jobs.reading => controller.read_jobs(),
        Some(_) => {}
    }
    let board = &controller.jobs;
    let apps: Vec<Value> = board
        .apps()
        .iter()
        .map(|hosted| {
            json!({
                "app": hosted.key,
                "supported": hosted.storage.unsupported().is_none(),
                "storage": hosted.storage.unsupported().unwrap_or_else(|| "SQL Server".into()),
                "dashboard": hosted.dashboard,
            })
        })
        .collect();
    let snapshot = board.snapshot();
    let read_ago = board.read_at.map(|at| std::time::Instant::now().saturating_duration_since(at).as_secs());
    json!({
        "apps": apps,
        "looking": board.hosted.is_none(),
        "reading": board.reading,
        "database": board.found.as_ref().map(|found| format!("{} @ {}", found.database, found.server)),
        "read_seconds_ago": read_ago,
        "problem": board.problem,
        "recurring": snapshot.map(|snapshot| snapshot.recurring.iter().map(recurring).collect::<Vec<_>>()),
        "jobs": snapshot.map(|snapshot| snapshot.jobs.iter().map(job).collect::<Vec<_>>()),
        "queues": snapshot.map(|snapshot| snapshot.queues.iter().map(|queue| json!({"name": queue.name, "enqueued": queue.enqueued, "fetched": queue.fetched})).collect::<Vec<_>>()),
        "servers": snapshot.map(|snapshot| snapshot.servers.iter().map(server).collect::<Vec<_>>()),
        "counts": snapshot.map(|snapshot| json!({
            "processing": snapshot.counts.processing,
            "failed": snapshot.counts.failed,
            "scheduled": snapshot.counts.scheduled,
            "enqueued": snapshot.counts.enqueued,
        })),
        "hint": HINT,
    })
}

fn recurring(recurring: &Recurring) -> Value {
    json!({
        "id": recurring.id,
        "cron": recurring.cron,
        "schedule": lazyrunner_core::run::cron::words(&recurring.cron),
        "time_zone": recurring.time_zone,
        "queue": recurring.queue,
        "next_in_seconds": recurring.next_in,
        "last_seconds_ago": recurring.last_ago,
        "last_job": recurring.last_job,
        "last_state": recurring.last_state,
        "last_ms": recurring.last_ms,
        "error": recurring.error,
    })
}

fn job(job: &Job) -> Value {
    json!({
        "id": job.id,
        "state": job.state.word(),
        "job": job.name,
        "recurring": job.recurring,
        "seconds_in_state": job.since,
        "enqueued_in_seconds": job.due_in,
        "exception": job.exception,
        "message": job.message,
        "server": job.server,
    })
}

fn server(server: &Server) -> Value {
    json!({
        "id": server.id,
        "workers": server.workers,
        "queues": server.queues,
        "heartbeat_seconds_ago": server.heartbeat_ago,
        "dead": server.dead(),
    })
}

/// The two actions as `list_actions` lists them, while an app keeps its jobs where they're read.
pub fn listed(controller: &Controller) -> Vec<Value> {
    if !controller.jobs.reads() {
        return Vec::new();
    }
    let action = |id: &str, label: &str| {
        json!({
            "id": id,
            "key": "",
            "keys": [],
            "label": label,
            "hint": "\"id\": the job's; through the app's own Hangfire dashboard",
            "group": GROUP,
            "while_building": true,
            "focused_app": false,
            "needs_confirm": true,
        })
    };
    vec![action(TRIGGER, "Trigger a recurring background job now"), action(REQUEUE, "Requeue a failed background job")]
}

/// `jobs-trigger` / `jobs-requeue`: none for any other key.
pub fn act(controller: &mut Controller, key: &str, args: &Value) -> Option<Result<String, Refusal>> {
    let kind = match key {
        TRIGGER => Kind::Trigger,
        REQUEUE => Kind::Requeue,
        _ => return None,
    };
    Some(send(controller, kind, args))
}

fn send(controller: &mut Controller, kind: Kind, args: &Value) -> Result<String, Refusal> {
    let Some(id) = args["id"].as_str().filter(|id| !id.is_empty()) else {
        return Err(("bad_args", "which job? (\"id\", from get_view jobs)".into()));
    };
    let known = controller.jobs.snapshot().is_some_and(|snapshot| match kind {
        Kind::Trigger => snapshot.recurring.iter().any(|recurring| recurring.id == id),
        Kind::Requeue => snapshot.in_state(State::Failed).any(|job| job.id == id),
    });
    if !known {
        let what = if kind == Kind::Trigger { "recurring job" } else { "failed job" };
        return Err(("bad_args", format!("no {what} '{id}' in the last read (get_view jobs lists them)")));
    }
    if !confirmed(args) {
        return Err(confirm_first(&format!("A {} of {id} through the app's Hangfire dashboard", kind.verb())));
    }
    controller.send_to_dashboard(kind, id).map_err(|why| ("refused", why))?;
    Ok(format!("asked the app's Hangfire dashboard to {} {id} - the log says how it went", kind.verb()))
}
