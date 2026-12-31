//! A Seq installed on this computer (`"services": ["seq:installed"]`), which runs as a Windows service: found, asked
//! where its page is and how its service is, started and stopped - all through its own `seq` command, each blocking.
//! Never with rights lazyrunner doesn't have, and never as a second Seq on the same data (`seq run`): what can't be
//! done says the command that does it.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::Arc;
use std::time::Duration;

use super::engine;
use super::net::{Listening, Owner};
use super::tools::{executables_on_path, own_console};

const PROGRAM: &str = "seq";
/// Where its installer puts it, under each of these folders.
const FOLDER: &str = "Seq";
const PROGRAM_FOLDERS: [&str; 2] = ["ProgramFiles", "ProgramW6432"];
const VERSION: [&str; 1] = ["version"];
const LISTENS_ON: [&str; 4] = ["config", "get", "-k", "api.listenUris"];
const STATUS: [&str; 2] = ["service", "status"];
const START: [&str; 2] = ["service", "start"];
const STOP: [&str; 2] = ["service", "stop"];
/// How long it may take to say something, and to start its service (it waits for that itself).
const ANSWERS_IN: Duration = Duration::from_secs(10);
const STARTS_IN: Duration = Duration::from_secs(60);
/// Where Seq listens unless it's told otherwise.
const DEFAULT_PORT: u16 = 5341;
const HTTP: &str = "http://";
const HTTP_PORT: u16 = 80;
/// The hosts of a listen address that `localhost` reaches.
const LOCAL_HOSTS: [&str; 6] = ["localhost", "127.0.0.1", "0.0.0.0", "[::1]", "[::]", "*"];
/// What Windows says to who may not start a service.
const DENIED: [&str; 3] = ["access is denied", "cannot open", "requires elevation"];
const NEEDS_ELEVATION: i32 = 740;
const ELSEWHERE: &str =
    "an installed Seq only runs on Windows - \"seq\" in the profile's \"services\" runs it in a container";
const NOT_INSTALLED: &str = "Seq isn't installed here - get it at https://datalust.co/download, or have \"seq\" in the \
                             profile's \"services\" run it in a container";

/// Why a start that was given up in time started nothing.
pub const UNWANTED: &str = "no longer wanted";

/// How its Windows service is, by what `seq service status` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Running,
    Starting,
    Stopping,
    Stopped,
    /// Seq is installed, its service isn't set up.
    Missing,
    /// It said something else.
    Unknown,
}

/// A Seq that runs: its page's port, and whether lazyrunner started it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Running {
    pub port: u16,
    pub ours: bool,
}

/// How it's found, and who holds its port: tests say so themselves.
#[derive(Clone)]
pub struct Ways {
    pub find: Arc<dyn Fn() -> Result<PathBuf, String> + Send + Sync>,
    pub holder: Arc<dyn Fn(u16) -> Option<Owner> + Send + Sync>,
}

impl Default for Ways {
    fn default() -> Self {
        Self { find: Arc::new(find), holder: Arc::new(|port| Listening::now().ports.remove(&port)) }
    }
}

/// The installed Seq's program: where its installer puts it, else one on PATH that answers as Seq does - Git's own
/// `seq`, which counts, doesn't.
pub fn find() -> Result<PathBuf, String> {
    if !cfg!(windows) {
        return Err(ELSEWHERE.into());
    }
    let installed = PROGRAM_FOLDERS
        .iter()
        .filter_map(std::env::var_os)
        .map(|folder| Path::new(&folder).join(FOLDER).join(format!("{PROGRAM}.exe")))
        .find(|program| program.is_file());
    installed
        .or_else(|| executables_on_path(PROGRAM).into_iter().find(|program| is_seq(program)))
        .ok_or_else(|| NOT_INSTALLED.into())
}

fn is_seq(program: &Path) -> bool {
    ask(program, &VERSION, ANSWERS_IN).is_ok_and(|output| output.status.success())
}

/// Its version, for the startup checklist.
pub fn version(program: &Path) -> Option<String> {
    let output = ask(program, &VERSION, ANSWERS_IN).ok().filter(|output| output.status.success())?;
    said(&output).lines().next().map(str::to_string)
}

fn command(program: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null());
    own_console(&mut command);
    command
}

fn ask(program: &Path, args: &[&str], wait: Duration) -> Result<Output, String> {
    engine::output(command(program, args), wait)
}

/// All it printed, on either stream.
fn said(output: &Output) -> String {
    let text = [&output.stdout, &output.stderr].map(|bytes| String::from_utf8_lossy(bytes).trim().to_string());
    text.join("\n").trim().to_string()
}

/// How its service is. The exit code says nothing here: only the words do.
pub fn service(program: &Path) -> Result<Service, String> {
    ask(program, &STATUS, ANSWERS_IN).map(|output| parse_status(&said(&output)))
}

fn parse_status(said: &str) -> Service {
    let said = said.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| said.contains(word));
    match () {
        () if says(&["not installed", "not been installed"]) => Service::Missing,
        () if says(&["startpending", "start pending", "starting"]) => Service::Starting,
        () if says(&["stoppending", "stop pending", "stopping"]) => Service::Stopping,
        () if says(&["not running", "stopped"]) => Service::Stopped,
        () if says(&["running"]) => Service::Running,
        () => Service::Unknown,
    }
}

/// The port of its page on this computer, as its own settings say; where it is unless told otherwise when they can't
/// be read.
fn port(program: &Path) -> Result<u16, String> {
    let output = ask(program, &LISTENS_ON, ANSWERS_IN).ok().filter(|output| output.status.success());
    let addresses = output.map(|output| said(&output)).unwrap_or_default();
    if !addresses.contains("://") {
        return Ok(DEFAULT_PORT);
    }
    local_port(&addresses)
        .ok_or_else(|| format!("Seq listens on {addresses}: lazyrunner needs an http://localhost address of its own"))
}

/// The first plain address `localhost` reaches, of those listed (`http://localhost:5341,https://logs/prd`).
fn local_port(addresses: &str) -> Option<u16> {
    addresses.split([',', ';', '\n']).find_map(|address| {
        let at = address.trim().strip_prefix(HTTP)?.trim_end_matches('/');
        let (host, port) = match at.rsplit_once(':') {
            Some((host, port)) if !port.contains(']') => (host, port.parse().ok()?),
            _ => (at, HTTP_PORT),
        };
        LOCAL_HOSTS.contains(&host.to_lowercase().as_str()).then_some(port)
    })
}

/// Has Seq run: one that runs already is left as it is, else its service is started - unless `wanted` no longer says
/// so by then. `stopping`: lazyrunner's own stop still on its way, waited for first.
pub fn start(ways: &Ways, stopping: Option<Child>, wanted: impl Fn() -> bool) -> Result<Running, String> {
    let still_ours = stopping.is_some_and(|mut stop| !stop.wait().is_ok_and(|status| status.success()));
    let seq = (ways.find)()?;
    let port = port(&seq)?;
    let service = service(&seq)?;
    let holder = (ways.holder)(port);
    let by_hand = holder.as_ref().is_some_and(|owner| owner.name.to_lowercase().starts_with(PROGRAM));
    match service {
        Service::Running | Service::Starting => return Ok(Running { port, ours: still_ours }),
        Service::Stopping => return Err("Seq's service is still stopping - try again in a moment".into()),
        _ if by_hand => return Ok(Running { port, ours: false }),
        Service::Missing => {
            return Err(format!(
                "Seq is installed, but not its Windows service - {}",
                as_admin(&seq, "service install")
            ));
        }
        Service::Stopped | Service::Unknown => {}
    }
    if let Some(Owner { pid, name }) = holder {
        return Err(format!("Seq can't start: its port {port} is held by {name} (PID {pid})"));
    }
    if !wanted() {
        return Err(UNWANTED.into());
    }
    let answer = ask(&seq, &START, STARTS_IN);
    if answer.as_ref().is_ok_and(|output| output.status.success()) {
        return Ok(Running { port, ours: true });
    }
    // Whoever started it meanwhile, it isn't known to be lazyrunner: it's used and left running.
    if matches!(self::service(&seq), Ok(Service::Running | Service::Starting)) {
        return Ok(Running { port, ours: false });
    }
    Err(not_started(&seq, answer))
}

fn not_started(seq: &Path, answer: Result<Output, String>) -> String {
    let why = answer.map_or_else(|error| error, |output| said(&output).lines().collect::<Vec<_>>().join(" "));
    let lower = why.to_lowercase();
    let denied =
        lower.contains(&format!("os error {NEEDS_ELEVATION}")) || DENIED.iter().any(|said| lower.contains(said));
    let how = as_admin(seq, &START.join(" "));
    match denied {
        true => format!("starting Seq's service needs an administrator - {how}, then press u here"),
        false => format!("Seq's service didn't start ({why}) - {how} to see more"),
    }
}

/// The command to run by hand, and where: lazyrunner never raises its own rights.
fn as_admin(seq: &Path, args: &str) -> String {
    let folder = seq.parent().map(|folder| folder.display().to_string()).unwrap_or_default();
    let program = seq.file_name().unwrap_or_default().to_string_lossy();
    format!("run .\\{program} {args} in {folder}, in a terminal opened as administrator")
}

/// Starts stopping its service; it goes on after lazyrunner quits.
pub fn stop(ways: &Ways) -> Result<Child, String> {
    let seq = (ways.find)()?;
    let mut command = command(&seq, &STOP);
    command.stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|error| error.to_string())
}

/// What stops it by hand.
pub fn stop_by_hand(ways: &Ways) -> String {
    let seq = (ways.find)().unwrap_or_else(|_| format!("{PROGRAM}.exe").into());
    as_admin(&seq, &STOP.join(" "))
}

#[cfg(test)]
#[path = "installed_seq_tests.rs"]
pub(crate) mod tests;
