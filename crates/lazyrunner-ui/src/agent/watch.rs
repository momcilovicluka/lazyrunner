//! `watch` (`{"agent": {"v": 1, "op": "watch", "args": {"events": ["app", "build", "tests", "log", "requests",
//! "branch"], "min_level": "info"}}}`): the client keeps the connection, and after the answer gets a JSON line for each
//! thing that happens until it closes it - first the state of what it watches (each app, the tests, the branch), then
//! each change as it comes: an app's state, a build starting and ending, a test run, the apps' output lines (ANSI
//! taken out, blank ones left out, `min_level` and up), each request served, the branch. `{"type": "bye"}` when
//! lazyrunner quits. Nothing is worked out while nobody watches.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use lazyrunner_core::output::{Level, OutputLine, strip_ansi};
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::suites::Outcome;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use super::Refusal;

const APP: &str = "app";
const BUILD: &str = "build";
const TESTS: &str = "tests";
const LOG: &str = "log";
const REQUESTS: &str = "requests";
const BRANCH: &str = "branch";
/// What a client can watch.
pub const KINDS: [&str; 6] = [APP, BUILD, TESTS, LOG, REQUESTS, BRANCH];
/// A request's event type (its kind is `requests`).
const REQUEST: &str = "request";
const BYE: &str = "bye";
/// The output lines below this level aren't sent unless asked for.
const DEFAULT_LEVEL: Level = Level::Info;
const LEVELS: [(&str, Level); 4] =
    [("debug", Level::Debug), ("info", Level::Info), ("warn", Level::Warn), ("error", Level::Error)];
/// A test run's failed tests named at most.
const FAILING: usize = 5;
/// The output lines (per app) or requests one turn sends at most: a burst's older ones are counted, not sent.
const BURST: usize = 200;
/// The digits a branch's ticket number has (`fix/1234-login` is 1234).
const TICKET_DIGITS: std::ops::RangeInclusive<usize> = 3..=9;
const HINT: &str = "one JSON line follows per event until you close the connection - first the state of what you \
                    watch, then each change; {\"type\": \"bye\"} when lazyrunner quits";

/// What a watch asks for, checked: the answer before the events follow.
pub fn check(args: &Value) -> Result<Value, Refusal> {
    let kinds = kinds(args)?;
    let level = min_level(args)?;
    Ok(json!({ "events": kinds, "min_level": level_name(level), "hint": HINT }))
}

fn kinds(args: &Value) -> Result<Vec<&'static str>, Refusal> {
    let wrong = || ("bad_args", format!("\"events\" is a list of some of {}", KINDS.join(", ")));
    match &args["events"] {
        Value::Null => Ok(KINDS.to_vec()),
        Value::Array(list) => list
            .iter()
            .map(|kind| KINDS.iter().find(|known| kind.as_str() == Some(**known)).copied().ok_or_else(wrong))
            .collect(),
        _ => Err(wrong()),
    }
}

fn min_level(args: &Value) -> Result<Level, Refusal> {
    match args["min_level"].as_str() {
        None => Ok(DEFAULT_LEVEL),
        Some(name) => level_named(name).ok_or_else(|| {
            let names: Vec<&str> = LEVELS.iter().map(|(name, _)| *name).collect();
            ("bad_args", format!("\"min_level\" is one of {}", names.join(", ")))
        }),
    }
}

pub(crate) fn level_named(name: &str) -> Option<Level> {
    LEVELS.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)).map(|(_, level)| *level)
}

pub(crate) fn level_name(level: Level) -> &'static str {
    LEVELS.iter().find(|(_, known)| *known == level).map_or("info", |(name, _)| name)
}

/// An app as a watcher sees it.
pub(crate) fn app_event(controller: &Controller, index: usize) -> Value {
    let (app, state) = (&controller.apps[index], &controller.states[index]);
    json!({
        "type": APP,
        "key": app.key,
        "name": app.name,
        "status": state.status.name(),
        "up": state.is_up(),
        "building": controller.building.as_ref().is_some_and(|job| job.key == app.key),
        "port": controller.port(&app.key),
        "errors": state.errors,
    })
}

/// The tests as a watcher sees them: running, done or not run, the totals and the first failed tests' names.
pub(crate) fn tests_event(controller: &Controller) -> Value {
    let totals = controller.test_totals();
    let state = match () {
        _ if controller.tests_active() => "running",
        _ if totals.ran > 0 => "done",
        _ => "not_run",
    };
    let failing: Vec<&str> = controller
        .suites
        .iter()
        .flatten()
        .flat_map(|suite| &suite.tests)
        .filter(|test| test.outcome == Outcome::Failed)
        .map(|test| test.name.as_str())
        .take(FAILING)
        .collect();
    json!({
        "type": TESTS,
        "state": state,
        "passed": totals.passed,
        "failed": totals.failed,
        "skipped": totals.skipped,
        "did_not_run": totals.errors,
        "failing": failing,
    })
}

/// The ticket number a branch's name carries - its first run of 3 to 9 digits (`fix/1234-login` is 1234).
pub(crate) fn ticket(branch: &str) -> Option<u64> {
    branch.split(|c: char| !c.is_ascii_digit()).find(|digits| TICKET_DIGITS.contains(&digits.len()))?.parse().ok()
}

fn branch_event(controller: &Controller) -> Value {
    json!({ "type": BRANCH, "branch": controller.branch, "ticket": ticket(&controller.branch) })
}

/// When `born` was, on the wall clock, in milliseconds since 1970.
fn wall_millis(born: Instant, now: Instant) -> u64 {
    let wall = SystemTime::now().checked_sub(now.saturating_duration_since(born)).unwrap_or(UNIX_EPOCH);
    wall.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_millis() as u64
}

/// An output line as a watcher sees it, or none for a blank one.
fn log_event(key: &str, line: &OutputLine, now: Instant) -> Option<(Value, Level)> {
    let text = strip_ansi(&line.text);
    let text = text.trim_end();
    if text.trim().is_empty() {
        return None;
    }
    let level = line.severity();
    let event =
        json!({ "type": LOG, "app": key, "level": level_name(level), "text": text, "at": wall_millis(line.born, now) });
    Some((event, level))
}

/// The kind a watcher asks for to get `event`.
fn kind_of(event: &Value) -> &str {
    match event["type"].as_str().unwrap_or_default() {
        REQUEST => REQUESTS,
        other => other,
    }
}

struct Watcher {
    out: UnboundedSender<Value>,
    kinds: Vec<&'static str>,
    level: Level,
}

impl Watcher {
    fn wants(&self, event: &Value, level: Option<Level>) -> bool {
        self.kinds.contains(&kind_of(event)) && level.is_none_or(|level| level >= self.level)
    }

    fn send(&self, event: &Value, level: Option<Level>) {
        if self.wants(event, level) {
            let _ = self.out.send(event.clone());
        }
    }
}

/// What the watchers were last told, to tell them only what changed.
#[derive(Default)]
struct Seen {
    apps: Vec<Value>,
    tests: Value,
    branch: Value,
    /// Each app's output lines so far.
    lines: Vec<u64>,
    /// The last request's number.
    requests: u64,
}

impl Seen {
    fn now(controller: &Controller) -> Self {
        Self {
            apps: (0..controller.apps.len()).map(|index| app_event(controller, index)).collect(),
            tests: tests_event(controller),
            branch: branch_event(controller),
            lines: controller.states.iter().map(|state| state.output.total()).collect(),
            requests: controller.requests.seq,
        }
    }

    /// What changed since the last turn, each with its level when it's an output line.
    fn changes(&mut self, now: Instant, controller: &mut Controller) -> Vec<(Value, Option<Level>)> {
        let mut events: Vec<(Value, Option<Level>)> =
            std::mem::take(&mut controller.announced).into_iter().map(|event| (event, None)).collect();
        self.apps.resize(controller.apps.len(), Value::Null);
        self.lines.resize(controller.states.len(), 0);
        for (index, seen) in self.apps.iter_mut().enumerate() {
            let app = app_event(controller, index);
            if app != *seen {
                *seen = app.clone();
                events.push((app, None));
            }
        }
        for (event, seen) in [(tests_event(controller), &mut self.tests), (branch_event(controller), &mut self.branch)]
        {
            if event != *seen {
                *seen = event.clone();
                events.push((event, None));
            }
        }
        for (index, state) in controller.states.iter().enumerate() {
            let total = state.output.total();
            let from = self.lines[index].min(total);
            self.lines[index] = total;
            let first = from.max(total.saturating_sub(BURST as u64)) + 1;
            let key = &controller.apps[index].key;
            if first > from + 1 {
                events.push((json!({ "type": LOG, "app": key, "skipped": first - from - 1 }), None));
            }
            let lines = state.output.numbered(first, total).filter_map(|line| log_event(key, line, now));
            events.extend(lines.map(|(event, level)| (event, Some(level))));
        }
        let served = controller.requests.items.iter().filter(|request| request.seq > self.requests);
        let served: Vec<Value> = served
            .map(|request| {
                json!({
                    "type": REQUEST,
                    "app": request.app,
                    "method": request.method,
                    "path": request.path,
                    "status": request.status,
                    "ms": request.ms.round() as u64,
                })
            })
            .collect();
        self.requests = controller.requests.seq;
        events.extend(served.into_iter().rev().take(BURST).rev().map(|event| (event, None)));
        events
    }
}

/// The clients watching.
#[derive(Default)]
pub struct Watchers {
    list: Vec<Watcher>,
    seen: Seen,
}

impl Watchers {
    /// A client that asked to watch (`asked`: what `check` answered it): it gets the state of what it watches first.
    pub fn add(&mut self, out: UnboundedSender<Value>, asked: &Value, controller: &mut Controller) {
        if self.list.is_empty() {
            controller.announced.clear();
            self.seen = Seen::now(controller);
        }
        let kinds = asked["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|kind| KINDS.iter().find(|known| kind.as_str() == Some(**known)).copied())
            .collect();
        let level = asked["min_level"].as_str().and_then(level_named).unwrap_or(DEFAULT_LEVEL);
        let watcher = Watcher { out, kinds, level };
        let state = self.seen.apps.iter().chain([&self.seen.tests, &self.seen.branch]);
        for event in state {
            watcher.send(event, None);
        }
        self.list.push(watcher);
    }

    /// What happened since the last turn, to each watcher that wants it; one that closed its connection is let go.
    pub fn emit(&mut self, now: Instant, controller: &mut Controller) {
        self.list.retain(|watcher| !watcher.out.is_closed());
        if self.list.is_empty() {
            controller.announced.clear();
            return;
        }
        for (event, level) in self.seen.changes(now, controller) {
            for watcher in &self.list {
                watcher.send(&event, level);
            }
        }
    }

    /// lazyrunner quits: each watcher is told, and let go. True when there was one to tell.
    pub fn bye(&mut self) -> bool {
        let told = !self.list.is_empty();
        for watcher in self.list.drain(..) {
            let _ = watcher.out.send(json!({ "type": BYE }));
        }
        told
    }
}

#[cfg(test)]
mod tests {
    use lazyrunner_core::output::Hue;
    use lazyrunner_core::run::app::Status;
    use tokio::sync::mpsc;

    use super::*;

    fn received(rx: &mut mpsc::UnboundedReceiver<Value>) -> Vec<Value> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    fn watch(watchers: &mut Watchers, controller: &mut Controller, args: Value) -> mpsc::UnboundedReceiver<Value> {
        let (tx, rx) = mpsc::unbounded_channel();
        watchers.add(tx, &check(&args).unwrap(), controller);
        rx
    }

    #[tokio::test]
    async fn a_watcher_gets_the_state_first_then_each_change_once() {
        let (_temp, mut controller) = super::super::testing::controller("watch-changes");
        let mut watchers = Watchers::default();
        let mut rx = watch(&mut watchers, &mut controller, json!({}));
        let first = received(&mut rx);
        assert_eq!(first.len(), controller.apps.len() + 2, "every app, the tests and the branch: {first:?}");
        assert_eq!(first[0]["type"], "app");
        assert_eq!(first[0]["status"], "stopped");
        assert_eq!(first[controller.apps.len()]["state"], "not_run");
        assert_eq!(first.last().unwrap()["branch"], "main");

        let now = Instant::now();
        watchers.emit(now, &mut controller);
        assert!(received(&mut rx).is_empty(), "nothing changed, nothing sent");

        controller.states[0].status = Status::Running;
        controller.states[0].output.push("\u{1b}[32minfo\u{1b}[0m: Now listening", now);
        controller.states[0].output.push("   ", now);
        controller.states[0].output.push_hued("fail: Order 9 was not found", Some(Hue::Red), now);
        controller.states[0].output.push("DEBUG a query", now);
        controller.branch = "fix/4821-login".into();
        controller.announced.push(json!({ "type": "build", "state": "started", "app": "orders" }));
        watchers.emit(now, &mut controller);
        let events = received(&mut rx);
        let types: Vec<&str> = events.iter().map(|event| event["type"].as_str().unwrap()).collect();
        assert_eq!(types, ["build", "app", "branch", "log", "log"], "{events:?}");
        assert_eq!(events[1]["status"], "running");
        assert_eq!(events[2]["ticket"], 4821);
        assert_eq!(events[3]["text"], "info: Now listening", "no ANSI, no blank line");
        assert_eq!((events[4]["level"].as_str(), events[4]["app"].as_str()), (Some("error"), Some("orders")));
        assert!(events.iter().all(|event| event["text"] != "DEBUG a query"), "below min_level");
        watchers.emit(now, &mut controller);
        assert!(received(&mut rx).is_empty(), "each change once");
    }

    #[tokio::test]
    async fn a_watcher_gets_only_what_it_asked_for_and_goes_when_it_closes() {
        let (_temp, mut controller) = super::super::testing::controller("watch-kinds");
        let mut watchers = Watchers::default();
        let mut builds = watch(&mut watchers, &mut controller, json!({ "events": ["build"] }));
        let logs = watch(&mut watchers, &mut controller, json!({ "events": ["log"], "min_level": "debug" }));
        assert!(received(&mut builds).is_empty(), "no state to give for builds");
        let now = Instant::now();
        controller.states[1].output.push("DEBUG a query", now);
        controller.announced.push(json!({ "type": "build", "state": "passed", "app": "orders" }));
        watchers.emit(now, &mut controller);
        assert_eq!(received(&mut builds), [json!({ "type": "build", "state": "passed", "app": "orders" })]);
        drop(logs);
        watchers.emit(now, &mut controller);
        assert_eq!(watchers.list.len(), 1, "the closed one is let go");
        assert!(watchers.bye());
        assert_eq!(received(&mut builds), [json!({ "type": "bye" })]);
        assert!(watchers.list.is_empty());
    }

    #[test]
    fn what_a_watch_asks_for_is_checked() {
        assert_eq!(check(&json!({})).unwrap()["events"], json!(KINDS));
        assert!(check(&json!({ "events": ["app", "weather"] })).is_err());
        assert!(check(&json!({ "min_level": "loud" })).is_err());
        assert_eq!(check(&json!({ "min_level": "WARN" })).unwrap()["min_level"], "warn");
    }

    #[test]
    fn a_branch_names_its_ticket_by_its_first_number() {
        assert_eq!(ticket("fix/15260-stale-state"), Some(15260));
        assert_eq!(ticket("feature/42-x"), None, "too short to be a ticket");
        assert_eq!(ticket("main"), None);
        assert_eq!(ticket("release/2026.12-123456"), Some(2026));
    }
}
