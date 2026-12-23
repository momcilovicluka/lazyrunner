//! A burst (#121): one request sent many times over, several at once, to an app on this machine, and what came of it
//! measured - its live figures (`burst_figures`) while it runs, and a summary to keep and compare (`burst_summary`)
//! when it's over. Each worker is a thread with its own connection, kept open between its requests.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ureq::config::IpFamily;
use ureq::http;

use super::burst_figures::{Ending, Failure, Figures, Outcome, Tally};
use super::burst_summary::Summary;
use super::local_address::family;
use super::requests::is_local;

/// Where every burst ends, whichever comes first.
pub const MAX_REQUESTS: usize = 10_000;
pub const MAX_DURATION: Duration = Duration::from_secs(60);
/// The most requests at once: each is a thread.
pub const MAX_CONCURRENCY: usize = 100;
pub const USUAL_REQUESTS: usize = 200;
pub const USUAL_CONCURRENCY: usize = 10;
/// The methods a burst starts with at once; any other can change something, and is asked about first.
pub const SAFE: [&str; 2] = ["GET", "HEAD"];

/// How long one request may take, unless the burst's own end comes sooner.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a burst goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Length {
    /// Until this many requests are sent.
    Requests(usize),
    /// Until this long has passed, in seconds when written down.
    #[serde(with = "seconds")]
    Seconds(Duration),
}

/// How a burst goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub length: Length,
    /// Requests at once.
    pub concurrency: usize,
    /// How long it takes to get from one request at once to all of them.
    #[serde(with = "seconds")]
    pub ramp_up: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Self { length: Length::Requests(USUAL_REQUESTS), concurrency: USUAL_CONCURRENCY, ramp_up: Duration::ZERO }
    }
}

impl Settings {
    /// What's wrong with them, when something is.
    pub fn check(&self) -> Result<(), String> {
        let longest = MAX_DURATION.as_secs();
        match self.length {
            Length::Requests(0) => return Err("a burst needs at least 1 request".into()),
            Length::Requests(count) if count > MAX_REQUESTS => {
                return Err(format!("a burst has at most {MAX_REQUESTS} requests, not {count}"));
            }
            Length::Seconds(Duration::ZERO) => return Err("a burst needs to last longer than 0 s".into()),
            Length::Seconds(time) if time > MAX_DURATION => {
                return Err(format!("a burst lasts at most {longest} s, not {} s", time.as_secs_f64()));
            }
            Length::Requests(_) | Length::Seconds(_) => {}
        }
        match self.concurrency {
            0 => return Err("a burst needs at least 1 request at once".into()),
            many if many > MAX_CONCURRENCY => {
                return Err(format!("a burst has at most {MAX_CONCURRENCY} requests at once, not {many}"));
            }
            _ => {}
        }
        if !self.ramp_up.is_zero() && self.ramp_up >= self.sending_for() {
            let (ramp_up, whole) = (self.ramp_up.as_secs_f64(), self.sending_for().as_secs_f64());
            return Err(format!("the ramp-up ({ramp_up} s) has to be shorter than the burst ({whole} s at most)"));
        }
        Ok(())
    }

    /// The most requests it sends.
    pub(super) fn most_requests(&self) -> usize {
        match self.length {
            Length::Requests(count) => count.min(MAX_REQUESTS),
            Length::Seconds(_) => MAX_REQUESTS,
        }
    }

    /// The longest it goes on sending.
    pub(super) fn sending_for(&self) -> Duration {
        match self.length {
            Length::Requests(_) => MAX_DURATION,
            Length::Seconds(time) => time.min(MAX_DURATION),
        }
    }

    /// The workers it takes: never more than it has requests.
    fn workers(&self) -> usize {
        self.concurrency.min(self.most_requests())
    }
}

/// A duration written down as its seconds.
mod seconds {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(time: &Duration, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_f64(time.as_secs_f64())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Duration, D::Error> {
        Duration::try_from_secs_f64(f64::deserialize(from)?).map_err(D::Error::custom)
    }
}

/// Whether a burst of a method starts without asking first.
pub fn starts_at_once(method: &str) -> bool {
    SAFE.contains(&method)
}

/// The request a burst sends, its headers as they are.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Target {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

impl Target {
    fn request(&self) -> Result<http::Request<()>, String> {
        if !is_local(&self.url) {
            return Err(format!("{} isn't an app's on this machine (localhost, 127.0.0.1 or [::1])", self.url));
        }
        let start = http::Request::builder().method(self.method.as_str()).uri(self.url.as_str());
        let request = self.headers.iter().fold(start, |request, (name, value)| request.header(name, value));
        request.body(()).map_err(|error| format!("{} {} can't be sent: {error}", self.method, self.url))
    }
}

/// A burst on its way, or over. Dropping it stops it.
pub struct Burst {
    shared: Arc<Shared>,
    target: Target,
    settings: Settings,
    at: jiff::Timestamp,
}

impl Burst {
    /// Starts a burst in the background, or says why it can't.
    pub fn start(target: Target, settings: Settings) -> Result<Self, String> {
        settings.check()?;
        let request = target.request()?;
        let workers = settings.workers();
        let shared = Arc::new(Shared {
            request,
            body: target.body.clone(),
            tally: Mutex::new(Tally::new(settings, workers)),
            changed: Condvar::new(),
            family: OnceLock::new(),
        });
        let burst = Self { shared, target, settings, at: jiff::Timestamp::now() };
        for place in 0..workers {
            let shared = Arc::clone(&burst.shared);
            let delay = settings.ramp_up.mul_f64(place as f64 / workers as f64);
            std::thread::Builder::new()
                .name(format!("burst {place}"))
                .spawn(move || shared.work(place, delay))
                .map_err(|error| format!("the burst couldn't start: {error}"))?;
        }
        Ok(burst)
    }

    /// Stops it: its figures are final at once. The requests in flight are given up; their threads end when they're
    /// answered or time out, and nothing counts them any more.
    pub fn stop(&self) {
        self.shared.tally().stop(Instant::now());
        self.shared.changed.notify_all();
    }

    /// Its figures now: cheap enough for every frame.
    pub fn figures(&self) -> Figures {
        self.shared.tally().figures(Instant::now())
    }

    /// Whether it's over.
    pub fn ended(&self) -> Option<Ending> {
        self.shared.tally().ending()
    }

    /// Waits for its end, no longer than `most`: whether it's over.
    pub fn wait(&self, most: Duration) -> bool {
        let going = |tally: &mut Tally| tally.ending().is_none();
        let waited = self.shared.changed.wait_timeout_while(self.shared.tally(), most, going);
        waited.unwrap_or_else(PoisonError::into_inner).0.ending().is_some()
    }

    /// The app's CPU (% of the machine) and memory (MB) now, as whoever watches the app measured them; left out once
    /// the burst is over.
    pub fn sample(&self, cpu: f32, memory: f32) {
        self.shared.tally().sample(cpu, memory, Instant::now());
    }

    /// What came of it, once it's over.
    pub fn summary(&self) -> Option<Summary> {
        let figures = self.figures();
        figures.ending.map(|ending| Summary::new(&self.target, self.settings, self.at, ending, figures))
    }

    pub fn target(&self) -> &Target {
        &self.target
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }
}

impl Drop for Burst {
    fn drop(&mut self) {
        self.stop();
    }
}

/// What the workers share.
struct Shared {
    request: http::Request<()>,
    body: Option<String>,
    tally: Mutex<Tally>,
    /// Told when the burst is over, and when it has no more requests to send.
    changed: Condvar,
    family: OnceLock<IpFamily>,
}

/// A worker at work: told to the tally when it's done, however it ends.
struct Working<'a>(&'a Shared);

impl Drop for Working<'_> {
    fn drop(&mut self) {
        self.0.tally().leave(Instant::now());
        self.0.changed.notify_all();
    }
}

impl Shared {
    fn tally(&self) -> MutexGuard<'_, Tally> {
        self.tally.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A worker: from its place in the ramp-up on, one request after another until there are no more.
    fn work(&self, place: usize, delay: Duration) {
        let _working = Working(self);
        let agent = agent(*self.family.get_or_init(|| family(self.request.uri())));
        let started = self.tally().open(Instant::now());
        self.hold(started + delay);
        while let Some(left) = self.take(place) {
            let sent = Instant::now();
            let outcome = self.send(&agent, left.min(REQUEST_TIMEOUT));
            let ms = sent.elapsed().as_secs_f64() * 1000.0;
            if left < REQUEST_TIMEOUT && matches!(outcome, Outcome::Failed(Failure::TimedOut, _)) {
                // The burst's end cut it off, not the app: it's given up, not failed.
                return;
            }
            self.tally().record(place, outcome, ms, Instant::now());
        }
    }

    /// Waits for a moment, or for the burst to need no more workers.
    fn hold(&self, until: Instant) {
        let left = until.saturating_duration_since(Instant::now());
        let waited = self.changed.wait_timeout_while(self.tally(), left, |tally| !tally.spent());
        drop(waited.unwrap_or_else(PoisonError::into_inner));
    }

    /// The next request, when there's one: how long the burst has left for it.
    fn take(&self, place: usize) -> Option<Duration> {
        let (left, spent) = {
            let mut tally = self.tally();
            (tally.take(place, Instant::now()), tally.spent())
        };
        if spent {
            self.changed.notify_all();
        }
        left
    }

    /// Sends the request once and reads its answer to the end, so the connection can take the next one.
    fn send(&self, agent: &ureq::Agent, timeout: Duration) -> Outcome {
        let request = self.request.clone();
        let sent = match &self.body {
            Some(body) => run(agent, request.map(|()| body.as_str()), timeout),
            None => run(agent, request, timeout),
        };
        let read = sent.and_then(|mut response| {
            std::io::copy(&mut response.body_mut().as_reader(), &mut std::io::sink())?;
            Ok(response.status().as_u16())
        });
        read.map_or_else(|error| Outcome::Failed(failure(&error), error.to_string()), Outcome::Answered)
    }
}

fn run(
    agent: &ureq::Agent,
    request: http::Request<impl ureq::AsSendBody>,
    timeout: Duration,
) -> Result<http::Response<ureq::Body>, ureq::Error> {
    agent.run(agent.configure_request(request).timeout_global(Some(timeout)).build())
}

/// A worker's own client: as `requests::send`'s, no proxy, no redirect followed, and the dev certificate an https app
/// has taken as it is - it's this machine's own address.
fn agent(family: IpFamily) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().disable_verification(true).build();
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .ip_family(family)
        .tls_config(tls)
        .build()
        .into()
}

/// The kind of failure an error is.
fn failure(error: &ureq::Error) -> Failure {
    use std::io::ErrorKind;
    match error {
        ureq::Error::Timeout(ureq::Timeout::Connect) => Failure::NoConnection,
        ureq::Error::Timeout(_) => Failure::TimedOut,
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => Failure::NoConnection,
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) => Failure::Tls,
        ureq::Error::Io(error) => match error.kind() {
            ErrorKind::ConnectionRefused
            | ErrorKind::HostUnreachable
            | ErrorKind::NetworkUnreachable
            | ErrorKind::AddrInUse
            | ErrorKind::AddrNotAvailable => Failure::NoConnection,
            ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::BrokenPipe
            | ErrorKind::UnexpectedEof => Failure::CutOff,
            ErrorKind::TimedOut | ErrorKind::WouldBlock => Failure::TimedOut,
            _ => Failure::Other,
        },
        _ => Failure::Other,
    }
}

#[cfg(test)]
#[path = "burst_tests.rs"]
mod tests;
