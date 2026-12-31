//! The installed Seq (`"services": ["seq:installed"]`) as an app: its column starts its Windows service in the
//! background, or takes the Seq that runs already, and stops only what lazyrunner started. There's no process of
//! lazyrunner's own to watch: it's up once its page answers, and gone once its service says it stopped.

use std::process::Child;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::Controller;
use super::start::clock;
use crate::output::Hue;
use crate::profile::{App, services};
use crate::run::Event;
use crate::run::app::{RUN_HEADER, Status};
use crate::run::installed_seq::{self, Running, Service, Ways};

const LABEL: &str = "seq service start";
/// How long quitting waits for a start that's on its way, to stop what it started.
const QUIT_WAITS: Duration = Duration::from_secs(20);
const QUIT_LOOKS: Duration = Duration::from_millis(20);
/// A Seq that hasn't answered this long after its start may have stopped: its service is asked.
const PATIENCE: Duration = Duration::from_secs(30);

/// How a start ended.
#[derive(Debug)]
pub enum Begun {
    Runs(Running),
    /// It was stopped meanwhile; with the stop of the service it had started by then.
    Unwanted(Option<Child>),
    Failed(String),
}

/// What the start on its way and the controller tell each other.
#[derive(Debug)]
struct Wish {
    wanted: bool,
    /// lazyrunner started the service, and the event that says so is on its way.
    ours: bool,
}

struct Start {
    wish: Arc<Mutex<Wish>>,
    thread: JoinHandle<()>,
}

/// The installed Seq as it runs now.
#[derive(Default)]
pub struct InstalledSeq {
    pub(super) ways: Ways,
    /// Known once its start ended.
    runs: Option<Running>,
    start: Option<Start>,
    /// Counts the starts, so one that quitting saw to isn't taken for the next.
    starts: u64,
    stopping: Option<Child>,
    asking: bool,
}

/// A running installed Seq in a handover: the next lazyrunner stops it only when one before it started it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HandedSeq {
    pub port: u16,
    pub ours: bool,
    pub generation: u64,
    pub running_for_ms: u64,
    pub up_after: Option<f64>,
}

fn wish(of: &Mutex<Wish>) -> std::sync::MutexGuard<'_, Wish> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts it, or takes the one that runs; stops what it started when it isn't wanted any more by then.
fn begin(ways: &Ways, stopping: Option<Child>, shared: &Mutex<Wish>) -> Begun {
    let started = installed_seq::start(ways, stopping, || wish(shared).wanted);
    let mut wish = wish(shared);
    match started {
        Ok(running) if wish.wanted => {
            wish.ours = running.ours;
            Begun::Runs(running)
        }
        Ok(Running { ours: true, .. }) => Begun::Unwanted(installed_seq::stop(ways).ok()),
        // One given up as unwanted may be wanted again by now: the controller starts it anew.
        Err(error) if wish.wanted && error != installed_seq::UNWANTED => Begun::Failed(error),
        _ => Begun::Unwanted(None),
    }
}

impl Controller {
    pub(super) fn installed_index(&self) -> Option<usize> {
        self.apps.iter().position(services::is_installed)
    }

    /// The installed Seq's port when app `index` is it, `None` for another app; the port inside once it's known.
    pub(super) fn installed_port(&self, index: usize) -> Option<Option<u16>> {
        services::is_installed(&self.apps[index]).then(|| self.installed.runs.map(|runs| runs.port))
    }

    /// The port of its page, when app `index` is the installed Seq and it runs.
    pub fn installed_page(&self, index: usize) -> Option<u16> {
        self.installed_port(index).flatten().filter(|_| self.states[index].is_running())
    }

    /// Whether app `key` is a Seq that ran before lazyrunner used it: stopping it lets it go.
    pub fn leaves_running(&self, key: &str) -> bool {
        self.app(key).is_some_and(services::is_installed)
            && self.is_running(key)
            && self.installed.runs.is_some_and(|runs| !runs.ours)
    }

    /// Starts app `index`, the installed Seq, in the background: its command waits for the service.
    pub(super) fn start_installed(&mut self, index: usize, app: &App) {
        let now = (self.now)();
        let state = &mut self.states[index];
        state.add_line(&format!("{RUN_HEADER}{} · {LABEL} ────", clock()), Hue::Cyan, now);
        state.status = Status::Running;
        state.started_at = Some(now);
        state.started_wall = Some(std::time::SystemTime::now());
        state.label = Some(LABEL.into());
        self.moments.note(super::moments::Kind::Started, Some(&app.key), format!("{} started", app.name), now);
        self.installed.runs = None;
        match &self.installed.start {
            // Stopped and started again before the first start ended: that one goes on.
            Some(start) => wish(&start.wish).wanted = true,
            None => self.begin_installed(),
        }
    }

    fn begin_installed(&mut self) {
        let shared = Arc::new(Mutex::new(Wish { wanted: true, ours: false }));
        let (ways, stopping, events) =
            (self.installed.ways.clone(), self.installed.stopping.take(), self.events.clone());
        let of = shared.clone();
        self.installed.starts += 1;
        let start = self.installed.starts;
        let thread = std::thread::spawn(move || {
            let _ = events.send(Event::SeqBegun { start, begun: begin(&ways, stopping, &of) });
        });
        self.installed.start = Some(Start { wish: shared, thread });
    }

    /// How the start ended: its page is asked from now on, or its column says why not.
    pub(super) fn seq_begun(&mut self, start: u64, begun: Begun) {
        if self.installed.starts != start || self.installed.start.is_none() {
            // Seen to as lazyrunner stopped everything; a start after it waits for the stop that's on its way.
            if let Begun::Unwanted(Some(stop)) = begun {
                self.installed.stopping.get_or_insert(stop);
            }
            return;
        }
        let wanted = self.installed.start.take().is_some_and(|start| wish(&start.wish).wanted);
        let Some(index) = self.installed_index().filter(|_| wanted) else {
            match begun {
                Begun::Runs(runs) if runs.ours => self.stop_service(),
                Begun::Unwanted(stop) => self.installed.stopping = stop,
                _ => {}
            }
            return;
        };
        let key = self.apps[index].key.clone();
        match begun {
            Begun::Runs(runs) => {
                self.installed.runs = Some(runs);
                let (said, hue) = match runs.ours {
                    true => ("▶ its Windows service was stopped: lazyrunner started it, and stops it too", Hue::Green),
                    false => ("◆ it runs already: lazyrunner uses it, and leaves it running", Hue::Cyan),
                };
                self.pane(&key, said, hue);
                let address = crate::run::seq_web::address(runs.port);
                self.pane(&key, &format!("its page and its events: {address}"), Hue::DarkGray);
            }
            Begun::Unwanted(stop) => {
                self.installed.stopping = stop;
                self.begin_installed();
            }
            Begun::Failed(error) => self.installed_failed(index, &error),
        }
    }

    fn installed_failed(&mut self, index: usize, error: &str) {
        let (key, name) = (self.apps[index].key.clone(), self.apps[index].name.clone());
        self.states[index].status = Status::Error(error.into());
        self.ready_pending.retain(|pending| *pending != key);
        self.pane(&key, &format!("✗ {error}"), Hue::Red);
        self.add_log(format!("✗ {name}: {error}"), Hue::Red);
        self.watch_states();
    }

    /// Stops app `index`, the installed Seq: its service when lazyrunner started it, else it only lets it go.
    pub(super) fn stop_installed(&mut self, index: usize) -> bool {
        if !self.states[index].is_running() {
            return false;
        }
        if let Some(start) = &self.installed.start {
            wish(&start.wish).wanted = false;
        }
        let key = self.states[index].key.clone();
        self.states[index].status = Status::Stopped;
        match self.installed.runs.take() {
            Some(Running { ours: false, .. }) => {
                self.pane(&key, "■ let go - it runs on outside lazyrunner", Hue::DarkGray)
            }
            Some(_) => {
                self.pane(&key, "■ stopped", Hue::DarkGray);
                self.stop_service();
            }
            None => self.pane(&key, "■ stopped", Hue::DarkGray),
        }
        true
    }

    fn stop_service(&mut self) {
        match installed_seq::stop(&self.installed.ways) {
            Ok(child) => self.installed.stopping = Some(child),
            Err(error) => self.say_not_stopped(&error),
        }
    }

    fn say_not_stopped(&mut self, why: &str) {
        let how = installed_seq::stop_by_hand(&self.installed.ways);
        self.add_log(format!("✗ Seq's service didn't stop ({why}) - {how}"), Hue::Red);
    }

    /// Whether its start is on its way: until it ends nobody knows whose the service is, so a handover waits.
    pub(super) fn installed_is_busy(&self) -> bool {
        self.installed.start.is_some()
    }

    /// Before quitting, once everything is stopped: a start still on its way is waited for, as only it knows whether
    /// there's a service to stop.
    pub(super) fn finish_installed(&mut self) {
        let Some(start) = self.installed.start.take() else { return };
        let deadline = Instant::now() + QUIT_WAITS;
        wish(&start.wish).wanted = false;
        while !start.thread.is_finished() && Instant::now() < deadline {
            std::thread::sleep(QUIT_LOOKS);
        }
        if wish(&start.wish).ours {
            self.stop_service();
        }
    }

    /// Says so when its service didn't stop.
    pub(super) fn tick_installed(&mut self) {
        let Some(Ok(Some(status))) = self.installed.stopping.as_mut().map(Child::try_wait) else { return };
        self.installed.stopping = None;
        if !status.success() {
            self.say_not_stopped(&format!("{status}"));
        }
    }

    /// The installed Seq didn't answer: once it did, or should have by now, its service is asked how it is.
    pub(super) fn installed_silent(&mut self, was_ready: bool) {
        let Some(index) = self.installed_index().filter(|index| self.states[*index].is_running()) else { return };
        let Some(runs) = self.installed.runs else { return };
        let state = &self.states[index];
        let late = state.started_at.is_some_and(|at| (self.now)().saturating_duration_since(at) > PATIENCE);
        if self.installed.asking || !(was_ready || late) {
            return;
        }
        self.installed.asking = true;
        let (ways, generation, events) = (self.installed.ways.clone(), state.generation, self.events.clone());
        std::thread::spawn(move || {
            let service = (ways.find)().and_then(|seq| installed_seq::service(&seq));
            let gone = matches!(service, Ok(Service::Stopped | Service::Missing)) && (ways.holder)(runs.port).is_none();
            let _ = events.send(Event::SeqService { generation, gone });
        });
    }

    pub(super) fn seq_service(&mut self, generation: u64, gone: bool) {
        self.installed.asking = false;
        let Some(index) = self.installed_index().filter(|_| gone) else { return };
        if self.states[index].generation != generation || !self.states[index].is_running() {
            return;
        }
        self.installed.runs = None;
        self.states[index].status = Status::Exited(None);
        let (key, name) = (self.apps[index].key.clone(), self.apps[index].name.clone());
        self.ready_pending.retain(|pending| *pending != key);
        self.pane(&key, "✗ its Windows service stopped - u starts it", Hue::Yellow);
        self.add_log(format!("{name}'s Windows service stopped - u starts it"), Hue::Yellow);
    }

    /// Lets go of the running installed Seq for the next lazyrunner, which stops it if it's lazyrunner's.
    pub(super) fn hand_installed_over(&mut self) -> Option<HandedSeq> {
        let index = self.installed_index()?;
        let runs = self.installed.runs.take()?;
        let ran = (self.now)().saturating_duration_since(self.states[index].started_at?);
        let was_up = self.states[index].is_up();
        self.states[index].status = Status::Stopped;
        Some(HandedSeq {
            port: runs.port,
            ours: runs.ours,
            generation: self.states[index].generation,
            running_for_ms: u64::try_from(ran.as_millis()).unwrap_or(u64::MAX),
            up_after: self.states[index].up_after.filter(|_| was_up),
        })
    }

    /// Takes the installed Seq over as it runs: from the lazyrunner before this one, or back from a handover that
    /// failed. One the profile no longer has is stopped, if it was lazyrunner's.
    pub(super) fn take_installed_over(&mut self, seq: HandedSeq) {
        let runs = Running { port: seq.port, ours: seq.ours };
        let Some(index) = self.installed_index() else {
            if seq.ours {
                self.stop_service();
            }
            return;
        };
        let now = (self.now)();
        self.installed.runs = Some(runs);
        let state = &mut self.states[index];
        state.generation = seq.generation;
        state.status = Status::Running;
        state.started_at = Some(now.checked_sub(Duration::from_millis(seq.running_for_ms)).unwrap_or(now));
        state.label = Some(LABEL.into());
        state.up_generation = seq.up_after.map(|_| seq.generation);
        state.up_after = seq.up_after;
        let key = state.key.clone();
        self.pane(&key, "◆ taken over from the lazyrunner before this one", Hue::DarkGray);
    }

    /// The installed Seq as if it ran on `port`, lazyrunner's or not: for tests and screenshots.
    #[cfg(any(test, feature = "test-support"))]
    pub fn pretend_installed(&mut self, port: u16, ours: bool) {
        // Nothing here may reach a Seq that's really installed.
        self.installed.ways = Ways { find: Arc::new(|| Err("no Seq in tests".into())), holder: Arc::new(|_| None) };
        self.installed.runs = Some(Running { port, ours });
    }
}

#[cfg(test)]
#[path = "installed_seq_tests.rs"]
mod tests;
