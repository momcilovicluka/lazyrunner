//! Another lazyrunner's control channel, played for the tests of a suite run there (#118): it answers the ops such a
//! run asks as a [`Script`] says, and keeps what it was asked.

use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};

use crate::ipc;

/// What it plays; a test changes it while it runs.
#[derive(Clone, Debug)]
pub struct Script {
    /// It says it's busy this many times before the run starts.
    pub busy: usize,
    /// A refusal of the run: its code and why.
    pub refuses: Option<(String, String)>,
    /// Our run's state: running, passed, failed, cancelled.
    pub state: String,
    /// The suite's status, note and last run once asked for its results.
    pub status: String,
    pub note: String,
    pub last_run: String,
    /// Another suite runs with it.
    pub joined: bool,
    /// Ops it does without answering, and how many times more.
    pub mute: Vec<(String, usize)>,
    /// The run's id; none before it started.
    pub run: Option<u64>,
}

impl Default for Script {
    fn default() -> Self {
        Self {
            busy: 0,
            refuses: None,
            state: "running".into(),
            status: "running".into(),
            note: String::new(),
            last_run: String::new(),
            joined: false,
            mute: Vec::new(),
            run: None,
        }
    }
}

impl Script {
    /// Whether this `op` goes unanswered.
    fn is_mute(&mut self, op: &str) -> bool {
        let Some((_, times)) = self.mute.iter_mut().find(|(mute, times)| mute == op && *times > 0) else {
            return false;
        };
        *times -= 1;
        true
    }
}

/// The lazyrunner played, on a thread of its own until it's closed or dropped.
pub struct OtherSide {
    script: Arc<Mutex<Script>>,
    asked: Arc<Mutex<Vec<Value>>>,
    close: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl OtherSide {
    pub fn open(channel: &str, script: Script) -> Self {
        let (script, asked) = (Arc::new(Mutex::new(script)), Arc::new(Mutex::new(Vec::new())));
        let (close, closed) = oneshot::channel();
        let (listening, ready) = std::sync::mpsc::channel();
        let (channel, plays, hears) = (channel.to_string(), Arc::clone(&script), Arc::clone(&asked));
        let thread = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
            runtime.block_on(async move {
                let (requests, mut heard) = mpsc::unbounded_channel::<ipc::Request>();
                let serving = tokio::spawn(ipc::serve(ipc::listen(&channel).expect("the channel"), requests));
                let _ = listening.send(());
                let answering = async {
                    while let Some(request) = heard.recv().await {
                        let agent = &request.body["agent"];
                        let (answer, silent) = {
                            let mut script = plays.lock().unwrap();
                            (answer(&mut script, agent), script.is_mute(agent["op"].as_str().unwrap_or_default()))
                        };
                        hears.lock().unwrap().push(agent.clone());
                        if !silent {
                            let _ = request.reply.send(answer);
                        }
                    }
                };
                tokio::select! {
                    () = answering => {}
                    _ = closed => {}
                }
                serving.abort();
            });
        });
        ready.recv().expect("it listens");
        Self { script, asked, close: Some(close), thread: Some(thread) }
    }

    pub fn script(&self) -> MutexGuard<'_, Script> {
        self.script.lock().unwrap()
    }

    /// The run is over, its suite with this status now.
    pub fn ends(&self, state: &str, status: &str) {
        let mut script = self.script();
        (script.state, script.status) = (state.into(), status.into());
        script.last_run = crate::time::now_rfc3339();
    }

    /// The ops asked so far.
    pub fn ops(&self) -> Vec<String> {
        self.asked.lock().unwrap().iter().map(|asked| asked["op"].as_str().unwrap_or_default().to_string()).collect()
    }

    /// What it was first asked for `op`.
    pub fn first(&self, op: &str) -> Value {
        self.asked.lock().unwrap().iter().find(|asked| asked["op"] == op).cloned().unwrap_or_default()
    }

    /// It closes, as when its user quits it.
    pub fn close(&mut self) {
        drop(self.close.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for OtherSide {
    fn drop(&mut self) {
        self.close();
    }
}

fn answer(script: &mut Script, agent: &Value) -> Value {
    let refused = |code: &str, why: &str| json!({ "ok": false, "code": code, "error": why });
    let result = match agent["op"].as_str().unwrap_or_default() {
        "run_tests" if script.busy > 0 => {
            script.busy -= 1;
            return refused("busy", "tests are running - wait for tests_done, or stop_tests");
        }
        "run_tests" => {
            if let Some((code, why)) = &script.refuses {
                return refused(code, why);
            }
            script.run = Some(OUR_RUN);
            json!({ "accepted": true, "run": OUR_RUN })
        }
        "status" => {
            let over = script.state != "running";
            let run = script.run.map(|run| json!({ "run": run, "state": script.state, "over": over, "queued": null }));
            json!({ "mine": { "tests": run } })
        }
        "tests" if agent["args"]["suite"].is_string() => {
            json!({ "status": script.status, "note": script.note, "last_run": script.last_run })
        }
        "tests" => {
            let other = if script.joined { "running" } else { "passed" };
            json!({ "suites": [{ "key": "dotnet:other", "status": other }] })
        }
        "stop_tests" => {
            script.state = "cancelled".into();
            json!({ "accepted": true })
        }
        op => return refused("unknown_op", op),
    };
    json!({ "ok": true, "result": result })
}

const OUR_RUN: u64 = 7;
