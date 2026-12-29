//! Apps that wait for what they need (`"waitFor"`): one that starts while an app it names is still on its way up is
//! held until that one is up, and doesn't start when it fails. `u` on a held app starts it anyway.

use std::time::{Duration, Instant};

use super::Controller;
use super::save_points::{DbWork, Doing};
use crate::output::Hue;
use crate::run::app::Status;
use crate::run::compose::State;
use crate::run::format_duration;
use crate::run::pull::{State as StepState, Step};

/// How long a held app waits before the log says it still does.
const SLOW: Duration = Duration::from_secs(60);
/// The most of the way an app counts as when only its usual start time says how far it is.
const ALMOST: f64 = 0.95;

/// An app that waits to start: for which others (by key), since when, and whether the log said it takes long.
#[derive(Clone, Debug)]
pub(super) struct Held {
    key: String,
    on: Vec<String>,
    since: Instant,
    said: bool,
}

/// How an app another one needs is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Need {
    Up,
    /// Starting, building, or waiting itself.
    Coming,
    Gone,
}

impl Controller {
    /// Starts `keys`, but those that need an app which isn't up yet: they're held. `later` are the apps this start
    /// gets to after these; one of `with`, all it starts, that failed already keeps what needs it from starting.
    /// Returns those started.
    pub(super) fn start_in_order(&mut self, keys: &[String], later: &[String], with: &[String]) -> Vec<String> {
        let mut started = Vec::new();
        for (at, key) in keys.iter().enumerate() {
            let waits = !self.unwaited.contains(key);
            self.unwaited.retain(|unwaited| unwaited != key);
            if !waits {
                let on: Vec<String> = self.needs(key).into_iter().filter(|need| self.need(need) != Need::Up).collect();
                let (name, on) = (self.names(std::slice::from_ref(key)), self.names(&on));
                self.add_log(format!("{name} doesn't wait for {on} any longer"), Hue::DarkGray);
                self.start_app(key);
                started.push(key.clone());
                continue;
            }
            let coming: Vec<&String> = keys[at + 1..].iter().chain(later).collect();
            let needs: Vec<(String, Need)> = self
                .needs(key)
                .into_iter()
                .map(|need| {
                    let state = if coming.contains(&&need) { Need::Coming } else { self.need(&need) };
                    (need, state)
                })
                .collect();
            if let Some((gone, _)) = needs.iter().find(|(need, state)| *state == Need::Gone && with.contains(need)) {
                self.say_not_started(key, &gone.clone());
                continue;
            }
            let on: Vec<String> =
                needs.iter().filter(|(_, state)| *state == Need::Coming).map(|(need, _)| need.clone()).collect();
            if !on.is_empty() {
                self.hold(key, on);
                continue;
            }
            let missing: Vec<String> =
                needs.into_iter().filter(|(_, state)| *state == Need::Gone).map(|(need, _)| need).collect();
            if !missing.is_empty() {
                let (name, missing) = (self.names(std::slice::from_ref(key)), self.names(&missing));
                self.add_log(format!("{name} starts without {missing}, which it waits for: not running"), Hue::Yellow);
            }
            self.start_app(key);
            started.push(key.clone());
        }
        started
    }

    /// Holds `key` until `on` are up, as a start would: for tests.
    #[cfg(feature = "test-support")]
    pub fn pretend_held(&mut self, key: &str, on: &[&str]) {
        self.hold(key, on.iter().map(|need| (*need).to_string()).collect());
    }

    fn hold(&mut self, key: &str, on: Vec<String>) {
        let (name, others) = (self.names(&[key.to_string()]), self.names(&on));
        self.add_log(format!("{name} waits for {others}"), Hue::DarkGray);
        self.held.retain(|held| held.key != key);
        self.held.push(Held { key: key.into(), on, since: (self.now)(), said: false });
    }

    /// The apps `key` waits for, by key: those that run here.
    fn needs(&self, key: &str) -> Vec<String> {
        let Some(app) = self.app(key) else { return Vec::new() };
        let key_of = |wanted: &String| self.apps.iter().find(|app| app.key.eq_ignore_ascii_case(wanted));
        app.wait_for.iter().filter_map(key_of).map(|app| app.key.clone()).collect()
    }

    fn need(&self, key: &str) -> Need {
        let Some(state) = self.state(key) else { return Need::Gone };
        if state.is_running() && (state.is_up() || !self.says_when_up(key)) {
            return Need::Up;
        }
        let building = !self.build_only
            && (self.building.as_ref().is_some_and(|job| job.key == key)
                || self.build_queue.iter().chain(&self.built).any(|queued| queued == key));
        let installing = self.npm_ci.as_ref().is_some_and(|job| job.key == key && job.start_after);
        let parked = self
            .waiting_start
            .as_ref()
            .is_some_and(|(only, _)| only.as_ref().is_none_or(|only| only.iter().any(|parked| parked == key)));
        let restarting = self.recovery(key).is_some_and(|recovery| recovery.next.is_some());
        let ways = [self.is_held(key), building, installing, parked, restarting, self.back_after_database(key)];
        if state.is_running() || ways.contains(&true) { Need::Coming } else { Need::Gone }
    }

    /// Whether anything tells that the app is up: a port, a command app's `ready`, a watch build's ready file.
    fn says_when_up(&self, key: &str) -> bool {
        self.port(key).is_some()
            || self.app(key).is_some_and(|app| app.command().is_some())
            || self.mode(key).is_some_and(|mode| mode.ready_file.is_some())
    }

    /// Whether the app is stopped only while its database is rewound or swapped, and starts again after.
    fn back_after_database(&self, key: &str) -> bool {
        let rewound = self.db_work.as_ref().is_some_and(|work| {
            let then = work.then_start.as_ref();
            work.stopped.iter().any(|stopped| stopped == key)
                || then.is_some_and(|(only, _)| only.as_ref().is_none_or(|only| only.iter().any(|then| then == key)))
        });
        rewound || self.pull.as_ref().is_some_and(|pull| pull.stopped.iter().any(|stopped| stopped == key))
    }

    /// Whether a held app can't start yet though all it waits for are up: a build or an install writes its files, or
    /// its database is being rewound or swapped.
    fn start_is_blocked(&self, key: &str) -> bool {
        let rewinding = |work: &DbWork| {
            matches!(work.doing, Doing::Rewinding(_))
                && self.apps_on(&work.server, &work.database).iter().any(|on| on == key)
        };
        (self.building.is_some() && self.builds(key))
            || self.npm_ci.as_ref().is_some_and(|job| job.key == key)
            || self.db_work.as_ref().is_some_and(rewinding)
            || self.pull.as_ref().is_some_and(|pull| pull.step(Step::Swap).state == StepState::Running)
    }

    pub fn is_held(&self, key: &str) -> bool {
        self.held.iter().any(|held| held.key == key)
    }

    /// The apps waiting to start, by key.
    pub fn held_keys(&self) -> Vec<String> {
        self.held.iter().map(|held| held.key.clone()).collect()
    }

    /// The apps a held one still waits for, by key: empty for one that isn't held.
    pub fn waits_on(&self, key: &str) -> Vec<String> {
        let held = self.held.iter().find(|held| held.key == key);
        let on = held.into_iter().flat_map(|held| &held.on);
        on.filter(|need| self.need(need) != Need::Up).cloned().collect()
    }

    /// Whether `key` is held until `need`, among others, is up - it may be already.
    pub fn is_held_for(&self, key: &str, need: &str) -> bool {
        self.held.iter().any(|held| held.key == key && held.on.iter().any(|on| on == need))
    }

    /// What a held app waits for, in words: `Infra · db starting`, `Orders + Billing`.
    pub fn waiting_for(&self, key: &str) -> Option<String> {
        self.is_held(key).then_some(())?;
        let on = self.waits_on(key);
        let names = self.names(&on);
        let service = on.iter().filter_map(|need| self.compose_services(need)).flatten().find_map(|service| {
            let said = match service.state {
                State::Starting => "starting",
                State::Down => service.detail.as_str(),
                State::Up | State::Done => return None,
            };
            Some(format!("{} {said}", service.name))
        });
        Some(service.map_or_else(|| names.clone(), |service| format!("{names} · {service}")))
    }

    /// How far an app is on its way up, 0 to 1: its services that are up, else its usual start time.
    pub fn readiness(&self, key: &str) -> f64 {
        match self.need(key) {
            Need::Up => return 1.0,
            Need::Gone => return 0.0,
            Need::Coming => {}
        }
        if let Some(services) = self.compose_services(key).filter(|services| !services.is_empty()) {
            let up = services.iter().filter(|service| matches!(service.state, State::Up | State::Done)).count();
            return up as f64 / services.len() as f64;
        }
        let started = self.state(key).filter(|state| state.is_running()).and_then(|state| state.started_at);
        let estimate = self.timing_estimate("start", key).filter(|estimate| *estimate > 0.0);
        let (Some(started), Some(estimate)) = (started, estimate) else { return 0.0 };
        ((self.now)().saturating_duration_since(started).as_secs_f64() / estimate).min(ALMOST)
    }

    /// Those of `keys` that were held no longer are, nor do they start.
    pub(super) fn unhold(&mut self, keys: &[String]) -> Vec<String> {
        let (gone, held): (Vec<Held>, Vec<Held>) =
            std::mem::take(&mut self.held).into_iter().partition(|held| keys.contains(&held.key));
        self.held = held;
        self.unwaited.retain(|key| !keys.contains(key));
        gone.into_iter().map(|held| held.key).collect()
    }

    /// Those of `keys` that are held start with this start, without waiting: it was asked for by name. One that is
    /// built stays held while a build runs.
    pub(super) fn wait_no_longer(&mut self, keys: &[String]) {
        let building = self.building.is_some() || self.build_waiting();
        let held: Vec<String> =
            keys.iter().filter(|key| self.is_held(key) && !(building && self.builds(key))).cloned().collect();
        self.unhold(&held);
        self.unwaited.extend(held);
    }

    fn start_held(&mut self, key: &str, why: &str) {
        self.unhold(&[key.to_string()]);
        let name = self.names(&[key.to_string()]);
        self.add_log(format!("Starting {name} {why}"), Hue::Cyan);
        self.start_app(key);
        if self.is_running(key) && !self.ready_pending.iter().any(|pending| pending == key) {
            self.ready_pending.push(key.to_string());
        }
    }

    pub(super) fn say_waiting(&mut self, key: &str) {
        let (name, waits) = (self.names(&[key.to_string()]), self.waiting_for(key).unwrap_or_default());
        self.add_log(format!("{name} waits for {waits} (u starts it anyway)"), Hue::Gray);
    }

    /// Says that `key` doesn't start, as `need` won't get up.
    fn say_not_started(&mut self, key: &str, need: &str) {
        let how = match self.state(need).map(|state| &state.status) {
            Some(Status::Exited(_)) => "exited",
            Some(Status::Error(_)) => "couldn't start",
            _ => "isn't running",
        };
        let (name, needed) = (self.names(&[key.to_string()]), self.names(&[need.to_string()]));
        self.add_log(
            format!("✗ {name} not started: {needed}, which it waits for, {how} (u starts it anyway)"),
            Hue::Red,
        );
    }

    /// Held apps start once all they wait for are up, and no longer wait for one that failed or was stopped.
    pub(super) fn tick_waits(&mut self, now: Instant) {
        for held in self.held.clone() {
            let key = &held.key;
            if let Some(gone) = held.on.iter().find(|need| self.need(need) == Need::Gone) {
                self.unhold(std::slice::from_ref(key));
                self.say_not_started(key, gone);
                continue;
            }
            if held.on.iter().all(|need| self.need(need) == Need::Up) {
                if self.start_is_blocked(key) {
                    continue;
                }
                let up = if held.on.len() == 1 { "is up" } else { "are up" };
                self.start_held(key, &format!("- {} {up}", self.names(&held.on)));
            } else if !held.said && now.saturating_duration_since(held.since) >= SLOW {
                let (name, waits) = (self.names(std::slice::from_ref(key)), self.waiting_for(key).unwrap_or_default());
                let waited = format_duration(SLOW.as_secs_f64());
                self.add_log(
                    format!("{name} still waits for {waits} after {waited} (u starts it anyway)"),
                    Hue::Yellow,
                );
                self.held.iter_mut().filter(|held| held.key == *key).for_each(|held| held.said = true);
            }
        }
    }
}
