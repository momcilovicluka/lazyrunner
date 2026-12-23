//! A burst's figures (#121): its workers tell the [`Tally`] what they send and what comes back, and the [`Figures`]
//! are what it adds up to at a moment. The times are kept in order as they come, so the percentiles are exact and
//! cost nothing to read.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::burst::{Length, MAX_DURATION, Settings};

/// The time one point of the chart covers, and how many of them the recent rate is over: a second.
pub const SLICE: Duration = Duration::from_millis(250);
const RECENT: usize = 4;
/// From this status on a request failed.
const FAILED: u16 = 400;

/// The histogram's edges in ms: each bucket goes up to its own, and one more takes what's slower than the last.
const EDGES: [f64; 25] = [
    0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0, 30.0, 50.0, 70.0, 100.0, 150.0, 200.0, 300.0, 500.0, 700.0, 1000.0,
    1500.0, 2000.0, 3000.0, 5000.0, 10_000.0, 20_000.0,
];
pub const BUCKETS: usize = EDGES.len() + 1;

/// Why a request had no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    /// Nothing listened, or it took no more connections.
    NoConnection,
    /// The connection ended before the answer did.
    CutOff,
    TimedOut,
    Tls,
    Other,
}

impl Failure {
    /// It in words.
    pub fn title(self) -> &'static str {
        match self {
            Self::NoConnection => "no connection",
            Self::CutOff => "cut off",
            Self::TimedOut => "timed out",
            Self::Tls => "TLS",
            Self::Other => "failed",
        }
    }
}

/// How a burst ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// It did what it was asked for.
    Complete,
    Stopped,
    /// It reached the longest a burst may last before it sent all it was to.
    TimeLimit,
    /// It reached the most requests a burst may send before its time was up.
    RequestLimit,
}

/// What came of one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Answered(u16),
    /// No answer: the kind of failure, and the error's own words.
    Failed(Failure, String),
}

impl Outcome {
    fn is_error(&self) -> bool {
        match self {
            Self::Answered(status) => *status >= FAILED,
            Self::Failed(..) => true,
        }
    }
}

/// The answers' times, in ms.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Latency {
    pub avg: f64,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
    pub max: f64,
}

/// A bar of the histogram: the answers that took over `from` ms, up to `to` (none for the last one).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bucket {
    pub from: f64,
    pub to: Option<f64>,
    pub count: usize,
}

/// The bucket a time falls in.
pub fn bucket(ms: f64) -> usize {
    EDGES.partition_point(|edge| *edge < ms)
}

/// What came back in one [`SLICE`] of the burst: the answers, and the errors (some of them answers too).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slice {
    pub answered: usize,
    pub errors: usize,
}

/// One of the requests at once: a worker's lane.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lane {
    /// How long its request has been in flight, when one is; as it was at the end, once the burst is over.
    pub flying: Option<Duration>,
    /// The requests that came back, and what came of the last one.
    pub done: usize,
    pub last: Option<Outcome>,
}

/// The app's CPU (% of the machine) and memory (MB), so long after the burst's start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub after: Duration,
    pub cpu: f32,
    pub memory: f32,
}

/// A burst at a moment. `sent` is always `done`, `in_flight` and `given_up` together.
#[derive(Clone, Debug, PartialEq)]
pub struct Figures {
    pub elapsed: Duration,
    /// None while it runs.
    pub ending: Option<Ending>,
    pub sent: usize,
    /// Those that came back, answered or failed.
    pub done: usize,
    pub in_flight: usize,
    /// Those still in flight when the burst ended.
    pub given_up: usize,
    /// Answers a second: over the whole burst, and over the last second.
    pub rate: f64,
    pub recent_rate: f64,
    /// None until something is answered.
    pub latency: Option<Latency>,
    /// The answers by status, and the requests without one by why.
    pub statuses: BTreeMap<u16, usize>,
    pub failures: BTreeMap<Failure, usize>,
    /// The first failure's own words.
    pub first_failure: Option<String>,
    /// Statuses from 400 on, and failures.
    pub errors: usize,
    pub histogram: Vec<Bucket>,
    /// The burst so far, oldest first; the last one is still filling.
    pub slices: Vec<Slice>,
    pub lanes: Vec<Lane>,
    pub samples: Vec<Sample>,
}

/// A worker's lane as the tally keeps it.
#[derive(Clone, Debug, Default)]
struct Track {
    since: Option<Instant>,
    done: usize,
    last: Option<Outcome>,
}

/// What the workers did so far.
#[derive(Debug)]
pub(super) struct Tally {
    settings: Settings,
    started: Option<Instant>,
    ended: Option<(Instant, Ending)>,
    working: usize,
    sent: usize,
    done: usize,
    /// The answers' times in ms, the quickest first, and their sum.
    times: Vec<f64>,
    total_ms: f64,
    buckets: [usize; BUCKETS],
    statuses: BTreeMap<u16, usize>,
    failures: BTreeMap<Failure, usize>,
    first_failure: Option<String>,
    errors: usize,
    slices: Vec<Slice>,
    tracks: Vec<Track>,
    samples: Vec<Sample>,
}

impl Tally {
    pub fn new(settings: Settings, workers: usize) -> Self {
        Self {
            settings,
            started: None,
            ended: None,
            working: workers,
            sent: 0,
            done: 0,
            times: Vec::new(),
            total_ms: 0.0,
            buckets: [0; BUCKETS],
            statuses: BTreeMap::new(),
            failures: BTreeMap::new(),
            first_failure: None,
            errors: 0,
            slices: Vec::new(),
            tracks: vec![Track::default(); workers],
            samples: Vec::new(),
        }
    }

    /// The burst's start: when its first worker was ready.
    pub fn open(&mut self, now: Instant) -> Instant {
        *self.started.get_or_insert(now)
    }

    pub fn ending(&self) -> Option<Ending> {
        self.ended.map(|(_, ending)| ending)
    }

    /// Whether it has no more requests to send.
    pub fn spent(&self) -> bool {
        self.ended.is_some() || self.sent >= self.settings.most_requests()
    }

    /// The next request for the worker at `place`, when there's one: how long is left until every burst's end.
    pub fn take(&mut self, place: usize, now: Instant) -> Option<Duration> {
        let elapsed = self.elapsed(now);
        if self.spent() || elapsed >= self.settings.sending_for() {
            return None;
        }
        self.sent += 1;
        self.tracks[place].since = Some(now);
        Some(MAX_DURATION.saturating_sub(elapsed))
    }

    /// What came of the request the worker at `place` had in flight. After the burst's end, nothing.
    pub fn record(&mut self, place: usize, outcome: Outcome, ms: f64, now: Instant) {
        if self.ended.is_some() {
            return;
        }
        let error = outcome.is_error();
        let slice = self.slice(now);
        slice.errors += usize::from(error);
        slice.answered += usize::from(matches!(outcome, Outcome::Answered(_)));
        self.done += 1;
        self.errors += usize::from(error);
        match &outcome {
            Outcome::Answered(status) => {
                *self.statuses.entry(*status).or_default() += 1;
                self.times.insert(self.times.partition_point(|time| *time <= ms), ms);
                self.total_ms += ms;
                self.buckets[bucket(ms)] += 1;
            }
            Outcome::Failed(failure, why) => {
                *self.failures.entry(*failure).or_default() += 1;
                self.first_failure.get_or_insert_with(|| why.clone());
            }
        }
        let track = &mut self.tracks[place];
        *track = Track { since: None, done: track.done + 1, last: Some(outcome) };
    }

    pub fn sample(&mut self, cpu: f32, memory: f32, now: Instant) {
        if self.ended.is_none() {
            self.samples.push(Sample { after: self.elapsed(now), cpu, memory });
        }
    }

    pub fn stop(&mut self, now: Instant) {
        self.ended.get_or_insert((now, Ending::Stopped));
    }

    /// A worker is done; with the last one, so is the burst.
    pub fn leave(&mut self, now: Instant) {
        self.working = self.working.saturating_sub(1);
        if self.working > 0 || self.ended.is_some() {
            return;
        }
        let ending = match self.settings.length {
            Length::Requests(count) if self.done < count => Ending::TimeLimit,
            Length::Seconds(time) if self.spent() && self.elapsed(now) < time => Ending::RequestLimit,
            Length::Requests(_) | Length::Seconds(_) => Ending::Complete,
        };
        self.ended = Some((now, ending));
    }

    /// How long it has gone on, or did.
    fn elapsed(&self, now: Instant) -> Duration {
        let now = self.ended.map_or(now, |(ended, _)| ended);
        self.started.map_or(Duration::ZERO, |started| now.saturating_duration_since(started))
    }

    /// The slice a moment falls in, those before it filled in.
    fn slice(&mut self, now: Instant) -> &mut Slice {
        let place = slice_place(self.elapsed(now));
        if self.slices.len() <= place {
            self.slices.resize(place + 1, Slice::default());
        }
        &mut self.slices[place]
    }

    pub fn figures(&self, now: Instant) -> Figures {
        let elapsed = self.elapsed(now);
        let flying = self.tracks.iter().filter(|track| track.since.is_some()).count();
        let ending = self.ending();
        let (in_flight, given_up) = if ending.is_some() { (0, flying) } else { (flying, 0) };
        let mut slices = self.slices.clone();
        slices.resize(slices.len().max(slice_place(elapsed) + 1), Slice::default());
        let rate = per_second(self.times.len(), elapsed);
        Figures {
            elapsed,
            ending,
            sent: self.sent,
            done: self.done,
            in_flight,
            given_up,
            rate,
            recent_rate: recent_rate(&slices).unwrap_or(rate),
            latency: self.latency(),
            statuses: self.statuses.clone(),
            failures: self.failures.clone(),
            first_failure: self.first_failure.clone(),
            errors: self.errors,
            histogram: self.histogram(),
            slices,
            lanes: self.tracks.iter().map(|track| self.lane(track, now)).collect(),
            samples: self.samples.clone(),
        }
    }

    /// The percentiles as the endpoints tab takes them.
    fn latency(&self) -> Option<Latency> {
        let count = self.times.len();
        let max = *self.times.last()?;
        let percentile = |share: f64| self.times[((count as f64 * share).floor() as usize).min(count - 1)];
        Some(Latency {
            avg: self.total_ms / count as f64,
            p50: percentile(0.5),
            p95: percentile(0.95),
            p99: percentile(0.99),
            max,
        })
    }

    fn histogram(&self) -> Vec<Bucket> {
        let edge = |place: usize| EDGES.get(place).copied();
        let bucket = |(place, count): (usize, &usize)| Bucket {
            from: place.checked_sub(1).and_then(edge).unwrap_or_default(),
            to: edge(place),
            count: *count,
        };
        self.buckets.iter().enumerate().map(bucket).collect()
    }

    fn lane(&self, track: &Track, now: Instant) -> Lane {
        let now = self.ended.map_or(now, |(ended, _)| ended);
        Lane {
            flying: track.since.map(|since| now.saturating_duration_since(since)),
            done: track.done,
            last: track.last.clone(),
        }
    }
}

fn slice_place(elapsed: Duration) -> usize {
    (elapsed.as_millis() / SLICE.as_millis()) as usize
}

fn per_second(count: usize, time: Duration) -> f64 {
    if time.is_zero() { 0.0 } else { count as f64 / time.as_secs_f64() }
}

/// The answers a second over the newest slices that are full; none before the first is.
fn recent_rate(slices: &[Slice]) -> Option<f64> {
    let full = &slices[..slices.len().saturating_sub(1)];
    let recent = &full[full.len().saturating_sub(RECENT)..];
    let time = SLICE * u32::try_from(recent.len()).ok()?;
    (!recent.is_empty()).then(|| per_second(recent.iter().map(|slice| slice.answered).sum(), time))
}

#[cfg(test)]
#[path = "burst_figures_tests.rs"]
mod tests;
