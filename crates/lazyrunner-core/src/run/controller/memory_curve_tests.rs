//! The last run's memory, sampled on a clock moved by hand: at the same age, handed over, too short, adopted, long.

use serde_json::json;

use super::super::tests::controller;
use super::*;
use crate::run::app::{External, Status};
use crate::testing::{TempDir, clock};

const KEY: &str = "orders";

/// A lazyrunner on the shop, in the folders `temp` has: another one after it reads what it kept.
fn opened(temp: &TempDir) -> Controller {
    let (mut controller, _events) = controller(temp, json!({}));
    controller.now = clock::now;
    controller
}

/// Orders starts now.
fn start(controller: &mut Controller) {
    let state = &mut controller.states[0];
    state.reset_for_start();
    state.status = Status::Running;
    state.started_at = Some(clock::now());
    state.started_wall = Some(UNIX_EPOCH + clock::now().duration_since(*EPOCH));
}

/// What the wall's clock counts from in these tests: each start has its own time on it.
static EPOCH: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(clock::now);

/// Orders goes on: a sample every two seconds, what `mb` says.
fn samples(controller: &mut Controller, mb: impl IntoIterator<Item = f32>) {
    for mb in mb {
        clock::advance(METRICS_EVERY);
        controller.metrics(vec![(KEY.into(), 1.0, mb)]);
    }
}

fn rising(from: f32, count: usize) -> Vec<f32> {
    (0..count).map(|at| from + at as f32).collect()
}

/// The last run's memory along this one's chart, in whole MB.
fn line(controller: &Controller) -> Vec<Option<i32>> {
    controller.last_run_memory(0).into_iter().map(|mb| mb.map(|mb| mb.round() as i32)).collect()
}

fn setup(temp: &TempDir) -> Controller {
    std::sync::LazyLock::force(&EPOCH);
    clock::advance(Duration::from_secs(60));
    opened(temp)
}

#[tokio::test]
async fn the_last_run_is_told_at_the_age_this_one_has_and_ends_where_it_did() {
    let temp = TempDir::new("curve");
    let mut shop = setup(&temp);
    start(&mut shop);
    samples(&mut shop, rising(100.0, 20));
    assert!(line(&shop).is_empty(), "no last run yet");
    start(&mut shop);
    samples(&mut shop, rising(500.0, 3));
    let (first, second) = (line(&shop), shop.memory_curves.apps[KEY].last.clone().unwrap());
    assert_eq!(second.mb.iter().flatten().count(), 20);
    assert!(first.iter().all(|mb| mb.is_some_and(|mb| (100..=103).contains(&mb))), "{first:?}");
    samples(&mut shop, rising(500.0, 20));
    let line = line(&shop);
    assert_eq!(line.len(), 23);
    assert_eq!(line[..19].iter().flatten().count(), 19, "{line:?}");
    assert_eq!(line[21..], [None, None], "it was over by then: {line:?}");
}

#[tokio::test]
async fn a_run_handed_over_goes_on_and_is_not_its_own_last_one() {
    let temp = TempDir::new("curve-handover");
    let mut before = setup(&temp);
    start(&mut before);
    samples(&mut before, rising(100.0, 40));
    start(&mut before);
    samples(&mut before, rising(300.0, 20));
    let age = clock::now() - before.states[0].started_at.unwrap();
    let wall = before.states[0].started_wall;
    before.save_memory_curves();

    clock::advance(Duration::from_secs(4));
    let mut after = opened(&temp);
    let state = &mut after.states[0];
    (state.status, state.started_wall) = (Status::Running, wall);
    state.started_at = Some(clock::now() - age - Duration::from_secs(4));
    samples(&mut after, rising(330.0, 5));
    let line = line(&after);
    assert!(line.iter().all(|mb| mb.is_some_and(|mb| (120..130).contains(&mb))), "the run before it: {line:?}");
    let now = &after.memory_curves.apps[KEY].now;
    assert!(now.mb[1..].iter().all(Option::is_some), "the moment between joined: {now:?}");
    assert!(now.mb.len() > 25 && now.mb[1].is_some_and(|mb| mb < 302.0), "from its start: {now:?}");

    start(&mut after);
    samples(&mut after, [50.0]);
    let last = after.memory_curves.apps[KEY].last.as_ref().and_then(|last| last.at(3.0));
    assert!(last.is_some_and(|mb| mb < 302.0), "over, the whole of it is the last: {last:?}");
}

#[tokio::test]
async fn a_crash_as_it_starts_does_not_take_a_longer_runs_place_even_in_the_next_session() {
    let temp = TempDir::new("curve-short");
    let mut shop = setup(&temp);
    start(&mut shop);
    samples(&mut shop, rising(100.0, 40));
    start(&mut shop);
    samples(&mut shop, [9.0, 9.0]);
    shop.save_memory_curves();
    let mut next = opened(&temp);
    start(&mut next);
    samples(&mut next, rising(500.0, 5));
    assert!(line(&next).iter().flatten().all(|mb| *mb >= 100), "{:?}", line(&next));
    start(&mut next);
    samples(&mut next, rising(700.0, 20));
    start(&mut next);
    samples(&mut next, [1.0]);
    assert_eq!(line(&next), [Some(700)], "a run long enough does, though it was shorter");
}

#[tokio::test]
async fn an_adopted_app_has_no_run_to_keep_or_to_compare() {
    let temp = TempDir::new("curve-adopted");
    let mut shop = setup(&temp);
    start(&mut shop);
    samples(&mut shop, rising(100.0, 40));
    start(&mut shop);
    let outside = External { pid: 4, name: "Orders".into(), from: "a terminal".into(), gone: false, log: None };
    shop.states[0].external = Some(outside);
    samples(&mut shop, rising(900.0, 40));
    assert!(line(&shop).is_empty());
    start(&mut shop);
    samples(&mut shop, [5.0]);
    assert_eq!(line(&shop), [Some(100)], "the last run of its own");
}

#[tokio::test]
async fn the_peaks_stay_as_older_lazyrunners_read_them() {
    let temp = TempDir::new("curve-files");
    let mut shop = setup(&temp);
    start(&mut shop);
    samples(&mut shop, rising(100.0, 3));
    shop.save_memory_peaks();
    shop.save_memory_curves();
    let peaks = crate::json::read(&shop.state_dir.join("memory-peaks.json")).unwrap();
    assert_eq!(peaks, json!({ "orders": 102.0 }));
    let runs = crate::json::read(&shop.state_dir.join(FILE)).unwrap();
    assert_eq!(runs["orders"]["now"]["step"], 2.0, "{runs}");
    std::fs::write(shop.state_dir.join(FILE), r#"{"orders": {"now": {"started": 1, "step": 0, "mb": [1]}}}"#).unwrap();
    let mut next = opened(&temp);
    start(&mut next);
    samples(&mut next, [5.0]);
    assert!(line(&next).is_empty(), "what can't be one isn't");
}

#[test]
fn a_long_run_keeps_its_shape_in_a_bounded_number_of_points() {
    let mut curve = Curve::new(0);
    let day = 24 * 60 * 60 / 2;
    (0..day).for_each(|at| curve.add(at as f64 * 2.0 + 1.0, at as f32));
    assert!(curve.mb.len() <= MOST_POINTS && curve.mb.len() > MOST_POINTS / 2, "{} points", curve.mb.len());
    for at in [100_usize, 5_000, 20_000, 43_000] {
        let told = curve.at(at as f64 * 2.0 + 1.0).unwrap();
        assert!((told - at as f32).abs() < 70.0, "{told} at sample {at}");
    }
    assert_eq!(curve.at(day as f64 * 2.0 + curve.step), None, "over");
}

#[test]
fn a_few_missed_samples_are_joined_and_a_long_gap_stays_one() {
    let mut curve = Curve::new(0);
    [(1.0, 100.0), (3.0, 100.0), (9.0, 130.0), (99.0, 50.0)].iter().for_each(|&(age, mb)| curve.add(age, mb));
    assert_eq!(curve.mb[..5], [Some(100.0), Some(100.0), Some(110.0), Some(120.0), Some(130.0)]);
    assert!(curve.mb[5..49].iter().all(Option::is_none) && curve.mb[49] == Some(50.0));
    assert_eq!((curve.at(3.0), curve.at(4.0), curve.at(40.0), curve.at(-1.0)), (Some(100.0), Some(105.0), None, None));
}
