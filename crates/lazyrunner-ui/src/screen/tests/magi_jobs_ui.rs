//! The background jobs in NERV mode: the next run on the big clock - days away, due, overdue, several at once, none at
//! all, no server to run it - and SIGNAL LOST for a server whose heartbeat stopped - only while NERV mode is on, every
//! figure and row kept.

use std::time::Duration;

use lazyrunner_core::run::jobs::{Recurring, Snapshot};
use lazyrunner_core::testing::TempDir;

use super::super::magi::labels::Labels;
use super::super::theme::Theme;
use super::Screen;
use super::jobs_ui::with_jobs;
use super::magi_clock_ui::reads;
use super::magi_screens_ui::{nerv, no_new_pixels, shown};

const WIDE: (u16, u16) = (170, 44);
const MIDDLE: (u16, u16) = (120, 35);
const NARROW: (u16, u16) = (80, 35);
const SMALL: (u16, u16) = (80, 24);
const DAY: i64 = 86_400;

/// The jobs open in NERV mode, as `change` leaves them.
fn jobs(change: impl FnOnce(&mut Snapshot)) -> (Screen, TempDir) {
    let (mut screen, temp) = with_jobs("nerv-jobs", Some("/hangfire"));
    if let Some(found) = &mut screen.controller.jobs.found {
        change(&mut found.snapshot);
    }
    screen.press("Alt+j");
    nerv(&mut screen, true);
    (screen, temp)
}

fn wide(screen: &mut Screen) -> String {
    screen.render(WIDE.0, WIDE.1)
}

/// The frame with the soonest run `left` seconds away.
fn left(left: i64) -> String {
    let (mut screen, _temp) = jobs(|snapshot| snapshot.recurring[1].next_in = Some(left));
    wide(&mut screen)
}

#[tokio::test]
async fn the_next_run_counts_down_on_the_big_clock_only_in_nerv_mode() {
    let (mut screen, _temp) = jobs(|_| {});
    nerv(&mut screen, false);
    let plain = wide(&mut screen);
    nerv(&mut screen, true);
    let frame = wide(&mut screen);
    no_new_pixels(&plain, &frame);
    assert!(!plain.contains("NEXT RUN") && !plain.contains('╶'), "{plain}");
    assert!(frame.contains(&shown("次回実行 · NEXT RUN")) && reads(&frame, "05:00"), "{frame}");
    for kept in
        ["nightly-cleanup", "in 11h 20m", "━━━•╌╌╌╌╌╌╌ in 5m00s", "quarterly-report", "never run", "3 recurring"]
    {
        assert!(frame.contains(kept) && plain.contains(kept), "every figure stays - {kept}: {frame}");
    }
    insta::assert_snapshot!("nerv_jobs_170", frame);
    insta::assert_snapshot!("nerv_jobs_120", screen.render(MIDDLE.0, MIDDLE.1));
    insta::assert_snapshot!("nerv_jobs_80", screen.render(NARROW.0, NARROW.1));
    screen.ui.now += Duration::from_secs(61);
    assert!(reads(&wide(&mut screen), "03:59"), "it counts: {}", wide(&mut screen));
}

#[tokio::test]
async fn on_a_short_screen_the_clock_is_a_row_and_the_jobs_stay_in_view() {
    let (mut screen, _temp) = jobs(|_| {});
    let small = screen.render(SMALL.0, SMALL.1);
    assert!(small.contains(&shown("次回実行 · NEXT RUN ┃  0 5 : 0 0  ┃  send-digest")), "{small}");
    assert!(!reads(&small, "05:00"), "{small}");
    nerv(&mut screen, false);
    let plain = screen.render(SMALL.0, SMALL.1);
    for job in ["nightly-cleanup", "send-digest", "quarterly-report"] {
        assert!(plain.contains(job) && small.contains(job), "no row is lost for it - {job}: {small}");
    }
}

#[tokio::test]
async fn a_long_list_keeps_most_of_the_box() {
    let (mut screen, _temp) = jobs(|snapshot| {
        let job = |at: i64| Recurring { id: format!("job-{at:02}"), next_in: Some(60 * at), ..Recurring::default() };
        snapshot.recurring = (1..=30).map(job).collect();
    });
    let listed = |frame: &str| frame.lines().filter(|line| line.contains(" job-") && line.contains(" in ")).count();
    let (middle, short) = (screen.render(MIDDLE.0, MIDDLE.1), screen.render(MIDDLE.0, SMALL.1));
    assert!(reads(&middle, "01:00") && listed(&middle) >= 6, "{middle}");
    assert!(short.contains("┃  0 1 : 0 0  ┃  job-01") && listed(&short) >= 3, "{short}");
    screen.press("k");
    assert!(screen.render(MIDDLE.0, MIDDLE.1).contains("job-30 "), "the picked row stays in view");
}

#[tokio::test]
async fn it_is_due_then_overdue_and_says_its_days_when_far() {
    let due = left(0);
    assert!(reads(&due, "00:00") && due.contains("DUE NOW") && !due.contains("OVERDUE"), "{due}");
    let overdue = left(-125);
    assert!(reads(&overdue, "00:00") && overdue.contains("OVERDUE 2m05s"), "{overdue}");
    let (mut screen, _temp) = jobs(|snapshot| {
        snapshot.recurring.remove(1);
        snapshot.recurring[0].next_in = Some(4 * DAY + 3 * 3600 + 20 * 60 + 10);
    });
    let far = wide(&mut screen);
    assert!(far.contains("┃ 4 DAYS ") && far.contains("nightly-cleanup"), "{far}");
    insta::assert_snapshot!("nerv_jobs_days_170", far);
    let small = screen.render(SMALL.0, SMALL.1);
    assert!(small.contains("┃  4 DAYS 0 3 : 2 0 : 1 0  ┃"), "{small}");
}

#[tokio::test]
async fn several_at_the_same_moment_are_counted() {
    let (mut screen, _temp) = jobs(|snapshot| snapshot.recurring[0].next_in = Some(300));
    let frame = wide(&mut screen);
    assert!(frame.contains("2 JOBS · nightly-cleanup, send-digest"), "{frame}");
    let (mut screen, _temp) = jobs(|snapshot| {
        (snapshot.recurring[0].next_in, snapshot.recurring[1].next_in) = (Some(-3), Some(-90));
    });
    let frame = wide(&mut screen);
    assert!(frame.contains("2 JOBS · ") && frame.contains("OVERDUE 1m30s"), "all that wait, by the longest: {frame}");
}

#[tokio::test]
async fn a_job_without_a_next_run_is_passed_over_and_without_any_none_is_scheduled() {
    let (mut screen, _temp) = jobs(|snapshot| {
        for job in &mut snapshot.recurring {
            job.next_in = None;
        }
    });
    let frame = wide(&mut screen);
    assert!(frame.contains("NEXT RUN  none is scheduled") && !frame.contains("┃ ┌"), "{frame}");
    let (mut screen, _temp) = jobs(|snapshot| snapshot.recurring = Vec::<Recurring>::new());
    let frame = wide(&mut screen);
    assert!(frame.contains("No recurring jobs.") && !frame.contains("NEXT RUN"), "{frame}");
}

#[tokio::test]
async fn without_a_live_server_the_clock_says_nothing_will_run_it() {
    let (mut screen, _temp) = jobs(|snapshot| snapshot.servers.retain(|server| server.dead()));
    let frame = wide(&mut screen);
    assert!(reads(&frame, "05:00") && frame.contains("NO LIVE SERVER TO RUN IT"), "{frame}");
    insta::assert_snapshot!("nerv_jobs_no_server_170", frame);
}

#[tokio::test]
async fn a_server_whose_heartbeat_stopped_is_a_lost_signal() {
    let (mut screen, _temp) = jobs(|_| {});
    screen.press("Tab Tab");
    nerv(&mut screen, false);
    let plain = wide(&mut screen);
    nerv(&mut screen, true);
    let frame = wide(&mut screen);
    no_new_pixels(&plain, &frame);
    assert!(!plain.contains("SIGNAL LOST"), "{plain}");
    assert!(frame.contains(&shown("信号途絶 · SIGNAL LOST")), "{frame}");
    assert!(frame.contains("old:99:def · last heartbeat 15m00s ago ") && frame.contains("20 workers"), "{frame}");
    insta::assert_snapshot!("nerv_jobs_servers_170", frame);
    insta::assert_snapshot!("nerv_jobs_servers_80", screen.render(NARROW.0, NARROW.1));
    let (mut alive, _temp) = jobs(|snapshot| snapshot.servers.retain(|server| !server.dead()));
    alive.press("Tab Tab");
    assert!(!wide(&mut alive).contains("SIGNAL LOST"));
}

#[tokio::test]
async fn it_reads_in_english_alone_without_colour_and_still() {
    let (mut screen, _temp) = jobs(|snapshot| snapshot.recurring[1].next_in = Some(0));
    screen.ui.theme = Theme::no_color();
    screen.ui.magi.labels = Some(Labels { english: true });
    screen.ui.reduced_motion = true;
    let frame = wide(&mut screen);
    assert!(frame.contains(" NEXT RUN") && !frame.contains('次') && frame.contains("DUE NOW"), "{frame}");
    screen.press("Tab Tab");
    assert!(wide(&mut screen).contains("║ SIGNAL LOST   old:99:def"), "{}", wide(&mut screen));
}
