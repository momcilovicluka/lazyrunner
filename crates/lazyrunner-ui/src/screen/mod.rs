//! The screen of a running project, as the PowerShell version draws it: the columns (or an overlay over them),
//! the panel below, the key reference on the whole screen. `Ui` is what the screen shows besides the controller's
//! state; `draw` puts both on a frame.

pub mod about;
pub mod actions;
pub mod adopted;
pub mod agent_chips;
pub mod audit;
mod audit_told;
pub mod bookmarks;
pub mod branch_changes;
pub mod branches;
mod build_fill;
pub mod bundle;
pub mod burst;
mod burst_motion;
mod burst_paint;
pub mod checklist;
pub mod code;
pub mod code_draw;
pub mod code_search;
pub mod columns;
pub mod compare;
pub mod compare_all;
mod compare_all_paint;
mod compare_paint;
pub mod compare_suites;
mod compare_suites_paint;
pub mod copy;
pub mod coverage;
pub mod crashes;
pub mod database;
pub mod database_files;
pub mod database_jobs;
pub mod db_rows;
pub mod db_sync;
pub mod diagnostics;
pub mod diagnostics_files;
pub mod diagnostics_paint;
pub mod diff;
pub mod dive;
pub mod divergence;
pub mod durations;
pub mod editor;
pub mod events;
pub mod faults;
pub mod flame;
pub mod fold;
pub mod follow;
pub mod gate_motion;
pub mod ghost;
pub mod graph;
pub mod health;
pub mod health_draw;
pub mod health_runtime;
pub mod heatmap;
pub mod heatmap_motion;
pub mod heatmap_paint;
pub mod held;
pub mod hidden_lines;
pub mod icons;
pub mod jobs;
pub mod jobs_motion;
pub mod jumps;
pub mod key_clash;
pub mod key_editor;
pub mod key_editor_draw;
pub mod key_names;
pub mod key_reference;
pub mod keymap;
pub mod keymap_presets;
pub mod keys;
mod last_run;
pub mod launch;
pub mod line_digits;
pub mod link_card;
pub mod links;
pub mod lint;
pub mod list_filter;
pub mod log_levels;
pub mod low_memory;
pub mod magi;
pub mod marks;
pub mod migrations;
pub mod migrations_rail;
pub mod minimap;
pub mod motion;
pub mod mouse;
pub mod overlays;
pub mod palette;
pub mod panel;
pub mod parsed;
pub mod phases;
pub mod ports;
pub mod problems;
pub mod pull_graph;
pub mod pull_view;
pub mod rail;
pub mod rail_density;
pub mod rail_motion;
pub mod readable;
pub mod reload;
pub mod repeat;
pub mod request_waterfall;
pub mod requests;
pub mod save_points;
pub mod save_rail;
pub mod screen_keys;
pub mod screens;
mod scrub;
pub mod seen;
pub mod seg;
pub mod select;
pub mod seq_web;
pub mod session;
pub mod settings_change;
pub mod settings_diff;
pub mod settings_draw;
pub mod settings_init;
pub mod settings_keys;
pub mod settings_move;
pub mod settings_rows;
pub mod settings_search;
pub mod settings_view;
pub mod share;
pub mod sheet;
pub mod slim;
pub mod slot_chip;
pub mod snapshot;
pub mod source_form;
pub mod sources;
pub mod spec;
pub mod spinner;
pub mod stack;
pub mod status;
pub mod suite_cause;
mod suite_frames;
pub mod suite_impact;
pub mod suite_runs;
pub mod suites;
pub mod task_chips;
#[cfg(test)]
mod tests;
pub mod theme;
pub mod theme_picker;
pub mod timeline;
pub mod timeline_strip;
pub mod viewbar;
pub mod worktree_board;
pub mod worktree_db;
pub mod worktree_new;
pub mod worktrees;

use std::cell::RefCell;
use std::collections::HashMap;

/// A figure rolling to its value (`Ui::roll`).
#[derive(Clone, Copy, Debug)]
struct Roll {
    shown: f64,
    at: Instant,
    target: f64,
    changed: Option<(Instant, bool)>,
}

/// A change of more than this share is tinted (a figure's every small wobble isn't).
const ROLL_SIGNIFICANT: f64 = 0.1;
/// How long a changed figure stays tinted.
const ROLL_TINT: std::time::Duration = std::time::Duration::from_millis(700);
/// The figures whose rolling steps the screen on (by their ids' start): the tests' counts, a column's response time.
const ROLLED: [&str; 2] = ["tests:", "response:"];
use std::path::PathBuf;
use std::time::{Duration, Instant};

use lazyrunner_core::changelog::{self, Line};
use lazyrunner_core::config::Toggle;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::secrets::Entry;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;

use seg::{Seg, seg as s};
use theme::{C, Theme};
use unicode_width::UnicodeWidthStr;

const MIN_SIZE: (u16, u16) = (60, 15);
/// The theme picker's panel: a third of the width, within these.
const THEME_PANEL: (usize, usize) = (30, 40);
/// The least room a selected row's scrolling tail gets; with less, more of the row scrolls.
const MIN_SCROLLING_TAIL: usize = 12;
/// The PowerShell version redrew every 100 ms; its frame-counted animations (spinners, glints, blinking cursors)
/// keep that pace here at any frame rate.
const ANIMATION_TICK: Duration = Duration::from_millis(100);

/// / in a column: the query, and the match it is on.
#[derive(Clone, Debug, Default)]
pub struct Search {
    pub typing: bool,
    pub query: String,
    pub key: String,
    /// The matching line (0 = the oldest line kept).
    pub index: Option<usize>,
    pub note: String,
    pub position: usize,
    pub total: usize,
    /// Tab while typing: the column shows only the matching lines, a line either side as context.
    pub filter: bool,
    /// Alt+r: the query is a regular expression; Alt+c: its case counts.
    pub regex: bool,
    pub case: bool,
    /// The regular expression, compiled; why it didn't (then it searches as plain text).
    pattern: Option<regex::Regex>,
    pub invalid: Option<String>,
}

impl Search {
    /// Whether `text` matches: the regular expression (Alt+r), else the query as typed; any case unless Alt+c.
    pub fn matches(&self, text: &str) -> bool {
        if self.query.is_empty() {
            return false;
        }
        if let Some(pattern) = &self.pattern {
            return pattern.is_match(text);
        }
        if self.case { text.contains(&self.query) } else { columns::contains_ignore_case(text, &self.query) }
    }

    /// Compiles the query again once it or a switch changed.
    pub fn refresh(&mut self) {
        (self.pattern, self.invalid) = (None, None);
        if !self.regex || self.query.is_empty() {
            return;
        }
        match regex::RegexBuilder::new(&self.query).case_insensitive(!self.case).build() {
            Ok(pattern) => self.pattern = Some(pattern),
            Err(error) => {
                let why = error.to_string().lines().last().unwrap_or_default().trim().to_string();
                self.invalid = Some(why.trim_start_matches("error: ").to_string());
            }
        }
    }

    /// The switches that are on, as the panel says them: "filtered · regex · case".
    pub fn switches(&self) -> String {
        let on = [(self.filter, "filtered"), (self.regex, "regex"), (self.case, "case")];
        on.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect::<Vec<_>>().join(" · ")
    }
}

pub enum Overlay {
    Palette {
        query: String,
        index: usize,
    },
    Help,
    Menu {
        index: usize,
    },
    Settings {
        index: usize,
    },
    /// `,` then `Tab`: every setting and the profile, edited in lazyrunner (#115).
    AllSettings(Box<settings_view::View>),
    Checklist(Box<checklist::Checklist>),
    Changelog {
        lines: Vec<Line>,
        top: usize,
        /// The version it was last opened at: what's newer is marked.
        seen: Option<String>,
    },
    /// `E`: every app's errors and warnings, grouped (#98).
    Problems(Box<problems::View>),
    /// `D`: how long builds, starts and npm ci took over their last runs.
    /// `D`: the durations; the picked item, and when it was picked (its chart grows in).
    Durations {
        index: usize,
        picked: Instant,
    },
    /// `'`: the bookmarks, then every column's marks; the selected one.
    Marks {
        index: usize,
        /// The note being written for the selected mark or bookmark (`a`).
        note: Option<String>,
        /// The name being typed to keep the selected mark as a bookmark (`b`), and when its input opened (#84).
        naming: Option<(String, Instant)>,
        /// The selected bookmark's kept lines are shown (`Enter` on one from an earlier run).
        kept: bool,
    },
    /// `~`: every app's output in the order it came.
    Timeline(timeline::View),
    /// `x` then `p`: what an app runs on (its launch profiles, its npm variants); the selected one.
    Launch {
        app: usize,
        index: usize,
    },
    /// `Alt+g`: what changed for running on the last branch switch (#104); the picked change.
    BranchChanges {
        index: usize,
        open: bool,
    },
    /// `Alt+w`: the repo's worktrees (#36); the picked one, the `/` filter over them, and the new worktree's form
    /// (`n`); the tab showing, and the branch picked on the Branches tab with its own filter.
    Worktrees {
        index: usize,
        filter: list_filter::ListFilter,
        form: Option<Box<worktree_new::Form>>,
        tab: branches::Tab,
        branch: branches::Pick,
    },
    /// `Alt+j`: the background jobs (#120); its tab, the row picked on each, a failed job's exception open.
    Jobs(Box<jobs::View>),
    Lint(Box<lint::View>),
    /// `Alt+.`: the last few repeatable actions; the picked one.
    Repeats {
        index: usize,
    },
    /// `Alt+q`: a shared app's public URL as a QR code.
    ShareQr {
        app: usize,
    },
    /// An agent's chip clicked (#36): its last calls, by its place among the chips.
    Agents {
        index: usize,
    },
    /// `Alt+x`: an app's crashes this session, and when it opened.
    Crashes {
        app: usize,
        opened: Instant,
    },
    /// `Alt+l`: a .NET app's log levels (#101); the picked category and level.
    LogLevels {
        app: usize,
        index: usize,
        level: usize,
    },
    /// `Alt+h`: the kinds of lines a column leaves out, or could.
    HiddenLines(Box<hidden_lines::View>),
    /// `, A z`: the diagnostics zips, what's inside one, a clean-up (#131).
    Diagnostics(Box<diagnostics::View>),
    /// `x` then `e`: what an app is started with; the picked variable, when Space showed it, the override being
    /// typed, whether only the overrides show, and the override saved last (its row flashes).
    Sheet {
        app: usize,
        index: usize,
        shown: Option<Instant>,
        typing: Option<sheet::Typing>,
        only: bool,
        saved: Option<(String, Instant)>,
    },
    /// `A`: outdated and vulnerable packages; the selected app, the picked package, whether the packages have the
    /// keys, whether only the vulnerable ones show, whether it asks before `i` installs a fix, what `/` filters the
    /// packages' names by (and whether it's being typed), when it opened (its rows come in one after another), and
    /// when `y` last copied a fix (the command lights up).
    Audit {
        app: usize,
        index: usize,
        packages: bool,
        only: bool,
        confirm: bool,
        /// `I` asks which of the app's fixes to install together.
        batch: bool,
        /// `e`: each vulnerable package's advisory on a line under it.
        expanded: bool,
        filter: String,
        typing: bool,
        opened: Instant,
        copied: Option<Instant>,
    },
    /// `P`: the port map; the picked port, whether `!` asks before stopping what holds it, when `y` last copied what
    /// frees the reserved ranges, when it opened (the strip fills, the rows come in), and the app whose port is being
    /// freed, since when.
    Ports {
        index: usize,
        confirm: bool,
        copied: Option<Instant>,
        opened: Instant,
        stopping: Option<(String, Instant)>,
    },
    /// `K`, then Tab: the code map.
    Code(Box<code::View>),
    /// `K`: the stack map; the picked box, and when it opened (the edges draw in).
    Stack {
        index: usize,
        opened: Instant,
    },
    /// `f` on the stack map: faults on an app's calls (#105).
    Faults(Box<faults::View>),
    /// `Alt+p`, or `p` on a Health card or a Map box: an app's CPU as a flame chart (#83).
    Flame(Box<flame::View>),
    /// `K`, then Tab twice: the stack's health (#35); the picked card (then the slowest endpoints), and when it opened.
    Health {
        index: usize,
        opened: Instant,
    },
    /// `M`: the EF Core migrations; the selected context, and the migration chosen in it (`l`).
    Migrations {
        index: usize,
        picking: Option<usize>,
    },
    /// `p` on the database screen: a source to pull from, or its password (#110).
    Pull(Box<pull_view::Card>),
    /// The y/n box before migrations are applied or reverted.
    Confirm(Box<migrations::Confirm>),
    /// `O`: which place in code to open, when a stack has more than one of the app's own (#107).
    Places {
        places: Vec<editor::Place>,
        index: usize,
        /// When the picked place was opened: the box stays a moment for it to show (none with reduced motion).
        opening: Option<Instant>,
    },
    /// `y`: what to copy from the focused app's output.
    Copy {
        index: usize,
    },
    /// `i`: npm ci or npm install, for the npm app it installs.
    Install {
        index: usize,
    },
    /// `H`: the HTTP requests the apps served.
    Requests(Box<requests::View>),
    /// `V`: the structured events the apps sent.
    Events(Box<events::View>),
    /// `C` on a request: how another worktree's app answers it (#118).
    Compare(Box<compare::View>),
    /// `C` on the endpoints: how another worktree's apps answer each of them (#118).
    CompareAll(Box<compare_all::View>),
    /// `b` on a request: the same request many times over, several at once (#121).
    Burst(Box<burst::View>),
    /// `C` on a suite: how it does in another worktree (#118).
    CompareSuites(Box<compare_suites::View>),
    /// `T`: the test suites; the selected one, how far its details are scrolled, and the test picked in it (`l`).
    Tests {
        index: usize,
        scroll: usize,
        picking: Option<usize>,
    },
    /// `t`: the theme picker; `original` is the theme Esc puts back, `own` this project's own theme, if it has one.
    Themes {
        query: String,
        index: usize,
        original: String,
        own: Option<String>,
    },
    /// `, A`: the About box; the selected link.
    About {
        index: usize,
    },
    /// The word typed whole in the palette: how far the checkout has drifted, and when the meter opened.
    Divergence {
        reading: Option<lazyrunner_core::run::divergence::Divergence>,
        opened: Instant,
    },
}

impl Overlay {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Palette { .. } => "palette",
            Self::Help => "help",
            Self::Menu { .. } => "menu",
            Self::Settings { .. } => "settings",
            Self::AllSettings(_) => "all settings",
            Self::Checklist(_) => "checklist",
            Self::Changelog { .. } => "changelog",
            Self::Durations { .. } => "durations",
            Self::Faults(_) => "faults",
            Self::Problems(_) => "problems",
            Self::Marks { .. } => "marks",
            Self::Sheet { .. } => "sheet",
            Self::Launch { .. } => "launch",
            Self::LogLevels { .. } => "log levels",
            Self::HiddenLines(_) => "hidden lines",
            Self::Diagnostics(_) => "diagnostics",
            Self::Repeats { .. } => "repeats",
            Self::ShareQr { .. } => "qr code",
            Self::Crashes { .. } => "crashes",
            Self::Agents { .. } => "agents",
            Self::BranchChanges { .. } => "branch changes",
            Self::Worktrees { .. } => "worktrees",
            Self::Jobs(_) => "jobs",
            Self::Lint(_) => "lint",
            Self::Timeline(_) => "timeline",
            Self::Tests { .. } => "tests",
            Self::Requests(_) => "requests",
            Self::Events(_) => "events",
            Self::Compare(_) => "compare",
            Self::CompareAll(_) => "compare_all",
            Self::Burst(_) => "burst",
            Self::CompareSuites(_) => "compare_suites",
            Self::Install { .. } => "install",
            Self::Copy { .. } => "copy",
            Self::Places { .. } => "places",
            Self::Audit { .. } => "audit",
            Self::Ports { .. } => "ports",
            Self::Stack { .. } => "stack",
            Self::Code(_) => "code",
            Self::Health { .. } => "health",
            Self::Flame(_) => "profile",
            Self::Migrations { .. } => "migrations",
            Self::Confirm(_) => "confirm",
            Self::Pull(_) => "pull",
            Self::Themes { .. } => "themes",
            Self::About { .. } => "about",
            Self::Divergence { .. } => "divergence",
        }
    }
}

/// d: the database picker.
pub struct Picker {
    pub path: PathBuf,
    pub groups: Vec<(String, Vec<Entry>)>,
    pub group: usize,
    pub index: usize,
    pub top: usize,
    pub filter: String,
    pub filtering: bool,
    /// n: the name of a new database being typed.
    pub new_name: Option<String>,
}

impl Picker {
    /// The current key's entries, narrowed by the / filter.
    pub fn entries(&self) -> Vec<Entry> {
        let entries = self.groups.get(self.group).map(|(_, entries)| entries.clone()).unwrap_or_default();
        if self.filter.is_empty() {
            return entries;
        }
        entries.into_iter().filter(|entry| columns::contains_ignore_case(&entry.label, &self.filter)).collect()
    }

    pub fn active_index(&self) -> usize {
        self.groups.get(self.group).and_then(|(_, entries)| entries.iter().position(|entry| entry.active)).unwrap_or(0)
    }
}

/// How the screen ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exit {
    Quit,
    /// Open lazyrunner again on `root` (another project, or this one with its profile reloaded).
    Reopen {
        root: PathBuf,
        start: bool,
    },
}

pub struct Ui {
    pub focus: usize,
    pub zoom: bool,
    pub search: Option<Search>,
    pub overlay: Option<Overlay>,
    pub picker: Option<Picker>,
    /// Who makes lazyrunner, for the About box (read again each time it opens).
    pub contributors: lazyrunner_core::contributors::Contributors,
    /// The update check `u` in the About box runs.
    pub update_check: Option<about::UpdateCheck>,
    /// The commands run from the palette lately, newest first (their keys), read when it opens.
    pub recent_commands: Vec<String>,
    /// Where you were before each jump (Ctrl+O back, Alt+→ forward).
    pub jumps: jumps::Jumps,
    /// Follow mode (F): the screen follows an agent, your keys rest.
    pub follow: follow::Follow,
    /// When the user last pressed a key, clicked or scrolled: an agent's press_keys waits while they type in a prompt.
    pub user_key_at: Option<std::time::Instant>,
    /// The key held down: its repeats act only when they move.
    pub held: held::Held,
    /// What spins while something runs: `"spinner"` in the settings, or lazyrunner's own.
    pub spinner: spinner::Spinner,
    /// The start sheet's rows as last built.
    pub sheet_built: sheet::Built,
    /// The copy box's counts as last gathered, and for what output.
    pub copy_counts: Option<(copy::Gathered, Vec<(usize, usize)>)>,
    /// Each column's rail map, drawn again only when its lines change.
    pub rails: rail::Maps,
    /// What moves on the rails: an ember to a new error, the shimmer back to live, a search's pulse.
    pub rail_motion: rail_motion::Effects,
    /// Each column's diff mode (Alt+d: what's new since its last run), by its app's key.
    pub diffs: std::collections::HashMap<String, diff::Diff>,
    /// Which suites the tests view lists (`v`).
    pub tests_only: suites::Only,
    /// The run `[` `]` picked in the tests view, runs back from the newest.
    pub tests_run: Option<usize>,
    /// The tests view's filter by name (`/`), and whether it's being typed.
    pub tests_query: String,
    /// `/` on the migrations, the ports and the durations.
    pub list_filter: list_filter::ListFilter,
    pub tests_typing: bool,
    /// The suite the tests view's details were last of, and when it was picked (the details wipe in).
    pub tests_detail: Option<(Option<String>, Instant)>,
    /// What the tests view saw of what changes affect (#78).
    pub tests_impact: suite_impact::Seen,
    /// Where the stack map's dots are along their edges (K, #51).
    pub stack_dots: stack::Dots,
    /// The Stack screen's tab used last: `K` opens on it.
    pub stack_tab: stack::Tab,
    /// The word typed whole in the palette: the stack map as a wireframe.
    pub dive: bool,
    /// The Health tab's cards across, as last drawn (j k move a row).
    pub health_columns: usize,
    /// What the Health tab's cards chart (`v`), by its place in `health_draw::Chart::ALL`.
    pub health_chart: usize,
    /// How the Health tab orders its cards (`s`), by its place in `health::SORTS`; the target `,` edits.
    pub health_sort: usize,
    /// The rows of the box the last frame drew over its context (it wipes closed from them).
    pub last_box: Option<Vec<Vec<Seg>>>,
    /// The requests view's slot of requests running now (steady in height, finished ones staying a moment).
    pub requests_running: request_waterfall::Running,
    /// The request whose timeline last opened, and when (its playhead sweeps from then, #97).
    pub waterfall_seen: Option<(u64, Instant)>,
    /// The screen shown last frame, and the last switch: from which to which, when (the new one slides in).
    pub last_screen: Option<screens::Screen>,
    pub screen_change: Option<(screens::Screen, screens::Screen, Instant)>,
    /// When a key did nothing: the hints shake once.
    pub shake_at: Option<Instant>,
    /// The key reference's filter (`/`), whether it's being typed, and how often each key ran an action this session.
    pub help_filter: String,
    /// The database screen's servers, answering or not (checked as it opens).
    pub db_reach: Option<database::Reachability>,
    /// The database screen's rows coming in and answers flashing.
    pub db_motion: database::Motion,
    /// The database screen's save points: the rail's keys, the picked one, their motion (#110).
    pub save_view: save_points::View,
    /// The database screen's files, and its copies, backups, exports and imports as they move (#110).
    pub files_view: database_files::View,
    /// The database screen's pull: the graph's keys, the picked step, its motion (#110).
    pub pull_view: pull_view::View,
    /// The database screen's sources: the section's keys, the row picked, the servers open, their motion (#114).
    pub sources_view: sources::View,
    /// The profile's changes not saved yet, made in the settings editor or by an agent (#115).
    pub profile_draft: Option<lazyrunner_core::settings::draft::Draft>,
    /// Reads the system clipboard (`Ctrl+V` in the add-source form; the tests swap this for their own text).
    pub paste: copy::Paste,
    /// The resumed apps whose columns fade in once they run, and the fades under way, by app (#85).
    pub restoring: Vec<String>,
    pub fades: HashMap<String, Instant>,
    pub help_typing: bool,
    /// The key reference's first line shown, and whether it's longer than the screen (its last frame says).
    pub help_top: usize,
    pub help_scrolls: bool,
    pub key_counts: HashMap<String, usize>,
    pub health_edit: Option<health::Editing>,
    /// What moves on the Health cards' runtime rows and charts (#119).
    pub health_runtime: health_runtime::Motion,
    /// The capture whose chart opened on its own (#83), by when it was done.
    pub profile_seen: Option<Instant>,
    /// What each view had when it was last open: the panel's chips say what's new since.
    pub seen: seen::Seen,
    /// The apps' errors and warnings grouped, as the Problems screen (`E`) and its chip count them.
    pub problems: problems::Cache,
    /// What `.` does again: the last action that changed something (#103).
    pub again: Option<repeat::Again>,
    /// What the open box asks to move with a command app's own tool, by context: back or on, and the migrations (#95).
    pub asked_to_move: Vec<(String, (bool, Vec<String>))>,
    /// The branch changes whose fix ran (`Alt+g`), and the branch whose changes the status chip slid in for, when.
    pub branch_fixes: std::collections::HashSet<String>,
    pub branch_chip: Option<(String, Instant)>,
    /// The worktree's slot whose port chips rolled in (#36), and when they started to.
    pub slot_chip: Option<(u16, Instant)>,
    /// The agents that called lately, their chips in the panel's header (#36).
    pub agent_chips: agent_chips::Chips,
    /// What each agent in the worktree list was doing as a row last showed it, and since when (it cross-fades).
    pub board: worktree_board::Board,
    /// What moves in the worktree list's databases: chips coming and going, the sharing line's pulse (#36).
    pub worktree_db: worktree_db::Motion,
    /// What moves on the worktree list's Branches tab, and the panel's branch chip after a switch there (#36).
    pub branches: branches::Motion,
    /// What moves on the background jobs' overlay and the panel's chip for them (#120), and its note.
    pub jobs: jobs_motion::Motion,
    /// The last few repeatable actions (`Alt+.`), a count's digit and when, and a counted test run's runs left.
    pub again_history: Vec<repeat::Again>,
    pub count_prefix: Option<(u32, Instant)>,
    pub repeat_left: Option<(repeat::Again, usize, Instant)>,
    /// The running .NET apps' OpenAPI documents, as the requests view's spec tab reads them (#100).
    pub specs: spec::Specs,
    /// The spec tab's values per endpoint and its last send's answer.
    pub spec_memory: spec::Memory,
    /// The heatmap tab: what it shows, its cursor, its grid and what moves (#122).
    pub heatmap: heatmap::State,
    /// The worktree a request was last compared with: the default the next time.
    pub compared_with: Option<PathBuf>,
    /// The comparisons being sent, their view open or not.
    pub comparing: Vec<compare::Sent>,
    /// Every endpoint being compared or compared last, its view open or not.
    pub compare_all: compare_all::State,
    /// The burst under way or the last one, its view open or not, and how its form was last filled in.
    pub burst: burst::State,
    /// The suite compared with another worktree's, its view open or not.
    pub suites_compared: compare_suites::State,
    /// The tunnels' public URLs already copied (#102).
    pub shared: Vec<String>,
    /// When each app's public URL was copied (its host shimmers).
    pub tunnel_copied: HashMap<String, Instant>,
    /// Each app's state as its title last showed it, and its last change (the title's motion).
    pub phases: phases::Phases,
    /// The panel's newest log line, and when it came (it slides in).
    pub log_newest: Option<(String, Instant)>,
    /// Requests sent again (p in the requests view): how each went, once it has.
    pub replays: Vec<std::sync::mpsc::Receiver<(lazyrunner_core::output::Hue, String)>>,
    /// A diagnostics zip being written.
    pub zip_writing: Option<diagnostics::Writing>,
    /// `L` was pressed: the loop opens the git tool.
    pub git_tool_wanted: bool,
    /// `Enter` on a worktree (#36): the loop switches lazyrunner to it.
    pub switch_root: Option<PathBuf>,
    /// `Enter` on a headless lazyrunner's worktree (#36): the loop takes it over - its checkout and its channel.
    pub take_over: Option<(PathBuf, String)>,
    /// The worktree lazyrunner just switched to - its name and colour - and when: the columns wipe in, the rule
    /// flashes its name.
    pub worktree_switched: Option<(String, C, Instant)>,
    /// The mark `[` / `]` jumped to last: its column and line, where the next jump goes on from.
    pub mark_at: Option<(usize, usize)>,
    /// The entries unfolded in the parsed views (`Enter`): their app's key and their first line's number.
    pub unfolded: std::collections::HashSet<(String, u64)>,
    /// What `v` did to a column, by its app's key, and when: its title says it a moment.
    pub views_said: HashMap<String, (String, Instant)>,
    /// The git tool has the terminal (its name): nothing is drawn, and quitting or switching versions waits.
    pub away: Option<String>,
    pub pending_g: Option<Instant>,
    /// Where each clickable thing was in the last frame, and the last click (a second one soon after is a double).
    pub hits: Vec<mouse::Hit>,
    /// The links on screen in the last frame (what a `Target::Link` points at).
    pub links: Vec<lazyrunner_core::links::Target>,
    /// The fields named in messages on screen in the last frame (what a `Target::Field` points at, #115).
    pub field_links: Vec<String>,
    /// A field to open in the settings editor once the startup checklist has closed (Enter on the doctor's row that
    /// names it), or that `lazyrunner settings <field>` asked for.
    pub open_field: Option<String>,
    /// Starts a program without waiting (the editor for a link); tests swap it for one that only records.
    pub launcher: fn(&std::path::Path, &[String]) -> bool,
    /// Shows a file in the file manager (a diagnostics zip); tests swap it for one that only records.
    pub revealer: fn(&std::path::Path) -> bool,
    pub last_click: Option<(Instant, u16, u16)>,
    /// The text the mouse is selecting in a column.
    pub selection: Option<select::Selection>,
    /// A plain click on a link that needs Alt said so (once).
    pub link_hint_shown: bool,
    /// What the mouse pointer is over (the tests view marks it).
    pub hover: Option<mouse::Target>,
    /// The view (tests, requests) a box or the database picker was opened from: it comes back when that closes.
    pub behind: Option<Overlay>,
    /// When `, A v` last took a snapshot of the run (its shutter, the panel's chip).
    pub snapshot: Option<Instant>,
    /// Ctrl+R's show while it plays.
    pub reload: Option<reload::Show>,
    /// Ctrl+R: the loop sets the terminal up again (screen, mouse, tab, colours) before the next frame.
    pub reset_terminal: bool,
    pub started: Instant,
    /// The time of the frame being drawn (fixed in tests).
    pub now: Instant,
    pub body_rows: usize,
    /// The focused column's width (search centres a match by its wrapped rows).
    pub focus_cells: usize,
    /// "Checking for source changes…": shown for a frame before an action that fingerprints the source runs.
    pub busy: Option<&'static str>,
    /// The action waiting for that frame.
    pub deferred: Option<actions::Run>,
    pub height: usize,
    pub themes: Vec<Theme>,
    pub theme: Theme,
    /// When `theme` last changed (the picker's preview too).
    pub theme_changed: Instant,
    /// A theme was just kept: it ripples out over the screen.
    pub theme_ripple: Option<theme_picker::Ripple>,
    /// The selected row scrolling sideways because it doesn't fit its box, and since when (a new one starts over).
    pub marquees: RefCell<HashMap<String, (Instant, bool)>>,
    pub user_themes: Option<PathBuf>,
    pub exit: Option<Exit>,
    /// An installed lazyrunner version to switch to once nothing is in the way (the apps are handed over to it).
    pub switch_to: Option<String>,
    /// What keeps it from switching, as the log said it last.
    pub switch_waits: Option<String>,
    /// The version this process installed that lazyrunner already saw to (it switches to it, or said how).
    pub update_noticed: Option<String>,
    /// What's new since the last version this machine ran (shown once, in the checklist).
    pub whats_new: Vec<changelog::Entry>,
    /// Opens a link or a file (the default app); tests swap it for one that only records.
    pub opener: fn(&str) -> bool,
    /// The machine's memory in MB, for the Health tab's capacity bar (the tests' is fixed).
    pub machine_memory: fn() -> f32,
    /// Copies to the clipboard (`y`); tests swap it for one that only records.
    pub clipboard: copy::Clipboard,
    /// The reducedMotion setting (`, f`), read at every frame: nothing blinks, spins, glides or fades.
    pub reduced_motion: bool,
    /// Whether the terminal has the focus, once it has said (focus reports): a notification is for when it hasn't.
    pub terminal_focused: Option<bool>,
    /// The last startup checklist's results, and when it finished (for an agent's get_view checks).
    pub last_checks: Option<(Instant, Vec<checklist::Item>)>,
    /// The nerdIcons setting (`, i`), read at every frame: Nerd Font icons in the chrome.
    pub nerd: bool,
    /// The keys as bound (#88): `keys.json`'s preset and the user's bindings.
    pub keymap: keymap::Keymap,
    /// Every screen's folded groups (#113, #116), kept while lazyrunner runs.
    pub folds: fold::Folds,
    /// The short effects that answer input: flashes, boxes opening, widths and scrolling gliding.
    pub motion: motion::Motion,
    /// A key that ended the startup checklist: the loop runs it as soon as the checklist is gone.
    pub replay: Option<crossterm::event::KeyEvent>,
    /// MAGI mode (`Alt+3`), for the session.
    pub magi: magi::Magi,
    bars: HashMap<String, (f64, Instant)>,
    /// Figures rolling to their new values: what each shows, when it last moved, and when and which way it last
    /// changed.
    rolls: HashMap<String, Roll>,
}

impl Ui {
    pub fn new(controller: &Controller, user_themes: Option<PathBuf>, now: Instant) -> (Self, Vec<String>) {
        let (themes, warnings) = theme::load(user_themes.as_deref());
        let mut ui = Self {
            focus: 0,
            zoom: false,
            search: None,
            overlay: None,
            picker: None,
            contributors: lazyrunner_core::contributors::built_in(),
            update_check: None,
            recent_commands: Vec::new(),
            jumps: jumps::Jumps::default(),
            follow: follow::Follow::default(),
            user_key_at: None,
            held: held::Held::default(),
            spinner: spinner::Spinner::default(),
            sheet_built: sheet::Built::default(),
            copy_counts: None,
            rails: rail::Maps::default(),
            rail_motion: rail_motion::Effects::default(),
            diffs: std::collections::HashMap::new(),
            tests_only: suites::Only::All,
            tests_run: None,
            tests_query: String::new(),
            list_filter: list_filter::ListFilter::default(),
            tests_typing: false,
            tests_detail: None,
            tests_impact: suite_impact::Seen::default(),
            stack_dots: stack::Dots::default(),
            stack_tab: stack::Tab::default(),
            dive: false,
            health_columns: 1,
            health_chart: 0,
            health_sort: 0,
            last_box: None,
            requests_running: request_waterfall::Running::default(),
            waterfall_seen: None,
            last_screen: None,
            screen_change: None,
            shake_at: None,
            help_filter: String::new(),
            db_reach: None,
            db_motion: database::Motion::default(),
            save_view: save_points::View::default(),
            files_view: database_files::View::default(),
            pull_view: pull_view::View::default(),
            sources_view: sources::View::default(),
            profile_draft: None,
            paste: copy::from_clipboard,
            restoring: Vec::new(),
            fades: HashMap::new(),
            help_typing: false,
            help_top: 0,
            help_scrolls: false,
            key_counts: HashMap::new(),
            health_edit: None,
            health_runtime: health_runtime::Motion::default(),
            profile_seen: None,
            seen: seen::Seen::default(),
            problems: problems::Cache::default(),
            again: None,
            asked_to_move: Vec::new(),
            branch_fixes: std::collections::HashSet::new(),
            branch_chip: None,
            slot_chip: None,
            agent_chips: agent_chips::Chips::default(),
            board: worktree_board::Board::default(),
            worktree_db: worktree_db::Motion::default(),
            branches: branches::Motion::default(),
            jobs: jobs_motion::Motion::default(),
            again_history: Vec::new(),
            count_prefix: None,
            repeat_left: None,
            specs: spec::Specs::new(),
            spec_memory: spec::Memory::default(),
            heatmap: heatmap::State::default(),
            compared_with: None,
            comparing: Vec::new(),
            compare_all: compare_all::State::default(),
            burst: burst::State::default(),
            suites_compared: compare_suites::State::default(),
            shared: Vec::new(),
            tunnel_copied: HashMap::new(),
            phases: phases::Phases::default(),
            log_newest: None,
            replays: Vec::new(),
            zip_writing: None,
            git_tool_wanted: false,
            switch_root: None,
            take_over: None,
            worktree_switched: None,
            mark_at: None,
            unfolded: std::collections::HashSet::new(),
            views_said: HashMap::new(),
            away: None,
            pending_g: None,
            hits: Vec::new(),
            links: Vec::new(),
            field_links: Vec::new(),
            open_field: None,
            launcher: links::launch,
            revealer: links::reveal,
            last_click: None,
            selection: None,
            link_hint_shown: false,
            hover: None,
            behind: None,
            snapshot: None,
            reload: None,
            reset_terminal: false,
            started: now,
            now,
            body_rows: 20,
            focus_cells: 40,
            busy: None,
            deferred: None,
            height: 40,
            theme: themes[0].clone(),
            theme_changed: now,
            theme_ripple: None,
            marquees: RefCell::new(HashMap::new()),
            themes,
            user_themes,
            exit: None,
            switch_to: None,
            switch_waits: None,
            update_noticed: None,
            whats_new: Vec::new(),
            opener: status::open,
            machine_memory: lazyrunner_core::metrics::machine_memory_mb,
            clipboard: copy::to_clipboard,
            reduced_motion: controller.setting(Toggle::ReducedMotion),
            terminal_focused: None,
            last_checks: None,
            nerd: controller.setting(Toggle::NerdIcons),
            keymap: keymap::Keymap::default(),
            folds: fold::Folds::default(),
            motion: motion::Motion::default(),
            replay: None,
            magi: magi::Magi::default(),
            bars: HashMap::new(),
            rolls: HashMap::new(),
        };
        let wanted = controller.config["theme"].as_str().unwrap_or("default").to_string();
        ui.set_theme(&wanted);
        let mut warnings = warnings;
        warnings.extend(ui.load_keymap(controller, key_clash::Place::here()));
        (ui, warnings)
    }

    /// Reads `keys.json` (again), where lazyrunner runs `place`: what it says that lazyrunner doesn't know, not
    /// reported before.
    pub fn load_keymap(&mut self, controller: &Controller, place: key_clash::Place) -> Vec<String> {
        let path = keymap::path_beside(&controller.paths().config_file);
        let (mut loaded, problems) = keymap::Keymap::load(path, place);
        loaded.remember_said(&self.keymap);
        let unsaid = loaded.unsaid(problems);
        self.keymap = loaded;
        unsaid
    }

    /// The PowerShell version's frame count: one every 100 ms, for what steps (spinners, sparkles, blinking).
    pub fn tick(&self) -> u64 {
        (self.now.saturating_duration_since(self.started).as_millis() / ANIMATION_TICK.as_millis()) as u64
    }

    /// The time since lazyrunner opened, in seconds, for what flows instead of stepping.
    pub fn seconds(&self) -> f64 {
        self.now.saturating_duration_since(self.started).as_secs_f64()
    }

    /// Uses theme `id` (the first theme when there is none by that id; none at all with NO_COLOR).
    pub fn set_theme(&mut self, id: &str) {
        let found = self.themes.iter().find(|theme| theme.id == id).unwrap_or(&self.themes[0]).clone();
        self.theme_changed = self.now;
        self.theme = if theme::no_color() {
            let mut plain = Theme::no_color();
            plain.id = found.id; // the theme still counts as chosen, it just has no colours
            plain
        } else {
            found
        };
    }

    /// A figure rolling to `target` (half the way per tick, either way; from 0 the first time when `from_zero`), and
    /// a tint for a moment after it changed: green when it got better, red when worse (`lower_is_better`).
    pub fn roll(&mut self, id: &str, target: f64, from_zero: bool, lower_is_better: bool) -> (f64, Option<C>) {
        let now = self.now;
        let target = if target.is_finite() { target } else { 0.0 };
        let start = if from_zero { 0.0 } else { target };
        let roll =
            self.rolls.entry(id.to_string()).or_insert(Roll { shown: start, at: now, target: start, changed: None });
        if (target - roll.target).abs() > f64::EPSILON {
            if (target - roll.target).abs() > roll.target.abs() * ROLL_SIGNIFICANT {
                roll.changed = Some((now, (target < roll.target) == lower_is_better));
            }
            roll.target = target;
        }
        if self.reduced_motion || !self.motion.enabled {
            roll.shown = target;
        } else {
            let steps = now.saturating_duration_since(roll.at).as_secs_f64() / ANIMATION_TICK.as_secs_f64();
            roll.shown += (target - roll.shown) * (1.0 - 0.5f64.powf(steps.max(0.0)));
            if (target - roll.shown).abs() < target.abs().max(1.0) * 0.004 {
                roll.shown = target;
            }
        }
        roll.at = now;
        let tint = roll
            .changed
            .filter(|(at, _)| now.saturating_duration_since(*at) < ROLL_TINT && !self.reduced_motion)
            .map(|(_, better)| if better { C::Green } else { C::Red });
        (roll.shown, tint)
    }

    /// Whether a figure whose id starts with `prefix` still rolls to its value, or is still tinted for its change
    /// (one not drawn a moment ago doesn't).
    pub(crate) fn rolling(&self, prefix: &str) -> bool {
        let recent = |at: Instant| self.now.saturating_duration_since(at) < ROLL_TINT;
        self.rolls.iter().filter(|(id, _)| id.starts_with(prefix)).any(|(_, roll)| {
            ((roll.target - roll.shown).abs() > f64::EPSILON && recent(roll.at))
                || roll.changed.is_some_and(|(at, _)| recent(at))
        })
    }

    /// Glides a progress bar towards `target` (half the way per 100 ms, never backwards); `id` keeps its place.
    pub fn glide(&mut self, id: &str, target: f64) -> f64 {
        let now = self.now;
        let target = if target.is_finite() { target } else { 0.0 };
        let (shown, at) = self.bars.get(id).copied().unwrap_or((target, now));
        let mut shown = if target < shown { target } else { shown };
        let steps = now.saturating_duration_since(at).as_secs_f64() / ANIMATION_TICK.as_secs_f64();
        shown += (target - shown) * (1.0 - 0.5f64.powf(steps.max(0.0)));
        if (target - shown).abs() < 0.004 {
            shown = target;
        }
        self.bars.insert(id.to_string(), (shown, now));
        shown
    }

    /// `text` in exactly `cells`: when it doesn't fit, it scrolls sideways to show the rest (cut with … with reduced
    /// motion). Each text scrolls on its own; one not drawn in a frame starts over.
    pub fn scrolling(&self, text: &str, cells: usize) -> String {
        if text.width() <= cells {
            return seg::pad(text, cells);
        }
        if self.reduced_motion {
            return seg::ellipsis(text, cells);
        }
        let mut marquees = self.marquees.borrow_mut();
        let since = marquees.entry(text.to_string()).or_insert((self.now, true));
        since.1 = true;
        let since = since.0;
        seg::marquee(text, cells, self.now.saturating_duration_since(since).as_secs_f64())
    }

    /// A selected row given in parts (its key, label, hint...) in exactly `cells`: when it doesn't fit, only its tail
    /// scrolls sideways - the hint, in the room the key and label leave, or all after the key when the label doesn't fit
    /// either - so what names the row stays where it is.
    pub fn scrolling_parts(&self, parts: &[&str], cells: usize) -> String {
        let parts: Vec<&str> = parts.iter().copied().filter(|part| !part.is_empty()).collect();
        let whole = parts.concat();
        if whole.width() <= cells {
            return seg::pad(&whole, cells);
        }
        for keep in (1..parts.len()).rev() {
            let fixed = parts[..keep].concat();
            let room = cells.saturating_sub(fixed.width());
            if room >= MIN_SCROLLING_TAIL {
                return format!("{fixed}{}", self.scrolling(&parts[keep..].concat(), room));
            }
        }
        self.scrolling(&whole, cells)
    }

    /// A label's row in `cells` at most: when it doesn't fit, its parts after the first `keep` scroll sideways in the
    /// room those leave, as one (cut with … with reduced motion; left for the caller to cut when they leave too
    /// little room).
    pub fn scrolling_row(&self, segs: Vec<Seg>, keep: usize, cells: usize) -> Vec<Seg> {
        if seg::width(&segs) <= cells || segs.len() <= keep {
            return segs;
        }
        let (fixed, tail) = segs.split_at(keep);
        let room = cells.saturating_sub(seg::width(fixed));
        if room < MIN_SCROLLING_TAIL {
            return segs;
        }
        let text: String = tail.iter().map(|part| part.text.as_str()).collect();
        let mut row = fixed.to_vec();
        row.push(Seg { text: self.scrolling(&text, room), ..tail[0].clone() });
        row
    }

    /// The text cursor of a prompt, blinking.
    pub fn cursor(&self) -> &'static str {
        if self.reduced_motion || self.tick() % 10 < 5 { "▏" } else { " " }
    }

    /// Whether the next frame differs even if nothing happens.
    pub fn is_animating(&self, controller: &Controller) -> bool {
        self.next_change(controller).is_some()
    }

    /// When the screen next differs though nothing happens: now for what moves - what flows, and what steps (a
    /// spinner, a glint, a blinking cursor, scrolling text), drawn every frame too so its steps land evenly - and a new
    /// line's next shade while it fades. A frame sooner than that is one nobody sees.
    pub fn next_change(&self, controller: &Controller) -> Option<Instant> {
        if self.flowing(controller) {
            return Some(self.now);
        }
        if self.reduced_motion {
            // Nothing moves: keys, output and the tick redraw what changed (the busy frame still has to show).
            return self.busy.is_some().then_some(self.now);
        }
        if self.stepping(controller) {
            return Some(self.now);
        }
        controller
            .states
            .iter()
            .filter(|state| state.scroll == 0)
            .filter_map(|state| columns::next_shade(&state.output, self.now))
            .min()
    }

    /// Whether something moves on every frame.
    fn flowing(&self, controller: &Controller) -> bool {
        self.reload.is_some()
            || self.theme_ripple.is_some()
            || self.motion.active(self.now)
            || sheet::animating(self)
            || !controller.auditing().is_empty()
            || controller.audit_installing().is_some()
            || audit::animating(self, controller)
            || ports::animating(self, controller)
            || stack::animating(self, controller)
            || code::animating(self, controller)
            || heatmap_motion::animating(self)
            || compare_paint::animating(self)
            || compare_all_paint::animating(self)
            || burst_paint::animating(self)
            || compare_suites_paint::animating(self)
            || health::animating(self, controller)
            || flame::animating(self)
            || request_waterfall::animating(self)
            || screens::animating(self)
            || database::animating(self)
            || save_points::animating(self, controller)
            || database_files::animating(self, controller)
            || pull_graph::animating(self, controller)
            || pull_view::animating(self)
            || sources::animating(self, controller)
            || session::animating(self)
            || durations::animating(self)
            || divergence::animating(self)
            || magi::animating(self, controller)
            || fold::animating(self)
            || settings_view::animating(self)
            || key_editor::animating(self)
            || problems::animating(self)
            || share::animating(self, controller)
            || crashes::animating(self, controller)
            || adopted::animating(self, controller)
            || ghost::animating(self)
            || editor::animating(self)
            || snapshot::animating(self)
            || branch_changes::animating(self)
            || slot_chip::animating(self)
            || agent_chips::animating(self, controller)
            || follow::animating(self)
            || worktree_board::animating(self, controller)
            || gate_motion::animating(self, controller)
            || low_memory::animating(self)
            || worktrees::animating(self, controller)
            || jobs::animating(self, controller)
            || lint::animating(self, controller)
            || bookmarks::animating(self)
            || spec::animating(self)
            || phases::animating(self)
            || panel::sliding(self)
            || controller.test_watch.runs_in(self.now).is_some()
            || suites::sweeping(self, controller)
            || suites::wiping(self)
            || suite_impact::animating(self)
            || rail_motion::animating(self)
            || diff::animating(self)
            || suite_runs::animating(self, controller)
            || coverage::animating(self, controller)
            || migrations_rail::animating(self, controller)
            || columns::animating(self, controller)
            || select::animating(self)
            || task_chips::animating(self, controller)
            // The startup doctor's counts and countdown, the theme picker's preview, the about box's rainbow logo.
            || (!self.reduced_motion
                && matches!(self.overlay, Some(Overlay::Checklist(_) | Overlay::Themes { .. } | Overlay::About { .. })))
    }

    /// Whether something steps (a spinner, a glint, a blinking cursor, a title's flash, text scrolling sideways a cell
    /// at a time) though nothing flows.
    fn stepping(&self, controller: &Controller) -> bool {
        let typing = self.search.as_ref().is_some_and(|search| search.typing)
            || matches!(self.overlay, Some(Overlay::Palette { .. }))
            || self.picker.as_ref().is_some_and(|picker| picker.filtering || picker.new_name.is_some())
            || matches!(&self.overlay, Some(Overlay::Requests(view)) if view.typing)
            || events::typing(self)
            || (self.tests_typing && matches!(self.overlay, Some(Overlay::Tests { .. })))
            || matches!(&self.overlay, Some(Overlay::Worktrees { filter, branch, .. }) if filter.typing || branch.filter.typing)
            || worktree_new::typing(self);
        typing
            || jobs::stepping(self)
            || diagnostics::stepping(self)
            || !self.marquees.borrow().is_empty()
            || self.busy.is_some()
            || controller.building.is_some()
            || controller.profiling.is_some()
            || controller.npm_ci.is_some()
            || controller.tests_active()
            || controller.migrations_active()
            || controller.celebrate.is_some()
            || !controller.held_keys().is_empty()
            || controller.rebuild_pending()
            || columns::checking(controller)
            || suites::spinning(self, controller)
            || ROLLED.iter().any(|prefix| self.rolling(prefix))
            || controller.states.iter().any(|state| state.is_running() && !state.is_up())
    }
}

/// Draws the whole screen, MAGI and NERV mode in the theme's colours.
pub fn draw(frame: &mut Frame, ui: &mut Ui, controller: &Controller) {
    let _worn = magi::canvas::wear(magi::canvas::Palette::of(&ui.theme));
    if magi::nerv::is_on(ui) {
        magi::eva::note(ui, controller);
    }
    draw_screen(frame, ui, controller);
}

fn draw_screen(frame: &mut Frame, ui: &mut Ui, controller: &Controller) {
    ui.reduced_motion = controller.setting(Toggle::ReducedMotion);
    ui.nerd = controller.setting(Toggle::NerdIcons);
    ui.motion.reduced = ui.reduced_motion;
    ui.marquees.borrow_mut().values_mut().for_each(|(_, seen)| *seen = false);
    seen::update(ui, controller);
    let typing = ui.search.as_ref().is_some_and(|search| search.typing);
    let (shown_box, chose) = (ui.last_box.take(), ui.motion.take_chose());
    let closed = ui.overlay.is_none() && ui.picker.is_none() && !typing;
    if closed {
        editor::settle(ui);
        ui.overlay = ui.behind.take(); // what was opened from a view closed: the view again
    }
    // A box that closed - not one another box or a screen took the place of - wipes closed over what's back.
    if let Some(rows) = shown_box.filter(|_| closed && !ui.overlay.as_ref().is_some_and(boxed_over)) {
        ui.motion.close_box(rows, chose, ui.now);
    }
    // A box that just appeared opens from its middle; the checklist and the theme picker have their own motion.
    let revealing = match &ui.overlay {
        Some(Overlay::Checklist(_) | Overlay::Themes { .. } | Overlay::AllSettings(_)) => None,
        Some(overlay) => Some(overlay.kind()),
        None => ui.picker.as_ref().map(|_| "picker"),
    };
    ui.motion.frame(revealing, ui.focus, ui.now);
    let area = frame.area();
    let buf = frame.buffer_mut();
    buf.set_style(area, Style::reset());
    let (width, height) = (usize::from(area.width), usize::from(area.height));
    ui.height = height;
    ui.hits.clear();
    ui.links.clear();
    ui.field_links.clear();
    if magi_with_picker(buf, area, ui, controller) {
        return;
    }
    if area.width < MIN_SIZE.0 || area.height < MIN_SIZE.1 {
        let hint = format!(" lazyrunner: make the terminal a bit bigger ({}x{} at least)", MIN_SIZE.0, MIN_SIZE.1);
        let touch = seg::Touch::default();
        seg::draw(buf, area.x, area.y, area.width, &[s(hint, C::Yellow)], &ui.theme, &mut ui.hits, touch);
        return;
    }
    let opened = if revealing.is_some() { ui.motion.revealed(ui.now) } else { 1.0 };
    let rows: Vec<Vec<Seg>> = if matches!(ui.overlay, Some(Overlay::Help)) {
        reveal(key_reference::rows(ui, controller, width, height), opened) // the whole screen
    } else {
        let panel = panel::rows(ui, controller, width);
        let body_height = height.saturating_sub(panel.len());
        let body = body(ui, controller, width, body_height);
        // A screen switched to from another slides in; it doesn't open from its middle as well; a box over its context
        // opens over it (`under_bar`).
        let over_context = over_its_context(ui);
        let opened = if screens::sliding(ui) || over_context { 1.0 } else { opened };
        let mut rows = reveal(body, opened);
        // A box that just closed wipes closed over what's back.
        if !over_context
            && ui.picker.is_none()
            && let Some((ghost, phase)) = ui.motion.box_closing(ui.now)
        {
            let ghost = match phase {
                motion::Closing::Pressed => pressed(ghost.clone()),
                motion::Closing::Wiping(left) => reveal(ghost.clone(), left),
            };
            rows = rows
                .into_iter()
                .zip(ghost.into_iter().chain(std::iter::repeat(Vec::new())))
                .map(|(row, line)| seg::splice(row, line))
                .collect();
        }
        // The palette Enter just closed wipes away over what's behind it.
        if ui.overlay.is_none()
            && ui.picker.is_none()
            && let Some(ghost) = palette::closing(ui, controller, width, body_height)
        {
            for (row, line) in rows.iter_mut().zip(ghost) {
                if !line.is_empty() {
                    *row = line;
                }
            }
        }
        rows.extend(panel);
        rows
    };
    let touch = seg::Touch { hover: ui.hover, pressed: ui.motion.pressed(ui.now) };
    for (y, row) in rows.iter().enumerate().take(height) {
        seg::draw(buf, area.x, area.y + y as u16, area.width, row, &ui.theme, &mut ui.hits, touch);
    }
    ui.marquees.borrow_mut().retain(|_, (_, seen)| *seen);
    theme_picker::paint_ripple(buf, area, ui);
    reload::paint(buf, area, ui);
    ghost::paint(buf, area, ui);
    snapshot::paint(buf, area, ui);
}

/// A box opening (`opened` of the way): only its middle rows so far, more the further it has opened.
pub(super) fn reveal(rows: Vec<Vec<Seg>>, opened: f64) -> Vec<Vec<Seg>> {
    if opened >= 1.0 {
        return rows;
    }
    let filled: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.iter().any(|seg| !seg.text.trim().is_empty()))
        .map(|(at, _)| at)
        .collect();
    let (Some(&top), Some(&bottom)) = (filled.first(), filled.last()) else { return rows };
    let middle = (top + bottom) as f64 / 2.0;
    let reach = ((bottom - top + 1) as f64 / 2.0 * opened).max(0.5);
    rows.into_iter()
        .enumerate()
        .map(|(at, row)| if (at as f64 - middle).abs() <= reach { row } else { Vec::new() })
        .collect()
}

/// A box's rows with its selection bar shown pressed: its colours swapped.
fn pressed(rows: Vec<Vec<Seg>>) -> Vec<Vec<Seg>> {
    let on_bar = |row: &Vec<Seg>| row.iter().any(|part| part.bg == Some(C::FocusBack));
    rows.into_iter()
        .map(|row| {
            if !on_bar(&row) {
                return row;
            }
            let swap = |part: Seg| match part.bg {
                Some(bg) => Seg { fg: bg, bg: Some(part.fg), ..part },
                None => part,
            };
            row.into_iter().map(swap).collect()
        })
        .collect()
}

/// Whether `overlay` is a box drawn over its context - the view it was opened from, else the columns - rather than a
/// screen of its own (or the palette, the startup doctor, the theme picker: their own motion).
fn boxed_over(overlay: &Overlay) -> bool {
    matches!(
        overlay,
        Overlay::Menu { .. }
            | Overlay::Settings { .. }
            | Overlay::Copy { .. }
            | Overlay::Install { .. }
            | Overlay::About { .. }
            | Overlay::BranchChanges { .. }
            | Overlay::Worktrees { .. }
            | Overlay::Jobs(_)
            | Overlay::Confirm(_)
            | Overlay::Pull(_)
            | Overlay::Changelog { .. }
            | Overlay::Marks { .. }
            | Overlay::Sheet { .. }
            | Overlay::Launch { .. }
            | Overlay::LogLevels { .. }
            | Overlay::HiddenLines(_)
            | Overlay::Diagnostics(_)
            | Overlay::Repeats { .. }
            | Overlay::ShareQr { .. }
            | Overlay::Crashes { .. }
            | Overlay::Agents { .. }
            | Overlay::Places { .. }
    )
}

/// Whether a box is open over its context: not over the database screen - but its y/n box is (#110).
fn over_its_context(ui: &Ui) -> bool {
    let over_picker = ui.picker.is_none() || matches!(ui.overlay, Some(Overlay::Confirm(_) | Overlay::Pull(_)));
    over_picker && ui.overlay.as_ref().is_some_and(boxed_over)
}

/// The body: a full screen under the bar of screens, else what's open over the columns, else the columns.
fn body(ui: &mut Ui, controller: &Controller, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    flame::open_fresh(ui, controller);
    save_points::poll(ui, controller);
    database_files::poll(ui, controller);
    pull_view::poll(ui, controller);
    db_sync::poll(ui, controller);
    diagnostics::poll(ui, controller);
    if theme_picker::picking(ui) {
        return with_theme_picker(ui, controller, width, rows);
    }
    let screen = screens::current(ui);
    if screen != ui.last_screen {
        if ui.list_filter.screen != screen {
            ui.list_filter = list_filter::ListFilter::default();
        }
        if let (Some(from), Some(to)) = (ui.last_screen, screen) {
            ui.screen_change = Some((from, to, ui.now));
        }
        ui.last_screen = screen;
    }
    let Some(screen) = screen else { return under_bar(ui, controller, width, rows) };
    let mut lines = vec![screens::bar(ui, controller, screen, width)];
    let body = under_bar(ui, controller, width, rows.saturating_sub(1));
    lines.extend(screens::slide(ui, body, width));
    lines.resize(lines.len().max(rows), Vec::new());
    lines
}

/// What's open over the columns, else the columns; a box opening from its middle over its context, dimmed.
fn under_bar(ui: &mut Ui, controller: &Controller, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    let over_context = over_its_context(ui);
    let shown = overlay_rows(ui, controller, width, rows);
    if !over_context {
        return shown;
    }
    let behind = context(ui, controller, width, rows);
    ui.last_box = Some(shown.clone());
    let opened = reveal(shown, ui.motion.revealed(ui.now));
    let blank = std::iter::repeat(Vec::new());
    let lines = behind
        .into_iter()
        .chain(blank.clone())
        .zip(opened.into_iter().chain(blank))
        .take(rows)
        .map(|(row, line)| seg::splice(row, line))
        .collect();
    if matches!(ui.overlay, Some(Overlay::Jobs(_))) { jobs_motion::pulse(ui, lines) } else { lines }
}

/// What a box is drawn over: the view it was opened from (its screen's bar on top, unless the database screen around
/// it drew that already), else the columns - dimmed and still (nothing scrolls sideways or spins behind the box),
/// nothing in it to click. The view's own selection bar is
/// drawn without moving the box's.
fn context(ui: &mut Ui, controller: &Controller, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    let kept = ui.motion.kept_bar();
    let reduced = std::mem::replace(&mut ui.reduced_motion, true);
    let lines = opened_over(ui, controller, width, rows);
    ui.motion.restore_bar(kept);
    ui.reduced_motion = reduced;
    jobs_motion::spot_title(ui, controller, &lines);
    lines.into_iter().map(seg::dim).collect()
}

/// The view what's open was opened from - a screen under its bar, else the columns.
fn opened_over(ui: &mut Ui, controller: &Controller, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    let shown = ui.overlay.take();
    ui.overlay = ui.behind.take();
    let lines = match screens::current(ui).filter(|_| ui.picker.is_none()) {
        Some(screen) => {
            let mut lines = vec![screens::bar(ui, controller, screen, width)];
            lines.extend(under_bar(ui, controller, width, rows.saturating_sub(1)));
            lines
        }
        None => under_bar(ui, controller, width, rows),
    };
    ui.behind = std::mem::replace(&mut ui.overlay, shown);
    lines
}

fn overlay_rows(ui: &mut Ui, controller: &Controller, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    match &ui.overlay {
        Some(Overlay::Checklist(_)) => return overlays::checklist(ui, width, rows),
        Some(Overlay::Confirm(_)) => return migrations::confirm_rows(ui, width, rows),
        Some(Overlay::Pull(_)) => return pull_view::card_rows(ui, controller, width, rows),
        Some(Overlay::Help) if ui.picker.is_some() => return key_reference::rows(ui, controller, width, rows),
        Some(Overlay::Palette { .. }) if ui.picker.is_some() => return palette::rows(ui, controller, width, rows),
        _ if ui.picker.is_some() => return database::rows(ui, controller, width, rows),
        Some(Overlay::Palette { .. }) => return palette::rows(ui, controller, width, rows),
        Some(Overlay::Changelog { .. }) => return overlays::changelog(ui, width, rows),
        Some(Overlay::Durations { .. }) => return durations::rows(ui, controller, width, rows),
        Some(Overlay::Faults(_)) => return faults::rows(ui, controller, width, rows),
        Some(Overlay::Problems(_)) => return problems::rows(ui, controller, width, rows),
        Some(Overlay::Marks { .. }) => return marks::rows(ui, controller, width, rows),
        Some(Overlay::Sheet { .. }) => return sheet::rows(ui, controller, width, rows),
        Some(Overlay::Launch { .. }) => return launch::rows(ui, controller, width, rows),
        Some(Overlay::LogLevels { .. }) => return log_levels::rows(ui, controller, width, rows),
        Some(Overlay::HiddenLines(_)) => return hidden_lines::rows(ui, controller, width, rows),
        Some(Overlay::Diagnostics(_)) => return diagnostics_paint::rows(ui, controller, width, rows),
        Some(Overlay::Repeats { .. }) => return repeat::history_rows(ui, controller, width, rows),
        Some(Overlay::ShareQr { .. }) => return share::rows(ui, controller, width, rows),
        Some(Overlay::Crashes { .. }) => return crashes::rows(ui, controller, width, rows),
        Some(Overlay::Agents { .. }) => return agent_chips::rows(ui, controller, width, rows),
        Some(Overlay::BranchChanges { .. }) => return branch_changes::rows(ui, controller, width, rows),
        Some(Overlay::Worktrees { .. }) => return worktrees::rows(ui, controller, width, rows),
        Some(Overlay::Jobs(_)) => return jobs::rows(ui, controller, width, rows),
        Some(Overlay::Lint(_)) => return lint::rows(ui, controller, width, rows),
        Some(Overlay::Timeline(_)) => return timeline::rows(ui, controller, width, rows),
        Some(Overlay::Tests { .. }) => return suites::rows(ui, controller, width, rows),
        Some(Overlay::Requests(_)) => return requests::rows(ui, controller, width, rows),
        Some(Overlay::Events(_)) => return events::rows(ui, controller, width, rows),
        Some(Overlay::Compare(_)) => return compare_paint::rows(ui, controller, width, rows),
        Some(Overlay::CompareAll(_)) => return compare_all_paint::rows(ui, controller, width, rows),
        Some(Overlay::Burst(_)) => return burst_paint::rows(ui, controller, width, rows),
        Some(Overlay::CompareSuites(_)) => return compare_suites_paint::rows(ui, controller, width, rows),
        Some(Overlay::Install { .. }) => return overlays::install(ui, controller, width, rows),
        Some(Overlay::Copy { .. }) => return overlays::copy(ui, controller, width, rows),
        Some(Overlay::Places { .. }) => return editor::rows(ui, controller, width, rows),
        Some(Overlay::Migrations { .. }) => return migrations::rows(ui, controller, width, rows),
        Some(Overlay::Audit { .. }) => return audit::rows(ui, controller, width, rows),
        Some(Overlay::Ports { .. }) => return ports::rows(ui, controller, width, rows),
        Some(Overlay::Stack { .. }) => return stack::rows(ui, controller, width, rows),
        Some(Overlay::Health { .. }) => return health::rows(ui, controller, width, rows),
        Some(Overlay::Flame(_)) => return flame::rows(ui, controller, width, rows),
        Some(Overlay::Code(_)) => return code::rows(ui, controller, width, rows),
        Some(Overlay::Menu { .. } | Overlay::Settings { .. }) => return overlays::menu(ui, controller, width, rows),
        Some(Overlay::AllSettings(_)) => return settings_draw::rows(ui, controller, width, rows),
        Some(Overlay::About { .. }) => return about::rows(ui, controller, width, rows),
        Some(Overlay::Divergence { .. }) => return divergence::rows(ui, controller, width, rows),
        _ => {}
    }
    let columns = columns::rows(ui, controller, width, rows);
    worktrees::wipe(ui, columns, width)
}

/// The theme picker in a narrow panel on the right; what it was opened over - the screen or the columns - keeps the
/// rest, so it shows the theme.
fn with_theme_picker(ui: &mut Ui, controller: &Controller, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    let panel = theme_panel(width);
    let main = width.saturating_sub(panel + 1);
    let mut left = opened_over(ui, controller, main, rows);
    left.resize(rows, Vec::new());
    left.into_iter()
        .zip(picker_side(ui, controller, panel, rows))
        .map(|(left, right)| {
            let mut row = columns::fit(left, main);
            row.extend(right);
            row
        })
        .collect()
}

fn theme_panel(width: usize) -> usize {
    (width / 3).clamp(THEME_PANEL.0, THEME_PANEL.1)
}

/// The picker's side, `panel` wide after its border: the whole of it the picker's - a click on its blank space or
/// border keeps it open.
fn picker_side(ui: &mut Ui, controller: &Controller, panel: usize, rows: usize) -> Vec<Vec<Seg>> {
    let saved = controller.config["theme"].as_str().unwrap_or("default").to_string();
    let mut picker = theme_picker::rows(ui, &saved, panel, rows);
    picker.resize(rows, Vec::new());
    picker
        .into_iter()
        .map(|right| {
            let mut row = vec![s("┃", C::FocusBorder).at(mouse::Target::Box)];
            row.extend(seg::aim(columns::fit(right, panel), mouse::Target::Box));
            row
        })
        .collect()
}

/// MAGI, and with the theme picker open over it, MAGI left of the picker's side.
fn magi_with_picker(buf: &mut ratatui::buffer::Buffer, area: Rect, ui: &mut Ui, controller: &Controller) -> bool {
    if !theme_picker::picking(ui) {
        return magi::paint(buf, area, ui, controller);
    }
    let panel = theme_panel(usize::from(area.width));
    let side = u16::try_from(panel + 1).unwrap_or(area.width).min(area.width);
    let left = Rect { width: area.width - side, ..area };
    if !magi::paint(buf, left, ui, controller) {
        return false;
    }
    let rows = picker_side(ui, controller, panel, usize::from(area.height));
    let touch = seg::Touch { hover: ui.hover, pressed: ui.motion.pressed(ui.now) };
    for (y, row) in rows.iter().enumerate() {
        let y = area.y + u16::try_from(y).unwrap_or(u16::MAX);
        seg::draw(buf, left.right(), y, side, row, &ui.theme, &mut ui.hits, touch);
    }
    true
}

/// The frame as plain text (tests, the frame dump).
pub fn text(buffer: &ratatui::buffer::Buffer) -> String {
    crate::dump::text(buffer)
}
