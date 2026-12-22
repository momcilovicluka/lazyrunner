//! Lint (#125): the npm apps' ESLint - an Nx workspace's projects with a `lint` target one by one, through their
//! executor, or ESLint itself in an app's folder - run with ESLint's JSON formatter, so what it finds comes back as
//! findings (file, line, rule, whether `--fix` clears it) rather than text. A run that can't lint at all - an executor
//! or a plugin that isn't installed, no flat config for ESLint 9, no node_modules - is a setup error, named once with a
//! hint, not a wall of output. The last result of each project is kept in the state folder (`lint.json`).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Result, anyhow, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::json::text as string;
use crate::profile::{App, AppKind};
use crate::run::child::Spec;
use crate::run::lint_baseline::How;
use crate::run::tools;

const FILE: &str = "lint.json";
/// Where a run writes ESLint's JSON, from the workspace's folder - Nx's executor joins it to the workspace root, so it
/// can't be absolute - in node_modules, which git and the watchers leave alone.
const OUTPUT_DIR: &str = "node_modules/.cache/lazyrunner/lint";
const TARGET: &str = "lint";
const FLAT_CONFIGS: [&str; 6] = [
    "eslint.config.js",
    "eslint.config.mjs",
    "eslint.config.cjs",
    "eslint.config.ts",
    "eslint.config.mts",
    "eslint.config.cts",
];
const LEGACY_CONFIGS: [&str; 6] =
    [".eslintrc.json", ".eslintrc.js", ".eslintrc.cjs", ".eslintrc.yaml", ".eslintrc.yml", ".eslintrc"];
/// From this major version on, ESLint reads only flat config unless [`LEGACY_ENV`] says otherwise.
const FLAT_ONLY_FROM: u64 = 9;
/// The version ESLint's bulk suppressions came in.
const SUPPRESSES_FROM: (u64, u64) = (9, 24);
pub const LEGACY_ENV: &str = "ESLINT_USE_FLAT_CONFIG";
/// The lint executors whose package went away, and the one to use now.
const MOVED: [(&str, &str); 2] = [("@nx/linter", "@nx/eslint:lint"), ("@nrwl/linter", "@nx/eslint:lint")];
/// Nx's own executors' package: nx itself.
const NX_OWN: &str = "nx";
/// How a finding without a rule (a file that doesn't parse) is counted.
pub const NO_RULE: &str = "(parse error)";
/// The output lines kept of a run that crashed.
pub const KEPT_OUTPUT: usize = 30;

/// What lints a target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Linter {
    /// An Nx project's lint target, through its executor; `dir` is the project's folder.
    Nx { workspace: PathBuf, project: String, dir: PathBuf, executor: String },
    /// ESLint itself in an npm app's folder.
    Eslint { dir: PathBuf },
}

/// Something that lints: an Nx project (`nx:<workspace>:<project>`, as its test suite is keyed) or an npm app
/// (`eslint:<folder>`), and the app it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub key: String,
    pub name: String,
    pub app: String,
    pub linter: Linter,
}

impl Target {
    /// The folder it runs in.
    pub fn workspace(&self) -> &Path {
        match &self.linter {
            Linter::Nx { workspace, .. } => workspace,
            Linter::Eslint { dir } => dir,
        }
    }

    /// Its own folder: an Nx project's, or the app's.
    pub fn dir(&self) -> &Path {
        match &self.linter {
            Linter::Nx { dir, .. } | Linter::Eslint { dir } => dir,
        }
    }

    /// Where its run writes ESLint's JSON, from [`Self::workspace`].
    pub fn output(&self) -> String {
        let safe: String =
            self.name.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect();
        format!("{OUTPUT_DIR}/{safe}.json")
    }

    /// Whether its run writes ESLint's JSON: ESLint itself, or an ESLint executor (not a command an Nx target runs).
    pub fn structured(&self) -> bool {
        match &self.linter {
            Linter::Nx { executor, .. } => {
                let (package, name) = executor.split_once(':').unwrap_or((executor, ""));
                package != NX_OWN && (package.contains("eslint") || package.contains("linter")) && name.contains("lint")
            }
            Linter::Eslint { .. } => true,
        }
    }
}

/// The npm apps' lint targets: an Nx workspace's projects with a `lint` target, else the app itself when it uses
/// ESLint. By app, then name.
pub fn discover(root: &Path, apps: &[App]) -> Vec<Target> {
    let mut targets: Vec<Target> = Vec::new();
    for app in apps {
        let AppKind::Npm { dir, .. } = &app.kind else { continue };
        let folder = root.join(dir);
        let found = if folder.join("nx.json").is_file() {
            nx_targets(&folder, &app.key)
        } else if uses_eslint(&folder) {
            let linter = Linter::Eslint { dir: folder.clone() };
            vec![Target {
                key: format!("eslint:{}", folder.display()),
                name: app.name.clone(),
                app: app.key.clone(),
                linter,
            }]
        } else {
            Vec::new()
        };
        for target in found {
            if !targets.iter().any(|known| known.key == target.key) {
                targets.push(target);
            }
        }
    }
    targets
}

/// An Nx workspace's projects with a `lint` target, and the executor each runs (a target with a command runs
/// `nx:run-commands`).
fn nx_targets(workspace: &Path, app: &str) -> Vec<Target> {
    let mut found = Vec::new();
    super::suites::walk(workspace, |path| {
        if path.file_name().is_some_and(|name| name == "project.json") {
            found.extend(path.parent().map(Path::to_path_buf));
        }
    });
    let mut targets: Vec<Target> = found
        .into_iter()
        .filter_map(|dir| {
            let project = crate::json::read(&dir.join("project.json"))?;
            let name = project["name"].as_str()?.to_string();
            let lint = project["targets"].get(TARGET)?;
            let executor = match lint["executor"].as_str() {
                Some(executor) => executor.to_string(),
                None if lint["command"].is_string() || lint["options"]["command"].is_string() => {
                    format!("{NX_OWN}:run-commands")
                }
                None => return None,
            };
            let key = format!("nx:{}:{name}", workspace.display());
            let linter = Linter::Nx { workspace: workspace.to_path_buf(), project: name.clone(), dir, executor };
            Some(Target { key, name, app: app.to_string(), linter })
        })
        .collect();
    targets.sort_by(|a, b| a.name.cmp(&b.name));
    targets
}

/// An npm app that lints with ESLint: it depends on it, or has its config.
fn uses_eslint(folder: &Path) -> bool {
    let depends = crate::json::read(&folder.join("package.json")).is_some_and(|package| {
        ["dependencies", "devDependencies"].iter().any(|deps| package[deps].get("eslint").is_some())
    });
    depends || FLAT_CONFIGS.iter().chain(&LEGACY_CONFIGS).any(|config| folder.join(config).is_file())
}

/// The installed ESLint's version, major and minor.
fn eslint_version(workspace: &Path) -> Option<(u64, u64)> {
    let manifest = crate::json::read(&workspace.join("node_modules").join("eslint").join("package.json"))?;
    let mut parts = manifest["version"].as_str()?.split('.').map(str::parse);
    Some((parts.next()?.ok()?, parts.next()?.ok()?))
}

/// Whether the installed ESLint's command line reads its suppressions file; one that can't be told is taken to.
pub fn reads_suppressions(workspace: &Path) -> bool {
    eslint_version(workspace).is_none_or(|version| version >= SUPPRESSES_FROM)
}

/// ESLint's command line in a workspace, where its package.json's `bin` says.
fn eslint_script(workspace: &Path) -> Option<PathBuf> {
    let package = workspace.join("node_modules").join("eslint");
    let manifest = crate::json::read(&package.join("package.json"))?;
    let bin = manifest["bin"].as_str().or_else(|| manifest["bin"]["eslint"].as_str()).unwrap_or("bin/eslint.js");
    Some(package.join(bin)).filter(|script| script.is_file())
}

/// ESLint 9 or later in a folder with only legacy config (`.eslintrc.*`): ESLint run directly needs
/// [`LEGACY_ENV`]`=false` to read it (Nx's executor sees to that itself).
pub fn needs_legacy_mode(workspace: &Path) -> bool {
    let flat = FLAT_CONFIGS.iter().any(|config| workspace.join(config).is_file());
    let legacy = LEGACY_CONFIGS.iter().any(|config| workspace.join(config).is_file());
    legacy && !flat && eslint_version(workspace).is_some_and(|(major, _)| major >= FLAT_ONLY_FROM)
}

/// What runs a target: `nx run <project>:lint` with ESLint's JSON written to [`Target::output`] (`--skip-nx-cache` when
/// asked, and always with `--fix`, which a replayed run wouldn't do), or ESLint itself on the app's folder - on `files`
/// alone when there are some.
pub fn command(target: &Target, how: &How, files: &[PathBuf]) -> Result<Spec> {
    let node = tools::find_on_path("node").ok_or_else(|| anyhow!("node was not found on PATH - install Node.js"))?;
    match &target.linter {
        Linter::Nx { workspace, project, .. } => {
            let Some(nx) = tools::nx_script(workspace) else {
                bail!("{} has no Nx in node_modules", workspace.display())
            };
            let mut args: Vec<OsString> = vec![nx.into_os_string(), "run".into(), format!("{project}:{TARGET}").into()];
            if how.skip_cache || how.fix {
                args.push("--skip-nx-cache".into());
            }
            if how.fix {
                args.push("--fix".into());
            }
            if target.structured() {
                args.extend(["--format=json".into(), format!("--outputFile={}", target.output()).into()]);
            }
            let patterns = files.iter().map(|file| format!("--lintFilePatterns={}", from(workspace, file)).into());
            args.extend(patterns);
            // Without its daemon: it would live in this run's process tree and go when the run ends.
            let env = vec![("NX_DAEMON".into(), "false".into())];
            Ok(Spec { program: node, args, dir: workspace.clone(), env })
        }
        Linter::Eslint { dir } => {
            let Some(eslint) = eslint_script(dir) else { bail!("{} has no ESLint in node_modules", dir.display()) };
            let mut args: Vec<OsString> = vec![eslint.into_os_string()];
            match files {
                [] => args.push(".".into()),
                files => args.extend(files.iter().map(|file| from(dir, file).into())),
            }
            if how.fix {
                args.push("--fix".into());
            }
            args.extend(["--format", "json", "--output-file"].map(OsString::from));
            args.push(target.output().into());
            let env = if needs_legacy_mode(dir) { vec![(LEGACY_ENV.into(), "false".into())] } else { Vec::new() };
            Ok(Spec { program: node, args, dir: dir.clone(), env })
        }
    }
}

// ---------------------------------------------------------------- what a run found

/// How bad a finding is, as ESLint says it (1, 2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Warning,
    Error,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// One thing ESLint found: where (the file from the repo's folder, forward slashes), which rule, and whether its
/// `--fix` clears it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub file: String,
    pub line: u64,
    pub column: u64,
    pub rule: Option<String>,
    pub severity: Level,
    pub message: String,
    pub fixable: bool,
    /// An error `eslint-suppressions.json` lets be.
    #[serde(default)]
    pub suppressed: bool,
    /// When its file was read (Unix seconds); 0 when that isn't known.
    #[serde(default)]
    pub seen: i64,
}

impl Finding {
    pub fn rule_name(&self) -> &str {
        self.rule.as_deref().unwrap_or(NO_RULE)
    }
}

/// What kept a target from linting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupKind {
    /// Its lint target's executor isn't installed.
    ExecutorMissing,
    /// A plugin or shared config its ESLint config loads isn't installed.
    PluginMissing,
    /// ESLint 9 or later and no `eslint.config.*`.
    FlatConfigMissing,
    /// No node_modules, or no Nx or ESLint in them.
    PackagesMissing,
    /// A file that isn't in any tsconfig its `parserOptions.project` lists.
    ParserProject,
    /// It failed without saying why in a way lazyrunner knows.
    Crashed,
}

impl SetupKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::ExecutorMissing => "executor_missing",
            Self::PluginMissing => "plugin_missing",
            Self::FlatConfigMissing => "flat_config_missing",
            Self::PackagesMissing => "packages_missing",
            Self::ParserProject => "parser_project",
            Self::Crashed => "crashed",
        }
    }
}

/// A setup error: what it is, the output line it came from, what to do, and the file it's about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupError {
    pub kind: SetupKind,
    pub message: String,
    pub hint: String,
    #[serde(default)]
    pub line: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
}

impl SetupError {
    fn new(kind: SetupKind, message: String, hint: String) -> Self {
        Self { kind, message, hint, line: None, file: None }
    }
}

/// How a target's last run went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Passed,
    Failed,
    SetupError,
    Cancelled,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::SetupError => "setup_error",
            Self::Cancelled => "cancelled",
        }
    }
}

/// A target's last run: when (Unix seconds), how long, in which run, how it went, what it found in how many files,
/// what kept it from linting, notes (how it was run), and the end of its output when it crashed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LintResult {
    pub at: i64,
    pub seconds: f64,
    pub run: u64,
    pub status: Status,
    pub findings: Vec<Finding>,
    pub files: usize,
    #[serde(default)]
    pub setup_errors: Vec<SetupError>,
    /// The files `--fix` rewrote, from the repo's folder.
    #[serde(default)]
    pub fixed: Vec<String>,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub output: Vec<String>,
}

impl LintResult {
    /// The findings that count: all but the suppressed ones.
    pub fn reported(&self) -> impl Iterator<Item = &Finding> {
        self.findings.iter().filter(|finding| !finding.suppressed)
    }

    pub fn count(&self, level: Level) -> usize {
        self.reported().filter(|finding| finding.severity == level).count()
    }

    pub fn fixable(&self) -> usize {
        self.reported().filter(|finding| finding.fixable).count()
    }

    pub fn suppressed(&self) -> usize {
        self.findings.len() - self.reported().count()
    }

    /// The status its findings and setup errors make.
    pub fn judged(mut self) -> Self {
        self.status = match () {
            _ if self.count(Level::Error) > 0 => Status::Failed,
            _ if !self.setup_errors.is_empty() => Status::SetupError,
            _ => Status::Passed,
        };
        self
    }
}

/// The targets' last results, by key.
pub type Results = BTreeMap<String, LintResult>;

/// The results kept in `state_dir`.
pub fn load(state_dir: &Path) -> Results {
    let saved = crate::json::read(&state_dir.join(FILE));
    saved.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default()
}

pub fn save(state_dir: &Path, results: &Results) -> Result<()> {
    crate::config::write(&state_dir.join(FILE), &serde_json::to_value(results)?)
}

/// What ESLint's JSON says, paths from the repo's folder with forward slashes: the findings, how many files it linted,
/// those of them that parsed, those `--fix` rewrote, and the files outside every tsconfig the parser was told to use
/// (setup errors, not findings).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed {
    pub findings: Vec<Finding>,
    pub files: usize,
    pub linted: Vec<String>,
    pub fixed: Vec<String>,
    pub setup_errors: Vec<SetupError>,
}

/// Reads ESLint's JSON. The errors its suppressions file hid are findings too - [`super::lint_baseline`] says which
/// are suppressed - while those an `eslint-disable` comment hides aren't.
pub fn parse(text: &str, root: &Path) -> Result<Parsed> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(Parsed::default());
    }
    let files: Vec<Value> = serde_json::from_str(text)?;
    let (mut findings, mut setup, mut linted, mut fixed) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for file in &files {
        let path = relative(root, &string(&file["filePath"]));
        let reported = file["messages"].as_array().into_iter().flatten();
        let hidden = file["suppressedMessages"].as_array().into_iter().flatten().filter(|message| {
            message["suppressions"].as_array().is_some_and(|why| why.iter().any(|why| why["kind"] == "file"))
        });
        if !reported.clone().any(|message| message["fatal"] == true) {
            linted.push(path.clone());
        }
        if file["output"].is_string() {
            fixed.push(path.clone());
        }
        for message in reported.chain(hidden) {
            let text = string(&message["message"]);
            if message["fatal"] == true && text.contains("parserOptions.project") {
                setup.push(parser_project(&path, &text));
                continue;
            }
            findings.push(Finding {
                file: path.clone(),
                line: message["line"].as_u64().unwrap_or(0),
                column: message["column"].as_u64().unwrap_or(0),
                rule: message["ruleId"].as_str().map(String::from),
                severity: if message["severity"].as_u64() == Some(2) { Level::Error } else { Level::Warning },
                message: text,
                fixable: !message["fix"].is_null(),
                ..Finding::default()
            });
        }
    }
    Ok(Parsed { findings, files: files.len(), linted, fixed, setup_errors: setup })
}

/// A file the parser was told to type-check through tsconfigs that don't include it.
fn parser_project(file: &str, message: &str) -> SetupError {
    static TSCONFIG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"parserOptions\.project`?:?\s*(\S+\.json)").expect("a valid pattern"));
    let tsconfig = TSCONFIG.captures(message).map(|found| found[1].to_string());
    let said = tsconfig.as_deref().map_or_else(String::new, |tsconfig| format!(" ({tsconfig})"));
    let mut error = SetupError::new(
        SetupKind::ParserProject,
        format!("{file} isn't in any tsconfig its parserOptions.project lists{said}"),
        "add it to that tsconfig's include, or to the ESLint config's ignorePatterns".into(),
    );
    error.line = message.lines().next().map(String::from);
    error.file = Some(file.to_string());
    error
}

/// A file's path from `folder`, with `/`: what Nx's and ESLint's patterns take.
fn from(folder: &Path, file: &Path) -> String {
    file.strip_prefix(folder).unwrap_or(file).to_string_lossy().replace('\\', "/")
}

/// A path ESLint gave (absolute, backslashes on Windows) from `root`, with forward slashes - `root` as its parts, so an
/// app in the repo's own folder (`"dir": "."`) has its files too.
pub(super) fn relative(root: &Path, path: &str) -> String {
    let path = path.replace('\\', "/");
    let root: std::path::PathBuf = root.components().collect();
    let base = format!("{}/", root.to_string_lossy().replace('\\', "/").trim_end_matches('/'));
    match path.get(..base.len()) {
        Some(start) if start.eq_ignore_ascii_case(&base) => path[base.len()..].to_string(),
        _ => path,
    }
}

// ---------------------------------------------------------------- setup errors

/// What keeps a target from linting before it runs: no node_modules, no Nx or ESLint in them, or an executor that
/// isn't installed.
pub fn setup_problem(target: &Target) -> Option<SetupError> {
    let workspace = target.workspace();
    let install = || "install_packages installs them".to_string();
    if !workspace.join("node_modules").exists() {
        let message = format!("{} has no node_modules", workspace.display());
        return Some(SetupError::new(SetupKind::PackagesMissing, message, install()));
    }
    match &target.linter {
        Linter::Nx { executor, .. } => {
            if tools::nx_script(workspace).is_none() {
                let message = format!("{} has no Nx in node_modules", workspace.display());
                return Some(SetupError::new(SetupKind::PackagesMissing, message, install()));
            }
            executor_problem(workspace, executor)
        }
        Linter::Eslint { dir } => eslint_script(dir).is_none().then(|| {
            let message = format!("{} has no ESLint in node_modules", dir.display());
            SetupError::new(SetupKind::PackagesMissing, message, install())
        }),
    }
}

/// An executor whose package isn't in node_modules.
fn executor_problem(workspace: &Path, executor: &str) -> Option<SetupError> {
    let package = executor.split(':').next().filter(|package| !package.is_empty())?;
    let folder = package.split('/').fold(workspace.join("node_modules"), |folder, part| folder.join(part));
    if package == NX_OWN || folder.join("package.json").is_file() {
        return None;
    }
    let hint = match MOVED.iter().find(|(old, _)| *old == package) {
        Some((_, now)) => format!("use \"{now}\" as its lint target's executor - {package} is gone"),
        None => format!("install {package}, or give its lint target an executor that's installed"),
    };
    Some(SetupError::new(
        SetupKind::ExecutorMissing,
        format!("{executor} can't be resolved: {package} isn't installed"),
        hint,
    ))
}

/// Why a run that wrote no results failed, from its output.
pub fn classify(lines: &[String], workspace: &Path) -> SetupError {
    static NO_FLAT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)couldn't find an eslint\.config").expect("a valid pattern"));
    static PLUGIN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)ESLint couldn't find the (plugin|config) "([^"]+)"|Failed to load (plugin|config) '([^']+)'"#)
            .expect("a valid pattern")
    });
    static CONFIG_FILE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:referenced from the config file in|declared in) ["']([^"']+)["']"#)
            .expect("a valid pattern")
    });
    static IMPORTED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)Cannot find (?:package|module) '([^']+)' imported from (\S+)").expect("a valid pattern")
    });
    static EXECUTOR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:unable to resolve|could not find|cannot find) (?:the )?(?:executor |builder )?['"]?(@?[\w./-]+:[\w-]+)"#)
            .expect("a valid pattern")
    });
    static ERROR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)error\b|✖").expect("a valid pattern"));
    let found = |pattern: &Regex| lines.iter().find(|line| pattern.is_match(line));
    let with_line = |mut error: SetupError, line: &String| {
        error.line = Some(line.trim().to_string());
        error
    };
    if let Some(line) = found(&NO_FLAT) {
        let major = eslint_version(workspace).map_or_else(String::new, |(major, _)| format!(" {major}"));
        let error = SetupError::new(
            SetupKind::FlatConfigMissing,
            format!("ESLint{major} found no eslint.config.* - this folder has only .eslintrc files"),
            format!("set {LEGACY_ENV}=false to run ESLint directly on them (lazyrunner does), or move to flat config"),
        );
        return with_line(error, line);
    }
    if let Some(line) = found(&PLUGIN) {
        let caught = PLUGIN.captures(line).expect("it matched");
        let (kind, name) = match (caught.get(1), caught.get(2)) {
            (Some(kind), Some(name)) => (kind.as_str().to_lowercase(), name.as_str().to_string()),
            _ => (caught[3].to_lowercase(), caught[4].to_string()),
        };
        let config =
            lines.iter().find_map(|line| CONFIG_FILE.captures(line)).map(|found| relative(workspace, &found[1]));
        return with_line(plugin_missing(&kind, &name, config), line);
    }
    if let Some(line) = found(&IMPORTED) {
        let caught = IMPORTED.captures(line).expect("it matched");
        let config = Some(relative(workspace, caught[2].trim_start_matches("file:///")));
        return with_line(plugin_missing("package", &caught[1], config), line);
    }
    if let Some(line) = found(&EXECUTOR) {
        let executor = EXECUTOR.captures(line).expect("it matched")[1].to_string();
        let error = executor_problem(workspace, &executor).unwrap_or_else(|| {
            let hint = "check its lint target's executor in project.json".to_string();
            SetupError::new(SetupKind::ExecutorMissing, format!("{executor} can't be resolved"), hint)
        });
        return with_line(error, line);
    }
    let line = found(&ERROR).or_else(|| lines.iter().rev().find(|line| !line.trim().is_empty()));
    let message = line.map_or_else(|| "it failed without output".to_string(), |line| line.trim().to_string());
    let hint = "its output says more (output)".to_string();
    SetupError::new(SetupKind::Crashed, message, hint)
}

fn plugin_missing(kind: &str, name: &str, config: Option<String>) -> SetupError {
    let loaded = config.as_deref().map_or_else(String::new, |config| format!(" (loaded by {config})"));
    let hint = match &config {
        Some(config) => {
            format!("add it to package.json's devDependencies and install_packages, or take it out of {config}")
        }
        None => "add it to package.json's devDependencies and install_packages".into(),
    };
    let mut error = SetupError::new(
        SetupKind::PluginMissing,
        format!("the ESLint {kind} \"{name}\" isn't installed{loaded}"),
        hint,
    );
    error.file = config;
    error
}

// ---------------------------------------------------------------- tallies

/// One rule's findings: how many, its worst severity, how many `--fix` clears, in how many targets.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RuleTally {
    pub rule: String,
    pub severity: Level,
    pub count: usize,
    pub fixable: usize,
    pub projects: usize,
}

/// The rules of these findings (each with its target's key), the most found first.
pub fn by_rule<'a>(findings: impl Iterator<Item = (&'a str, &'a Finding)>) -> Vec<RuleTally> {
    let mut tallies: BTreeMap<&str, (RuleTally, Vec<&str>)> = BTreeMap::new();
    for (target, finding) in findings {
        let rule = finding.rule_name();
        let (tally, targets) = tallies.entry(rule).or_insert_with(|| {
            let tally =
                RuleTally { rule: rule.to_string(), severity: finding.severity, count: 0, fixable: 0, projects: 0 };
            (tally, Vec::new())
        });
        tally.count += 1;
        tally.fixable += usize::from(finding.fixable);
        tally.severity = tally.severity.max(finding.severity);
        if !targets.contains(&target) {
            targets.push(target);
        }
    }
    let mut tallies: Vec<RuleTally> = tallies
        .into_values()
        .map(|(mut tally, targets)| {
            tally.projects = targets.len();
            tally
        })
        .collect();
    tallies.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.rule.cmp(&b.rule)));
    tallies
}

/// The suppressed errors, after a [`summary`]: ` · 40 suppressed`, or nothing.
pub fn suppressed_too(count: usize) -> String {
    if count == 0 { String::new() } else { format!(" · {count} suppressed") }
}

/// What a run found: `12 errors · 3 warnings · 5 fixable`, or `clean`.
pub fn summary(errors: usize, warnings: usize, fixable: usize) -> String {
    let plural = |count: usize, what: &str| format!("{count} {what}{}", if count == 1 { "" } else { "s" });
    let mut parts = Vec::new();
    if errors > 0 {
        parts.push(plural(errors, "error"));
    }
    if warnings > 0 {
        parts.push(plural(warnings, "warning"));
    }
    if fixable > 0 {
        parts.push(format!("{fixable} fixable"));
    }
    if parts.is_empty() { "clean".into() } else { parts.join(" · ") }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::profile::Health;
    use crate::testing::{TempDir, write};

    fn npm(key: &str, dir: &str) -> App {
        App {
            key: key.into(),
            name: key.into(),
            icon: None,
            nerd_icon: None,
            kind: AppKind::Npm { dir: dir.into(), variants: Vec::new() },
            tests: Vec::new(),
            migrations: None,
            env: Vec::new(),
            depends_on: Vec::new(),
            health: Health::default(),
            restart_on_crash: false,
            log_file: None,
            enabled: true,
        }
    }

    #[test]
    fn an_nx_workspaces_projects_with_a_lint_target_lint_and_an_app_with_eslint_lints_as_one() {
        let temp = TempDir::new("lint-discover");
        let root = temp.path();
        write(root.join("spa/nx.json"), "{}");
        let portal = r#"{ "name": "portal", "targets": { "lint": { "executor": "@nx/linter:eslint" } } }"#;
        write(root.join("spa/apps/portal/project.json"), portal);
        write(
            root.join("spa/libs/ui/project.json"),
            r#"{ "name": "ui", "targets": { "lint": { "command": "eslint ." } } }"#,
        );
        write(root.join("spa/libs/none/project.json"), r#"{ "name": "none", "targets": { "build": {} } }"#);
        write(root.join("shop/package.json"), r#"{ "devDependencies": { "eslint": "9.0.0" } }"#);
        write(root.join("docs/package.json"), "{}");

        let targets = discover(root, &[npm("spa", "spa"), npm("shop", "shop"), npm("docs", "docs")]);

        let said: Vec<(&str, &str, bool)> =
            targets.iter().map(|target| (target.name.as_str(), target.app.as_str(), target.structured())).collect();
        assert_eq!(said, [("portal", "spa", true), ("ui", "spa", false), ("shop", "shop", true)]);
        assert_eq!(targets[0].key, format!("nx:{}:portal", root.join("spa").display()));
        assert_eq!(targets[0].output(), "node_modules/.cache/lazyrunner/lint/portal.json");
    }

    #[test]
    fn eslints_json_becomes_findings_from_the_repo_and_a_file_outside_the_tsconfigs_a_setup_error() {
        let root = Path::new(r"C:\repo");
        let text = json!([
            { "filePath": r"C:\Repo\spa\apps\portal\src\app.ts", "messages": [
                { "ruleId": "unused-imports/no-unused-imports", "severity": 2, "message": "'OnInit' is defined but never used.",
                  "line": 3, "column": 10, "fix": { "range": [0, 1], "text": "" } },
                { "ruleId": "no-console", "severity": 1, "message": "Unexpected console statement.", "line": 9, "column": 5 }
            ] },
            { "filePath": r"C:\repo\spa\apps\portal\src\stray.ts", "messages": [
                { "ruleId": null, "fatal": true, "severity": 2, "line": 0, "column": 0,
                  "message": "Parsing error: ESLint was configured to run on `<tsconfigRootDir>/src/stray.ts` using `parserOptions.project`: <tsconfigRootDir>/tsconfig.app.json\nHowever, that TSConfig does not include this file." }
            ] },
            { "filePath": r"C:\repo\spa\apps\portal\src\clean.ts", "output": "const a = 1;", "messages": [],
              "suppressedMessages": [
                { "ruleId": "no-var", "severity": 2, "message": "var", "line": 1, "column": 1,
                  "suppressions": [{ "kind": "file", "justification": "" }] },
                { "ruleId": "no-eval", "severity": 2, "message": "eval", "line": 2, "column": 1,
                  "suppressions": [{ "kind": "directive", "justification": "" }] }
            ] }
        ])
        .to_string();

        let Parsed { findings, files, linted, fixed, setup_errors: setup } = parse(&text, root).unwrap();

        assert_eq!(files, 3);
        assert_eq!(linted, ["spa/apps/portal/src/app.ts", "spa/apps/portal/src/clean.ts"], "stray.ts didn't parse");
        assert_eq!(fixed, ["spa/apps/portal/src/clean.ts"]);
        assert_eq!(findings.len(), 3);
        assert_eq!(findings[2].rule_name(), "no-var", "what the suppressions file hid, not what a comment did");
        assert_eq!(findings[0].file, "spa/apps/portal/src/app.ts");
        assert!(findings[0].fixable && findings[0].severity == Level::Error);
        assert!(!findings[1].fixable && findings[1].severity == Level::Warning);
        assert_eq!(setup.len(), 1);
        assert_eq!(setup[0].kind, SetupKind::ParserProject);
        assert_eq!(setup[0].file.as_deref(), Some("spa/apps/portal/src/stray.ts"));
        assert!(setup[0].message.contains("<tsconfigRootDir>/tsconfig.app.json"), "{}", setup[0].message);
    }

    #[test]
    fn a_missing_executor_is_named_before_the_run_with_the_one_to_use() {
        let temp = TempDir::new("lint-executor");
        let workspace = temp.path().join("spa");
        write(workspace.join("node_modules/nx/package.json"), r#"{ "bin": "bin/nx.js" }"#);
        write(workspace.join("node_modules/nx/bin/nx.js"), "");
        write(workspace.join("node_modules/@nx/eslint/package.json"), "{}");
        let target = |executor: &str| Target {
            key: "nx:spa:portal".into(),
            name: "portal".into(),
            app: "spa".into(),
            linter: Linter::Nx {
                workspace: workspace.clone(),
                project: "portal".into(),
                dir: workspace.clone(),
                executor: executor.into(),
            },
        };

        let missing = setup_problem(&target("@nx/linter:eslint")).unwrap();

        assert_eq!(missing.kind, SetupKind::ExecutorMissing);
        assert!(missing.hint.contains("\"@nx/eslint:lint\""), "{}", missing.hint);
        assert_eq!(setup_problem(&target("@nx/eslint:lint")), None);
        assert_eq!(setup_problem(&target("nx:run-commands")), None);
    }

    #[test]
    fn a_run_that_wrote_nothing_is_named_by_its_output() {
        let workspace = Path::new("/w/spa");
        let lines = |text: &str| text.lines().map(String::from).collect::<Vec<_>>();

        let plugin = classify(
            &lines(
                "Oops! Something went wrong! :(\nESLint couldn't find the plugin \"eslint-plugin-unused-imports\".\n(The package \"eslint-plugin-unused-imports\" was not found)\nThe plugin \"eslint-plugin-unused-imports\" was referenced from the config file in \"/w/spa/.eslintrc.json\".",
            ),
            workspace,
        );
        let flat =
            classify(&lines("ESLint: 9.39.2\n\nESLint couldn't find an eslint.config.(js|mjs|cjs) file."), workspace);
        let crashed = classify(&lines("> nx run portal:lint\n\nTypeError: boom\n"), workspace);

        assert_eq!(plugin.kind, SetupKind::PluginMissing);
        assert_eq!(plugin.file.as_deref(), Some(".eslintrc.json"));
        assert!(plugin.message.contains("\"eslint-plugin-unused-imports\""), "{}", plugin.message);
        assert_eq!(flat.kind, SetupKind::FlatConfigMissing);
        assert!(flat.hint.contains("ESLINT_USE_FLAT_CONFIG=false"), "{}", flat.hint);
        assert_eq!(crashed.kind, SetupKind::Crashed);
        assert_eq!(crashed.message, "TypeError: boom");
    }

    #[test]
    fn rules_are_tallied_the_most_found_first_with_their_projects() {
        let finding = |rule: &str, severity: Level, fixable: bool| Finding {
            file: "a.ts".into(),
            line: 1,
            column: 1,
            rule: Some(rule.into()),
            severity,
            fixable,
            ..Finding::default()
        };
        let found = [
            ("portal", finding("no-console", Level::Warning, false)),
            ("portal", finding("unused-imports/no-unused-imports", Level::Error, true)),
            ("ui", finding("unused-imports/no-unused-imports", Level::Error, true)),
        ];

        let tallies = by_rule(found.iter().map(|(target, finding)| (*target, finding)));

        assert_eq!(tallies[0].rule, "unused-imports/no-unused-imports");
        assert_eq!((tallies[0].count, tallies[0].fixable, tallies[0].projects), (2, 2, 2));
        assert_eq!((tallies[1].rule.as_str(), tallies[1].severity), ("no-console", Level::Warning));
        assert_eq!(summary(2, 1, 2), "2 errors · 1 warning · 2 fixable");
        assert_eq!(summary(0, 0, 0), "clean");
    }
}
