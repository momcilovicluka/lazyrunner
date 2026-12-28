//! What moves while a burst runs (#121): the histogram's bars and the percentiles' markers on springs, and each lane's
//! dot, which flies to the app, waits there for its answer and comes back in its colour. With reduced motion the bars
//! and markers are where they belong at once and nothing flies.

use std::time::{Duration, Instant};

use lazyrunner_core::run::burst_figures::{BUCKETS, Bucket, Figures, Lane, Outcome, bucket};

use super::motion::ease;

/// A request flies out, and its answer back, in this long; a slower one waits at the app.
const OUT: Duration = Duration::from_millis(120);
const BACK: Duration = Duration::from_millis(180);
/// A spring's pull and how much of its swing it loses: a bar overshoots once and settles within 150 ms, a marker
/// slides without overshooting.
const PULL: f64 = 50.0;
const BAR_DAMPING: f64 = 0.65;
const MARK_DAMPING: f64 = 1.0;
/// The longest step a spring takes at once, and the most it catches up on after a pause.
const STEP: f64 = 0.004;
const CATCH_UP: f64 = 0.25;
pub const MARKS: usize = 3;
/// How far through its bucket a time over the last edge is: that bucket has no end.
const NO_END: f64 = 0.5;

/// Where `ms` is on the histogram's scale: its bucket, and how far through it.
fn place(ms: f64, histogram: &[Bucket]) -> f64 {
    let at = bucket(ms);
    let through = histogram.get(at).and_then(|bar| Some((ms - bar.from) / (bar.to? - bar.from)));
    at as f64 + through.unwrap_or(NO_END).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    pub at: f64,
    speed: f64,
}

impl Spring {
    fn towards(self, to: f64, seconds: f64, damping: f64) -> Self {
        let mut spring = self;
        let mut left = seconds.min(CATCH_UP);
        while left > 0.0 {
            let step = left.min(STEP);
            let pull = PULL * PULL * (to - spring.at) - 2.0 * damping * PULL * spring.speed;
            let speed = spring.speed + pull * step;
            spring = Self { at: spring.at + speed * step, speed };
            left -= step;
        }
        spring
    }
}

/// A lane as last seen: the answers it had, and when the last one came.
#[derive(Clone, Debug, Default)]
struct Seen {
    done: usize,
    answered: Option<Instant>,
}

/// A dot on a lane: how far it is from lazyrunner (0) to the app (1), the answer it brings back, and how long it has
/// been out.
#[derive(Clone, Debug, PartialEq)]
pub struct Dot {
    pub at: f64,
    pub answer: Option<Outcome>,
    pub waited: Duration,
}

#[derive(Clone, Debug)]
pub struct Motion {
    stepped: Instant,
    /// Each bucket's height, of the tallest's.
    pub bars: [Spring; BUCKETS],
    /// Where p50, p95 and p99 are, in buckets; none until something is answered.
    pub marks: Option<[Spring; MARKS]>,
    /// The same, with how far through its bucket each is.
    pub places: Option<[Spring; MARKS]>,
    lanes: Vec<Seen>,
}

impl Motion {
    pub fn new(now: Instant) -> Self {
        Self { stepped: now, bars: [Spring::default(); BUCKETS], marks: None, places: None, lanes: Vec::new() }
    }

    /// A frame on: everything moves towards `figures`, or is there at once when nothing is `moving`.
    pub fn step(&mut self, figures: &Figures, now: Instant, moving: bool) {
        let seconds = now.saturating_duration_since(self.stepped).as_secs_f64();
        self.stepped = now;
        let still = |at: f64| Spring { at, speed: 0.0 };
        let tallest = figures.histogram.iter().map(|bar| bar.count).max().unwrap_or(0).max(1) as f64;
        for (bar, figure) in self.bars.iter_mut().zip(&figures.histogram) {
            let to = figure.count as f64 / tallest;
            *bar = if moving { bar.towards(to, seconds, BAR_DAMPING) } else { still(to) };
        }
        let slid = |from: Option<[Spring; MARKS]>, to: [f64; MARKS]| match from.filter(|_| moving) {
            Some(from) => std::array::from_fn(|at| from[at].towards(to[at], seconds, MARK_DAMPING)),
            None => to.map(still),
        };
        let times = figures.latency.map(|latency| [latency.p50, latency.p95, latency.p99]);
        self.marks = times.map(|times| slid(self.marks, times.map(|ms| bucket(ms) as f64)));
        self.places = times.map(|times| slid(self.places, times.map(|ms| place(ms, &figures.histogram))));
        self.lanes.resize(figures.lanes.len(), Seen::default());
        for (seen, lane) in self.lanes.iter_mut().zip(&figures.lanes) {
            if lane.done > seen.done {
                *seen = Seen { done: lane.done, answered: Some(now) };
            }
        }
    }

    /// The dots on lane `at`: the answer on its way back, and the request on its way out or waiting.
    pub fn dots(&self, at: usize, lane: &Lane, now: Instant) -> Vec<Dot> {
        let back = self.lanes.get(at).and_then(|seen| seen.answered).and_then(|answered| {
            let since = now.saturating_duration_since(answered);
            let through = since.as_secs_f64() / BACK.as_secs_f64();
            (through < 1.0).then(|| Dot { at: 1.0 - through, answer: lane.last.clone(), waited: since })
        });
        let out = lane.flying.map(|waited| Dot {
            at: ease((waited.as_secs_f64() / OUT.as_secs_f64()).min(1.0)),
            answer: None,
            waited,
        });
        back.into_iter().chain(out).collect()
    }

    /// Whether anything is still on its way to where it belongs.
    pub fn settling(&self) -> bool {
        const NEAR: f64 = 0.01;
        let limits = self.marks.iter().chain(&self.places).flatten();
        self.bars.iter().chain(limits).any(|spring| spring.speed.abs() > NEAR)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_overshoots_once_and_is_settled_after_150_ms() {
        let mut bar = Spring::default();
        let mut most: f64 = 0.0;
        for _ in 0..10 {
            bar = bar.towards(1.0, 0.015, BAR_DAMPING);
            most = most.max(bar.at);
        }
        assert!(most > 1.02 && most < 1.2, "{most}");
        assert!((bar.at - 1.0).abs() < 0.03, "{}", bar.at);
    }

    #[test]
    fn a_marker_never_goes_past_its_place() {
        let mut mark = Spring::default();
        for _ in 0..40 {
            mark = mark.towards(5.0, 0.016, MARK_DAMPING);
            assert!(mark.at <= 5.001, "{}", mark.at);
        }
        assert!((mark.at - 5.0).abs() < 0.05, "{}", mark.at);
    }

    #[test]
    fn a_time_stands_as_far_through_its_bucket_as_it_is() {
        let bar = |from: f64, to: Option<f64>| Bucket { from, to, count: 0 };
        let buckets: Vec<Bucket> =
            (0..BUCKETS).map(|at| if at == 14 { bar(150.0, Some(200.0)) } else { bar(0.0, None) }).collect();
        assert_eq!(bucket(182.0), 14, "150 to 200 ms");
        assert!((place(175.0, &buckets) - 14.5).abs() < 1e-9);
        assert!((place(200.0, &buckets) - 15.0).abs() < 1e-9, "at its end");
        assert!((place(50_000.0, &buckets) - 25.5).abs() < 1e-9, "past the last edge there's no end to go by");
    }

    #[test]
    fn a_dot_flies_out_waits_and_brings_its_answer_back() {
        let start = Instant::now();
        let mut motion = Motion::new(start);
        let lane = |flying: Option<u64>, done: usize| Lane {
            flying: flying.map(Duration::from_millis),
            done,
            last: (done > 0).then_some(Outcome::Answered(200)),
        };
        let out = motion.dots(0, &lane(Some(40), 0), start);
        assert!(out.len() == 1 && out[0].at > 0.0 && out[0].at < 1.0, "{out:?}");
        assert_eq!(motion.dots(0, &lane(Some(900), 0), start)[0].at, 1.0, "a slow one waits at the app");
        motion.lanes = vec![Seen { done: 1, answered: Some(start) }];
        let later = start + Duration::from_millis(90);
        let back = motion.dots(0, &lane(None, 1), later);
        assert_eq!((back[0].at, back[0].answer.clone()), (0.5, Some(Outcome::Answered(200))));
        assert_eq!(motion.dots(0, &lane(None, 1), start + BACK), []);
    }
}
