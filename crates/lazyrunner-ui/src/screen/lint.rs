//! `I` (#125): what lint found, in two tabs. Projects: a row each with its status - linting with a spinner, clean,
//! its errors and warnings, can't lint and why - how many `--fix` clears, and when it last linted. Rules: each rule's
//! findings across the projects, the most first. `Enter` shows the picked project's or rule's findings (a project
//! that can't lint: its setup errors with their hints), `o` opens the picked finding in the editor at its line; `r`
//! lints the picked project, `R` every one; `f` fixes, `s` suppresses and `p` prunes its suppressions, each after a
//! yes. `/` filters the rows and `y` copies the picked one, as on every screen. A click picks a row, a double click is
//! `Enter`. An agent's `run_lint` and `get_lint_results` open it on their project.

use std::collections::BTreeSet;
use std::time::Instant;

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::audit::age;
use lazyrunner_core::run::lint::{self, Finding, Level, LintResult, RuleTally, Status, Target};
use lazyrunner_core::run::lint_baseline::{Baseline, How};
use serde_json::Value;
use unicode_width::UnicodeWidthStr;

use super::columns::fit;
use super::icons::Icon;
use super::magi::screens::lint as nerv;
use super::migrations::{Confirm, Risk, SavePointYes};
use super::screens::Screen;
use super::seg::{Seg, aim, ellipsis, focus_row, pad, seg, wrap};
use super::theme::C;
use super::{Overlay, Ui, list_filter, mouse, viewbar};

const TAB_GAP: &str = " · ";
/// The rows over an open project's findings: what they're of, and a gap.
const HEADER_ROWS: usize = 2;
/// The rows a note takes under the list: a gap and itself.
const NOTE_ROWS: usize = 2;
/// How far `Ctrl+D` and `Ctrl+U` go.
const PAGE: isize = 10;
const NAME_CELLS: usize = 30;
const COUNT_CELLS: usize = 12;
const AGE_CELLS: usize = 12;
const RULE_CELLS: usize = 44;
const PLACE_CELLS: usize = 48;
const BAR_LIST: &str = "lint";
const BAR_FINDINGS: &str = "lint findings";
const KEYS: [&str; 2] = [
    "j k choose · Enter its findings · r lint · f fix · s suppress · p prune · c what changed · R all · Tab the rules · \
     / filter · y copy · Esc back",
    "j k choose · Enter its findings · s suppress it · c lint what changed · R all · Tab the projects · / filter · \
     y copy · Esc back",
];
const FINDINGS_KEYS: &str = "j k choose · o in the editor · / filter · y copy · Esc back to the list";
const NOTHING_LINTS: &str = "No app lints here: an npm app lints when it's an Nx or Angular workspace with projects \
                             that have a lint target, or uses ESLint, a .NET app when it has an .editorconfig.";
const NOT_RUN: &str = "Nothing has linted yet - R lints every project.";
const NO_FINDINGS: &str = "No findings.";
const NONE_PASS: &str = "No row passes the filter - Esc drops it.";
const CLEAN: &str = "clean";
const FIXABLE: &str = "fixable";
const NOT_LINTED: &str = "not linted";
const SUPPRESSED: &str = "suppressed";
const STALE: &str = "stale";
const LINTING: &str = "linting";
const CANT_LINT: &str = "can't lint";
const STOPPED: &str = "stopped";
const FAILED: &str = "failed";
const RUNNING: &str = "Lint is running - this waits until it's done";
const NOT_ESLINTS: &str = "Its lint target runs a command of its own - not ESLint's to fix or suppress";
/// How often the files with findings are looked at for changes since they were linted.
const STALE_EVERY: std::time::Duration = std::time::Duration::from_secs(3);

/// The view's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Projects,
    Rules,
}

impl Tab {
    fn place(self) -> usize {
        match self {
            Self::Projects => 0,
            Self::Rules => 1,
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Projects => Self::Rules,
            Self::Rules => Self::Projects,
        }
    }
}

/// Whose findings show: a project's (by its key) or a rule's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Findings {
    Project(String),
    Rule(String),
}

/// What the view shows: its tab, the row picked on each, the findings open with the one picked, and the files that
/// changed since they were linted, as of when it last looked; and in NERV mode the projects' slabs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub tab: Tab,
    pub picks: [usize; 2],
    pub findings: Option<Findings>,
    pub finding: usize,
    pub note: Option<String>,
    pub stale: BTreeSet<String>,
    pub looked: Option<Instant>,
    pub wall: nerv::Wall,
}

impl View {
    /// The row picked on the list open.
    fn at(&self) -> usize {
        if self.findings.is_some() { self.finding } else { self.picks[self.tab.place()] }
    }
}

pub fn open(ui: &mut Ui, controller: &mut Controller) {
    controller.find_lint_targets();
    ui.overlay = Some(Overlay::Lint(Box::default()));
}

/// Picks the first project that lints app `app`, if one does.
pub fn on_app(ui: &mut Ui, controller: &Controller, app: &str) {
    let first = controller.lint_targets().iter().position(|target| target.lints(app));
    if let Some(at) = first {
        with(ui, |view| (view.tab, view.picks[Tab::Projects.place()]) = (Tab::Projects, at));
    }
}

/// The app the view is looking at: the one of the project picked, or whose findings show.
pub fn looked_at(ui: &Ui, controller: &Controller) -> Option<String> {
    let view = view(ui)?;
    let target = match &view.findings {
        Some(Findings::Project(key)) => controller.lint_target(key),
        None if view.tab == Tab::Projects => controller.lint_targets().get(view.picks[Tab::Projects.place()]),
        _ => None,
    }?;
    controller.apps.iter().map(|app| &app.key).find(|key| target.lints(key)).cloned()
}

/// An agent's lint call: the view, on the project it names - its findings when it read them (`get_lint_results`
/// with a project), a rule's when it asked for one.
pub fn follow(ui: &mut Ui, controller: &mut Controller, op: &str, args: &Value) {
    if view(ui).is_none() {
        open(ui, controller);
    }
    let project = args["project"].as_str().and_then(|wanted| {
        controller.lint_targets().iter().position(|target| target.key == wanted || target.name == wanted)
    });
    let read = op == "lint";
    let findings = match (args["rule"].as_str(), project) {
        (Some(rule), _) if read => Some(Findings::Rule(rule.to_string())),
        (None, Some(at)) if read => Some(Findings::Project(controller.lint_targets()[at].key.clone())),
        _ => None,
    };
    let Some(view) = view_mut(ui) else { return };
    if let Some(at) = project {
        (view.tab, view.picks[Tab::Projects.place()]) = (Tab::Projects, at);
    }
    if findings.is_some() || !read {
        (view.findings, view.finding) = (findings, 0);
    }
}

pub fn showing(ui: &Ui) -> bool {
    view(ui).is_some()
}

/// The spinner turns while a run lints with the view open.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    showing(ui) && controller.lint_active()
}

fn view(ui: &Ui) -> Option<&View> {
    match &ui.overlay {
        Some(Overlay::Lint(view)) => Some(view),
        _ => None,
    }
}

fn view_mut(ui: &mut Ui) -> Option<&mut View> {
    match &mut ui.overlay {
        Some(Overlay::Lint(view)) => Some(view),
        _ => None,
    }
}

/// The rules' tallies over every target's last results, the suppressed errors left out.
fn rules(controller: &Controller) -> Vec<RuleTally> {
    let results = controller.lint_results();
    let found = controller.lint_targets().iter().filter_map(|target| {
        results.get(&target.key).map(|result| result.reported().map(|finding| (target.key.as_str(), finding)))
    });
    lint::by_rule(found.flatten())
}

/// The findings open, each with its project's name: by file and line, the suppressed ones last.
fn found<'a>(controller: &'a Controller, which: &Findings) -> Vec<(&'a str, &'a Finding)> {
    let results = controller.lint_results();
    let mut found: Vec<(&str, &Finding)> = controller
        .lint_targets()
        .iter()
        .filter(|target| !matches!(which, Findings::Project(key) if *key != target.key))
        .filter_map(|target| results.get(&target.key).map(|result| (target.name.as_str(), result)))
        .flat_map(|(name, result)| result.findings.iter().map(move |finding| (name, finding)))
        .filter(|(_, finding)| !matches!(which, Findings::Rule(rule) if finding.rule_name() != rule))
        .collect();
    found.sort_by(|(_, a), (_, b)| {
        (a.suppressed, &a.file, a.line, a.column).cmp(&(b.suppressed, &b.file, b.line, b.column))
    });
    found
}

/// A key in the view: whether it took it - the rest go to the panel's actions.
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    let Some(view) = view(ui).cloned() else { return false };
    if list_filter::key(ui, Screen::Lint, name) {
        pick(ui, picked(ui, controller, &view));
        return true;
    }
    let shown = shown(ui, controller, &view);
    let at = list_filter::kept(&shown, view.at());
    if let Some(by) = steps(name, shown.len()) {
        pick(ui, list_filter::step(&shown, at, by));
        return true;
    }
    if name == "y" {
        if let Some(text) = row_text(controller, &view, at).filter(|_| shown.contains(&at)) {
            super::copy::put(ui.clipboard, controller, &text, "the picked row");
        }
        return true;
    }
    if let Some(which) = &view.findings {
        return findings_key(ui, controller, which, at, name);
    }
    if shown.is_empty() && matches!(name, "Enter" | "r" | "f" | "s" | "p") {
        return true;
    }
    match name {
        "Escape" | "q" | "I" => ui.overlay = None,
        "Tab" => {
            ui.list_filter = list_filter::ListFilter::default();
            with(ui, |view| (view.tab, view.note) = (view.tab.other(), None));
        }
        "Enter" => enter(ui, controller, view.tab, at),
        "r" if view.tab == Tab::Projects => {
            let picked = controller.lint_targets().get(at).map(|target| target.key.clone());
            lint_these(ui, controller, picked.into_iter().collect());
        }
        "R" => {
            let all = controller.lint_targets().iter().map(|target| target.key.clone()).collect();
            lint_these(ui, controller, all);
        }
        "c" => lint_changed(ui, controller),
        "f" | "s" | "p" => return ask(ui, controller, view.tab, at, name),
        _ => return false,
    }
    true
}

fn findings_key(ui: &mut Ui, controller: &mut Controller, which: &Findings, at: usize, name: &str) -> bool {
    match name {
        "Escape" | "q" => {
            ui.list_filter = list_filter::ListFilter::default();
            with(ui, |view| (view.findings, view.finding) = (None, 0));
        }
        "I" => ui.overlay = None,
        "o" | "Enter" => open_finding(ui, controller, which, at),
        _ => return false,
    }
    true
}

/// How far a key moves the pick among `count` rows; none for a key that doesn't.
fn steps(name: &str, count: usize) -> Option<isize> {
    Some(match name {
        "j" | "DownArrow" => 1,
        "k" | "UpArrow" => -1,
        "Ctrl+D" | "PageDown" => PAGE,
        "Ctrl+U" | "PageUp" => -PAGE,
        "g" | "Home" | "<" => -(count.max(2) as isize),
        "G" | "End" | ">" => count.max(2) as isize,
        _ => return None,
    })
}

/// The rows of the list open - the projects, the rules or the findings - that pass the filter, by their place.
fn shown(ui: &Ui, controller: &Controller, view: &View) -> Vec<usize> {
    let words: Vec<String> = match (&view.findings, view.tab) {
        (Some(which), _) => {
            let words = |(project, finding): &(&str, &Finding)| {
                format!("{project} {} {} {}", place(finding), finding.rule_name(), finding.message)
            };
            found(controller, which).iter().map(words).collect()
        }
        (None, Tab::Projects) => controller.lint_targets().iter().map(|target| target.name.clone()).collect(),
        (None, Tab::Rules) => rules(controller).into_iter().map(|tally| tally.rule).collect(),
    };
    let passing = words.iter().enumerate().filter(|(_, words)| list_filter::passes(ui, Screen::Lint, words));
    passing.map(|(at, _)| at).collect()
}

/// The picked row's place: the first that passes the filter when the picked one doesn't.
fn picked(ui: &Ui, controller: &Controller, view: &View) -> usize {
    list_filter::kept(&shown(ui, controller, view), view.at())
}

fn pick(ui: &mut Ui, at: usize) {
    with(ui, |view| match view.findings {
        Some(_) => view.finding = at,
        None => view.picks[view.tab.place()] = at,
    });
}

/// A click on a row picks it; a double click does what `Enter` does.
pub fn click(ui: &mut Ui, controller: &mut Controller, target: Option<mouse::Target>, double: bool) -> bool {
    let (true, Some(mouse::Target::Item(at))) = (showing(ui), target) else { return false };
    pick(ui, at);
    if double {
        key(ui, controller, "Enter");
    }
    true
}

/// `y`: row `at` in words - a project with what it found, a rule with its count, a finding with its place and rule.
fn row_text(controller: &Controller, view: &View, at: usize) -> Option<String> {
    match (&view.findings, view.tab) {
        (Some(which), _) => found(controller, which)
            .get(at)
            .map(|(_, finding)| format!("{} {} {}", place(finding), finding.rule_name(), finding.message)),
        (None, Tab::Projects) => {
            let target = controller.lint_targets().get(at)?;
            let said = match controller.lint_results().get(&target.key) {
                None => NOT_LINTED.to_string(),
                Some(result) => match result.status {
                    Status::SetupError => {
                        let why = result.setup_errors.first().map(|error| format!(" - {}", error.message));
                        format!("{CANT_LINT}{}", why.unwrap_or_default())
                    }
                    Status::Cancelled => STOPPED.to_string(),
                    Status::Passed | Status::Failed => result.broke().map_or_else(
                        || lint::summary(result.count(Level::Error), result.count(Level::Warning), result.fixable()),
                        failed,
                    ),
                },
            };
            Some(format!("{}: {said}", target.name))
        }
        (None, Tab::Rules) => rules(controller).get(at).map(|tally| format!("{}: {}", tally.rule, tally.count)),
    }
}

/// `failed - exit code 1`: a run that failed without an error to show for it.
fn failed(why: &str) -> String {
    if why.is_empty() { FAILED.to_string() } else { format!("{FAILED} - {why}") }
}

fn with(ui: &mut Ui, change: impl FnOnce(&mut View)) {
    if let Some(view) = view_mut(ui) {
        change(view);
    }
}

/// `Enter`: the picked project's or rule's findings.
fn enter(ui: &mut Ui, controller: &Controller, tab: Tab, at: usize) {
    let which = match tab {
        Tab::Projects => controller.lint_targets().get(at).map(|target| Findings::Project(target.key.clone())),
        Tab::Rules => rules(controller).get(at).map(|tally| Findings::Rule(tally.rule.clone())),
    };
    ui.list_filter = list_filter::ListFilter::default();
    with(ui, |view| (view.findings, view.finding, view.note) = (which, 0, None));
}

/// `f` lints the picked project with `--fix`, `s` suppresses its errors - or the picked rule's, wherever they are -
/// and `p` drops the suppressions it no longer needs: each after a yes that says what it changes.
fn ask(ui: &mut Ui, controller: &Controller, tab: Tab, at: usize, name: &str) -> bool {
    let (targets, baseline) = match tab {
        Tab::Projects => {
            let baseline = match name {
                "s" => Some(Baseline::All),
                "p" => Some(Baseline::Prune),
                _ => None,
            };
            (controller.lint_targets().get(at).into_iter().collect::<Vec<_>>(), baseline)
        }
        Tab::Rules if name == "s" => {
            let Some(rule) = rules(controller).get(at).map(|tally| tally.rule.clone()) else { return true };
            let results = controller.lint_results();
            let has = |target: &&Target| {
                let result = results.get(&target.key);
                result.is_some_and(|result| result.reported().any(|finding| finding.rule_name() == rule))
            };
            (controller.lint_targets().iter().filter(has).collect(), Some(Baseline::Rules(vec![rule])))
        }
        Tab::Rules => return false,
    };
    let how = How { fix: baseline.is_none(), baseline, ..How::default() };
    let keys: Vec<String> =
        targets.into_iter().filter(|target| target.takes(&how)).map(|target| target.key.clone()).collect();
    if keys.is_empty() || controller.lint_active() {
        let note = if keys.is_empty() { NOT_ESLINTS } else { RUNNING };
        with(ui, |view| view.note = Some(note.into()));
        return true;
    }
    with(ui, |view| view.note = None);
    let lines = controller.lint_consequences(&keys, None, &how);
    let yes = Some(SavePointYes::Lint(keys, how));
    ui.behind = ui.overlay.take();
    let confirm = Confirm { lines, jobs: Vec::new(), risk: Risk::Apply, save_point: yes };
    ui.overlay = Some(Overlay::Confirm(Box::new(confirm)));
    true
}

/// `r` / `R`: a run of these - refused while one lints.
fn lint_these(ui: &mut Ui, controller: &mut Controller, keys: Vec<String>) {
    if keys.is_empty() {
        return;
    }
    let note = controller.lint_active().then(|| RUNNING.to_string());
    if note.is_none() {
        controller.run_lint(&keys, How::default());
    }
    with(ui, |view| view.note = note);
}

/// `c`: the projects with a file changed since the default branch, uncommitted changes too.
fn lint_changed(ui: &mut Ui, controller: &mut Controller) {
    if controller.lint_active() {
        lint_these(ui, controller, vec![String::new()]);
        return;
    }
    let note = match controller.lint_changes(None, None) {
        Err(error) => format!("Can't tell what changed: {error}"),
        Ok(changes) if changes.keys.is_empty() => format!("No file a project lints changed since {}", changes.base),
        Ok(changes) => {
            controller.run_lint_changes(&changes.keys.clone(), &changes, How::default());
            let projects = changes.keys.len();
            let projects = if projects == 1 { "1 project".to_string() } else { format!("{projects} projects") };
            format!("Linting {projects} changed since {}", changes.base)
        }
    };
    with(ui, |view| view.note = Some(note));
}

/// `o`: the picked finding in the editor, at its line and column.
fn open_finding(ui: &mut Ui, controller: &mut Controller, which: &Findings, at: usize) {
    let picked =
        found(controller, which).get(at).map(|(_, finding)| (finding.file.clone(), finding.line, finding.column));
    let Some((file, line, column)) = picked else { return };
    let path = controller.root.join(&file);
    let number = |value: u64| u32::try_from(value).ok().filter(|value| *value > 0);
    super::links::open_file(ui, controller, &path, number(line), number(column));
    with(ui, |view| view.note = Some(format!("opened {file}:{line} in the editor")));
}

/// Which files changed since they were linted, looked at again once it's been a while, and how the slabs stand.
fn look(ui: &mut Ui, controller: &Controller) {
    let now = ui.now;
    let due = |view: &View| view.looked.is_none_or(|at| now.saturating_duration_since(at) >= STALE_EVERY);
    if view(ui).is_some_and(due) {
        let stale = controller.stale_lint_files();
        with(ui, |view| (view.stale, view.looked) = (stale, Some(now)));
    }
    if let Some(wall) = view(ui).and_then(|view| view.wall.seen(ui, controller)) {
        with(ui, |view| view.wall = wall);
    }
}

/// The screen: its tabs with the totals, its keys and filter, the list - the tab's, or the findings open - and a note.
pub fn rows(ui: &mut Ui, controller: &Controller, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    look(ui, controller);
    let Some(view) = view(ui).cloned() else { return Vec::new() };
    let keys = if view.findings.is_some() { FINDINGS_KEYS } else { KEYS[view.tab.place()] };
    let mut lines = vec![header(ui, controller, &view)];
    lines.extend(viewbar::keys(list_filter::hint(ui, Screen::Lint).unwrap_or(keys), cells));
    lines.extend(list_filter::line(ui, Screen::Lint));
    lines.push(Vec::new());
    let note = view.note.as_ref().map_or(0, |_| NOTE_ROWS);
    let room = rows.saturating_sub(lines.len() + note).max(1);
    let over = over(ui, controller, &view, (cells, room));
    let room = room - over.len();
    lines.extend(over);
    lines.extend(match &view.findings {
        Some(which) => findings_lines(ui, controller, which, &view, (cells, room)),
        None => body(ui, controller, &view, (cells, room)),
    });
    if let Some(note) = &view.note {
        lines.extend([Vec::new(), vec![seg(format!(" {note}"), C::Yellow)]]);
    }
    lines.resize(rows, Vec::new());
    lines.into_iter().map(|line| aim(fit(line, cells), mouse::Target::Box)).collect()
}

/// What NERV mode has over the list of projects.
fn over(ui: &Ui, controller: &Controller, view: &View, size: (usize, usize)) -> Vec<Vec<Seg>> {
    if view.findings.is_some() || view.tab != Tab::Projects {
        return Vec::new();
    }
    let shown = shown(ui, controller, view);
    nerv::over(ui, controller, &view.wall, (&shown, list_filter::kept(&shown, view.at())), size)
}

/// The tabs with how many rows each has, then the totals over every project.
fn header(ui: &Ui, controller: &Controller, view: &View) -> Vec<Seg> {
    let projects = format!("projects {}", controller.lint_targets().len());
    let rules = format!("rules {}", rules(controller).len());
    let tabs = [(Tab::Projects, (Icon::Folder, C::Blue), projects), (Tab::Rules, (Icon::Lint, C::Yellow), rules)];
    let mut segs: Vec<Seg> =
        tabs.into_iter().flat_map(|(tab, icon, label)| viewbar::tab(ui.nerd, icon, &label, view.tab == tab)).collect();
    segs.push(seg("  ", C::DarkGray));
    segs.extend(summary(ui, controller));
    segs
}

/// The tab's rows around the picked one.
fn body(ui: &mut Ui, controller: &Controller, view: &View, (cells, room): (usize, usize)) -> Vec<Vec<Seg>> {
    let targets = controller.lint_targets();
    if targets.is_empty() {
        return wrap(&[seg(format!(" {NOTHING_LINTS}"), C::DarkGray)], cells, 1, room);
    }
    let rows: Vec<Vec<Seg>> = match view.tab {
        Tab::Projects => targets.iter().map(|target| project_row(ui, controller, target, &view.stale, cells)).collect(),
        Tab::Rules => rules(controller).iter().map(|tally| rule_row(tally, cells)).collect(),
    };
    let mut lines = Vec::new();
    window(ui, controller, &mut lines, rows, (BAR_LIST, view), (cells, room));
    lines
}

/// The rows that pass the filter and fit around the picked one, it on the bar, each a click away.
fn window(
    ui: &mut Ui,
    controller: &Controller,
    lines: &mut Vec<Vec<Seg>>,
    rows: Vec<Vec<Seg>>,
    (list, view): (&'static str, &View),
    (cells, room): (usize, usize),
) {
    let shown = shown(ui, controller, view);
    if shown.is_empty() {
        let why = if rows.is_empty() { NO_FINDINGS } else { NONE_PASS };
        lines.push(vec![seg(format!(" {why}"), C::DarkGray)]);
        return;
    }
    let at = list_filter::kept(&shown, view.at());
    let index = shown.iter().position(|row| *row == at).unwrap_or(0);
    let bar = ui.motion.bar_of(list, index, ui.now);
    let room = room.saturating_sub(lines.len()).max(1);
    let first = index.saturating_sub(room.saturating_sub(1)).min(shown.len().saturating_sub(room));
    let passing = rows.into_iter().enumerate().filter(|(row, _)| shown.binary_search(row).is_ok());
    for (place, (at, row)) in passing.enumerate().skip(first).take(room) {
        let row = if place == bar { focus_row(row, cells) } else { fit(row, cells) };
        lines.push(aim(row, mouse::Target::Item(at)));
    }
}

/// `2 errors · 1 warning · 2 fixable · 1 failed · 1 can't lint`, and `linting 3/15` while a run lints.
fn summary(ui: &Ui, controller: &Controller) -> Vec<Seg> {
    let results: Vec<&LintResult> =
        controller.lint_targets().iter().filter_map(|target| controller.lint_results().get(&target.key)).collect();
    if results.is_empty() && !controller.lint_active() {
        return vec![seg(format!(" {NOT_RUN}"), C::DarkGray)];
    }
    let total = |count: fn(&LintResult) -> usize| results.iter().map(|result| count(result)).sum::<usize>();
    let errors = total(|result| result.count(Level::Error));
    let warnings = total(|result| result.count(Level::Warning));
    let fixable = total(LintResult::fixable);
    let cant = results.iter().filter(|result| result.status == Status::SetupError).count();
    let broke = results.iter().filter(|result| result.broke().is_some()).count();
    let fg = match (errors, warnings) {
        (0, 0) => C::Green,
        (0, _) => C::Yellow,
        _ => C::Red,
    };
    let mut said = Vec::new();
    if results.len() > cant + broke {
        let suppressed = seg(lint::suppressed_too(total(LintResult::suppressed)), C::DarkGray);
        said.push(vec![seg(lint::summary(errors, warnings, fixable), fg), suppressed]);
    }
    if broke > 0 {
        said.push(vec![seg(format!("{broke} {FAILED}"), C::Red)]);
    }
    if cant > 0 {
        said.push(vec![seg(format!("{cant} {CANT_LINT}"), C::Yellow)]);
    }
    if controller.lint_active() {
        let (done, of) = controller.lint_progress();
        let spinner = super::columns::spinner(ui);
        said.push(vec![seg(format!("{spinner} {LINTING} {done}/{of}"), C::Cyan)]);
    }
    let gap = |at: usize| seg(if at == 0 { " " } else { TAB_GAP }, C::DarkGray);
    said.into_iter().enumerate().flat_map(|(at, part)| std::iter::once(gap(at)).chain(part)).collect()
}

/// A project's row: its status glyph and name, what it found or why it can't lint, when it linted, how many errors are
/// suppressed, and `stale` when a file with findings changed since.
fn project_row(ui: &Ui, controller: &Controller, target: &Target, stale: &BTreeSet<String>, inner: usize) -> Vec<Seg> {
    let result = controller.lint_results().get(&target.key);
    let running = controller.lint_running() == Some(target.key.as_str());
    let (glyph, fg) = match result {
        _ if running => (super::columns::spinner(ui).to_string(), C::Cyan),
        None => ("·".into(), C::DarkGray),
        Some(result) => status_glyph(result),
    };
    let name = pad(&ellipsis(&target.name, NAME_CELLS), NAME_CELLS);
    let mut row = vec![seg(format!(" {glyph} "), fg), seg(name, C::White)];
    let Some(result) = result.filter(|_| !running) else {
        row.push(seg(if running { LINTING } else { NOT_LINTED }, C::DarkGray));
        return row;
    };
    match result.status {
        Status::SetupError => {
            let why = result.setup_errors.first().map_or(String::new(), |error| format!(" - {}", error.message));
            let room = inner.saturating_sub(NAME_CELLS + AGE_CELLS + 4);
            row.push(seg(pad(&ellipsis(&format!("{CANT_LINT}{why}"), room), room), C::Yellow));
        }
        Status::Cancelled => row.push(seg(pad(STOPPED, COUNT_CELLS * 3), C::DarkGray)),
        Status::Passed | Status::Failed => match result.broke() {
            Some(why) => row.push(seg(pad(&ellipsis(&failed(why), COUNT_CELLS * 3), COUNT_CELLS * 3), C::Red)),
            None => row.extend(counts(result)),
        },
    }
    row.push(seg(pad(&format!(" {}", age(result.at)), AGE_CELLS), C::DarkGray));
    if result.suppressed() > 0 {
        row.push(seg(format!(" {} {SUPPRESSED}", result.suppressed()), C::DarkGray));
    }
    if result.findings.iter().any(|finding| stale.contains(&finding.file)) {
        row.push(seg(format!(" {STALE}"), C::Yellow));
    }
    row
}

fn status_glyph(result: &LintResult) -> (String, C) {
    let (glyph, fg) = match result.status {
        Status::SetupError => ("!", C::Yellow),
        Status::Cancelled => ("–", C::DarkGray),
        Status::Failed => ("✗", C::Red),
        _ if result.count(Level::Warning) > 0 => ("⚠", C::Yellow),
        _ => ("✓", C::Green),
    };
    (glyph.into(), fg)
}

/// A project's errors, warnings and fixable findings - `clean` when it has none.
fn counts(result: &LintResult) -> Vec<Seg> {
    let (errors, warnings, fixable) = (result.count(Level::Error), result.count(Level::Warning), result.fixable());
    if errors + warnings == 0 {
        return vec![seg(pad(CLEAN, COUNT_CELLS * 3), C::Green)];
    }
    let cell = |count: usize, word: &str, fg: C| {
        let fg = if count == 0 { C::DarkGray } else { fg };
        let word = if count == 1 || word == FIXABLE { word.to_string() } else { format!("{word}s") };
        seg(pad(&format!("{count} {word}"), COUNT_CELLS), fg)
    };
    vec![cell(errors, "error", C::Red), cell(warnings, "warning", C::Yellow), cell(fixable, FIXABLE, C::Cyan)]
}

fn rule_row(tally: &RuleTally, inner: usize) -> Vec<Seg> {
    let (glyph, fg) = match tally.severity {
        Level::Error => ("✗", C::Red),
        Level::Warning => ("⚠", C::Yellow),
    };
    let rule_cells = RULE_CELLS.min(inner.saturating_sub(COUNT_CELLS * 3 + 4));
    let projects = if tally.projects == 1 { "1 project".to_string() } else { format!("{} projects", tally.projects) };
    let fixable = if tally.fixable == 0 { String::new() } else { format!("{} {FIXABLE}", tally.fixable) };
    vec![
        seg(format!(" {glyph} "), fg),
        seg(pad(&ellipsis(&tally.rule, rule_cells), rule_cells), C::White),
        seg(pad(&tally.count.to_string(), COUNT_CELLS / 2), fg),
        seg(pad(&projects, COUNT_CELLS), C::DarkGray),
        seg(fixable, C::Cyan),
    ]
}

/// A project's or a rule's findings: what it is, a project's setup errors with their hints, then the findings.
fn findings_lines(
    ui: &mut Ui,
    controller: &Controller,
    which: &Findings,
    view: &View,
    (inner, room): (usize, usize),
) -> Vec<Vec<Seg>> {
    let found = found(controller, which);
    let mut lines = vec![findings_header(controller, which, &found), Vec::new()];
    if let Findings::Project(key) = which {
        lines.extend(setup_lines(controller, key, inner));
        if found.is_empty() && lines.len() > HEADER_ROWS {
            lines.truncate(room);
            return lines;
        }
        let notes = controller.lint_results().get(key).map(|result| result.notes.clone()).unwrap_or_default();
        lines.extend(notes.iter().map(|note| vec![seg(ellipsis(&format!(" {note}"), inner), C::DarkGray)]));
    }
    let by_rule = matches!(which, Findings::Rule(_));
    let widest = |cells: fn(&(&str, &Finding), bool) -> usize| found.iter().map(|each| cells(each, by_rule)).max();
    let place_cells = widest(|(_, finding), _| place(finding).width()).unwrap_or_default().min(PLACE_CELLS);
    let beside_cells = widest(|each, by_rule| beside(each, by_rule).width()).unwrap_or_default().min(NAME_CELLS);
    let rows: Vec<Vec<Seg>> = found
        .iter()
        .map(|each| finding_row(each, by_rule, view.stale.contains(&each.1.file), (place_cells, beside_cells), inner))
        .collect();
    window(ui, controller, &mut lines, rows, (BAR_FINDINGS, view), (inner, room));
    lines
}

fn findings_header(controller: &Controller, which: &Findings, found: &[(&str, &Finding)]) -> Vec<Seg> {
    let named = match which {
        Findings::Project(key) => controller.lint_target(key).map_or(key.as_str(), |target| target.name.as_str()),
        Findings::Rule(rule) => rule.as_str(),
    };
    let reported: Vec<&Finding> = found.iter().map(|(_, finding)| *finding).filter(|each| !each.suppressed).collect();
    let count = |level: Level| reported.iter().filter(|finding| finding.severity == level).count();
    let fixable = reported.iter().filter(|finding| finding.fixable).count();
    let suppressed = lint::suppressed_too(found.len() - reported.len());
    let result = match which {
        Findings::Project(key) => controller.lint_results().get(key),
        Findings::Rule(_) => None,
    };
    let said = match result {
        Some(result) if result.broke().is_some() => FAILED.to_string(),
        Some(result) if result.status == Status::SetupError && found.is_empty() => CANT_LINT.to_string(),
        _ => lint::summary(count(Level::Error), count(Level::Warning), fixable) + &suppressed,
    };
    vec![seg(format!(" {named}"), C::White), seg(format!("{TAB_GAP}{said}"), C::DarkGray)]
}

/// Why a project can't lint: each setup error, its hint below it - or why its command failed, and what it printed.
fn setup_lines(controller: &Controller, key: &str, inner: usize) -> Vec<Vec<Seg>> {
    let Some(result) = controller.lint_results().get(key) else { return Vec::new() };
    let mut lines = Vec::new();
    for error in &result.setup_errors {
        let message = ellipsis(&format!(" ! {}: {}", error.kind.name(), error.message), inner);
        lines.push(vec![seg(message, C::Yellow)]);
        lines.push(vec![seg(ellipsis(&format!("   {}", error.hint), inner), C::Gray)]);
        if let Some(file) = &error.file {
            lines.push(vec![seg(ellipsis(&format!("   {file}"), inner), C::DarkGray)]);
        }
    }
    if let Some(why) = result.broke() {
        lines.push(vec![seg(ellipsis(&format!(" ✗ {why}"), inner), C::Red)]);
        let printed = result.output.split_last().map_or(&[][..], |(_, printed)| printed);
        lines.extend(printed.iter().map(|line| vec![seg(ellipsis(&format!("   {line}"), inner), C::Gray)]));
    }
    if !lines.is_empty() {
        lines.push(Vec::new());
    }
    lines
}

/// `✗ src/app/cart.ts:12:5  no-unused-vars  'x' is assigned a value but never used` - a rule's findings name their
/// project instead of the rule. A suppressed one is dimmed; one whose file changed since says so.
fn finding_row(
    found: &(&str, &Finding),
    by_rule: bool,
    stale: bool,
    (place_cells, beside_cells): (usize, usize),
    inner: usize,
) -> Vec<Seg> {
    let finding = found.1;
    let (glyph, fg) = match finding.severity {
        _ if finding.suppressed => ("·", C::DarkGray),
        Level::Error => ("✗", C::Red),
        Level::Warning => ("⚠", C::Yellow),
    };
    let (file_fg, said_fg) = if finding.suppressed { (C::DarkGray, C::DarkGray) } else { (C::White, C::Gray) };
    let marks = [(finding.fixable, FIXABLE), (finding.suppressed, SUPPRESSED), (stale, STALE)];
    let marks: Vec<&str> = marks.into_iter().filter(|(on, _)| *on).map(|(_, mark)| mark).collect();
    let marks = if marks.is_empty() { String::new() } else { format!(" ({})", marks.join(", ")) };
    let room = inner.saturating_sub(place_cells + beside_cells + 7);
    vec![
        seg(format!(" {glyph} "), fg),
        seg(pad(&ellipsis(&place(finding), place_cells), place_cells + 2), file_fg),
        seg(pad(&ellipsis(beside(found, by_rule), beside_cells), beside_cells + 2), C::DarkGray),
        seg(ellipsis(&format!("{}{marks}", finding.message), room), said_fg),
    ]
}

/// Where a finding is: `src/app/cart.ts:12:5`.
fn place(finding: &Finding) -> String {
    format!("{}:{}:{}", finding.file, finding.line, finding.column)
}

/// What's beside a finding's place: its rule, or a rule's finding its project.
fn beside<'a>((project, finding): &(&'a str, &'a Finding), by_rule: bool) -> &'a str {
    if by_rule { project } else { finding.rule_name() }
}
