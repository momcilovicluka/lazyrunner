//! A command app's tests as a suite (#91): found by what its `"tests"` looks for in its folder, run by its command,
//! and read from the files that writes or from what it prints. Python, Go, Rust and Java are data here (their
//! presets), so another language is too, as long as its results are in one of the formats there are.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Result;
use regex::Regex;

use super::child::Spec;
use super::held_program::{OwnTarget, TARGET_VARIABLE};
use super::suites::{Runner, Suite, walk_until};
use super::test_results::Report;
use super::test_results::go::{Printed, printed, read_go_json};
use super::test_results::junit::read_junit_files;
use super::test_results::libtest::read_libtest;
use super::watcher::{Sources, glob_pattern};
use super::{jvm_builds, picked, result_places, tools};
use crate::apptypes;
use crate::profile::tested::{Format, RESULTS_PLACEHOLDER, TESTS_PLACEHOLDER, Tests};
use crate::profile::{App, Command, preset};

/// The extension of the results files in a folder of them, and of lazyrunner's own.
pub const RESULTS_EXTENSION: &str = "xml";
/// How a suite's key starts without a language.
const NO_LANGUAGE: &str = "command";
/// The words of a command that name its tool, at most (`uv run pytest`).
const TOOL_WORDS: usize = 3;
/// How a word starts that only empties a build's folder first (`cleanTest`), which doesn't name what runs the tests.
const CLEANS: &str = "clean";
/// How the results files of a build of modules start, one for each class: other files are beside them.
const CLASS_FILE: &str = "TEST-";
/// The code of a build's modules, each in its own folder, beside what the app's own `watch` names.
const MODULES_CODE: [&str; 4] = ["**/src/**", "**/pom.xml", "**/*.gradle", "**/*.gradle.kts"];
/// python's option before the module it runs.
const MODULE: &str = "-m";

/// How a command app's tests run, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandTests {
    pub root: PathBuf,
    /// The app's key.
    pub app: String,
    pub language: Option<&'static str>,
    pub command: Command,
    pub tests: Tests,
    /// The folder its tests once had to be built in because its app ran.
    pub own_target: Option<OwnTarget>,
}

/// When each of a run's results files was last written before it: what's still as it was then isn't this run's.
pub type Before = HashMap<PathBuf, SystemTime>;

impl CommandTests {
    pub fn of(root: &Path, app: &App) -> Option<Self> {
        let command = app.command()?.clone();
        let tests = command.tests.clone()?;
        let language = apptypes::language(app);
        Some(Self { root: root.to_path_buf(), app: app.key.clone(), language, command, tests, own_target: None })
    }

    pub fn folder(&self) -> PathBuf {
        self.root.join(&self.command.cwd)
    }

    /// Its suite's key: its language and its folder from the root, so it's the same in another worktree.
    pub fn key(&self) -> String {
        let folder = self.command.cwd.replace('\\', "/");
        let folder = if folder.is_empty() { "." } else { folder.as_str() };
        format!("{}:{folder}", self.language.unwrap_or(NO_LANGUAGE))
    }

    /// The target folder of their own this run's tests are built in, when they are.
    fn own_target(&self) -> Option<&OwnTarget> {
        self.own_target.as_ref().filter(|own| own.used)
    }

    /// The same tests as another app's of the same folder.
    fn same_as(&self, other: &Self) -> bool {
        (&self.tests, &self.command.path, &self.command.port)
            == (&other.tests, &other.command.path, &other.command.port)
    }

    /// The tests view's group for it: `Rust · cargo test`, `Python · pytest`.
    pub fn group(&self) -> String {
        let language = self.language.and_then(preset::name).unwrap_or_else(|| "Command".into());
        format!("{language} · {}", self.tool())
    }

    /// What runs them, in a few words.
    fn tool(&self) -> String {
        let run = &self.tests.run;
        if let Some(module) = run.iter().position(|word| word == MODULE).and_then(|at| run.get(at + 1)) {
            return module.clone();
        }
        let program = run.first().and_then(|program| Path::new(program).file_stem()).unwrap_or_default();
        let rest = run.iter().skip(1).take_while(|word| !word.starts_with('-') && !word.contains(['{', '.', '/']));
        [program.to_string_lossy().into_owned()]
            .into_iter()
            .chain(rest.filter(|word| !word.starts_with(CLEANS)).cloned())
            .take(TOOL_WORDS)
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Whether the app has tests: what its `detect` looks for is there, or it looks for nothing.
    fn found(&self) -> bool {
        let Tests { any_file, any_file_contains, .. } = &self.tests;
        (any_file.is_empty() && any_file_contains.is_empty()) || has_any(&self.folder(), any_file, any_file_contains)
    }

    /// What a save has to be of to be of its code.
    pub fn sources(&self) -> Sources {
        Sources::new(&self.folder(), &self.watched())
    }

    /// The globs of its code: the app's own `watch`, and for a build of modules theirs. None is every file.
    pub fn watched(&self) -> Vec<String> {
        let watch = self.command.watch.iter().cloned();
        if watch.len() == 0 || !self.tests.format.is_of_a_build() {
            return watch.collect();
        }
        watch.chain(MODULES_CODE.map(String::from)).collect()
    }

    /// What asks its command for `names`, when it can be asked for them.
    fn picked(&self, names: &[String]) -> Option<Vec<String>> {
        if self.tests.picked.is_empty() {
            return None;
        }
        let tests = picked::arguments(self.tests.format, names, &self.folder())?;
        let words = self.tests.picked.iter().flat_map(|word| match word.as_str() {
            TESTS_PLACEHOLDER => tests.clone(),
            word => vec![word.replace(TESTS_PLACEHOLDER, &tests.join(","))],
        });
        Some(words.collect())
    }

    /// Why a run of `names` has to be one of all its tests, when it has.
    pub fn runs_whole(&self, names: &[String]) -> Option<String> {
        if names.is_empty() || self.picked(names).is_some() {
            return None;
        }
        Some(if self.tests.picked.is_empty() {
            "its \"tests\" doesn't say how to ask for some (picked)".into()
        } else {
            format!("{} can't be asked for that by name", self.tool())
        })
    }

    /// Its command, for all of its tests or `names`; `results` is the file it's told to write.
    pub fn spec(&self, results: &Path, names: &[String]) -> Result<Spec> {
        let results = results.display().to_string();
        let run = self.tests.run.iter().map(|word| word.replace(RESULTS_PLACEHOLDER, &results));
        let picked = if names.is_empty() { Vec::new() } else { self.picked(names).unwrap_or_default() };
        let words: Vec<String> = run.chain(picked).collect();
        let mut spec = tools::tests_spec(&self.root, &self.command, &self.tests.env, &words)?;
        if let Some(own) = self.own_target() {
            spec.env.push((TARGET_VARIABLE.into(), own.folder().into()));
        }
        Ok(spec)
    }

    /// The files its results are in: where the tool chooses the place, those there; else `file`, lazyrunner's own.
    fn results_files(&self, file: &Path) -> Vec<PathBuf> {
        let places = &self.tests.results;
        if places.is_empty() {
            return vec![file.to_path_buf()];
        }
        let prefix = if self.tests.format.is_of_a_build() { CLASS_FILE } else { "" };
        let mut files: Vec<PathBuf> = places
            .iter()
            .flat_map(|place| match self.own_target() {
                Some(target) => result_places::in_place(target.moved(self.folder().join(place)), prefix),
                None => result_places::files(&self.folder(), place, prefix),
            })
            .collect();
        files.sort();
        files.dedup();
        files
    }

    /// The results files as they are before a run.
    pub fn before(&self, file: &Path) -> Before {
        self.results_files(file).into_iter().filter_map(|path| Some((path.clone(), written(&path)?))).collect()
    }

    /// The results of the run that printed `lines` and told to write `file`: only what it wrote itself. `Ok(None)`:
    /// it wrote nothing.
    pub fn read(&self, file: &Path, before: &Before, lines: &[String]) -> Result<Option<Report>, String> {
        match self.tests.format {
            Format::GoJson => return read_go_json(&lines.join("\n")).map(Some),
            Format::Libtest => return read_libtest(&lines.join("\n")).map(Some),
            Format::Junit | Format::Surefire | Format::Gradle => {}
        }
        let fresh = |path: &PathBuf| written(path).is_some_and(|at| before.get(path) != Some(&at));
        let mut texts = Vec::new();
        for path in self.results_files(file).into_iter().filter(fresh) {
            let text =
                std::fs::read_to_string(&path).map_err(|error| format!("can't read {} ({error})", path.display()))?;
            let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            texts.push((name, text));
        }
        if texts.is_empty() {
            return Ok(None);
        }
        let report = read_junit_files(texts.iter().map(|(name, text)| (name.as_str(), text.as_str())))?;
        let broke_off = report.broke_off.or_else(|| jvm_builds::cut_short(self.tests.format, lines));
        Ok(Some(Report { broke_off, ..report }))
    }

    /// Why a run that printed `lines` left no results, when its tool says.
    pub fn why_none(&self, lines: &[String]) -> Option<String> {
        jvm_builds::why(self.tests.format, lines)
    }

    /// Whether a run that failed only had modules without any of the tests it was asked for.
    pub fn only_none_asked(&self, lines: &[String]) -> bool {
        jvm_builds::only_none_asked(self.tests.format, lines)
    }

    /// What to say of a run without results that had none to write, as nothing changed since the last one.
    pub fn unchanged(&self, lines: &[String]) -> Option<String> {
        jvm_builds::unchanged(self.tests.format, lines)
    }
}

/// Whether a folder has one of `files` (globs), or a file whose glob is in `says` with one of its texts in it.
pub(super) fn has_any(folder: &Path, files: &[String], says: &[(String, Vec<String>)]) -> bool {
    let files: Vec<Regex> = files.iter().filter_map(|glob| glob_pattern(glob)).collect();
    let says: Vec<(Regex, &Vec<String>)> =
        says.iter().filter_map(|(glob, texts)| Some((glob_pattern(glob)?, texts))).collect();
    let mut found = false;
    walk_until(folder, Sources::enters, |path| {
        let relative = path.strip_prefix(folder).unwrap_or(path).to_string_lossy().replace('\\', "/");
        found = files.iter().any(|pattern| pattern.is_match(&relative))
            || says.iter().any(|(pattern, texts)| pattern.is_match(&relative) && says_one(path, texts));
        found
    });
    found
}

/// Whether the file has one of these texts.
fn says_one(path: &Path, texts: &[String]) -> bool {
    std::fs::read_to_string(path).is_ok_and(|content| texts.iter().any(|text| content.contains(text.as_str())))
}

fn written(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

/// The suites of the command apps that have tests, one for each folder and way to run them.
pub fn suites(root: &Path, apps: &[App]) -> Vec<Suite> {
    let mut found: Vec<Suite> = Vec::new();
    for app in apps {
        let Some(tests) = CommandTests::of(root, app) else { continue };
        let mut key = tests.key();
        let known = found.iter().find(|suite| suite.key == key).and_then(|suite| suite.runner.command());
        match known {
            Some(known) if known.same_as(&tests) => continue,
            Some(_) => key = format!("{key}:{}", app.key),
            None => {}
        }
        if tests.found() {
            found.push(Suite::new(key, app.name.clone(), Runner::Command(Box::new(tests))));
        }
    }
    found
}

/// What a line of a running suite's output is to the tests view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// A test finished: shown when it didn't pass.
    Test { shown: Option<String> },
    /// A class of them did: shown when one didn't pass.
    Tests { count: usize, shown: Option<String> },
    /// Worth showing.
    Said(String),
    /// A passed test's own noise, or a runner's.
    Noise,
}

/// What a line `format`'s tool printed says.
pub fn line(format: Format, text: &str) -> Line {
    match format {
        Format::Junit => pytest_line(text),
        Format::GoJson => go_line(text),
        Format::Libtest => libtest_line(text),
        Format::Surefire | Format::Gradle => jvm_builds::line(text),
    }
}

/// `test cart::tests::adds ... ok`.
fn libtest_line(text: &str) -> Line {
    const RESULT: &str = " ... ";
    const RUNNING: &str = "running ";
    let result = text.strip_prefix("test ").and_then(|rest| rest.rsplit_once(RESULT)).map(|(_, result)| result);
    match result {
        Some(result) if result.starts_with("ok") => Line::Test { shown: None },
        Some(result) if ["FAILED", "ignored"].iter().any(|word| result.starts_with(word)) => {
            Line::Test { shown: Some(text.to_string()) }
        }
        _ if text.starts_with(RUNNING) => Line::Noise,
        _ => said(text),
    }
}

/// `tests/test_cart.py::test_adds PASSED [ 50%]` (`-v`), and `[gw0] [ 50%] PASSED tests/…` where several run at once -
/// not a line of its summary, which starts with the word. Another tool's lines are only shown.
fn pytest_line(text: &str) -> Line {
    const FINISHED: [&str; 6] = ["PASSED", "FAILED", "SKIPPED", "ERROR", "XFAIL", "XPASS"];
    let mut words = text.split_whitespace();
    let summary = words.next().is_none_or(|first| FINISHED.contains(&first));
    let result = words.find(|word| FINISHED.contains(word)).filter(|_| !summary && text.contains("::"));
    match result {
        Some("PASSED") => Line::Test { shown: None },
        Some(_) => Line::Test { shown: Some(text.to_string()) },
        None => said(text),
    }
}

/// An event of `go test -json`: a test's end, or what it printed without what every test prints.
fn go_line(text: &str) -> Line {
    const NOISE: [&str; 6] = ["=== RUN", "=== PAUSE", "=== CONT", "=== NAME", "--- PASS", "PASS"];
    match printed(text) {
        Printed::Finished => Line::Test { shown: None },
        Printed::Output(output) if NOISE.iter().any(|start| output.trim_start().starts_with(start)) => Line::Noise,
        Printed::Output(output) => said(output.trim_end()),
        Printed::Other => Line::Noise,
        Printed::Not => said(text),
    }
}

fn said(text: &str) -> Line {
    if text.trim().is_empty() { Line::Noise } else { Line::Said(text.to_string()) }
}

/// A line as a person reads it in the suite's log: what a Go event printed, not the event.
pub fn readable(format: Format, text: &str) -> Option<String> {
    if format != Format::GoJson {
        return Some(text.to_string());
    }
    match printed(text) {
        Printed::Output(output) => Some(output.trim_end().to_string()),
        Printed::Finished | Printed::Other => None,
        Printed::Not => Some(text.to_string()),
    }
}

#[cfg(test)]
#[path = "command_suite_tests.rs"]
pub(super) mod tests;
