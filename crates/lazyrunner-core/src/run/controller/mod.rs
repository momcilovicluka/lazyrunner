//! The controller: everything lazyrunner does while it runs a project, as the PowerShell version's panel did it,
//! but event-driven. Commands (start, stop, restart, ...) come from the UI; what happens elsewhere comes back as
//! [`Event`]s; `tick` does the timed things. Nothing here blocks for long: builds, probes and port snapshots run
//! in tasks of their own, so keys and output keep flowing during a build.

mod adopt;
mod audit;
mod bookmarks;
mod branches;
#[cfg(test)]
mod build_map_tests;
mod builds;
mod bursts;
mod causes;
mod code_map;
pub mod compare;
pub mod compare_suites;
pub mod compose;
mod coverage;
mod handover;
mod headless;
pub use headless::{IDLE_MINUTES, IDLE_MINUTES_DEFAULT};
mod health;
pub use health::TARGETS;
mod crashes;
mod faults;
mod hidden_lines;
mod log_levels;
mod tunnels;
pub use crashes::{Crash, LOOP_CRASHES, Recovery};
pub use log_levels::{CATEGORIES, DEFAULT, LEVELS, LogLevel};
pub use tunnels::Tunnel;
pub mod database_files;
mod database_jobs;
pub mod events;
mod gate;
pub use gate::{AgentDoing, Ask, RunRecord, RunState};
mod memory;
mod memory_curve;
pub use memory::LowMemory;
mod waits;
#[cfg(test)]
mod waits_tests;
mod whose;
pub use whose::{SuiteResults, TestRunResults};
#[cfg(test)]
mod command_suites_tests;
mod held_program;
#[cfg(test)]
mod held_program_tests;
mod hooks;
mod impact;
pub mod installed_seq;
mod instances;
#[cfg(test)]
mod java_suites_tests;
mod jobs;
mod launch;
mod lint;
mod lint_writes;
mod live_levels;
mod logs;
mod migrations;
mod npm_ci;
mod overrides;
mod own_state;
mod parallel;
pub mod profile;
pub mod pull;
#[cfg(any(test, feature = "test-support"))]
mod pull_pretend;
mod pull_steps;
#[cfg(test)]
mod pull_tests;
mod queries;
mod runtime;
pub mod save_points;
pub mod seq_web;
mod session;
pub mod settings;
mod slots;
pub mod sources;
#[cfg(test)]
mod sources_tests;
mod stack;
mod start;
mod suites;
mod tasks;
mod test_watch;
#[cfg(test)]
mod tests;
mod tool_migrations;
#[cfg(test)]
mod tool_migrations_tests;
mod under_way;
mod update;
mod watch;
pub mod worktree_db;
#[cfg(test)]
mod worktree_db_tests;
mod worktrees;

use std::collections::{HashMap, VecDeque};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::Result;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use super::app::{AppState, Status};
use super::build::Timings;
use super::child::{Child, Guard};
use super::diff;
use super::history::{Durations, Kind};
use super::moments;
use super::net::{Listening, ProbeResult};
use super::ports::Ports;
use super::watcher::CodeWatcher;
use super::{Event, Tag};
use crate::apptypes::{self, Framework, Mode};
use crate::config::{ConfigFile, Toggle};
use crate::output::Hue;
use crate::paths::Paths;
use crate::profile::{App, Project};

pub use causes::LikelyCause;
pub use handover::{HANDOVER_VERSION, Handover, Passed, Releasing, pull as pull_handover, read as read_handover};
pub use launch::Choice;
pub use live_levels::{LiveLevel, LiveSet};
pub use migrations::{EfJob, Work};
pub use overrides::Override;
pub use queries::Queried;
pub use save_points::{Counts, DbDone, DbWork, Doing, Pending, Sessions};
pub use stack::{Database, Minute};
pub use suites::{TestBuild, Totals};
pub use test_watch::TestWatch;

/// Entries the panel's log keeps.
const MAX_LOG_ENTRIES: usize = 200;
/// The frames a second `"frameRate"` can ask for: fewer is a slideshow, more no display shows.
pub const LEAST_FRAME_RATE: u32 = 30;
pub const MOST_FRAME_RATE: u32 = 480;
/// lazyrunner.log starts over at startup past this size (the old one becomes lazyrunner.prev.log).
const LOG_FILE_CAP: u64 = 8 * 1024 * 1024;

/// A line in the panel's log (and lazyrunner.log).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntry {
    pub time: String,
    pub text: String,
    pub hue: Hue,
    /// The task run (its job) whose output it is: folded away once that run passes.
    pub task: Option<u64>,
}

/// A port an app needs that something else holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub key: String,
    pub port: u16,
    pub pid: u32,
    pub name: String,
    /// What started it, when it runs from this repo: a adopts it instead (#52).
    pub from: Option<String>,
    /// It's an app of another lazyrunner open (#36): which, and where - never adopted from here.
    pub held_by: Option<String>,
}

/// A running build (one at a time) or npm ci (one at a time, next to a build).
pub struct ToolJob {
    pub key: String,
    pub id: u64,
    pub child: Child,
    pub started: Instant,
    pub lines: Vec<String>,
    /// Projects built so far, and how many the build compiles (0: unknown).
    pub done: usize,
    pub total: usize,
    pub warnings: usize,
    /// npm ci or npm install: start the app once it's done.
    pub start_after: bool,
    /// What runs: "dotnet build", "npm ci", "npm install".
    pub what: &'static str,
}

/// When each app of the current start built, started and got up (seconds since the start), for the timeline.
#[derive(Clone, Copy, Debug, Default)]
struct Timeline {
    build_from: Option<f64>,
    build_to: Option<f64>,
    start_from: Option<f64>,
    up_at: Option<f64>,
}

#[derive(Debug, Default)]
struct Probe {
    in_flight: bool,
    last: Option<ProbeResult>,
    next_at: Option<Instant>,
}

/// What the controller needs to run a project.
pub struct Setup {
    pub project: Project,
    pub root: PathBuf,
    pub paths: Paths,
    pub events: UnboundedSender<Event>,
    /// Kills what lazyrunner started if it dies (Linux, macOS); `None` in tests.
    pub guard: Option<Arc<Guard>>,
}

pub struct Controller {
    pub project: Project,
    /// The apps on on this machine, in column order; `states` matches it.
    pub apps: Vec<App>,
    pub states: Vec<AppState>,
    pub root: PathBuf,
    pub branch: String,
    pub config: Value,
    pub log: VecDeque<LogEntry>,
    pub listening: Listening,
    pub conflicts: Vec<Conflict>,
    /// The apps that were starting when the conflicts stopped them: a starts the rest once it adopted its own.
    conflict_keys: Vec<String>,
    pub building: Option<ToolJob>,
    pub build_queue: Vec<String>,
    pub npm_ci: Option<ToolJob>,
    pub db_label: Option<String>,
    /// "ready in 12s", shown for a moment after a start.
    pub celebrate: Option<(String, Instant)>,
    pub profile_changed: bool,
    pub last_failed_log: Option<PathBuf>,
    /// Whether the last build of the current start failed (the tab turns red).
    pub last_build_failed: bool,
    /// The last build that ended by itself (not cancelled): its job's id, and whether it built.
    pub last_build_end: Option<(u64, bool)>,
    /// The errors of each app's last failed build, with their full paths (`y` copies them; the columns show them
    /// shortened). Gone once that app builds again.
    pub failed_build_errors: HashMap<String, Vec<String>>,
    /// Desktop notifications to show (title, message); the UI takes them and shows them when the setting is on.
    pub notifications: Vec<(String, String)>,
    /// What happened, as the control channel's `watch` events (a build starting and ending): the UI takes them each
    /// turn; while nobody takes them, only the newest are kept.
    pub announced: Vec<Value>,
    /// The test suites watched (w / W in the tests view), and what a save is about to run.
    pub test_watch: TestWatch,
    /// The launch profile or npm variant chosen for each app on this branch (x then p), when it isn't the profile's.
    launch_chosen: HashMap<String, String>,
    /// Each app's environment overrides on this branch (the start sheet), by name.
    env_overrides: HashMap<String, Vec<Override>>,
    /// The `"hooks"` setting whose problems were said last.
    hooks_said: Value,
    /// The update the hooks ran for.
    hooked_update: Option<String>,
    git_dir: Option<PathBuf>,
    pending_branch: Option<(String, Instant)>,
    config_file: ConfigFile,
    paths: Paths,
    state_dir: PathBuf,
    /// The folder for this worktree's own state ([`own_state::own_state_dir`]): the project's folder on its main checkout.
    own_dir: PathBuf,
    log_path: PathBuf,
    events: UnboundedSender<Event>,
    guard: Option<Arc<Guard>>,
    pub(crate) ports: HashMap<String, Option<u16>>,
    modes: HashMap<String, Option<Mode>>,
    frameworks: HashMap<String, Framework>,
    ready_pending: Vec<String>,
    /// The apps that wait to start until what they need is up (`"waitFor"`).
    held: Vec<waits::Held>,
    /// Held apps asked for by name: their next start doesn't wait.
    unwaited: Vec<String>,
    action_started: Option<Instant>,
    timeline: HashMap<String, Timeline>,
    /// The current start: all its keys (a cancelled build stops them), the APIs built so far, the build fingerprint.
    start_keys: Vec<String>,
    built: Vec<String>,
    force_build: bool,
    /// The builds in the queue are b / B's: the apps stay stopped afterwards.
    build_only: bool,
    fingerprint: Option<String>,
    lock_changed: Vec<String>,
    lock_warned: HashMap<String, String>,
    timings: Timings,
    /// How long builds, starts and npm ci took over their last runs (D).
    pub durations: Durations,
    /// Each app's last good build's warnings, to tell the next build's new ones (builds.json).
    pub build_warnings: HashMap<String, diff::Warnings>,
    /// The DbContexts of the apps with migrations (M), once the view opened.
    pub contexts: Option<Vec<super::migrations::Context>>,
    /// dotnet ef's job, and the ones waiting.
    /// The dotnet ef jobs running now, and the checks tried again on their own.
    pub migration_jobs: Vec<EfJob>,
    migration_retry: parallel::Retry,
    migration_queue: VecDeque<Work>,
    /// Whether the contexts `dotnet ef dbcontext list` finds are checked once found.
    migrations_check: bool,
    /// The HTTP requests the apps served (H).
    pub requests: super::requests::Requests,
    /// The starts, builds, switches and alerts, for the requests heatmap's time axis (#122).
    pub moments: super::moments::Moments,
    /// Each app against its targets: breaches, alerts, the p95 and 5xx series (#35).
    pub health: super::health::Watch,
    /// The calls the apps made to each other (#51).
    pub calls: super::calls::Calls,
    /// Where each app's config says its calls go: the caller, the app called, the file (#51).
    configured_calls: Vec<(String, String, String)>,
    /// The .NET apps whose projects reference a database's packages (EF Core, a SQL client) (#51).
    database_apps: Vec<String>,
    /// The test suites (T), found the first time the tests view opens.
    pub suites: Option<Vec<super::suites::Suite>>,
    /// Each suite's last runs, test by test (tests/test-history.json).
    pub test_history: super::test_history::TestHistory,
    /// The project's last test runs, all suites together (tests/test-runs.json).
    pub test_runs: super::test_history::TestRuns,
    /// Each suite's last full runs' code coverage (tests/coverage.json, #33).
    pub coverage: super::coverage::CoverageHistory,
    /// The code this test run runs on, worked out when its first suite starts.
    tests_code: Option<Option<String>>,
    /// What this test run runs on, for what a change affects (#78).
    tests_base: Option<Option<super::impact::Baseline>>,
    /// What changes affect (#78).
    impacts: impact::Impacts,
    /// Failures' likely causes (#34).
    causes: causes::Causes,
    /// The code map (#89).
    code_map: code_map::CodeMapJob,
    /// The queued .NET suites' projects building, in one MSBuild run.
    pub test_build: Option<TestBuild>,
    /// The suites waiting to run, in order.
    test_queue: Vec<String>,
    /// When the current test run began (its suites get one summary at the end), and its suites.
    tests_started: Option<Instant>,
    run_keys: Vec<String>,
    finding_suites: bool,
    /// The apps' last package scans (the audit view, A), the one scanning now, and those waiting.
    audits: crate::run::audit::Audits,
    auditing: Vec<String>,
    audit_retry: parallel::Retry,
    audit_queue: Vec<String>,
    /// The fix being installed from the audit view, and when each app's scan landed.
    audit_installing: Option<audit::Installing>,
    audit_landed: HashMap<String, Instant>,
    /// The scans asked for together (R): when they began and how many; and the last fix that failed to install (its
    /// app, its command, when).
    audit_batch: Option<(Instant, usize)>,
    audit_install_failed: Option<(String, String, Vec<String>, Instant)>,
    /// The lint runs and the targets' last results (#125).
    lint: lint::LintState,
    /// The audit's entry for the solution's projects no app builds, looked for once.
    audit_rest: std::sync::OnceLock<Option<App>>,
    /// The port map (P): each app's port, who holds it and who held it over the last minute.
    port_map: Ports,
    probes: HashMap<String, Probe>,
    listening_due: Option<Instant>,
    listening_in_flight: bool,
    /// A snapshot stalled and none came back since: the log said so once.
    listening_stalled: bool,
    /// When the snapshot in `listening` was asked for (an app started after that isn't in it yet).
    listening_at: Option<Instant>,
    listening_asked_at: Option<Instant>,
    /// The log said the ports couldn't be listed (once).
    listening_warned: bool,
    /// When apps were last stopped: their ports can take a moment to free.
    last_stop: Option<Instant>,
    /// A start waiting for the ports of just-stopped servers to free (only, force_build): tried again on the tick.
    /// Starts parked meanwhile join it (`None` = everything).
    waiting_start: Option<(Option<Vec<String>>, bool)>,
    /// The parked start is being tried again (it said it waits already).
    retrying_start: bool,
    next_job: u64,
    slow_tick_due: Option<Instant>,
    /// This lazyrunner in the registry of those open, and the others there (#36).
    registry: instances::Registry,
    /// The slot this worktree runs in, and each app's ports in it (#36).
    slotted: slots::Slotted,
    /// Its lifetime and the agents that called it lately (#36).
    agents: headless::Agents,
    /// Its builds and test runs at the machine-wide run gate, and whom each run was for (#36).
    gate: gate::GateState,
    /// Whom what it does now is for: the agent whose call it answers, none for you.
    caller: Option<String>,
    /// Each test run's results, for whom it ran, and who sent requests again.
    whose: whose::Whose,
    db_due: Option<Instant>,
    code: watch::CodeChanges,
    /// The code changes seen when the current start's builds began.
    code_at_start: u64,
    _watcher: Option<CodeWatcher>,
    /// A command app's code (its `watch`), watched; the last save of each, until it restarts.
    command_watchers: Vec<CodeWatcher>,
    command_changes: HashMap<String, (Instant, PathBuf)>,
    /// A command app's sources as its build began, for its stamp once it's built.
    command_fingerprints: HashMap<String, Option<String>>,
    /// The tasks running, and how each one's last run went.
    task_jobs: Vec<tasks::TaskJob>,
    composed: compose::Composed,
    /// Whether Seq's page answers yet.
    seq_web: seq_web::Answers,
    /// The Seq installed here, when the profile lists it.
    installed: installed_seq::InstalledSeq,
    /// The most units a command app's build has compiled in this session (cargo's `Compiling` lines): its bar's end.
    build_units: HashMap<String, usize>,
    /// Each app's build as a map (#82): the running one, else the last, kept across sessions.
    pub build_runs: HashMap<String, crate::run::build_map::BuildRun>,
    /// When each app's last build of this session began.
    pub builds_began: HashMap<String, Instant>,
    /// What reads the running build of a Rust or Java app into its map (#95).
    build_reader: Option<crate::run::build_map_reader::Reader>,
    /// The CPU capture under way (#83), each app's kept captures, the one just done, and dotnet-trace installing.
    pub profiling: Option<profile::Profiling>,
    pub profiles: HashMap<String, Vec<crate::run::profile::Profile>>,
    pub last_profiled: Option<(String, Instant)>,
    pub installing_trace: bool,
    /// What collecting coverage needs being added (the startup checklist's fix, #33).
    pub installing_coverage: bool,
    /// SqlPackage's install (the doctor's fix, or the database screen's y/n) is running.
    pub installing_sqlpackage: bool,
    /// What happened this session, by the hooks' event names (the About box counts them), and when it began.
    pub session: HashMap<&'static str, usize>,
    pub session_started: Instant,
    /// The session kept when lazyrunner last closed, until it's resumed (or set aside) at the start (#85).
    pub resume: Option<crate::run::session::Snapshot>,
    /// The sessions kept that can be resumed instead, the newest first.
    pub resume_choices: Vec<crate::run::session::Snapshot>,
    /// The apps that crashed and start again by themselves (#99).
    recoveries: crashes::Recoveries,
    crash_history: crashes::History,
    /// The apps' log levels set from lazyrunner (#101), kept ones loaded from the state folder.
    log_levels: log_levels::LogLevels,
    /// What changed for running on the last branch switch (#104): from, to, and the changes.
    pub branch_changes: Option<(String, String, Vec<crate::run::branch_changes::Change>)>,
    /// The repo's worktrees as last read (#36).
    pub worktrees: crate::run::worktrees::Board,
    /// The databases this checkout uses, as the registry has them, and the worktrees' copies (#36, 1.159.0).
    pub worktree_db: worktree_db::WorktreeDb,
    /// A new worktree being made (#36), its steps as they went.
    pub new_worktree: Option<crate::run::worktree_steps::Creation>,
    /// The worktree `git worktree remove` is removing.
    pub removing_worktree: Option<PathBuf>,
    /// A removal git refused that `--force` would do: the worktree and git's reason, for a second yes.
    pub worktree_refusal: Option<(PathBuf, String)>,
    /// The repo's branches and open pull requests as last read (#36), the branch `git switch` is moving to, and a
    /// switch lazyrunner made, from and to, until the screen has shown it.
    pub branches: crate::run::branches::Board,
    pub switching_branch: Option<String>,
    pub branch_switched: Option<(String, String)>,
    /// What reads the open pull requests (`gh`; the tests set their own).
    pub pull_requests: fn(&std::path::Path) -> crate::run::pulls::Pulls,
    /// The background jobs (#120), and what sends a trigger or a requeue to an app's dashboard (the tests set their
    /// own).
    pub jobs: crate::run::jobs::Board,
    pub jobs_dashboard: fn(&crate::run::jobs_dashboard::Command) -> Result<(), String>,
    /// Each .NET app's runtime as read over its diagnostics channel (#119), by key, the sessions reading them, and
    /// whether they're read at all (the tests that pretend apps run turn it off).
    pub runtime: HashMap<String, crate::run::runtime::Runtime>,
    runtime_sessions: HashMap<String, crate::run::runtime::Session>,
    pub read_runtime: bool,
    /// The apps shared through a tunnel (#102).
    tunnels: tunnels::Tunnels,
    /// The faults set on the calls between apps (#105).
    faults: faults::Faults,
    /// The spans the apps sent (#97), and the port lazyrunner receives them on.
    pub traces: crate::run::otlp::Traces,
    pub otlp_port: Option<u16>,
    /// The log receiver (`"logs": "lazyrunner"`): its port and the structured events the apps sent.
    pub logs: logs::Receiver,
    task_results: HashMap<String, tasks::TaskResult>,
    metric_roots: Arc<Mutex<Vec<(String, u32)>>>,
    /// The bookmarks kept in the state folder (#84), oldest first.
    bookmarks: Vec<super::bookmarks::Bookmark>,
    /// The database's save points (#110), the database job running and the last one done, and each database's tables
    /// as last counted.
    pub save_points: Vec<super::save_points::SavePoint>,
    pub db_work: Option<DbWork>,
    pub db_done: Option<DbDone>,
    pub db_counts: HashMap<String, Counts>,
    /// The files section's files, the `.bak` files lazyrunner made on servers, and each server's databases and their
    /// sizes, by server (#110).
    pub db_files: Vec<super::database_files::DbFile>,
    made_files: Vec<super::database_files::Made>,
    pub db_sizes: HashMap<String, database_files::Sizes>,
    /// The pull running or the last one, the pulls that went well, the older copies `keepPulled` offers to drop, the
    /// ones being dropped one after another, and where sources' passwords are kept (#110).
    pub pull: Option<pull::PullRun>,
    pulled: Vec<super::pull::Pulled>,
    pub pull_stale: Vec<super::pull::Pulled>,
    pull_drops: Vec<(String, String)>,
    pub(crate) credentials: Arc<dyn super::credentials::Store>,
    /// Each source's databases as last listed, the sources being listed now, the local databases linked to their
    /// remote twins, and the add form's try running and its answer (#114).
    pub catalogs: std::collections::BTreeMap<String, super::catalog::Catalog>,
    pub listing: Vec<String>,
    pub db_links: Vec<super::db_links::Link>,
    pub tried: Option<(u64, Result<sources::Tried, String>)>,
    /// What runs SqlPackage (tests put a script in its place).
    pub(crate) package: Arc<dyn super::sqlpackage::Package>,
    /// What runs SQL (sqlcmd; tests put a script in its place), and the secrets.json the tests use instead of the
    /// apps' own.
    pub(crate) sql: Arc<dyn super::sql::Sql>,
    pub(crate) secrets_at: Option<PathBuf>,
    /// The agents' read-only queries (#112), running or answered.
    queries: queries::Queries,
    /// The log categories at another level for a while, through the apps' user secrets (#112).
    live_levels: Vec<LiveLevel>,
    /// What runs for an app (tests swap in scripts) and the time (tests move it by hand: testing::clock).
    pub(crate) commands: Arc<dyn super::tools::Commands>,
    pub(crate) now: fn() -> Instant,
    /// The ports Windows reserved (`net::reserved_ranges`; the tests set their own).
    pub reserved: fn() -> Vec<super::net::PortRange>,
    /// The machine's memory free now, in MB (`metrics::available_memory_mb`; the tests set their own).
    pub free_memory: fn() -> f32,
    /// Each app's memory at its peak in its last run, and in this one.
    memory: memory::Peaks,
    /// Each app's memory over its run and its last one.
    memory_curves: memory_curve::Curves,
}

impl Controller {
    /// Ready to run `setup.project`'s apps in `setup.root`: its state folder, its apps' log files, the watchers.
    pub fn new(setup: Setup) -> Result<Self> {
        let Setup { project, root, paths, events, guard } = setup;
        let config_file = ConfigFile::new(&paths.config_file);
        let config = config_file.load(Some(&project.id));
        let state_dir = paths.project_state(&project.id)?;
        let own_dir = own_state::own_state_dir(&state_dir, &root);
        let apps = project.active_apps(&config, &config_file.path)?;
        let lint = lint::LintState::new(crate::run::lint::load(&own_dir));
        let log_path = paths.state_dir.join("lazyrunner.log");
        if std::fs::metadata(&log_path).is_ok_and(|meta| meta.len() > LOG_FILE_CAP) {
            let _ = std::fs::rename(&log_path, log_path.with_extension("prev.log"));
        }
        let mut states: Vec<AppState> = apps.iter().map(|app| AppState::new(&app.key)).collect();
        let mut log_problems = Vec::new();
        let own_state::OwnState {
            mut runs,
            audits,
            log_levels: kept_levels,
            build_runs,
            profiles,
            build_warnings,
            test_history,
            test_runs,
            coverage,
        } = own_state::OwnState::load(&own_dir, &project.apps);
        let save_points = super::save_points::load(&state_dir);
        let bookmarks = super::bookmarks::load(&state_dir);
        let made_files = super::database_files::load(&state_dir);
        let pulled = super::pull::load(&state_dir);
        let catalogs = super::catalog::load(&state_dir);
        let db_links = super::db_links::load(&state_dir);
        for state in &mut states {
            state.filter = apptypes::level_filter(&config, &state.key);
            state.hidden = super::hidden_lines::load(&config, &state.key);
            state.view = apptypes::column_view(&config, &state.key);
            state.previous = runs.remove(&state.key);
            if let Err(error) = state.open_log(&own_dir.join(own_state::LOGS)) {
                log_problems.push(format!("! {}'s output isn't saved to a log file ({error})", state.key));
            }
        }
        let watcher = super::watcher::watch(&root.join(&project.source_dir), events.clone());
        let metric_roots = Arc::new(Mutex::new(Vec::new()));
        watch::spawn_metrics(Arc::clone(&metric_roots), events.clone());
        let otlp_port = crate::run::otlp::listen(events.clone(), project.receive_logs);
        let logs = logs::Receiver::start(project.receive_logs, events.clone());
        let memory = memory::Peaks::load(&state_dir);
        let memory_curves = memory_curve::Curves::new(&state_dir);
        let mut controller = Self {
            timings: Timings::load(&state_dir),
            durations: Durations::load(&state_dir),
            build_warnings,
            contexts: None,
            migration_jobs: Vec::new(),
            migration_retry: parallel::Retry::default(),
            migration_queue: VecDeque::new(),
            migrations_check: false,
            requests: Default::default(),
            moments: Default::default(),
            health: Default::default(),
            calls: Default::default(),
            configured_calls: Vec::new(),
            database_apps: Vec::new(),
            suites: None,
            test_history,
            test_runs,
            coverage,
            tests_code: None,
            tests_base: None,
            impacts: impact::Impacts::default(),
            causes: causes::Causes::default(),
            code_map: code_map::CodeMapJob::default(),
            test_build: None,
            test_queue: Vec::new(),
            tests_started: None,
            run_keys: Vec::new(),
            finding_suites: false,
            audits,
            auditing: Vec::new(),
            audit_retry: parallel::Retry::default(),
            audit_queue: Vec::new(),
            audit_installing: None,
            audit_landed: HashMap::new(),
            audit_batch: None,
            lint,
            audit_install_failed: None,
            audit_rest: std::sync::OnceLock::new(),
            port_map: Ports::default(),
            project,
            apps,
            states,
            root: PathBuf::new(),
            branch: String::new(),
            config,
            log: VecDeque::new(),
            listening: Listening::default(),
            conflicts: Vec::new(),
            conflict_keys: Vec::new(),
            building: None,
            build_queue: Vec::new(),
            npm_ci: None,
            db_label: None,
            celebrate: None,
            profile_changed: false,
            last_failed_log: None,
            last_build_failed: false,
            last_build_end: None,
            failed_build_errors: HashMap::new(),
            notifications: Vec::new(),
            announced: Vec::new(),
            hooks_said: Value::Null,
            launch_chosen: HashMap::new(),
            env_overrides: HashMap::new(),
            test_watch: TestWatch::default(),
            hooked_update: None,
            git_dir: None,
            pending_branch: None,
            config_file,
            paths,
            state_dir,
            own_dir,
            log_path,
            events,
            guard,
            ports: HashMap::new(),
            modes: HashMap::new(),
            frameworks: HashMap::new(),
            ready_pending: Vec::new(),
            held: Vec::new(),
            unwaited: Vec::new(),
            action_started: None,
            timeline: HashMap::new(),
            start_keys: Vec::new(),
            built: Vec::new(),
            force_build: false,
            build_only: false,
            fingerprint: None,
            lock_changed: Vec::new(),
            lock_warned: HashMap::new(),
            probes: HashMap::new(),
            listening_due: None,
            listening_in_flight: false,
            listening_stalled: false,
            listening_at: None,
            listening_asked_at: None,
            listening_warned: false,
            last_stop: None,
            waiting_start: None,
            retrying_start: false,
            next_job: 0,
            slow_tick_due: None,
            registry: instances::Registry::default(),
            slotted: slots::Slotted::default(),
            agents: headless::Agents::default(),
            gate: gate::GateState::default(),
            caller: None,
            whose: whose::Whose::default(),
            db_due: None,
            code: watch::CodeChanges::default(),
            code_at_start: 0,
            _watcher: watcher,
            command_watchers: Vec::new(),
            command_changes: HashMap::new(),
            command_fingerprints: HashMap::new(),
            task_jobs: Vec::new(),
            composed: compose::Composed::default(),
            seq_web: seq_web::Answers::default(),
            installed: installed_seq::InstalledSeq::default(),
            build_units: HashMap::new(),
            build_reader: None,
            build_runs,
            builds_began: HashMap::new(),
            profiling: None,
            profiles,
            last_profiled: None,
            installing_trace: false,
            installing_coverage: false,
            installing_sqlpackage: false,
            session: HashMap::new(),
            session_started: Instant::now(),
            resume: None,
            resume_choices: Vec::new(),
            recoveries: Default::default(),
            crash_history: Default::default(),
            log_levels: kept_levels,
            branch_changes: None,
            worktrees: Default::default(),
            worktree_db: Default::default(),
            new_worktree: None,
            removing_worktree: None,
            worktree_refusal: None,
            branches: Default::default(),
            switching_branch: None,
            branch_switched: None,
            pull_requests: crate::run::pulls::read,
            jobs: Default::default(),
            jobs_dashboard: crate::run::jobs_dashboard::send,
            runtime: HashMap::new(),
            runtime_sessions: HashMap::new(),
            read_runtime: true,
            tunnels: Default::default(),
            faults: Default::default(),
            traces: Default::default(),
            otlp_port,
            logs,
            task_results: HashMap::new(),
            metric_roots,
            save_points,
            bookmarks,
            db_work: None,
            db_done: None,
            db_counts: HashMap::new(),
            db_files: Vec::new(),
            made_files,
            db_sizes: HashMap::new(),
            pull: None,
            pulled,
            pull_stale: Vec::new(),
            pull_drops: Vec::new(),
            credentials: super::credentials::system(),
            catalogs,
            listing: Vec::new(),
            db_links,
            tried: None,
            package: Arc::new(super::sqlpackage::SqlPackage),
            sql: Arc::new(super::sql::Sqlcmd),
            secrets_at: None,
            queries: Vec::new(),
            live_levels: Vec::new(),
            commands: Arc::new(super::tools::Tools),
            now: Instant::now,
            reserved: super::net::reserved_ranges,
            free_memory: crate::metrics::available_memory_mb,
            memory,
            memory_curves,
        };
        if let Some(problem) = controller.durations.problem.take() {
            controller.add_log(problem, Hue::Yellow);
        }
        for problem in log_problems {
            controller.add_log(problem, Hue::Yellow);
        }
        if controller._watcher.is_none() && root.join(&controller.project.source_dir).is_dir() {
            let dir = root.join(&controller.project.source_dir);
            controller.add_log(
                format!("Can't watch {} for code changes (restart on code change is off)", dir.display()),
                Hue::Yellow,
            );
        }
        controller.set_root(&root);
        controller.apply_health_targets();
        controller.put_back_left_over();
        Ok(controller)
    }

    /// Runs the project in `root` (another worktree of it, say).
    pub fn set_root(&mut self, root: &Path) {
        let opening = self.root.as_os_str().is_empty();
        if !opening && self.root != root {
            let name =
                root.file_name().map_or_else(|| root.display().to_string(), |name| name.to_string_lossy().into());
            self.moments.note(moments::Kind::Worktree, None, format!("switched to the worktree {name}"), (self.now)());
        }
        self.root = root.to_path_buf();
        self.command_watchers = self
            .apps
            .iter()
            .filter_map(|app| {
                let command = app.command().filter(|command| !command.watch.is_empty())?;
                let dir = root.join(&command.cwd);
                super::watcher::watch_command(&dir, &command.watch, &app.key, self.events.clone())
            })
            .collect();
        self.git_dir = super::tools::git_dir(root);
        let own = super::worktrees::state_folder(&self.state_dir, root, self.git_dir.as_deref());
        self.switch_own_state(own);
        self.place_services();
        self.branch = self.git_dir.as_deref().and_then(super::tools::branch).unwrap_or_default();
        self.pending_branch = None;
        self.apply_launch_choices();
        self.update_modes();
        self.frameworks.clear();
        for app in &self.apps {
            if let Some(framework) = apptypes::framework(root, app) {
                self.frameworks.insert(app.key.clone(), framework);
            }
            if !app.traits().variants {
                self.ports.insert(app.key.clone(), apptypes::port(root, app, &self.apps));
            }
        }
        self.refresh_db_label();
        self.take_slot();
        self.migrations_hash_due();
        self.refresh_databases();
    }

    // ---------------------------------------------------------------- lookups

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    /// This project's state folder, shared by its worktrees (timings, bookmarks, what the palette ran lately).
    pub fn state_folder(&self) -> &std::path::Path {
        &self.state_dir
    }

    /// The folder for this worktree's own state (its session, build stamps, test results, logs): the project's
    /// folder on the main checkout, a folder of its own in a linked worktree (#36).
    pub fn own_state(&self) -> &std::path::Path {
        &self.own_dir
    }

    pub fn index(&self, key: &str) -> Option<usize> {
        self.apps.iter().position(|app| app.key == key)
    }

    pub fn app(&self, key: &str) -> Option<&App> {
        self.apps.iter().find(|app| app.key == key)
    }

    pub fn state(&self, key: &str) -> Option<&AppState> {
        self.index(key).map(|index| &self.states[index])
    }

    fn state_mut(&mut self, key: &str) -> Option<&mut AppState> {
        self.index(key).map(|index| &mut self.states[index])
    }

    pub fn keys(&self) -> Vec<String> {
        self.apps.iter().map(|app| app.key.clone()).collect()
    }

    pub fn is_running(&self, key: &str) -> bool {
        self.state(key).is_some_and(AppState::is_running)
    }

    /// The port an app listens on in this checkout (its variant's, for an npm app), moved into this worktree's slot
    /// (#36) when it moves.
    pub fn port(&self, key: &str) -> Option<u16> {
        let port = self.base_port(key)?;
        if !self.moves(key) {
            return Some(port);
        }
        self.slot().shift(port).or(Some(port))
    }

    /// The port map (P): each app's port and who holds it, as the last snapshot had it.
    pub fn port_map(&self) -> &Ports {
        &self.port_map
    }

    /// Reads the ranges Windows reserved again, for the port map (netsh; kept a minute).
    pub fn read_reserved(&mut self) {
        self.port_map.reserved = (self.reserved)();
    }

    /// The port map's `r` (and its opening): the reserved ranges and the listening ports read again, now.
    pub fn rescan_ports(&mut self) {
        self.read_reserved();
        self.request_listening(true);
    }

    /// The apps a start is waiting for to answer ("Ready in ..." once they all do).
    pub fn getting_ready(&self) -> &[String] {
        &self.ready_pending
    }

    pub fn mode(&self, key: &str) -> Option<&Mode> {
        self.modes.get(key).and_then(Option::as_ref)
    }

    /// An npm app's front-end framework, as this checkout's package.json says.
    pub fn framework(&self, key: &str) -> Option<Framework> {
        self.frameworks.get(key).copied()
    }

    /// The names of these apps, as the log says them: "Orders + Billing".
    pub fn names(&self, keys: &[String]) -> String {
        keys.iter().filter_map(|key| self.app(key)).map(|app| app.name.as_str()).collect::<Vec<_>>().join(" + ")
    }

    pub fn timing_estimate(&self, kind: &str, key: &str) -> Option<f64> {
        self.timings.estimate(kind, key)
    }

    /// Records a finished run in the durations history. Returns what a successful run's log line adds when it was
    /// notably off its usual (" · 18% slower than usual (36s)").
    fn record_duration(&mut self, kind: Kind, key: &str, seconds: f64, ok: bool) -> String {
        let label = self.app(key).map_or_else(|| key.to_string(), |app| app.name.clone());
        self.record_duration_as(kind, key, &label, seconds, ok)
    }

    /// Records a finished run under its own label (a test suite's name).
    fn record_duration_as(&mut self, kind: Kind, key: &str, label: &str, seconds: f64, ok: bool) -> String {
        if let Some(why) = self.durations.add(kind, key, label, seconds, ok) {
            self.add_log(format!("Couldn't save the durations history - {why}"), Hue::Yellow);
        }
        if ok { self.durations.note(kind, key) } else { String::new() }
    }

    pub fn is_busy(&self) -> bool {
        self.building.is_some()
    }

    // ---------------------------------------------------------------- the log

    /// A line in the panel's log and in lazyrunner.log.
    pub fn add_log(&mut self, text: impl Into<String>, hue: Hue) {
        let text = text.into();
        let now = jiff::ZonedDateTime::now();
        let time = now.strftime(crate::time::CLOCK).to_string();
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&self.log_path) {
            let _ = writeln!(file, "{} {time} {text}", now.strftime(crate::time::DAY));
        }
        self.log.push_back(LogEntry { time, text, hue, task: None });
        while self.log.len() > MAX_LOG_ENTRIES {
            self.log.pop_front();
        }
    }

    fn pane(&mut self, key: &str, text: &str, hue: Hue) {
        let now = (self.now)();
        if let Some(state) = self.state_mut(key) {
            state.add_line(text, hue, now);
        }
    }

    // ---------------------------------------------------------------- events

    pub fn handle(&mut self, event: Event) {
        let now = (self.now)();
        match event {
            Event::Output { tag: Tag::App { key, generation }, line } => {
                let Some(index) = self.index(&key) else { return };
                if self.states[index].generation == generation {
                    let app = self.apps[index].clone();
                    let was_ready = self.states[index].ready_line;
                    let lines_before = self.states[index].output.total();
                    let request = self.states[index].receive(&app, &line, now);
                    self.find_bookmarks(index, lines_before, now);
                    if self.states[index].ready_line != was_ready {
                        self.watch_states();
                    }
                    let calls = self.states[index].outgoing.take();
                    if !calls.is_empty() {
                        self.calls.add(calls, now);
                    }
                    // lazyrunner's own probe of the app isn't one of its requests.
                    if let Some(request) = request.filter(|request| request.path != watch::probe_path(&app))
                        && self.requests.merge(&key, request, jiff::ZonedDateTime::now())
                    {
                        self.states[index].requests += 1;
                    }
                }
            }
            Event::Output { tag: Tag::Build { key, job }, line } => self.build_output(&key, job, &line),
            Event::Output { tag: Tag::NpmCi { key, job }, line } => self.npm_ci_output(&key, job, &line),
            Event::Output { tag: Tag::Task { key, job }, line } => self.task_output(&key, job, &line),
            Event::Output { tag: Tag::Tunnel { key, job }, line } => self.tunnel_output(&key, job, &line),
            Event::Exited { tag: Tag::App { key, generation }, code } => self.app_exited(&key, generation, code),
            Event::Exited { tag: Tag::Build { key, job }, code } => self.build_exited(&key, job, code),
            Event::Exited { tag: Tag::NpmCi { key, job }, code } => self.npm_ci_exited(&key, job, code),
            Event::Exited { tag: Tag::Task { key, job }, code } => self.task_exited(&key, job, code),
            Event::Exited { tag: Tag::Tunnel { key, job }, code } => self.tunnel_exited(&key, job, code),
            Event::Output { tag: Tag::Lint { key, job }, line } => self.lint_output(&key, job, &line),
            Event::Exited { tag: Tag::Lint { key, job }, code } => self.lint_exited(&key, job, code),
            Event::Output { tag: Tag::Suite { key, job }, line } => self.suite_output(&key, job, &line),
            Event::Exited { tag: Tag::Suite { key, job }, code } => self.suite_exited(&key, job, code),
            Event::Output { tag: Tag::TestBuild { job }, line } => self.test_build_output(job, &line),
            Event::Exited { tag: Tag::TestBuild { job }, code } => self.test_build_exited(job, code),
            Event::Output { tag: Tag::Migration { job }, line } => self.migration_output(job, &line),
            Event::Exited { tag: Tag::Migration { job }, code } => self.migration_exited(job, code),
            Event::Listening(listening) => {
                if let Some(problem) = listening.problem.as_ref().filter(|_| !self.listening_warned) {
                    self.listening_warned = true;
                    let text = format!("! Couldn't list the listening ports ({problem}) - readiness may lag");
                    self.add_log(text, Hue::Yellow);
                }
                self.listening = listening;
                self.watch_external();
                let wanted: Vec<(String, u16, bool)> = self
                    .apps
                    .iter()
                    .flat_map(|app| self.app_ports(&app.key).into_iter().map(move |port| (app.key.clone(), port)))
                    .map(|(key, port)| {
                        let own = self.is_running(&key) || self.docker_holds(&key, port);
                        (key, port, own)
                    })
                    .collect();
                self.port_map.update(&wanted, &self.listening, now);
                self.listening_in_flight = false;
                self.listening_stalled = false;
                self.listening_at = self.listening_asked_at;
                self.watch_states();
            }
            Event::Probe { key, generation, result } => self.probe_result(&key, generation, result),
            Event::Metrics(samples) => self.metrics(samples),
            Event::FileChanged(path) => {
                self.test_file_saved(&path, true, now);
                self.impact_soon(now);
                self.code_soon(now);
                self.code.changed(path, now);
            }
            Event::CommandFileChanged { key, path } => {
                self.command_changes.insert(key, (now, path));
            }
            Event::TestFileChanged(path) => {
                self.test_file_saved(&path, false, now);
                self.impact_soon(now);
                self.code_soon(now);
            }
            Event::Impact(found) => self.impact_done(found),
            Event::Causes { key, stamp, found } => self.causes_done(key, stamp, found),
            Event::Code { map, cache, done } => self.code_arrived(*map, cache.map(|cache| *cache), done),
            Event::Suites(found) => self.suites_found(found),
            Event::Audit { key, result } => self.audit_done(key, result),
            Event::Profiled { key, result } => self.profiled(key, result),
            Event::TraceInstalled { result } => self.trace_installed(result),
            Event::CoverageInstalled { result } => self.coverage_installed(result),
            Event::Spans(spans) => self.traces.add(spans),
            Event::LogEvents(events) => self.log_events_arrived(events),
            Event::OtlpLogs(events) => self.otlp_logs_arrived(events),
            Event::AuditInstalled { key, result } => self.audit_installed(key, result),
            Event::HookFailed { event, run, problem } => self.hook_failed(&event, &run, &problem),
            Event::ComposeServices { key, generation, services } => self.compose_arrived(key, generation, services),
            Event::ContainerEngine(engine) => self.engine_arrived(engine),
            Event::ComposeConfig { key, config } => self.compose_config_arrived(key, config),
            Event::SeqAnswered { of, ready } => self.seq_answered(of, ready),
            Event::SeqBegun { start, begun } => self.seq_begun(start, begun),
            Event::SeqService { generation, gone } => self.seq_service(generation, gone),
            Event::Sql { job, news } => self.sql_news(job, news),
            Event::DatabaseFiles { job, news } => self.files_news(job, news),
            Event::Pull { job, news } => self.pull_news(job, news),
            Event::Sources(news) => self.sources_news(news),
            Event::Worktrees { generation, news } => self.worktrees.apply(generation, news),
            Event::NewWorktree { job, news } => self.new_worktree_news(job, news),
            Event::WorktreeRemoved { path, force, result } => self.worktree_removed(path, force, result),
            Event::Branches { generation, listing } => self.branches.listed(generation, listing),
            Event::Pulls { generation, pulls } => self.branches.pulled(generation, pulls),
            Event::BranchSwitched { switch, result } => self.branch_switch_ended(switch, result),
            Event::JobsFound { hosted } => self.jobs_found(hosted),
            Event::Jobs { generation, read } => self.jobs_read(generation, read),
            Event::JobFailure { id, failure } => _ = self.jobs.failures.insert(id, Some(failure)),
            Event::JobsSent { command, result } => self.jobs_sent(command, result),
            Event::Runtime { key, root, news } => self.runtime_news(key, root, news),
        }
    }

    // ---------------------------------------------------------------- stopping

    /// Stops one app's process tree; false when it wasn't running.
    fn stop_app(&mut self, key: &str, reason: &str) -> bool {
        let Some(index) = self.index(key) else { return false };
        if crate::profile::services::is_installed(&self.apps[index]) {
            return self.stop_installed(index);
        }
        if self.states[index].child.is_none() && self.states[index].external.is_some() {
            return self.let_go(index);
        }
        let Some(child) = self.states[index].child.take() else { return false };
        child.kill();
        drop(child);
        self.end_app_live_levels(key, "it stopped");
        self.stop_compose(key);
        self.states[index].status = Status::Stopped;
        if let Some(port) = self.port(key) {
            self.listening.ports.remove(&port);
        }
        self.last_stop = Some((self.now)());
        self.pane(key, &format!("■ {reason}"), Hue::DarkGray);
        self.update_metric_roots();
        true
    }

    /// Stops `only` (all when `None`), and says what it stopped unless `quiet`.
    pub fn stop(&mut self, only: Option<&[String]>, quiet: bool) {
        let keys: Vec<String> =
            self.keys().into_iter().filter(|key| only.is_none_or(|only| only.contains(key))).collect();
        if only.is_none() {
            self.conflicts.clear();
        }
        match only {
            None => self.waiting_start = None,
            Some(only) => {
                // Stopped now: no longer waiting to start (the others still are).
                if let Some((parked, force_build)) = self.waiting_start.take() {
                    let mut parked = parked.unwrap_or_else(|| self.keys());
                    parked.retain(|key| !only.contains(key));
                    self.waiting_start = (!parked.is_empty()).then_some((Some(parked), force_build));
                }
            }
        }
        self.ready_pending.retain(|key| !keys.contains(key));
        let waited = self.unhold(&keys);
        self.forget_crashes(&keys);
        for key in &keys {
            self.probes.remove(key); // results in flight belong to the old servers
        }
        let adopted = |key: &String| {
            let external = self.state(key).is_some_and(|state| state.external.is_some() && state.is_running());
            external || self.leaves_running(key)
        };
        let (outside, owned): (Vec<String>, Vec<String>) = keys.iter().cloned().partition(adopted);
        let stopped: Vec<String> = owned.iter().filter(|key| self.stop_app(key, "stopped")).cloned().collect();
        let let_go: Vec<String> = outside.iter().filter(|key| self.stop_app(key, "let go")).cloned().collect();
        self.request_listening(true);
        if quiet {
            return;
        }
        if !waited.is_empty() {
            let names = self.names(&waited);
            self.add_log(format!("{names} no longer waits to start."), Hue::Gray);
        }
        if stopped.is_empty() && let_go.is_empty() && waited.is_empty() {
            self.add_log("Nothing was running.", Hue::Gray);
        }
        if !stopped.is_empty() {
            let names = self.names(&stopped);
            self.add_log(format!("Stopped {names}."), Hue::Gray);
        }
        if !let_go.is_empty() {
            let names = self.names(&let_go);
            self.add_log(format!("Let {names} go - running on outside lazyrunner."), Hue::Gray);
        }
    }

    /// The apps Stop all and Restart all leave running (includeInAll, stopFrontendOnStop). A restart still restarts
    /// one whose branch needs another variant.
    pub(super) fn kept_keys(&mut self, for_restart: bool) -> Vec<String> {
        let mut kept: Vec<String> = self
            .apps
            .iter()
            .filter(|app| !apptypes::in_stop_all(&self.config, app))
            .map(|app| app.key.clone())
            .collect();
        if for_restart && !kept.is_empty() {
            self.update_modes();
            kept.retain(|key| !self.mode_changed(key));
        }
        kept
    }

    /// S, and `lazyrunner stop`.
    pub fn stop_all(&mut self) {
        let kept = self.kept_keys(false);
        if self.building.is_some() || self.build_waiting() {
            self.cancel_build(false);
        }
        if self.npm_ci.as_ref().is_some_and(|job| !kept.contains(&job.key)) {
            self.stop_npm_ci();
        }
        if kept.is_empty() {
            self.stop(None, false);
            return;
        }
        let keys: Vec<String> = self.keys().into_iter().filter(|key| !kept.contains(key)).collect();
        if !keys.is_empty() {
            self.stop(Some(&keys), false);
        }
        let running: Vec<String> = kept.iter().filter(|key| self.is_running(key)).cloned().collect();
        if !running.is_empty() {
            let names = self.names(&running);
            self.add_log(format!("{names} kept running (, then s: make Stop all include it)."), Hue::DarkGray);
        } else if keys.is_empty() {
            self.add_log("Nothing was running.", Hue::Gray);
        }
    }

    pub fn restart(&mut self, reason: &str, only: Option<&[String]>, force_build: bool) {
        self.restart_from(reason, only, force_build, false);
    }

    /// A restart, `by_hand` when you asked for it (a key, the command line, an agent): with a save point pinned, it
    /// rewinds there first when `"rewindPinned"` says so.
    pub(crate) fn restart_from(&mut self, reason: &str, only: Option<&[String]>, force_build: bool, by_hand: bool) {
        let kept = if only.is_some() { Vec::new() } else { self.kept_keys(true) };
        let stop_keys: Option<Vec<String>> = match only {
            Some(only) => Some(only.to_vec()),
            None if !kept.is_empty() => Some(self.keys().into_iter().filter(|key| !kept.contains(key)).collect()),
            None => None,
        };
        let names = stop_keys.as_ref().map_or(String::new(), |keys| format!(" {}", self.names(keys)));
        self.add_log(format!("Restarting{names} ({reason})"), Hue::Cyan);
        if stop_keys.is_some() || kept.is_empty() {
            self.stop(stop_keys.as_deref(), true);
        }
        if self.rewind_pinned_first(by_hand, only, force_build) {
            return;
        }
        self.start(only, force_build);
    }

    /// Space: start the focused app, or stop it.
    pub fn toggle(&mut self, key: &str) {
        if self.is_running(key)
            || self.building.as_ref().is_some_and(|job| job.key == key)
            || self.build_queue.iter().any(|k| k == key)
            || self.npm_ci.as_ref().is_some_and(|job| job.key == key)
        {
            self.stop_focused(key);
        } else {
            self.start(Some(&[key.to_string()]), false);
        }
    }

    /// s: stop the focused app, or cancel its build, take it out of the build queue, or cancel its npm ci.
    pub fn stop_focused(&mut self, key: &str) {
        let name = self.app(key).map(|app| app.name.clone()).unwrap_or_default();
        if self.building.as_ref().is_some_and(|job| job.key == key) {
            self.cancel_build(true);
            return;
        }
        if self.build_queue.iter().any(|queued| queued == key) {
            self.build_queue.retain(|queued| queued != key);
            let what = if self.build_only { "built" } else { "built or started" };
            self.add_log(format!("{name} won't be {what} this time"), Hue::Yellow);
            if self.build_queue.is_empty() && self.building.is_none() {
                self.build_only = false;
                self.gate_done(crate::run::gate::Op::Build, RunState::Cancelled);
            }
            return;
        }
        if self.npm_ci.as_ref().is_some_and(|job| job.key == key) {
            self.unhold(&[key.to_string()]);
            self.stop_npm_ci();
            return;
        }
        self.stop(Some(&[key.to_string()]), false);
    }

    /// Before quitting: cancel the build, npm ci and the tests, and stop every app, quietly. Their runs are kept to
    /// compare the next ones with - but not those handed over to the next lazyrunner, which go on. What it held or
    /// waited for at the run gate goes back, and its apps' memory peaks are kept.
    pub fn shutdown(&mut self) {
        let handed_over = |state: &AppState| state.is_running() && state.child.is_none();
        let kept: Vec<bool> =
            (0..self.states.len()).map(|index| !handed_over(&self.states[index]) && self.keep_run(index)).collect();
        if kept.contains(&true) {
            self.save_runs();
        }
        self.end_every_live_level();
        self.stop_runtime();
        self.stop_tests(true);
        self.stop_migrations();
        if self.building.is_some() || self.build_waiting() {
            self.cancel_build(false);
        }
        self.stop_npm_ci();
        self.stop(None, true);
        self.finish_installed();
        self.save_memory_peaks();
        self.save_memory_curves();
        self.gate_release_all();
        for state in &mut self.states {
            state.flush_log();
        }
    }

    /// Before an app's next run: the run it had becomes the one the next compares with (`Alt+d`), kept in runs.json
    /// too.
    pub(super) fn remember_run(&mut self, index: usize) {
        if self.keep_run(index) {
            self.save_runs();
        }
    }

    /// App `index`'s run so far as the one its next run compares with; a run with no lines left (Ctrl+L) leaves the
    /// one before it.
    fn keep_run(&mut self, index: usize) -> bool {
        let state = &mut self.states[index];
        if state.run_from == 0 {
            return false;
        }
        let digest = diff::Digest::of(&state.output, state.run_from);
        if digest.shapes.is_empty() {
            return false;
        }
        state.previous = Some(digest);
        true
    }

    fn save_runs(&mut self) {
        let runs: HashMap<&str, &diff::Digest> =
            self.states.iter().filter_map(|state| Some((state.key.as_str(), state.previous.as_ref()?))).collect();
        if let Err(error) = diff::save(&self.own_dir, &runs) {
            self.add_log(
                format!("! The runs to compare the next ones with (Alt+d) aren't saved ({error})"),
                Hue::Yellow,
            );
        }
    }

    // ---------------------------------------------------------------- settings

    /// Saves one setting and uses it from now on.
    pub fn set_setting(&mut self, name: &str, value: Value) {
        match self.config_file.set(Some(&self.project.id), name, value) {
            Ok(config) => self.config = config,
            Err(error) => self.add_log(format!("✗ {error}"), Hue::Red),
        }
    }

    /// Saves a setting for this project alone (its own theme); `None` goes back to the one every project uses.
    pub fn set_own_setting(&mut self, name: &str, value: Option<Value>) {
        match self.config_file.set_own(&self.project.id, name, value) {
            Ok(config) => self.config = config,
            Err(error) => self.add_log(format!("✗ {error}"), Hue::Red),
        }
    }

    /// This project's own value of a setting, when it has one.
    pub fn own_setting(&self, name: &str) -> Option<Value> {
        self.config_file.own(&self.project.id, name)
    }

    /// Reads the settings file again (Ctrl+R): a hand edit counts from now on.
    pub fn reload_settings(&mut self) {
        self.config = self.config_file.load(Some(&self.project.id));
        for state in &mut self.states {
            state.filter = apptypes::level_filter(&self.config, &state.key);
            state.hidden = super::hidden_lines::load(&self.config, &state.key);
            state.view = apptypes::column_view(&self.config, &state.key);
        }
    }

    /// f: which of an app's lines its column shows, from now on and next time (saved with the project's settings).
    pub fn set_level_filter(&mut self, key: &str, filter: crate::output::LevelFilter) {
        if let Some(state) = self.states.iter_mut().find(|state| state.key == key) {
            (state.filter, state.scroll) = (filter, 0);
        }
        let chosen = (filter != crate::output::LevelFilter::All).then(|| json!(filter.key()));
        self.set_app_setting(key, "filter", chosen);
    }

    /// Saves one of app `key`'s own settings, or drops it.
    fn set_app_setting(&mut self, key: &str, name: &str, value: Option<Value>) {
        let mut apps = self.config["apps"].clone();
        if !apps.is_object() {
            apps = json!({});
        }
        match value {
            Some(value) => apps[key][name] = value,
            None => {
                if let Some(app) = apps.get_mut(key).and_then(Value::as_object_mut) {
                    app.remove(name);
                }
            }
        }
        self.set_setting("apps", apps);
    }

    /// v: how an app's column shows its output, from now on and next time (saved with the project's settings, as
    /// its width is).
    pub fn set_column_view(&mut self, key: &str, view: crate::output::ColumnView) {
        if let Some(state) = self.states.iter_mut().find(|state| state.key == key) {
            state.view = view;
        }
        let mut views = self.config["columnViews"].clone();
        if !views.is_object() {
            views = json!({});
        }
        views[key] = json!(view.key());
        self.set_setting("columnViews", views);
    }

    /// The frames a second `"frameRate"` asks for (30 to 480), or `None` for `"auto"` (or none set): the display's.
    pub fn frame_rate(&self) -> Option<u32> {
        let rate = self.config["frameRate"].as_u64()?;
        Some(u32::try_from(rate).unwrap_or(MOST_FRAME_RATE).clamp(LEAST_FRAME_RATE, MOST_FRAME_RATE))
    }

    /// An on/off setting; restart on code change is off in a headless lazyrunner (#36).
    pub fn setting(&self, toggle: Toggle) -> bool {
        toggle.read(&self.config) && !(toggle == Toggle::RestartOnCodeChange && self.is_headless())
    }

    /// Turns an on/off setting on or off (saved).
    pub fn set_toggle(&mut self, toggle: Toggle, on: bool) {
        self.set_setting(toggle.key(), json!(on));
    }

    // ---------------------------------------------------------------- for tests and the control channel

    /// What runs, as JSON.
    pub fn state_json(&self) -> Value {
        json!({
            "project": self.project.id,
            "root": self.root.display().to_string(),
            "branch": self.branch,
            "building": self.building.as_ref().map(|job| job.key.clone()),
            "apps": self.apps.iter().zip(&self.states).map(|(app, state)| json!({
                "key": app.key,
                "name": app.name,
                "status": state.status.name(),
                "up": state.is_up(),
                "port": self.port(&app.key),
                "pid": state.child.as_ref().map(|child| child.pid),
                "lines": state.output.total(),
                "errors": state.errors,
            })).collect::<Vec<_>>(),
            "watchedTests": self.test_watch.suites,
            "log": self.log.iter().rev().take(20).rev().map(|entry| entry.text.clone()).collect::<Vec<_>>(),
        })
    }
}
