//! Bursts sent to a small server of the test's own, on this machine.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use super::*;

/// Long enough for any of these bursts on a busy machine.
const PATIENCE: Duration = Duration::from_secs(30);

/// What a test's server was asked.
#[derive(Default)]
struct Seen {
    connections: AtomicUsize,
    requests: AtomicUsize,
    last: Mutex<String>,
}

/// A server that answers its nth request with `answer(n)`: none leaves it waiting, the connection open.
fn serve(answer: impl Fn(usize) -> Option<String> + Send + Sync + 'static) -> (String, Arc<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}/api/orders/42?token=x", listener.local_addr().unwrap().port());
    let (seen, answer) = (Arc::new(Seen::default()), Arc::new(answer));
    let shared = Arc::clone(&seen);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let (seen, answer) = (Arc::clone(&shared), Arc::clone(&answer));
            seen.connections.fetch_add(1, Ordering::SeqCst);
            std::thread::spawn(move || {
                let mut stream = BufReader::new(stream.unwrap());
                while let Some(asked) = read_request(&mut stream) {
                    *seen.last.lock().unwrap() = asked;
                    let Some(answer) = answer(seen.requests.fetch_add(1, Ordering::SeqCst)) else { continue };
                    if answer.is_empty() || stream.get_mut().write_all(answer.as_bytes()).is_err() {
                        return;
                    }
                }
            });
        }
    });
    (url, seen)
}

/// A request's head and body, as they came; none when the connection ended.
fn read_request(stream: &mut BufReader<TcpStream>) -> Option<String> {
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if stream.read_line(&mut head).ok()? == 0 {
            return None;
        }
    }
    let length = head.lines().find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length: ")?.parse().ok());
    let mut body = vec![0; length.unwrap_or(0)];
    stream.read_exact(&mut body).ok()?;
    Some(head + &String::from_utf8_lossy(&body))
}

fn answer(status: u16) -> String {
    format!("HTTP/1.1 {status} X\r\nContent-Length: 5\r\nLocation: http://example.com/\r\n\r\nhello")
}

fn get(url: &str) -> Target {
    Target { method: "GET".into(), url: url.into(), ..Target::default() }
}

fn requests(count: usize, concurrency: usize) -> Settings {
    Settings { length: Length::Requests(count), concurrency, ramp_up: Duration::ZERO }
}

fn wait_for(what: &str, is: impl Fn() -> bool) {
    let started = Instant::now();
    while !is() {
        assert!(started.elapsed() < PATIENCE, "no {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn refused(target: Target, settings: Settings) -> String {
    Burst::start(target, settings).err().unwrap()
}

#[test]
fn settings_out_of_a_bursts_limits_say_what_the_limit_is() {
    let error = |settings: Settings| settings.check().unwrap_err();
    let lasting = |time| Settings { length: Length::Seconds(time), ..Settings::default() };
    assert_eq!(Settings::default().check(), Ok(()));
    assert_eq!(requests(MAX_REQUESTS, MAX_CONCURRENCY).check(), Ok(()));
    assert_eq!(lasting(MAX_DURATION).check(), Ok(()));
    assert_eq!(error(requests(0, 1)), "a burst needs at least 1 request");
    assert_eq!(error(requests(10_001, 1)), "a burst has at most 10000 requests, not 10001");
    assert_eq!(error(requests(10, 0)), "a burst needs at least 1 request at once");
    assert_eq!(error(requests(10, 101)), "a burst has at most 100 requests at once, not 101");
    assert_eq!(error(lasting(Duration::ZERO)), "a burst needs to last longer than 0 s");
    assert_eq!(error(lasting(Duration::from_secs(61))), "a burst lasts at most 60 s, not 61 s");
    let ramped = Settings { ramp_up: Duration::from_secs(5), ..lasting(Duration::from_secs(5)) };
    assert_eq!(error(ramped), "the ramp-up (5 s) has to be shorter than the burst (5 s at most)");
}

#[test]
fn a_burst_goes_to_this_machine_only_and_only_as_a_request_that_can_be_sent() {
    let elsewhere = refused(get("http://example.com/api"), Settings::default());
    assert!(elsewhere.starts_with("http://example.com/api isn't an app's on this machine"), "{elsewhere}");
    let headers = vec![("X-Name".into(), "two\nlines".into())];
    let odd = refused(Target { headers, ..get("http://localhost:1/") }, Settings::default());
    assert!(odd.starts_with("GET http://localhost:1/ can't be sent"), "{odd}");
    assert!(refused(get("http://localhost:1/"), requests(0, 1)).contains("at least 1 request"));
    assert!(starts_at_once("GET") && starts_at_once("HEAD") && !starts_at_once("POST"));
}

#[test]
fn every_request_is_sent_once_over_the_workers_own_connections() {
    let (url, seen) = serve(|_| Some(answer(200)));
    let burst = Burst::start(get(&url), requests(120, 4)).unwrap();
    burst.sample(12.0, 300.0);
    assert!(burst.wait(PATIENCE));
    assert_eq!(seen.requests.load(Ordering::SeqCst), 120);
    assert!(seen.connections.load(Ordering::SeqCst) <= 4, "one a worker");
    let summary = burst.summary().unwrap();
    assert_eq!((summary.sent, summary.done, summary.given_up, summary.errors), (120, 120, 0, 0));
    assert_eq!((summary.ending, summary.statuses[&200]), (Ending::Complete, 120));
    assert_eq!((summary.method.as_str(), summary.endpoint.as_str()), ("GET", "/api/orders/{id}"));
    assert!(summary.rate > 0.0 && summary.latency.is_some_and(|latency| latency.p50 <= latency.max));
    let figures = burst.figures();
    assert_eq!(figures.lanes.iter().map(|lane| lane.done).sum::<usize>(), 120);
    assert_eq!(figures.slices.iter().map(|slice| slice.answered).sum::<usize>(), 120);
}

#[test]
fn a_burst_sends_the_requests_method_headers_and_body() {
    let (url, seen) = serve(|_| Some(answer(201)));
    let target = Target {
        method: "POST".into(),
        headers: vec![("Cookie".into(), "session=1".into())],
        body: Some("{\"qty\":2}".into()),
        ..get(&url)
    };
    let burst = Burst::start(target, requests(3, 1)).unwrap();
    assert!(burst.wait(PATIENCE));
    assert_eq!(burst.figures().statuses[&201], 3);
    let asked = seen.last.lock().unwrap().clone();
    assert!(asked.starts_with("POST /api/orders/42?token=x HTTP/1.1"), "{asked}");
    assert!(asked.to_ascii_lowercase().contains("cookie: session=1") && asked.ends_with("{\"qty\":2}"), "{asked}");
}

#[test]
fn statuses_and_lost_connections_are_counted_and_a_redirect_is_not_followed() {
    let (url, seen) = serve(|nth| match nth {
        0 => Some(answer(302)),
        1 => Some(answer(401)),
        2 => Some(answer(500)),
        3 => Some(String::new()),
        _ => Some(answer(200)),
    });
    let burst = Burst::start(get(&url), requests(6, 1)).unwrap();
    assert!(burst.wait(PATIENCE));
    let figures = burst.figures();
    assert_eq!(seen.requests.load(Ordering::SeqCst), 6);
    assert_eq!(figures.statuses.into_iter().collect::<Vec<_>>(), [(200, 2), (302, 1), (401, 1), (500, 1)]);
    assert_eq!(figures.failures.into_iter().collect::<Vec<_>>(), [(Failure::CutOff, 1)]);
    assert_eq!(figures.errors, 3);
    assert!(figures.first_failure.is_some());
}

#[test]
fn a_burst_nothing_listens_for_counts_the_connections_it_did_not_get() {
    let dead = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = dead.local_addr().unwrap().port();
    drop(dead);
    let burst = Burst::start(get(&format!("http://127.0.0.1:{port}/")), requests(2, 2)).unwrap();
    assert!(burst.wait(PATIENCE));
    let summary = burst.summary().unwrap();
    assert_eq!(summary.failures.into_iter().collect::<Vec<_>>(), [(Failure::NoConnection, 2)]);
    assert_eq!((summary.latency, summary.rate, summary.errors), (None, 0.0, 2));
}

#[test]
fn a_stop_is_final_at_once_with_requests_still_in_flight() {
    let (url, _) = serve(|nth| (nth < 2).then(|| answer(200)));
    let burst = Burst::start(get(&url), requests(50, 3)).unwrap();
    wait_for("answer", || burst.figures().in_flight == 3 && burst.figures().done == 2);
    assert_eq!((burst.ended(), burst.summary()), (None, None), "it's still going");
    burst.stop();
    let stopped = burst.figures();
    assert_eq!(stopped.ending, Some(Ending::Stopped));
    assert_eq!((stopped.sent, stopped.done, stopped.in_flight, stopped.given_up), (5, 2, 0, 3));
    assert_eq!(stopped, burst.figures(), "nothing changes any more");
    assert_eq!(burst.summary().unwrap().ending, Ending::Stopped);
}

#[test]
fn a_dropped_burst_sends_nothing_more() {
    let (told, heard) = mpsc::channel();
    let (go, wait) = mpsc::channel::<()>();
    let wait = Mutex::new(wait);
    let (url, seen) = serve(move |_| {
        told.send(()).unwrap();
        let _ = wait.lock().unwrap().recv();
        Some(answer(200))
    });
    let burst = Burst::start(get(&url), requests(50, 1)).unwrap();
    heard.recv_timeout(PATIENCE).unwrap();
    drop(burst);
    drop(go);
    assert!(heard.recv_timeout(Duration::from_millis(100)).is_err(), "no second request");
    assert_eq!(seen.requests.load(Ordering::SeqCst), 1);
}

#[test]
fn a_burst_by_time_ends_when_its_time_is_up() {
    let (url, _) = serve(|_| {
        std::thread::sleep(Duration::from_millis(5));
        Some(answer(200))
    });
    let time = Duration::from_millis(150);
    let settings = Settings { length: Length::Seconds(time), concurrency: 2, ramp_up: time / 3 };
    let burst = Burst::start(get(&url), settings).unwrap();
    assert!(burst.wait(PATIENCE));
    let figures = burst.figures();
    assert_eq!(figures.ending, Some(Ending::Complete));
    assert!(figures.elapsed >= time && figures.done > 0 && figures.done == figures.sent);
}

#[test]
fn a_ramp_up_does_not_outlast_the_requests() {
    let (url, seen) = serve(|_| Some(answer(200)));
    let settings = Settings { ramp_up: Duration::from_secs(50), ..requests(5, 5) };
    let burst = Burst::start(get(&url), settings).unwrap();
    assert!(burst.wait(PATIENCE), "the first worker sent them all, and the others don't wait their turn");
    assert_eq!((burst.figures().done, seen.connections.load(Ordering::SeqCst)), (5, 1));
}

#[test]
fn an_app_on_127_0_0_1_only_is_not_slow_to_find_as_localhost() {
    let (url, _) = serve(|_| Some(answer(200)));
    let uri: http::Uri = url.replace("127.0.0.1", "localhost").parse().unwrap();
    assert_eq!(family(&uri), IpFamily::Ipv4Only);
    assert_eq!(family(&url.parse().unwrap()), IpFamily::Any);
    let burst = Burst::start(get(&uri.to_string()), requests(4, 2)).unwrap();
    assert!(burst.wait(PATIENCE));
    assert_eq!(burst.figures().statuses[&200], 4);
}
