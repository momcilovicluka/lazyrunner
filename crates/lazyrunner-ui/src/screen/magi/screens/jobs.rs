//! The background jobs (`Alt+j`) in NERV mode: 次回実行 · NEXT RUN over the recurring ones, the big clock counting down
//! to the soonest - with the days before it when it's days away, due now, or how long overdue - and what runs then
//! beside it; and over the servers, 信号途絶 · SIGNAL LOST for one whose heartbeat stopped.

use lazyrunner_core::run::jobs::{Recurring, Server, Snapshot};
use lazyrunner_core::run::{Controller, cron, format_age};
use unicode_width::UnicodeWidthStr;

use super::super::super::Ui;
use super::super::super::jobs::next_in;
use super::super::super::seg::{self, Seg, ellipsis, seg, styled};
use super::super::super::theme::C;
use super::super::canvas::{Rgb, hue};
use super::super::nerv;
use super::clock::{self, HOUR, MINUTE};
use super::{crashes, labels, pair};

const NEXT: (&str, &str) = ("次回実行", "NEXT RUN");
const NONE: &str = "none is scheduled";
const DUE: &str = "DUE NOW";
const OVERDUE: &str = "OVERDUE";
const NO_SERVER: &str = "NO LIVE SERVER TO RUN IT";
const DAY: u64 = 24 * HOUR;
/// A run is due, not overdue yet, for this long: Hangfire only looks for the due ones now and then.
const GRACE: i64 = 60;
/// The list's header and the blank under it, and the rows of a longer list a clock or a plate has to leave in view.
const HEADER_ROWS: usize = 2;
const LIST_ROWS: usize = 6;
/// The rows the clock in line digits takes, with its heading and the blank under it.
const BIG_ROWS: usize = 5;

/// The soonest run: how many seconds until it, and what runs then.
struct Next<'a> {
    left: i64,
    jobs: Vec<&'a Recurring>,
}

/// The soonest of the recurring jobs that have a next run; with it those at the same moment, or all that are due.
fn next<'a>(ui: &Ui, controller: &Controller, snapshot: &'a Snapshot) -> Option<Next<'a>> {
    let timed: Vec<(i64, &Recurring)> =
        snapshot.recurring.iter().filter_map(|job| Some((next_in(ui, controller, job)?, job))).collect();
    let left = timed.iter().map(|(left, _)| *left).min()?;
    let together = |at: i64| at == left || (at <= 0 && left <= 0);
    Some(Next { left, jobs: timed.into_iter().filter(|(at, _)| together(*at)).map(|(_, job)| job).collect() })
}

/// What `left` seconds read on the clock: the days before it from a day on, and its face.
fn countdown(left: i64) -> (String, String) {
    let left = u64::try_from(left).unwrap_or_default();
    match left / DAY {
        0 => (String::new(), clock::face(left as f64)),
        days => {
            let (hours, minutes) = (left % DAY / HOUR, left % HOUR / MINUTE);
            let face = format!("{hours:02}:{minutes:02}:{:02}", left % MINUTE);
            (format!("{days} DAY{} ", if days == 1 { "" } else { "S" }), face)
        }
    }
}

/// What's wrong with the soonest run: due, overdue and by how much, no server alive to run it.
fn status(left: i64, served: bool) -> String {
    let late = match left {
        1.. => None,
        _ if left > -GRACE => Some(DUE.to_string()),
        _ => Some(format!("{OVERDUE} {}", format_age(-left as f64))),
    };
    late.into_iter().chain((!served).then(|| NO_SERVER.to_string())).collect::<Vec<_>>().join(" · ")
}

fn ink(left: i64) -> Rgb {
    match left {
        1.. => hue::pale(),
        _ if left > -GRACE => hue::busy(),
        _ => hue::bad(),
    }
}

/// What runs next - how many when they're several - and its schedule in words when they share it.
fn said(jobs: &[&Recurring]) -> (String, String) {
    let ids = jobs.iter().map(|job| job.id.as_str()).collect::<Vec<_>>().join(", ");
    let ids = if jobs.len() > 1 { format!("{} JOBS · {ids}", jobs.len()) } else { ids };
    let schedule = jobs.first().map(|job| job.cron.as_str()).filter(|cron| jobs.iter().all(|job| job.cron == *cron));
    (ids, schedule.map(|text| cron::words(text).unwrap_or_else(|| text.into())).unwrap_or_default())
}

/// The next run on the clock after its `heading`: in line digits under it when there's `room` for them, else a row.
fn counted(ui: &Ui, next: &Next, served: bool, heading: Seg, room: usize) -> Vec<Vec<Seg>> {
    let (lead, face) = countdown(next.left);
    let (ids, schedule) = said(&next.jobs);
    let status = status(next.left, served);
    let digits = nerv::style(ui, ink(next.left), true);
    let alarm = nerv::style(ui, if served { ink(next.left) } else { hue::bad() }, true);
    let dim = nerv::style(ui, hue::accent_dim(), true);
    if room < BIG_ROWS {
        let gap = if status.is_empty() { "" } else { "  " };
        let row = clock::small(ui, (&lead, &face), digits, styled(format!("{status}{gap}"), alarm));
        return vec![[vec![heading], row, vec![styled(ids, dim)]].concat()];
    }
    let beside = [styled(ids, nerv::style(ui, hue::bright(), true)), styled(schedule, dim), styled(status, alarm)];
    [vec![Vec::new(), vec![heading]], clock::big(ui, (&lead, &face), digits, beside), vec![Vec::new()]].concat()
}

/// `row` cut to `inner` cells, an ellipsis where its last words go on.
fn cut(mut row: Vec<Seg>, inner: usize) -> Vec<Seg> {
    let Some(last) = row.pop() else { return row };
    let room = inner.saturating_sub(seg::width(&row));
    let text = if last.text.width() > room { ellipsis(&last.text, room) } else { last.text.clone() };
    row.push(Seg { text, ..last });
    seg::limit(&row, inner)
}

/// The rows a box of `room` has to spare beside its header and a list of `listed` rows, a long one cut short.
fn spare(room: usize, listed: usize) -> usize {
    room.saturating_sub(HEADER_ROWS + listed.min(LIST_ROWS))
}

/// What's between the recurring jobs' header and their rows, `inner` cells wide in a box of `room` rows: the next run
/// counting down - on a short screen in the blank's place, so no row is lost - and outside NERV mode the blank.
pub fn next_run(ui: &Ui, controller: &Controller, snapshot: &Snapshot, (inner, room): (usize, usize)) -> Vec<Vec<Seg>> {
    let blank = vec![Vec::new()];
    let Some(labels) = labels(ui).filter(|_| !snapshot.recurring.is_empty()) else { return blank };
    let heading = styled(format!(" {}", pair(labels, NEXT)), nerv::style(ui, hue::accent(), true));
    let Some(next) = next(ui, controller, snapshot) else {
        return vec![cut(vec![heading, seg(format!("  {NONE}"), C::DarkGray)], inner)];
    };
    let served = snapshot.servers.iter().any(|server| !server.dead());
    let rows = counted(ui, &next, served, heading, spare(room, snapshot.recurring.len()));
    rows.into_iter().map(|row| cut(row, inner)).collect()
}

/// What's between the servers' header and their rows: SIGNAL LOST for the one whose heartbeat stopped last, and how
/// many more; the blank alone while they're all alive, without room for the plate and outside NERV mode.
pub fn lost(ui: &Ui, snapshot: &Snapshot, (inner, room): (usize, usize)) -> Vec<Vec<Seg>> {
    let blank = vec![Vec::new()];
    let dead: Vec<&Server> = snapshot.servers.iter().filter(|server| server.dead()).collect();
    let Some(last) = dead.iter().min_by_key(|server| server.heartbeat_ago) else { return blank };
    let ago = format_age(last.heartbeat_ago.unwrap_or_default() as f64);
    let more = if dead.len() > 1 { format!(" · {} more", dead.len() - 1) } else { String::new() };
    let said = format!("{} · last heartbeat {ago} ago{more}", last.id);
    match crashes::plate(ui, false, &said, inner, None) {
        Some(plate) if spare(room, snapshot.servers.len()) > plate.len() => [blank.clone(), plate, blank].concat(),
        _ => blank,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_countdown_says_its_days_before_its_hours() {
        assert_eq!(countdown(300), (String::new(), "05:00".into()));
        assert_eq!(countdown(40_800), (String::new(), "11:20:00".into()));
        assert_eq!(countdown(86_400 + 61), ("1 DAY ".into(), "00:01:01".into()));
        assert_eq!(countdown(4 * 86_400), ("4 DAYS ".into(), "00:00:00".into()));
        assert_eq!(countdown(-5), (String::new(), "00:00".into()));
    }

    #[test]
    fn a_run_is_due_for_a_minute_then_overdue_and_never_without_a_server_saying_so() {
        assert_eq!(status(1, true), "");
        assert_eq!(status(0, true), "DUE NOW");
        assert_eq!(status(-59, true), "DUE NOW");
        assert_eq!(status(-125, true), "OVERDUE 2m05s");
        assert_eq!(status(5, false), "NO LIVE SERVER TO RUN IT");
        assert_eq!(status(-3600, false), "OVERDUE 1h · NO LIVE SERVER TO RUN IT");
    }

    #[test]
    fn several_jobs_are_counted_and_share_a_schedule_only_when_it_is_the_same() {
        let job = |id: &str, cron: &str| Recurring { id: id.into(), cron: cron.into(), ..Recurring::default() };
        let (one, same, other) = (job("a", "0 2 * * *"), job("b", "0 2 * * *"), job("c", "0 * * * *"));
        assert_eq!(said(&[&one]), ("a".into(), "daily at 02:00".into()));
        assert_eq!(said(&[&one, &same]), ("2 JOBS · a, b".into(), "daily at 02:00".into()));
        assert_eq!(said(&[&one, &other]), ("2 JOBS · a, c".into(), String::new()));
    }
}
