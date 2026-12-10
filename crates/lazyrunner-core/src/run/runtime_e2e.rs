//! The runtime's counters read from a real .NET process (#119): a throwaway console app that allocates, throws and
//! queues work is built in a temp folder and run; its channel is asked for `System.Runtime`'s counters, read, and
//! stopped - directly, then through a [`Session`] as the controller does. It needs `dotnet`, so it's ignored:
//! `cargo test -p lazyrunner-core runtime_e2e -- --ignored --nocapture`. With `LAZYRUNNER_RECORD_NETTRACE` set to a
//! path, the stream it read is kept there.

use std::io::{self, Read, Write};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::diagnostics;
use super::nettrace::Trace;
use super::runtime::{Counters, News, Reach, Session, counter};
use crate::testing::{TempDir, dotnet_framework, has_tools, write};

/// How long the app gets to start, and the counters to come.
const PATIENCE: Duration = Duration::from_secs(60);
const SECONDS: usize = 3;
const RECORD: &str = "LAZYRUNNER_RECORD_NETTRACE";
const PROGRAM: &str = "var keep = new List<byte[]>();\nwhile (true)\n{\n    for (var i = 0; i < 2000; i++) keep.Add(new byte[1024]);\n    if (keep.Count > 20000) keep.Clear();\n    try { throw new InvalidOperationException(\"busy\"); } catch (InvalidOperationException) { }\n    ThreadPool.QueueUserWorkItem(_ => Thread.Sleep(5));\n    Thread.Sleep(20);\n}\n";

/// The app, killed when it's dropped.
struct App(Child);

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Builds and starts the throwaway app in `dir`.
fn start(dir: &TempDir) -> App {
    let project = format!(
        "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>{}</TargetFramework><ImplicitUsings>enable</ImplicitUsings><Nullable>enable</Nullable></PropertyGroup></Project>",
        dotnet_framework()
    );
    write(dir.join("busy.csproj"), &project);
    write(dir.join("Program.cs"), PROGRAM);
    let built = Command::new("dotnet")
        .args(["build", "-c", "Debug", "-o", "out", "-v", "q", "-nologo", "--disable-build-servers"])
        .current_dir(dir.path())
        .output()
        .expect("dotnet build runs");
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stdout));
    let child = Command::new("dotnet")
        .arg(dir.join("out").join("busy.dll"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the app starts");
    App(child)
}

/// What's read through it, kept too.
struct Tee<R> {
    inner: R,
    kept: Vec<u8>,
}

impl<R: Read> Read for Tee<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buffer)?;
        self.kept.extend_from_slice(&buffer[..read]);
        Ok(read)
    }
}

/// Process `pid`'s channel, once it listens.
fn channel_of(pid: u32) -> std::path::PathBuf {
    let started = Instant::now();
    loop {
        if let Some(path) = diagnostics::endpoints().remove(&pid) {
            return path;
        }
        assert!(started.elapsed() < PATIENCE, "pid {pid} never opened its diagnostics channel");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
#[ignore = "runs a real .NET process: cargo test -p lazyrunner-core runtime_e2e -- --ignored --nocapture"]
fn a_real_dotnet_process_gives_its_counters_and_stops_its_session() {
    if !has_tools(&["dotnet"]) {
        eprintln!("no dotnet here - nothing to read");
        return;
    }
    let dir = TempDir::new("runtime-e2e");
    let app = start(&dir);
    let pid = app.0.id();
    let path = channel_of(pid);
    let mut channel = diagnostics::connect(&path).expect("the channel opens");
    channel.write_all(&diagnostics::collect_counters(diagnostics::INTERVAL_SECONDS)).unwrap();
    let id = diagnostics::session_id(diagnostics::read_answer(&mut channel).unwrap()).expect("a session");
    let mut trace = Trace::open(Tee { inner: channel, kept: Vec::new() }).expect("a nettrace stream");
    let mut seconds: Vec<Counters> = Vec::new();
    let mut names = std::collections::BTreeMap::new();
    let started = Instant::now();
    while names.len() < 12 || started.elapsed() < Duration::from_secs(SECONDS as u64) {
        let events = trace.next_events().expect("a block").expect("not the end yet");
        for (name, value, interval) in events.iter().filter_map(counter) {
            names.insert(name, (value, interval));
        }
        assert!(started.elapsed() < PATIENCE, "no counters came: {names:?}");
    }
    let stopping = std::thread::spawn(move || diagnostics::stop(&path, id, PATIENCE));
    while trace.next_events().expect("a block until the end").is_some() {}
    stopping.join().expect("the stop ends").expect("the session stops");
    eprintln!("read {} counters from pid {pid}:", names.len());
    for (name, (value, interval)) in &names {
        eprintln!("  {name:<36} {value:>14.2} over {interval:.2} s");
    }
    for wanted in ["time-in-gc", "gc-heap-size", "threadpool-thread-count", "exception-count", "working-set"] {
        assert!(names.contains_key(wanted), "{wanted} came: {names:?}");
    }
    assert!(names["exception-count"].0 > 0.0, "the app throws");
    assert!(names["gc-heap-size"].0 > 0.0, "the app has a heap");
    if let Some(record) = std::env::var_os(RECORD) {
        std::fs::write(&record, trace_bytes(trace)).expect("the stream kept");
        eprintln!("the stream is kept in {}", std::path::Path::new(&record).display());
    }
    seconds.clear();
    let (events, mut news) = tokio::sync::mpsc::unbounded_channel();
    let session = Session::spawn("busy", pid, Some(pid), events);
    let started = Instant::now();
    let mut reading = false;
    while seconds.len() < SECONDS {
        match news.try_recv() {
            Ok(super::Event::Runtime { news: News::Reach(Reach::Reading(read)), .. }) => reading = read == pid,
            Ok(super::Event::Runtime { news: News::Counters(counters), .. }) => seconds.push(counters),
            Ok(_) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
        assert!(started.elapsed() < PATIENCE, "the session sent no counters");
    }
    assert!(reading, "the session said it reads pid {pid}");
    assert!(seconds.iter().any(|second| second.heap_mb > 0.0 && second.threads > 0.0), "{seconds:?}");
    assert!(seconds.iter().any(|second| second.exceptions_per_second() > 0.0), "{seconds:?}");
    let stopped = session.stop().expect("the session was open");
    stopped.join().expect("the stop ends");
    eprintln!("the session read {} seconds, e.g. {:?}", seconds.len(), seconds.last());
}

fn trace_bytes(trace: Trace<Tee<Box<dyn diagnostics::Channel>>>) -> Vec<u8> {
    trace.into_inner().kept
}
