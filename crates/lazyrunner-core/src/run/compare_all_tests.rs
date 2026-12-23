//! Endpoints compared between two small servers of the test's own, on this machine.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::run::requests::{Finished, Requests};

/// Long enough for any of these on a busy machine.
const PATIENCE: Duration = Duration::from_secs(30);

/// An app's server: the requests it's answering, the most at once so far, and all it was sent.
#[derive(Default)]
struct Served {
    now: AtomicUsize,
    most: AtomicUsize,
    asked: Mutex<Vec<String>>,
}

/// A server that answers a request's head with `answer(head)`; none hangs up.
fn serve(answer: impl Fn(&str) -> Option<String> + Send + Sync + 'static) -> (String, Arc<Served>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let (served, answer) = (Arc::new(Served::default()), Arc::new(answer));
    let shared = Arc::clone(&served);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let (served, answer) = (Arc::clone(&shared), Arc::clone(&answer));
            std::thread::spawn(move || {
                let mut stream = BufReader::new(stream.unwrap());
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    if stream.read_line(&mut head).unwrap_or(0) == 0 {
                        return;
                    }
                }
                served.asked.lock().unwrap().push(head.clone());
                served.most.fetch_max(served.now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                let answer = answer(&head);
                served.now.fetch_sub(1, Ordering::SeqCst);
                let _ = answer.map(|answer| stream.get_mut().write_all(answer.as_bytes()));
            });
        }
    });
    (url, served)
}

fn answer(status: u16, body: &str) -> String {
    let length = body.len();
    format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n\r\n{body}")
}

/// A gate the servers wait at until it's opened.
#[derive(Default)]
struct Gate(Mutex<bool>, Condvar);

impl Gate {
    fn pass(&self) {
        let shut = self.1.wait_timeout_while(self.0.lock().unwrap(), PATIENCE, |open| !*open).unwrap();
        assert!(!shut.1.timed_out(), "never opened");
    }

    fn open(&self) {
        *self.0.lock().unwrap() = true;
        self.1.notify_all();
    }
}

fn request(app: &str, method: &str, path: &str) -> Request {
    let mut kept = Requests::default();
    let finished = Finished { method: method.into(), path: path.into(), status: 200, ..Finished::default() };
    kept.add(app, finished, jiff::ZonedDateTime::now());
    kept.items.pop_back().unwrap()
}

fn target(app: &str, path: &str, (here, there): (&str, &str)) -> Target {
    let headers = vec![("X-Tenant".to_string(), "shop".to_string())];
    let (here, there) = (format!("{here}{path}"), format!("{there}{path}"));
    Target { request: request(app, GET, path), headers, here, there }
}

fn wait_for(what: &str, is: impl Fn() -> bool) {
    let started = Instant::now();
    while !is() {
        assert!(started.elapsed() < PATIENCE, "no {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn answers(statuses: (u16, u16), ms: (f64, f64), counted: usize) -> Answers {
    let refused = [401, 403].contains(&statuses.0) && [401, 403].contains(&statuses.1);
    Answers { statuses, ms, counted, ignored: 0, first: None, cut: false, refused }
}

/// A snapshot of rows in these states, named `/0`, `/1`, ...
fn rows(states: Vec<State>) -> Snapshot {
    let row = |(at, state): (usize, State)| {
        let target = target("orders", &format!("/{at}"), ("http://localhost:1", "http://localhost:2"));
        Row { target: Arc::new(target), state }
    };
    Snapshot { rows: states.into_iter().enumerate().map(row).collect(), elapsed: Duration::ZERO, ending: None }
}

#[test]
fn every_endpoint_is_asked_in_both_and_the_ones_that_differ_come_first() {
    let app = |total: u32, stock: u16| {
        move |head: &str| match head.split(' ').nth(1).unwrap() {
            "/api/orders" => Some(answer(200, "[{\"id\":1}]")),
            "/api/orders/7" => Some(answer(200, &format!("{{\"id\":7,\"total\":{total}}}"))),
            "/api/stock" => Some(answer(stock, "{}")),
            _ => Some(answer(401, "{}")),
        }
    };
    let ((here, _), (there, asked)) = (serve(app(10, 500)), serve(app(12, 200)));
    let paths = ["/api/orders", "/api/me", "/api/orders/7", "/api/stock"];
    let targets = paths.map(|path| target("orders", path, (&here, &there))).to_vec();
    let all = CompareAll::start(targets, Vec::new()).unwrap();
    assert!(all.wait(PATIENCE));
    let snapshot = all.snapshot();
    assert_eq!((snapshot.ending, snapshot.finished(), snapshot.asking()), (Some(Ending::Complete), 4, 0));
    assert_eq!(snapshot.elapsed, all.snapshot().elapsed, "it stands still once it's over");
    let State::Done(orders) = &snapshot.rows[2].state else { panic!("{:?}", snapshot.rows[2].state) };
    assert_eq!((orders.statuses, orders.counted, orders.first.as_deref()), ((200, 200), 1, Some("$.total")));
    let State::Done(me) = &snapshot.rows[1].state else { panic!("{:?}", snapshot.rows[1].state) };
    assert!(me.refused, "both refused");
    let ranked = snapshot.ranked();
    assert_eq!(ranked[..2], [3, 2], "another status, then another body");
    let heads = asked.asked.lock().unwrap();
    assert!(heads.len() == 4 && heads.iter().all(|head| head.to_lowercase().contains("x-tenant: shop")), "{heads:?}");
}

#[test]
fn a_row_is_compared_again_in_full() {
    let ((here, _), (there, _)) =
        (serve(|_| Some(answer(200, "{\"total\":10}"))), serve(|_| Some(answer(200, "{\"total\":12}"))));
    let all = CompareAll::start(vec![target("orders", "/api/orders/7", (&here, &there))], Vec::new()).unwrap();
    assert!(all.wait(PATIENCE));
    let again = all.snapshot().rows[0].target.compare(&[]).unwrap();
    assert_eq!((again.counted, again.differences[0].at.as_str()), (1, "$.total"));
    assert_eq!(again.here.body, b"{\"total\":10}");
    let ignored = all.snapshot().rows[0].target.compare(&[Pattern::parse("$.total").unwrap()]).unwrap();
    assert!(ignored.same());
}

#[test]
fn an_app_that_hangs_up_fails_its_row_and_not_the_others() {
    let ((here, _), (there, _)) = (
        serve(|_| Some(answer(200, "{}"))),
        serve(|head| (!head.starts_with("GET /api/broken ")).then(|| answer(200, "{}"))),
    );
    let targets = ["/api/broken", "/api/orders"].map(|path| target("orders", path, (&here, &there))).to_vec();
    let all = CompareAll::start(targets, Vec::new()).unwrap();
    assert!(all.wait(PATIENCE));
    let snapshot = all.snapshot();
    let State::Failed(failure) = &snapshot.rows[0].state else { panic!("{:?}", snapshot.rows[0].state) };
    assert!(failure.here == Some(200) && failure.why.starts_with(&there), "{failure:?}");
    assert!(matches!(snapshot.rows[1].state, State::Done(_)));
    assert_eq!((snapshot.finished(), snapshot.ranked()), (2, vec![0, 1]));
}

#[test]
fn only_a_few_are_asked_at_once_and_fewer_of_one_app() {
    let gate = Arc::new(Gate::default());
    let held = || {
        let gate = Arc::clone(&gate);
        serve(move |_| {
            gate.pass();
            Some(answer(200, "{}"))
        })
    };
    let (there, _) = serve(|_| Some(answer(200, "{}")));
    let ((orders, first), (billing, second), (stock, third)) = (held(), held(), held());
    let apps = [("orders", &orders), ("billing", &billing), ("stock", &stock)];
    let each = |(app, here): (&str, &String)| {
        (0..5).map(|at| target(app, &format!("/api/{at}"), (here, &there))).collect::<Vec<_>>()
    };
    let all = CompareAll::start(apps.into_iter().flat_map(each).collect(), Vec::new()).unwrap();
    wait_for("four at once", || all.snapshot().asking() == AT_ONCE);
    let of = |app: &str| {
        let rows = all.snapshot().rows;
        rows.iter().filter(|row| row.state == State::Asking && row.target.request.app == app).count()
    };
    assert_eq!((of("orders"), of("billing"), of("stock")), (AT_ONCE_AN_APP, AT_ONCE_AN_APP, 0));
    gate.open();
    assert!(all.wait(PATIENCE));
    assert_eq!(all.snapshot().finished(), 15);
    for served in [first, second, third] {
        assert!(served.most.load(Ordering::SeqCst) <= AT_ONCE_AN_APP);
        assert_eq!(served.asked.lock().unwrap().len(), 5, "each once");
    }
}

/// Ten endpoints of an app whose answers wait for the gate: being compared, two of them asked.
fn holding(gate: &Arc<Gate>) -> (CompareAll, Arc<Served>) {
    let held = Arc::clone(gate);
    let (here, served) = serve(move |_| {
        held.pass();
        Some(answer(200, "{}"))
    });
    let targets = (0..10).map(|at| target("orders", &format!("/api/{at}"), (&here, &here))).collect();
    let all = CompareAll::start(targets, Vec::new()).unwrap();
    wait_for("both asked", || served.asked.lock().unwrap().len() == AT_ONCE_AN_APP);
    (all, served)
}

/// Opens the gate and waits until no worker is left: nothing holds what they share any more.
fn drained(gate: &Gate, shared: &std::sync::Weak<Shared>, owners: usize) {
    gate.open();
    wait_for("end of the workers", || shared.strong_count() == owners);
}

#[test]
fn once_stopped_nothing_more_is_sent_and_the_ones_asked_dont_count() {
    let gate = Arc::new(Gate::default());
    let (all, served) = holding(&gate);
    all.stop();
    assert_eq!(all.ended(), Some(Ending::Stopped));
    assert!(all.wait(Duration::ZERO));
    let shared = Arc::downgrade(&all.shared);
    drained(&gate, &shared, 1);
    let snapshot = all.snapshot();
    assert!(snapshot.rows.iter().all(|row| row.state == State::Waiting) && snapshot.finished() == 0);
    assert!(served.asked.lock().unwrap().len() <= 2 * AT_ONCE_AN_APP, "those asked end with their other half");
}

#[test]
fn dropping_it_stops_it() {
    let gate = Arc::new(Gate::default());
    let (all, served) = holding(&gate);
    let shared = Arc::downgrade(&all.shared);
    drop(all);
    drained(&gate, &shared, 0);
    assert!(served.asked.lock().unwrap().len() <= 2 * AT_ONCE_AN_APP);
}

#[test]
fn a_worker_that_breaks_off_fails_its_row() {
    let snapshot = rows(vec![State::Asking]);
    let board = Board { rows: snapshot.rows, started: Instant::now(), ended: None };
    let shared = Shared { ignore: Vec::new(), board: Mutex::new(board), changed: Condvar::new() };
    drop(Asking(&shared, 0));
    let board = shared.board();
    assert!(matches!(&board.rows[0].state, State::Failed(failure) if failure.why == BROKE_OFF));
    assert!(matches!(board.ended, Some((Ending::Complete, _))));
}

#[test]
fn only_gets_are_sent_and_only_when_there_are_some() {
    let refused = |targets| CompareAll::start(targets, Vec::new()).err().unwrap();
    assert!(refused(Vec::new()).starts_with("no GET endpoint to compare"));
    let post = Target {
        request: request("orders", "POST", "/api/orders"),
        ..target("orders", "/api/orders", ("http://localhost:1", "http://localhost:2"))
    };
    assert_eq!(refused(vec![post]), "POST /api/orders isn't a GET: compare it alone");
}

#[test]
fn the_worst_rank_first_and_the_ones_not_compared_last() {
    let failed = State::Failed(Arc::new(Failure { here: None, why: "refused".into() }));
    let even = (20.0, 25.0);
    let snapshot = rows(vec![
        State::Waiting,
        State::Done(answers((200, 200), even, 0)),
        State::Done(answers((401, 401), even, 0)),
        State::Done(Answers { cut: true, ..answers((200, 200), even, 0) }),
        State::Done(answers((200, 200), (20.0, 900.0), 0)),
        State::Done(answers((200, 200), (300.0, 20.0), 0)),
        State::Done(answers((200, 200), (900.0, 20.0), 0)),
        State::Done(answers((200, 200), even, 2)),
        State::Asking,
        State::Done(answers((200, 200), even, 30)),
        failed,
        State::Done(answers((200, 404), even, 1)),
        State::Done(answers((500, 200), even, 1)),
    ]);
    assert_eq!(snapshot.ranked(), [12, 11, 10, 9, 7, 6, 5, 4, 3, 2, 1, 0, 8]);
    assert_eq!(snapshot.rows[2].rank(), Some(Rank::Refused));
    assert_eq!((snapshot.finished(), snapshot.asking()), (11, 1));
}

#[test]
fn slower_takes_twice_as_long_and_a_tenth_of_a_second_more() {
    let slower = |here: f64, there: f64| answers((200, 200), (here, there), 0).slower();
    assert_eq!(slower(200.0, 100.0), Some(Side::Here));
    assert_eq!(slower(100.0, 200.0), Some(Side::There));
    assert_eq!(slower(190.0, 100.0), None, "not twice");
    assert_eq!(slower(90.0, 2.0), None, "nobody notices");
}
