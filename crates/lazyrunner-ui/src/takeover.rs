//! Taking a headless lazyrunner over (#36): a pull handover on its control channel. The taker asks `{"hand_over":
//! true}`; the headless one lets go of its running apps and answers with its handover file (its process in it); the
//! taker copies the apps' handles out of it, checks them, and says `{"handed_over": true}`; the headless one then
//! quits without stopping anything, and the apps' columns go on in the taker. When something fails the taker says
//! `{"hand_over_failed": "<why>"}` - or nothing, and the headless one stops waiting after [`CONFIRM_WAIT`] - and the
//! headless one takes its apps back: they never stopped.

use std::path::PathBuf;
use std::time::Duration;

use lazyrunner_core::ipc;
use lazyrunner_core::output::Hue;
use lazyrunner_core::run::controller::{Handover, Passed, pull_handover, read_handover};
use lazyrunner_core::run::{Controller, Event};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

/// The control requests of a takeover.
pub const HAND_OVER: &str = "hand_over";
const HANDED_OVER: &str = "handed_over";
const HAND_OVER_FAILED: &str = "hand_over_failed";
/// How long the headless one waits for the taker's word.
const CONFIRM_WAIT: Duration = Duration::from_secs(15);
/// How long the taker waits for each answer.
const ANSWER_WAIT: Duration = Duration::from_secs(10);
const BUSY: &str = "handing over to another lazyrunner - try again in a moment";

/// The taker, first: asks the headless lazyrunner on `channel` to hand over, copies its apps' handles into this
/// process and tells it so. The handover, its handles this process's own, for [`adopt`]; else why not (the headless
/// one runs on untouched).
pub async fn fetch(channel: &str) -> Result<Handover, String> {
    let answer = ask(channel, &json!({ HAND_OVER: true })).await?;
    if answer["ok"] != true {
        return Err(answer["error"].as_str().unwrap_or("it refused").to_string());
    }
    let file = PathBuf::from(answer["file"].as_str().unwrap_or_default());
    let handover = match read_handover(&file).and_then(pull_handover) {
        Ok(handover) => handover,
        Err(why) => {
            let _ = ask(channel, &json!({ HAND_OVER_FAILED: why })).await;
            return Err(why);
        }
    };
    match ask(channel, &json!({ HANDED_OVER: true })).await {
        Ok(answer) if answer["ok"] == true => Ok(handover),
        told => {
            for app in &handover.apps {
                // SAFETY: the copies pull_handover made in this process, owned by nothing else.
                unsafe { lazyrunner_core::run::child::close_inherited(&app.handles.values()) };
            }
            let why = told.err().unwrap_or_else(|| "it said no".into());
            Err(format!("it didn't take the word that it was taken over ({why})"))
        }
    }
}

/// The taker, then (in the checkout it took over): reads the apps' output and owns their jobs; the ones whose
/// command changed start again.
pub fn adopt(controller: &mut Controller, handover: Handover) {
    let root = handover.root.clone();
    // SAFETY: fetch copied these handles into this process for this; nothing else owns them.
    let restart = unsafe { controller.take_over(handover) };
    if !restart.is_empty() {
        controller.start(Some(&restart), false);
    }
    controller.add_log(format!("Took over the headless lazyrunner of {root}"), Hue::Green);
}

async fn ask(channel: &str, body: &Value) -> Result<Value, String> {
    match tokio::time::timeout(ANSWER_WAIT, ipc::request(channel, body)).await {
        Ok(Ok(answer)) => Ok(answer),
        Ok(Err(error)) => Err(format!("it didn't answer - {error}")),
        Err(_) => Err("it didn't answer in time".into()),
    }
}

/// The headless one, asked to hand over (`request`): lets go of its running apps, answers with the handover file,
/// and waits for the taker's word, answering other requests that it's busy. Taken over: what it handed over, to hold
/// until it quits. Otherwise none, and its apps are its own again.
pub async fn hand_over(
    request: ipc::Request,
    controller: &mut Controller,
    events: &mut UnboundedReceiver<Event>,
    control: &mut UnboundedReceiver<ipc::Request>,
) -> Option<Passed> {
    if !controller.is_headless() {
        let why = "only a headless lazyrunner hands over this way - this one runs in a terminal";
        let _ = request.reply.send(json!({ "ok": false, "error": why }));
        return None;
    }
    drain(events, controller);
    let passed = controller.release_running().and_then(|releasing| {
        drain(events, controller);
        controller.write_handover(releasing)
    });
    let passed = match passed {
        Ok(passed) => passed,
        Err(why) => {
            let _ = request.reply.send(json!({ "ok": false, "error": why }));
            return None;
        }
    };
    let file = passed.file.display().to_string();
    let _ = request.reply.send(json!({ "ok": true, "file": file, "pid": std::process::id() }));
    let why = loop {
        let Ok(Some(next)) = tokio::time::timeout(CONFIRM_WAIT, control.recv()).await else {
            break "the other lazyrunner went quiet".to_string();
        };
        if next.body.get(HANDED_OVER).is_some() {
            let _ = next.reply.send(json!({ "ok": true }));
            controller.add_log("Taken over by a lazyrunner in a terminal - quitting, the apps keep running", Hue::Cyan);
            return Some(passed);
        }
        if let Some(why) = next.body.get(HAND_OVER_FAILED) {
            let _ = next.reply.send(json!({ "ok": true }));
            break why.as_str().unwrap_or("it failed").to_string();
        }
        let _ = next.reply.send(json!({ "ok": false, "code": "busy", "error": BUSY }));
    };
    controller.take_back(passed, &why);
    None
}

/// Handles the events waiting (without waiting for more).
fn drain(events: &mut UnboundedReceiver<Event>, controller: &mut Controller) {
    while let Ok(event) = events.try_recv() {
        controller.handle(event);
    }
}
