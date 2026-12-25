//! A Rust or Java build's output, read into its map (#95) as it arrives:
//!
//! - cargo's `Compiling` line is when it starts on a crate, its `compiler-artifact` message when a part of one is done
//!   (`fresh`: it was already);
//! - lazyrunner's script has Gradle say each finished task, and when it ran;
//! - Maven says which module it starts, and so that the one before is done.
//!
//! What can't be read, or never came, leaves no map: a build must not look finished because a line was missed.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

use super::build_map::{BuildRun, ProjectRun, Tool};
use super::code::Built;
use super::code::same;

/// How each of cargo's messages starts, and those that only say how far it is: they aren't shown.
const MESSAGE: &str = r#"{"reason":"#;
const ARTIFACT: &str = "compiler-artifact";
const FINISHED: &str = "build-finished";
const PROGRESS: [&str; 3] = [ARTIFACT, "build-script-executed", FINISHED];
/// How an artifact's message ends: a very long one arrives in pieces.
const MESSAGE_ENDS: [&str; 2] = [r#","fresh":false}"#, r#","fresh":true}"#];
/// How an artifact of a crate from elsewhere is named (`registry+https://…`).
const ELSEWHERE: [&str; 2] = [r#""package_id":"registry+"#, r#""package_id":"git+"#];
const BUILD_SCRIPT: &str = "custom-build";
const PROGRAM: &str = "bin";
/// What lazyrunner's script for Gradle starts each of its lines with.
const TASK: &str = "lazyrunner-task ";
/// The task a preset's Gradle build asks each module for: a module is done with it.
const LAST_TASK: &str = "classes";
/// How the tasks that need the other modules' classes start: `compileJava`, `compileKotlin`.
const COMPILES: &str = "compile";
const MAVEN_INFO: &str = "[INFO]";
const MAVEN_SUCCESS: &str = "BUILD SUCCESS";
const MAVEN_SUMMARY: &str = "Reactor Summary";
/// Maven builds several modules at a time then, and doesn't say when one is done.
const MAVEN_THREADS: &str = "implementation with a thread count of";
const MILLISECONDS: f64 = 1000.0;

fn pattern(regex: &str) -> Regex {
    Regex::new(regex).expect("a valid pattern")
}

#[derive(Deserialize)]
struct Message {
    reason: String,
    #[serde(default)]
    manifest_path: PathBuf,
    #[serde(default)]
    target: Target,
    #[serde(default)]
    fresh: bool,
}

#[derive(Default, Deserialize)]
struct Target {
    #[serde(default)]
    kind: Vec<String>,
}

/// A finished task: its path (`:core:compileJava`), how long it took and how long ago it was done, in milliseconds.
#[derive(Deserialize)]
struct Task {
    task: String,
    took: f64,
    ago: f64,
    result: TaskResult,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum TaskResult {
    Worked,
    /// Up to date, from a cache, or with nothing to do.
    Unchanged,
    Failed,
}

/// What a build said of one project so far.
#[derive(Clone, Default)]
struct Told {
    is_named: bool,
    /// It had something to compile.
    has_worked: bool,
    /// The last of its parts is done.
    is_whole: bool,
    /// A task of it that needs the modules it depends on was done.
    has_compiled: bool,
    last: f64,
}

pub struct Reader {
    tool: Tool,
    is_ours: bool,
    projects: Vec<Built>,
    told: Vec<Told>,
    /// The module Maven is at.
    current: Option<usize>,
    /// Something of the build's couldn't be read.
    is_unreadable: bool,
    /// The build said that it's done, and well.
    has_ended_well: bool,
}

impl Reader {
    pub fn new(tool: Tool, is_ours: bool, projects: Vec<Built>) -> Self {
        let told = vec![Told::default(); projects.len()];
        Self { tool, is_ours, projects, told, current: None, is_unreadable: false, has_ended_well: false }
    }

    /// The map of the build, starting: every project waits.
    pub fn run(&self, key: &str, app: &str) -> BuildRun {
        let projects = self.projects.iter().map(|project| ProjectRun {
            name: project.name.clone(),
            path: project.file.clone(),
            references: project.references.clone(),
            ..ProjectRun::default()
        });
        BuildRun::of(key, app, self.tool, projects.collect())
    }

    /// Whether lazyrunner had the build say more: then it should have a map.
    pub fn is_ours(&self) -> bool {
        self.is_ours
    }

    /// Reads a line, `seconds` into the build. True for one that's only for the map: it isn't shown.
    pub fn line(&mut self, run: &mut BuildRun, text: &str, seconds: f64) -> bool {
        match self.tool {
            Tool::Dotnet => false,
            Tool::Cargo => self.cargo(run, text, seconds),
            Tool::Maven => self.maven(run, text, seconds),
            Tool::Gradle => self.gradle(run, text, seconds),
        }
    }

    /// The build is over. False when it said too little for a map.
    pub fn finish(mut self, run: &mut BuildRun, seconds: f64, is_ok: bool) -> bool {
        let says_when_done = matches!(self.tool, Tool::Cargo | Tool::Maven);
        let has_missed = self.is_unreadable || (is_ok && says_when_done && !self.has_ended_well);
        if has_missed || !self.told.iter().any(|told| told.is_named) {
            return false;
        }
        if is_ok {
            self.told.iter_mut().filter(|told| told.is_named).for_each(|told| told.is_whole = true);
            self.settle(run);
            // What the build never named isn't in it.
            run.keep(|at| self.told[at].is_named);
        }
        for project in run.projects.iter_mut().filter(|project| project.failed) {
            project.done_at = None;
        }
        run.finish(seconds, is_ok);
        true
    }

    /// The projects that are done, by what was said of each.
    fn settle(&self, run: &mut BuildRun) {
        for (told, project) in self.told.iter().zip(&mut run.projects) {
            if told.is_named && told.is_whole {
                (project.done_at, project.is_up_to_date) = (Some(told.last), !told.has_worked);
            }
        }
    }

    fn fail(&self, run: &mut BuildRun, is_it: impl Fn(&Built) -> bool) {
        if let Some(at) = self.projects.iter().position(is_it) {
            run.projects[at].failed = true;
        }
    }

    fn cargo(&mut self, run: &mut BuildRun, text: &str, seconds: f64) -> bool {
        static COMPILING: LazyLock<Regex> =
            LazyLock::new(|| pattern(r"^\s*Compiling \S+ v\S+ (?:\(proc-macro\) )?\((?P<folder>.+)\)\s*$"));
        static FAILED: LazyLock<Regex> = LazyLock::new(|| {
            pattern(r"^error: (?:could not compile|failed to run custom build command for) `(?P<name>[^\s`]+)")
        });
        if text.starts_with(MESSAGE) {
            return self.message(run, text, seconds);
        }
        if MESSAGE_ENDS.iter().any(|end| text.ends_with(end)) {
            return true;
        }
        if let Some(found) = COMPILING.captures(text) {
            let folder = same(Path::new(&found["folder"]));
            let at = self.projects.iter().position(|own| own.file.parent().is_some_and(|own| same(own) == folder));
            if let Some(at) = at {
                (self.told[at].is_named, self.told[at].has_worked) = (true, true);
                run.projects[at].started_at.get_or_insert(seconds);
            }
        } else if let Some(found) = FAILED.captures(text) {
            self.fail(run, |own| own.id == found["name"]);
        }
        false
    }

    /// One of cargo's messages: a part of a crate is done, or the build is.
    fn message(&mut self, run: &mut BuildRun, text: &str, seconds: f64) -> bool {
        let Ok(message) = serde_json::from_str::<Message>(text) else {
            // The first piece of a long one: only a crate from elsewhere has that many files and features.
            self.is_unreadable |= !ELSEWHERE.iter().any(|from| text.contains(from));
            return true;
        };
        match message.reason.as_str() {
            FINISHED => self.has_ended_well = text.contains(r#""success":true"#),
            ARTIFACT => {
                let at = self.projects.iter().position(|own| same(&own.file) == same(&message.manifest_path));
                if let Some(at) = at {
                    self.artifact(at, &message, seconds);
                    self.settle(run);
                }
            }
            _ => {}
        }
        PROGRESS.contains(&message.reason.as_str())
    }

    fn artifact(&mut self, at: usize, message: &Message, seconds: f64) {
        let is = |wanted: &str| message.target.kind.iter().any(|kind| kind == wanted);
        let told = &mut self.told[at];
        (told.is_named, told.last) = (true, seconds);
        told.has_worked |= !message.fresh;
        // The crate itself comes after its build script, and its program after what others use of it.
        told.is_whole |= !is(BUILD_SCRIPT) && (is(PROGRAM) || !self.projects[at].has_program);
    }

    fn gradle(&mut self, run: &mut BuildRun, text: &str, seconds: f64) -> bool {
        let Some(said) = text.strip_prefix(TASK) else { return false };
        let Ok(task) = serde_json::from_str::<Task>(said) else {
            self.is_unreadable = true;
            return true;
        };
        let Some((module, name)) = task.task.rsplit_once(':') else { return true };
        let module = if module.is_empty() { ":" } else { module };
        let Some(at) = self.projects.iter().position(|own| own.id == module) else { return true };
        let took = task.took / MILLISECONDS;
        let end = (seconds - task.ago / MILLISECONDS).max(0.0);
        let (told, project) = (&mut self.told[at], &mut run.projects[at]);
        if task.result == TaskResult::Worked && name != LAST_TASK {
            let before = project.started_at.filter(|_| told.has_worked);
            project.started_at = Some(before.unwrap_or(f64::MAX).min((end - took).max(0.0)));
            *project.worked.get_or_insert(0.0) += took;
            (told.has_worked, told.last) = (true, end);
        } else if !told.has_worked {
            project.started_at.get_or_insert((end - took).max(0.0));
            told.last = end;
        }
        told.is_named = true;
        told.has_compiled |= name.starts_with(COMPILES);
        told.is_whole |= name == LAST_TASK;
        project.failed |= task.result == TaskResult::Failed;
        // One that compiled needed all of those it depends on, though their last task may come much later.
        for at in (0..self.projects.len()).filter(|&at| self.told[at].has_compiled).collect::<Vec<_>>() {
            for &needed in &self.projects[at].references {
                self.told[needed].is_whole |= self.told[needed].is_named;
            }
        }
        self.settle(run);
        true
    }

    fn maven(&mut self, run: &mut BuildRun, text: &str, seconds: f64) -> bool {
        static MODULE: LazyLock<Regex> = LazyLock::new(|| pattern(r"-< (?P<id>[^\s:]+:[^\s:]+) >-"));
        static FAILED: LazyLock<Regex> =
            LazyLock::new(|| pattern(r"\[ERROR\] Failed to execute goal .*?\bon project (?P<name>[^\s:]+)"));
        if let Some(found) = MODULE.captures(text) {
            self.end_module(run, seconds);
            let (_, name) = found["id"].split_once(':').unwrap_or_default();
            // A module's group can be one its pom.xml doesn't say.
            let is_it = |own: &Built| own.id == found["id"] || own.id.strip_prefix(':') == Some(name);
            self.current = self.projects.iter().position(is_it);
            if let Some(at) = self.current {
                (self.told[at].is_named, self.told[at].has_worked) = (true, true);
                run.projects[at].started_at = Some(seconds);
            }
        } else if let Some(found) = FAILED.captures(text) {
            self.fail(run, |own| own.id.rsplit(':').next() == Some(&found["name"]));
        } else if text.contains(MAVEN_THREADS) {
            self.is_unreadable = true;
        } else if text.contains(MAVEN_SUMMARY) {
            // The last module ended before this, well or not.
            if let Some(at) = self.current {
                self.told[at].last = seconds;
            }
        } else if text.contains(MAVEN_SUCCESS) {
            self.has_ended_well = true;
            let last = self.current.map(|at| self.told[at].last).filter(|last| *last > 0.0);
            self.end_module(run, last.unwrap_or(seconds));
        }
        self.is_ours && text.starts_with(MAVEN_INFO)
    }

    /// The module Maven was at is done.
    fn end_module(&mut self, run: &mut BuildRun, seconds: f64) {
        let Some(at) = self.current.take() else { return };
        (self.told[at].last, self.told[at].is_whole) = (seconds, true);
        self.settle(run);
    }
}

#[cfg(test)]
#[path = "build_map_reader_tests.rs"]
mod tests;
