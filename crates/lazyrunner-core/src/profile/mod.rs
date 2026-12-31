//! Project profiles: what a project is (the file that marks its repo, the folder whose changes need a rebuild, its
//! apps) as data, apart from lazyrunner's code. `projects/README.md` describes the format; `profile.schema.json`
//! checks it in editors.
//!
//! Where profiles come from, checked in this order in each folder from the current one up:
//! - repo: `.lazyrunner.json` at the repo root, a whole profile or `"extends": "<id>"` with changes to a known one.
//!   Versioned with the code, so used only once you trust it ([`trust`]).
//! - user: your own folder of profiles (`paths`), for projects whose repo has none.
//! - bundled: `projects/` next to lazyrunner.

pub mod change;
pub mod check;
mod check_audit;
#[cfg(test)]
mod language_tests;
pub mod load;
pub mod migrated;
pub mod outgoing;
pub mod pasted;
pub mod preset;
pub mod services;

/// An app's key for the apps that are up before it starts.
pub const WAIT_FOR: &str = "waitFor";
pub mod sources;
pub mod tested;
#[cfg(test)]
mod tests;
pub mod trust;

use std::path::{MAIN_SEPARATOR, PathBuf};

use anyhow::{Result, bail};
use serde_json::Value;

use crate::run::audit_formats::Format;

pub use load::{Found, Known, find_project_profile, import, known_profiles, merge, read_profile_data, resolve};

pub const SCHEMA_VERSION: i64 = 1;
pub const REPO_PROFILE_FILE: &str = ".lazyrunner.json";
/// The id of a folder with no profile and no name lazyrunner can make one of.
const UNPROFILED_ID: &str = "project";
/// An app's `"type"`; a language is one too (`"python"`), short for a command app with its preset
/// ([`preset::languages`]).
pub const TYPE_DOTNET: &str = "dotnet";
pub const TYPE_NPM: &str = "npm";
pub const TYPE_COMMAND: &str = "command";
/// An app's `"restart"`: started again after a crash, or not (#99).
pub const RESTART_ON_CRASH: &str = "onCrash";
pub const RESTARTS: [&str; 2] = ["never", RESTART_ON_CRASH];
pub const TYPE_COMPOSE: &str = "compose";
/// In a command app's commands and env, its port; its folder; the host its worktree's browser pages are on
/// (`localhost`, `wt1.localhost` in a worktree's slot - #36).
pub const PORT_PLACEHOLDER: &str = "{port}";
pub const CWD_PLACEHOLDER: &str = "{cwd}";
pub const HOST_PLACEHOLDER: &str = "{host}";
/// A `path` folder from the home folder (`~/.cargo/bin`) instead of the app's.
pub const HOME_PREFIX: &str = "~/";

/// Every `"type"` an app can have.
pub fn types() -> Vec<&'static str> {
    let languages = preset::languages().iter().map(String::as_str);
    [TYPE_DOTNET, TYPE_NPM].into_iter().chain(languages).chain([TYPE_COMMAND, TYPE_COMPOSE]).collect()
}

/// Where a profile came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Repo,
    User,
    Bundled,
    /// Named directly: `LAZYRUNNER_PROFILE`, a file given to `profile check`, tests.
    Given,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::Repo => "repo",
            Self::User => "user",
            Self::Bundled => "bundled",
            Self::Given => "given",
        }
    }
}

/// Where to look for profiles besides a repo's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileDirs {
    pub user: PathBuf,
    pub bundled: PathBuf,
    /// When set, the only profile (and repos' own files are ignored).
    pub only: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variant {
    pub label: String,
    /// The package.json script that selects it; `None` applies always.
    pub when: Option<String>,
    pub script: String,
    /// A dev server's port; `None` for a watch build.
    pub port: Option<u16>,
    pub served_by: Option<String>,
    pub ready_file: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppKind {
    /// `args`: what `dotnet run` passes the app besides its own (`"args"`): configuration, say.
    Dotnet {
        project: String,
        launch_profile: String,
        swagger: Option<String>,
        args: Vec<String>,
    },
    Npm {
        dir: String,
        variants: Vec<Variant>,
    },
    /// Any long-running command (`"type": "command"`, #56).
    Command(Box<Command>),
}

/// How a command app counts as up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ready {
    /// Once it has started: it has no `ready` and no port.
    Started,
    /// Once this port listens.
    Port(u16),
    /// Once a line of its output matches this pattern.
    Line(String),
    /// Once a line of its output matches this pattern, or its port listens (`"orPort": true`).
    LineOrPort(String),
    /// Once its port answers this path with a 2xx.
    Http(String),
    /// Once its compose services are running, and healthy when they have a healthcheck.
    Services,
    /// Once the installed Seq answers: only [`services::INSTALLED`]'s app has it.
    Installed,
}

/// What runs Docker Compose, and its commands.
pub const DOCKER: &str = "docker";
pub const COMPOSE_UP: &str = "up";
pub const COMPOSE_STOP: &str = "stop";
pub const COMPOSE_PS: &str = "ps";
pub const COMPOSE_CONFIG: &str = "config";
/// The files Docker Compose reads when it's given none.
pub const COMPOSE_FILES: [&str; 4] = ["compose.yaml", "compose.yml", "docker-compose.yaml", "docker-compose.yml"];

/// A compose app (`"type": "compose"`, #56): its compose file (Docker's own when `None`) and the services it runs
/// (all when empty).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Compose {
    pub file: Option<String>,
    pub services: Vec<String>,
    /// The built-in services it is made of ([`services`]): lazyrunner writes its file.
    pub built_in: Vec<services::Service>,
}

impl Compose {
    /// `docker` arguments for compose's `verb`, with `options`, for its services.
    pub fn args(&self, verb: &str, options: &[&str]) -> Vec<String> {
        let mut args = vec!["compose".to_string(), "--ansi".into(), "never".into()];
        if let Some(file) = &self.file {
            args.extend(["-f".to_string(), file.clone()]);
        }
        args.push(verb.to_string());
        args.extend(options.iter().map(|option| option.to_string()));
        args.extend(self.services.iter().cloned());
        args
    }
}

/// The halves of an app's `"audit"`, and what its fix commands have in place of a package's name, the version that
/// fixes it and the one it has.
pub const AUDIT_VULNERABLE: &str = "vulnerable";
pub const AUDIT_OUTDATED: &str = "outdated";
pub const AUDIT_PACKAGE: &str = "{package}";
pub const AUDIT_VERSION: &str = "{version}";
pub const AUDIT_CURRENT: &str = "{current}";
/// Where a command says the file with the packages its `outdated` tool listed.
pub const AUDIT_PACKAGES: &str = "{packages}";

/// How a command app's packages are audited (`"audit"`, #93): what lists the vulnerable ones and the outdated ones, and
/// the commands that install a fix, one after another - or, where no command can, what to change by hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Audit {
    pub vulnerable: Option<AuditTool>,
    pub outdated: Option<AuditTool>,
    pub fix: Vec<Vec<String>>,
    pub change: Option<String>,
}

impl Audit {
    /// Whether the vulnerable packages are looked for among those `outdated` lists.
    pub fn looks_up_listed(&self) -> bool {
        self.vulnerable.as_ref().is_some_and(|tool| tool.run.iter().any(|word| word.contains(AUDIT_PACKAGES)))
    }
}

/// One of an audit's tools: its command, what it prints, the program that has to be there when that isn't the
/// command's own (`cargo-audit` for `cargo audit`), and how to get it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditTool {
    pub run: Vec<String>,
    pub format: Format,
    pub program: Option<String>,
    pub get: Option<String>,
}

/// A command app (#56): what it runs and where, its port, what builds and installs it, when it's up, what counts as
/// its code, and what its errors, warnings and stack frames look like. Its commands are lists of arguments (a
/// profile's text is split into them); `{port}` in them and in its env is its port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub run: Vec<String>,
    /// From the repo root; empty for the root.
    pub cwd: String,
    pub port: Option<u16>,
    /// Empty: nothing to build, nothing to install.
    pub build: Vec<String>,
    pub install: Vec<String>,
    /// Runs before an install while none of its `path` folders is there (`python -m venv .venv`).
    pub setup: Vec<String>,
    /// The files its install installs from, from its `cwd`: when they change, its install is due.
    pub install_from: Vec<String>,
    pub ready: Ready,
    /// Globs of its code, from its `cwd`.
    pub watch: Vec<String>,
    /// Patterns of an error line, and of a warning line.
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    /// A pattern of a stack frame, with `file` and `line` (and `col`) groups.
    pub frames: Option<String>,
    /// Patterns of an access line, with `method`, `path` and `status` groups and perhaps a time's (#91).
    pub requests: Vec<String>,
    /// How its HTTP clients log a call it makes, and what turns that on (#94).
    pub calls: outgoing::Log,
    /// What says it uses a database, and how its commands are logged (#94).
    pub database: outgoing::Database,
    /// What lists its vulnerable and outdated packages (#93); without one the audit view leaves it out.
    pub audit: Option<Audit>,
    /// The preset it was filled in from (#61).
    pub preset: Option<String>,
    /// Folders from its `cwd` put first on PATH when they exist, and where its programs are looked for first.
    pub path: Vec<String>,
    /// Programs the startup checklist shows with their versions.
    pub tools: Vec<String>,
    /// A compose app's file and services: its run is `docker compose up`.
    pub compose: Option<Compose>,
    /// How its tests run (`"tests"`, #91).
    pub tests: Option<tested::Tests>,
    /// What its database migrations are made with (#95); without one the migrations view leaves it out.
    pub migrations: Option<migrated::Migrated>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub key: String,
    pub name: String,
    pub icon: Option<String>,
    /// Its icon when Nerd Font icons are on (`"nerdIcon"`); without it one for its kind or framework.
    pub nerd_icon: Option<String>,
    pub kind: AppKind,
    /// Test suites that belong to it whatever lazyrunner works out (`"tests"`): .NET test projects by path or
    /// name, Nx projects by name.
    pub tests: Vec<String>,
    /// A .NET app's EF Core migrations (`"migrations"`), for the migrations view (M).
    pub migrations: Option<Migrations>,
    /// Variables the app gets on top of lazyrunner's own (`"env"`).
    pub env: Vec<(String, String)>,
    /// The apps it calls (`"dependsOn"`), by key: the stack map draws them before a call is seen.
    pub depends_on: Vec<String>,
    /// The apps that are up before it starts (`"waitFor"`), by key.
    pub wait_for: Vec<String>,
    /// What the Health tab holds it to and what its probe asks for (`"health"`), the defaults when it says nothing.
    pub health: Health,
    /// It starts again by itself after a crash (`"restart": "onCrash"`, #99).
    pub restart_on_crash: bool,
    /// The file its log goes to (`"logFile"`, from the repo root), tailed in its column when it runs outside
    /// lazyrunner and was adopted (#52).
    pub log_file: Option<String>,
    /// The team runs it (`"enabled"`, true without it); a machine's `apps.<key>.enabled` wins over it (#115).
    pub enabled: bool,
}

/// An app's targets (#35) - p95 latency, the 5xx rate (in basis points: 200 is 2%), memory and CPU; a .NET app's
/// runtime too (#119): the thread pool queue it may starve above, % time in GC, how much its heap may grow without
/// dropping back, exceptions a second - and its own health endpoint for the probe, with the status it should answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Health {
    pub path: Option<String>,
    pub expected_status: Option<u16>,
    pub p95_ms: u32,
    pub error_bp: u32,
    pub memory_mb: u32,
    pub cpu_percent: u32,
    pub thread_pool_queue: u32,
    pub gc_percent: u32,
    pub heap_growth_percent: u32,
    pub exceptions_per_second: u32,
}

impl Default for Health {
    fn default() -> Self {
        Self {
            path: None,
            expected_status: None,
            p95_ms: 1000,
            error_bp: 500,
            memory_mb: 2048,
            cpu_percent: 90,
            thread_pool_queue: 0,
            gc_percent: 20,
            heap_growth_percent: 20,
            exceptions_per_second: 10,
        }
    }
}

impl Health {
    /// The 5xx rate it's held to, as a share: 0.05 is 5%.
    pub fn error_rate(&self) -> f64 {
        f64::from(self.error_bp) / 10_000.0
    }
}

/// Where a .NET app's EF Core migrations are: the project with them (the app's own when `None`) and its DbContexts
/// (found with `dotnet ef dbcontext list` when there are none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Migrations {
    pub project: Option<String>,
    pub contexts: Vec<String>,
}

/// A rule for the code map (`"layers"`): the projects whose name `parts` matches (`*` for anything) must not
/// reference those `must_not_reference` names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub parts: String,
    pub must_not_reference: Vec<String>,
}

/// A one-off command run from the palette (`"tasks"`, #56): seed the database, regenerate a client. `run` as a command
/// app's (text split into arguments, or a list of them), in `cwd` from the repo root, with `env` on top of
/// lazyrunner's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub key: String,
    pub name: String,
    pub run: Vec<String>,
    pub cwd: String,
    pub env: Vec<(String, String)>,
}

/// What the profile says lints (`"lint"`, #125): an app's own - nothing (`off`), or its command and variables - or a
/// folder that isn't an app's, from the repo root. Without a command, ESLint itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LintEntry {
    pub key: String,
    pub dir: String,
    pub off: bool,
    pub run: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// The profile's lint settings: the apps' by key, and the folders that aren't apps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LintSettings {
    pub apps: std::collections::BTreeMap<String, LintEntry>,
    pub folders: Vec<LintEntry>,
}

/// `worktreeEnv`: by an app's key (or `*`), its variables and their values.
pub type WorktreeEnv = std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>;

/// A loaded profile: checked and turned into what lazyrunner runs. Paths use this OS's separators.
#[derive(Clone, Debug)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub repo_marker: String,
    pub source_dir: String,
    /// In column order.
    pub apps: Vec<App>,
    /// The code map's rules (`"layers"`).
    pub layers: Vec<Layer>,
    /// One-off commands (`"tasks"`).
    pub tasks: Vec<Task>,
    /// What lints, where lazyrunner shouldn't work it out (`"lint"`).
    pub lint: LintSettings,
    /// Where a copy of the database is pulled from, and what runs on it after (#110).
    pub pulling: sources::Pulling,
    /// The ignored files a new worktree gets a copy of (`"worktreeFiles"`, #36): globs; lazyrunner's when not set.
    pub worktree_files: Option<Vec<String>>,
    /// What a comparison of two worktrees' answers leaves out (`"compareIgnore"`, #118).
    pub compare_ignore: Vec<crate::run::compare_path::Pattern>,
    /// What only the linked worktrees' apps get (`"worktreeEnv"`, #36): by an app's key or `*` for every app, each
    /// variable's value with `{slot}` and `{worktree}` in it.
    pub worktree_env: WorktreeEnv,
    /// lazyrunner receives the apps' structured logs (`"logs": "lazyrunner"`): off without it.
    pub receive_logs: bool,
    pub root: Option<PathBuf>,
    pub source: Source,
    /// What trust is given to: the file as written.
    pub file_hash: String,
    /// What lazyrunner runs (after extends): a branch that changes it is noticed.
    pub hash: String,
}

impl Project {
    /// A folder with no profile yet (#115): lazyrunner opens on it with no apps and offers `profile init` in the
    /// settings editor; its profile is the repo's `.lazyrunner.json`, not written yet.
    pub fn unprofiled(root: &std::path::Path) -> Self {
        let name = root.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let slug: String =
            name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let slug = slug.trim_matches('-').to_string();
        Self {
            id: if slug.is_empty() { UNPROFILED_ID.to_string() } else { slug },
            name,
            path: root.join(REPO_PROFILE_FILE),
            repo_marker: REPO_PROFILE_FILE.to_string(),
            source_dir: REPO_PROFILE_FILE.to_string(),
            apps: Vec::new(),
            layers: Vec::new(),
            tasks: Vec::new(),
            lint: LintSettings::default(),
            pulling: sources::Pulling::default(),
            worktree_files: None,
            compare_ignore: Vec::new(),
            worktree_env: WorktreeEnv::new(),
            receive_logs: false,
            root: Some(root.to_path_buf()),
            source: Source::Repo,
            file_hash: String::new(),
            hash: String::new(),
        }
    }

    pub fn app(&self, key: &str) -> Option<&App> {
        self.apps.iter().find(|app| app.key == key)
    }

    /// The apps not turned off on this machine (`"apps": { "<key>": { "enabled": false } }`, `"frontend": false`).
    pub fn active_apps(&self, config: &Value, config_path: &std::path::Path) -> Result<Vec<App>> {
        let active: Vec<App> = self
            .apps
            .iter()
            .filter(|app| crate::apptypes::is_enabled(config, app))
            .map(|app| crate::apptypes::with_own_settings(config, app))
            .collect();
        if active.is_empty() && !self.apps.is_empty() {
            bail!(
                "lazyrunner: every app of {} is turned off in {} (apps.<key>.enabled, frontend)",
                self.name,
                config_path.display()
            );
        }
        Ok(active)
    }
}

/// A profile path with this OS's separators and no trailing one ("web/shop/" -> "web\shop" on Windows).
pub fn native(path: &str) -> String {
    let converted: String = path.chars().map(|c| if c == '/' || c == '\\' { MAIN_SEPARATOR } else { c }).collect();
    converted.trim_end_matches(MAIN_SEPARATOR).to_string()
}

/// `a` + separator + `b`, for paths shown in messages.
pub fn join(a: &str, b: &str) -> String {
    if a.is_empty() { b.to_string() } else { format!("{a}{MAIN_SEPARATOR}{b}") }
}
