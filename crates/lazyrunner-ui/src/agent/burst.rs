//! `burst` (#121): a request from get_requests sent many times over, several at once. lazyrunner says where it goes -
//! asking the user first when it changes data - and `lazyrunner mcp` sends it, so the headers and body it's given
//! never reach the screen or the log; meanwhile it asks for the app's CPU and memory (`burst_load`), and in the end it
//! says how it went (`burst_done`), which lazyrunner keeps as the endpoint's last burst and compares with the others.

use std::time::Duration;

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::burst::{Length, Settings, starts_at_once};
use lazyrunner_core::run::burst_store::worth_keeping;
use lazyrunner_core::run::burst_summary::{Comparison, Summary, compare};
use lazyrunner_core::run::requests;
use serde_json::{Value, json};

use super::compare::picked;
use super::drive::{confirm_first, confirmed};
use super::replay::{along, find};
use super::{Answer, CLIENT_CHARS, Refusal, clean};
use crate::screen::Ui;
use crate::screen::burst::{asked_for, compared, said};

fn whole(args: &Value, name: &str) -> Result<Option<usize>, Refusal> {
    match &args[name] {
        Value::Null => Ok(None),
        value => {
            let read = value.as_u64().and_then(|count| usize::try_from(count).ok());
            read.map(Some).ok_or_else(|| ("bad_args", format!("\"{name}\" is a whole number")))
        }
    }
}

fn seconds(args: &Value, name: &str) -> Result<Option<Duration>, Refusal> {
    match &args[name] {
        Value::Null => Ok(None),
        value => {
            let read = value.as_f64().and_then(|seconds| Duration::try_from_secs_f64(seconds).ok());
            read.map(Some).ok_or_else(|| ("bad_args", format!("\"{name}\" is a number of seconds")))
        }
    }
}

/// How it's to go: what it isn't told is as in the view's form.
fn settings(args: &Value) -> Result<Settings, Refusal> {
    let usual = Settings::default();
    let length = match (whole(args, "requests")?, seconds(args, "seconds")?) {
        (Some(_), Some(_)) => return Err(("bad_args", "either \"requests\" or \"seconds\", not both".into())),
        (Some(count), None) => Length::Requests(count),
        (None, Some(time)) => Length::Seconds(time),
        (None, None) => usual.length,
    };
    let settings = Settings {
        length,
        concurrency: whole(args, "at_once")?.unwrap_or(usual.concurrency),
        ramp_up: seconds(args, "ramp_up")?.unwrap_or(usual.ramp_up),
    };
    settings.check().map(|()| settings).map_err(|why| ("bad_args", why))
}

/// Where the burst goes and how, in this worktree and in `with`'s when it's asked for.
pub fn plan(ui: &mut Ui, controller: &mut Controller, args: &Value, client: &str) -> Answer {
    let request = find(controller, args)?;
    let settings = settings(args)?;
    let refused = |why: String| ("refused", why);
    if let Some(whose) = ui.burst.busy(ui.now) {
        return Err(refused(format!(
            "{whose} is under way: two would slow each other down - try again once it's over"
        )));
    }
    let here_url = controller.burst_url(&request).map_err(refused)?;
    let there = match args["with"].as_str() {
        None => None,
        with => {
            controller.read_instances(Duration::ZERO);
            let there = picked(controller.comparable(&request.app).map_err(refused)?, with)?;
            let (_, url) = controller.compare_urls(&request, &there).map_err(refused)?;
            Some((there, url))
        }
    };
    let what = format!("{} {}", request.method, request.path);
    let how = asked_for(&settings);
    let to = there.as_ref().map_or_else(String::new, |(there, _)| format!(", then the same in {}", there.name));
    if !starts_at_once(&request.method) && !confirmed(args) {
        let both = there.as_ref().and_then(|(there, _)| there.shared_database.as_ref());
        let both = both.map_or_else(String::new, |database| format!("; both write to {database}"));
        return Err(confirm_first(&format!("a burst of {what} - {how}{to} (each repeats what it changes{both})")));
    }
    let doing = format!("burst {what}: {how}{to}{}", along(args));
    controller.add_log(format!("▸ {client}: {doing}"), Hue::Magenta);
    ui.burst.agent_starts(client, ui.now);
    Ok(json!({
        "doing": doing,
        "app": request.app,
        "method": request.method,
        "path": request.path,
        "settings": settings,
        "url": here_url,
        "there": there.map(|(there, url)| json!({ "worktree": there.name, "url": url })),
        "content_type": request.sent_content,
        "recorded_body": request.sent_length,
    }))
}

/// The burst goes on: the app's CPU and memory as last measured; null when they aren't, or no app is asked about.
pub fn load(ui: &mut Ui, controller: &Controller, args: &Value) -> Answer {
    ui.burst.agent_goes_on(ui.now);
    let load = args["app"].as_str().and_then(|app| controller.load_of(app));
    Ok(load.map_or(Value::Null, |(cpu, memory)| json!({ "cpu": cpu, "memory": memory })))
}

fn read(args: &Value, name: &str, method: &str, endpoint: &str) -> Result<Summary, Refusal> {
    let summary: Summary =
        serde_json::from_value(args[name].clone()).map_err(|error| ("bad_args", format!("{name}: {error}")))?;
    Ok(Summary { method: method.to_string(), endpoint: endpoint.to_string(), ..summary })
}

fn compared_json((with, comparison): &(String, Comparison)) -> Value {
    json!({
        "with": with,
        "verdict": comparison.verdict,
        "line": comparison.line(with),
        "alike": comparison.alike,
        "changes": comparison.changes,
    })
}

/// How the burst went - without a summary only that it's over: kept as the endpoint's last one, compared with the other worktree's, the baseline and the last
/// one before it, and said in the log.
pub fn done(ui: &mut Ui, controller: &mut Controller, args: &Value, client: &str) -> Answer {
    ui.burst.agent_done();
    if args["summary"].is_null() {
        return Ok(json!({ "compared": [] }));
    }
    let text = |name: &str| clean(args[name].as_str().unwrap_or_default(), PATH_CHARS);
    let (app, method, path) = (text("app"), text("method"), text("path"));
    if controller.app(&app).is_none() {
        return Err(("not_found", format!("no app '{app}'")));
    }
    let endpoint = requests::endpoint(&path);
    let summary = read(args, "summary", &method, &endpoint)?;
    let kept = controller.keep_burst(&app, &summary);
    let mut against = compared(&summary, kept.baseline.as_ref(), kept.last.as_ref());
    if !args["there"].is_null() {
        let there = read(args, "there", &method, &endpoint)?;
        let name = clean(args["with"].as_str().unwrap_or("the other worktree"), CLIENT_CHARS);
        if worth_keeping(&summary) && worth_keeping(&there) {
            against.insert(0, (name, compare(&there, &summary)));
        }
    }
    let (line, hue) = said(&summary, &against, None);
    controller.add_log(format!("⚒ {client}: {method} {path}: {line}"), hue);
    Ok(json!({
        "doing": format!("burst {method} {path}: {line}"),
        "compared": against.iter().map(compared_json).collect::<Vec<_>>(),
    }))
}

/// The characters of a request's path the log says.
const PATH_CHARS: usize = 300;
