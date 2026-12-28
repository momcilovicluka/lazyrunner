//! Each endpoint's times over the last minutes against its own median then: how far each stretch's p95 stood from it,
//! and whether the endpoint is where it usually is, drifts, or is out of phase now. The reference is that window's own
//! median - nothing is stored, and it moves on with the window.

use std::collections::HashMap;

use super::compare_all::{SLOWER_BY_MS, SLOWER_TIMES};
use super::heatmap::{Cell, Grid, Row, Sort, Span};
use super::requests::{Request, Times};

/// The window: this many stretches of this many seconds, ten minutes in all.
pub const STRETCHES: usize = 20;
pub const STRETCH_SECONDS: i64 = 30;
/// An endpoint with fewer requests with a time in the window has no median to go by.
pub const LEAST: usize = 5;
/// This many slow requests at least make an endpoint drift or go out of phase: one or two are chance, or a cold start.
pub const FEWEST: usize = 3;
/// How it does now is told from the latest stretches with a time, this many at most.
const LATEST: usize = 4;
/// It drifts from this many times its median, as an answer counts as slower than another, and is out of phase from
/// twice that; closer to it than [`SLOWER_BY_MS`] a time is never either.
pub const DRIFT_TIMES: f64 = SLOWER_TIMES;
pub const OUT_TIMES: f64 = DRIFT_TIMES * 2.0;

/// How far a time stands from the endpoint's median, the nearest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Lock,
    Drift,
    Out,
}

impl State {
    fn of(ms: f64, median: f64) -> Self {
        if ms - median < SLOWER_BY_MS || ms < median * DRIFT_TIMES {
            Self::Lock
        } else if ms < median * OUT_TIMES {
            Self::Drift
        } else {
            Self::Out
        }
    }
}

/// What an endpoint did in one stretch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub count: usize,
    /// None when none of its requests' times is known.
    pub p95: Option<f64>,
    /// Where that stands; none without a median or a time.
    pub state: Option<State>,
}

/// An endpoint over the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Drift {
    /// Its requests whose time is known.
    pub timed: usize,
    /// Its reference; none with fewer than [`LEAST`] times.
    pub median: Option<f64>,
    /// How it does now.
    pub state: Option<State>,
    /// Oldest first, none where it served nothing.
    pub stretches: Vec<Option<Stretch>>,
}

/// An endpoint: its app, method and endpoint.
pub type Name = (String, String, String);

/// The window ending with the stretch `now` (ms since the epoch) is in.
pub fn window(now: i64) -> Span {
    Span::ending(now, STRETCH_SECONDS, STRETCHES)
}

/// Every endpoint `requests` has in `span`.
pub fn drifts<'a>(requests: impl Iterator<Item = &'a Request> + Clone, span: Span) -> HashMap<Name, Drift> {
    let mut times: HashMap<(&str, &str, &str), Vec<Vec<f64>>> = HashMap::new();
    for request in requests.clone() {
        let Some(place) = span.place(request.at.timestamp().as_millisecond()) else { continue };
        let name = (request.app.as_str(), request.method.as_str(), request.endpoint.as_str());
        times.entry(name).or_insert_with(|| vec![Vec::new(); span.columns])[place].extend(request.ms);
    }
    let grid = Grid::new(requests, span, Sort::default());
    let drift = |row: Row| {
        let times = times.get(&(row.app.as_str(), row.method.as_str(), row.endpoint.as_str()));
        let all = times.map(|times| times.concat()).unwrap_or_default();
        let timed = all.len();
        let median = Times::of(all).filter(|_| timed >= LEAST).map(|times| times.p50);
        let stretch = |cell: Cell| Stretch {
            count: cell.count,
            p95: cell.p95,
            state: cell.p95.zip(median).map(|(p95, median)| State::of(p95, median)),
        };
        let stretches = row.cells.iter().map(|cell| cell.map(stretch)).collect();
        let state = median.zip(times).map(|(median, times)| now(times, median));
        ((row.app, row.method, row.endpoint), Drift { timed, median, state, stretches })
    };
    grid.rows.into_iter().map(drift).collect()
}

/// How an endpoint does now against its `median`: its latest `stretches`' p95 has to stand that far from it, and
/// [`FEWEST`] of their requests too.
fn now(stretches: &[Vec<f64>], median: f64) -> State {
    let latest: Vec<f64> =
        stretches.iter().rev().filter(|times| !times.is_empty()).take(LATEST).flatten().copied().collect();
    let slow = |state: State| latest.iter().filter(|ms| State::of(**ms, median) >= state).count();
    let enough = [State::Out, State::Drift].into_iter().find(|state| slow(*state) >= FEWEST);
    let p95 = Times::of(latest).map_or(State::Lock, |times| State::of(times.p95, median));
    enough.map_or(State::Lock, |state| state.min(p95))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::requests::{Finished, Requests};

    /// Halfway through a stretch.
    const NOW: i64 = 1_792_662_075_000;
    const MINUTES: i64 = 60;

    /// `GET /api/orders/42` served at these times (ms), so many seconds ago.
    fn served(times: &[(i64, Option<f64>)]) -> Requests {
        let mut requests = Requests::default();
        for (ago, ms) in times {
            let at = jiff::Timestamp::from_millisecond(NOW - ago * 1000).unwrap();
            let served = Finished {
                method: "GET".into(),
                path: "/api/orders/42".into(),
                status: 200,
                ms: *ms,
                ..Finished::default()
            };
            requests.add("orders", served, at.to_zoned_datetime(jiff::tz::TimeZone::UTC));
        }
        requests
    }

    fn drift(times: &[(i64, Option<f64>)]) -> Drift {
        let requests = served(times);
        let found = drifts(requests.items.iter(), window(NOW));
        found.into_values().next().expect("the endpoint")
    }

    /// Twenty requests of 100 ms, 20 s apart, from three minutes ago on back; then these since.
    fn usually_100(since: &[(i64, f64)]) -> Vec<(i64, Option<f64>)> {
        let before = (0..20).map(|at| (3 * MINUTES + at * 20, Some(100.0)));
        before.chain(since.iter().map(|(ago, ms)| (*ago, Some(*ms)))).collect()
    }

    #[test]
    fn an_endpoint_as_fast_as_it_usually_is_is_in_lock_whatever_a_few_ms_double_to() {
        let steady = drift(&usually_100(&[(40, 110.0), (20, 150.0), (10, 95.0)]));
        assert_eq!((steady.median, steady.state, steady.timed), (Some(100.0), Some(State::Lock), 23));
        let quick: Vec<_> = (0..20).map(|at| (at * 10, Some(if at < 6 { 90.0 } else { 8.0 }))).collect();
        assert_eq!(drift(&quick).state, Some(State::Lock), "11 times as long, but 82 ms");
    }

    #[test]
    fn three_slow_requests_make_a_drift_or_put_it_out_and_two_never_do() {
        let state = |since: &[(i64, f64)]| drift(&usually_100(since)).state;
        assert_eq!(state(&[(40, 200.0), (20, 250.0), (10, 399.0)]), Some(State::Drift), "from twice its median");
        assert_eq!(state(&[(40, 199.0), (20, 199.0), (10, 199.0)]), Some(State::Lock), "just under it");
        assert_eq!(state(&[(40, 400.0), (20, 900.0), (10, 5000.0)]), Some(State::Out), "from four times");
        assert_eq!(state(&[(40, 100.0), (20, 9000.0), (10, 9000.0)]), Some(State::Lock), "two are chance");
        assert_eq!(state(&[(40, 250.0), (20, 9000.0), (10, 9000.0)]), Some(State::Drift), "and only two that slow");
    }

    #[test]
    fn a_few_slow_ones_of_many_leave_its_p95_where_it_is() {
        let busy: Vec<(i64, f64)> = (0..100).map(|at| (at, if at < 3 { 2000.0 } else { 100.0 })).collect();
        assert_eq!(drift(&usually_100(&busy)).state, Some(State::Lock));
    }

    #[test]
    fn what_was_slow_and_no_longer_is_shows_in_its_stretch_only() {
        let past = (0..3).map(|at| (8 * MINUTES + at, Some(900.0)));
        let since = (0..20).map(|at| (at * 15, Some(100.0)));
        let drift = drift(&past.chain(since).collect::<Vec<_>>());
        assert_eq!(drift.state, Some(State::Lock));
        let out: Vec<Stretch> =
            drift.stretches.iter().flatten().filter(|stretch| stretch.state == Some(State::Out)).copied().collect();
        assert_eq!(out, [Stretch { count: 3, p95: Some(900.0), state: Some(State::Out) }]);
    }

    #[test]
    fn too_few_requests_or_unknown_times_say_nothing() {
        let few = drift(&[(40, Some(10.0)), (30, Some(10.0)), (20, Some(5000.0)), (10, Some(5000.0))]);
        assert_eq!((few.median, few.state, few.timed), (None, None, 4));
        assert!(few.stretches.iter().flatten().all(|stretch| stretch.state.is_none() && stretch.p95.is_some()));
        let unknown = drift(&[(40, None), (30, None), (20, None), (10, None), (5, None), (1, None)]);
        assert_eq!((unknown.median, unknown.state, unknown.timed), (None, None, 0));
        assert!(unknown.stretches.iter().flatten().all(|stretch| stretch.p95.is_none() && stretch.count > 0));
    }

    #[test]
    fn the_window_is_ten_minutes_and_what_was_before_it_is_gone() {
        assert_eq!(STRETCHES as i64 * STRETCH_SECONDS, 10 * MINUTES);
        let requests = served(&[(11 * MINUTES, Some(10.0)); 6]);
        assert!(drifts(requests.items.iter(), window(NOW)).is_empty());
    }
}
