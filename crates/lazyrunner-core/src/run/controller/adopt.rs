//! Adopting an app that runs outside lazyrunner (#52) - debugged in Visual Studio, started in a terminal - instead
//! of killing what holds its port: its column shows its probe, CPU and memory, and the log file its profile names;
//! stopping it lets it go; when it exits it can start here.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use super::{Conflict, Controller};
use crate::output::Hue;
use crate::run::app::{External, LogTail, Status};
use crate::run::net::{Listening, Owner};
use crate::run::{Event, Tag, outside};

/// How much of a log file's end shows when an app is adopted.
const TAIL_BACK: u64 = 16 * 1024;

impl Controller {
    /// a: adopts the apps whose ports are held by processes from this repo; once no conflict is left, starts the
    /// rest of what was starting.
    pub fn adopt_conflicts(&mut self) {
        let (adoptable, rest): (Vec<Conflict>, Vec<Conflict>) =
            std::mem::take(&mut self.conflicts).into_iter().partition(|conflict| conflict.from.is_some());
        self.conflicts = rest;
        if adoptable.is_empty() {
            return;
        }
        let listening = Listening::now();
        let mut adopted = Vec::new();
        for conflict in adoptable {
            match listening.ports.get(&conflict.port) {
                Some(owner) if owner.pid == conflict.pid => {
                    self.adopt_app(&conflict.key, owner, conflict.from.unwrap_or_default());
                    adopted.push(conflict.key);
                }
                _ => {
                    let text =
                        format!("Port {} isn't {}'s (PID {}) any more", conflict.port, conflict.name, conflict.pid);
                    self.add_log(text, Hue::DarkGray);
                }
            }
        }
        if self.conflicts.is_empty() {
            let rest: Vec<String> =
                std::mem::take(&mut self.conflict_keys).into_iter().filter(|key| !adopted.contains(key)).collect();
            if !rest.is_empty() {
                self.start(Some(&rest), false);
            }
        }
    }

    /// The port map's `a`: adopts what holds app `key`'s port, when it runs from this repo.
    pub fn adopt_port(&mut self, key: &str, port: u16) {
        let name = self.app(key).map_or_else(|| key.to_string(), |app| app.name.clone());
        if self.is_running(key) {
            self.add_log(format!("Port {port} is {name}'s own - s stops it"), Hue::DarkGray);
            return;
        }
        let Some(owner) = Listening::now().ports.get(&port).cloned() else {
            self.add_log(format!("Port {port} is free now"), Hue::DarkGray);
            return;
        };
        if let Some(held_by) = self.held_elsewhere(owner.pid, port) {
            self.add_log(format!("Port {port} is in use: {held_by} - ! stops it"), Hue::Yellow);
            return;
        }
        let Some(from) = outside::from_repo(&self.root, &[owner.pid]).remove(&owner.pid) else {
            let text = format!("{} (PID {}) doesn't run from this repo - ! stops it", owner.name, owner.pid);
            self.add_log(text, Hue::Yellow);
            return;
        };
        self.conflicts.retain(|conflict| conflict.key != key);
        self.adopt_app(key, &owner, from);
    }

    fn adopt_app(&mut self, key: &str, owner: &Owner, from: String) {
        let Some(index) = self.index(key) else { return };
        self.unhold(&[key.to_string()]);
        let now = (self.now)();
        let log = self.apps[index].log_file.as_ref().map(|file| tail_from(self.root.join(file)));
        self.remember_run(index);
        let name = self.apps[index].name.clone();
        let state = &mut self.states[index];
        state.reset_for_start();
        state.status = Status::Running;
        state.started_at = Some(now);
        state.started_wall = Some(std::time::SystemTime::now());
        state.label = None;
        let said = format!("{from}, PID {}", owner.pid);
        state.external = Some(External { pid: owner.pid, name: owner.name.clone(), from, gone: false, log });
        self.probes.remove(key);
        self.pane(key, &format!("◆ adopted - running outside lazyrunner ({said}); s lets it go"), Hue::Cyan);
        self.add_log(format!("Adopted {name}: running outside lazyrunner ({said})"), Hue::Cyan);
        self.update_metric_roots();
        self.request_listening(true);
    }

    /// Stopping an adopted app: lazyrunner forgets it, and it runs on. False when it had already gone.
    pub(super) fn let_go(&mut self, index: usize) -> bool {
        let Some(external) = self.states[index].external.take() else { return false };
        if external.gone {
            return false;
        }
        self.states[index].status = Status::Stopped;
        let key = self.states[index].key.clone();
        let text = format!("■ let go - {} (PID {}) runs on outside lazyrunner", external.name, external.pid);
        self.pane(&key, &text, Hue::DarkGray);
        self.update_metric_roots();
        true
    }

    /// An adopted app whose process no longer holds its port has gone: u starts it here.
    pub(super) fn watch_external(&mut self) {
        if self.listening.problem.is_some() {
            return;
        }
        for index in 0..self.states.len() {
            let Some(pid) = self.states[index].external.as_ref().filter(|external| !external.gone).map(|e| e.pid)
            else {
                continue;
            };
            let key = self.states[index].key.clone();
            let holds = |port: &u16| self.listening.ports.get(port).is_some_and(|owner| owner.pid == pid);
            if self.app_ports(&key).iter().any(holds) {
                continue;
            }
            if let Some(external) = self.states[index].external.as_mut() {
                external.gone = true;
            }
            self.states[index].status = Status::Exited(None);
            self.probes.remove(&key);
            self.pane(&key, "✗ it exited outside lazyrunner - u starts it here", Hue::Yellow);
            let name = self.apps[index].name.clone();
            self.add_log(format!("{name} exited outside lazyrunner - u starts it here"), Hue::Yellow);
            self.update_metric_roots();
        }
    }

    /// New lines in the log files of adopted apps, as if they had printed them.
    pub(super) fn tail_external_logs(&mut self) {
        for index in 0..self.states.len() {
            let state = &mut self.states[index];
            let generation = state.generation;
            let Some(tail) = state.external.as_mut().filter(|external| !external.gone).and_then(|e| e.log.as_mut())
            else {
                continue;
            };
            let lines = read_new(tail);
            let key = state.key.clone();
            for line in lines {
                self.handle(Event::Output { tag: Tag::App { key: key.clone(), generation }, line });
            }
        }
    }
}

/// A tail of `path` from a little before its end, starting on a whole line.
fn tail_from(path: PathBuf) -> LogTail {
    let len = std::fs::metadata(&path).map_or(0, |meta| meta.len());
    let offset = len.saturating_sub(TAIL_BACK);
    LogTail { path, offset, partial: String::new(), skip_first: offset > 0 }
}

/// The whole lines written since the last read; a file that shrank (rotated, cleared) is read from its start.
fn read_new(tail: &mut LogTail) -> Vec<String> {
    let Ok(mut file) = File::open(&tail.path) else { return Vec::new() };
    let len = file.metadata().map_or(0, |meta| meta.len());
    if len < tail.offset {
        (tail.offset, tail.skip_first) = (0, false);
        tail.partial.clear();
    }
    if len == tail.offset || file.seek(SeekFrom::Start(tail.offset)).is_err() {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    if file.take(len - tail.offset).read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    tail.offset += bytes.len() as u64;
    tail.partial.push_str(&String::from_utf8_lossy(&bytes));
    let Some(end) = tail.partial.rfind('\n') else { return Vec::new() };
    let rest = tail.partial.split_off(end + 1);
    let mut lines: Vec<String> = std::mem::replace(&mut tail.partial, rest)
        .lines()
        .map(|line| line.trim_end_matches('\r').to_string())
        .collect();
    if std::mem::take(&mut tail.skip_first) && !lines.is_empty() {
        lines.remove(0);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tail_reads_whole_lines_as_they_come_and_starts_over_when_the_file_shrinks() {
        let temp = crate::testing::TempDir::new("log-tail");
        let path = temp.join("app.log");
        std::fs::write(&path, "old\n").unwrap();
        let mut tail = tail_from(path.clone());
        assert_eq!(read_new(&mut tail), ["old"], "a short file: all of it");
        std::fs::write(&path, "old\nfirst\nsec").unwrap();
        assert_eq!(read_new(&mut tail), ["first"], "a line without its end waits");
        std::fs::write(&path, "old\nfirst\nsecond\r\n").unwrap();
        assert_eq!(read_new(&mut tail), ["second"]);
        std::fs::write(&path, "new\n").unwrap();
        assert_eq!(read_new(&mut tail), ["new"], "rotated: from its start");
    }

    #[test]
    fn a_long_file_shows_its_end_from_a_whole_line() {
        let temp = crate::testing::TempDir::new("log-tail-long");
        let path = temp.join("app.log");
        let long: String = (0..4000).map(|n| format!("line {n}\n")).collect();
        std::fs::write(&path, &long).unwrap();
        let shown = read_new(&mut tail_from(path));
        assert!(shown.len() < 4000 && shown.last().map(String::as_str) == Some("line 3999"), "{}", shown.len());
        let first = shown.first().cloned().unwrap_or_default();
        assert!(long.contains(&format!("\n{first}\n")), "a whole line first: {first}");
    }

    #[test]
    fn a_missing_file_reads_nothing() {
        let temp = crate::testing::TempDir::new("log-tail-missing");
        assert!(read_new(&mut tail_from(temp.join("nope.log"))).is_empty());
    }
}
