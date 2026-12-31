//! The Seq this project runs, for opening its page: the installed one the profile lists, or the one among a compose
//! app's services (the profile's own list or the repo's compose file), where its page is on this computer, and whether
//! it answers yet - asked for in the background while it runs. Only one that lazyrunner runs or was told to use counts:
//! never an address in someone's settings.

use std::time::{Duration, Instant};

use super::Controller;
use crate::run::compose::{self, State};
use crate::run::seq_web::{CONTAINER_PORT, HEALTH, address};
use crate::run::{Event, net};

/// How often Seq is asked whether it's in service: until it is, and from then on.
const ASK_STARTING: Duration = Duration::from_secs(2);
const ASK_READY: Duration = Duration::from_secs(10);
const PATIENCE: Duration = Duration::from_secs(3);
/// From here on an answer says that Seq isn't in service (503); one before 2021.3 has no such address, and is.
const FAILURE: u16 = 500;

/// How far the project's Seq is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seq {
    /// Its app isn't running.
    Stopped,
    /// Its container or Seq itself is on its way up.
    Starting,
    /// It runs, but its page's port isn't published where localhost reaches it.
    NoPage,
    /// Its container failed, or it stopped answering.
    Down,
    /// Its page is there.
    Ready,
}

/// The project's Seq: the app it's in (its index), how far it is, and its page's port once known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeqPage {
    pub app: usize,
    pub state: Seq,
    pub port: Option<u16>,
}

impl SeqPage {
    /// Its address on this computer, once known.
    pub fn address(&self) -> Option<String> {
        self.port.map(address)
    }
}

/// What the Seq that's running last said: which one (its port, and its app's run), whether it was ever in service,
/// and whether it is now.
#[derive(Debug, Default)]
pub struct Answers {
    of: Option<(u16, u64)>,
    was_ready: bool,
    ready: bool,
    asking: bool,
    due: Option<Instant>,
}

impl Controller {
    /// The project's Seq: one that runs before one that doesn't, the installed one first. `None` when nothing here runs
    /// one.
    pub fn seq(&self) -> Option<SeqPage> {
        let installed = self.installed_index();
        let others = || (0..self.apps.len()).filter(|index| Some(*index) != installed);
        let all = || installed.into_iter().chain(others()).filter_map(|index| self.seq_of(index));
        all().find(|seq| seq.state != Seq::Stopped).or_else(|| all().next())
    }

    /// Whether app `index` is Seq and nothing else, so opening it is opening Seq's page.
    pub fn is_only_seq(&self, index: usize) -> bool {
        if self.installed_port(index).is_some() {
            return true;
        }
        let services = self.compose_services(&self.apps[index].key);
        services.is_some_and(|services| matches!(services, [only] if compose::is_seq(&only.image)))
    }

    /// How far the installed Seq is, whose port is known once its service runs.
    fn installed_seq(&self, app: usize, port: Option<u16>) -> SeqPage {
        let state = match port {
            _ if !self.states[app].is_running() => Seq::Stopped,
            Some(port) => self.seq_said((port, self.states[app].generation)),
            None => Seq::Starting,
        };
        SeqPage { app, state, port }
    }

    /// Whether app `index`'s Seq answered since it started.
    pub(super) fn seq_answered_once(&self, index: usize) -> bool {
        let of = self.seq_web.of.filter(|(_, generation)| *generation == self.states[index].generation);
        self.seq_web.was_ready && of.is_some() && self.seq().is_some_and(|seq| seq.app == index)
    }

    /// The Seq app `index` is, or has among its services.
    fn seq_of(&self, index: usize) -> Option<SeqPage> {
        if let Some(port) = self.installed_port(index) {
            return Some(self.installed_seq(index, port));
        }
        let app = &self.apps[index];
        let services = self.compose_services(&app.key).unwrap_or_default();
        let Some(service) = services.iter().find(|service| compose::is_seq(&service.image)) else {
            let state = if self.states[index].is_running() { Seq::Starting } else { Seq::Stopped };
            return self.composes_seq(app).then_some(SeqPage { app: index, state, port: None });
        };
        let port = service.local_port(CONTAINER_PORT);
        let state = match (service.state, port) {
            (State::Starting, _) => Seq::Starting,
            (State::Down | State::Done, _) => Seq::Down,
            (State::Up, None) => Seq::NoPage,
            (State::Up, Some(port)) => self.seq_said((port, self.states[index].generation)),
        };
        Some(SeqPage { app: index, state, port })
    }

    /// How far a Seq whose container is up is, by what it last answered.
    fn seq_said(&self, of: (u16, u64)) -> Seq {
        let said = &self.seq_web;
        match said.of == Some(of) {
            true if said.ready => Seq::Ready,
            true if said.was_ready => Seq::Down,
            _ => Seq::Starting,
        }
    }

    /// Asks the running Seq whether it's in service, in the background.
    pub(super) fn tick_seq(&mut self, now: Instant) {
        let up = |seq: &SeqPage| {
            let port = seq.port.filter(|_| self.seq_is_up(seq.app))?;
            Some((port, self.states[seq.app].generation))
        };
        let of = self.seq().as_ref().and_then(up);
        if self.seq_web.of != of {
            self.seq_web = Answers { of, ..Answers::default() };
        }
        let Some(of) = of else { return };
        if self.seq_web.asking || self.seq_web.due.is_some_and(|due| now < due) {
            return;
        }
        self.seq_web.asking = true;
        let events = self.events.clone();
        tokio::spawn(async move {
            let answer = net::probe(of.0, HEALTH, PATIENCE).await;
            let _ = events.send(Event::SeqAnswered { of, ready: answer.ok && answer.code < FAILURE });
        });
    }

    /// Whether app `index`'s Seq has its container or its service up: before that there's nothing to ask.
    fn seq_is_up(&self, index: usize) -> bool {
        if self.installed_port(index).is_some() {
            return self.installed_page(index).is_some();
        }
        let services = self.compose_services(&self.apps[index].key).unwrap_or_default();
        services.iter().any(|service| compose::is_seq(&service.image) && service.state == State::Up)
    }

    /// What Seq answered, unless another one runs by now.
    pub(super) fn seq_answered(&mut self, of: (u16, u64), ready: bool) {
        if self.seq_web.of != Some(of) {
            return;
        }
        let wait = if ready { ASK_READY } else { ASK_STARTING };
        let was_ready = ready || self.seq_web.was_ready;
        self.seq_web = Answers { of: Some(of), was_ready, ready, asking: false, due: Some((self.now)() + wait) };
        match ready {
            true => self.watch_states(),
            false => self.installed_silent(was_ready),
        }
    }

    /// Seq on `port` in app `index`'s services, `ready` or not, as if it had answered: for tests and screenshots.
    #[cfg(any(test, feature = "test-support"))]
    pub fn pretend_seq(&mut self, index: usize, port: u16, ready: bool) {
        self.seq_web.of = Some((port, self.states[index].generation));
        self.seq_answered((port, self.states[index].generation), ready);
    }
}

#[cfg(test)]
#[path = "seq_web_tests.rs"]
mod tests;
