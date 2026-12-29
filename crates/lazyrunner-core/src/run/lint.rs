//! Lint (#125): the npm apps' ESLint - an Nx workspace's projects with a `lint` target one by one, through their
//! executor, or ESLint itself in an app's folder - run with ESLint's JSON formatter, so what it finds comes back as
//! findings (file, line, rule, whether `--fix` clears it) rather than text. A run that can't lint at all - an executor
//! or a plugin that isn't installed, no flat config for ESLint 9, no node_modules - is a setup error, named once with a
//! hint, not a wall of output. What lints, and how it runs, is [`super::lint_target`]. The last result of each project is kept in the state folder (`lint.json`).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use anyhow::Result;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::json::text as string;
pub use crate::run::lint_target::{LEGACY_ENV, Linter, Target, command, discover, reads_suppressions, setup_problem};
use crate::run::lint_target::{eslint_version, executor_problem};

const FILE: &str = "lint.json";
/// How a finding without a rule (a file that doesn't parse) is counted.
pub const NO_RULE: &str = "(parse error)";
/// The output lines kept of a run that crashed.
pub const KEPT_OUTPUT: usize = 30;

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
    /// The folder the profile's `"lint"` names isn't there.
    FolderMissing,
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
            Self::FolderMissing => "folder_missing",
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

/// These setup errors, each once with the names of what it keeps from linting.
pub fn merged<'a>(errors: impl Iterator<Item = (&'a str, &'a SetupError)>) -> Vec<(&'a SetupError, Vec<&'a str>)> {
    let mut merged: Vec<(&SetupError, Vec<&str>)> = Vec::new();
    for (name, error) in errors {
        match merged.iter_mut().find(|(known, _)| known.kind == error.kind && known.message == error.message) {
            Some((_, names)) => names.push(name),
            None => merged.push((error, vec![name])),
        }
    }
    merged
}

impl SetupError {
    pub(super) fn new(kind: SetupKind, message: String, hint: String) -> Self {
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

    /// Why it failed, when no error it found says so: its command's last word. Not clean, though it found nothing.
    pub fn broke(&self) -> Option<&str> {
        let failed = self.status == Status::Failed && self.count(Level::Error) == 0;
        failed.then(|| self.output.last().map_or("", String::as_str))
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

/// A file's path from `folder`, with `/`, up through `..` when it's outside: what Nx's and ESLint's patterns take, and
/// `dotnet format`, which passes over an absolute one without a word.
pub(super) fn from(folder: &Path, file: &Path) -> String {
    let up = folder.ancestors().enumerate().find_map(|(up, above)| Some((up, file.strip_prefix(above).ok()?)));
    let (up, rest) = up.unwrap_or((0, file));
    format!("{}{}", "../".repeat(up), rest.to_string_lossy().replace('\\', "/"))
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
    static ERROR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)error\b|✖|\bfailed to\b").expect("a valid pattern"));
    static UNHANDLED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^Unhandled exception[:.]\s*(?:[\w.]+Exception: )?(.+)$").expect("a valid pattern")
    });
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
    if let Some(caught) = lines.iter().find_map(|line| UNHANDLED.captures(line)) {
        let hint = "build it to see why - its output says more (output)".to_string();
        return SetupError::new(SetupKind::Crashed, caught[1].trim().to_string(), hint);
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
    use crate::profile::{App, AppKind, Health, LintEntry, LintSettings};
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
            wait_for: Vec::new(),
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

        let targets =
            discover(root, &[npm("spa", "spa"), npm("shop", "shop"), npm("docs", "docs")], &LintSettings::default());

        let said: Vec<(&str, &str, bool)> =
            targets.iter().map(|target| (target.name.as_str(), target.app.as_str(), target.structured())).collect();
        assert_eq!(said, [("portal", "spa", true), ("ui", "spa", false), ("shop", "shop", true)]);
        assert_eq!(targets[0].key, format!("nx:{}:portal", root.join("spa").display()));
        assert_eq!(targets[0].output(), "node_modules/.cache/lazyrunner/lint/portal.json");

        let off = LintEntry { off: true, ..LintEntry::default() };
        let run = vec!["npm".to_string(), "run".into(), "lint".into()];
        let own = LintEntry { run, ..LintEntry::default() };
        let env = LintEntry { env: vec![("CI".into(), "1".into())], ..LintEntry::default() };
        let apps = [("spa".to_string(), env), ("shop".to_string(), off), ("docs".to_string(), own)].into();
        let settings = LintSettings { apps, folders: Vec::new() };
        let targets = discover(root, &[npm("spa", "spa"), npm("shop", "shop"), npm("docs", "docs")], &settings);
        let said: Vec<(&str, usize, bool)> =
            targets.iter().map(|target| (target.key.as_str(), target.env.len(), target.takes_files())).collect();
        let nx = |name: &str| format!("nx:{}:{name}", root.join("spa").display());
        let expected = [(nx("portal"), 1, true), (nx("ui"), 1, true), ("lint:docs".to_string(), 0, false)];
        assert_eq!(said, expected.each_ref().map(|(key, env, files)| (key.as_str(), *env, *files)), "shop's is off");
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
            env: Vec::new(),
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
        let nx = "\n NX  Failed to load 1 default Nx plugin(s):\n\nPass --verbose to see the stacktrace.\n";
        let dotnet = "Unhandled exception: System.Exception: Restore operation failed.\n   at Tools.Format()";
        assert_eq!(classify(&lines(dotnet), workspace).message, "Restore operation failed.");
        assert_eq!(classify(&lines(nx), workspace).message, "NX  Failed to load 1 default Nx plugin(s):");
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
