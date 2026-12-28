//! Every endpoint compared (#118): each GET endpoint the apps served in this run, sent again with its last arguments
//! to this worktree's app and to another's, a few at a time in the background, and how the two answers compare - worst
//! first ([`Rank`]). Only what a list needs of an answer is kept, never its body: [`Target::compare`] asks both again
//! for one row in full. Methods other than GET are never sent from here ([`super::compare_pick`] picks what is).

use std::cmp::Reverse;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::compare::{Asked, Comparison, Failure, compare};
use super::compare_path::Pattern;
use super::compare_pick::GET;
use super::requests::{self, Finished, Request};

/// Endpoints compared at once, and those of one app among them: an app with many endpoints isn't flooded.
pub const AT_ONCE: usize = 4;
pub const AT_ONCE_AN_APP: usize = 2;
/// One answer is slower than the other when it took at least this many times as long, and this much longer (ms): each
/// is asked once, so a smaller margin is chance.
pub const SLOWER_TIMES: f64 = 2.0;
pub const SLOWER_BY_MS: f64 = 100.0;

/// Why a comparison that ended without an answer did.
const BROKE_OFF: &str = "comparing it stopped before it was done";

/// One endpoint to compare: its request, the headers it goes with (the log has none), and its URL in this worktree
/// and in the other.
#[derive(Clone)]
pub struct Target {
    pub request: Request,
    pub headers: Vec<(String, String)>,
    pub here: String,
    pub there: String,
}

impl Target {
    /// A GET of `path` to `app`, known by these alone: what isn't in this process' log.
    pub fn get(app: &str, path: String, headers: Vec<(String, String)>, (here, there): (String, String)) -> Self {
        let served = Finished { method: GET.into(), path, ..Finished::default() };
        let request = requests::made(0, app, served, jiff::ZonedDateTime::now());
        Self { request, headers, here, there }
    }

    /// Sends it to both, one after the other, and compares their answers in full: what a row opens with. It waits for
    /// them, so not on the screen's thread.
    pub fn compare(&self, ignore: &[Pattern]) -> Result<Comparison, Failure> {
        let asked = Asked { method: self.request.method.clone(), headers: self.headers.clone(), body: None };
        compare(&asked, (&self.here, &self.there), ignore)
    }
}

/// Which worktree: this one, or the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Here,
    There,
}

/// What's kept of a comparison.
#[derive(Clone, Debug, PartialEq)]
pub struct Answers {
    /// This worktree's status and the other's, and how long each took (ms).
    pub statuses: (u16, u16),
    pub ms: (f64, f64),
    /// The differences that count (the status is one), and those that don't.
    pub counted: usize,
    pub ignored: usize,
    /// Where the first that counts is.
    pub first: Option<Arc<str>>,
    /// A body was longer than what's compared.
    pub cut: bool,
    /// Both refused who's asking (401, 403): it says nothing about the endpoint.
    pub refused: bool,
}

impl Answers {
    fn of(comparison: &Comparison) -> Self {
        let first = comparison.differences.iter().find(|difference| !difference.ignored);
        Self {
            statuses: (comparison.here.status, comparison.there.status),
            ms: (comparison.here.ms, comparison.there.ms),
            counted: comparison.counted,
            ignored: comparison.ignored,
            first: first.map(|difference| difference.at.as_str().into()),
            cut: comparison.cut(),
            refused: comparison.both_refused(),
        }
    }

    /// Which one was slower by a real margin, if one was.
    pub fn slower(&self) -> Option<Side> {
        let real = |slow: f64, fast: f64| slow >= fast * SLOWER_TIMES && slow - fast >= SLOWER_BY_MS;
        let (here, there) = self.ms;
        if real(here, there) {
            return Some(Side::Here);
        }
        real(there, here).then_some(Side::There)
    }

    fn rank(&self) -> Rank {
        if self.statuses.0 != self.statuses.1 {
            return Rank::Status;
        }
        if self.counted > 0 {
            return Rank::Differs;
        }
        if self.refused {
            return Rank::Refused;
        }
        match self.slower() {
            Some(Side::Here) => Rank::Slower,
            Some(Side::There) => Rank::Faster,
            None if self.cut => Rank::Unsure,
            None => Rank::Same,
        }
    }

    /// Its place among those of its rank: the higher the worse.
    fn weight(&self) -> f64 {
        match self.rank() {
            Rank::Status => f64::from(self.statuses.0),
            Rank::Differs => self.counted as f64,
            Rank::Slower | Rank::Faster => (self.ms.0 - self.ms.1).abs(),
            _ => 0.0,
        }
    }
}

/// How one request's two answers rank, as an endpoint's do among all of them.
pub fn rank(comparison: &Comparison) -> Rank {
    Answers::of(comparison).rank()
}

/// Which of one request's two answers was slower, by the same margin as there.
pub fn slower(comparison: &Comparison) -> Option<Side> {
    Answers::of(comparison).slower()
}

/// How an endpoint compares, the worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// Another status.
    Status,
    /// One of the apps didn't answer.
    Failed,
    Differs,
    /// The same answer, slower here.
    Slower,
    /// The same answer, slower there: often only its first request since that app started.
    Faster,
    /// No difference in what was compared of answers too long to compare whole.
    Unsure,
    /// Both refused who's asking, the same way.
    Refused,
    Same,
}

/// How far an endpoint is.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Waiting,
    Asking,
    Done(Answers),
    /// Which app didn't answer: this worktree's, unless its status is in it.
    Failed(Arc<Failure>),
}

/// An endpoint and how far it is; cheap to copy.
#[derive(Clone)]
pub struct Row {
    pub target: Arc<Target>,
    pub state: State,
}

impl Row {
    /// How it compares, once it's done.
    pub fn rank(&self) -> Option<Rank> {
        match &self.state {
            State::Waiting | State::Asking => None,
            State::Done(answers) => Some(answers.rank()),
            State::Failed(_) => Some(Rank::Failed),
        }
    }

    fn weight(&self) -> f64 {
        if let State::Done(answers) = &self.state { answers.weight() } else { 0.0 }
    }
}

/// Why it's over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// Every endpoint was compared, or failed.
    Complete,
    Stopped,
}

/// Every endpoint as it is now, in the order they were given.
#[derive(Clone)]
pub struct Snapshot {
    pub rows: Vec<Row>,
    /// Since it started, until it ended.
    pub elapsed: Duration,
    pub ending: Option<Ending>,
}

impl Snapshot {
    /// Those done or failed.
    pub fn finished(&self) -> usize {
        self.rows.iter().filter(|row| row.rank().is_some()).count()
    }

    /// Those being asked.
    pub fn asking(&self) -> usize {
        self.rows.iter().filter(|row| row.state == State::Asking).count()
    }

    /// The rows' places, worst first; those not compared yet come last, as they were given.
    pub fn ranked(&self) -> Vec<usize> {
        let mut places: Vec<usize> = (0..self.rows.len()).collect();
        let worst = |place: &usize| {
            let row = &self.rows[*place];
            (row.rank().is_none(), row.rank(), Reverse(row.weight().round() as u64))
        };
        places.sort_by_cached_key(worst);
        places
    }
}

/// The endpoints being compared, or compared. Dropping it stops it.
pub struct CompareAll {
    shared: Arc<Shared>,
}

impl CompareAll {
    /// Starts comparing `targets` in the background, in their order; `ignore` is the profile's `compareIgnore`.
    pub fn start(targets: Vec<Target>, ignore: Vec<Pattern>) -> Result<Self, String> {
        if targets.is_empty() {
            return Err("no GET endpoint to compare: they come from the requests the apps served in this run".into());
        }
        if let Some(other) = targets.iter().find(|target| target.request.method != GET) {
            return Err(format!("{} {} isn't a GET: compare it alone", other.request.method, other.request.path));
        }
        let workers = AT_ONCE.min(targets.len());
        let rows = targets.into_iter().map(|target| Row { target: Arc::new(target), state: State::Waiting }).collect();
        let board = Board { rows, started: Instant::now(), ended: None };
        let all = Self { shared: Arc::new(Shared { ignore, board: Mutex::new(board), changed: Condvar::new() }) };
        for place in 0..workers {
            let shared = Arc::clone(&all.shared);
            std::thread::Builder::new()
                .name(format!("compare {place}"))
                .spawn(move || shared.work())
                .map_err(|error| format!("comparing couldn't start: {error}"))?;
        }
        Ok(all)
    }

    /// Stops it: no other endpoint is sent. Those being asked count as not compared; their answers are dropped.
    pub fn stop(&self) {
        self.shared.board().stop(Instant::now());
        self.shared.changed.notify_all();
    }

    /// Every endpoint as it is now: cheap enough for every frame.
    pub fn snapshot(&self) -> Snapshot {
        let board = self.shared.board();
        let until = board.ended.map_or_else(Instant::now, |(_, at)| at);
        let elapsed = until.saturating_duration_since(board.started);
        Snapshot { rows: board.rows.clone(), elapsed, ending: board.ended.map(|(ending, _)| ending) }
    }

    /// Whether it's over, and how.
    pub fn ended(&self) -> Option<Ending> {
        self.shared.board().ended.map(|(ending, _)| ending)
    }

    /// Waits for its end, no longer than `most`: whether it's over.
    pub fn wait(&self, most: Duration) -> bool {
        let going = |board: &mut Board| board.ended.is_none();
        let waited = self.shared.changed.wait_timeout_while(self.shared.board(), most, going);
        waited.unwrap_or_else(PoisonError::into_inner).0.ended.is_some()
    }
}

impl Drop for CompareAll {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The rows, as the workers fill them.
struct Board {
    rows: Vec<Row>,
    started: Instant,
    ended: Option<(Ending, Instant)>,
}

impl Board {
    /// The first row waiting whose app has room for one more.
    fn next(&self) -> Option<usize> {
        let asking = |app: &str| {
            let same = |row: &&Row| row.state == State::Asking && row.target.request.app == app;
            self.rows.iter().filter(same).count()
        };
        let free = |row: &Row| row.state == State::Waiting && asking(&row.target.request.app) < AT_ONCE_AN_APP;
        self.rows.iter().position(free)
    }

    /// Row `place` is done, unless it's over already.
    fn finish(&mut self, place: usize, state: State, now: Instant) {
        if self.ended.is_some() || self.rows[place].state != State::Asking {
            return;
        }
        self.rows[place].state = state;
        if self.rows.iter().all(|row| row.rank().is_some()) {
            self.ended = Some((Ending::Complete, now));
        }
    }

    fn stop(&mut self, now: Instant) {
        if self.ended.is_some() {
            return;
        }
        self.ended = Some((Ending::Stopped, now));
        for row in self.rows.iter_mut().filter(|row| row.state == State::Asking) {
            row.state = State::Waiting;
        }
    }
}

/// What the workers share.
struct Shared {
    ignore: Vec<Pattern>,
    board: Mutex<Board>,
    /// Told when a row is done and when it's over.
    changed: Condvar,
}

/// A row a worker asks for: failed when the worker ends without its answers.
struct Asking<'a>(&'a Shared, usize);

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.0.finish(self.1, State::Failed(Arc::new(Failure { here: None, why: BROKE_OFF.into() })));
    }
}

impl Shared {
    fn board(&self) -> MutexGuard<'_, Board> {
        self.board.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A worker: one row after another until none waits.
    fn work(&self) {
        while let Some((place, target)) = self.take() {
            let _asking = Asking(self, place);
            let state = match target.compare(&self.ignore) {
                Ok(comparison) => State::Done(Answers::of(&comparison)),
                Err(failure) => State::Failed(Arc::new(failure)),
            };
            self.finish(place, state);
        }
    }

    /// The next row to ask for, once its app has room; none when no row waits or it's over.
    fn take(&self) -> Option<(usize, Arc<Target>)> {
        let mut board = self.board();
        loop {
            if board.ended.is_some() || !board.rows.iter().any(|row| row.state == State::Waiting) {
                return None;
            }
            if let Some(place) = board.next() {
                board.rows[place].state = State::Asking;
                return Some((place, Arc::clone(&board.rows[place].target)));
            }
            board = self.changed.wait(board).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn finish(&self, place: usize, state: State) {
        self.board().finish(place, state, Instant::now());
        self.changed.notify_all();
    }
}

#[cfg(test)]
#[path = "compare_all_tests.rs"]
mod tests;
