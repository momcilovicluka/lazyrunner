//! `C` on `H`'s endpoints (#118): every GET endpoint the apps served in this run, sent again to this worktree's apps and
//! to another's, and the ones that differ, the worst first. The other methods' endpoints are listed under them and
//! only sent one by one, each asked about first; `Enter` compares the picked one in full ([`super::compare`]). It goes
//! on when the view closes, and the log says how it went. Drawn by [`super::compare_all_paint`].

use std::time::{Duration, Instant};

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::compare_all::{CompareAll, Ending, Rank, Row, Side, Snapshot, State as Progress};
use lazyrunner_core::run::controller::compare::{Elsewhere, EveryEndpoint};
use lazyrunner_core::run::requests::Request;

use super::keys::wrapped;
use super::requests::{self, app_name, took};
use super::{Overlay, Ui, copy};

/// Ctrl+d / Ctrl+u move this far.
const PAGE: usize = 10;

/// The endpoints compared last, their view open or not.
#[derive(Default)]
pub struct State {
    pub run: Option<Run>,
}

impl State {
    fn going(&self) -> bool {
        self.run.as_ref().is_some_and(|run| run.now.ending.is_none())
    }
}

pub struct Run {
    pub there: Elsewhere,
    pub every: EveryEndpoint,
    all: CompareAll,
    /// How far it is, as of the last tick.
    pub now: Snapshot,
    /// When each endpoint's answers came.
    pub landed: Vec<Option<Instant>>,
}

pub enum Stage {
    /// Which worktree: the choice of the view's `others`.
    Picking(usize),
    Listed,
}

pub struct View {
    pub others: Vec<Elsewhere>,
    pub stage: Stage,
    /// `v`: those that answer the same too.
    pub all: bool,
    pub picked: Option<Item>,
    /// The first line shown of the list.
    pub top: usize,
    /// The requests it was opened from, shown again when it closes.
    pub back: Box<requests::View>,
}

/// A line of the list: an endpoint compared, one of another method, or one that isn't compared - each by its place in
/// the run, so it stays picked while the others move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Compared(usize),
    Other(usize),
    Skipped(usize),
}

impl Run {
    pub fn row(&self, place: usize) -> &Row {
        &self.now.rows[place]
    }

    pub fn request(&self, item: Item) -> &Request {
        match item {
            Item::Compared(place) => &self.row(place).target.request,
            Item::Other(place) => &self.every.others[place],
            Item::Skipped(place) => &self.every.skipped[place].0,
        }
    }

    pub fn count(&self, rank: Rank) -> usize {
        self.now.rows.iter().filter(|row| row.rank() == Some(rank)).count()
    }

    /// What the list shows, the worst first: the endpoints compared - those that answer the same only when `all` - then
    /// the other methods', and those that aren't compared.
    pub fn items(&self, all: bool) -> Vec<Item> {
        let shown = |place: &usize| self.row(*place).rank().is_some_and(|rank| all || rank != Rank::Same);
        let compared = self.now.ranked().into_iter().filter(shown).map(Item::Compared);
        let others = (0..self.every.others.len()).map(Item::Other);
        compared.chain(others).chain((0..self.every.skipped.len()).map(Item::Skipped)).collect()
    }
}

fn view_mut(ui: &mut Ui) -> Option<&mut View> {
    match &mut ui.overlay {
        Some(Overlay::CompareAll(view)) => Some(view),
        _ => None,
    }
}

/// `C` on the endpoints: the ones compared last, or being compared; without any, compares them.
pub fn open(ui: &mut Ui, controller: &mut Controller) {
    let Some(Overlay::Requests(back)) = ui.overlay.take_if(|overlay| matches!(overlay, Overlay::Requests(_))) else {
        return;
    };
    let view = View { others: Vec::new(), stage: Stage::Listed, all: false, picked: None, top: 0, back };
    ui.overlay = Some(Overlay::CompareAll(Box::new(view)));
    if ui.compare_all.run.is_none() {
        choose(ui, controller);
    }
}

/// Which worktree they're compared with: asked when there's more than one; why none can be goes to the log.
fn choose(ui: &mut Ui, controller: &mut Controller) {
    controller.read_instances(Duration::ZERO);
    let others = match controller.comparable_worktrees() {
        Ok(others) => others,
        Err(why) => {
            controller.add_log(format!("Can't compare: {why}."), Hue::Yellow);
            return leave(ui);
        }
    };
    let last = ui.compared_with.as_ref().and_then(|last| others.iter().position(|other| other.root == *last));
    let only = others.len() == 1;
    let Some(view) = view_mut(ui) else { return };
    (view.others, view.stage) = (others, Stage::Picking(last.unwrap_or(0)));
    if only {
        start(ui, controller, 0);
    }
}

/// Nothing new is compared: back to what was, or to the requests.
fn leave(ui: &mut Ui) {
    if ui.compare_all.run.is_none() {
        return close(ui);
    }
    if let Some(view) = view_mut(ui) {
        view.stage = Stage::Listed;
    }
}

/// Starts comparing with the worktree at `at`.
fn start(ui: &mut Ui, controller: &mut Controller, at: usize) {
    let Some(there) = view_mut(ui).and_then(|view| view.others.get(at).cloned()) else { return };
    match begin(ui, controller, there) {
        Ok(run) => {
            ui.compared_with = Some(run.there.root.clone());
            ui.compare_all.run = Some(run);
            if let Some(view) = view_mut(ui) {
                (view.stage, view.picked, view.top) = (Stage::Listed, None, 0);
            }
        }
        Err(why) => {
            controller.add_log(format!("Can't compare every endpoint: {why}."), Hue::Yellow);
            leave(ui);
        }
    }
}

fn begin(ui: &Ui, controller: &mut Controller, there: Elsewhere) -> Result<Run, String> {
    controller.read_instances(Duration::ZERO);
    let headers =
        |request: &Request| super::spec::last_sent(ui, request).map(|(headers, _)| headers).unwrap_or_default();
    let every = controller.every_endpoint(&there.root, headers);
    if let (true, Some((_, why))) = (every.targets.is_empty(), every.left_out.first()) {
        return Err(why.clone());
    }
    let all = CompareAll::start(every.targets.clone(), controller.project.compare_ignore.clone())?;
    let (now, count) = (all.snapshot(), every.targets.len());
    controller.add_log(format!("Δ Comparing {} with {}…", endpoints(count), there.name), Hue::DarkGray);
    Ok(Run { landed: vec![None; count], there, every, all, now })
}

pub fn endpoints(count: usize) -> String {
    if count == 1 { "1 endpoint".into() } else { format!("{count} endpoints") }
}

/// Each tick: the answers that came, and in the log how it went once it's over.
pub fn poll(ui: &mut Ui, controller: &mut Controller) {
    let Some(run) = ui.compare_all.run.as_mut().filter(|run| run.now.ending.is_none()) else { return };
    run.now = run.all.snapshot();
    for (landed, row) in run.landed.iter_mut().zip(&run.now.rows) {
        if row.rank().is_some() {
            landed.get_or_insert(ui.now);
        }
    }
    let Some(ending) = run.now.ending else { return };
    let (said, hue) = (verdict(run), if differs(run) { Hue::Yellow } else { Hue::Green });
    let stopped = if ending == Ending::Stopped { " - stopped" } else { "" };
    let what = endpoints(run.now.finished());
    controller.add_log(format!("Δ {what} compared with {}: {said}{stopped}", run.there.name), hue);
}

fn differs(run: &Run) -> bool {
    run.now.rows.iter().any(|row| row.rank().is_some_and(|rank| rank != Rank::Same))
}

/// How they compare so far, in words: `3 differ · 1 didn't answer · 20 the same`.
pub fn verdict(run: &Run) -> String {
    let counted = [
        (run.count(Rank::Status) + run.count(Rank::Differs), "differ"),
        (run.count(Rank::Failed), "didn't answer"),
        (run.count(Rank::Slower), "slower here"),
        (run.count(Rank::Faster), "faster here"),
        (run.count(Rank::Unsure), "too long to compare whole"),
        (run.count(Rank::Refused), "refused who's asking"),
        (run.count(Rank::Same), "the same"),
    ];
    let said: Vec<String> =
        counted.into_iter().filter(|(count, _)| *count > 0).map(|(count, what)| format!("{count} {what}")).collect();
    if said.is_empty() { "none compared yet".into() } else { said.join(" · ") }
}

/// How many times as long as the `fast` one the `slow` one took (ms): under a ms is as good as one.
pub fn ratio(slow: f64, fast: f64) -> f64 {
    slow / fast.max(1.0)
}

/// What a row says of its endpoint: how the two answers compare.
pub fn said(row: &Row, there: &str) -> String {
    let answers = match &row.state {
        Progress::Waiting | Progress::Asking => return String::new(),
        Progress::Failed(failure) => {
            let whose = if failure.here.is_some() { there } else { "this worktree" };
            return format!("no answer from {whose}: {}", failure.why);
        }
        Progress::Done(answers) => answers,
    };
    let times = |slow: f64, fast: f64| format!("{:.1}×", ratio(slow, fast));
    let (here, other) = answers.ms;
    let differences = match (answers.counted, &answers.first) {
        (1, Some(first)) => format!("1 difference: {first}"),
        (count, Some(first)) => format!("{count} differences, {first} first"),
        (count, None) => format!("{count} differences"),
    };
    let said = match row.rank() {
        Some(Rank::Status) => "another status".into(),
        Some(Rank::Differs) => differences,
        Some(Rank::Slower) => format!("the same, {} slower here", times(here, other)),
        Some(Rank::Faster) => format!("the same, {} slower in {there}", times(other, here)),
        Some(Rank::Unsure) => "the same as far as compared: it's too long".into(),
        Some(Rank::Refused) => "both refused who's asking".into(),
        _ => "the same".into(),
    };
    if answers.ignored > 0 { format!("{said} · {} ignored", answers.ignored) } else { said }
}

/// Closes it, back to the requests; what's being compared goes on.
fn close(ui: &mut Ui) {
    if let Some(Overlay::CompareAll(view)) = ui.overlay.take() {
        ui.overlay = Some(Overlay::Requests(view.back));
    }
}

/// A key on it; false for one it doesn't use.
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    let Some(view) = view_mut(ui) else { return false };
    let count = view.others.len();
    let Stage::Picking(at) = &mut view.stage else { return list_key(ui, controller, name) };
    match name {
        "j" | "DownArrow" => *at = wrapped(*at, 1, count),
        "k" | "UpArrow" => *at = wrapped(*at, -1, count),
        "Enter" | "Space" => {
            let at = *at;
            start(ui, controller, at);
        }
        "Escape" | "q" | "n" => leave(ui),
        digit => {
            if let Some(at) = digit.parse::<usize>().ok().filter(|at| (1..=count).contains(at)) {
                start(ui, controller, at - 1);
            }
        }
    }
    true
}

fn list_key(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    let going = ui.compare_all.going();
    match name {
        "Escape" if going => {
            if let Some(run) = &ui.compare_all.run {
                run.all.stop();
            }
            poll(ui, controller);
        }
        "Escape" | "q" | "h" | "LeftArrow" => close(ui),
        "H" => ui.overlay = None,
        "y" => copy_list(ui, controller),
        "." | "C" if going => {}
        "." => again(ui, controller),
        "C" => choose(ui, controller),
        "Enter" | "Space" | "l" | "RightArrow" => in_full(ui, controller),
        "v" => {
            if let Some(view) = view_mut(ui) {
                view.all = !view.all;
            }
        }
        _ => return step(ui, name),
    }
    true
}

/// `.`: every endpoint again, with the same worktree.
fn again(ui: &mut Ui, controller: &mut Controller) {
    let Some(before) = ui.compare_all.run.as_ref().map(|run| run.there.clone()) else { return };
    controller.read_instances(Duration::ZERO);
    // It may use another database by now.
    let now = controller.comparable_worktrees().unwrap_or_default().into_iter().find(|now| now.root == before.root);
    match begin(ui, controller, now.unwrap_or(before)) {
        Ok(run) => {
            ui.compare_all.run = Some(run);
            if let Some(view) = view_mut(ui) {
                (view.picked, view.top) = (None, 0);
            }
        }
        Err(why) => controller.add_log(format!("Can't compare every endpoint: {why}."), Hue::Yellow),
    }
}

/// `Enter`: the picked endpoint compared in full - asked about first when it changes data.
fn in_full(ui: &mut Ui, controller: &mut Controller) {
    let (Some(run), Some(Overlay::CompareAll(view))) = (&ui.compare_all.run, &ui.overlay) else { return };
    let Some(at) = place(run, view) else { return };
    let item = run.items(view.all)[at];
    let request = run.request(item).clone();
    if let Item::Skipped(place) = item {
        let why = run.every.skipped[place].1.said();
        return controller.add_log(format!("{} isn't compared: it's {why}.", request.path), Hue::Yellow);
    }
    let root = run.there.root.clone();
    super::compare::start(ui, controller, &request, Some(&root));
}

/// Where the picked line is in the list: the first one until one is picked, or when it's no longer shown.
pub fn place(run: &Run, view: &View) -> Option<usize> {
    let items = run.items(view.all);
    let at = view.picked.and_then(|picked| items.iter().position(|item| *item == picked));
    at.or((!items.is_empty()).then_some(0))
}

fn step(ui: &mut Ui, name: &str) -> bool {
    let (Some(run), Some(Overlay::CompareAll(view))) = (&ui.compare_all.run, &mut ui.overlay) else { return false };
    let items = run.items(view.all);
    let (at, last) = (place(run, view).unwrap_or(0), items.len().saturating_sub(1));
    let to = match name {
        "j" | "DownArrow" => at + 1,
        "k" | "UpArrow" => at.saturating_sub(1),
        "Ctrl+D" | "PageDown" => at + PAGE,
        "Ctrl+U" | "PageUp" => at.saturating_sub(PAGE),
        "g" | "Home" => 0,
        "G" | "End" => last,
        _ => return false,
    };
    view.picked = items.get(to.min(last)).copied();
    true
}

/// A click on an endpoint picks it, a second one compares it in full; on a worktree, compares with it.
pub fn click(ui: &mut Ui, controller: &mut Controller, target: Option<super::mouse::Target>, double: bool) -> bool {
    let run = ui.compare_all.run.as_ref();
    let Some(Overlay::CompareAll(view)) = &mut ui.overlay else { return false };
    let Some(super::mouse::Target::Item(at)) = target else { return false };
    if matches!(view.stage, Stage::Picking(_)) {
        start(ui, controller, at);
        return true;
    }
    let Some(item) = run.and_then(|run| run.items(view.all).get(at).copied()) else { return true };
    view.picked = Some(item);
    if double {
        in_full(ui, controller);
    }
    true
}

/// The app of the picked endpoint.
pub fn picked_app(ui: &Ui) -> Option<String> {
    let (Some(run), Some(Overlay::CompareAll(view))) = (&ui.compare_all.run, &ui.overlay) else { return None };
    let at = place(run, view)?;
    Some(run.request(*run.items(view.all).get(at)?).app.clone())
}

fn copy_list(ui: &Ui, controller: &mut Controller) {
    let (Some(run), Some(Overlay::CompareAll(view))) = (&ui.compare_all.run, &ui.overlay) else { return };
    let here = controller.worktree_name(&controller.root);
    let text = as_text(run, view.all, &here, |app| app_name(controller, app));
    copy::put(ui.clipboard, controller, &text, "the comparison");
}

/// The list as text: a line on how they compare, then one for each endpoint listed.
fn as_text(run: &Run, all: bool, here: &str, name: impl Fn(&str) -> String) -> String {
    let there = &run.there.name;
    let compared = endpoints(run.now.finished());
    let mut lines = vec![format!("{compared}: {here} against {there} - {}", verdict(run))];
    for item in run.items(all) {
        let Item::Compared(place) = item else { continue };
        let (row, request) = (run.row(place), run.request(item));
        let answered = match &row.state {
            Progress::Done(answers) => {
                let side = |status: u16, ms: f64| format!("{status} in {}", took(ms));
                let (mine, theirs) = (side(answers.statuses.0, answers.ms.0), side(answers.statuses.1, answers.ms.1));
                format!(" - {mine} | {theirs}")
            }
            _ => String::new(),
        };
        let what = said(row, there);
        lines.push(format!("{} {} ({}){answered}: {what}", request.method, request.path, name(&request.app)));
    }
    lines.join("\n")
}

/// Which side an endpoint that's slower on one is slower on.
pub fn slower(row: &Row) -> Option<Side> {
    match &row.state {
        Progress::Done(answers) => answers.slower(),
        _ => None,
    }
}
