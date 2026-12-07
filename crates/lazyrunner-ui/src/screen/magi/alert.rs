//! The PATTERN banners across the top of both MAGI screens: `PATTERN BLUE` when a suite newly fails (the red pulses'
//! signal), `PATTERN ORANGE · UNCONFIRMED` when it fails only on tests the history knows as flaky, or passes again on
//! the same code after failing. Each shows two seconds, one after another; with reduced motion it stands still.

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use lazyrunner_core::run::suites::{Outcome, Status, Suite};
use lazyrunner_core::run::test_history::SuiteHistory;
use unicode_width::UnicodeWidthStr;

use super::canvas::{Canvas, Rgb, hue};
use super::labels::Labels;
use super::motion::{ALERT, within};
use super::{cut, poly::RISING};

/// How many banners wait at most; past that the last one counts the rest.
const MOST_WAITING: usize = 3;
/// The stripes each side of the banner's title: a run of slants, a gap, marching outward.
const STRIPE: usize = 8;
const STRIPE_RUN: usize = 3;
/// Cells a second the stripes march.
const MARCH: f64 = 12.0;
/// How long the banner takes to open from its middle, and to close, in seconds.
const WIPE: f64 = 0.15;
const ROWS: i32 = 4;

/// Which banner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// A suite newly failed.
    Blue,
    /// It failed on flaky tests only, or passed again on the same code after failing.
    Orange,
}

/// A banner: which, the suite it's about, how many more came after it while the queue was full, and since when it
/// shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub pattern: Pattern,
    pub name: String,
    pub more: usize,
    pub since: Option<Instant>,
}

/// The banners to show, the first showing; and whether each suite's last finished run failed.
#[derive(Clone, Debug, Default)]
pub struct Alerts {
    queue: VecDeque<Alert>,
    finished: HashMap<String, bool>,
}

impl Alerts {
    /// A banner for suite `name`, after the ones waiting.
    pub fn raise(&mut self, pattern: Pattern, name: &str) {
        if self.queue.len() > MOST_WAITING
            && let Some(last) = self.queue.back_mut()
        {
            last.more += 1;
            return;
        }
        self.queue.push_back(Alert { pattern, name: name.to_string(), more: 0, since: None });
    }

    /// A suite this frame: `rose` when its failures went up (BLUE, or ORANGE when every failed test is flaky); a
    /// finished run that passed after one that failed, on tests the history calls flaky, is ORANGE too.
    pub fn note(&mut self, suite: &Suite, rose: bool, history: Option<&SuiteHistory>) {
        let flaky = |name: &str| history.is_some_and(|history| history.story(name).flaky.is_some());
        if rose {
            let mut failed = suite.tests.iter().filter(|test| test.outcome == Outcome::Failed).peekable();
            let unconfirmed = failed.peek().is_some() && failed.all(|test| flaky(&test.name));
            self.raise(if unconfirmed { Pattern::Orange } else { Pattern::Blue }, &suite.name);
        }
        if suite.is_active() {
            return;
        }
        let red = suite.failed > 0;
        let before = self.finished.insert(suite.key.clone(), red);
        let retried = before == Some(true) && !red && suite.status == Status::Passed;
        if retried && suite.tests.iter().any(|test| flaky(&test.name)) {
            self.raise(Pattern::Orange, &suite.name);
        }
    }

    /// The banner showing, and how long it has shown in seconds.
    pub fn shown(&self, now: Instant) -> Option<(&Alert, f64)> {
        let alert = self.queue.front()?;
        let since = alert.since.unwrap_or(now);
        Some((alert, now.saturating_duration_since(since).as_secs_f64()))
    }

    /// Ends the banners whose time is up, each next one starting where the last ended.
    pub fn settle(&mut self, now: Instant) {
        if let Some(first) = self.queue.front_mut()
            && first.since.is_none()
        {
            first.since = Some(now);
        }
        while let Some(since) = self.queue.front().and_then(|alert| alert.since)
            && !within(Some(since), ALERT, now)
        {
            self.queue.pop_front();
            if let Some(next) = self.queue.front_mut() {
                next.since = Some((since + ALERT).min(now));
            }
        }
    }

    /// Whether a banner shows or waits.
    pub fn moving(&self) -> bool {
        !self.queue.is_empty()
    }
}

/// The banner's title.
fn title(pattern: Pattern, labels: Labels) -> String {
    match (pattern, labels.english) {
        (Pattern::Blue, false) => "パターン青 · PATTERN BLUE".into(),
        (Pattern::Blue, true) => "PATTERN BLUE".into(),
        (Pattern::Orange, false) => "パターン橙 · PATTERN ORANGE · UNCONFIRMED".into(),
        (Pattern::Orange, true) => "PATTERN ORANGE · UNCONFIRMED".into(),
    }
}

/// A run of hazard stripes `cells` wide, marched on `step` cells.
fn stripes(cells: usize, step: usize) -> String {
    (0..cells).map(|at| if (at + step) % (STRIPE_RUN + 1) < STRIPE_RUN { RISING } else { ' ' }).collect()
}

/// Draws the banner `alert` across the top centre, `age` seconds into its showing: opening from its middle, its
/// stripes marching outward, closing at its end; still with reduced motion.
pub fn draw(canvas: &mut Canvas, (alert, age): (&Alert, f64), labels: Labels, still: bool) {
    let title = title(alert.pattern, labels);
    let more = if alert.more > 0 { format!("  +{} MORE", alert.more) } else { String::new() };
    let name = format!("{}{more}", alert.name);
    let width = canvas.width as i32;
    let inner = (title.width() + 2 * (STRIPE + 2)).max(name.width() + 4).min(canvas.width.saturating_sub(4)) as i32;
    let left_end = ALERT.as_secs_f64() - age;
    let open = if still { 1.0 } else { (age / WIPE).min(left_end / WIPE).clamp(0.0, 1.0) };
    let shown = ((f64::from(inner) * open).round() as i32).max(2);
    let x = (width - shown - 2) / 2;
    let line = "─".repeat(shown as usize);
    let (frame, heading): (Rgb, Rgb) = match alert.pattern {
        Pattern::Blue => (hue::accent(), hue::bad()),
        Pattern::Orange => (hue::accent(), hue::busy()),
    };
    canvas.hush(x, 0, shown as usize + 2, ROWS as usize);
    canvas.put(x, 0, &format!("┌{line}┐"), frame, None, false);
    for row in 1..ROWS - 1 {
        canvas.put(x, row, &format!("│{}│", " ".repeat(shown as usize)), frame, None, false);
    }
    canvas.put(x, ROWS - 1, &format!("└{line}┘"), frame, None, false);
    if open < 1.0 {
        return;
    }
    let step = if still { 0 } else { (age * MARCH) as usize };
    let side = ((inner as usize).saturating_sub(title.width() + 4) / 2).min(STRIPE);
    let heading_left = x + 1 + (inner - title.width() as i32) / 2;
    let stripe = stripes(side, step);
    let back: String = stripes(side, step).chars().rev().collect();
    canvas.put(heading_left - 2 - side as i32, 1, &back, hue::accent(), None, false);
    canvas.put(heading_left, 1, &cut(&title, inner as usize), heading, None, true);
    canvas.put(heading_left + title.width() as i32 + 2, 1, &stripe, hue::accent(), None, false);
    let name = cut(&name, inner.saturating_sub(2) as usize);
    canvas.put(x + 1 + (inner - name.width() as i32) / 2, 2, &name, hue::accent(), None, false);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn suite(failed: usize, status: Status) -> Suite {
        let runner = lazyrunner_core::run::suites::Runner::Npm { dir: "/work/web".into(), vitest: true };
        let mut suite = Suite::new("web:cart", "Cart.spec", runner);
        (suite.failed, suite.status) = (failed, status);
        suite
    }

    #[test]
    fn banners_queue_two_seconds_each_and_never_overlap() {
        let start = Instant::now();
        let mut alerts = Alerts::default();
        alerts.raise(Pattern::Blue, "Orders.Tests");
        alerts.raise(Pattern::Orange, "Billing.Tests");
        alerts.settle(start);
        assert_eq!(alerts.shown(start).map(|(alert, _)| alert.name.as_str()), Some("Orders.Tests"));
        let later = start + ALERT + Duration::from_millis(100);
        alerts.settle(later);
        let (alert, age) = alerts.shown(later).unwrap();
        assert_eq!((alert.name.as_str(), alert.pattern), ("Billing.Tests", Pattern::Orange));
        assert!((age - 0.1).abs() < 1e-6, "it began where the first ended: {age}");
        alerts.settle(later + ALERT);
        assert!(alerts.shown(later + ALERT).is_none() && !alerts.moving());
    }

    #[test]
    fn past_the_queue_the_last_banner_counts_the_rest() {
        let mut alerts = Alerts::default();
        for at in 0..9 {
            alerts.raise(Pattern::Blue, &format!("Suite{at}"));
        }
        assert_eq!(alerts.queue.len(), MOST_WAITING + 1);
        assert_eq!(alerts.queue.back().map(|alert| alert.more), Some(5));
    }

    #[test]
    fn a_rise_is_blue_and_a_pass_after_a_failure_is_orange_only_when_flaky() {
        let mut alerts = Alerts::default();
        alerts.note(&suite(1, Status::Failed), true, None);
        assert_eq!(alerts.queue.back().map(|alert| alert.pattern), Some(Pattern::Blue));
        alerts.note(&suite(0, Status::Passed), false, None);
        assert_eq!(alerts.queue.len(), 1, "passing again with no flaky test: nothing");
    }

    #[test]
    fn a_suite_failing_on_flaky_tests_or_passing_again_on_the_same_code_is_orange() {
        use lazyrunner_core::run::suites::TestResult;
        let result = |outcome| TestResult {
            name: "Cart.Case".into(),
            outcome,
            ms: 1.0,
            message: String::new(),
            stack: String::new(),
        };
        let mut history = SuiteHistory::default();
        history.record(Some("same"), &[result(Outcome::Failed)]);
        history.record(Some("same"), &[result(Outcome::Passed)]);
        let mut failing = suite(1, Status::Failed);
        failing.tests = vec![result(Outcome::Failed)];
        let mut alerts = Alerts::default();
        alerts.note(&failing, true, Some(&history));
        assert_eq!(alerts.queue.back().map(|alert| alert.pattern), Some(Pattern::Orange), "only flaky tests failed");
        let mut passing = suite(0, Status::Passed);
        passing.tests = vec![result(Outcome::Passed)];
        alerts.note(&passing, false, Some(&history));
        assert_eq!(alerts.queue.len(), 2, "passed again on the same code: unconfirmed");
        alerts.note(&passing, false, Some(&history));
        assert_eq!(alerts.queue.len(), 2, "once");
    }
}
