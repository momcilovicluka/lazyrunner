//! .NET runtime health (#119): a running .NET app's own counters - garbage collection, the heap, the thread pool,
//! exceptions - read over its diagnostics channel with no change to the app. A session per process, in a thread of
//! its own: it finds the app's .NET process in its tree (the one holding its port, else the deepest), asks the
//! runtime for `System.Runtime`'s counters every second, and sends each second's counters to the controller; when the
//! session drops it looks again and reconnects. The controller keeps the last minute of them and judges them: thread
//! pool starvation, time in GC, a heap that only grows, an exception storm.

use std::collections::{HashMap, VecDeque};
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::UnboundedSender;

use super::Event;
use super::diagnostics;
use super::nettrace::{self, Value};

/// The samples kept, a second apart: the Health tab's last minute.
pub const SAMPLES: usize = 60;
/// Thread pool starvation: the queue above its target and rising for this many seconds while the thread count climbs
/// at least this many threads a second - the runtime's hill climbing adds about one a second.
pub const STARVING_FOR: usize = 5;
pub const THREAD_CLIMB: f64 = 0.5;
/// Time in GC over its target this long is an alert; an exception rate over its target this long.
pub const GC_SUSTAIN: Duration = Duration::from_secs(30);
pub const EXCEPTIONS_SUSTAIN: Duration = Duration::from_secs(10);
/// A heap that doesn't drop back to its earlier low - the lowest of the minute before - for this long is a leak
/// suspect. Its lows are kept one for every [`LOW_EVERY`].
pub const LEAK_WINDOW: Duration = Duration::from_secs(10 * 60);
pub const LOW_EVERY: Duration = Duration::from_secs(10);
const EARLIER: Duration = Duration::from_secs(60);
const EARLIER_LOWS: usize = (EARLIER.as_secs() / LOW_EVERY.as_secs()) as usize;
pub const LOWS: usize = (LEAK_WINDOW.as_secs() / LOW_EVERY.as_secs()) as usize + EARLIER_LOWS;
/// The runtime's event that carries a counter.
const COUNTERS_EVENT: &str = "EventCounters";
/// A session that can't read waits this long before it looks again; a stop waits this long for the runtime's answer.
const RETRY: Duration = Duration::from_secs(2);
const PAUSE: Duration = Duration::from_millis(100);
const STOP_WAIT: Duration = Duration::from_millis(500);
const BUFFER: usize = 64 * 1024;
const SECONDS_A_MINUTE: f64 = 60.0;
const BYTES_A_MB: f64 = 1_000_000.0;

/// The counters read, by their names in .NET 8, 9 and 10's `System.Runtime` (the same in all three).
const NAMES: [&str; 12] = [
    "time-in-gc",
    "gen-0-gc-count",
    "gen-1-gc-count",
    "gen-2-gc-count",
    "gc-heap-size",
    "alloc-rate",
    "threadpool-thread-count",
    "threadpool-queue-length",
    "threadpool-completed-items-count",
    "exception-count",
    "monitor-lock-contention-count",
    "working-set",
];
const ALL_SEEN: u32 = (1 << NAMES.len()) - 1;

/// A second of an app's runtime: % time in GC, the collections of each generation, the heap and working set (MB),
/// bytes allocated, the thread pool's threads, queue and completed items, exceptions and lock contentions - the
/// counts over `interval` seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counters {
    pub gc_percent: f64,
    pub gen0: f64,
    pub gen1: f64,
    pub gen2: f64,
    pub heap_mb: f64,
    pub allocated: f64,
    pub threads: f64,
    pub queue: f64,
    pub completed: f64,
    pub exceptions: f64,
    pub contentions: f64,
    pub working_set_mb: f64,
    pub interval: f64,
}

impl Counters {
    fn set(&mut self, name: &str, value: f64, interval: f64) {
        let field = match name {
            "time-in-gc" => &mut self.gc_percent,
            "gen-0-gc-count" => &mut self.gen0,
            "gen-1-gc-count" => &mut self.gen1,
            "gen-2-gc-count" => &mut self.gen2,
            "gc-heap-size" => &mut self.heap_mb,
            "alloc-rate" => &mut self.allocated,
            "threadpool-thread-count" => &mut self.threads,
            "threadpool-queue-length" => &mut self.queue,
            "threadpool-completed-items-count" => &mut self.completed,
            "exception-count" => &mut self.exceptions,
            "monitor-lock-contention-count" => &mut self.contentions,
            "working-set" => &mut self.working_set_mb,
            _ => return,
        };
        *field = value;
        self.interval = self.interval.max(interval);
    }

    fn seconds(&self) -> f64 {
        if self.interval > 0.0 { self.interval } else { f64::from(diagnostics::INTERVAL_SECONDS) }
    }

    /// A count over the interval as a rate a second.
    pub fn per_second(&self, count: f64) -> f64 {
        count / self.seconds()
    }

    /// A count over the interval as a rate a minute.
    pub fn per_minute(&self, count: f64) -> f64 {
        self.per_second(count) * SECONDS_A_MINUTE
    }

    pub fn exceptions_per_second(&self) -> f64 {
        self.per_second(self.exceptions)
    }

    pub fn allocated_mb_per_second(&self) -> f64 {
        self.per_second(self.allocated) / BYTES_A_MB
    }
}

/// A counter in an event: its name, its value (the mean, or the increment over the interval) and the interval.
pub fn counter(event: &nettrace::Event) -> Option<(String, f64, f64)> {
    if event.provider != diagnostics::RUNTIME_PROVIDER || event.name != COUNTERS_EVENT {
        return None;
    }
    let Some(Value::Text(name)) = event.field("Name") else { return None };
    let number = |field: &str| match event.field(field) {
        Some(Value::Number(value)) => Some(*value),
        _ => None,
    };
    let value = number("Increment").or_else(|| number("Mean"))?;
    let interval = number("IntervalSec").filter(|seconds| *seconds > 0.0).unwrap_or(1.0);
    Some((name.clone(), value, interval))
}

/// The counters of the second being read: a second is done once every counter came, or one came again.
#[derive(Debug, Default)]
struct Gathering {
    counters: Counters,
    seen: u32,
}

impl Gathering {
    fn add(&mut self, name: &str, value: f64, interval: f64) -> Option<Counters> {
        let bit = 1 << NAMES.iter().position(|known| *known == name)?;
        let again = (self.seen & bit != 0).then(|| std::mem::take(&mut self.counters));
        if again.is_some() {
            self.seen = 0;
        }
        self.counters.set(name, value, interval);
        self.seen |= bit;
        if self.seen == ALL_SEEN {
            self.seen = 0;
            return Some(std::mem::take(&mut self.counters));
        }
        again
    }
}

/// Whether the thread pool starves: over the last [`STARVING_FOR`] seconds the queue stayed above `queue_target`,
/// never fell back below where it started and ended higher, while the thread count climbed [`THREAD_CLIMB`] a second
/// or more.
pub fn starving(samples: &[Counters], queue_target: f64) -> bool {
    let Some(recent) = samples.len().checked_sub(STARVING_FOR + 1).map(|from| &samples[from..]) else { return false };
    let (first, last) = (recent[0], recent[STARVING_FOR]);
    let seconds: f64 = recent[1..].iter().map(Counters::seconds).sum();
    let queued = recent.iter().all(|sample| sample.queue > queue_target);
    let rising = last.queue > first.queue && recent.iter().all(|sample| sample.queue >= first.queue);
    let climbing = (last.threads - first.threads) / seconds >= THREAD_CLIMB;
    queued && rising && climbing
}

/// How much a heap that only grows grew, once [`LOWS`] lows are kept (oldest first): the newest minute's low against
/// the earlier low (the oldest minute's) as a share - 0 when it dropped back to it since, a heap that's well.
pub fn leak(lows: &[f32]) -> Option<f64> {
    if lows.len() < LOWS {
        return None;
    }
    let lowest = |lows: &[f32]| lows.iter().copied().fold(f32::MAX, f32::min);
    let earlier = lowest(&lows[..EARLIER_LOWS]);
    if lows[EARLIER_LOWS..].iter().any(|low| *low <= earlier) || earlier <= 0.0 {
        return Some(0.0);
    }
    let newest = lowest(&lows[lows.len() - EARLIER_LOWS..]);
    Some(f64::from((newest - earlier) / earlier))
}

/// How an app's runtime is being read: looking for its process, reading one, or why it can't be.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    #[default]
    Looking,
    Reading(u32),
    /// No .NET process in its tree has a diagnostics channel: in a container, under IIS Express, or not up yet.
    NoChannel,
    /// The channel refuses lazyrunner: another user's process, or one running as Administrator.
    Refused(u32),
    /// The session dropped: why. It reconnects.
    Dropped(String),
}

impl Reach {
    pub fn said(&self) -> String {
        match self {
            Self::Looking => "looking for its .NET process".into(),
            Self::Reading(pid) => format!("reading pid {pid}"),
            Self::NoChannel => "no diagnostics channel - in Docker, IIS Express or not up".into(),
            Self::Refused(pid) => format!("pid {pid} refuses - another user's or an admin's"),
            Self::Dropped(why) => format!("dropped ({why}) - reconnecting"),
        }
    }
}

/// What a session sends: how it reaches the runtime, or a second's counters.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Reach(Reach),
    Counters(Counters),
}

/// An app's runtime as the controller keeps it: how it's read, its last minute (oldest first), its heap's lows over
/// the leak window and the one being taken, and how many seconds came (the screen sees a new one by it).
#[derive(Clone, Debug, Default)]
pub struct Runtime {
    pub reach: Reach,
    pub samples: VecDeque<Counters>,
    pub lows: VecDeque<f32>,
    low: Option<(f32, Instant)>,
    pub seq: u64,
}

impl Runtime {
    /// A second's counters, kept with the last minute's; the heap's low taken every [`LOW_EVERY`].
    pub fn add(&mut self, counters: Counters, now: Instant) {
        self.samples.push_back(counters);
        while self.samples.len() > SAMPLES {
            self.samples.pop_front();
        }
        let heap = counters.heap_mb as f32;
        let (low, since) = self.low.map_or((heap, now), |(low, since)| (low.min(heap), since));
        if now.saturating_duration_since(since) >= LOW_EVERY {
            self.lows.push_back(low);
            while self.lows.len() > LOWS {
                self.lows.pop_front();
            }
            self.low = None;
        } else {
            self.low = Some((low, since));
        }
        self.seq += 1;
    }

    pub fn latest(&self) -> Option<&Counters> {
        self.samples.back()
    }

    /// The last minute of one reading, oldest first.
    pub fn series(&self, of: impl Fn(&Counters) -> f64) -> Vec<f32> {
        self.samples.iter().map(|sample| of(sample) as f32).collect()
    }

    pub fn starving(&self, queue_target: f64) -> bool {
        let recent: Vec<Counters> = self.samples.iter().rev().take(STARVING_FOR + 1).rev().copied().collect();
        starving(&recent, queue_target)
    }

    pub fn leak(&self) -> Option<f64> {
        leak(&self.lows.iter().copied().collect::<Vec<f32>>())
    }
}

/// The process to read in a tree (each pid with its depth under the root): the one `preferred` (holding the app's
/// port) when it has a channel, else the deepest with one - the app rather than `dotnet run` above it.
pub fn pick(
    tree: &[(u32, usize)],
    endpoints: &HashMap<u32, PathBuf>,
    preferred: Option<u32>,
) -> Option<(u32, PathBuf)> {
    let reachable = |pid: u32| endpoints.get(&pid).map(|path| (pid, path.clone()));
    let preferred = preferred.filter(|pid| tree.iter().any(|(member, _)| member == pid)).and_then(reachable);
    preferred.or_else(|| {
        let deepest =
            tree.iter().filter(|(pid, _)| endpoints.contains_key(pid)).max_by_key(|(pid, depth)| (*depth, *pid));
        deepest.and_then(|(pid, _)| reachable(*pid))
    })
}

/// A session reading one app's runtime: its process tree's root, the process asked for, whether it's to stop, and
/// the channel and session id while one is open.
#[derive(Debug)]
pub struct Session {
    pub root: u32,
    pub preferred: Option<u32>,
    stop: Arc<AtomicBool>,
    open: Arc<Mutex<Option<(PathBuf, u64)>>>,
}

impl Session {
    /// Starts reading app `key`'s runtime, under `root`, in a thread of its own; its news goes to `events`.
    pub fn spawn(key: &str, root: u32, preferred: Option<u32>, events: UnboundedSender<Event>) -> Self {
        let (stop, open) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)));
        let reader = Reader { key: key.to_string(), root, preferred, events, stop: stop.clone(), open: open.clone() };
        std::thread::spawn(move || reader.run());
        Self { root, preferred, stop, open }
    }

    /// Ends it: `StopTracing` sent from a thread of its own (the handle ends within a moment).
    pub fn stop(&self) -> Option<JoinHandle<()>> {
        self.stop.store(true, Ordering::SeqCst);
        let (path, id) = self.open.lock().ok()?.take()?;
        Some(std::thread::spawn(move || {
            let _ = diagnostics::stop(&path, id, STOP_WAIT);
        }))
    }
}

/// The thread behind a [`Session`].
struct Reader {
    key: String,
    root: u32,
    preferred: Option<u32>,
    events: UnboundedSender<Event>,
    stop: Arc<AtomicBool>,
    open: Arc<Mutex<Option<(PathBuf, u64)>>>,
}

impl Reader {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst) || self.events.is_closed()
    }

    fn send(&self, news: News) -> bool {
        self.events.send(Event::Runtime { key: self.key.clone(), root: self.root, news }).is_ok()
    }

    /// Finds the process and reads it until it's stopped; tells how it reaches it when that changes.
    fn run(self) {
        let mut said: Option<Reach> = None;
        while !self.stopped() {
            let reach = match self.target() {
                Ok((pid, path)) => match self.read(pid, &path) {
                    Ok(()) => Reach::Dropped("the stream ended".into()),
                    Err(error) => reach_of(&error, pid),
                },
                Err(reach) => reach,
            };
            if let Ok(mut open) = self.open.lock() {
                *open = None;
            }
            if self.stopped() {
                return;
            }
            if said.as_ref() != Some(&reach) {
                if !self.send(News::Reach(reach.clone())) {
                    return;
                }
                said = Some(reach);
            }
            let waited = Instant::now();
            while waited.elapsed() < RETRY && !self.stopped() {
                std::thread::sleep(PAUSE);
            }
        }
    }

    fn target(&self) -> Result<(u32, PathBuf), Reach> {
        let tree = crate::metrics::tree_depths(self.root);
        pick(&tree, &diagnostics::endpoints(), self.preferred).ok_or(Reach::NoChannel)
    }

    /// One session on process `pid`'s channel: each second's counters sent until the stream ends or it's stopped.
    fn read(&self, pid: u32, path: &Path) -> io::Result<()> {
        let mut channel = diagnostics::connect(path)?;
        channel.write_all(&diagnostics::collect_counters(diagnostics::INTERVAL_SECONDS))?;
        channel.flush()?;
        let id = diagnostics::session_id(diagnostics::read_answer(&mut channel)?)?;
        if let Ok(mut open) = self.open.lock() {
            *open = Some((path.to_path_buf(), id));
        }
        if self.stopped() || !self.send(News::Reach(Reach::Reading(pid))) {
            let _ = diagnostics::stop(path, id, STOP_WAIT);
            return Ok(());
        }
        let mut trace = nettrace::Trace::open(BufReader::with_capacity(BUFFER, channel))?;
        let mut gathering = Gathering::default();
        while let Some(events) = trace.next_events()? {
            let seconds = events.iter().filter_map(counter);
            for (name, value, interval) in seconds {
                let Some(done) = gathering.add(&name, value, interval) else { continue };
                if !self.send(News::Counters(done)) {
                    let _ = diagnostics::stop(path, id, STOP_WAIT);
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}

/// Why a session on `pid` couldn't read, as a [`Reach`].
fn reach_of(error: &io::Error, pid: u32) -> Reach {
    match error.kind() {
        io::ErrorKind::PermissionDenied => Reach::Refused(pid),
        io::ErrorKind::NotFound => Reach::NoChannel,
        io::ErrorKind::UnexpectedEof | io::ErrorKind::BrokenPipe => Reach::Dropped("the process went away".into()),
        _ => Reach::Dropped(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::nettrace::tests::{MEAN_FIELDS, Writer, counters_metadata, mean_payload};

    fn second(queue: f64, threads: f64) -> Counters {
        Counters { queue, threads, interval: 1.0, ..Counters::default() }
    }

    #[test]
    fn a_queue_rising_for_five_seconds_while_threads_climb_is_starvation() {
        let climbing: Vec<Counters> = (0..6).map(|at| second(10.0 + at as f64 * 4.0, 8.0 + at as f64)).collect();
        assert!(starving(&climbing, 0.0));
        assert!(!starving(&climbing[1..], 0.0), "under five seconds of it");
        assert!(!starving(&climbing, 20.0), "the queue under its target at first");
        let flat_threads: Vec<Counters> = (0..6).map(|at| second(10.0 + at as f64, 8.0)).collect();
        assert!(!starving(&flat_threads, 0.0), "threads not climbing: busy, not starving");
        let mut dipped = climbing.clone();
        dipped[3].queue = 2.0;
        assert!(!starving(&dipped, 0.0), "fell back below where it started");
        let empty: Vec<Counters> = (0..6).map(|at| second(0.0, 8.0 + at as f64)).collect();
        assert!(!starving(&empty, 0.0), "nothing queued");
    }

    #[test]
    fn a_heap_that_never_drops_back_to_its_earlier_low_is_a_leak_suspect() {
        assert_eq!(leak(&[100.0; LOWS - 1]), None, "under the window");
        let growing: Vec<f32> = (0..LOWS).map(|at| 100.0 + at as f32).collect();
        let grew = leak(&growing).unwrap();
        assert!((grew - (160.0 - 100.0) / 100.0).abs() < 1e-6, "{grew}");
        let mut collected = growing.clone();
        collected[40] = 99.0;
        assert_eq!(leak(&collected), Some(0.0), "back to its earlier low once: well");
        assert_eq!(leak(&[100.0; LOWS]), Some(0.0), "flat at its low");
    }

    #[test]
    fn a_runtime_keeps_a_minute_and_a_low_every_ten_seconds() {
        let mut runtime = Runtime::default();
        let start = Instant::now();
        for at in 0..(SAMPLES as u64 + 30) {
            let heap = 100.0 + (at % 10) as f64;
            runtime.add(Counters { heap_mb: heap, ..Counters::default() }, start + Duration::from_secs(at));
        }
        assert_eq!(runtime.samples.len(), SAMPLES);
        assert_eq!(runtime.seq, SAMPLES as u64 + 30);
        assert_eq!(runtime.lows.len(), 8);
        assert!(runtime.lows.iter().all(|low| *low == 100.0), "{:?}", runtime.lows);
        assert_eq!(runtime.series(|sample| sample.heap_mb).len(), SAMPLES);
    }

    #[test]
    fn counters_come_together_a_second_at_a_time() {
        let mut gathering = Gathering::default();
        for (at, name) in NAMES.iter().enumerate().take(NAMES.len() - 1) {
            assert_eq!(gathering.add(name, at as f64, 1.0), None);
        }
        let done = gathering.add("working-set", 250.0, 1.0).unwrap();
        assert_eq!((done.gc_percent, done.gen2, done.working_set_mb), (0.0, 3.0, 250.0));
        assert_eq!(gathering.add("cpu-usage", 1.0, 1.0), None, "not one read");
        gathering.add("time-in-gc", 5.0, 1.0);
        let early = gathering.add("time-in-gc", 6.0, 1.0).unwrap();
        assert_eq!(early.gc_percent, 5.0, "one again: the second before is done");
    }

    #[test]
    fn rates_come_from_the_counts_over_the_interval() {
        let counters =
            Counters { gen0: 3.0, exceptions: 10.0, allocated: 4_000_000.0, interval: 2.0, ..Counters::default() };
        assert_eq!(counters.per_minute(counters.gen0), 90.0);
        assert_eq!(counters.exceptions_per_second(), 5.0);
        assert_eq!(counters.allocated_mb_per_second(), 2.0);
        assert_eq!(Counters::default().per_second(4.0), 4.0, "no interval yet: a second");
    }

    #[test]
    fn the_app_is_read_rather_than_dotnet_run_above_it() {
        let tree = [(100, 0), (200, 1), (300, 2), (400, 1)];
        let endpoints: HashMap<u32, PathBuf> =
            [(100, "a".into()), (300, "c".into()), (400, "d".into())].into_iter().collect();
        assert_eq!(pick(&tree, &endpoints, None).map(|(pid, _)| pid), Some(300), "the deepest");
        assert_eq!(pick(&tree, &endpoints, Some(400)).map(|(pid, _)| pid), Some(400), "the port's holder");
        assert_eq!(pick(&tree, &endpoints, Some(200)).map(|(pid, _)| pid), Some(300), "no channel: the deepest");
        assert_eq!(pick(&tree, &endpoints, Some(999)).map(|(pid, _)| pid), Some(300), "not in the tree");
        assert_eq!(pick(&[(5, 0)], &endpoints, None), None, "no .NET process: in Docker, say");
    }

    #[test]
    fn a_counters_event_from_the_stream_is_a_counter() {
        let mut writer = Writer::new();
        writer.block("MetadataBlock", &[(0, counters_metadata(1, &MEAN_FIELDS))], true);
        writer.block("EventBlock", &[(1, mean_payload("threadpool-queue-length", 7.0))], true);
        let bytes = writer.end();
        let mut trace = nettrace::Trace::open(bytes.as_slice()).unwrap();
        let mut found = Vec::new();
        while let Some(events) = trace.next_events().unwrap() {
            found.extend(events.iter().filter_map(counter));
        }
        assert_eq!(found, [("threadpool-queue-length".to_string(), 7.0, 1.0)]);
    }

    #[test]
    fn a_recorded_stream_from_a_real_app_gives_a_whole_second() {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/counters.nettrace");
        let bytes = std::fs::read(fixture).unwrap();
        let mut trace = nettrace::Trace::open(bytes.as_slice()).unwrap();
        let mut gathering = Gathering::default();
        let mut seconds = Vec::new();
        while let Some(events) = trace.next_events().unwrap() {
            for (name, value, interval) in events.iter().filter_map(counter) {
                seconds.extend(gathering.add(&name, value, interval));
            }
        }
        let [second] = seconds.as_slice() else { panic!("one whole second: {seconds:?}") };
        assert_eq!((second.gen0, second.gen1, second.gen2), (6.0, 5.0, 1.0));
        assert_eq!((second.threads, second.queue, second.completed, second.exceptions), (2.0, 0.0, 33.0, 33.0));
        assert_eq!((second.allocated, second.contentions, second.gc_percent), (69_655_960.0, 0.0, 0.0));
        assert!((second.heap_mb - 28.981408).abs() < 1e-6 && (second.working_set_mb - 62.169088).abs() < 1e-6);
        assert!((second.interval - 1.0114806).abs() < 1e-6, "{second:?}");
    }

    #[test]
    fn why_a_session_cant_read_says_what_to_do() {
        let refused = reach_of(&io::Error::from(io::ErrorKind::PermissionDenied), 42);
        assert_eq!(refused, Reach::Refused(42));
        assert!(refused.said().contains("another user's"));
        assert_eq!(reach_of(&io::Error::from(io::ErrorKind::NotFound), 42), Reach::NoChannel);
        assert!(Reach::NoChannel.said().contains("Docker"));
    }
}
