//! What came of a burst (#121), to keep as an endpoint's last one or its baseline, and two of them compared: what got
//! better or worse, by how much, and the verdict in one line.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::burst::{Settings, Target};
use super::burst_figures::{Bucket, Ending, Failure, Figures, Latency, Sample};
use super::requests;

/// A change within this share of what it was is noise.
const NOISE: f64 = 0.05;
/// And so is one this small, whatever its share: in ms, points of the errors' share, points of CPU, MB.
const NOISE_MS: f64 = 1.0;
const NOISE_ERRORS: f64 = 1.0;
const NOISE_CPU: f64 = 2.0;
const NOISE_MEMORY: f64 = 10.0;
/// Under this many, ms and percents are said to a tenth.
const FEW: f64 = 10.0;

/// The app's CPU (% of the machine) and memory (MB) during a burst.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Load {
    pub cpu: f64,
    pub cpu_max: f64,
    pub memory: f64,
    pub memory_max: f64,
}

impl Load {
    fn of(samples: &[Sample]) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        let average = |value: fn(&Sample) -> f32| {
            samples.iter().map(|sample| f64::from(value(sample))).sum::<f64>() / samples.len() as f64
        };
        let most =
            |value: fn(&Sample) -> f32| samples.iter().map(|sample| f64::from(value(sample))).fold(0.0, f64::max);
        Some(Self {
            cpu: average(|sample| sample.cpu),
            cpu_max: most(|sample| sample.cpu),
            memory: average(|sample| sample.memory),
            memory_max: most(|sample| sample.memory),
        })
    }
}

/// What came of a burst. It keeps the endpoint, not the request: no query, header or body, which can hold secrets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    /// When it started, in ms since the epoch.
    pub at: i64,
    pub method: String,
    pub endpoint: String,
    pub settings: Settings,
    pub ending: Ending,
    pub elapsed_ms: f64,
    pub sent: usize,
    pub done: usize,
    pub given_up: usize,
    /// Statuses from 400 on, and requests without an answer.
    pub errors: usize,
    /// Answers a second.
    pub rate: f64,
    /// None when nothing was answered.
    pub latency: Option<Latency>,
    pub statuses: BTreeMap<u16, usize>,
    pub failures: BTreeMap<Failure, usize>,
    pub first_failure: Option<String>,
    pub histogram: Vec<Bucket>,
    /// None when nobody measured the app.
    pub load: Option<Load>,
}

impl Summary {
    pub(super) fn new(
        target: &Target,
        settings: Settings,
        at: jiff::Timestamp,
        ending: Ending,
        figures: Figures,
    ) -> Self {
        Self {
            at: at.as_millisecond(),
            method: target.method.clone(),
            endpoint: endpoint(&target.url),
            settings,
            ending,
            elapsed_ms: figures.elapsed.as_secs_f64() * 1000.0,
            sent: figures.sent,
            done: figures.done,
            given_up: figures.given_up,
            errors: figures.errors,
            rate: figures.rate,
            latency: figures.latency,
            statuses: figures.statuses,
            failures: figures.failures,
            first_failure: figures.first_failure,
            histogram: figures.histogram,
            load: Load::of(&figures.samples),
        }
    }

    /// The share of the requests that failed, in %.
    pub fn error_share(&self) -> f64 {
        self.errors as f64 / self.done.max(1) as f64 * 100.0
    }
}

/// The endpoint a URL is at, without its host: the same in every worktree, whatever its ports.
fn endpoint(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let path = rest.find(['/', '?']).map_or("/", |at| &rest[at..]);
    match requests::endpoint(path) {
        path if path.is_empty() => "/".into(),
        path => path,
    }
}

/// What two bursts are compared by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    P50,
    P95,
    P99,
    Max,
    Rate,
    Errors,
    Cpu,
    Memory,
}

impl Measure {
    pub const ALL: [Self; 8] =
        [Self::P50, Self::P95, Self::P99, Self::Max, Self::Rate, Self::Errors, Self::Cpu, Self::Memory];

    pub fn title(self) -> &'static str {
        match self {
            Self::P50 => "p50 ms",
            Self::P95 => "p95 ms",
            Self::P99 => "p99 ms",
            Self::Max => "max ms",
            Self::Rate => "requests/s",
            Self::Errors => "errors %",
            Self::Cpu => "CPU %",
            Self::Memory => "memory MB",
        }
    }

    /// Its value in a burst, when it has one.
    fn of(self, summary: &Summary) -> Option<f64> {
        let latency = |value: fn(&Latency) -> f64| summary.latency.as_ref().map(value);
        match self {
            Self::P50 => latency(|latency| latency.p50),
            Self::P95 => latency(|latency| latency.p95),
            Self::P99 => latency(|latency| latency.p99),
            Self::Max => latency(|latency| latency.max),
            Self::Rate => Some(summary.rate),
            Self::Errors => (summary.done > 0).then(|| summary.error_share()),
            Self::Cpu => summary.load.map(|load| load.cpu),
            Self::Memory => summary.load.map(|load| load.memory),
        }
    }

    /// The least change that isn't noise, whatever its share.
    fn least(self) -> f64 {
        match self {
            Self::P50 | Self::P95 | Self::P99 | Self::Max => NOISE_MS,
            Self::Rate => 0.0,
            Self::Errors => NOISE_ERRORS,
            Self::Cpu => NOISE_CPU,
            Self::Memory => NOISE_MEMORY,
        }
    }

    fn verdict(self, before: f64, after: f64) -> Verdict {
        let change = after - before;
        let first_or_last_error = self == Self::Errors && (before == 0.0) != (after == 0.0);
        if !first_or_last_error && change.abs() <= self.least().max(before * NOISE) {
            return Verdict::Same;
        }
        let more_is_better = self == Self::Rate;
        if (change > 0.0) == more_is_better { Verdict::Better } else { Verdict::Worse }
    }
}

/// How a burst did against another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Better,
    Worse,
    /// The same, within noise.
    Same,
}

/// One measure in both bursts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Change {
    pub measure: Measure,
    pub before: f64,
    pub after: f64,
    /// The change in % of what it was: under 0 when it went down, none from 0.
    pub percent: Option<f64>,
    pub verdict: Verdict,
}

/// A burst against an earlier one, or another worktree's.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Comparison {
    /// The errors' verdict when their share changed - an app that fails is quick to answer - and else the p95's; none
    /// when either burst had no answer.
    pub verdict: Option<Verdict>,
    /// Whether both ran with the same settings to their end: otherwise they say less about each other.
    pub alike: bool,
    /// What both have, in [`Measure::ALL`]'s order.
    pub changes: Vec<Change>,
    /// The later burst's p95, when it had an answer.
    p95: Option<f64>,
}

/// Compares a burst with the one `before` it.
pub fn compare(before: &Summary, after: &Summary) -> Comparison {
    let changes: Vec<Change> = Measure::ALL
        .into_iter()
        .filter_map(|measure| {
            let (before, after) = (measure.of(before)?, measure.of(after)?);
            let percent = (before != 0.0).then_some((after - before) / before * 100.0);
            Some(Change { measure, before, after, percent, verdict: measure.verdict(before, after) })
        })
        .collect();
    let verdict = |measure| changes.iter().find(|change| change.measure == measure).map(|change| change.verdict);
    let errors = verdict(Measure::Errors).filter(|verdict| *verdict != Verdict::Same);
    let ended = |summary: &Summary| summary.ending == Ending::Complete;
    Comparison {
        verdict: errors.or_else(|| verdict(Measure::P95)),
        alike: before.settings == after.settings && ended(before) && ended(after),
        p95: Measure::P95.of(after),
        changes,
    }
}

impl Comparison {
    pub fn change(&self, measure: Measure) -> Option<&Change> {
        self.changes.iter().find(|change| change.measure == measure)
    }

    /// The verdict in one line, `other` being what the earlier burst is called: `p95 182 ms · 12% faster than main`,
    /// and the errors when their share changed.
    pub fn line(&self, other: &str) -> String {
        let p95 = match (self.change(Measure::P95), self.p95) {
            (Some(change), _) => format!("p95 {} ms · {}", said(change.after), speed(change, other)),
            (None, Some(p95)) => format!("p95 {} ms · {other} had no answer", said(p95)),
            (None, None) => "no answer".into(),
        };
        match self.change(Measure::Errors).filter(|errors| errors.verdict != Verdict::Same) {
            Some(errors) => format!("{p95} · errors {}%, were {}%", said(errors.after), said(errors.before)),
            None => p95,
        }
    }
}

fn speed(p95: &Change, other: &str) -> String {
    let how = match p95.verdict {
        Verdict::Same => return format!("the same as {other}"),
        Verdict::Better => "faster",
        Verdict::Worse => "slower",
    };
    match p95.percent {
        Some(percent) => format!("{}% {how} than {other}", said(percent.abs())),
        None => format!("{how} than {other}"),
    }
}

/// A figure in words: whole, or to a tenth when it's small and not whole.
pub fn said(value: f64) -> String {
    let tenth = format!("{value:.1}");
    if value < FEW && !tenth.ends_with(".0") { tenth } else { format!("{value:.0}") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::burst::Length;

    fn summary(p95: f64, errors: usize) -> Summary {
        Summary {
            at: 0,
            method: "GET".into(),
            endpoint: "/api/orders".into(),
            settings: Settings::default(),
            ending: Ending::Complete,
            elapsed_ms: 1000.0,
            sent: 200,
            done: 200,
            given_up: 0,
            errors,
            rate: 200.0,
            latency: Some(Latency { avg: p95, p50: p95, p95, p99: p95, max: p95 }),
            statuses: BTreeMap::from([(200, 200 - errors), (500, errors)]),
            failures: BTreeMap::from([(Failure::TimedOut, 1)]),
            first_failure: None,
            histogram: vec![Bucket { from: 0.0, to: None, count: 200 }],
            load: None,
        }
    }

    #[test]
    fn a_quicker_burst_is_better_and_a_slower_one_worse() {
        let (main, quicker) = (summary(200.0, 0), summary(176.0, 0));
        let faster = compare(&main, &quicker);
        assert_eq!((faster.verdict, faster.alike), (Some(Verdict::Better), true));
        assert_eq!(faster.line("main"), "p95 176 ms · 12% faster than main");
        let slower = compare(&quicker, &main);
        assert_eq!(slower.verdict, Some(Verdict::Worse));
        assert_eq!(slower.line("the last burst"), "p95 200 ms · 14% slower than the last burst");
    }

    #[test]
    fn a_change_within_noise_is_none() {
        let near = compare(&summary(200.0, 0), &summary(208.0, 0));
        assert_eq!(near.verdict, Some(Verdict::Same));
        assert_eq!(near.line("main"), "p95 208 ms · the same as main");
        let quick = compare(&summary(1.0, 0), &summary(1.9, 0));
        assert_eq!(quick.verdict, Some(Verdict::Same), "under a ms, whatever its share");
        assert_eq!(quick.line("main"), "p95 1.9 ms · the same as main");
    }

    #[test]
    fn an_app_that_fails_quickly_is_worse_not_faster() {
        let failing = compare(&summary(200.0, 0), &summary(20.0, 200));
        assert_eq!(failing.verdict, Some(Verdict::Worse));
        assert_eq!(failing.line("main"), "p95 20 ms · 90% faster than main · errors 100%, were 0%");
        assert_eq!(compare(&summary(200.0, 0), &summary(200.0, 1)).verdict, Some(Verdict::Worse), "its first error");
        assert_eq!(compare(&summary(200.0, 20), &summary(200.0, 21)).verdict, Some(Verdict::Same), "one more");
    }

    #[test]
    fn more_requests_a_second_are_better_and_more_memory_is_worse() {
        let load = |memory| Some(Load { cpu: 10.0, cpu_max: 20.0, memory, memory_max: memory });
        let before = Summary { load: load(200.0), ..summary(100.0, 0) };
        let after = Summary { rate: 300.0, load: load(400.0), ..summary(100.0, 0) };
        let compared = compare(&before, &after);
        let verdict = |measure| compared.change(measure).map(|change| (change.verdict, change.percent));
        assert_eq!(verdict(Measure::Rate), Some((Verdict::Better, Some(50.0))));
        assert_eq!(verdict(Measure::Memory), Some((Verdict::Worse, Some(100.0))));
        assert_eq!(verdict(Measure::Cpu), Some((Verdict::Same, Some(0.0))));
        assert_eq!(verdict(Measure::Errors), Some((Verdict::Same, None)));
        assert_eq!(compare(&summary(1.0, 0), &after).change(Measure::Memory), None, "only one was measured");
    }

    #[test]
    fn a_burst_nothing_answered_has_no_verdict() {
        let silent = Summary { latency: None, done: 0, errors: 0, ..summary(1.0, 0) };
        let compared = compare(&silent, &summary(182.0, 0));
        assert_eq!((compared.verdict, compared.line("main")), (None, "p95 182 ms · main had no answer".into()));
        assert_eq!(compare(&summary(182.0, 0), &silent).line("main"), "no answer");
    }

    #[test]
    fn bursts_with_other_settings_or_cut_short_are_not_alike() {
        let usual = summary(100.0, 0);
        let settings = Settings { concurrency: 50, ..Settings::default() };
        assert!(!compare(&usual, &Summary { settings, ..usual.clone() }).alike);
        assert!(!compare(&usual, &Summary { ending: Ending::Stopped, ..usual.clone() }).alike);
    }

    #[test]
    fn a_summary_reads_back_as_it_was_written() {
        let ramp_up = std::time::Duration::from_millis(1500);
        let length = Length::Seconds(std::time::Duration::from_secs(10));
        let settings = Settings { length, ramp_up, ..Settings::default() };
        let kept = Summary { settings, load: Load::of(&[]), ..summary(12.5, 3) };
        let written = serde_json::to_value(&kept).unwrap();
        assert_eq!(
            written["settings"],
            serde_json::json!({"length": {"seconds": 10.0}, "concurrency": 10, "ramp_up": 1.5})
        );
        assert_eq!(written["failures"], serde_json::json!({"timed_out": 1}));
        assert_eq!(serde_json::from_str::<Summary>(&written.to_string()).unwrap(), kept);
    }

    #[test]
    fn an_endpoint_has_no_host_query_or_id() {
        assert_eq!(endpoint("http://localhost:5000/api/orders/42?token=x"), "/api/orders/{id}");
        assert_eq!(endpoint("http://localhost:5000"), "/");
        assert_eq!(endpoint("http://localhost:5000?token=x"), "/");
    }
}
