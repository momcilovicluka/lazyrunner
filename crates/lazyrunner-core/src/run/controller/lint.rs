//! Lint runs (#125, [`crate::run::lint`]): the targets asked for lint one after another in one run, which takes a
//! slot at the machine's run gate like a build or a test run. Each target's result lands in the log as one line and
//! is kept; a setup error many targets share is said once. A cached Nx run replays without its results file, so it
//! lints again without the cache.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use serde_json::json;

use super::Controller;
use super::gate::RunState;
use super::lint_writes::plural;
use crate::output::Hue;
use crate::run::child::Child;
use crate::run::gate::Op;
use crate::run::lint::{self, Finding, KEPT_OUTPUT, Level, LintResult, Linter, Parsed, Results, Status, Target};
use crate::run::lint_baseline::How;
use crate::run::lint_scope;
use crate::run::{Tag, format_duration};

/// A target while it lints: when it began (Unix seconds too), its output so far (why it failed, when it writes no results), and whether it's the run
/// again without Nx's cache.
struct LintJob {
    key: String,
    id: u64,
    started: Instant,
    at: i64,
    output: Vec<String>,
    retried: bool,
    _child: Child,
}

/// The lint runs: the targets' last results, the targets found, the run's targets still to go and the one linting,
/// the run's targets, when it began, how it goes, its id, the setup errors it has said, and the files
/// of the targets it lints only some of.
#[derive(Default)]
pub struct LintState {
    pub(super) results: Results,
    pub(super) targets: Vec<Target>,
    queue: Vec<String>,
    job: Option<LintJob>,
    run_keys: Vec<String>,
    started: Option<Instant>,
    pub(super) how: How,
    run: u64,
    said: Vec<String>,
    files: BTreeMap<String, Vec<String>>,
}

/// What changed since a base, for a lint run: the base compared with, the changed files a project lints, and those
/// projects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LintChanges {
    pub base: String,
    pub files: Vec<String>,
    pub keys: Vec<String>,
}

impl LintState {
    pub(super) fn new(results: Results) -> Self {
        Self { results, ..Self::default() }
    }
}

impl Controller {
    /// The lint targets, found again.
    pub fn find_lint_targets(&mut self) -> &[Target] {
        self.lint.targets = lint::discover(&self.root, &self.apps, &self.project.lint);
        self.mark_lint();
        &self.lint.targets
    }

    /// The lint targets as last found.
    pub fn lint_targets(&self) -> &[Target] {
        &self.lint.targets
    }

    pub fn lint_target(&self, key: &str) -> Option<&Target> {
        self.lint.targets.iter().find(|target| target.key == key)
    }

    /// Each target's last result, by key.
    pub fn lint_results(&self) -> &Results {
        &self.lint.results
    }

    /// A lint run lints, or waits at the gate.
    pub fn lint_active(&self) -> bool {
        self.lint.started.is_some()
    }

    /// The target linting now.
    pub fn lint_running(&self) -> Option<&str> {
        self.lint.job.as_ref().map(|job| job.key.as_str())
    }

    /// The lint run's id: the one running or waiting, else the last one.
    pub fn lint_run_id(&self) -> u64 {
        self.gate_ask(Op::Lint).map_or(self.lint.run, |ask| ask.run)
    }

    /// The run's targets done, and how many it has.
    pub fn lint_progress(&self) -> (u32, u32) {
        let total = self.lint.run_keys.len();
        let left = self.lint.queue.len() + usize::from(self.lint.job.is_some());
        let count = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
        (count(total.saturating_sub(left)), count(total))
    }

    /// What the run lints, as the gate says it: `portal`, `15 projects`.
    pub(super) fn lint_what(&self) -> String {
        let projects = match self.lint.run_keys.as_slice() {
            [one] => self.lint_name(one),
            many => format!("{} projects", many.len()),
        };
        match self.lint.files.values().map(Vec::len).sum::<usize>() {
            0 => projects,
            1 => format!("{projects} (1 file)"),
            files => format!("{projects} ({files} files)"),
        }
    }

    fn lint_name(&self, key: &str) -> String {
        self.lint_target(key).map_or_else(|| key.to_string(), |target| target.name.clone())
    }

    /// Lints these targets (found by [`Self::find_lint_targets`]), one after another in one run at the run gate.
    pub fn run_lint(&mut self, keys: &[String], how: How) {
        self.start_lint(keys, BTreeMap::new(), how);
    }

    /// Lints only these files (from the repo's root, by their target's key): what they find replaces what those files
    /// had, and the rest of each target's last result stays.
    pub fn run_lint_files(&mut self, files: BTreeMap<String, Vec<String>>, how: How) {
        let keys: Vec<String> = files.keys().cloned().collect();
        self.start_lint(&keys, files, how);
    }

    /// What changed since `base` (the default branch without one) up to `head` (the working tree without one), and
    /// the projects that lint those files - found again first.
    pub fn lint_changes(&mut self, base: Option<&str>, head: Option<&str>) -> Result<LintChanges, String> {
        let base = match base {
            Some(base) => base.to_string(),
            None => lint_scope::default_base(&self.root).ok_or("there's no default branch to compare with")?,
        };
        let changed = lint_scope::changed(&self.root, &base, head)?;
        self.find_lint_targets();
        let (owned, _) = lint_scope::owners(&self.root, &self.lint.targets, &changed);
        let files = owned.values().flatten().cloned().collect();
        Ok(LintChanges { base, files, keys: owned.into_keys().collect() })
    }

    /// A run that writes leaves out the targets that run a command of their own: it isn't ESLint's to fix or read.
    fn start_lint(&mut self, keys: &[String], files: BTreeMap<String, Vec<String>>, how: How) {
        if self.lint_active() {
            self.add_log("Lint is already running", Hue::Gray);
            return;
        }
        let lints = |key: &&String| self.lint_target(key).is_some_and(|target| !how.writes() || target.structured());
        let keys: Vec<String> = keys.iter().filter(lints).cloned().collect();
        if keys.is_empty() {
            self.add_log("Nothing to lint", Hue::Gray);
            return;
        }
        let started = (self.now)();
        let lint = &mut self.lint;
        let cache = if how.skip_cache { " (without Nx's cache)" } else { "" };
        let fix = if how.fix { " --fix" } else { "" };
        (lint.queue, lint.run_keys, lint.how, lint.started) = (keys.clone(), keys, how, Some(started));
        lint.said.clear();
        lint.files = files;
        self.add_log(format!("▸ Lint{fix}: {}{cache}", self.lint_what()), Hue::Cyan);
        let go = self.gate_go(Op::Lint);
        self.lint.run = self.lint_run_id();
        if go {
            self.pump_lint();
        }
    }

    /// The target named `name` as though its last run had just found `findings` (tests and screenshots).
    pub fn pretend_linted(&mut self, name: &str, findings: Vec<Finding>) {
        let Some(target) = self.lint.targets.iter().find(|target| target.name == name).cloned() else { return };
        let files =
            findings.iter().map(|finding| finding.file.as_str()).collect::<std::collections::HashSet<_>>().len();
        let result = self.marked(&target, LintResult { findings, files, ..LintResult::default() }.judged());
        self.lint_landed(&target.key, result, 1.0);
    }

    /// Stops the lint run: the target linting and those waiting.
    pub fn stop_lint(&mut self) {
        if !self.lint_active() {
            return;
        }
        let stopped = self.lint.job.take().map(|job| job.key);
        let lint = &mut self.lint;
        lint.queue.clear();
        lint.run_keys.clear();
        lint.files.clear();
        lint.started = None;
        if let Some(result) = stopped.and_then(|key| self.lint.results.get_mut(&key)) {
            result.status = Status::Cancelled;
        }
        self.gate_done(Op::Lint, RunState::Cancelled);
        self.add_log("Lint stopped", Hue::Yellow);
    }

    /// Starts the run's next target, once nothing lints: a target that can't lint (no packages, an executor that
    /// isn't installed) lands as its setup error without running. The run ends when none is left.
    pub(super) fn pump_lint(&mut self) {
        while self.lint.job.is_none() && self.lint_active() {
            if self.lint.queue.is_empty() {
                self.lint_done();
                return;
            }
            let key = self.lint.queue.remove(0);
            let Some(target) = self.lint_target(&key).cloned() else { continue };
            match lint::setup_problem(&target) {
                Some(problem) => {
                    let result = LintResult { setup_errors: vec![problem], ..LintResult::default() };
                    self.lint_landed(&key, result.judged(), 0.0);
                }
                None => self.spawn_lint(&target, false),
            }
        }
    }

    /// Runs `target` with its results file cleared first, so one from before isn't read as this run's.
    /// `retried`: again without Nx's cache.
    fn spawn_lint(&mut self, target: &Target, retried: bool) {
        let output = target.output_file();
        let _ = std::fs::remove_file(&output);
        if let Some(folder) = output.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let how = How { skip_cache: self.lint.how.skip_cache || retried, ..self.lint.how.clone() };
        let files: Vec<PathBuf> =
            self.lint.files.get(&target.key).into_iter().flatten().map(|file| self.root.join(file)).collect();
        let spawned = self.commands.lint(target, &how, &files).map_err(|error| error.to_string()).and_then(|spec| {
            self.next_job += 1;
            let tag = Tag::Lint { key: target.key.clone(), job: self.next_job };
            Child::spawn(&spec, tag, self.events.clone(), self.guard.as_ref()).map_err(|error| error.to_string())
        });
        match spawned {
            Ok(child) => {
                let (key, id, started) = (target.key.clone(), self.next_job, (self.now)());
                let at = jiff::Timestamp::now().as_second();
                self.lint.job = Some(LintJob { key, id, started, at, output: Vec::new(), retried, _child: child });
            }
            Err(error) => {
                let result = failed(&[], format!("it couldn't start: {error}"));
                self.lint_landed(&target.key, result, 0.0);
            }
        }
    }

    /// A line a target's run printed: kept, to say why it failed when it writes no results.
    pub(super) fn lint_output(&mut self, key: &str, id: u64, line: &str) {
        let Some(job) = self.lint.job.as_mut().filter(|job| job.key == key && job.id == id) else { return };
        if job.output.len() >= crate::run::suites::MAX_OUTPUT {
            job.output.remove(0);
        }
        job.output.push(crate::output::strip_ansi(line));
    }

    /// A target's run ended: its results file read, or why there's none worked out from its output; the next target
    /// goes.
    pub(super) fn lint_exited(&mut self, key: &str, id: u64, code: Option<i32>) {
        if !self.lint.job.as_ref().is_some_and(|job| job.key == key && job.id == id) {
            return;
        }
        let Some(job) = self.lint.job.take() else { return };
        let Some(target) = self.lint_target(key).cloned() else {
            self.pump_lint();
            return;
        };
        let seconds = (self.now)().saturating_duration_since(job.started).as_secs_f64();
        let cached = code == Some(0) && target.structured() && !job.retried;
        let mut linted = None;
        let mut result = match std::fs::read_to_string(target.output_file()) {
            Ok(text) => match lint::parse(&text, &self.root) {
                Ok(Parsed { findings, files, linted: parsed, fixed, setup_errors }) => {
                    linted = Some(parsed);
                    LintResult { findings, files, fixed, setup_errors, ..LintResult::default() }.judged()
                }
                Err(error) => failed(&job.output, format!("its results couldn't be read: {error}")),
            },
            Err(_) if cached && matches!(target.linter, Linter::Nx { .. }) => {
                let text = format!("  {} came from Nx's cache without its results - linting it again", target.name);
                self.add_log(text, Hue::Gray);
                self.spawn_lint(&target, true);
                self.pump_lint();
                return;
            }
            Err(_) if !target.structured() => match lint::classify(&job.output, target.workspace()) {
                error if code != Some(0) && error.kind != lint::SetupKind::Crashed => {
                    LintResult { setup_errors: vec![error], ..LintResult::default() }.judged()
                }
                _ => unstructured(&target, &job.output, code),
            },
            Err(_) => {
                let error = lint::classify(&job.output, target.workspace());
                let output = if error.kind == lint::SetupKind::Crashed { tail(&job.output) } else { Vec::new() };
                LintResult { setup_errors: vec![error], output, ..LintResult::default() }.judged()
            }
        };
        if self.lint.how.fix && linted.is_some() {
            result.notes.push(format!("--fix changed {}", plural(result.fixed.len(), "file")));
        }
        // A file --fix rewrote is what was linted as it's now; any other, as it was when the run began.
        let landed = jiff::Timestamp::now().as_second();
        for finding in &mut result.findings {
            finding.seen = if result.fixed.contains(&finding.file) { landed } else { job.at };
        }
        if let Some(linted) = linted {
            self.lint_suppress(&target, &mut result, &linted);
        }
        if let Some(files) = self.lint.files.get(key) {
            result = scoped(self.lint.results.get(key), result, files);
        }
        result = self.marked(&target, result);
        if target.legacy() {
            result
                .notes
                .push(format!("ran with {}=false: ESLint 9 or later and only .eslintrc files", lint::LEGACY_ENV));
        }
        self.lint_landed(key, result, seconds);
        self.pump_lint();
    }

    /// A target's result: kept, and said in one line - a setup error once per run, however many targets share it.
    fn lint_landed(&mut self, key: &str, mut result: LintResult, seconds: f64) {
        (result.at, result.seconds, result.run) = (jiff::Timestamp::now().as_second(), seconds, self.lint.run);
        let name = self.lint_name(key);
        let found = lint::summary(result.count(Level::Error), result.count(Level::Warning), result.fixable());
        let suppressed = lint::suppressed_too(result.suppressed());
        let fixed = match result.fixed.len() {
            0 => String::new(),
            files => format!(" · {} fixed", plural(files, "file")),
        };
        let found = format!("{found}{suppressed}{fixed}");
        let said = match (result.status, result.setup_errors.first()) {
            (Status::SetupError, Some(error)) if self.lint.said.contains(&error.message) => None,
            (Status::SetupError, Some(error)) => {
                self.lint.said.push(error.message.clone());
                Some((format!("✗ Lint: {name} can't lint - {} ({})", error.message, error.hint), Hue::Red))
            }
            (Status::Failed, _) if result.findings.is_empty() => {
                let why = result.output.last().cloned().unwrap_or_default();
                Some((format!("✗ Lint: {name} failed - {why}"), Hue::Red))
            }
            (Status::Failed, _) => Some((format!("✗ Lint: {name} - {found}"), Hue::Red)),
            _ if result.count(Level::Warning) > 0 => Some((format!("Lint: {name} - {found}"), Hue::Yellow)),
            _ => Some((format!("✓ Lint: {name} - {found}"), Hue::Green)),
        };
        if let Some((text, hue)) = said {
            self.add_log(text, hue);
        }
        self.lint.results.insert(key.to_string(), result);
        if let Err(error) = lint::save(&self.own_dir, &self.lint.results) {
            self.add_log(format!("✗ Couldn't keep the lint results: {error}"), Hue::Red);
        }
    }

    /// Every target of the run has landed: its slot goes back, and a run of several says what it found in one line
    /// (`▸ Lint finished in 1m 14s · 15 projects · 1312 errors · 1104 fixable · 2 can't lint`).
    fn lint_done(&mut self) {
        let Some(started) = self.lint.started.take() else { return };
        let seconds = (self.now)().saturating_duration_since(started).as_secs_f64();
        let keys = std::mem::take(&mut self.lint.run_keys);
        self.lint.files.clear();
        let run = self.lint.run;
        let ran: Vec<&LintResult> =
            keys.iter().filter_map(|key| self.lint.results.get(key)).filter(|result| result.run == run).collect();
        let sum = |count: &dyn Fn(&LintResult) -> usize| ran.iter().map(|result| count(result)).sum::<usize>();
        let errors = sum(&|result| result.count(Level::Error));
        let warnings = sum(&|result| result.count(Level::Warning));
        let fixable = sum(&LintResult::fixable);
        let suppressed = sum(&LintResult::suppressed);
        let stuck = ran.iter().filter(|result| result.status == Status::SetupError).count();
        let failed = ran.iter().any(|result| result.status != Status::Passed);
        let state = if failed { RunState::Failed } else { RunState::Passed };
        self.gate_done(Op::Lint, state);
        if keys.len() > 1 {
            let found = lint::summary(errors, warnings, fixable) + &lint::suppressed_too(suppressed);
            let stuck = if stuck > 0 { format!(" · {stuck} can't lint") } else { String::new() };
            let took = format_duration(seconds);
            let text = format!("▸ Lint finished in {took} · {} projects · {found}{stuck}", keys.len());
            self.add_log(text, if failed { Hue::Red } else { Hue::Green });
        }
        self.announce(json!({
            "type": "lint",
            "state": state.name(),
            "run": run,
            "errors": errors + suppressed,
            "warnings": warnings,
            "suppressed": suppressed,
            "new": errors,
            "setup_errors": stuck,
            "duration_ms": super::events::millis(seconds),
        }));
    }
}

/// A run of some of a target's files: its findings in place of those files' in the last result, which keeps the rest
/// - unless the run found nothing to go by (it can't lint, or failed without results) or there's no result to keep.
fn scoped(previous: Option<&LintResult>, mut result: LintResult, files: &[String]) -> LintResult {
    let count = plural(files.len(), "file");
    let ran = result.setup_errors.is_empty() && result.output.is_empty();
    let kept = previous.filter(|previous| matches!(previous.status, Status::Passed | Status::Failed));
    match kept.filter(|_| ran) {
        Some(previous) => {
            let others = previous.findings.iter().filter(|finding| !files.contains(&finding.file)).cloned();
            result.findings = others.chain(result.findings).collect();
            result.files = result.files.max(previous.files);
            result.notes.push(format!("linted {count}; the rest is from the run before"));
            result.judged()
        }
        None => {
            result.notes.push(format!("linted {count} only"));
            result
        }
    }
}

/// A run that failed without results: the end of its output, and why.
fn failed(output: &[String], why: String) -> LintResult {
    let mut kept = tail(output);
    kept.push(why);
    LintResult { output: kept, status: Status::Failed, ..LintResult::default() }
}

/// A target whose executor doesn't write ESLint's JSON: only whether it passed.
fn unstructured(target: &Target, output: &[String], code: Option<i32>) -> LintResult {
    let mut result = match code {
        Some(0) => LintResult::default(),
        _ => failed(output, format!("exit code {}", code.map_or("-".into(), |code| code.to_string()))),
    };
    result.notes.push(match &target.linter {
        Linter::Nx { executor, .. } => {
            format!("its lint target runs {executor}, which doesn't write ESLint's JSON - only whether it passed")
        }
        _ => "its command doesn't ask for ESLint's JSON (--format json) - only whether it passed".into(),
    });
    result
}

/// The last lines of a run's output that say something.
fn tail(output: &[String]) -> Vec<String> {
    let said: Vec<&String> = output.iter().filter(|line| !line.trim().is_empty()).collect();
    said[said.len().saturating_sub(KEPT_OUTPUT)..].iter().map(|line| line.trim_end().to_string()).collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use tokio::sync::mpsc::UnboundedReceiver;

    use super::*;
    use crate::paths::Paths;
    use crate::profile::{App, ProfileDirs, import};
    use crate::run::child::Spec;
    use crate::run::lint_baseline::Baseline;
    use crate::run::tools::{Commands, ServerCommand};
    use crate::run::{Controller, Event};
    use crate::testing::{TempDir, sample_profile, sample_repo, write};

    /// A lint run writes ESLint's JSON (an error `--fix` clears and a warning), except for `broken`, which prints why
    /// it can't, and `cached`, which writes nothing unless it skips Nx's cache.
    struct Scripts;

    fn shell(script: &str, dir: &Path) -> Spec {
        let (program, flag) = if cfg!(windows) { ("cmd", "/C") } else { ("sh", "-c") };
        Spec {
            program: program.into(),
            args: vec![flag.into(), script.into()],
            dir: dir.to_path_buf(),
            env: Vec::new(),
        }
    }

    impl Commands for Scripts {
        fn server(&self, root: &Path, app: &App, _: &[App]) -> anyhow::Result<ServerCommand> {
            Ok(ServerCommand { spec: shell("exit 0", root), label: app.name.clone(), script: None })
        }

        fn build(&self, root: &Path, _: &str) -> Spec {
            shell("exit 0", root)
        }

        fn npm_ci(&self, dir: &Path) -> anyhow::Result<Spec> {
            Ok(shell("exit 0", dir))
        }

        fn lint(&self, target: &Target, how: &How, files: &[PathBuf]) -> anyhow::Result<Spec> {
            let dir = target.workspace();
            let (show, copy) = if cfg!(windows) { ("type", "copy /y") } else { ("cat", "cp") };
            let script = match target.name.as_str() {
                _ if !files.is_empty() => {
                    let file = files[0].display().to_string().replace('\\', "\\\\");
                    let json = format!(
                        r#"[{{"filePath":"{file}","messages":[{{"ruleId":"no-debugger","severity":2,"message":"debugger","line":1,"column":1}}]}}]"#
                    );
                    std::fs::write(dir.join("results.next"), json)?;
                    let output = target.output().replace('/', std::path::MAIN_SEPARATOR_STR);
                    format!("{copy} results.next {output}")
                }
                "broken" => {
                    let said = "ESLint couldn't find the plugin \"eslint-plugin-unused-imports\".";
                    std::fs::write(dir.join("said.txt"), said)?;
                    format!("{show} said.txt&& exit 1")
                }
                "cached" if !how.skip_cache => "echo [existing outputs match the cache, left as is]".into(),
                _ => {
                    let file = dir.join("src").join("app.ts").display().to_string().replace('\\', "\\\\");
                    let output = if how.fix { r#""output":"","# } else { "" };
                    let json = format!(
                        r#"[{{"filePath":"{file}",{output}"messages":[{{"ruleId":"no-unused-vars","severity":2,"message":"'a' is unused","line":3,"column":7,"fix":{{}}}},{{"ruleId":"no-console","severity":1,"message":"console","line":9,"column":1}}]}}]"#
                    );
                    std::fs::write(dir.join("results.next"), json)?;
                    let output = target.output().replace('/', std::path::MAIN_SEPARATOR_STR);
                    format!("{copy} results.next {output}")
                }
            };
            Ok(shell(&script, dir))
        }
    }

    fn controller(temp: &TempDir) -> (Controller, UnboundedReceiver<Event>) {
        let repo = sample_repo(&temp.join("repo"));
        let paths = Paths {
            config_file: temp.join("config.json"),
            state_dir: temp.join("state"),
            profiles: ProfileDirs {
                user: temp.join("profiles"),
                bundled: temp.join("bundled"),
                only: Some(sample_profile()),
            },
        };
        let project = import(&sample_profile(), &paths.profiles).unwrap();
        let (events, rx) = tokio::sync::mpsc::unbounded_channel();
        let setup = crate::run::controller::Setup { project, root: repo, paths, events, guard: None };
        let mut controller = Controller::new(setup).unwrap();
        controller.commands = Arc::new(Scripts);
        let eslint = |name: &str| {
            let workspace = temp.join(name);
            write(workspace.join("node_modules/eslint/package.json"), r#"{ "bin": { "eslint": "bin/eslint.js" } }"#);
            write(workspace.join("node_modules/eslint/bin/eslint.js"), "");
            Target {
                key: format!("eslint:{name}"),
                name: name.into(),
                app: "web".into(),
                linter: Linter::Eslint { dir: workspace },
                env: Vec::new(),
            }
        };
        let workspace = temp.join("spa");
        write(workspace.join("node_modules/nx/package.json"), r#"{ "bin": "bin/nx.js" }"#);
        write(workspace.join("node_modules/nx/bin/nx.js"), "");
        write(workspace.join("node_modules/@nx/eslint/package.json"), "{}");
        let linter = Linter::Nx {
            workspace: workspace.clone(),
            project: "cached".into(),
            dir: workspace,
            executor: "@nx/eslint:lint".into(),
        };
        let cached =
            Target { key: "nx:spa:cached".into(), name: "cached".into(), app: "spa".into(), linter, env: Vec::new() };
        controller.lint.targets = vec![eslint("portal"), eslint("broken"), cached];
        (controller, rx)
    }

    async fn run_until(controller: &mut Controller, events: &mut UnboundedReceiver<Event>) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        while controller.lint_active() {
            match tokio::time::timeout_at(deadline, events.recv()).await {
                Ok(Some(event)) => controller.handle(event),
                _ => panic!("timed out; the log:\n{}", log(controller)),
            }
        }
    }

    fn log(controller: &Controller) -> String {
        controller.log.iter().map(|entry| entry.text.as_str()).collect::<Vec<_>>().join("\n")
    }

    #[tokio::test]
    async fn targets_lint_one_after_another_their_findings_kept_and_a_setup_error_named() {
        let temp = TempDir::new("lint-run");
        let (mut controller, mut events) = controller(&temp);

        controller.run_lint(&["eslint:portal".into(), "eslint:broken".into()], How::default());
        run_until(&mut controller, &mut events).await;

        let said = log(&controller);
        let portal = &controller.lint_results()["eslint:portal"];
        assert_eq!(portal.status, Status::Failed, "{said}");
        assert_eq!((portal.count(Level::Error), portal.count(Level::Warning), portal.fixable()), (1, 1, 1));
        assert!(portal.findings[0].file.ends_with("portal/src/app.ts"), "{}", portal.findings[0].file);
        let broken = &controller.lint_results()["eslint:broken"];
        assert_eq!(broken.status, Status::SetupError);
        assert_eq!(broken.setup_errors[0].kind, lint::SetupKind::PluginMissing);
        assert!(said.contains("✗ Lint: portal - 1 error · 1 warning · 1 fixable"), "{said}");
        assert!(
            said.contains("✗ Lint: broken can't lint - the ESLint plugin \"eslint-plugin-unused-imports\""),
            "{said}"
        );
        assert!(said.contains("▸ Lint finished in") && said.contains("· 2 projects ·"), "{said}");
        assert_eq!(controller.lint_run_id(), portal.run);
        assert_eq!(lint::load(&controller.own_dir).len(), 2, "kept");
    }

    #[tokio::test]
    async fn linting_some_files_replaces_their_findings_and_keeps_the_rest_of_the_last_run() {
        let temp = TempDir::new("lint-files");
        let (mut controller, mut events) = controller(&temp);
        controller.run_lint(&["eslint:portal".into()], How::default());
        run_until(&mut controller, &mut events).await;
        let app = controller.lint_results()["eslint:portal"].findings[0].file.clone();
        let other = app.replace("app.ts", "other.ts");

        let files = BTreeMap::from([("eslint:portal".to_string(), vec![other.clone()])]);
        controller.run_lint_files(files, How::default());
        run_until(&mut controller, &mut events).await;

        let said = log(&controller);
        assert!(said.contains("▸ Lint: portal (1 file)"), "{said}");
        let portal = &controller.lint_results()["eslint:portal"];
        let rules: Vec<&str> = portal.findings.iter().map(Finding::rule_name).collect();
        assert_eq!(rules, ["no-unused-vars", "no-console", "no-debugger"], "app.ts's kept, other.ts's added");
        assert_eq!(portal.notes, ["linted 1 file; the rest is from the run before"]);

        let files = BTreeMap::from([("eslint:portal".to_string(), vec![app])]);
        controller.run_lint_files(files, How::default());
        run_until(&mut controller, &mut events).await;
        let rules: Vec<&str> =
            controller.lint_results()["eslint:portal"].findings.iter().map(Finding::rule_name).collect();
        assert_eq!(rules, ["no-debugger", "no-debugger"], "app.ts's replaced by what it has now");
    }

    #[tokio::test]
    async fn a_cached_nx_run_without_its_results_lints_again_without_the_cache() {
        let temp = TempDir::new("lint-cached");
        let (mut controller, mut events) = controller(&temp);

        controller.run_lint(&["nx:spa:cached".into()], How::default());
        run_until(&mut controller, &mut events).await;

        let said = log(&controller);
        assert!(said.contains("cached came from Nx's cache without its results - linting it again"), "{said}");
        assert_eq!(controller.lint_results()["nx:spa:cached"].count(Level::Error), 1, "{said}");
    }

    #[tokio::test]
    async fn a_run_that_suppresses_writes_eslints_file_and_one_that_prunes_drops_what_is_gone() {
        let temp = TempDir::new("lint-suppress");
        let (mut controller, mut events) = controller(&temp);
        let keys = ["eslint:portal".to_string()];
        write(temp.join("portal").join("src").join("app.ts"), "");
        let kept = temp.join("portal").join("eslint-suppressions.json");
        let how = |baseline: Baseline| How { baseline: Some(baseline), ..How::default() };

        controller.run_lint(&keys, how(Baseline::All));
        run_until(&mut controller, &mut events).await;
        let said = log(&controller);
        let written = std::fs::read_to_string(&kept).unwrap();
        assert!(written.contains("\"src/app.ts\"") && written.contains("no-unused-vars"), "{written}");
        assert!(!written.contains("no-console"), "a warning is never suppressed: {written}");
        let portal = &controller.lint_results()["eslint:portal"];
        assert_eq!((portal.status, portal.count(Level::Error), portal.suppressed()), (Status::Passed, 0, 1), "{said}");
        assert!(said.contains("1 error suppressed in"), "{said}");
        assert!(said.contains("Lint: portal - 1 warning · 1 suppressed"), "{said}");

        let more = written.replace("\"count\": 1", "\"count\": 3");
        write(
            &kept,
            &more.replace("\"src/app.ts\"", "\"src/gone.ts\": { \"no-var\": { \"count\": 4 } }, \"src/app.ts\""),
        );
        controller.run_lint(&keys, How::default());
        run_until(&mut controller, &mut events).await;
        let notes = &controller.lint_results()["eslint:portal"].notes;
        assert_eq!(notes, &["2 suppressions no longer needed - prune them"]);
        controller.run_lint(&keys, how(Baseline::Prune));
        run_until(&mut controller, &mut events).await;
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), written, "back to what's there: {}", log(&controller));
        assert!(log(&controller).contains("6 suppressions dropped from"), "{}", log(&controller));
    }

    #[tokio::test]
    async fn a_fix_says_what_it_changed_and_a_broken_suppressions_file_is_left_alone() {
        let temp = TempDir::new("lint-fix");
        let (mut controller, mut events) = controller(&temp);
        let kept = temp.join("portal").join("eslint-suppressions.json");
        write(&kept, "{ oops");

        let how = How { fix: true, baseline: Some(Baseline::All), ..How::default() };
        controller.run_lint(&["eslint:portal".into()], how);
        run_until(&mut controller, &mut events).await;

        let said = log(&controller);
        let portal = &controller.lint_results()["eslint:portal"];
        assert_eq!(portal.fixed.len(), 1, "{said}");
        assert_eq!(portal.notes[0], "--fix changed 1 file");
        assert!(portal.notes[1].starts_with("eslint-suppressions.json couldn't be read"), "{:?}", portal.notes);
        assert!(said.contains("▸ Lint --fix: portal") && said.contains("· 1 file fixed"), "{said}");
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "{ oops", "not written over");
    }

    #[tokio::test]
    async fn a_target_without_packages_lands_as_its_setup_error_without_running() {
        let temp = TempDir::new("lint-packages");
        let (mut controller, _events) = controller(&temp);
        std::fs::remove_dir_all(temp.join("portal").join("node_modules")).unwrap();

        controller.run_lint(&["eslint:portal".into()], How::default());

        assert!(!controller.lint_active(), "nothing ran");
        assert_eq!(controller.lint_results()["eslint:portal"].setup_errors[0].kind, lint::SetupKind::PackagesMissing);
    }
}
