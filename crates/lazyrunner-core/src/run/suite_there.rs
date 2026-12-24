//! A test suite run in another worktree (#118) by the lazyrunner open there, over its control channel: asked again
//! while tests run there, then followed until our own run is over, and its results read from that worktree's folder.
//! It has a thread of its own, so a slow answer holds nothing up. An old run is never taken for ours: the run is known
//! by its id, asked for under a name nobody else has, and the results have to be newer than the asking. Stopped, it
//! stops the tests there only while they're ours.

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::Notify;

use super::instances;
use super::suites::{Suite, TestResult};
use crate::ipc;
use crate::time::local;

/// The agent protocol a lazyrunner speaks on its control channel.
pub const PROTOCOL: u64 = 1;
/// How often the other lazyrunner is asked how the run is doing, or whether it can start.
const ASK_EVERY: Duration = Duration::from_millis(500);
/// How long it has to answer, and how many times in a row it may not before it counts as gone.
const ANSWER_WAIT: Duration = Duration::from_secs(10);
const MISSES: usize = 3;
/// Who asks, as the other lazyrunner's log and agent list say it.
const CLIENT: &str = "lazyrunner";
/// A refusal that says to ask again later.
const BUSY: &str = "busy";
/// Where a refusal starts telling an agent which tool to use next.
const FOR_AGENTS: [&str; 2] = [" - list_tests", " (list_tests"];

/// What to run and where.
pub struct Ask {
    /// The other worktree's name.
    pub worktree: String,
    /// Its lazyrunner's control channel.
    pub channel: String,
    /// The suite as it's there, without results.
    pub suite: Suite,
    /// The folder that lazyrunner keeps its suites' results in.
    pub results: PathBuf,
    /// Where the open lazyrunners are listed: how far the run is stands there.
    pub state_dir: PathBuf,
    /// A name no other run has: ours is found by it.
    pub label: String,
}

/// What it's doing now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Doing {
    #[default]
    Asking,
    /// Waiting: `queued behind main`, `waits for the tests that run there`.
    Waiting(String),
    /// Running, with the tests done and expected once they're known.
    Testing(Option<(u32, u32)>),
}

/// Why there are no results.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// It was stopped from here, and nothing of it runs there any more.
    Stopped,
    Why(String),
}

type Answer<T> = Result<T, Failure>;

#[derive(Default)]
struct Shared {
    doing: Mutex<Doing>,
    stopped: AtomicBool,
    wake: Notify,
}

impl Shared {
    fn now(&self, doing: Doing) {
        *self.doing.lock().unwrap_or_else(PoisonError::into_inner) = doing;
    }

    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// Waits `time`, or until it's stopped.
    async fn pause(&self, time: Duration) {
        if !self.stopped() {
            let _ = tokio::time::timeout(time, self.wake.notified()).await;
        }
    }
}

/// A suite's run in another worktree, under way.
pub struct RunThere {
    pub worktree: String,
    shared: Arc<Shared>,
    answer: Receiver<Answer<Vec<TestResult>>>,
}

impl RunThere {
    pub fn start(ask: Ask) -> Self {
        Self::every(ask, ASK_EVERY)
    }

    fn every(ask: Ask, every: Duration) -> Self {
        let (sender, answer) = channel();
        let shared = Arc::new(Shared::default());
        let worktree = ask.worktree.clone();
        let there = There { ask, shared: Arc::clone(&shared), every, run: Cell::new(None) };
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
            let _ = sender.send(match runtime {
                Ok(runtime) => runtime.block_on(there.run()),
                Err(error) => Err(Failure::Why(error.to_string())),
            });
        });
        Self { worktree, shared, answer }
    }

    pub fn doing(&self) -> Doing {
        self.shared.doing.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Stops it: the tests there too while they're ours. [`RunThere::over`] says once that's done.
    pub fn stop(&self) {
        self.shared.stopped.store(true, Ordering::SeqCst);
        self.shared.wake.notify_one();
    }

    /// How it ended, once it has (said once).
    pub fn over(&self) -> Option<Answer<Vec<TestResult>>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Failure::Why("following it stopped".into()))),
        }
    }
}

/// Why an op wasn't done: the lazyrunner refused it, or didn't answer.
enum Not {
    Refused { code: String, why: String },
    Answered(String),
}

/// The thread's side.
struct There {
    ask: Ask,
    shared: Arc<Shared>,
    every: Duration,
    /// Our run's id there, once it's known.
    run: Cell<Option<u64>>,
}

impl There {
    async fn run(&self) -> Answer<Vec<TestResult>> {
        match self.whole().await {
            Ok(tests) => Ok(tests),
            Err(failure) => Err(self.leave(failure).await),
        }
    }

    async fn whole(&self) -> Answer<Vec<TestResult>> {
        let (id, asked) = self.begin().await?;
        self.follow(id).await?;
        self.results(asked).await
    }

    /// Starts the run, as soon as nothing else is tested there; its id, and when it was asked for (seconds since 1970).
    async fn begin(&self) -> Answer<(u64, i64)> {
        let mut misses = 0;
        let mut first_asked = None;
        loop {
            if self.shared.stopped() {
                return Err(Failure::Stopped);
            }
            let asked = *first_asked.get_or_insert_with(|| jiff::Timestamp::now().as_second());
            match self.op("run_tests", json!({ "suite": self.ask.suite.key }), false).await {
                Ok(run) => {
                    let too_old = || self.why("is too old for this - update it (the suite runs there now)");
                    let id = run["run"].as_u64().ok_or_else(too_old)?;
                    self.run.set(Some(id));
                    return Ok((id, asked));
                }
                Err(Not::Refused { code, .. }) if code == BUSY => {
                    misses = 0;
                    // An ask it didn't answer in time may have started it all the same.
                    if let Some(id) = self.ours().await.ok().and_then(|run| run["run"].as_u64()) {
                        self.run.set(Some(id));
                        return Ok((id, asked));
                    }
                    first_asked = None;
                    self.shared.now(Doing::Waiting("waits for the tests that run there".into()));
                }
                Err(Not::Refused { why, .. }) => return Err(self.refused(&why)),
                Err(Not::Answered(why)) => self.missed(&mut misses, &why)?,
            }
            self.shared.pause(self.every).await;
        }
    }

    /// Waits until run `id` is over.
    async fn follow(&self, id: u64) -> Answer<()> {
        let mut misses = 0;
        loop {
            if self.shared.stopped() {
                return Err(Failure::Stopped);
            }
            match self.ours().await {
                Ok(run) if run["run"].as_u64() != Some(id) => {
                    return Err(self.why("was closed or switched to another worktree before the run was over"));
                }
                Ok(run) if run["over"] == true => {
                    let stopped = run["state"] == "cancelled";
                    return if stopped { Err(self.said("the run was stopped there")) } else { Ok(()) };
                }
                Ok(run) => {
                    misses = 0;
                    self.shared.now(match run["queued"].as_str() {
                        Some(queued) => Doing::Waiting(queued.to_string()),
                        None => Doing::Testing(self.progress()),
                    });
                }
                Err(Not::Refused { code, .. }) if code == BUSY => misses = 0,
                Err(Not::Refused { why, .. }) => return Err(self.refused(&why)),
                Err(Not::Answered(why)) => self.missed(&mut misses, &why)?,
            }
            self.shared.pause(self.every).await;
        }
    }

    /// The run's results, once it's over: only of a run that left some, and none from before `asked`.
    async fn results(&self, asked: i64) -> Answer<Vec<TestResult>> {
        let suite = self.last_words().await?;
        match suite["status"].as_str().unwrap_or_default() {
            "passed" | "failed" => {}
            "error" => {
                let note = suite["note"].as_str().filter(|note| !note.is_empty()).unwrap_or("no results");
                return Err(self.said(&format!("the suite didn't run there: {note}")));
            }
            "queued" | "running" => return Err(self.said("it was run again there before its results were read")),
            _ => return Err(self.said("the run left no results there")),
        }
        let new = |at: Option<jiff::ZonedDateTime>| at.is_some_and(|at| at.timestamp().as_second() >= asked);
        let mut read = Suite::new(&self.ask.suite.key, &self.ask.suite.name, self.ask.suite.runner.clone());
        read.load_last(&self.ask.results);
        if read.last_run.is_none() {
            return Err(self.said(&format!("its results aren't in {}", self.ask.results.display())));
        }
        if !new(suite["last_run"].as_str().and_then(local)) || !new(read.last_run) {
            return Err(self.said("the results there are an earlier run's"));
        }
        match read.broke_off {
            Some(why) => Err(self.said(&format!("the run there broke off: {why}"))),
            None => Ok(read.tests),
        }
    }

    /// The suite as the other lazyrunner has it now that the run is over.
    async fn last_words(&self) -> Answer<Value> {
        let mut misses = 0;
        loop {
            match self.op("tests", json!({ "suite": self.ask.suite.key }), true).await {
                Ok(suite) => return Ok(suite),
                Err(Not::Refused { code, why }) if code != BUSY => return Err(self.refused(&why)),
                Err(Not::Refused { why, .. } | Not::Answered(why)) => self.missed(&mut misses, &why)?,
            }
            self.shared.pause(self.every).await;
            if self.shared.stopped() {
                return Err(Failure::Stopped);
            }
        }
    }

    /// Without results, whatever the reason: the run there is stopped, and `failure` says so when it may go on.
    async fn leave(&self, failure: Failure) -> Failure {
        match (failure, self.stop().await) {
            (Failure::Stopped, left) => left,
            (Failure::Why(why), Failure::Why(goes_on)) if self.open() => Failure::Why(format!("{why} · {goes_on}")),
            (why, _) => why,
        }
    }

    /// Whether that lazyrunner is still open: a closed one stopped its tests.
    fn open(&self) -> bool {
        instances::read(&self.ask.state_dir).iter().any(|other| other.channel == self.ask.channel)
    }

    /// Stops our run there - unless it's over, or somebody's other suites joined it. One that was asked for without an
    /// answer may run too.
    async fn stop(&self) -> Failure {
        let known = self.run.get();
        let ours = match self.ours().await {
            Ok(run) => run["over"] == false && (known.is_none() || run["run"].as_u64() == known),
            Err(why) => return self.not_stopped(why),
        };
        if !ours {
            return Failure::Stopped;
        }
        match self.op("tests", json!({}), true).await {
            Ok(all) if self.others_run(&all) => {
                return self.said("the suite goes on there: other suites run with it");
            }
            Ok(_) => {}
            Err(why) => return self.not_stopped(why),
        }
        match self.op("stop_tests", json!({}), false).await {
            Ok(_) => Failure::Stopped,
            Err(why) => self.not_stopped(why),
        }
    }

    /// Whether a suite but ours runs or waits, by the suites' list.
    fn others_run(&self, all: &Value) -> bool {
        all["suites"].as_array().into_iter().flatten().any(|suite| {
            let active = matches!(suite["status"].as_str(), Some("queued" | "running"));
            active && suite["key"].as_str().is_none_or(|key| !key.eq_ignore_ascii_case(&self.ask.suite.key))
        })
    }

    /// How our latest test run there is doing; null before there's one.
    async fn ours(&self) -> Result<Value, Not> {
        Ok(self.op("status", json!({}), true).await?["mine"]["tests"].take())
    }

    /// The tests done and expected, as the list of the open lazyrunners last had them.
    fn progress(&self) -> Option<(u32, u32)> {
        let open = instances::read(&self.ask.state_dir);
        let there = open.into_iter().find(|other| other.channel == self.ask.channel)?;
        there.agents.into_iter().find(|call| call.identity.ends_with(&self.ask.label))?.progress
    }

    /// Asks the other lazyrunner for `op`; a `poll` doesn't fill its list of what agents did. Its screen doesn't
    /// follow either.
    async fn op(&self, op: &str, args: Value, poll: bool) -> Result<Value, Not> {
        let body = json!({ "agent": {
            "v": PROTOCOL, "op": op, "args": args, "client": CLIENT, "agent": self.ask.label, "follow": false,
            "poll": poll,
        } });
        let mut answer = match tokio::time::timeout(ANSWER_WAIT, ipc::request(&self.ask.channel, &body)).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(error)) => return Err(Not::Answered(error.to_string())),
            Err(_) => return Err(Not::Answered(format!("no answer in {} s", ANSWER_WAIT.as_secs()))),
        };
        if answer["ok"] == true {
            return Ok(answer["result"].take());
        }
        let text = |field: &str| answer[field].as_str().unwrap_or_default().to_string();
        Err(match answer["code"].as_str() {
            Some(code) => Not::Refused { code: code.to_string(), why: text("error") },
            // It's closing, or doesn't know what an agent is.
            None => Not::Answered(text("error")),
        })
    }

    /// One more time without an answer: gone after [`MISSES`] in a row.
    fn missed(&self, misses: &mut usize, why: &str) -> Answer<()> {
        *misses += 1;
        if *misses < MISSES {
            return Ok(());
        }
        Err(self.why(&format!("closed, or doesn't answer ({why})")))
    }

    fn refused(&self, why: &str) -> Failure {
        let end = FOR_AGENTS.iter().filter_map(|hint| why.find(hint)).min().unwrap_or(why.len());
        self.said(&why[..end])
    }

    fn not_stopped(&self, why: Not) -> Failure {
        let (Not::Refused { why, .. } | Not::Answered(why)) = why;
        self.said(&format!("the suite may go on there: stopping it wasn't answered ({why})"))
    }

    /// What's wrong with the lazyrunner there.
    fn why(&self, what: &str) -> Failure {
        Failure::Why(format!("the lazyrunner in {} {what}", self.ask.worktree))
    }

    /// What went wrong there.
    fn said(&self, what: &str) -> Failure {
        Failure::Why(format!("{}: {what}", self.ask.worktree))
    }
}

#[cfg(test)]
#[path = "suite_there_tests.rs"]
mod tests;
