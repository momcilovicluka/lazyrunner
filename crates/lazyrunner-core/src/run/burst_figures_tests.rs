//! A burst's tally told what came back at moments of the test's own: no clock, no server.

use super::*;
use crate::run::burst::MAX_REQUESTS;

const MS: Duration = Duration::from_millis(1);

fn tally(length: Length, workers: usize) -> (Tally, Instant) {
    let settings = Settings { length, concurrency: workers, ..Settings::default() };
    let mut tally = Tally::new(settings, workers);
    let start = tally.open(Instant::now());
    (tally, start)
}

fn answered(tally: &mut Tally, status: u16, ms: f64, at: Instant) {
    assert!(tally.take(0, at).is_some());
    tally.record(0, Outcome::Answered(status), ms, at);
}

#[test]
fn the_percentiles_are_the_answers_own_times_whatever_order_they_came_in() {
    let (mut tally, start) = tally(Length::Requests(200), 1);
    assert_eq!(tally.figures(start).latency, None, "nothing answered yet");
    for ms in (1..=100).rev() {
        answered(&mut tally, 200, f64::from(ms), start + MS);
    }
    let latency = tally.figures(start + MS).latency.unwrap();
    assert_eq!((latency.p50, latency.p95, latency.p99, latency.max), (51.0, 96.0, 100.0, 100.0));
    assert_eq!(latency.avg, 50.5);
}

#[test]
fn answers_and_failures_are_counted_by_kind_and_only_answers_have_a_time() {
    let (mut tally, start) = tally(Length::Requests(200), 1);
    for status in [200, 200, 302, 404, 500] {
        answered(&mut tally, status, 10.0, start + MS);
    }
    for why in ["refused", "refused again"] {
        tally.take(0, start);
        tally.record(0, Outcome::Failed(Failure::NoConnection, why.into()), 2000.0, start + MS);
    }
    let figures = tally.figures(start + MS);
    assert_eq!((figures.sent, figures.done, figures.errors), (7, 7, 4));
    assert_eq!(figures.statuses, BTreeMap::from([(200, 2), (302, 1), (404, 1), (500, 1)]));
    assert_eq!(figures.failures, BTreeMap::from([(Failure::NoConnection, 2)]));
    assert_eq!(figures.first_failure.as_deref(), Some("refused"));
    assert_eq!(figures.latency.unwrap().max, 10.0);
    assert_eq!(figures.histogram.iter().map(|bucket| bucket.count).sum::<usize>(), 5);
}

#[test]
fn a_time_falls_in_the_bucket_that_goes_up_to_it() {
    assert_eq!((bucket(0.0), bucket(0.5), bucket(0.6)), (0, 0, 1));
    assert_eq!(bucket(60_000.0), BUCKETS - 1);
    let (mut tally, start) = tally(Length::Requests(200), 1);
    answered(&mut tally, 200, 12.0, start);
    let histogram = tally.figures(start).histogram;
    assert_eq!(histogram.len(), BUCKETS);
    assert_eq!(histogram[bucket(12.0)], Bucket { from: 10.0, to: Some(15.0), count: 1 });
    assert_eq!(histogram[BUCKETS - 1].to, None);
    assert!(histogram.windows(2).all(|pair| pair[0].to == Some(pair[1].from)), "no gaps");
}

#[test]
fn the_chart_has_a_slice_for_every_moment_even_those_nothing_came_back_in() {
    let (mut tally, start) = tally(Length::Requests(200), 1);
    answered(&mut tally, 200, 1.0, start + MS);
    answered(&mut tally, 500, 1.0, start + SLICE * 2);
    let figures = tally.figures(start + SLICE * 4);
    let slices: Vec<(usize, usize)> = figures.slices.iter().map(|slice| (slice.answered, slice.errors)).collect();
    assert_eq!(slices, [(1, 0), (0, 0), (1, 1), (0, 0), (0, 0)]);
    assert_eq!((figures.rate, figures.recent_rate), (2.0, 2.0), "two in a second");
    assert_eq!(tally.figures(start + SLICE * 8).recent_rate, 0.0, "none in the last one");
}

#[test]
fn a_lane_shows_how_long_its_request_is_in_flight_and_freezes_at_a_stop() {
    let (mut tally, start) = tally(Length::Requests(200), 2);
    tally.take(0, start);
    tally.take(1, start + MS);
    tally.record(0, Outcome::Answered(204), 5.0, start + MS * 5);
    let running = tally.figures(start + MS * 11);
    assert_eq!((running.sent, running.done, running.in_flight, running.given_up), (2, 1, 1, 0));
    assert_eq!(running.lanes[0], Lane { flying: None, done: 1, last: Some(Outcome::Answered(204)) });
    assert_eq!(running.lanes[1].flying, Some(MS * 10));
    tally.stop(start + MS * 21);
    tally.record(1, Outcome::Answered(200), 5.0, start + MS * 30);
    tally.sample(50.0, 100.0, start + MS * 30);
    let stopped = tally.figures(start + MS * 500);
    assert_eq!(stopped.ending, Some(Ending::Stopped));
    assert_eq!((stopped.sent, stopped.done, stopped.in_flight, stopped.given_up), (2, 1, 0, 1));
    assert_eq!((stopped.lanes[1].flying, stopped.elapsed), (Some(MS * 20), MS * 21));
    assert!(stopped.samples.is_empty(), "the burst was over");
    assert_eq!(tally.take(0, start + MS * 30), None);
}

#[test]
fn a_burst_ends_with_its_last_worker_and_says_which_limit_it_met() {
    let (mut counted, start) = tally(Length::Requests(1), 2);
    answered(&mut counted, 200, 1.0, start);
    assert_eq!(counted.take(1, start), None, "one was all");
    counted.leave(start);
    assert_eq!(counted.ending(), None, "the other is still at work");
    counted.leave(start);
    assert_eq!(counted.ending(), Some(Ending::Complete));

    let (mut slow, start) = tally(Length::Requests(2), 1);
    assert_eq!(slow.take(0, start + MAX_DURATION - MS), Some(MS), "what's left of the longest burst");
    assert_eq!(slow.take(0, start + MAX_DURATION), None);
    slow.leave(start + MAX_DURATION);
    assert_eq!(slow.figures(start + MAX_DURATION).given_up, 1);
    assert_eq!(slow.ending(), Some(Ending::TimeLimit));
}

#[test]
fn a_burst_by_time_sends_until_its_time_is_up_or_it_sent_the_most_a_burst_may() {
    let time = Duration::from_secs(2);
    let (mut timed, start) = tally(Length::Seconds(time), 1);
    assert!(timed.take(0, start + time - MS).is_some());
    assert_eq!(timed.take(0, start + time), None);
    timed.leave(start + time);
    assert_eq!(timed.ending(), Some(Ending::Complete));

    let (mut quick, start) = tally(Length::Seconds(time), 1);
    quick.sent = MAX_REQUESTS;
    assert_eq!(quick.take(0, start), None);
    quick.leave(start + MS);
    assert_eq!(quick.ending(), Some(Ending::RequestLimit));
}
