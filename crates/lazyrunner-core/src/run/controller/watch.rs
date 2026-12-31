//! Watching what runs: readiness (listening, or a watch build written), unexpected exits, "Ready in", response
//! probes, port snapshots, the branch, code changes, live CPU and memory, and the database label.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::mpsc::UnboundedSender;

use super::{Controller, Probe};
use crate::config::Toggle;
use crate::output::Hue;
use crate::profile::{self, AppKind, Ready, trust};
use crate::run::app::{Status, push_history};
use crate::run::history::Kind;
use crate::run::net::{self, Listening, ProbeResult};
use crate::run::{Event, format_duration, moments, outside, secrets, tools};

const LISTENING_EVERY: Duration = Duration::from_secs(1);
/// A port snapshot that hasn't come back by then never will (its task died): ask again.
const LISTENING_STALL: Duration = Duration::from_secs(10);
/// Said once a snapshot stalls, not again until one comes back.
pub(super) const SNAPSHOT_STALLED: &str = "The port snapshot didn't come back - asking again";
const SLOW_TICK_EVERY: Duration = Duration::from_secs(1);
const DB_LABEL_EVERY: Duration = Duration::from_secs(5);
const PROBE_EVERY: Duration = Duration::from_secs(5);
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
pub(super) const METRICS_EVERY: Duration = Duration::from_secs(2);
/// A branch switch is acted on once the checkout has been quiet this long; a code change likewise.
const BRANCH_SETTLE: Duration = Duration::from_secs(3);
const CODE_SETTLE: Duration = Duration::from_secs(2);
const TIMELINE_WIDTH: usize = 24;
pub(super) const CELEBRATE_FOR: Duration = Duration::from_secs(4);
/// A start that took this long gets a notification when it's ready.
const NOTIFY_READY_AFTER: Duration = Duration::from_secs(20);

/// Saved sources not acted on yet.
#[derive(Debug, Default)]
pub(super) struct CodeChanges {
    count: u64,
    handled: u64,
    last_at: Option<Instant>,
    last_file: Option<PathBuf>,
}

impl CodeChanges {
    pub(super) fn changed(&mut self, path: PathBuf, now: Instant) {
        self.count += 1;
        self.last_at = Some(now);
        self.last_file = Some(path);
    }

    pub(super) fn handled(&mut self) {
        self.handled = self.count;
    }

    /// How many changes have been seen so far.
    pub(super) fn seen(&self) -> u64 {
        self.count
    }

    /// Marks the changes up to `count` as handled (later ones still are not).
    pub(super) fn handled_up_to(&mut self, count: u64) {
        self.handled = self.handled.max(count);
    }
}

/// Samples CPU and memory of each app's process tree in a thread of its own.
pub(super) fn spawn_metrics(roots: Arc<Mutex<Vec<(String, u32)>>>, events: UnboundedSender<Event>) {
    std::thread::spawn(move || {
        let mut sampler = crate::metrics::TreeSampler::new();
        loop {
            std::thread::sleep(METRICS_EVERY);
            let wanted = roots.lock().map(|roots| roots.clone()).unwrap_or_default();
            let samples = if wanted.is_empty() { Vec::new() } else { sampler.sample(&wanted) };
            if events.send(Event::Metrics(samples)).is_err() {
                return;
            }
        }
    });
}

impl Controller {
    /// The process trees to sample.
    pub(super) fn update_metric_roots(&mut self) {
        let pid = |state: &crate::run::app::AppState| {
            let outside = state.external.as_ref().filter(|external| !external.gone).map(|external| external.pid);
            state.child.as_ref().map(|child| child.pid).or(outside)
        };
        let roots: Vec<(String, u32)> =
            self.states.iter().filter_map(|state| Some((state.key.clone(), pid(state)?))).collect();
        if let Ok(mut shared) = self.metric_roots.lock() {
            *shared = roots;
        }
    }

    pub(super) fn metrics(&mut self, samples: Vec<(String, f32, f32)>) {
        let seconds = METRICS_EVERY.as_secs_f32();
        let mut peaks = Vec::new();
        for state in &mut self.states {
            let Some((_, cpu, memory)) = samples.iter().find(|(key, _, _)| *key == state.key) else {
                state.cpu = None;
                continue;
            };
            state.cpu = Some(*cpu);
            state.memory_mb = Some(*memory);
            peaks.extend(state.started_at.map(|run| (state.key.clone(), run, *memory)));
            push_history(&mut state.cpu_history, *cpu);
            push_history(&mut state.memory_history, *memory);
            push_history(&mut state.request_history, state.requests as f32 / seconds);
            state.requests = 0;
        }
        self.note_memory_curves(&peaks);
        for (key, run, memory) in peaks {
            self.note_memory(&key, run, memory);
        }
        let now = (self.now)();
        self.sample_health(now);
    }

    /// A fresh snapshot of the listening ports, in the background (`now`: don't wait for the next second).
    pub(super) fn request_listening(&mut self, now: bool) {
        let at = (self.now)();
        let stalled = self.listening_in_flight
            && self.listening_asked_at.is_some_and(|asked| at.saturating_duration_since(asked) >= LISTENING_STALL);
        if stalled {
            self.listening_in_flight = false;
            if !self.listening_stalled {
                self.listening_stalled = true;
                self.add_log(SNAPSHOT_STALLED, Hue::DarkGray);
            }
        }
        if self.listening_in_flight || (!now && self.listening_due.is_some_and(|due| at < due)) {
            return;
        }
        self.listening_in_flight = true;
        self.listening_asked_at = Some(at);
        self.listening_due = Some(at + LISTENING_EVERY);
        let events = self.events.clone();
        let wanted: Vec<u16> = self.apps.iter().filter_map(|app| self.port(&app.key)).collect();
        let known = self.port_map.known();
        let root = self.root.clone();
        tokio::task::spawn_blocking(move || {
            let mut listening = Listening::now();
            // The port map shows who holds an app's port: their command lines, read once per process.
            let pids: Vec<u32> = wanted
                .iter()
                .filter_map(|port| listening.ports.get(port).map(|owner| owner.pid))
                .filter(|pid| *pid > 4 && !known.contains(pid))
                .collect();
            listening.commands = net::command_lines(&pids);
            listening.from = outside::from_repo(&root, &pids);
            let _ = events.send(Event::Listening(listening));
        });
    }

    /// The timed work: call it a few times a second.
    pub fn tick(&mut self) {
        let now = (self.now)();
        if let Some((only, force_build)) = self.waiting_start.take() {
            self.retrying_start = true;
            self.start(only.as_deref(), force_build); // parks again while the ports are still held
            self.retrying_start = false;
        }
        self.tick_gate(now);
        self.request_listening(false);
        self.watch_states();
        self.tick_waits(now);
        self.schedule_probes(now);
        self.tail_external_logs();
        if !self.test_queue.is_empty() {
            self.pump_tests(); // what waited for a build or npm ci
        }
        self.pump_migrations();
        self.installed_update();
        self.tick_test_watch(now);
        self.tick_impact(now);
        self.expire_calls(now);
        self.tick_code(now);
        self.tick_compose(now);
        self.tick_seq(now);
        self.tick_installed();
        self.tick_recoveries(now);
        self.tick_tunnels(now);
        self.tick_faults();
        self.tick_live_levels(now);
        self.tick_pull();
        self.tick_instances();
        if self.slow_tick_due.is_none_or(|due| now >= due) {
            self.slow_tick_due = Some(now + SLOW_TICK_EVERY);
            if self.building.is_none() {
                self.update_branch(now);
                self.test_code_change(now);
                self.test_command_changes(now);
            }
            for state in &mut self.states {
                state.flush_log();
            }
            self.tick_runtime();
            self.tick_health(now);
            self.tick_headless(now);
        }
        if self.db_due.is_none_or(|due| now >= due) {
            self.db_due = Some(now + DB_LABEL_EVERY);
            self.refresh_db_label();
        }
        if self.celebrate.as_ref().is_some_and(|(_, until)| now >= *until) {
            self.celebrate = None;
        }
    }

    pub(super) fn app_exited(&mut self, key: &str, generation: u64, code: Option<i32>) {
        let Some(index) = self.index(key) else { return };
        let state = &mut self.states[index];
        if state.generation != generation || !state.is_running() {
            return;
        }
        let now = (self.now)();
        state.child = None;
        state.status = Status::Exited(code);
        let code_text = code.map_or_else(|| "?".to_string(), |code| code.to_string());
        state.add_line(&format!("■ exited with code {code_text}"), Hue::Red, now);
        state.flash_until = Some(now + Duration::from_secs(3));
        let name = self.apps[index].name.clone();
        self.end_app_live_levels(key, "it exited");
        self.add_log(format!("✗ {name} exited unexpectedly (code {code_text}) - see its column"), Hue::Red);
        self.notifications.push((format!("{name} stopped unexpectedly"), format!("Exit code {code_text}")));
        let more = serde_json::json!({ "exit_code": code, "last_error": self.last_error(key) });
        let payload = self.app_payload(key, more);
        self.happened("app.crashed", Some(key), format!("{name} exited with code {code_text}"), payload);
        self.after_crash(key, code, now);
        self.ready_pending.clear();
        self.update_metric_roots();
    }

    /// Whether app `index`'s port listens in a snapshot asked for after it started (an earlier one can still show
    /// the old server).
    fn listens(&self, index: usize) -> bool {
        let Some(port) = self.port(&self.apps[index].key) else { return false };
        let fresh =
            self.listening_at.zip(self.states[index].started_at).is_some_and(|(snapshot, started)| snapshot >= started);
        fresh && self.listening.contains(port)
    }

    /// Up: listening on its port; a watch build has no port, so it is up once it has written its ready file; a
    /// command app as its `ready` says - once started, its port, a line of its output, or a 2xx from its path.
    fn is_ready(&self, index: usize) -> bool {
        let key = &self.apps[index].key;
        if let Some(command) = self.apps[index].command() {
            let state = &self.states[index];
            let answered = |probe: &Probe| probe.last.is_some_and(|last| last.ok && (200..300).contains(&last.code));
            return match &command.ready {
                Ready::Started => true,
                Ready::Port(_) => self.listens(index),
                Ready::Line(_) => state.ready_line == Some(state.generation),
                Ready::LineOrPort(_) => state.ready_line == Some(state.generation) || self.listens(index),
                Ready::Http(_) => self.listens(index) && self.probes.get(key).is_some_and(answered),
                Ready::Services => self.compose_up(key),
                Ready::Installed => self.seq_answered_once(index),
            };
        }
        if self.port(key).is_some() {
            return self.listens(index);
        }
        let (Some(mode), AppKind::Npm { dir, .. }) = (self.mode(key), &self.apps[index].kind) else { return false };
        let Some(ready) = &mode.ready_file else { return false };
        let written = std::fs::metadata(self.root.join(dir).join(ready)).and_then(|meta| meta.modified()).ok();
        written.zip(self.states[index].started_wall).is_some_and(|(written, started)| written > started)
    }

    /// Marks the apps that got up, and says "Ready" once everything this start launched is up.
    pub(super) fn watch_states(&mut self) {
        let now = (self.now)();
        for index in 0..self.apps.len() {
            let state = &self.states[index];
            if !state.is_running() || state.up_generation == Some(state.generation) || !self.is_ready(index) {
                continue;
            }
            let timed = state.started_at.is_some(); // without a start time there is nothing to record
            let up_after = state.started_at.map_or(0.0, |started| (now - started).as_secs_f64());
            let key = self.apps[index].key.clone();
            let generation = state.generation;
            let state = &mut self.states[index];
            state.up_generation = Some(generation);
            state.up_after = Some(up_after);
            if let Some(started) = self.action_started {
                self.timeline.entry(key.clone()).or_default().up_at = Some((now - started).as_secs_f64());
            }
            self.timings.add("start", &key, up_after);
            let note = if timed { self.record_duration(Kind::Start, &key, up_after, true) } else { String::new() };
            let name = self.apps[index].name.clone();
            let what = match self.port(&key) {
                Some(port) => format!("is listening on :{port}"),
                None if self.apps[index].command().is_some() => "is up".to_string(),
                None => {
                    let server = self.mode(&key).and_then(|mode| mode.served_by.clone()).unwrap_or_default();
                    let server_name = self.app(&server).map(|app| app.name.clone()).unwrap_or(server.clone());
                    let url =
                        format!("http://localhost:{}", self.port(&server).map_or(String::new(), |p| p.to_string()));
                    format!("is built (served by {server_name} at {url})")
                }
            };
            self.add_log(format!("● {name} {what} - up in {}{note}", format_duration(up_after)), Hue::Green);
            let payload = self.app_payload(&key, serde_json::json!({ "up_after_ms": super::events::millis(up_after) }));
            self.happened("app.up", Some(&key), format!("{name} {what}"), payload);
        }
        // Ready once every app this start launched is up in its current run, and nothing is still building or held.
        let coming = self.building.is_some() || !self.build_queue.is_empty() || !self.held.is_empty();
        if coming || self.ready_pending.is_empty() {
            return;
        }
        if self.ready_pending.iter().any(|key| !self.state(key).is_some_and(|state| state.is_up())) {
            return;
        }
        let seconds = self.action_started.map_or(0.0, |started| (now - started).as_secs_f64());
        let pending = std::mem::take(&mut self.ready_pending);
        self.add_log(format!("Ready in {}", format_duration(seconds)), Hue::Green);
        self.write_timeline(&pending, seconds);
        self.celebrate = Some((format!("ready in {}", format_duration(seconds)), now + CELEBRATE_FOR));
        if seconds >= NOTIFY_READY_AFTER.as_secs_f64() {
            let names = self.names(&pending);
            let title = format!("{} is ready", self.project.name);
            self.notifications.push((title, format!("{names} up in {}", format_duration(seconds))));
        }
    }

    /// After "Ready": one line per app, █ building, ▒ starting, · up, over the whole start.
    fn write_timeline(&mut self, keys: &[String], total: f64) {
        for key in keys {
            let Some(entry) = self.timeline.get(key).copied() else { continue };
            let (Some(start_from), Some(up_at)) = (entry.start_from, entry.up_at) else { continue };
            let cells: String = (0..TIMELINE_WIDTH)
                .map(|cell| {
                    let at = (cell as f64 + 0.5) / TIMELINE_WIDTH as f64 * total;
                    let building = entry.build_from.zip(entry.build_to).is_some_and(|(from, to)| at >= from && at < to);
                    if building {
                        '█'
                    } else if at >= start_from && at < up_at {
                        '▒'
                    } else if at >= up_at {
                        '·'
                    } else {
                        ' '
                    }
                })
                .collect();
            let build = entry
                .build_from
                .zip(entry.build_to)
                .map_or(String::new(), |(from, to)| format!("build {} · ", format_duration(to - from)));
            let name = self.app(key).map(|app| app.name.clone()).unwrap_or_default();
            let line = format!("  {name:<9}▕{cells}▏ {build}start {}", format_duration(up_at - start_from));
            self.add_log(line, Hue::DarkCyan);
        }
    }

    // ---------------------------------------------------------------- response probes

    fn schedule_probes(&mut self, now: Instant) {
        for index in 0..self.apps.len() {
            let key = self.apps[index].key.clone();
            let port = self.port(&key);
            let live = self.states[index].is_running() && port.is_some_and(|port| self.listening.contains(port));
            if !live {
                self.probes.remove(&key);
                continue;
            }
            let probe = self.probes.entry(key.clone()).or_default();
            if probe.in_flight || probe.next_at.is_some_and(|at| now < at) {
                continue;
            }
            probe.in_flight = true;
            let path = probe_path(&self.apps[index]);
            let (events, generation, port) =
                (self.events.clone(), self.states[index].generation, port.unwrap_or_default());
            tokio::spawn(async move {
                let result = net::probe(port, &path, PROBE_TIMEOUT).await;
                let _ = events.send(Event::Probe { key, generation, result });
            });
        }
    }

    /// An app answering in `ms`, as if a probe had come back (screenshots and tests have no server to probe).
    #[cfg(any(test, feature = "test-support"))]
    pub fn answered(&mut self, key: &str, ms: u64) {
        let now = (self.now)();
        let last = Some(ProbeResult { ok: true, code: 200, ms });
        self.probes.insert(key.to_string(), Probe { in_flight: false, last, next_at: Some(now + PROBE_EVERY) });
    }

    pub(super) fn probe_result(&mut self, key: &str, generation: u64, result: ProbeResult) {
        let now = (self.now)();
        let Some(index) = self.index(key) else { return };
        if self.states[index].generation != generation || !self.probes.contains_key(key) {
            return;
        }
        let expected = self.apps[index].health.expected_status;
        let result = ProbeResult { ok: result.ok && expected.is_none_or(|code| code == result.code), ..result };
        let previous = self.probes.get(key).and_then(|probe| probe.last);
        self.probes
            .insert(key.to_string(), Probe { in_flight: false, last: Some(result), next_at: Some(now + PROBE_EVERY) });
        let ms = if result.ok { result.ms as f32 } else { PROBE_TIMEOUT.as_millis() as f32 };
        push_history(&mut self.states[index].response_history, ms);
        // Only transitions, so lazyrunner.log records when an app hung and when it came back.
        let name = self.apps[index].name.clone();
        match previous {
            None if result.ok => self.add_log(format!("● {name} responding ({} ms)", result.ms), Hue::Green),
            Some(previous) if previous.ok != result.ok && result.ok => {
                self.add_log(format!("● {name} responding again ({} ms)", result.ms), Hue::Green);
            }
            Some(previous) if previous.ok != result.ok => {
                let text = format!("✗ {name} is not responding (no answer within {}s)", PROBE_TIMEOUT.as_secs());
                self.add_log(text, Hue::Red);
            }
            _ => {}
        }
    }

    /// The last probe of an app, for its title.
    pub fn last_probe(&self, key: &str) -> Option<ProbeResult> {
        self.probes.get(key).and_then(|probe| probe.last)
    }

    // ---------------------------------------------------------------- the branch

    /// A switch lazyrunner made itself (#36): what follows a branch change runs now, not after the settle - on the
    /// next tick while an app builds.
    pub(super) fn settle_branch_now(&mut self) {
        let now = (self.now)();
        let Some(git_dir) = self.git_dir.clone() else { return };
        let branch = tools::branch(&git_dir).unwrap_or_default();
        if branch.is_empty() || branch == self.branch {
            return;
        }
        self.pending_branch = Some((branch, now.checked_sub(BRANCH_SETTLE).unwrap_or(now)));
        if self.building.is_none() {
            self.update_branch(now);
        }
    }

    fn update_branch(&mut self, now: Instant) {
        let Some(git_dir) = self.git_dir.clone() else { return };
        let branch = tools::branch(&git_dir).unwrap_or_default();
        if branch.is_empty() || branch == self.branch {
            self.pending_branch = None;
            return;
        }
        match &self.pending_branch {
            Some((pending, since)) if *pending == branch => {
                // Wait until the checkout has settled before acting on it.
                if now - *since < BRANCH_SETTLE || git_dir.join("index.lock").exists() {
                    return;
                }
            }
            _ => {
                self.pending_branch = Some((branch, now));
                return;
            }
        }
        let previous = std::mem::replace(&mut self.branch, branch.clone());
        self.pending_branch = None;
        self.moments.note(moments::Kind::Branch, None, format!("branch {previous} → {branch}"), now);
        self.note_branch_changes(&previous, &branch);
        self.test_profile_change();
        self.apply_launch_choices();
        self.update_modes();
        self.test_lock_changed();
        self.migrations_changed();
        // One that waits to start is built already: it's built again too.
        let waits = |key: &String| self.is_held(key) && self.builds(key);
        let running: Vec<String> = self.keys().into_iter().filter(|key| self.is_running(key) || waits(key)).collect();
        if !self.setting(Toggle::AutoRestartOnBranchChange) {
            self.add_log(format!("Branch changed {previous} → {branch} (auto-restart is off, press R)"), Hue::Yellow);
            return;
        }
        if running.is_empty() {
            self.add_log(
                format!("Branch changed {previous} → {branch} (nothing running, not restarting)"),
                Hue::Yellow,
            );
            return;
        }
        // Only the running apps that build restart: npm's own watcher picks up the others' changes, unless the
        // branch needs another variant.
        let (restart, keep): (Vec<String>, Vec<String>) = running.into_iter().partition(|key| {
            !self.app(key).is_some_and(|app| app.traits().watches_own_files) || self.mode_changed(key)
        });
        for key in keep {
            let name = self.app(&key).map(|app| app.name.clone()).unwrap_or_default();
            let script = self.mode(&key).map(|mode| mode.script.clone()).unwrap_or_default();
            self.add_log(format!("{name} keeps running ({script} watches the files itself)"), Hue::DarkGray);
        }
        if !restart.is_empty() {
            self.restart(&format!("branch changed {previous} → {branch}"), Some(&restart), false);
        }
    }

    /// What changed for running between the two branches (#104): one line in the log, all of it for Alt+g and agents.
    fn note_branch_changes(&mut self, previous: &str, branch: &str) {
        let revision = |name: &str| name.trim_end_matches(" (detached)").to_string();
        let changes = if previous.is_empty() {
            Vec::new()
        } else {
            crate::run::branch_changes::between(&self.root, &revision(previous), &revision(branch), &self.apps)
        };
        if !changes.is_empty() {
            let line = crate::run::branch_changes::summary(previous, branch, &changes);
            self.add_log(format!("Changed for running: {line} (Alt+g)"), Hue::Yellow);
        }
        self.branch_changes = Some((previous.to_string(), branch.to_string(), changes));
    }

    /// A branch can change the repo's .lazyrunner.json, or add or remove one: say what changed (lazyrunner keeps
    /// running with the profile it has).
    fn test_profile_change(&mut self) {
        let dirs = self.paths.profiles.clone();
        let now = profile::find_project_profile(&self.root, &dirs)
            .and_then(|found| found.map(|found| profile::resolve(&found, &dirs)).transpose())
            .map_err(|error| error.to_string());
        let trusted = now
            .as_ref()
            .ok()
            .and_then(Option::as_ref)
            .is_none_or(|now| trust::is_trusted(now, &self.paths.trust_store()));
        let active = self.keys();
        let active: Vec<&str> = active.iter().map(String::as_str).collect();
        if let Some(change) = profile::change::describe(
            &self.project,
            &active,
            now.as_ref().map(Option::as_ref).map_err(Clone::clone),
            trusted,
        ) {
            self.profile_changed = true;
            let hue = if change.tone == profile::change::Tone::Error { Hue::Red } else { Hue::Yellow };
            self.add_log(change.text, hue);
        }
    }

    // ---------------------------------------------------------------- code changes

    /// How long until restartOnCodeChange rebuilds (saving has to be quiet that long), and that whole wait, when a
    /// rebuild is coming.
    pub fn rebuild_in(&self, now: Instant) -> Option<(Duration, Duration)> {
        let last = self.code.last_at.filter(|_| self.rebuild_pending())?;
        Some((CODE_SETTLE.saturating_sub(now.saturating_duration_since(last)), CODE_SETTLE))
    }

    /// A rebuild restartOnCodeChange starts once saving has been quiet for a moment: code changed, and an app that
    /// builds runs.
    pub fn rebuild_pending(&self) -> bool {
        self.code.count != self.code.handled
            && self.setting(Toggle::RestartOnCodeChange)
            && self.apps.iter().any(|app| app.is_dotnet() && (self.is_running(&app.key) || self.is_held(&app.key)))
    }

    /// restartOnCodeChange: once saving has been quiet for a moment, rebuild and restart the running apps that build.
    fn test_code_change(&mut self, now: Instant) {
        if self.code.count == self.code.handled {
            return;
        }
        if !self.setting(Toggle::RestartOnCodeChange) {
            self.code.handled();
            return;
        }
        if self.code.last_at.is_some_and(|at| now - at < CODE_SETTLE) {
            return;
        }
        self.code.handled();
        let apis: Vec<String> = self
            .apps
            .iter()
            .filter(|app| app.is_dotnet() && (self.is_running(&app.key) || self.is_held(&app.key)))
            .map(|app| app.key.clone())
            .collect();
        if !apis.is_empty() {
            let file = self
                .code
                .last_file
                .as_ref()
                .and_then(|file| file.file_name())
                .map_or(String::new(), |name| name.to_string_lossy().into_owned());
            self.restart(&format!("code changed: {file}"), Some(&apis), false);
        }
    }

    /// restartOnCodeChange for command apps: once saving a command app's code (its `watch`) has been quiet for a
    /// moment, it restarts if it runs - built first when it builds.
    pub(super) fn test_command_changes(&mut self, now: Instant) {
        let settled: Vec<(String, PathBuf)> = self
            .command_changes
            .iter()
            .filter(|(_, (at, _))| now.saturating_duration_since(*at) >= CODE_SETTLE)
            .map(|(key, (_, path))| (key.clone(), path.clone()))
            .collect();
        for (key, path) in settled {
            self.command_changes.remove(&key);
            let runs = self.is_running(&key) || (self.is_held(&key) && self.builds(&key));
            if !self.setting(Toggle::RestartOnCodeChange) || !runs {
                continue;
            }
            let file = path.file_name().map_or(String::new(), |name| name.to_string_lossy().into_owned());
            self.restart(&format!("code changed: {file}"), Some(&[key]), false);
        }
    }

    // ---------------------------------------------------------------- the database

    pub(super) fn refresh_db_label(&mut self) {
        self.db_label =
            secrets::secrets_path(&self.root, &self.apps).and_then(|path| match std::fs::read_to_string(path) {
                Ok(text) => secrets::active_label(&text),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(_) => Some("secrets.json unreadable".into()),
            });
        if let Some(copy) = self.copy_label() {
            self.db_label = Some(copy);
        }
    }

    /// d: makes `entry` the active connection string, then restarts the APIs that read it.
    pub fn switch_database(&mut self, entry: &secrets::Entry) {
        let mut switched = self.config[SWITCHED].clone();
        if !switched.is_object() {
            switched = serde_json::json!({});
        }
        switched[&entry.label] = serde_json::json!(crate::time::now_rfc3339());
        self.set_setting(SWITCHED, switched);
        let Some(path) = self.secrets_file() else {
            self.add_log("No secrets.json: no API has a UserSecretsId.", Hue::Yellow);
            return;
        };
        if let Err(error) = secrets::switch(&path, entry) {
            self.add_log(format!("✗ {error}"), Hue::Red);
            return;
        }
        self.refresh_db_label();
        self.migrations_changed();
        self.refresh_databases();
        self.add_log(
            format!(
                "Database → {}  ({}; previous file saved as secrets.json.lazyrunner-backup)",
                entry.label, entry.key
            ),
            Hue::Cyan,
        );
        let running: Vec<String> = self
            .apps
            .iter()
            .filter(|app| app.traits().uses_secrets && self.is_running(&app.key))
            .map(|app| app.key.clone())
            .collect();
        if !running.is_empty() {
            self.restart_api_processes(&running, "database switched");
        }
    }
}

/// When each database was last switched to, by its label (the database screen says it).
const SWITCHED: &str = "databaseSwitched";

/// What the response-time probe asks an app for: its own health endpoint, else its Swagger page, else its root.
pub(super) fn probe_path(app: &crate::profile::App) -> String {
    if let Some(path) = &app.health.path {
        return path.clone();
    }
    match &app.kind {
        AppKind::Dotnet { swagger: Some(swagger), .. } => format!("{swagger}/index.html"),
        AppKind::Command(command) => match &command.ready {
            Ready::Http(path) => path.clone(),
            _ => "/".into(),
        },
        _ => "/".into(),
    }
}
