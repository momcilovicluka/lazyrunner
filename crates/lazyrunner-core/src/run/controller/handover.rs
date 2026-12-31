//! A handover between two lazyrunners on the same project (Windows): the running one lets go of its apps without
//! stopping them and writes what the next one needs into a file; the next one, started with the apps' handles,
//! takes them over - same processes, same ports, their output and state carried on. After an update the new version
//! takes over this way, and so does reloading the project profile (only apps whose command changed start again).
//!
//! In two steps on the running side: `release_running` stops this lazyrunner's readers (the output they had read
//! still arrives as events, which the caller handles), then `write_handover` writes the file with everything shown.

use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::installed_seq::HandedSeq;
use super::{Controller, LogEntry};
use crate::changelog;
use crate::output::Hue;
use crate::run::Tag;
use crate::run::app::Status;
use crate::run::child::{self, Child, Handles, Released};

/// The handover file's format; a lazyrunner reads this version and older ones (fields it doesn't find are empty).
pub const HANDOVER_VERSION: u32 = 1;
/// Lines of each column the next lazyrunner shows again.
const LINES_KEPT: usize = 500;
/// Entries of the panel's log it shows again.
const LOG_KEPT: usize = 50;
/// Carried-over lines count as old (no fade-in).
const AGED: Duration = Duration::from_secs(10);

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Handover {
    pub version: u32,
    /// The version of lazyrunner that handed over.
    pub from: String,
    /// Its process: a lazyrunner that didn't start it copies the apps' handles out of it (a pull handover, #36).
    pub pid: u32,
    pub project: String,
    pub root: String,
    pub apps: Vec<HandedApp>,
    /// Apps that were running but couldn't be handed over (they stopped): the next lazyrunner starts them again.
    pub restart: Vec<String>,
    pub log: Vec<(String, String, Hue)>,
    /// The WSL distro whose Docker runs the compose apps.
    pub wsl_docker: Option<String>,
    /// The installed Seq, while it runs.
    pub seq: Option<HandedSeq>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HandedApp {
    pub key: String,
    /// What the app ran (a fingerprint of its command): another command is started again, not taken over.
    pub command: String,
    pub handles: Handles,
    pub generation: u64,
    pub running_for_ms: u64,
    pub started_wall_ms: Option<u64>,
    pub up: bool,
    pub up_after: Option<f64>,
    pub script: Option<String>,
    pub label: Option<String>,
    pub errors: u64,
    pub warnings: u64,
    pub requests: u64,
    pub lines: Vec<(String, Option<Hue>)>,
}

/// The running apps released by `release_running`, for `write_handover`.
pub struct Releasing {
    apps: Vec<(usize, Released)>,
    restart: Vec<String>,
}

/// A handover on its way: the file for the next lazyrunner, every handle value it inherits (also given on its
/// command line, so it can close them if the file is unreadable), and the released apps (by their index), whose
/// handles stay open in this process until it has started - or taken them over - or this one takes them back.
pub struct Passed {
    pub file: PathBuf,
    pub handles: Vec<u64>,
    released: Vec<(usize, Released)>,
    seq: Option<HandedSeq>,
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// Reads a handover file and deletes it (it holds handles meant for one lazyrunner, once).
pub fn read(path: &Path) -> Result<Handover, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("couldn't read {} - {error}", path.display()));
    let _ = std::fs::remove_file(path);
    let handover: Handover =
        serde_json::from_str(&text?).map_err(|error| format!("the handover file is broken - {error}"))?;
    if handover.version > HANDOVER_VERSION {
        return Err(format!("it comes from a newer lazyrunner (v{}), which this one can't read", handover.from));
    }
    Ok(handover)
}

/// The handover with its apps' handles copied into this process out of the lazyrunner that wrote it (a pull
/// handover, #36), each checked as `Child::adopt` checks it: all of them, or none (the copies made are closed again,
/// and the apps run on there untouched).
pub fn pull(mut handover: Handover) -> Result<Handover, String> {
    let mut pulled: Vec<Handles> = Vec::new();
    for app in &handover.apps {
        match child::pull_handles(handover.pid, &app.handles) {
            Ok(handles) => pulled.push(handles),
            Err(error) => {
                for made in &pulled {
                    // SAFETY: copies made in this process just above, owned by nothing else.
                    unsafe { child::close_inherited(&made.values()) };
                }
                return Err(format!("couldn't take {} over - {error}", app.key));
            }
        }
    }
    for (app, handles) in handover.apps.iter_mut().zip(pulled) {
        app.handles = handles;
    }
    Ok(handover)
}

impl Controller {
    /// Why the apps can't be handed over right now, if they can't: a build, npm ci or tests would be cut off.
    pub fn handover_blocked(&self) -> Option<String> {
        if self.building.is_some() || !self.build_queue.is_empty() {
            return Some("a build is running".into());
        }
        if let Some(job) = &self.npm_ci {
            return Some(format!("{} is running", job.what));
        }
        if !self.migration_jobs.is_empty() {
            return Some("dotnet ef is running".into());
        }
        if !self.held.is_empty() {
            return Some(format!("{} waits to start", self.names(&self.held_keys())));
        }
        if self.installed_is_busy() {
            return Some("Seq's service is starting".into());
        }
        if self.start_waits_for_engine() {
            return Some("a start is waiting for the container engine".into());
        }
        self.tests_active().then(|| "tests are running".into())
    }

    /// A fingerprint of what an app runs here (its command, folder and label): another one means it changed.
    fn command_of(&self, index: usize) -> String {
        let command = self
            .commands
            .server(&self.root, &self.apps[index], &self.apps)
            .map(|command| {
                format!("{:?}|{:?}|{:?}|{}", command.spec.program, command.spec.args, command.spec.dir, command.label)
            })
            // Not Docker's own `docker`: what the profile says it runs.
            .unwrap_or_else(|_| {
                format!("{:?}", self.apps[index].command().map(|command| (&command.run, &command.cwd)))
            });
        // The built-in services run what their file says, whatever the command.
        let file = crate::profile::services::file_of(&self.project.id, &self.apps[index]).unwrap_or_default();
        Sha256::digest(format!("{command}{file}").as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Step one: lets go of the running apps without stopping them (this lazyrunner stops reading their output).
    /// An app whose process has just exited is left as it is: its exit is on its way.
    pub fn release_running(&mut self) -> Result<Releasing, String> {
        if let Some(why) = self.handover_blocked() {
            return Err(why);
        }
        let mut apps = Vec::new();
        let mut restart = Vec::new();
        for index in 0..self.states.len() {
            let state = &mut self.states[index];
            if !state.is_running() || state.child.as_ref().is_none_or(Child::has_exited) {
                continue;
            }
            match state.child.take().map(Child::release) {
                Some(Ok(released)) => apps.push((index, released)),
                _ => restart.push(state.key.clone()), // couldn't be released: it stopped with its Child
            }
        }
        Ok(Releasing { apps, restart })
    }

    /// Step two, once the output read before step one is in: writes the handover file.
    pub fn write_handover(&mut self, releasing: Releasing) -> Result<Passed, String> {
        let now = (self.now)();
        self.save_memory_curves(); // before the next one reads them: the runs go on there
        let mut apps = Vec::new();
        let mut released = Vec::new();
        for (index, done) in releasing.apps {
            let command = self.command_of(index);
            let state = &mut self.states[index];
            state.flush_log();
            let mut lines: Vec<(String, Option<Hue>)> =
                state.output.newest_first(0).take(LINES_KEPT).map(|line| (line.text.clone(), line.hue)).collect();
            lines.reverse();
            apps.push(HandedApp {
                key: state.key.clone(),
                command,
                handles: done.handles,
                generation: state.generation,
                running_for_ms: state.started_at.map_or(0, |started| millis(now.saturating_duration_since(started))),
                started_wall_ms: state.started_wall.and_then(|wall| wall.duration_since(UNIX_EPOCH).ok()).map(millis),
                up: state.is_up(),
                up_after: state.up_after,
                script: state.script.clone(),
                label: state.label.clone(),
                errors: state.errors,
                warnings: state.warnings,
                requests: state.requests,
                lines,
            });
            state.status = Status::Stopped;
            released.push((index, done));
        }
        let log = self
            .log
            .iter()
            .rev()
            .take(LOG_KEPT)
            .rev()
            .map(|entry| (entry.time.clone(), entry.text.clone(), entry.hue))
            .collect();
        let handles = apps.iter().flat_map(|app| app.handles.values()).collect();
        let seq = self.hand_installed_over();
        let handover = Handover {
            version: HANDOVER_VERSION,
            from: changelog::VERSION.to_string(),
            pid: std::process::id(),
            wsl_docker: self.wsl_engine(),
            seq,
            project: self.project.id.clone(),
            root: self.root.display().to_string(),
            apps,
            restart: releasing.restart,
            log,
        };
        let file = self.state_dir.join(format!("handover-{}.json", std::process::id()));
        let text = serde_json::to_string(&handover).map_err(|error| error.to_string())?;
        std::fs::write(&file, text).map_err(|error| format!("couldn't write {} - {error}", file.display()))?;
        Ok(Passed { file, handles, released, seq })
    }

    /// Takes back the apps it handed over when nobody took them (a takeover that failed, #36): it reads their output
    /// again, and they never stopped. One that can't be taken back stops; U starts it again.
    pub fn take_back(&mut self, passed: Passed, why: &str) {
        let _ = std::fs::remove_file(&passed.file);
        for (index, released) in passed.released {
            let state = &mut self.states[index];
            let tag = Tag::App { key: state.key.clone(), generation: state.generation };
            match released.take_back(tag, self.events.clone()) {
                Ok(child) => {
                    state.child = Some(child);
                    state.status = Status::Running;
                }
                Err(error) => {
                    let name = self.apps[index].name.clone();
                    self.add_log(format!("✗ Couldn't take {name} back ({error}) - it stopped"), Hue::Red);
                }
            }
        }
        if let Some(seq) = passed.seq {
            self.take_installed_over(seq);
        }
        self.update_metric_roots();
        self.add_log(format!("Not taken over ({why}) - the apps run on here"), Hue::Yellow);
    }

    /// Takes over what the previous lazyrunner handed over. Returns the apps to start again: the ones whose command
    /// changed (or that couldn't be taken over), which were running.
    ///
    /// # Safety
    /// The handover's handles must be ones this process inherited for it, owned by nothing else in it.
    pub unsafe fn take_over(&mut self, handover: Handover) -> Vec<String> {
        let now = (self.now)();
        let mut restart = handover.restart.clone();
        self.take_over_engine(handover.wsl_docker.clone());
        if let Some(seq) = handover.seq {
            self.take_installed_over(seq);
        }
        let mut taken = Vec::new();
        let logs = self.own_dir.join(super::own_state::LOGS);
        for app in handover.apps {
            let Some(index) = self.index(&app.key) else {
                // SAFETY: the caller's contract. Gone from the profile: it stops.
                unsafe { child::discard(&app.handles, true) };
                if app.key == crate::profile::services::KEY {
                    self.stop_left_services();
                }
                continue;
            };
            let name = self.apps[index].name.clone();
            if !child::handles_match(&app.handles) {
                self.add_log(
                    format!("✗ Couldn't take over {name}: its handles don't match - it stops when lazyrunner quits"),
                    Hue::Red,
                );
                continue;
            }
            if self.command_of(index) != app.command {
                // SAFETY: the caller's contract. It ends without events, before it starts again.
                unsafe { child::discard(&app.handles, true) };
                if crate::profile::services::is_theirs(&self.apps[index]) {
                    self.stop_left_services();
                }
                self.states[index].generation = app.generation; // the new run's events can't be mistaken for its
                self.add_log(format!("{name} changed - starting it again"), Hue::Cyan);
                restart.push(app.key);
                continue;
            }
            let tag = Tag::App { key: app.key.clone(), generation: app.generation };
            // SAFETY: the caller's contract; checked above.
            let child = match unsafe { Child::adopt(app.handles, tag, self.events.clone()) } {
                Ok(child) => child,
                Err(error) => {
                    // Past its checks adopt owns the handles: it closed them, so the app stopped.
                    self.states[index].generation = app.generation;
                    self.add_log(format!("✗ Couldn't take over {name}: {error} - starting it again"), Hue::Yellow);
                    restart.push(app.key);
                    continue;
                }
            };
            let state = &mut self.states[index];
            let aged = now.checked_sub(AGED).unwrap_or(now);
            for (text, hue) in &app.lines {
                state.output.push_hued(text, *hue, aged);
            }
            state.find_run_start();
            state.resume_log(&logs);
            state.generation = app.generation;
            state.child = Some(child);
            state.status = Status::Running;
            state.started_at = Some(now.checked_sub(Duration::from_millis(app.running_for_ms)).unwrap_or(now));
            state.started_wall = app.started_wall_ms.map(|ms| UNIX_EPOCH + Duration::from_millis(ms));
            state.up_generation = app.up.then_some(app.generation);
            state.up_after = app.up_after;
            state.script = app.script;
            state.label = app.label;
            state.errors = app.errors;
            state.warnings = app.warnings;
            state.requests = app.requests;
            if !app.up {
                self.ready_pending.push(app.key.clone());
                self.action_started.get_or_insert(now);
            }
            taken.push(app.key);
        }
        for (time, text, hue) in handover.log.into_iter().rev() {
            self.log.push_front(LogEntry { time, text, hue, task: None });
        }
        self.update_metric_roots();
        if !taken.is_empty() {
            let names = self.names(&taken);
            let from = if handover.from == changelog::VERSION {
                "the previous lazyrunner".to_string()
            } else {
                format!("v{}", handover.from)
            };
            self.add_log(format!("Took over {names} from {from} - they kept running"), Hue::Green);
        }
        restart
    }
}
