//! Each app's memory over its whole last run, by its age - the time since it started - for Health to draw behind this
//! run's. Kept in the project's state folder beside the peaks, in a file of its own: the run going on and the one before
//! it. A run is known by when it started, so one another lazyrunner hands over goes on where it was. A run too short
//! to say much (a crash as it started) doesn't take a longer one's place.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Controller;
use super::watch::METRICS_EVERY;

/// The curves' file in the project's state folder.
const FILE: &str = "memory-runs.json";
/// They're written at most this often (and as lazyrunner quits, or hands its apps over).
const SAVE_EVERY: Duration = Duration::from_secs(60);
/// A curve's points at most: past them each two become one, twice as long.
const MOST_POINTS: usize = 720;
/// Points missed for no longer than this are joined by a straight line; a longer gap stays one.
const JOINED: Duration = Duration::from_secs(15);
/// A run shorter than this doesn't take a longer one's place.
const LEAST_RUN: Duration = Duration::from_secs(30);

/// A run's memory over its age: a point per `step` seconds from its start, in MB; none where nothing sampled it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Curve {
    /// When the run started, in milliseconds since 1970.
    started: u64,
    step: f64,
    mb: Vec<Option<f32>>,
    /// The samples in the last point so far.
    #[serde(skip)]
    in_last: u32,
}

impl Curve {
    fn new(started: u64) -> Self {
        Self { started, step: METRICS_EVERY.as_secs_f64(), mb: Vec::new(), in_last: 0 }
    }

    /// Whether a file's curve can be one: its step is a time, and it isn't endless.
    fn is_sound(&self) -> bool {
        self.step.is_finite() && self.step >= METRICS_EVERY.as_secs_f64() && self.mb.len() <= MOST_POINTS
    }

    /// How long it was sampled for, in seconds.
    fn seconds(&self) -> f64 {
        self.mb.iter().flatten().count() as f64 * self.step
    }

    /// A sample `age` seconds into the run: its point's, or its share of the point's average.
    fn add(&mut self, age: f64, mb: f32) {
        while (age / self.step) as usize >= MOST_POINTS {
            self.halve();
        }
        let at = (age / self.step) as usize;
        if at < self.mb.len() {
            let Some(last) = self.mb.last_mut().filter(|_| self.in_last > 0) else { return };
            let count = self.in_last as f32;
            *last = Some(last.map_or(mb, |before| (before * count + mb) / (count + 1.0)));
            self.in_last += 1;
            return;
        }
        self.mb.extend(self.missed(at, mb));
        self.mb.push(Some(mb));
        self.in_last = 1;
    }

    /// The points missed before the one at `at`: a straight line to `mb` when there are few.
    fn missed(&self, at: usize, mb: f32) -> Vec<Option<f32>> {
        let gap = at - self.mb.len();
        let from = self.mb.last().copied().flatten().filter(|_| gap as f64 * self.step <= JOINED.as_secs_f64());
        let along = |step: usize| from.map(|from| from + (mb - from) * step as f32 / (gap + 1) as f32);
        (1..=gap).map(along).collect()
    }

    /// Each two points become one, their average, twice as long.
    fn halve(&mut self) {
        let average = |pair: &[Option<f32>]| {
            let known: Vec<f32> = pair.iter().copied().flatten().collect();
            (!known.is_empty()).then(|| known.iter().sum::<f32>() / known.len() as f32)
        };
        self.mb = self.mb.chunks(2).map(average).collect();
        self.step *= 2.0;
    }

    /// The memory `age` seconds into the run, between the points' middles; none past its end or where it wasn't sampled.
    fn at(&self, age: f64) -> Option<f32> {
        if age < 0.0 {
            return None;
        }
        let here = self.mb.get((age / self.step) as usize).copied().flatten()?;
        let along = (age / self.step - 0.5).max(0.0);
        let point = |at: usize| self.mb.get(at).copied().flatten().unwrap_or(here);
        let (before, after) = (point(along as usize), point(along as usize + 1));
        Some(before + (after - before) * along.fract() as f32)
    }

    fn json(&self) -> Value {
        let mb: Vec<Option<f32>> = self.mb.iter().map(|mb| mb.map(f32::round)).collect();
        json!({ "started": self.started, "step": self.step, "mb": mb })
    }
}

/// An app's run going on - since when, and the age of its newest sample - and the one before it.
#[derive(Clone, Debug)]
struct Runs {
    run: Instant,
    age: f64,
    now: Curve,
    last: Option<Curve>,
    changed: bool,
}

impl Runs {
    /// The run `now` was, over: the last one, unless it was too short to take a longer one's place.
    fn ended(now: Curve, last: Option<Curve>) -> Option<Curve> {
        let seconds = now.seconds();
        match last {
            Some(last) if seconds < LEAST_RUN.as_secs_f64() && seconds < last.seconds() => Some(last),
            _ => Some(now),
        }
    }
}

/// Each app's memory over its run and its last one, of those sampled in this session.
pub struct Curves {
    file: PathBuf,
    apps: HashMap<String, Runs>,
    saved: Option<Instant>,
}

impl Curves {
    pub(super) fn new(state_dir: &Path) -> Self {
        Self { file: state_dir.join(FILE), apps: HashMap::new(), saved: None }
    }

    /// What's kept of app `key`: its run when it was written, and the one before that.
    fn kept(&self, key: &str) -> (Option<Curve>, Option<Curve>) {
        let kept = crate::json::read(&self.file).unwrap_or_default();
        let curve = |which: &str| {
            let curve: Option<Curve> = serde_json::from_value(kept[key][which].clone()).ok();
            curve.filter(Curve::is_sound)
        };
        (curve("now"), curve("last"))
    }

    /// App `key`'s run that started `run`, `started` by the clock on the wall: the one going on, else a new one after
    /// the one before - or one another lazyrunner sampled until it handed it over.
    fn of(&mut self, key: &str, run: Instant, started: u64) -> &mut Runs {
        if self.apps.get(key).is_none_or(|runs| runs.run != run) {
            let (before, last) = match self.apps.remove(key) {
                Some(runs) => (Some(runs.now), runs.last),
                None => self.kept(key),
            };
            let (now, last) = match before {
                Some(now) if now.started == started => (now, last),
                Some(ended) => (Curve::new(started), Runs::ended(ended, last)),
                None => (Curve::new(started), last),
            };
            self.apps.insert(key.to_string(), Runs { run, age: 0.0, now, last, changed: false });
        }
        self.apps.get_mut(key).expect("put in above")
    }

    fn save(&mut self) {
        let changed: Vec<(String, Value)> = self
            .apps
            .iter()
            .filter(|(_, runs)| runs.changed)
            .map(|(key, runs)| {
                let last = runs.last.as_ref().map(Curve::json);
                (key.clone(), json!({ "now": runs.now.json(), "last": last }))
            })
            .collect();
        if changed.is_empty() {
            return;
        }
        self.apps.values_mut().for_each(|runs| runs.changed = false);
        let _ = crate::config::update_state(&self.file, move |value| {
            if !value.is_object() {
                *value = json!({});
            }
            for (key, runs) in changed {
                value[key] = runs;
            }
        });
    }
}

impl Controller {
    /// The samples just taken, into their apps' runs. An adopted app's isn't one: when it started isn't known.
    pub(super) fn note_memory_curves(&mut self, samples: &[(String, Instant, f32)]) {
        let now = (self.now)();
        for (key, run, mb) in samples {
            let Some(state) = self.state(key).filter(|state| state.external.is_none()) else { continue };
            let wall = state.started_wall.unwrap_or_else(SystemTime::now);
            let started = wall.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
            let age = now.saturating_duration_since(*run).as_secs_f64();
            let runs = self.memory_curves.of(key, *run, u64::try_from(started).unwrap_or_default());
            runs.now.add(age, *mb);
            (runs.age, runs.changed) = (age, true);
        }
        let is_due = |saved: Instant| now.saturating_duration_since(saved) >= SAVE_EVERY;
        if !samples.is_empty() && self.memory_curves.saved.is_none_or(is_due) {
            self.memory_curves.saved = Some(now);
            self.save_memory_curves();
        }
    }

    /// For tests: app `key`'s last run as if it was sampled as `mb` says, this one `age` old.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn pretend_last_run(&mut self, key: &str, mb: &[f32], age: Duration) {
        let Some(run) = self.state(key).and_then(|state| state.started_at) else { return };
        let mb = mb.iter().copied().map(Some).collect();
        let runs = self.memory_curves.of(key, run, 1);
        (runs.age, runs.last) = (age.as_secs_f64(), Some(Curve { mb, ..Curve::new(0) }));
    }

    pub(super) fn save_memory_curves(&mut self) {
        self.memory_curves.save();
    }

    /// App `index`'s memory in its last run at the age it had at each of its [`AppState::memory_history`]'s samples, in
    /// MB; none where that run was over, or nothing sampled it - and none at all without a last run to compare with.
    ///
    /// [`AppState::memory_history`]: crate::run::app::AppState::memory_history
    pub fn last_run_memory(&self, index: usize) -> Vec<Option<f32>> {
        let state = &self.states[index];
        let runs = self.memory_curves.apps.get(&state.key).filter(|runs| state.started_at == Some(runs.run));
        let Some((age, last)) = runs.and_then(|runs| Some((runs.age, runs.last.as_ref()?))) else { return Vec::new() };
        let step = METRICS_EVERY.as_secs_f64();
        let line: Vec<Option<f32>> =
            (0..state.memory_history.len()).rev().map(|back| last.at(age - back as f64 * step)).collect();
        if line.iter().any(Option::is_some) { line } else { Vec::new() }
    }
}

#[cfg(test)]
#[path = "memory_curve_tests.rs"]
mod tests;
