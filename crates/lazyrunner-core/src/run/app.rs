//! One app while lazyrunner runs it: its process, its column's output (coloured and counted as it arrives, and
//! written to its log file), and its live numbers.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use regex::Regex;

use super::access_lines::AccessLines;
use super::child::Child;
use super::client_lines::ClientLines;
use super::hidden_lines::HiddenLines;
use super::sql_lines::SqlLines;
use super::{browser, diff, requests};
use crate::output::{ColumnView, Hue, LevelFilter, Output};
use crate::profile::{App, Command, Ready};

/// Lines each column keeps.
/// Requests whose scoped lines are kept until they finish, the newest (one that never finishes is forgotten).
const MAX_SCOPED: usize = 256;
pub const MAX_PANE_LINES: usize = 5000;
/// Samples kept for the sparklines.
pub const HISTORY: usize = 30;
const ERROR_FLASH: Duration = Duration::from_millis(1500);
/// How a run's first line starts in its column.
pub const RUN_HEADER: &str = "──── ▶ ";
/// A column's log file starts over (the old one becomes `<key>.prev.log`) past this size.
#[cfg(not(test))]
const LOG_CAP: u64 = 32 * 1024 * 1024;
#[cfg(test)]
const LOG_CAP: u64 = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Stopped,
    Running,
    Exited(Option<i32>),
    Error(String),
}

impl Status {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Running => "running",
            Self::Exited(_) => "exited",
            Self::Error(_) => "error",
        }
    }
}

/// An app lazyrunner adopted instead of starting it (#52): the process that holds its port, what started it, the log
/// file it tails, and whether it has gone since.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct External {
    pub pid: u32,
    pub name: String,
    /// What started it: "Visual Studio", "a terminal", else its own name.
    pub from: String,
    pub gone: bool,
    pub log: Option<LogTail>,
}

/// A log file read as it grows: where it was read to, and a line not yet ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogTail {
    pub path: std::path::PathBuf,
    pub offset: u64,
    pub partial: String,
    /// Read from the middle of a line: the first one is cut.
    pub skip_first: bool,
}

pub struct AppState {
    pub key: String,
    pub status: Status,
    /// Counts the starts, so output and exits of an earlier run are told apart.
    pub generation: u64,
    pub started_at: Option<Instant>,
    /// The same moment on the wall clock (a watch build is ready once its file is newer).
    pub started_wall: Option<std::time::SystemTime>,
    /// The npm script this run uses (a branch can need another).
    pub script: Option<String>,
    pub label: Option<String>,
    /// The environment overrides this run started with (the start sheet says when they changed since).
    pub env_at_start: Vec<(String, String)>,
    pub child: Option<Child>,
    /// Running outside lazyrunner, adopted (#52): no child, no console of its own.
    pub external: Option<External>,
    /// When it started here after it had run outside lazyrunner: its column's dashed border fills in (#52).
    pub taken_over: Option<Instant>,
    pub output: Output,
    pub scroll: usize,
    /// While text in it is being selected it stays put as lines come, also from its newest line: how far back they took
    /// it since it was there. Scrolled any further or less, it isn't at its newest line any more (`let_go`).
    pub held: Option<usize>,
    /// Which of its lines the column shows (`f`), kept for the app between runs.
    pub filter: LevelFilter,
    /// The kinds of its lines the column leaves out (`Alt+h`), kept for the app between runs.
    pub hidden: Vec<HiddenLines>,
    /// Its lines as the app printed them, or one row per log entry (`v`), kept for the app between runs.
    pub view: ColumnView,
    /// The lines marked (`m`), by number, oldest first; they go when the app starts again.
    pub marks: Vec<u64>,
    /// The marks' notes, by line number; they go with their marks.
    pub notes: std::collections::BTreeMap<u64, String>,
    /// The marked lines that are bookmarks (#84), by number: the bookmark's id. They go when the app starts again;
    /// a bookmark finds its line again in the new run.
    pub bookmarked: std::collections::BTreeMap<u64, String>,
    /// How many times a bookmark found its line again this session, and the last one's line and when.
    pub found: u64,
    pub found_at: Option<(u64, Instant)>,
    pub errors: u64,
    pub warnings: u64,
    pub requests: u64,
    pub flash_until: Option<Instant>,
    /// The level of the last ASP.NET log entry: its indented lines take its colour.
    last_level: String,
    /// The newest line is a command app's stack: a frame, or the code under one.
    on_stack: bool,
    /// The line before was a request log entry's header (its message comes next).
    request_header: bool,
    /// The RequestId of the entry being printed, from its scope line (an app that logs scopes).
    scope: Option<String>,
    /// The lines each request logged in its scope, by RequestId, until it finishes (the newest few hundred).
    scoped: std::collections::VecDeque<(String, Vec<u64>)>,
    /// Its requests started and not finished yet.
    in_flight: requests::InFlight,
    /// The calls it made that wait for their end, and the ones that ended (#51).
    pub outgoing: super::calls::Outgoing,
    /// The database commands its own SQL log said (#94).
    pub sql: super::sql_lines::Commands,
    log: Option<BufWriter<File>>,
    /// What the log file holds (so it starts over at `LOG_CAP`).
    log_bytes: u64,
    pub log_path: Option<PathBuf>,
    pub cpu: Option<f32>,
    pub memory_mb: Option<f32>,
    pub cpu_history: VecDeque<f32>,
    pub memory_history: VecDeque<f32>,
    pub response_history: VecDeque<f32>,
    pub request_history: VecDeque<f32>,
    /// The generation that got up, and how long it took.
    pub up_generation: Option<u64>,
    pub up_after: Option<f64>,
    /// The number of this run's first line (its ▶ header); 0 before lazyrunner saw one start.
    pub run_from: u64,
    /// The app's run before this one, as `Alt+d` compares with it.
    pub previous: Option<diff::Digest>,
    /// The run (its generation) whose output said a command app is up (its `ready.line`).
    pub ready_line: Option<u64>,
    /// That line's number, and when it came: the column outlines it a moment.
    pub ready_at: Option<(u64, Instant)>,
    /// A command app's own patterns.
    patterns: Patterns,
}

/// What a command app's patterns are compiled from: its errors, warnings, frames, ready line, access lines, and its
/// clients' and its SQL log's lines.
type PatternSources = (Vec<String>, Vec<String>, Option<String>, Option<String>, Vec<String>, Vec<String>, Vec<String>);

/// A command app's own patterns, compiled once (and again when its profile changes them): what an error and a
/// warning line look like, a stack frame, the line that says it's up, a request's, a call's and a database command's.
#[derive(Default)]
struct Patterns {
    from: Option<PatternSources>,
    errors: Vec<Regex>,
    warnings: Vec<Regex>,
    frames: Option<Regex>,
    ready: Option<Regex>,
    requests: AccessLines,
    calls: ClientLines,
    sql: SqlLines,
}

impl Patterns {
    fn update(&mut self, command: &Command) {
        let ready = match &command.ready {
            Ready::Line(line) | Ready::LineOrPort(line) => Some(line.as_str()),
            _ => None,
        };
        let same = self.from.as_ref().is_some_and(|(errors, warnings, frames, line, requests, calls, sql)| {
            *errors == command.errors
                && *warnings == command.warnings
                && *frames == command.frames
                && line.as_deref() == ready
                && *requests == command.requests
                && *calls == command.calls.lines
                && *sql == command.database.sql.lines
        });
        if same {
            return;
        }
        let compile = |patterns: &[String]| patterns.iter().filter_map(|pattern| Regex::new(pattern).ok()).collect();
        self.errors = compile(&command.errors);
        self.warnings = compile(&command.warnings);
        self.frames = command.frames.as_deref().and_then(|pattern| Regex::new(pattern).ok());
        self.ready = ready.and_then(|pattern| Regex::new(pattern).ok());
        self.requests = AccessLines::new(&command.requests);
        self.calls = ClientLines::new(&command.calls.lines);
        self.sql = SqlLines::new(&command.database.sql.lines);
        self.from = Some((
            command.errors.clone(),
            command.warnings.clone(),
            command.frames.clone(),
            ready.map(str::to_string),
            command.requests.clone(),
            command.calls.lines.clone(),
            command.database.sql.lines.clone(),
        ));
    }

    /// Whether a line is one the app wants seen: an error or a warning.
    fn alarming(&self, line: &str) -> bool {
        self.errors.iter().chain(&self.warnings).any(|pattern| pattern.is_match(line))
    }
}

impl AppState {
    pub fn new(key: &str) -> Self {
        Self {
            key: key.to_string(),
            status: Status::Stopped,
            generation: 0,
            started_at: None,
            started_wall: None,
            script: None,
            label: None,
            env_at_start: Vec::new(),
            child: None,
            external: None,
            taken_over: None,
            output: Output::new(MAX_PANE_LINES),
            scroll: 0,
            held: None,
            filter: LevelFilter::All,
            hidden: Vec::new(),
            view: ColumnView::Raw,
            marks: Vec::new(),
            notes: std::collections::BTreeMap::new(),
            bookmarked: std::collections::BTreeMap::new(),
            found: 0,
            found_at: None,
            errors: 0,
            warnings: 0,
            requests: 0,
            flash_until: None,
            last_level: "info".into(),
            on_stack: false,
            request_header: false,
            scope: None,
            scoped: std::collections::VecDeque::new(),
            in_flight: requests::InFlight::default(),
            outgoing: super::calls::Outgoing::default(),
            sql: super::sql_lines::Commands::default(),
            log: None,
            log_bytes: 0,
            log_path: None,
            cpu: None,
            memory_mb: None,
            cpu_history: VecDeque::new(),
            memory_history: VecDeque::new(),
            response_history: VecDeque::new(),
            request_history: VecDeque::new(),
            up_generation: None,
            up_after: None,
            run_from: 0,
            previous: None,
            ready_line: None,
            ready_at: None,
            patterns: Patterns::default(),
        }
    }

    pub fn is_running(&self) -> bool {
        self.status == Status::Running
    }

    /// The requests it's serving now.
    pub fn in_flight(&self) -> &requests::InFlight {
        &self.in_flight
    }

    /// Whether this run is up (listening, or its watch build written).
    pub fn is_up(&self) -> bool {
        self.is_running() && self.up_generation == Some(self.generation)
    }

    /// How much its memory grew over the last minute - the newest samples' average against the oldest's - once a
    /// minute is kept: 0.25 is a quarter more.
    pub fn memory_growth(&self) -> Option<f64> {
        let history = &self.memory_history;
        if history.len() < HISTORY {
            return None;
        }
        let average = |values: &mut dyn Iterator<Item = &f32>| f64::from(values.copied().sum::<f32>() / 5.0);
        let old = average(&mut history.iter().take(5));
        let new = average(&mut history.iter().rev().take(5));
        (old > 0.0).then_some(new / old - 1.0)
    }

    /// Opens the column's log file. The previous run's becomes `<key>.prev.log` - when it has anything in it, so
    /// opening lazyrunner twice in a row (an update) keeps the last real run's. One that can't be moved aside (open
    /// in an editor) is added to rather than wiped.
    pub fn open_log(&mut self, dir: &Path) -> io::Result<()> {
        let path = dir.join(format!("{}.log", self.key));
        self.log_path = Some(path.clone());
        self.log = None;
        std::fs::create_dir_all(dir)?;
        let previous = std::fs::metadata(&path).map_or(0, |meta| meta.len());
        let moved = previous == 0 || std::fs::rename(&path, dir.join(format!("{}.prev.log", self.key))).is_ok();
        let file = if moved { File::create(&path)? } else { OpenOptions::new().append(true).open(&path)? };
        self.log_bytes = if moved { 0 } else { previous };
        self.log = Some(BufWriter::new(file));
        Ok(())
    }

    /// A log file past `LOG_CAP` starts over; the full one becomes `<key>.prev.log`.
    fn start_log_over(&mut self) {
        let Some(path) = self.log_path.clone() else { return };
        self.log = None; // flushed and closed, so it can be moved
        let moved = std::fs::rename(&path, path.with_extension("prev.log")).is_ok();
        // One that can't be moved (open in a viewer) goes on growing rather than being wiped; it tries again later.
        let file = if moved { File::create(&path) } else { OpenOptions::new().append(true).open(&path) };
        self.log = file.ok().map(BufWriter::new);
        self.log_bytes = 0;
    }

    /// Goes on writing the log file of a run another lazyrunner handed over (instead of starting a new one, which
    /// `open_log` did at startup: that rotated this run's file to `<key>.prev.log`).
    pub fn resume_log(&mut self, dir: &Path) {
        let path = dir.join(format!("{}.log", self.key));
        let previous = dir.join(format!("{}.prev.log", self.key));
        let fresh = std::fs::metadata(&path).map_or(true, |meta| meta.len() == 0);
        self.log = None; // closes the fresh file, so it can be replaced
        if fresh && previous.exists() {
            let _ = std::fs::rename(&previous, &path);
        }
        self.log = OpenOptions::new().create(true).append(true).open(&path).ok().map(BufWriter::new);
        self.log_bytes = std::fs::metadata(&path).map_or(0, |meta| meta.len());
        self.log_path = Some(path);
    }

    pub fn flush_log(&mut self) {
        if let Some(log) = &mut self.log {
            let _ = log.flush();
        }
    }

    /// A line in the column (and its log file).
    pub fn add_line(&mut self, text: &str, hue: Hue, now: Instant) {
        // A scrolled-back view, or one held, stays put: it moves by the rows the line adds - none when its filter hides it, or when it
        // goes on an entry a parsed view has - and back by those of an entry it makes one the column leaves out.
        if self.scroll == 0 {
            self.held = self.held.and(Some(0));
        }
        let at_newest = self.held == Some(self.scroll);
        let before = (self.scroll > 0 || self.held.is_some())
            .then(|| self.changing_from())
            .map(|from| (from, self.rows_since(from)));
        self.output.push_hued(text, Some(hue), now);
        if let Some((from, before)) = before {
            let added = self.rows_since(from) as isize - before as isize;
            self.scroll = self.scroll.saturating_add_signed(added).min(self.output.len().saturating_sub(1));
        }
        if at_newest {
            self.held = Some(self.scroll);
        }
        self.log_line(text);
    }

    /// Its text is being selected: it stays put.
    pub fn hold(&mut self) {
        self.held = Some(0);
    }

    /// The selection is over: it follows its newest line again, unless it was scrolled away from it.
    pub fn let_go(&mut self) {
        if self.held.take() == Some(self.scroll) {
            self.scroll = 0;
        }
    }

    /// A line for the log file only.
    fn log_line(&mut self, text: &str) {
        if let Some(log) = &mut self.log {
            let _ = writeln!(log, "{text}");
            self.log_bytes += text.len() as u64 + 1;
            if self.log_bytes > LOG_CAP {
                self.start_log_over();
            }
        }
    }

    /// A line the app printed: coloured, counted (errors flash the title), then added. A request log line goes to
    /// the log file only, and a finished request comes back (for the requests view).
    pub fn receive(&mut self, app: &App, raw: &str, now: Instant) -> Option<requests::Finished> {
        let text = crate::output::strip_ansi(raw).replace('\t', "    ");
        if let Some(command) = app.command() {
            self.patterns.update(command);
            if self.patterns.ready.as_ref().is_some_and(|ready| ready.is_match(&text)) {
                if self.ready_line != Some(self.generation) {
                    self.ready_at = Some((self.output.total() + 1, now));
                }
                self.ready_line = Some(self.generation);
            }
        }
        if self.outgoing.hook_line(&self.key, &text, now) {
            return None; // the Node hook's line for a call: for the stack map, not the column
        }
        match browser::read(&text) {
            browser::Line::Other => {}
            browser::Line::Unreadable => return None,
            browser::Line::Report(report) => {
                self.browser_error(&report, now);
                return None;
            }
        }
        // A call the app made is never one it served, whatever its access lines' patterns would say.
        let called = self.patterns.calls.read(&text);
        let served = match &called {
            Some(_) => None,
            None => self.patterns.requests.read(&text).map(|it| requests::Finished { ended: Some(now), ..it }),
        };
        let mut is_known = called.is_some();
        if let Some(said) = called {
            self.outgoing.client_line(&self.key, said, now);
        } else if served.is_none()
            && let Some(command) = self.patterns.sql.read(&text)
        {
            self.sql.add(command, now);
            is_known = true;
        }
        // An access line that is an error or a warning too says more than its request: it stays in the column.
        if served.is_some() && !self.patterns.alarming(&text) {
            self.log_line(&text);
            return served;
        }
        if app.is_dotnet()
            && let Some(id) = requests::scope(&text)
        {
            // A request entry's header is hidden: only another entry's header is in the column to belong to it.
            if let Some(id) = id.clone().filter(|_| !self.request_header) {
                self.tag(id, self.output.total());
            }
            self.scope = id;
            self.outgoing.scope_line(&text);
            self.log_line(&text);
            return None;
        }
        if app.is_dotnet() {
            match requests::classify(&text, &mut self.request_header) {
                requests::Line::Other => {}
                requests::Line::Hidden => {
                    self.log_line(&text);
                    return None;
                }
                requests::Line::Started(started) => {
                    self.scope = None;
                    self.in_flight.start(started, self.output.total(), now);
                    self.log_line(&text);
                    return None;
                }
                requests::Line::Finished(mut request) => {
                    self.in_flight.finish(&mut request, self.output.total());
                    request.ended = Some(now);
                    if let Some(id) = self.scope.take() {
                        let numbers = self.untag(&id);
                        let lines = numbers.iter().filter_map(|number| self.output.numbered(*number, *number).next());
                        request.db = requests::db_summary(lines.map(|line| line.text.as_str()));
                        (request.exact, request.mixed) = (Some(numbers), false);
                        request.request_id = Some(id);
                    } else if let Some((first, last)) = request.logs {
                        request.db =
                            requests::db_summary(self.output.numbered(first, last).map(|line| line.text.as_str()));
                    }
                    self.log_line(&text);
                    return Some(*request);
                }
            }
        }
        if app.is_dotnet() {
            self.outgoing.line(&self.key, &text, now);
        }
        // "Internal Server Error" in a call's answer, or a table of errors in a query, is no error of the app's own.
        let is_plain = is_known && !self.patterns.alarming(&text);
        let hue = if is_plain { Hue::Gray } else { self.hue_of(app, &text) };
        let colors_errors = app.traits().colors_errors;
        if LEVEL_ERROR.is_match(&text) || (colors_errors && hue == Hue::Red) {
            self.errors += 1;
            self.flash_until = Some(now + ERROR_FLASH);
        } else if text.get(..6).is_some_and(|head| head.eq_ignore_ascii_case("warn: "))
            || (colors_errors && hue == Hue::Yellow)
        {
            self.warnings += 1;
        }
        let entry = LEVEL.is_match(&text);
        if entry {
            self.scope = None;
        }
        self.add_line(&text, hue, now);
        if let Some(id) = self.scope.clone().filter(|_| !entry) {
            self.tag(id, self.output.total());
        }
        served
    }

    /// A page's error the dev server passed on (#112): its lines in the error colour, counted and flashing the title
    /// as an error the app printed does.
    fn browser_error(&mut self, report: &browser::Report, now: Instant) {
        for line in report.lines() {
            self.add_line(&line, Hue::Red, now);
        }
        self.errors = self.errors.saturating_add(report.errors());
        self.flash_until = Some(now + ERROR_FLASH);
    }

    /// A structured event the app sent (`"logs": "lazyrunner"`): its lines in its level's colours, counted and
    /// flashing the title as the same lines on its console would.
    pub fn add_event(&mut self, lines: &[(String, Hue)], now: Instant) {
        for (text, hue) in lines {
            self.add_line(text, *hue, now);
        }
        match lines.first().map(|(_, hue)| *hue) {
            Some(Hue::Red) => {
                self.errors += 1;
                self.flash_until = Some(now + ERROR_FLASH);
            }
            Some(Hue::Yellow) => self.warnings += 1,
            _ => {}
        }
    }

    /// An event's lines for the log file only: a request's own log, as its console line would be.
    pub fn log_event(&mut self, lines: &[(String, Hue)]) {
        for (text, _) in lines {
            self.log_line(text);
        }
    }

    /// Line `number` was logged in request `id`'s scope.
    fn tag(&mut self, id: String, number: u64) {
        match self.scoped.iter_mut().find(|(known, _)| *known == id) {
            Some((_, numbers)) => numbers.push(number),
            None => self.scoped.push_back((id, vec![number])),
        }
        if self.scoped.len() > MAX_SCOPED {
            self.scoped.pop_front();
        }
    }

    /// The lines request `id` logged, as it finishes.
    fn untag(&mut self, id: &str) -> Vec<u64> {
        let at = self.scoped.iter().position(|(known, _)| known == id);
        at.and_then(|at| self.scoped.remove(at)).map(|(_, numbers)| numbers).unwrap_or_default()
    }

    /// Whether a command app's line is part of a stack: an indented frame, or what's indented after one (its code).
    fn follows_stack(&mut self, text: &str) -> bool {
        let is_frame = || self.patterns.frames.as_ref().is_some_and(|frames| frames.is_match(text));
        self.on_stack = INDENTED.is_match(text) && (self.on_stack || is_frame());
        self.on_stack
    }

    fn hue_of(&mut self, app: &App, text: &str) -> Hue {
        let on_stack = self.follows_stack(text);
        if app.command().is_some() {
            if self.patterns.errors.iter().any(|error| error.is_match(text)) {
                return Hue::Red;
            }
            if self.patterns.warnings.iter().any(|warning| warning.is_match(text)) {
                return Hue::Yellow;
            }
            // `errors.py` in a frame's path, or `raise error` under it, is no error of its own: the exception line is.
            if on_stack {
                return Hue::Gray;
            }
        }
        // ASP.NET's console logger: "info: Category[id]", then indented lines of the same entry.
        if let Some(found) = LEVEL.captures(text) {
            self.last_level = found[1].to_lowercase();
            return level_hue(&self.last_level, false);
        }
        if GOOD.is_match(text) {
            return Hue::Green;
        }
        if app.traits().indented_logs && INDENTED.is_match(text) {
            return level_hue(&self.last_level, true);
        }
        if BAD.is_match(text) {
            return Hue::Red;
        }
        if WARNING.is_match(text) {
            return Hue::Yellow;
        }
        if NPM_NOISE.is_match(text) {
            return Hue::DarkGray;
        }
        Hue::Gray
    }

    /// Clears the counters and histories for a new run, whose first line comes next.
    pub fn reset_for_start(&mut self) {
        self.external = None;
        self.generation += 1;
        self.run_from = self.output.total() + 1;
        self.marks.clear();
        self.notes.clear();
        self.bookmarked.clear();
        self.found_at = None;
        self.errors = 0;
        self.warnings = 0;
        self.requests = 0;
        self.request_header = false;
        self.on_stack = false;
        self.scope = None;
        self.scoped.clear();
        self.in_flight.clear();
        self.outgoing.clear();
        self.cpu = None;
        for history in
            [&mut self.cpu_history, &mut self.memory_history, &mut self.response_history, &mut self.request_history]
        {
            history.clear();
        }
    }
}

impl AppState {
    /// A command app's stack frame pattern (`frames`), once its output has started.
    pub fn frames(&self) -> Option<&Regex> {
        self.patterns.frames.as_ref()
    }

    /// A run another lazyrunner handed over starts at its ▶ header among the lines it passed on, else at the oldest.
    pub fn find_run_start(&mut self) {
        let len = self.output.len();
        let back = self.output.newest_first(0).position(|line| line.text.starts_with(RUN_HEADER));
        self.run_from = match back {
            Some(back) => self.output.number_at(len - 1 - back),
            None if len > 0 => self.output.number_at(0),
            None => 0,
        };
    }
}

/// Adds a sample to a sparkline history.
pub fn push_history(history: &mut VecDeque<f32>, value: f32) {
    if history.len() == HISTORY {
        history.pop_front();
    }
    history.push_back(value);
}

fn level_hue(level: &str, continuation: bool) -> Hue {
    match (level, continuation) {
        ("info", false) => Hue::Cyan,
        ("info", true) => Hue::Gray,
        ("warn", false) => Hue::Yellow,
        ("warn", true) => Hue::DarkYellow,
        ("fail" | "crit", _) => Hue::Red,
        _ => Hue::DarkGray,
    }
}

fn pattern(regex: &str) -> Regex {
    Regex::new(regex).expect("a valid pattern")
}

static LEVEL: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(info|warn|fail|crit|dbug|trce): "));
static LEVEL_ERROR: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(fail|crit): "));
static GOOD: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"Now listening on|Application started|Application bundle generation complete|[Cc]ompiled successfully|✔")
});
static INDENTED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s{2,}\S"));
static BAD: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\b(ERROR|Error:|error (TS|NG|CS)\d+|Unhandled exception|Exception:)|✘|✖"));
static WARNING: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\b(WARNING|Warning:)|▲"));
static NPM_NOISE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^npm (verbose|info|timing|http|sill)\b"));

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{AppKind, Variant};

    fn app(dotnet: bool) -> App {
        let kind = if dotnet {
            AppKind::Dotnet { project: "a.csproj".into(), launch_profile: "A".into(), swagger: None, args: Vec::new() }
        } else {
            AppKind::Npm { dir: "web".into(), variants: Vec::<Variant>::new() }
        };
        App {
            key: "a".into(),
            name: "A".into(),
            icon: None,
            nerd_icon: None,
            kind,
            tests: Vec::new(),
            migrations: None,
            env: Vec::new(),
            depends_on: Vec::new(),
            wait_for: Vec::new(),
            health: crate::profile::Health::default(),
            restart_on_crash: false,
            log_file: None,
            enabled: true,
        }
    }

    #[test]
    fn a_command_apps_own_patterns_colour_count_and_say_when_its_up() {
        let command = crate::profile::Command {
            run: vec!["worker".into()],
            cwd: String::new(),
            port: None,
            build: Vec::new(),
            install: Vec::new(),
            ready: crate::profile::Ready::Line("^Worker ready".into()),
            watch: Vec::new(),
            errors: vec!["^BOOM".into()],
            warnings: vec!["^careful".into()],
            frames: Some(r"at (?P<file>\S+\.py):(?P<line>\d+)".into()),
            requests: Vec::new(),
            calls: Default::default(),
            database: Default::default(),
            audit: None,
            preset: None,
            path: Vec::new(),
            tools: Vec::new(),
            compose: None,
            migrations: None,
            tests: None,
            setup: Vec::new(),
            install_from: Vec::new(),
        };
        let worker = App { kind: AppKind::Command(Box::new(command)), ..app(false) };
        let mut state = AppState::new("a");
        state.reset_for_start();
        let now = Instant::now();
        for line in ["starting", "BOOM it broke", "careful now"] {
            state.receive(&worker, line, now);
        }
        assert_eq!((state.errors, state.warnings, state.ready_line), (1, 1, None));
        state.receive(&worker, "Worker ready on 8000", now);
        assert_eq!(state.ready_line, Some(state.generation));
        let (number, _) = state.ready_at.unwrap();
        assert_eq!(
            state.output.numbered(number, number).next().map(|line| line.text.as_str()),
            Some("Worker ready on 8000")
        );
        state.receive(&worker, "Worker ready again", now);
        assert_eq!(state.ready_at.map(|(at, _)| at), Some(number), "the first one this run");
        assert!(state.frames().is_some_and(|frames| frames.is_match("at app/main.py:3")));
    }

    fn hues(app: &App, lines: &[&str]) -> (Vec<Hue>, AppState) {
        let mut state = AppState::new("a");
        let now = Instant::now();
        for line in lines {
            state.receive(app, line, now);
        }
        let hues =
            state.output.newest_first(0).map(|line| line.hue.unwrap()).collect::<Vec<_>>().into_iter().rev().collect();
        (hues, state)
    }

    #[test]
    fn aspnet_entries_and_their_indented_lines_share_a_colour() {
        let (hues, state) = hues(
            &app(true),
            &[
                "info: Microsoft.Hosting.Lifetime[14]",
                "      Now listening on: http://localhost:5000",
                "warn: Something[1]",
                "      details",
                "fail: Boom[2]",
                "      at Foo()",
            ],
        );
        assert_eq!(hues, [Hue::Cyan, Hue::Green, Hue::Yellow, Hue::DarkYellow, Hue::Red, Hue::Red]);
        assert_eq!((state.errors, state.warnings), (1, 1));
        assert!(state.flash_until.is_some(), "an error flashes the title");
    }

    #[test]
    fn npm_output_counts_red_and_yellow_lines() {
        let (hues, state) = hues(
            &app(false),
            &["npm verbose cli x", "ERROR in src/app.ts", "WARNING: budget", "\x1b[32mcompiled successfully\x1b[0m"],
        );
        assert_eq!(hues, [Hue::DarkGray, Hue::Red, Hue::Yellow, Hue::Green]);
        assert_eq!((state.errors, state.warnings), (1, 1));
    }

    #[test]
    fn a_scrolled_back_parsed_view_moves_by_entries_not_lines() {
        let mut state = AppState::new("a");
        state.view = ColumnView::Parsed;
        let now = Instant::now();
        for (line, hue) in
            [("info: Orders.Api[0]", Hue::Cyan), ("      Listing orders", Hue::Gray), ("ready", Hue::Gray)]
        {
            state.add_line(line, hue, now);
        }
        state.scroll = 1;
        state.add_line("ready", Hue::Gray, now);
        assert_eq!(state.scroll, 1, "a repeat is the same row");
        state.add_line("fail: Orders.Api[1]", Hue::Red, now);
        assert_eq!(state.scroll, 2, "a new entry");
        state.add_line("      it broke", Hue::Red, now);
        assert_eq!(state.scroll, 2, "a line of the newest entry");
        state.filter = LevelFilter::Errors;
        state.add_line("info: Orders.Api[2]", Hue::Cyan, now);
        assert_eq!(state.scroll, 2, "an entry the filter hides");
    }

    #[test]
    fn the_log_file_gets_every_line_and_the_last_run_is_kept() {
        let dir = crate::testing::TempDir::new("pane-log");
        let mut state = AppState::new("shop");
        state.open_log(dir.path()).unwrap();
        state.add_line("first run", Hue::Gray, Instant::now());
        state.flush_log();
        state.open_log(dir.path()).unwrap();
        state.add_line("second run", Hue::Gray, Instant::now());
        state.flush_log();
        assert_eq!(std::fs::read_to_string(dir.join("shop.log")).unwrap(), "second run\n");
        assert!(std::fs::read_to_string(dir.join("shop.prev.log")).unwrap().contains("first run"));
    }

    #[test]
    fn opening_again_without_output_keeps_the_last_real_run() {
        let dir = crate::testing::TempDir::new("pane-log-empty");
        let mut state = AppState::new("shop");
        state.open_log(dir.path()).unwrap();
        state.add_line("the run that crashed", Hue::Gray, Instant::now());
        state.flush_log();
        state.open_log(dir.path()).unwrap(); // lazyrunner opens again (an update), nothing runs
        state.open_log(dir.path()).unwrap(); // and again
        assert!(std::fs::read_to_string(dir.join("shop.prev.log")).unwrap().contains("the run that crashed"));
    }

    #[test]
    fn a_log_file_past_its_cap_starts_over() {
        let dir = crate::testing::TempDir::new("pane-log-cap");
        let mut state = AppState::new("shop");
        state.open_log(dir.path()).unwrap();
        for n in 0..10 {
            state.add_line(&format!("line {n} of a chatty app"), Hue::Gray, Instant::now());
        }
        state.flush_log();
        let current = std::fs::read_to_string(dir.join("shop.log")).unwrap();
        let previous = std::fs::read_to_string(dir.join("shop.prev.log")).unwrap();
        assert!(current.len() as u64 <= LOG_CAP, "{current:?}");
        assert!(current.ends_with("line 9 of a chatty app\n"), "{current:?}");
        assert!(previous.contains("of a chatty app"), "the full one is kept: {previous:?}");
    }
}
