//! `Alt+w`: the repo's worktrees (#36), a row each - its folder's name in a colour of its own, its branch, the tracked
//! files it changed (`●3`), how far it's ahead of and behind its upstream (`↑2 ↓1`), its last commit's age, its
//! folder's size (`≥` when the walk ran out of time) and its path, `here` on the one lazyrunner runs; the header says
//! the free space on the repo's volume. What git and the walk read comes in the background, filling the rows in. A
//! worktree another lazyrunner runs says so, with a dot for each of its apps in its state's colour (`lazyrunner ●●○`),
//! from the registry of those open - read again every second while the list shows. One started headless for an agent
//! says `headless` (`headless · ends with the session` when it lives only as long as the agent's session), and every
//! row names the agents that called its lazyrunner in the last 10 minutes, with what each is doing now (`▸
//! claude-code: testing 41/120`, [`worktree_board`]); the header says how full the machine's run gate is.
//!
//! `j` `k` pick one, `Enter` switches lazyrunner to it (the loop does: in place when it has the same profile; on a
//! worktree another lazyrunner runs it says where that one is instead). On a headless one's, `Enter` takes it over
//! when nothing runs here (the loop switches here to it and pulls its running apps over); otherwise it says to open
//! lazyrunner in that worktree, which takes it over as it starts. `n`
//! makes a new one and `Del` removes the picked one (`worktree_new`), `/` filters them, `y` copies the picked one's
//! path, `r` reads them again, `c` copies the database it uses for it - and what each shares ([`worktree_db`]). Below `diskFloorGb` the free space is amber; while the new one's branch is checked out
//! in a worktree, its row says so. `Del` on a worktree an agent called in the last 10 minutes, or `Enter` switching
//! this lazyrunner away from one, asks first: `an agent (claude-code · reviewer) is working here - y to do it anyway`.
//!
//! It moves (not with reduced motion): the bar glides to the picked row; after a switch the columns wipe in from the
//! left and the panel's rule flashes the worktree's name once. While lazyrunner runs a linked worktree, the rule
//! carries its name in its colour.
//!
//! `Tab` goes to the repo's branches and back ([`super::branches`]), the content sliding across; the title names both
//! tabs, the one showing bright.

use std::path::Path;
use std::time::Duration;

use crossterm::event::KeyEvent;
use lazyrunner_core::output::Hue;
use lazyrunner_core::run::database_files::size;
use lazyrunner_core::run::instances::{self, AgentCall, Instance, Lifetime};
use lazyrunner_core::run::worktrees::{self, Entry, MOST_DIRTY, below_floor};
use lazyrunner_core::run::{Controller, format_age};
use unicode_width::UnicodeWidthStr;

use super::branches::{self, Tab};
use super::icons::{self, Icon};
use super::keys;
use super::list_filter::ListFilter;
use super::migrations::{Confirm, Risk, SavePointYes};
use super::motion::ease;
use super::overlays::boxed;
use super::seg::{self, Seg, ellipsis, focus_row, on, pad, seg};
use super::theme::C;
use super::{Overlay, Ui, worktree_board, worktree_db, worktree_new};

/// The colours a worktree can have: picked by its path, the same every time.
pub const ACCENTS: [C; 5] = [C::Cyan, C::Magenta, C::Yellow, C::Green, C::Blue];
const INNER: usize = 132;
const FOOTER: &str = "j k pick · Enter switches to it · Tab branches · n new · Del removes it · c db copy · / filter · y path · r reads again · Esc closes";
/// The title: both tabs.
const TITLE: &str = "Worktrees · Branches";
const TABS: [&str; 2] = ["Worktrees", "Branches"];
const TAB_GAP: &str = " · ";
const HERE: &str = "here";
/// What a row shows for what's still being read.
const READING: &str = "…";
/// After a switch the columns wipe in over this long, and the rule's name stays lit this long.
const WIPE: Duration = Duration::from_millis(320);
const FLASH: Duration = Duration::from_millis(900);
/// The cells of a row's columns: name, `here`, branch, changed files, ahead/behind, age, size.
const NAME_CELLS: usize = 20;
const HERE_CELLS: usize = 6;
const BRANCH_CELLS: usize = 26;
const DIRTY_CELLS: usize = 6;
const AHEAD_CELLS: usize = 9;
const AGE_CELLS: usize = 8;
const SIZE_CELLS: usize = 10;
/// The rule's cells before the worktree's name.
const RULE_LEAD: usize = 3;
/// While the list shows, the registry of the lazyrunners open is read again this often.
const INSTANCES_EVERY: Duration = Duration::from_secs(1);
/// What a row says before the dots of the apps of the lazyrunner that runs it: interactive, headless, or headless
/// for the agent's session only.
const RUNS_THERE: &str = "lazyrunner";
const HEADLESS: &str = "headless";
const SESSION_BOUND: &str = "headless · ends with the session";

/// A worktree's colour, by its path.
pub fn color(path: &Path) -> C {
    ACCENTS[(worktrees::stamp(path) % ACCENTS.len() as u64) as usize]
}

/// `Alt+w`: the list, on the worktree lazyrunner runs; the worktrees and the branches are read again.
pub fn open(ui: &mut Ui, controller: &mut Controller) {
    controller.refresh_worktrees();
    controller.refresh_branches();
    controller.read_instances(Duration::ZERO);
    let filter = ListFilter::default();
    let index = shown(controller, &filter).iter().position(|entry| here(controller, entry)).unwrap_or(0);
    let (tab, branch) = (Tab::Worktrees, branches::Pick::default());
    ui.overlay = Some(Overlay::Worktrees { index, filter, form: None, tab, branch });
    branches::opened(ui);
}

/// The worktrees the filter lets through (`/`: the name, the branch, the path).
fn shown<'a>(controller: &'a Controller, filter: &ListFilter) -> Vec<&'a Entry> {
    let entries = controller.worktrees.entries.iter().flatten();
    entries.filter(|entry| filter.passes(&words(entry))).collect()
}

fn words(entry: &Entry) -> String {
    let worktree = &entry.worktree;
    format!("{} {} {}", worktree.name(), worktree.branch.as_deref().unwrap_or_default(), worktree.path.display())
}

/// On the tick, while the list shows: the lazyrunners open are read again, at most once a second.
pub fn tick(ui: &Ui, controller: &mut Controller) {
    if matches!(ui.overlay, Some(Overlay::Worktrees { .. })) {
        controller.read_instances(INSTANCES_EVERY);
    }
}

/// Whether it's the worktree lazyrunner runs.
fn here(controller: &Controller, entry: &Entry) -> bool {
    worktrees::same_path(&entry.worktree.path, &controller.root)
}

pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) {
    if worktree_new::key(ui, controller, name, key) {
        return;
    }
    if branches::showing(ui) {
        return branches::key(ui, controller, name);
    }
    let Some(Overlay::Worktrees { index, filter, .. }) = &mut ui.overlay else { return };
    if filter.key(name) {
        *index = 0;
        return;
    }
    let rows = shown(controller, filter);
    let count = rows.len();
    let picked = rows.get((*index).min(count.saturating_sub(1))).map(|entry| (*entry).clone());
    match name {
        "j" | "DownArrow" => *index = keys::wrapped(*index, 1, count.max(1)),
        "k" | "UpArrow" => *index = keys::wrapped(*index, -1, count.max(1)),
        "r" => controller.refresh_worktrees(),
        "Tab" => branches::toggle(ui, controller),
        "n" => worktree_new::open(ui),
        "c" => {
            if let Some(entry) = picked {
                worktree_db::copy(controller, &entry);
            }
        }
        "Delete" => {
            if let Some(entry) = picked {
                let working = agent_there(controller, &entry).filter(|_| !here(controller, &entry));
                match working {
                    Some(agent) => guard(ui, &agent, &entry.worktree.name(), Anyway::Remove(entry.worktree.path)),
                    None => worktree_new::ask_remove(ui, controller, &entry),
                }
            }
        }
        "Escape" | "q" | "Alt+w" => ui.overlay = None,
        "y" => {
            if let Some(entry) = picked {
                let path = entry.worktree.path.display().to_string();
                super::copy::put(ui.clipboard, controller, &path, &format!("{}'s path", entry.worktree.name()));
            }
        }
        "Enter" => {
            if let Some(entry) = picked {
                switch(ui, controller, &entry);
            }
        }
        _ => {}
    }
}

/// `Enter`: asks the loop to switch lazyrunner to `entry`'s worktree - not the one it runs, nor one whose folder is
/// gone.
pub(super) fn switch(ui: &mut Ui, controller: &mut Controller, entry: &Entry) {
    if here(controller, entry) {
        return;
    }
    if entry.worktree.prunable {
        let said = format!("{}'s folder is gone - git worktree prune forgets it", entry.worktree.name());
        controller.add_log(said, Hue::Yellow);
        return;
    }
    if let Some(there) = controller.instance_at(&entry.worktree.path).filter(|there| there.headless) {
        take_over(ui, controller, entry, there.channel.clone());
        return;
    }
    if let Some(there) = controller.instance_at(&entry.worktree.path) {
        let said = format!(
            "{} has a lazyrunner of its own (PID {}, in {}) - switch to its terminal",
            entry.worktree.name(),
            there.pid,
            there.root
        );
        controller.add_log(said, Hue::Yellow);
        return;
    }
    let current = controller.worktrees.entries.iter().flatten().find(|each| here(controller, each));
    if let Some(agent) = current.and_then(|current| agent_there(controller, current)) {
        let name = folder_name(&controller.root);
        return guard(ui, &agent, &name, Anyway::Switch(entry.worktree.path.clone()));
    }
    ui.switch_root = Some(entry.worktree.path.clone());
    ui.overlay = None;
}

/// What a yes on the agent guard does anyway: removes the worktree (asked as always), switches to it, or switches the
/// branch here (asked as always).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Anyway {
    Remove(std::path::PathBuf),
    Switch(std::path::PathBuf),
    Branch(lazyrunner_core::run::branches::Switch),
}

/// An agent called the lazyrunner of the worktree in `name` lately: asked first.
pub(super) fn guard(ui: &mut Ui, agent: &str, name: &str, anyway: Anyway) {
    let what = match &anyway {
        Anyway::Remove(_) => format!("Removing {name} deletes its folder under it."),
        Anyway::Switch(_) => format!("Switching away leaves it without lazyrunner in {name}."),
        Anyway::Branch(switch) => format!("Switching to {} changes the files under it.", switch.branch),
    };
    let lines = vec![
        format!("An agent ({agent}) is working here - y to do it anyway."),
        format!("It called lazyrunner in {name} in the last 10 minutes. {what}"),
    ];
    let yes = SavePointYes::AgentWorking(anyway);
    let confirm = Confirm { lines, jobs: Vec::new(), risk: Risk::Revert, save_point: Some(yes) };
    if ui.overlay.is_some() {
        ui.behind = ui.overlay.take();
    }
    ui.overlay = Some(Overlay::Confirm(Box::new(confirm)));
}

/// A yes on the agent guard: the removal or the branch switch is asked for as always, or the switch goes ahead.
pub fn anyway(ui: &mut Ui, controller: &mut Controller, anyway: Anyway) {
    let path = match &anyway {
        Anyway::Remove(path) | Anyway::Switch(path) => path,
        Anyway::Branch(switch) => return branches::ask(ui, controller, switch.clone()),
    };
    let found =
        controller.worktrees.entries.iter().flatten().find(|entry| worktrees::same_path(&entry.worktree.path, path));
    let Some(entry) = found.cloned() else { return };
    if let Anyway::Remove(_) = anyway {
        return worktree_new::ask_remove(ui, controller, &entry);
    }
    ui.switch_root = Some(entry.worktree.path.clone());
    ui.overlay = None;
    ui.behind = None;
}

/// `Enter` on a headless lazyrunner's worktree: the loop takes it over in place when nothing runs here; else the log
/// says to open lazyrunner there (this one would run two stacks).
fn take_over(ui: &mut Ui, controller: &mut Controller, entry: &Entry, channel: String) {
    if controller.states.iter().any(|state| state.is_running()) {
        let said = format!(
            "{} runs headless - open lazyrunner in {} to take it over (apps run here)",
            entry.worktree.name(),
            entry.worktree.path.display()
        );
        controller.add_log(said, Hue::Yellow);
        return;
    }
    ui.take_over = Some((entry.worktree.path.clone(), channel));
    ui.overlay = None;
}

/// lazyrunner switched to another worktree in place: the columns wipe in and the rule flashes its name.
pub fn switched(ui: &mut Ui, controller: &Controller) {
    ui.worktree_switched = Some((folder_name(&controller.root), color(&controller.root), ui.now));
}

/// How long ago the last switch was, while `length` hasn't passed and motion runs.
fn since_switch(ui: &Ui, length: Duration) -> Option<Duration> {
    let (_, _, at) = ui.worktree_switched.as_ref()?;
    let since = ui.now.saturating_duration_since(*at);
    (ui.motion.enabled && !ui.reduced_motion && since < length).then_some(since)
}

/// Whether a switch's wipe or flash is under way, the new worktree's form or the branches move.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    since_switch(ui, WIPE.max(FLASH)).is_some()
        || branches::animating(ui, controller)
        || worktree_new::animating(ui, controller)
        || worktree_db::animating(ui, controller)
}

/// The columns just after a switch: only as much of each row as the wipe has reached, from the left.
pub fn wipe(ui: &Ui, rows: Vec<Vec<Seg>>, cells: usize) -> Vec<Vec<Seg>> {
    let Some(since) = since_switch(ui, WIPE) else { return rows };
    let reached = (ease(since.as_secs_f64() / WIPE.as_secs_f64()) * cells as f64).round() as usize;
    rows.into_iter().map(|row| seg::cells(&row, 0, reached)).collect()
}

/// The panel's rule, `cells` wide: plain on the main checkout; on a linked worktree its name in its colour; just
/// after a switch the name lit a moment.
pub fn rule(ui: &Ui, controller: &Controller, cells: usize) -> Vec<Seg> {
    let linked = controller.in_linked_worktree();
    let flashing = since_switch(ui, FLASH).and(ui.worktree_switched.as_ref());
    let (name, color) = match flashing {
        Some((name, color, _)) => (name.clone(), *color),
        None if linked => (folder_name(&controller.root), color(&controller.root)),
        None => return vec![seg("─".repeat(cells), C::DarkGray)],
    };
    let label = format!(" {} {name} ", icons::icon(ui.nerd, Icon::Worktree));
    let rest = cells.saturating_sub(RULE_LEAD + label.width());
    let label = if flashing.is_some() { on(label, C::Black, color) } else { seg(label, color) };
    let line = if linked { color } else { C::DarkGray };
    super::columns::fit(vec![seg("─".repeat(RULE_LEAD), line), label, seg("─".repeat(rest), line)], cells)
}

/// A folder's name, as the rule and the switch's flash say it.
fn folder_name(path: &Path) -> String {
    path.file_name().map_or(String::new(), |name| name.to_string_lossy().into_owned())
}

/// The changed files: `●3`, `●999+` past the count, nothing when none.
fn dirty(entry: &Entry) -> Seg {
    match entry.details.map(|details| details.dirty) {
        None => seg(pad(READING, DIRTY_CELLS), C::DarkGray),
        Some(None | Some(0)) => seg(pad("", DIRTY_CELLS), C::DarkGray),
        Some(Some(count)) => {
            let more = if count >= MOST_DIRTY { "+" } else { "" };
            seg(pad(&format!("●{count}{more}"), DIRTY_CELLS), C::Yellow)
        }
    }
}

/// How far it's ahead of and behind its upstream: `↑2 ↓1`, `=` level with it, nothing without one.
fn ahead_behind(entry: &Entry) -> Vec<Seg> {
    let Some(details) = entry.details else { return vec![seg(pad(READING, AHEAD_CELLS), C::DarkGray)] };
    let (ahead, behind) = match details.ahead_behind {
        None => return vec![seg(pad("", AHEAD_CELLS), C::DarkGray)],
        Some((0, 0)) => return vec![seg(pad("=", AHEAD_CELLS), C::DarkGray)],
        Some(counts) => counts,
    };
    let up = if ahead > 0 { format!("↑{ahead} ") } else { String::new() };
    let down = if behind > 0 { format!("↓{behind}") } else { String::new() };
    let room = AHEAD_CELLS.saturating_sub(up.chars().count());
    vec![seg(up, C::Cyan), seg(pad(&down, room), C::Yellow)]
}

fn age(entry: &Entry) -> Seg {
    let text = match entry.details {
        None => READING.to_string(),
        Some(details) => details.commit_age.map_or(String::new(), |seconds| format_age(seconds as f64)),
    };
    seg(pad(&text, AGE_CELLS), C::DarkGray)
}

fn folder_size(entry: &Entry) -> Seg {
    let text = match entry.size {
        None => READING.to_string(),
        Some(found) if found.complete => size(found.bytes),
        Some(found) => format!("≥{}", size(found.bytes)),
    };
    seg(pad(&text, SIZE_CELLS), C::Gray)
}

/// The colour of an app's dot in the list, by its state in a word.
fn state_color(state: &str) -> C {
    match state {
        "up" => C::Green,
        "starting" | "building" => C::Yellow,
        instances::CRASHED => C::Red,
        _ => C::DarkGray,
    }
}

/// `lazyrunner ●●○`: another lazyrunner runs this worktree, an app each - filled while it runs, hollow stopped;
/// `headless` when it was started for an agent.
fn runs_there(there: &Instance) -> Vec<Seg> {
    let label = match (there.headless, there.lifetime) {
        (false, _) => RUNS_THERE,
        (true, Lifetime::Session) => SESSION_BOUND,
        (true, _) => HEADLESS,
    };
    let mut segs = vec![seg(format!("{label} "), if there.headless { C::Magenta } else { C::Cyan })];
    segs.extend(there.apps.iter().map(|app| {
        let dot = if app.state == instances::STOPPED { "○" } else { "●" };
        seg(dot, state_color(&app.state))
    }));
    segs.push(seg(" ", C::Gray));
    segs
}

/// The agents that called the lazyrunner of `entry`'s worktree lately, with what each is doing now; whether that
/// lazyrunner is this one.
fn agents_of<'a>(controller: &'a Controller, entry: &Entry) -> (Vec<&'a AgentCall>, bool) {
    let now = instances::now_secs();
    let recent = |call: &&AgentCall| now.saturating_sub(call.at) < instances::RECENT_AGENT_SECS;
    if let Some(there) = controller.instance_at(&entry.worktree.path) {
        return (there.recent_agents(now).collect(), false);
    }
    if here(controller, entry) {
        return (controller.agent_calls().iter().filter(recent).collect(), true);
    }
    (Vec::new(), false)
}

/// `▸ claude-code: testing 41/120`: the agents of the worktree in `folder`, each with what it's doing now (its identity
/// without the worktree, which the row names).
fn agents(ui: &Ui, controller: &Controller, entry: &Entry) -> Vec<Seg> {
    let folder = entry.worktree.name();
    let worktree = format!(" · {folder}");
    let (calls, here) = agents_of(controller, entry);
    calls
        .into_iter()
        .flat_map(|call| {
            let who = call.identity.replacen(&worktree, "", 1);
            let status = worktree_board::status(controller, call, here);
            worktree_board::agent(ui, &folder, &who, &call.identity, &status)
        })
        .collect()
}

/// Before the rows are drawn: what each agent on the board is doing, noted (a change cross-fades).
fn note_agents(ui: &mut Ui, controller: &Controller, list: &[&Entry]) {
    for entry in list {
        let (calls, here) = agents_of(controller, entry);
        let statuses: Vec<_> = calls
            .into_iter()
            .map(|call| (call.identity.clone(), worktree_board::status(controller, call, here)))
            .collect();
        worktree_board::note(ui, &entry.worktree.name(), &statuses);
    }
}

/// The agent that called `entry`'s lazyrunner in the last 10 minutes, if one did: switching it away or removing its
/// worktree would pull the checkout from under it.
pub fn agent_there(controller: &Controller, entry: &Entry) -> Option<String> {
    let (calls, _) = agents_of(controller, entry);
    let folder = format!(" · {}", entry.worktree.name());
    calls.first().map(|call| call.identity.replacen(&folder, "", 1))
}

/// A worktree's branch, after the branch icon; detached, its commit.
fn branch(ui: &Ui, entry: &Entry) -> Seg {
    let worktree = &entry.worktree;
    let icon = icons::icon(ui.nerd, Icon::Branch);
    match &worktree.branch {
        Some(branch) => seg(ellipsis(&format!("{icon} {branch}"), BRANCH_CELLS), C::Magenta),
        None => {
            let commit: String = worktree.head.chars().take(8).collect();
            seg(ellipsis(&format!("{icon} {commit} (detached)"), BRANCH_CELLS), C::DarkGray)
        }
    }
}

/// A worktree's row: the sharing line's cell or a space, its icon and name in its colour, `here`, its branch, what's
/// read of it (nothing when its folder is gone), its database's part, its path dimmed.
fn row(
    ui: &Ui,
    controller: &Controller,
    entry: &Entry,
    (inner, conflict, line): (usize, Option<&str>, Option<Seg>),
) -> Vec<Seg> {
    let worktree = &entry.worktree;
    let tint = color(&worktree.path);
    let flag = match (worktree.prunable, worktree.locked) {
        (true, _) => " (folder gone)",
        (_, true) => " (locked)",
        _ => "",
    };
    let mut row = vec![
        line.unwrap_or_else(|| seg(" ", tint)),
        seg(format!("{} ", icons::icon(ui.nerd, Icon::Worktree)), tint),
        seg(ellipsis(&worktree.name(), NAME_CELLS), tint),
        seg(pad(if here(controller, entry) { HERE } else { "" }, HERE_CELLS), C::Green),
        branch(ui, entry),
        seg(" ", C::Gray),
    ];
    if worktree.prunable {
        row.push(seg(pad("", DIRTY_CELLS + AHEAD_CELLS + AGE_CELLS + SIZE_CELLS), C::DarkGray));
    } else {
        row.push(dirty(entry));
        row.extend(ahead_behind(entry));
        row.extend([age(entry), folder_size(entry)]);
    }
    if let Some(there) = controller.instance_at(&worktree.path) {
        row.extend(runs_there(there));
    }
    row.extend(agents(ui, controller, entry));
    row.extend(worktree_db::status(ui, controller, entry));
    let room = inner.saturating_sub(seg::width(&row));
    let removing =
        controller.removing_worktree.as_deref().is_some_and(|path| worktrees::same_path(path, &worktree.path));
    row.push(match conflict {
        _ if removing => seg(ellipsis(&format!("removing {READING}"), room), C::Yellow),
        Some(name) if name == worktree.name() => seg(ellipsis(&format!("◂ checked out in {name}"), room), C::Yellow),
        _ => seg(
            ellipsis(&format!("{}{}{flag}", slot(controller, &worktree.path), worktree.path.display()), room),
            C::DarkGray,
        ),
    });
    row
}

/// `wt1 · `: the slot a worktree holds (#36), before its path.
fn slot(controller: &Controller, path: &std::path::Path) -> String {
    controller.slot_at(path).map_or_else(String::new, |number| format!("wt{number} · "))
}

/// The header: how many worktrees, the free space on the repo's volume, whether they're still being read.
fn header(controller: &Controller, count: usize) -> Vec<Seg> {
    let board = &controller.worktrees;
    let plural = if count == 1 { "" } else { "s" };
    let mut head = vec![seg(format!(" {count} worktree{plural}"), C::White)];
    let floor = controller.disk_floor();
    match board.free {
        Some(free) if below_floor(Some(free), floor) => {
            let said = format!(" · {} free on this volume - below diskFloorGb ({})", size(free), size(floor));
            head.push(seg(said, C::Yellow));
        }
        Some(free) => head.push(seg(format!(" · {} free on this volume", size(free)), C::Gray)),
        None => {}
    }
    head.push(worktree_board::gate(controller));
    if board.reading {
        head.push(seg(format!(" · reading {READING}"), C::DarkGray));
    }
    head
}

pub fn rows(ui: &mut Ui, controller: &Controller, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(Overlay::Worktrees { index, filter, tab, .. }) = &ui.overlay else { return Vec::new() };
    let (index, filter, tab) = (*index, filter.clone(), *tab);
    let list = shown(controller, &filter);
    let inner = cells.saturating_sub(8).clamp(20, INNER + worktree_db::cells(ui, controller, &list));
    let (lines, footer) = match tab {
        Tab::Worktrees => {
            let lines = worktree_lines(ui, controller, (index, &filter, &list), inner);
            let footer = worktree_new::footer(ui, controller).or(filter.hint().map(str::trim_start));
            (lines, footer.unwrap_or(FOOTER).to_string())
        }
        Tab::Branches => branches::lines(ui, controller, inner),
    };
    let lines = branches::slide(ui, lines, inner);
    let title = icons::titled(ui.nerd, Icon::Worktree, TITLE);
    tabbed(boxed(&title, lines, &footer, cells, rows, inner), &title, tab)
}

/// The box's title as both tabs: the one showing bright, the other dim.
fn tabbed(rows: Vec<Vec<Seg>>, title: &str, tab: Tab) -> Vec<Vec<Seg>> {
    let framed = format!(" {title} ");
    let lit = |at: usize| if at == tab.place() { C::White } else { C::DarkGray };
    rows.into_iter()
        .map(|row| {
            row.into_iter()
                .flat_map(|part| {
                    if part.text != framed {
                        return vec![part];
                    }
                    let lead = title.strip_suffix(TITLE).unwrap_or_default();
                    vec![
                        Seg { text: format!(" {lead}"), fg: C::White, ..part.clone() },
                        Seg { text: TABS[0].to_string(), fg: lit(0), ..part.clone() },
                        Seg { text: TAB_GAP.to_string(), fg: C::DarkGray, ..part.clone() },
                        Seg { text: format!("{} ", TABS[1]), fg: lit(1), ..part },
                    ]
                })
                .collect()
        })
        .collect()
}

/// The Worktrees tab's lines: the header, the filter, a row each (the picked one on the bar), the new worktree's form.
fn worktree_lines(
    ui: &mut Ui,
    controller: &Controller,
    (index, filter, list): (usize, &ListFilter, &[&Entry]),
    inner: usize,
) -> Vec<Vec<Seg>> {
    note_agents(ui, controller, list);
    let index = index.min(list.len().saturating_sub(1));
    let bar = ui.motion.bar_of(TABS[0], index, ui.now);
    let total = controller.worktrees.entries.as_ref().map_or(0, Vec::len);
    let mut lines = vec![header(controller, total)];
    lines.extend(filter.line(ui.cursor()));
    lines.push(Vec::new());
    match &controller.worktrees.entries {
        None if controller.worktrees.reading => lines.push(vec![seg(" Reading the worktrees…", C::DarkGray)]),
        None => lines.push(vec![seg(" git can't list worktrees here - not a git repository?", C::DarkGray)]),
        Some(_) if list.is_empty() => lines.push(vec![seg(" No worktree matches the filter.", C::DarkGray)]),
        Some(_) => {}
    }
    let conflict = worktree_new::conflict(ui, controller);
    let gutters = worktree_db::gutters(ui, controller, list);
    for (at, (entry, gutter)) in list.iter().zip(gutters).enumerate() {
        let line = row(ui, controller, entry, (inner, conflict.as_deref(), gutter));
        lines.push(if at == bar { focus_row(line, inner) } else { line });
    }
    lines.extend(worktree_new::rows(ui, controller, inner));
    lines
}
