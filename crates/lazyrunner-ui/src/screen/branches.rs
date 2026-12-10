//! `Tab` in the worktree list (#36): the repo's branches, a row each - the checkout's own first, then the newest
//! commit first; the configured remote's branches without a local one marked `remote`. A row shows the branch's name,
//! the worktree that has it checked out (`⑂ fix-login`, or `here`), how far it's ahead of and behind the default branch
//! as a bar from a centre line - amber cells left for behind, green right for ahead, ten a side at most, the counts
//! beside it - its upstream's `↑2 ↓1`, its open pull request (`#123` with a dot for its checks: green passing, red
//! failing, amber pulsing pending, dim none; a draft's dimmed, an approved one's `✓`), its last commit's age and
//! subject. The branches are read in the background as the list opens and on `r`; the pull requests through `gh`, once
//! each time the list opens, as the tab first shows - without `gh` or its sign-in, a line says so and nothing else
//! changes.
//!
//! `Enter` switches this checkout to the picked branch (`git switch`, `--track` for a remote one) after a yes that
//! names the apps that restart. Refused: a branch another worktree has (a box offers to switch lazyrunner to that one),
//! changes here (`commit or stash first` - never stashed for you), and - asked first, as in the list - an agent that
//! called here in the last 10 minutes. `n` opens the new worktree's form on the branch, `o` opens its pull request,
//! `y` copies its name, `/` filters.
//!
//! It moves (not with reduced motion, where values change in place): the rows cascade in as the tab shows, each bar
//! growing out from its centre line; the tabs slide across as a screen does; a pending dot pulses and a settled one
//! flares once; after a switch the new current row rises to the top and the panel's branch chip flashes once.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use lazyrunner_core::config::Toggle;
use lazyrunner_core::output::Hue;
use lazyrunner_core::run::branches::{self as listed, Branch, Switch};
use lazyrunner_core::run::pulls::{Checks, Pull, Pulls};
use lazyrunner_core::run::{Controller, format_age, instances, worktrees};

use super::icons::{self, Icon};
use super::list_filter::ListFilter;
use super::migrations::{Confirm, Risk, SavePointYes};
use super::motion::ease;
use super::seg::{self, Seg, ellipsis, focus_row, on, pad, seg};
use super::theme::C;
use super::worktrees::{self as list, Anyway};
use super::{Overlay, Ui, keys};

const FOOTER: &str = "j k pick · Enter switches here · Tab worktrees · n worktree for it · o opens its PR · / filter · y name · r reads · Esc closes";
/// The list the selection bar is on, while this tab shows.
const BAR_LIST: &str = "branches";
/// The rows come in this far apart, the last no later than this; each bar grows this long.
const CASCADE_STEP: Duration = Duration::from_millis(10);
const CASCADE_MOST: Duration = Duration::from_millis(200);
const GROW: Duration = Duration::from_millis(180);
/// The tabs slide across this long; a pending dot pulses once this often; a settled one flares this long; the new
/// current row rises this long; the panel's branch chip flashes this long.
const SLIDE: Duration = Duration::from_millis(150);
const PULSE: Duration = Duration::from_millis(1000);
const FLARE: Duration = Duration::from_millis(120);
const RISE: Duration = Duration::from_millis(160);
const CHIP: Duration = Duration::from_millis(400);
/// The bar's cells a side at most, and a count's cells beside it.
const SIDE: usize = 10;
const COUNT_CELLS: usize = 4;
const MOST_COUNT: usize = 9999;
const BAR_CELLS: usize = 2 * (COUNT_CELLS + 1 + SIDE) + 1;
const CELL: &str = "▮";
const CENTRE: &str = "│";
/// The cells of a row's columns: name, `remote`, where it's checked out, its upstream, its pull request, its age.
const NAME_CELLS: usize = 24;
const REMOTE_CELLS: usize = 7;
const WHERE_CELLS: usize = 16;
const UPSTREAM_CELLS: usize = 10;
const PULL_CELLS: usize = 14;
const AGE_CELLS: usize = 7;
const HERE: &str = "here";
const REMOTE: &str = "remote";
const GONE: &str = "gone";
const LEVEL: &str = "=";
const DOT: &str = "●";
const APPROVED: &str = "✓";
const READING: &str = "…";

/// The worktree list's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Worktrees,
    Branches,
}

impl Tab {
    /// Its place in the title, from the left.
    pub fn place(self) -> usize {
        match self {
            Self::Worktrees => 0,
            Self::Branches => 1,
        }
    }
}

/// The Branches tab's picked row, and its own `/` filter.
#[derive(Clone, Debug, Default)]
pub struct Pick {
    pub index: usize,
    pub filter: ListFilter,
}

/// What moves: when the tab last came into view (the rows cascade in, their bars grow), the last tab switch (the
/// content slides), whether the pull requests were asked for since the list opened, each pull request's checks as
/// last shown with when they last settled (a flare), the row a switch made current with the row it rose from, and when
/// the panel's branch chip flashed.
#[derive(Debug, Default)]
pub struct Motion {
    shown: Option<Instant>,
    tab: Option<(Tab, Instant)>,
    pulls_asked: bool,
    checks: HashMap<u32, (Checks, Option<Instant>)>,
    rise: Option<(String, usize, Instant)>,
    chip: Option<Instant>,
}

/// Whether it moves: not with reduced motion, nor in the screen tests' frozen frames.
fn moving(ui: &Ui) -> bool {
    super::stack::moving(ui)
}

/// How far into a motion that began `at` it is now, while it lasts `length` and motion runs.
fn into(ui: &Ui, at: Option<Instant>, length: Duration) -> Option<Duration> {
    let since = ui.now.saturating_duration_since(at?);
    (moving(ui) && since < length).then_some(since)
}

/// Whether the worktree list shows its Branches tab.
pub fn showing(ui: &Ui) -> bool {
    matches!(&ui.overlay, Some(Overlay::Worktrees { tab: Tab::Branches, .. }))
}

/// The list opened: the pull requests are read again once this tab shows.
pub fn opened(ui: &mut Ui) {
    (ui.branches.shown, ui.branches.tab, ui.branches.pulls_asked) = (None, None, false);
}

/// `Tab`: the other tab, sliding in; the Branches tab cascades in, and asks `gh` the first time since the list opened.
pub fn toggle(ui: &mut Ui, controller: &mut Controller) {
    let Some(Overlay::Worktrees { tab, .. }) = &mut ui.overlay else { return };
    *tab = if *tab == Tab::Worktrees { Tab::Branches } else { Tab::Worktrees };
    let to = *tab;
    ui.branches.tab = Some((to, ui.now));
    if to == Tab::Worktrees {
        return;
    }
    ui.branches.shown = Some(ui.now);
    if !ui.branches.pulls_asked && !controller.branches.pulls_reading {
        controller.read_pulls();
    }
    ui.branches.pulls_asked = true;
}

/// An agent read the branches (following): the list shows its Branches tab.
pub fn show(ui: &mut Ui, controller: &mut Controller) {
    if matches!(&ui.overlay, Some(Overlay::Worktrees { .. })) && !showing(ui) {
        toggle(ui, controller);
    }
}

/// The branches the filter lets through (`/`: the name, the subject, the pull request), the checkout's own first.
fn shown<'a>(controller: &'a Controller, filter: &ListFilter) -> Vec<&'a Branch> {
    let Some(listing) = &controller.branches.listing else { return Vec::new() };
    let all = listed::ordered(listing, &controller.branch);
    all.into_iter().filter(|branch| filter.passes(&words(controller, branch))).collect()
}

fn words(controller: &Controller, branch: &Branch) -> String {
    let pull =
        controller.branches.pull(branch).map_or_else(String::new, |pull| format!("#{} {}", pull.number, pull.title));
    format!("{} {} {pull}", branch.shown(), branch.subject)
}

/// Whether it's the branch the checkout lazyrunner runs is on.
fn current(controller: &Controller, branch: &Branch) -> bool {
    branch.remote.is_none() && branch.name == controller.branch
}

pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let Some(Overlay::Worktrees { branch: pick, .. }) = &mut ui.overlay else { return };
    if pick.filter.key(name) {
        pick.index = 0;
        return;
    }
    let list = shown(controller, &pick.filter);
    let count = list.len();
    let picked = list.get(pick.index.min(count.saturating_sub(1))).map(|branch| (*branch).clone());
    match name {
        "j" | "DownArrow" => pick.index = keys::wrapped(pick.index, 1, count.max(1)),
        "k" | "UpArrow" => pick.index = keys::wrapped(pick.index, -1, count.max(1)),
        "Tab" => toggle(ui, controller),
        "r" => controller.refresh_branches(),
        "Escape" | "q" | "Alt+w" => ui.overlay = None,
        _ => {
            if let Some(branch) = picked {
                act(ui, controller, name, &branch);
            }
        }
    }
}

/// A key on the picked branch: `Enter` switches here, `n` a worktree for it, `o` its pull request, `y` its name.
fn act(ui: &mut Ui, controller: &mut Controller, name: &str, branch: &Branch) {
    match name {
        "Enter" => switch(ui, controller, branch),
        "n" => {
            toggle(ui, controller);
            super::worktree_new::open_for(ui, controller, &branch.shown());
        }
        "o" => open_pull(ui, controller, branch),
        "y" => super::copy::put(ui.clipboard, controller, &branch.shown(), "the branch's name"),
        _ => {}
    }
}

/// `o`: the branch's pull request in the browser.
fn open_pull(ui: &Ui, controller: &mut Controller, branch: &Branch) {
    let url = controller.branches.pull(branch).map(|pull| pull.url.clone()).filter(|url| !url.is_empty());
    match url {
        Some(url) => super::links::open_url(ui, controller, &url),
        None => {
            let why =
                controller.branches.pulls.note().map_or_else(String::new, |note| format!(" (pull requests: {note})"));
            controller.add_log(format!("{} has no open pull request{why}", branch.shown()), Hue::DarkGray);
        }
    }
}

/// The worktree other than this one that has `branch` checked out.
fn elsewhere(controller: &Controller, branch: &Branch) -> Option<worktrees::Entry> {
    let entry = controller.worktrees.checked_out(&branch.name).filter(|_| branch.remote.is_none())?;
    (!worktrees::same_path(&entry.worktree.path, &controller.root)).then(|| entry.clone())
}

/// The tracked files this checkout changed, when there are some.
fn changed_here(controller: &Controller) -> Option<usize> {
    controller.worktrees.entry(&controller.root)?.details?.dirty.filter(|count| *count > 0)
}

/// `Enter`: this checkout switched to `branch` - asked first, refused while another worktree has it or there are
/// changes here, asked about first while an agent works here.
fn switch(ui: &mut Ui, controller: &mut Controller, branch: &Branch) {
    if current(controller, branch) {
        return;
    }
    if let Some(entry) = elsewhere(controller, branch) {
        return offer(ui, &branch.name, &entry);
    }
    if let Some(count) = changed_here(controller) {
        let files = if count == 1 { "file" } else { "files" };
        let said = format!(
            "This worktree has {count} changed {files} - commit or stash first; lazyrunner never stashes them for you"
        );
        return controller.add_log(said, Hue::Yellow);
    }
    let here = controller.worktrees.entry(&controller.root).cloned();
    if let Some(agent) = here.as_ref().and_then(|here| list::agent_there(controller, here)) {
        let name = controller.root.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        return list::guard(ui, &agent, &name, Anyway::Branch(branch.switch()));
    }
    ask(ui, controller, branch.switch());
}

/// Another worktree has the branch: `Enter` there instead - `y` switches lazyrunner to that worktree.
fn offer(ui: &mut Ui, branch: &str, entry: &worktrees::Entry) {
    let name = entry.worktree.name();
    let lines = vec![
        format!("It's checked out in {} {name} - Enter there instead.", icons::icon(ui.nerd, Icon::Worktree)),
        format!("git checks {branch} out in one worktree only. y switches lazyrunner to {name}."),
    ];
    let yes = SavePointYes::GoToWorktree(entry.worktree.path.clone());
    confirm(ui, Confirm { lines, jobs: Vec::new(), risk: Risk::Revert, save_point: Some(yes) });
}

/// The yes before a switch: the branch, the command, and what happens to the apps that run.
pub fn ask(ui: &mut Ui, controller: &Controller, switch: Switch) {
    let target = match &switch.remote {
        Some(remote) => format!("{}, tracking {remote}/{}", switch.branch, switch.branch),
        None => switch.branch.clone(),
    };
    let mut lines = vec![
        format!("Switch this worktree to {target}?"),
        format!("git {} in {}.", switch.args().join(" "), controller.root.display()),
    ];
    lines.extend(restarts(controller));
    let yes = SavePointYes::SwitchBranch(switch);
    confirm(ui, Confirm { lines, jobs: Vec::new(), risk: Risk::Revert, save_point: Some(yes) });
}

/// What a switch does to the apps that run: those that build are rebuilt and restarted (with auto-restart on), those
/// that watch their own files keep running.
fn restarts(controller: &Controller) -> Vec<String> {
    let (restart, keep) = controller.branch_switch_restarts();
    let auto = controller.setting(Toggle::AutoRestartOnBranchChange);
    let verb =
        |names: &[String], one: &str, more: &str| if names.len() == 1 { one.to_string() } else { more.to_string() };
    let mut said = Vec::new();
    match (restart.is_empty(), auto) {
        (true, _) if keep.is_empty() => said.push("Nothing runs, so nothing restarts.".to_string()),
        (true, _) => {}
        (false, true) => {
            let is = verb(&restart, "is", "are");
            said.push(format!("{} {is} rebuilt and restarted on it.", restart.join(", ")));
        }
        (false, false) => {
            let keeps = verb(&restart, "keeps", "keep");
            said.push(format!("{} {keeps} the old build - auto-restart is off (R restarts).", restart.join(", ")));
        }
    }
    if !keep.is_empty() {
        let keeps = verb(&keep, "keeps", "keep");
        said.push(format!("{} {keeps} running - watching its own files.", keep.join(", ")));
    }
    said
}

fn confirm(ui: &mut Ui, confirm: Confirm) {
    if ui.overlay.is_some() {
        ui.behind = ui.overlay.take();
    }
    ui.overlay = Some(Overlay::Confirm(Box::new(confirm)));
}

/// A yes on the offer: lazyrunner switched to the worktree in `path`, as `Enter` on its row does.
pub fn go_to(ui: &mut Ui, controller: &mut Controller, path: &Path) {
    let found =
        controller.worktrees.entries.iter().flatten().find(|entry| worktrees::same_path(&entry.worktree.path, path));
    let Some(entry) = found.cloned() else { return };
    list::switch(ui, controller, &entry);
    if ui.switch_root.is_some() || ui.take_over.is_some() {
        ui.behind = None;
    }
}

/// Each tick: a switch made here - the new current row rises to the top (and is picked), the panel's chip flashes.
pub fn tick(ui: &mut Ui, controller: &mut Controller) {
    let Some((from, to)) = controller.branch_switched.take() else { return };
    let rose = controller.branches.listing.as_ref().and_then(|listing| {
        listed::ordered(listing, &from).iter().position(|branch| branch.remote.is_none() && branch.name == to)
    });
    ui.branches.rise = Some((to, rose.unwrap_or(0), ui.now));
    ui.branches.chip = Some(ui.now);
    for overlay in [ui.overlay.as_mut(), ui.behind.as_mut()].into_iter().flatten() {
        if let Overlay::Worktrees { branch, .. } = overlay {
            branch.index = 0;
        }
    }
}

/// Whether the panel's branch chip is lit: just after a switch made here.
pub fn chip_lit(ui: &Ui) -> bool {
    into(ui, ui.branches.chip, CHIP).is_some()
}

/// Whether something on the tab moves, or the panel's chip flashes.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    let motion = &ui.branches;
    let open = matches!(ui.overlay, Some(Overlay::Worktrees { .. }));
    let tab = open && into(ui, motion.tab.map(|(_, at)| at), SLIDE).is_some();
    let showing = showing(ui)
        && (into(ui, motion.shown, CASCADE_MOST + GROW).is_some()
            || into(ui, motion.rise.as_ref().map(|(.., at)| *at), RISE).is_some()
            || motion.checks.values().any(|(_, at)| into(ui, *at, FLARE).is_some())
            || pending(ui, controller));
    chip_lit(ui) || tab || showing
}

/// Whether a pending pull request's dot pulses on the tab.
fn pending(ui: &Ui, controller: &Controller) -> bool {
    let Pulls::Read(pulls) = &controller.branches.pulls else { return false };
    moving(ui) && pulls.iter().any(|pull| pull.checks == Checks::Pending)
}

/// The tab's content sliding in after `Tab`, from the side its tab is on.
pub fn slide(ui: &Ui, lines: Vec<Vec<Seg>>, inner: usize) -> Vec<Vec<Seg>> {
    let Some((to, at)) = ui.branches.tab else { return lines };
    let Some(since) = into(ui, Some(at), SLIDE) else { return lines };
    super::screens::slid(lines, inner, since.as_secs_f64() / SLIDE.as_secs_f64(), to == Tab::Branches)
}

/// The tab's lines, `inner` wide, and its footer: the header, the filter, a row each (the picked one on the bar), and
/// why there are no pull requests, once.
pub fn lines(ui: &mut Ui, controller: &Controller, inner: usize) -> (Vec<Vec<Seg>>, String) {
    let Some(Overlay::Worktrees { branch: pick, .. }) = &ui.overlay else { return (Vec::new(), String::new()) };
    let (index, filter) = (pick.index, pick.filter.clone());
    let list = shown(controller, &filter);
    let index = index.min(list.len().saturating_sub(1));
    let bar = ui.motion.bar_of(BAR_LIST, index, ui.now);
    let mut lines = vec![header(controller)];
    lines.extend(filter.line(ui.cursor()));
    lines.push(Vec::new());
    let empty = match &controller.branches.listing {
        None if controller.branches.reading => Some(" Reading the branches…"),
        None => Some(" git can't list branches here - not a git repository?"),
        Some(_) if list.is_empty() => Some(" No branch matches the filter."),
        Some(_) => None,
    };
    lines.extend(empty.map(|said| vec![seg(said, C::DarkGray)]));
    note_checks(ui, controller, &list);
    for (at, place) in risen(ui, &list).into_iter().enumerate() {
        if !arrived(ui, at) {
            lines.push(Vec::new());
            continue;
        }
        let line = row(ui, controller, list[place], inner, grown(ui, at));
        lines.push(if place == bar { focus_row(line, inner) } else { line });
    }
    if let Some(note) = controller.branches.pulls.note() {
        lines.push(vec![seg(format!(" pull requests: {note}"), C::DarkGray)]);
    }
    (lines, filter.hint().map(str::trim_start).unwrap_or(FOOTER).to_string())
}

/// The header: how many branches, what they're counted against, how many pull requests are open, whether they're
/// still being read.
fn header(controller: &Controller) -> Vec<Seg> {
    let board = &controller.branches;
    let count = board.listing.as_ref().map_or(0, |listing| listing.branches.len());
    let plural = if count == 1 { "" } else { "es" };
    let mut head = vec![seg(format!(" {count} branch{plural}"), C::White)];
    if let Some(base) = board.listing.as_ref().and_then(|listing| listing.base.as_deref()) {
        head.push(seg(format!(" · ahead of and behind {base}"), C::Gray));
    }
    if let Pulls::Read(pulls) = &board.pulls {
        let plural = if pulls.len() == 1 { "" } else { "s" };
        head.push(seg(format!(" · {} open pull request{plural}", pulls.len()), C::Gray));
    }
    if board.reading || board.pulls_reading {
        head.push(seg(format!(" · reading {READING}"), C::DarkGray));
    }
    head
}

/// The rows in the order they show: as listed, but just after a switch the new current one (listed first) still on its
/// way up from where it was.
fn risen(ui: &Ui, list: &[&Branch]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..list.len()).collect();
    let Some((name, from, at)) = &ui.branches.rise else { return order };
    let Some(since) = into(ui, Some(*at), RISE) else { return order };
    let first = list.first().is_some_and(|branch| branch.remote.is_none() && branch.name == *name);
    if first && !order.is_empty() {
        let left = 1.0 - ease(since.as_secs_f64() / RISE.as_secs_f64());
        let place = ((*from).min(order.len() - 1) as f64 * left).round() as usize;
        let moving = order.remove(0);
        order.insert(place, moving);
    }
    order
}

/// How long after the tab showed the row in place `at` comes in.
fn delay(at: usize) -> Duration {
    CASCADE_STEP.saturating_mul(u32::try_from(at).unwrap_or(u32::MAX)).min(CASCADE_MOST)
}

/// Whether the row in place `at` has come in yet.
fn arrived(ui: &Ui, at: usize) -> bool {
    into(ui, ui.branches.shown, delay(at)).is_none()
}

/// How far the bar of the row in place `at` has grown, 0 to 1.
fn grown(ui: &Ui, at: usize) -> f64 {
    let Some(since) = into(ui, ui.branches.shown, delay(at) + GROW) else { return 1.0 };
    ease(since.saturating_sub(delay(at)).as_secs_f64() / GROW.as_secs_f64())
}

/// Before the rows are drawn: each pull request's checks noted - one that settles (passing or failing) flares.
fn note_checks(ui: &mut Ui, controller: &Controller, list: &[&Branch]) {
    let now = ui.now;
    for pull in list.iter().filter_map(|branch| controller.branches.pull(branch)) {
        let settled = matches!(pull.checks, Checks::Passing | Checks::Failing);
        let flare = match ui.branches.checks.get(&pull.number) {
            Some((before, _)) if *before != pull.checks && settled => Some(now),
            Some((_, at)) => *at,
            None => None,
        };
        ui.branches.checks.insert(pull.number, (pull.checks, flare));
    }
}

/// A branch's row: its name, `remote`, where it's checked out, its bar, its upstream, its pull request, its age, its
/// subject.
fn row(ui: &Ui, controller: &Controller, branch: &Branch, inner: usize, grown: f64) -> Vec<Seg> {
    let tint = if current(controller, branch) { C::Green } else { C::Magenta };
    let icon = icons::icon(ui.nerd, Icon::Branch);
    let mut row = vec![
        seg(format!(" {icon} "), tint),
        seg(pad(&ellipsis(&branch.shown(), NAME_CELLS), NAME_CELLS), tint),
        seg(pad(if branch.remote.is_some() { REMOTE } else { "" }, REMOTE_CELLS), C::DarkGray),
        place(ui, controller, branch),
    ];
    row.extend(bar(branch, grown));
    row.extend(upstream(branch));
    row.extend(pull(ui, controller, branch));
    row.push(age(branch));
    let room = inner.saturating_sub(seg::width(&row));
    row.push(seg(ellipsis(&branch.subject, room), C::Gray));
    row
}

/// Where it's checked out: `here`, `⑂ fix-login` in that worktree's colour, or nowhere.
fn place(ui: &Ui, controller: &Controller, branch: &Branch) -> Seg {
    if current(controller, branch) {
        return seg(pad(HERE, WHERE_CELLS), C::Green);
    }
    match controller.worktrees.checked_out(&branch.name).filter(|_| branch.remote.is_none()) {
        Some(entry) if worktrees::same_path(&entry.worktree.path, &controller.root) => {
            seg(pad(HERE, WHERE_CELLS), C::Green)
        }
        Some(entry) => {
            let said = format!("{} {}", icons::icon(ui.nerd, Icon::Worktree), entry.worktree.name());
            seg(pad(&ellipsis(&said, WHERE_CELLS - 1), WHERE_CELLS), list::color(&entry.worktree.path))
        }
        None => seg(pad("", WHERE_CELLS), C::DarkGray),
    }
}

/// A count beside the bar: nothing for none.
fn count(count: usize) -> String {
    match count {
        0 => String::new(),
        _ if count > MOST_COUNT => format!("{MOST_COUNT}+"),
        _ => count.to_string(),
    }
}

/// How far it's ahead of and behind the default branch: amber cells left of the centre line for behind, green right
/// for ahead, `grown` of their length, the counts beside them; blank when not counted.
fn bar(branch: &Branch, grown: f64) -> Vec<Seg> {
    let Some((ahead, behind)) = branch.base else { return vec![seg(" ".repeat(BAR_CELLS), C::DarkGray)] };
    let cells = |count: usize| ((count.min(SIDE) as f64) * grown.clamp(0.0, 1.0)).round() as usize;
    let (left, right) = (cells(behind), cells(ahead));
    vec![
        seg(format!("{:>COUNT_CELLS$} ", count(behind)), C::Yellow),
        seg(" ".repeat(SIDE - left), C::Gray),
        seg(CELL.repeat(left), C::Yellow),
        seg(CENTRE, C::DarkGray),
        seg(CELL.repeat(right), C::Green),
        seg(" ".repeat(SIDE - right), C::Gray),
        seg(format!(" {:<COUNT_CELLS$}", count(ahead)), C::Green),
    ]
}

/// Its upstream's `↑2 ↓1`: `=` level with it, `gone` when the remote dropped it, nothing without one.
fn upstream(branch: &Branch) -> Vec<Seg> {
    let blank = |text: &str| vec![seg(pad(text, UPSTREAM_CELLS), C::DarkGray)];
    let Some(upstream) = &branch.upstream else { return blank("") };
    match (upstream.gone, upstream.ahead, upstream.behind) {
        (true, ..) => blank(GONE),
        (false, 0, 0) => blank(LEVEL),
        (false, ahead, behind) => {
            let up = if ahead > 0 { format!(" ↑{ahead}") } else { String::new() };
            let down = if behind > 0 { format!(" ↓{behind}") } else { String::new() };
            let room = UPSTREAM_CELLS.saturating_sub(up.chars().count());
            vec![seg(up, C::Cyan), seg(pad(&down, room), C::Yellow)]
        }
    }
}

/// Its open pull request: `⇅ #123`, `✓` when approved (a draft's dimmed), and its checks' dot.
fn pull(ui: &Ui, controller: &Controller, branch: &Branch) -> Vec<Seg> {
    let Some(pull) = controller.branches.pull(branch) else { return vec![seg(" ".repeat(PULL_CELLS), C::DarkGray)] };
    let (tint, approved) = if pull.draft { (C::DarkGray, C::DarkGray) } else { (C::Cyan, C::Green) };
    let mut segs = vec![seg(format!(" {} #{}", icons::icon(ui.nerd, Icon::PullRequest), pull.number), tint)];
    if pull.approved {
        segs.push(seg(format!(" {APPROVED}"), approved));
    }
    segs.extend([seg(" ", C::Gray), dot(ui, pull)]);
    let room = PULL_CELLS.saturating_sub(seg::width(&segs));
    segs.push(seg(" ".repeat(room), C::Gray));
    segs
}

/// The checks' dot: green passing, red failing, amber pending - pulsing - dim without checks; lit as it settles.
fn dot(ui: &Ui, pull: &Pull) -> Seg {
    let flaring = ui.branches.checks.get(&pull.number).is_some_and(|(_, at)| into(ui, *at, FLARE).is_some());
    if flaring {
        return seg(DOT, C::White);
    }
    let phase = ui.now.saturating_duration_since(ui.started).as_millis() % PULSE.as_millis();
    let color = match pull.checks {
        Checks::Passing => C::Green,
        Checks::Failing => C::Red,
        Checks::Pending if moving(ui) && phase >= PULSE.as_millis() / 2 => C::DarkYellow,
        Checks::Pending => C::Yellow,
        Checks::None => C::DarkGray,
    };
    seg(DOT, color)
}

/// Its last commit's age.
fn age(branch: &Branch) -> Seg {
    let now = instances::now_secs();
    let text =
        branch.committed.map_or_else(String::new, |at| format!(" {}", format_age(now.saturating_sub(at) as f64)));
    seg(pad(&text, AGE_CELLS), C::DarkGray)
}

/// The panel's branch, `text`: lit a moment after a switch made here.
pub fn chip(ui: &Ui, text: String) -> Seg {
    if chip_lit(ui) { on(text, C::Black, C::Magenta) } else { seg(text, C::Magenta) }
}
