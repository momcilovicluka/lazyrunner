//! Running a project's apps: their processes (whole trees, nothing survives a quit or a crash), builds, npm ci,
//! readiness, response probes, ports, the branch and code watchers, and the database switch. The [`Controller`]
//! owns all of it; everything that happens elsewhere (output, exits, probe results, port snapshots, file changes)
//! comes back to it as an [`Event`].

pub mod access_lines;
pub mod app;
pub mod audit;
mod audit_fix;
pub mod audit_formats;
mod audit_listed;
pub mod audit_tools;
pub mod bookmarks;
pub mod branch_changes;
pub mod branches;
pub mod browser;
pub mod build;
pub mod build_map;
pub mod build_map_reader;
pub mod build_map_tools;
pub mod burst;
pub mod burst_figures;
pub mod burst_store;
pub mod burst_summary;
pub mod calls;
pub mod cancel;
pub mod catalog;
pub mod cause;
pub mod checks;
mod checks_audit;
pub mod child;
pub mod client_lines;
pub mod code;
mod code_ts;
pub mod command;
pub mod command_suite;
pub mod compare;
pub mod compare_all;
pub mod compare_path;
pub mod compare_pick;
pub mod compare_rules;
pub mod compare_suites;
pub mod compose;
pub mod controller;
pub mod coverage;
pub mod coverage_needs;
pub mod credentials;
pub mod cron;
mod cvss;
pub mod database_files;
pub mod db_links;
pub mod db_sync;
pub mod dependencies;
pub mod diagnostics;
pub mod diff;
pub mod divergence;
pub mod drift;
pub mod engine;
pub mod entries;
pub mod event_filter;
pub mod event_requests;
pub mod faults;
pub mod gate;
pub mod headless;
pub mod health;
pub mod heatmap;
pub mod held_program;
pub mod hidden_lines;
pub mod history;
pub mod hooks;
pub mod impact;
pub mod ingest;
pub mod installed_seq;
pub mod instances;
pub mod jobs;
pub mod jobs_dashboard;
mod jvm_builds;
pub mod lint;
pub mod lint_baseline;
pub mod lint_dotnet;
pub mod lint_scope;
pub mod lint_target;
pub mod live_level;
mod local_address;
pub mod log_events;
pub mod log_reach;
pub mod migration_tools;
pub mod migrations;
pub mod moments;
pub mod net;
pub mod nettrace;
pub mod openapi;
pub mod otlp;
pub mod otlp_logs;
pub mod outside;
mod picked;
mod picked_java;
pub mod port_map;
pub mod ports;
pub mod profile;
pub mod pull;
pub mod pulls;
pub mod query;
pub mod requests;
mod result_places;
pub mod runtime;
#[cfg(test)]
mod runtime_e2e;
pub mod save_points;
pub mod secrets;
pub mod seq;
pub mod seq_web;
pub mod session;
pub mod slots;
pub mod sql;
pub mod sql_lines;
pub mod sqlpackage;
pub mod suite_there;
pub mod suites;
pub mod test_history;
pub mod test_results;
pub mod tools;
pub mod tunnel;
mod version_order;
pub mod watcher;
pub mod waterfall;
pub mod worktree_db;
pub mod worktree_steps;
#[cfg(test)]
mod worktree_steps_tests;
pub mod worktrees;

use std::path::PathBuf;

pub use command::{Command, Origin};
pub use controller::Controller;

/// What a child process is, for the controller.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Tag {
    /// An app's server; `generation` tells this run from the previous ones.
    App {
        key: String,
        generation: u64,
    },
    /// A build or an npm ci; `job` tells this run from a cancelled one whose exit arrives late.
    Build {
        key: String,
        job: u64,
    },
    NpmCi {
        key: String,
        job: u64,
    },
    /// A task's run (`"tasks"`).
    Task {
        key: String,
        job: u64,
    },
    /// A test suite's run.
    Suite {
        key: String,
        job: u64,
    },
    /// The build of the test projects.
    TestBuild {
        job: u64,
    },
    /// dotnet ef, for the migrations view.
    Migration {
        job: u64,
    },
    /// A tunnel sharing an app (#102).
    Tunnel {
        key: String,
        job: u64,
    },
    /// A lint target's run (#125).
    Lint {
        key: String,
        job: u64,
    },
}

#[derive(Debug)]
pub enum Event {
    Output {
        tag: Tag,
        line: String,
    },
    Exited {
        tag: Tag,
        code: Option<i32>,
    },
    /// The listening TCP ports and who holds them.
    Listening(net::Listening),
    Probe {
        key: String,
        generation: u64,
        result: net::ProbeResult,
    },
    /// CPU (% of the machine) and memory (MB) per app, summed over its process tree.
    Metrics(Vec<(String, f32, f32)>),
    FileChanged(PathBuf),
    /// A file saved in a watched npm or Nx test suite's folder (test watch).
    TestFileChanged(PathBuf),
    /// A command app's code (its `watch`) was saved.
    CommandFileChanged {
        key: String,
        path: PathBuf,
    },
    /// The test suites found (T), with their last results.
    Suites(Vec<suites::Suite>),
    /// What changes affect, each suite's, looked at in the background (#78).
    Impact(std::collections::HashMap<String, impact::Impact>),
    /// The code map, read in the background (#89).
    Code {
        map: Box<code::CodeMap>,
        cache: Option<Box<code::FileCache>>,
        /// Nx has been asked for its implicit dependencies too.
        done: bool,
    },
    /// A suite's failures' likely causes, worked out in the background for its history then (#34).
    Causes {
        key: String,
        stamp: String,
        found: std::collections::HashMap<String, controller::LikelyCause>,
    },
    /// An app's packages scanned for the audit view (#79), or why they couldn't be.
    Audit {
        key: String,
        result: Result<audit::Found, audit::Failure>,
    },
    /// A fix from the audit view installed, or why it couldn't be.
    AuditInstalled {
        key: String,
        result: Result<(), String>,
    },
    /// A compose app's services, polled for its run `generation`, or why they couldn't be.
    ComposeServices {
        key: String,
        generation: u64,
        services: Result<Vec<compose::Service>, String>,
    },
    /// What runs the compose apps' containers, or that there's nothing that can.
    ContainerEngine(Result<engine::Engine, String>),
    /// What a compose app's compose file says of its services, or why it couldn't be read.
    ComposeConfig {
        key: String,
        config: Result<compose::Config, String>,
    },
    /// The installed Seq's start ended (`start` counts them).
    SeqBegun {
        start: u64,
        begun: controller::installed_seq::Begun,
    },
    /// Whether the installed Seq's service stopped, asked as it no longer answered.
    SeqService {
        generation: u64,
        gone: bool,
    },
    /// Whether the Seq on this port, of this run of its app, says it's in service.
    SeqAnswered {
        of: (u16, u64),
        ready: bool,
    },
    /// A hook that didn't go well: its event, its command, and what went wrong.
    HookFailed {
        event: String,
        run: String,
        problem: String,
    },
    /// A CPU capture (#83) is done, or why there's none.
    Profiled {
        key: String,
        result: Result<Box<profile::Profile>, String>,
    },
    /// Spans an app sent its OpenTelemetry exporter's way (#97).
    Spans(Vec<otlp::Span>),
    /// Structured log events an app sent lazyrunner's Seq receiver (`"logs": "lazyrunner"`).
    LogEvents(Vec<log_events::LogEvent>),
    /// Those an app exported with OpenTelemetry.
    OtlpLogs(Vec<log_events::LogEvent>),
    /// dotnet-trace's install (the startup checklist's fix) is done.
    TraceInstalled {
        result: Result<(), String>,
    },
    /// What coverage needs is added (the startup checklist's fix, #33): what didn't add, if something didn't.
    CoverageInstalled {
        result: Result<(), String>,
    },
    /// A database job's news (#110): its share done, a save point made, a rewind done, the tables counted.
    Sql {
        job: u64,
        news: save_points::News,
    },
    /// A copy's, backup's, export's, import's or drop's news, and the sizes and files around them (#110).
    DatabaseFiles {
        job: u64,
        news: database_files::News,
    },
    /// A pull's news (#110): a step started, a line it printed, its progress, how it ended.
    Pull {
        job: u64,
        news: pull::News,
    },
    /// A source's databases listed, or a new source tried (#114).
    Sources(controller::sources::News),
    /// The worktrees' read (#36) going on: what read `generation` found so far.
    Worktrees {
        generation: u64,
        news: worktrees::News,
    },
    /// A new worktree's news (#36): a step started, ended or failed, then that it's over.
    NewWorktree {
        job: u64,
        news: worktree_steps::News,
    },
    /// `git worktree remove` of the worktree in `path` ended (`force`: with `--force`); git's reason when it refused.
    WorktreeRemoved {
        path: PathBuf,
        force: bool,
        result: Result<(), String>,
    },
    /// The branches' read (#36) `generation` ended: what it found.
    Branches {
        generation: u64,
        listing: Option<branches::Listing>,
    },
    /// The pull requests' read `generation` ended: what `gh` gave.
    Pulls {
        generation: u64,
        pulls: pulls::Pulls,
    },
    /// `git switch` here ended: the branch it went to, or why not.
    BranchSwitched {
        switch: branches::Switch,
        result: Result<(), String>,
    },
    /// The apps that run background jobs (#120), as their projects and code say.
    JobsFound {
        hosted: Vec<jobs::Hosted>,
    },
    /// The jobs' read `generation` ended: what it found and where, none when no database has Hangfire's tables.
    Jobs {
        generation: u64,
        read: Result<Option<jobs::Found>, String>,
    },
    /// A failed job's exception was read.
    JobFailure {
        id: String,
        failure: Result<jobs::Failure, String>,
    },
    /// A dashboard answered a trigger or a requeue.
    JobsSent {
        command: jobs_dashboard::Command,
        result: Result<(), String>,
    },
    /// A .NET app's runtime session (#119), for its process tree under `root`: how it reaches the runtime, or a
    /// second's counters.
    Runtime {
        key: String,
        root: u32,
        news: runtime::News,
    },
}

/// "4s", "1m05s", as the panel says durations.
pub fn format_duration(seconds: f64) -> String {
    let seconds = seconds.max(0.0);
    if seconds < 60.0 {
        format!("{}s", seconds as u64)
    } else {
        format!("{}m{:02}s", (seconds / 60.0).floor() as u64, seconds as u64 % 60)
    }
}

/// An age, or a span that can run long: as [`format_duration`] under an hour, then in its two largest units -
/// `3h 20m`, `2d 4h`, `5w 1d`, `1y 6w` - the smaller left out when it's zero.
pub fn format_age(seconds: f64) -> String {
    const HOUR: u64 = 60 * 60;
    const DAY: u64 = 24 * HOUR;
    const WEEK: u64 = 7 * DAY;
    const YEAR: u64 = 365 * DAY;
    let whole = seconds.max(0.0) as u64;
    let (big, big_unit, small, small_unit) = match whole {
        0..HOUR => return format_duration(seconds),
        HOUR..DAY => (whole / HOUR, "h", whole % HOUR / 60, "m"),
        DAY..WEEK => (whole / DAY, "d", whole % DAY / HOUR, "h"),
        WEEK..YEAR => (whole / WEEK, "w", whole % WEEK / DAY, "d"),
        _ => (whole / YEAR, "y", whole % YEAR / WEEK, "w"),
    };
    if small == 0 { format!("{big}{big_unit}") } else { format!("{big}{big_unit} {small}{small_unit}") }
}

#[cfg(test)]
mod tests {
    #[test]
    fn durations_read_like_the_panel_says_them() {
        assert_eq!(super::format_duration(4.7), "4s");
        assert_eq!(super::format_duration(65.2), "1m05s");
    }

    #[test]
    fn ages_step_up_from_minutes_to_hours_days_weeks_and_years() {
        let age = super::format_age;
        assert_eq!(age(65.2), "1m05s", "under an hour, as a duration");
        assert_eq!(age(129.0 * 60.0 + 11.0), "2h 9m");
        assert_eq!(age(3.0 * 3600.0), "3h", "nothing smaller: left out");
        assert_eq!(age(10068.0 * 60.0 + 15.0), "6d 23h");
        assert_eq!(age(15.0 * 86400.0), "2w 1d");
        assert_eq!(age(400.0 * 86400.0), "1y 5w");
        assert_eq!(age(-3.0), "0s");
    }
}
