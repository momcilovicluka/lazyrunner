//! `b` on a request in `H` (#121): the form and what's wrong with it, the question before a burst that changes data,
//! the figures live and once it's over, the verdict against the last burst, the baseline and another worktree, `Esc`
//! stopping it at once, what moves and nothing with reduced motion, and the agent's `burst`.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lazyrunner_core::changelog::VERSION;
use lazyrunner_core::run::Event;
use lazyrunner_core::run::app::Status;
use lazyrunner_core::run::burst::{Length, Settings};
use lazyrunner_core::run::burst_figures::{Ending, Latency, bucket};
use lazyrunner_core::run::burst_summary::{Load, Summary};
use lazyrunner_core::run::worktrees::{News, Worktree};
use lazyrunner_core::testing::{on_port, other_lazyrunner};
use serde_json::{Value, json};

use super::super::Overlay;
use super::super::burst::{Over, Run, Stage, View, compared, poll};
use super::{Screen, agent, screen, with_requests};

const WIDE: (u16, u16) = (130, 26);
const PATIENCE: Duration = Duration::from_secs(20);
const FIX: &str = "/work/sample-fix";

/// A server that answers every request with `status`, or never.
pub(super) fn serve(status: Option<u16>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let answer = move |stream: TcpStream| {
        let mut stream = BufReader::new(stream);
        let mut line = String::new();
        while stream.read_line(&mut line).is_ok_and(|read| read > 0) {
            if line == "\r\n"
                && let Some(status) = status
                && write!(stream.get_mut(), "HTTP/1.1 {status} X\r\nContent-Length: 2\r\n\r\nok").is_err()
            {
                return;
            }
            line.clear();
        }
    };
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || answer(stream));
        }
    });
    port
}

/// The requests open, Orders running here on `port`.
pub(super) fn opened(label: &str, port: u16) -> Screen {
    opened_with(label, port, json!({}))
}

pub(super) fn opened_with(label: &str, port: u16, settings: Value) -> Screen {
    let mut screen = screen(label, settings);
    with_requests(&mut screen);
    let orders = screen.controller.apps.iter().position(|app| app.key == "orders").unwrap();
    screen.controller.states[orders].status = Status::Running;
    on_port(&mut screen.controller, "orders", port);
    screen.press("H");
    screen
}

fn view(screen: &Screen) -> &View {
    match &screen.ui.overlay {
        Some(Overlay::Burst(view)) => view,
        _ => panic!("the burst isn't open"),
    }
}

pub(super) fn run(screen: &mut Screen) -> &mut Run {
    screen.ui.burst.run.as_mut().expect("a burst")
}

/// Waits for the burst's end, as the loop's ticks do.
pub(super) fn finish(screen: &mut Screen) {
    let started = Instant::now();
    while screen.ui.burst.running() {
        assert!(started.elapsed() < PATIENCE, "the burst never ended");
        std::thread::sleep(Duration::from_millis(10));
        poll(&mut screen.ui, &mut screen.controller);
    }
}

/// A burst that took `p95` ms, `errors` of its 200 answers a 500.
pub(super) fn summary(at: i64, p95: f64, errors: usize) -> Summary {
    let (p50, p99) = (p95 / 3.0, p95 * 1.5);
    Summary {
        at,
        method: "GET".into(),
        endpoint: "/api/orders/{id}".into(),
        settings: Settings::default(),
        ending: Ending::Complete,
        elapsed_ms: 1840.0,
        sent: 200,
        done: 200,
        given_up: 0,
        errors,
        rate: 108.7,
        latency: Some(Latency { avg: p50, p50, p95, p99, max: p99 + 20.0 }),
        statuses: [(200, 200 - errors), (500, errors)].into_iter().filter(|(_, count)| *count > 0).collect(),
        failures: Default::default(),
        first_failure: None,
        histogram: Vec::new(),
        load: Some(Load { cpu: 34.0, cpu_max: 61.0, memory: 290.0, memory_max: 312.0 }),
    }
}

/// The finished burst shown as if it had been `summary`, against the ones before it.
pub(super) fn shown(screen: &mut Screen, summary: Summary, baseline: Option<&Summary>, last: Option<&Summary>) {
    let at = screen.ui.now;
    let run = run(screen);
    run.figures.elapsed = Duration::from_millis(1840);
    (run.figures.done, run.figures.errors) = (summary.done, summary.errors);
    run.figures.rate = summary.rate;
    run.figures.latency = summary.latency;
    run.figures.histogram.iter_mut().for_each(|bar| bar.count = 0);
    let latency = summary.latency.unwrap();
    for (ms, count) in [(latency.p50, 120), (latency.p95 / 2.0, 50), (latency.p95, 24), (latency.p99, 6)] {
        run.figures.histogram[bucket(ms)].count += count;
    }
    run.figures.statuses = summary.statuses.clone();
    let against = compared(&summary, baseline, last);
    run.over = Some(Over { summary, against, at, marked: false });
}

#[tokio::test]
async fn b_opens_a_form_that_says_whats_wrong_with_it() {
    let mut screen = opened("burst-form", 1);
    screen.press("b");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("How many") && frame.contains("200▏ requests"), "{frame}");
    insta::assert_snapshot!("burst_form", frame);
    screen.press("Backspace Backspace Backspace 9 9 9 9 9 Enter");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("✗ a burst has at most 10000 requests, not 99999"), "{frame}");
    screen.press("Space");
    assert!(screen.render(WIDE.0, WIDE.1).contains("10▏ seconds"), "for a time instead");
    screen.press("Down Backspace Backspace Enter");
    assert!(screen.render(WIDE.0, WIDE.1).contains("how many at once is a whole number"));
    screen.press("Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))), "back to the requests");
}

#[tokio::test]
async fn an_app_that_isnt_running_gets_no_burst() {
    let mut screen = opened("burst-stopped", 1);
    let orders = screen.controller.apps.iter().position(|app| app.key == "orders").unwrap();
    screen.controller.states[orders].status = Status::Stopped;
    screen.press("b");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))));
    assert_eq!(screen.last_log(), "No burst: Orders isn't running - start it first.");
}

#[tokio::test]
async fn a_burst_runs_and_the_next_one_is_compared_with_it_and_with_the_baseline() {
    let mut screen = opened("burst-run", serve(Some(200)));
    screen.press("b Enter");
    assert!(matches!(view(&screen).stage, Stage::Watching));
    finish(&mut screen);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("200 answered") && frame.contains("200 ×200"), "{frame}");
    assert!(frame.contains("The first burst of this endpoint here"), "{frame}");
    assert!(screen.last_log().starts_with("⚒ GET /api/orders/43: p95 "), "{}", screen.last_log());
    screen.press("m");
    assert!(run(&mut screen).over.as_ref().unwrap().marked);
    screen.press(".");
    finish(&mut screen);
    let with: Vec<String> =
        run(&mut screen).over.as_ref().unwrap().against.iter().map(|(name, _)| name.clone()).collect();
    assert_eq!(with, ["the baseline"], "the last one is the baseline: said once");
    screen.press(".");
    finish(&mut screen);
    let with: Vec<String> =
        run(&mut screen).over.as_ref().unwrap().against.iter().map(|(name, _)| name.clone()).collect();
    assert_eq!(with, ["the baseline", "the last burst"]);
    screen.press("y");
    assert!(screen.last_log().contains("the burst"), "{}", screen.last_log());
    screen.press("Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))));
}

#[tokio::test]
async fn the_verdict_says_how_it_did_and_the_histogram_where_the_answers_were() {
    let mut screen = opened("burst-verdict", serve(Some(200)));
    screen.press("b Enter");
    finish(&mut screen);
    let (baseline, last) = (summary(1, 207.0, 0), summary(2, 150.0, 0));
    screen.controller.log.clear();
    shown(&mut screen, summary(3, 182.0, 0), Some(&baseline), Some(&last));
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("p95 182 ms · 12% faster than the baseline"), "{frame}");
    assert!(frame.contains("p95 182 ms · 21% slower than the last burst"), "{frame}");
    assert!(frame.contains("▲p95") && frame.contains("memory MB"), "the histogram and each measure: {frame}");
    insta::assert_snapshot!("burst_over", frame);
    shown(&mut screen, summary(3, 90.0, 30), None, Some(&last));
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("p95 90 ms · 40% faster than the last burst · errors 15%, were 0%"), "{frame}");
    run(&mut screen).figures.statuses = [(401, 200)].into();
    run(&mut screen).figures.first_failure = Some("connection refused".into());
    for (width, height) in [(60, 15), (80, 24), (200, 50)] {
        let frame = screen.render(width, height);
        assert!(frame.contains("p95 90 ms · 40% faster"), "the verdict stays at {width}x{height}: {frame}");
    }
}

#[tokio::test]
async fn a_burst_that_changes_data_is_asked_about_naming_how_often() {
    let mut screen = opened("burst-post", serve(Some(201)));
    let post = screen.controller.requests.items.iter_mut().find(|request| request.method == "POST").unwrap();
    post.sent_length = "52".into();
    screen.press("j j b Enter");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("Send POST /api/orders in sample 200 times?"), "{frame}");
    assert!(frame.contains("Its 52-byte body isn't in the log, so it's sent without one."), "{frame}");
    insta::assert_snapshot!("burst_asks", frame);
    screen.press("Enter");
    assert!(matches!(view(&screen).stage, Stage::Form(_)), "Enter isn't a yes");
    assert!(screen.ui.burst.run.is_none());
    screen.press("Enter y");
    finish(&mut screen);
    assert_eq!(run(&mut screen).figures.statuses.get(&201), Some(&200));
}

#[tokio::test]
async fn esc_stops_it_at_once_and_what_was_stopped_isnt_kept() {
    let mut screen = opened("burst-stop", serve(None));
    screen.press("b Enter");
    screen.render(WIDE.0, WIDE.1);
    screen.press("h");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))) && screen.ui.burst.running(), "it goes on");
    screen.press("j b");
    assert_eq!(view(&screen).request.path, "/api/orders/43", "the one under way, whatever is picked");
    screen.press("Esc");
    let over = run(&mut screen).over.as_ref().expect("over at once");
    assert_eq!((over.summary.ending, over.against.len()), (Ending::Stopped, 0));
    assert!(screen.render(WIDE.0, WIDE.1).contains("Stopped: it isn't kept, nor compared with."));
    screen.press("m");
    assert!(screen.last_log().contains("can't be a baseline"), "{}", screen.last_log());
}

#[tokio::test]
async fn answers_that_refuse_whos_asking_are_said() {
    let mut screen = opened("burst-401", serve(Some(401)));
    screen.press("b Enter");
    finish(&mut screen);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("the app's log keeps no Authorization header, so none was sent"), "{frame}");
}

#[tokio::test]
async fn requests_fly_to_the_app_and_wait_there_and_nothing_moves_with_reduced_motion() {
    let mut screen = opened("burst-motion", serve(None));
    screen.ui.motion.enabled = true;
    screen.press("b Enter");
    let started = Instant::now();
    while run(&mut screen).figures.in_flight < 10 {
        assert!(started.elapsed() < PATIENCE);
        screen.render(WIDE.0, WIDE.1);
    }
    std::thread::sleep(Duration::from_millis(150));
    let frame = screen.render(WIDE.0, WIDE.1);
    // On a busy machine they may have waited long enough to be drawn as slow ones.
    assert!(frame.contains("•▐") || frame.contains("●▐"), "they wait at the app: {frame}");
    assert_eq!(screen.ui.next_change(&screen.controller), Some(screen.ui.now), "every frame is drawn");
    let mut still = opened_with("burst-still", serve(None), json!({ "reducedMotion": true }));
    still.ui.motion.enabled = true;
    still.press("b Enter");
    let frame = still.render(WIDE.0, WIDE.1);
    assert!(!frame.contains('•') && !frame.contains("●▐") && frame.contains("in flight"), "{frame}");
    assert_eq!(still.ui.next_change(&still.controller), None);
}

/// Another lazyrunner on `FIX` whose Orders answers on `port`.
pub(super) fn with_another(screen: &mut Screen, port: u16) {
    let state_dir = screen.controller.paths().state_dir.clone();
    let here = (FIX, screen.controller.project.id.as_str(), VERSION);
    other_lazyrunner(&state_dir, here, &[("orders", "up", port)]);
    let tree = |path: PathBuf, branch: &str| Worktree { path, branch: Some(branch.into()), ..Worktree::default() };
    let worktrees = vec![tree(screen.controller.root.clone(), "main"), tree(Path::new(FIX).into(), "fix/login")];
    let generation = screen.controller.worktrees.generation;
    let news = News::Listed { worktrees: Some(worktrees), free: None };
    screen.controller.handle(Event::Worktrees { generation, news });
}

#[tokio::test]
async fn the_same_burst_goes_to_another_worktree_and_is_compared_with_this_ones() {
    let mut screen = opened("burst-there", serve(Some(200)));
    with_another(&mut screen, serve(Some(200)));
    screen.press("b Enter");
    finish(&mut screen);
    let ours = run(&mut screen).over.as_ref().unwrap().summary.clone();
    for key in ["C", "."] {
        screen.press(key);
        finish(&mut screen);
        let run = run(&mut screen);
        let (there, compared_with) = run.there.as_ref().unwrap();
        assert_eq!((there.name.as_str(), compared_with), ("sample-fix", &Some(ours.clone())), "after {key}");
        assert_eq!(run.over.as_ref().unwrap().against[0].0, "sample-fix");
        let frame = screen.render(WIDE.0, WIDE.1);
        assert!(frame.contains("here: p95 ") && frame.contains("sample-fix → here"), "whose figures: {frame}");
    }
    screen.press("m");
    assert!(screen.last_log().contains("The baseline is this worktree's"), "{}", screen.last_log());
    assert_eq!(screen.controller.bursts_of("orders", &ours).last, Some(ours), "another worktree's isn't kept here");
}

#[tokio::test]
async fn an_agents_burst_is_planned_confirmed_and_compared_when_its_done() {
    let mut screen = opened("burst-agent", 47201);
    with_another(&mut screen, 47301);
    let args = json!({ "id": 1, "requests": 50, "at_once": 5, "headers": ["Authorization"] });
    let plan = agent(&mut screen, "burst", args, None)["result"].clone();
    assert_eq!(plan["url"], "http://localhost:47201/api/orders/42", "{plan}");
    let settings: Settings = serde_json::from_value(plan["settings"].clone()).unwrap();
    assert_eq!((settings.length, settings.concurrency), (Length::Requests(50), 5));
    let logged = "▸ claude-code · sample: burst GET /api/orders/42: 50 requests, 5 at once (headers Authorization)";
    assert_eq!(screen.last_log(), logged);
    agent(&mut screen, "burst_done", json!({}), None);
    let with = agent(&mut screen, "burst", json!({ "id": 1, "with": "sample-fix" }), None);
    assert_eq!(with["result"]["there"]["url"], "http://localhost:47301/api/orders/42", "{with}");
    agent(&mut screen, "burst_done", json!({}), None);
    for (args, said) in [
        (json!({ "id": 1, "requests": 5, "seconds": 5 }), "not both"),
        (json!({ "id": 1, "requests": 20000 }), "at most 10000 requests"),
        (json!({ "id": 1, "at_once": "many" }), "\"at_once\" is a whole number"),
    ] {
        let refused = agent(&mut screen, "burst", args, None);
        assert_eq!(refused["code"], "bad_args", "{refused}");
        assert!(refused["error"].as_str().unwrap().contains(said), "{refused}");
    }
    let post = agent(&mut screen, "burst", json!({ "id": 2 }), None);
    assert_eq!(post["code"], "needs_confirm", "{post}");
    assert!(post["error"].as_str().unwrap().contains("a burst of POST /api/orders - 200 requests, 10 at once"));
    assert_eq!(agent(&mut screen, "burst_load", json!({ "app": "orders" }), None)["ok"], true);

    let done = |summary: Summary| json!({ "app": "orders", "method": "GET", "path": "/api/orders/42", "summary": summary, "there": null });
    let first = agent(&mut screen, "burst_done", done(summary(1, 200.0, 0)), None);
    assert_eq!(first["result"]["compared"], json!([]), "{first}");
    let second = agent(&mut screen, "burst_done", done(summary(2, 176.0, 0)), None);
    let compared = &second["result"]["compared"][0];
    assert_eq!((compared["with"].as_str(), compared["verdict"].as_str()), (Some("the last burst"), Some("better")));
    assert!(screen.last_log().ends_with("GET /api/orders/42: p95 176 ms · 12% faster than the last burst"));
    let mut both = done(summary(3, 176.0, 0));
    (both["there"], both["with"]) = (json!(summary(3, 220.0, 0)), json!("main"));
    let both = agent(&mut screen, "burst_done", both, None);
    assert_eq!(both["result"]["compared"][0]["line"], "p95 176 ms · 20% faster than main", "{both}");
}

#[tokio::test]
async fn another_worktrees_burst_with_none_here_to_compare_it_with_says_so() {
    let mut screen = opened("burst-nothing", serve(None));
    with_another(&mut screen, serve(Some(200)));
    screen.press("b Enter Esc C");
    finish(&mut screen);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("This worktree's own burst was stopped or got no answer"), "{frame}");
}

#[tokio::test]
async fn only_one_burst_runs_at_a_time_whoever_starts_it() {
    let mut screen = opened("burst-one", serve(None));
    let plan = |screen: &mut Screen| agent(screen, "burst", json!({ "id": 1 }), None);
    assert_eq!(plan(&mut screen)["ok"], true);
    let second = plan(&mut screen);
    assert!(second["error"].as_str().unwrap().contains("claude-code · sample's burst is under way"), "{second}");
    screen.press("b Enter");
    assert!(screen.render(WIDE.0, WIDE.1).contains("burst is under way: try again once"));
    screen.ui.now += Duration::from_secs(10);
    agent(&mut screen, "burst_load", json!({ "app": "orders" }), None);
    screen.ui.now += Duration::from_secs(10);
    assert_eq!(plan(&mut screen)["code"], "refused", "it was heard from");
    assert_eq!(agent(&mut screen, "burst_done", json!({}), None)["ok"], true);
    screen.press("Enter");
    assert!(screen.ui.burst.running());
    let during = plan(&mut screen);
    assert!(during["error"].as_str().unwrap().contains("the user's own burst is under way"), "{during}");
    screen.press("Esc");
    assert_eq!(plan(&mut screen)["ok"], true);
    screen.ui.now += Duration::from_secs(16);
    assert_eq!(plan(&mut screen)["ok"], true, "one never heard from again is over");
}

#[tokio::test]
async fn an_agents_keys_dont_say_yes_for_the_user() {
    let mut screen = opened("burst-keys", serve(Some(201)));
    let pressed = agent(&mut screen, "press_keys", json!({ "keys": "j j b Enter y" }), None);
    let why = pressed["error"].as_str().unwrap();
    assert!(why.contains("a burst of POST /api/orders - 200 requests, 10 at once?"), "{pressed}");
    assert!(matches!(view(&screen).stage, Stage::Asking(..)) && screen.ui.burst.run.is_none());
    let confirmed = agent(&mut screen, "press_keys", json!({ "keys": "y", "confirm": true }), None);
    assert_eq!(confirmed["ok"], true, "{confirmed}");
    finish(&mut screen);
}
