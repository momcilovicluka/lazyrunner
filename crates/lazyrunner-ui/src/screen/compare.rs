//! `C` on a request in `H` (#118): the same request sent to this worktree's app and to the same app in another
//! worktree's lazyrunner, and where the two answers differ. With more than one open it asks which - the one picked
//! last first - and a request that isn't a GET, HEAD or OPTIONS is asked about before it's sent. The app's log keeps
//! no headers and no body: those of a request sent from the spec tab are known, and what's missing is said. Drawn by
//! [`super::compare_paint`].

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::compare::{self, Asked, Change, Comparison, Failure};
use lazyrunner_core::run::controller::compare::There;
use lazyrunner_core::run::requests::{REPLAYABLE, Request};
use lazyrunner_core::run::secrets::secret_header;

use super::keys::wrapped;
use super::requests::{app_name, ms};
use super::{Overlay, Ui, copy};

/// Ctrl+d / Ctrl+u move this far.
const PAGE: usize = 10;

pub enum Stage {
    /// Which worktree: the choice of `others`.
    Picking(usize),
    /// Whether to send a request that changes data.
    Asking,
    /// The [`Sent`] with this id.
    Sending(u64),
    /// The answers, and when they came.
    Done(Box<Answers>, Instant),
    Failed(String),
}

/// A comparison on its way. It's kept apart from the view, so one that was closed meanwhile still says in the log how
/// it went.
pub struct Sent {
    id: u64,
    what: String,
    here: String,
    /// It changes data: an app that didn't answer may have done it.
    writes: bool,
    answer: Receiver<Result<Answers, Failure>>,
}

/// Both answers compared, and their bodies laid out in lines once: they can be megabytes.
pub struct Answers {
    pub comparison: Comparison,
    pub bodies: [Vec<String>; 2],
}

impl Answers {
    pub fn of(comparison: Comparison) -> Self {
        let bodies = [&comparison.here, &comparison.there].map(super::compare_paint::body_of);
        Self { comparison, bodies }
    }
}

pub struct View {
    pub request: Request,
    /// Its app's name.
    pub app: String,
    /// The worktrees it can be compared with, and which it is.
    pub others: Vec<There>,
    pub there: usize,
    pub asked: Asked,
    pub stage: Stage,
    /// `Tab`: the two bodies as they came.
    pub raw: bool,
    pub index: usize,
    /// The first line shown of the two bodies.
    pub top: usize,
    /// What it was opened from - the requests, or every endpoint - shown again when it closes.
    pub back: Option<Box<Overlay>>,
}

impl View {
    pub fn other(&self) -> &There {
        &self.others[self.there]
    }
}

/// The question open before a request that changes data, if one is.
pub fn asking(ui: &Ui) -> Option<String> {
    let Some(Overlay::Compare(view)) = &ui.overlay else { return None };
    let request = &view.request;
    matches!(view.stage, Stage::Asking).then(|| format!("send {} {} in both worktrees?", request.method, request.path))
}

/// `request` as it's sent again: with the headers and body it was last sent with from the spec tab, if it was.
pub fn asked(ui: &Ui, request: &Request) -> Asked {
    let (headers, body) = super::spec::last_sent(ui, request).unwrap_or_default();
    Asked { method: request.method.clone(), headers, body }
}

/// What the app's log said a request had that isn't sent, since the log doesn't keep it.
pub fn missing(request: &Request, asked: &Asked) -> Option<String> {
    let bytes = request.sent_length.parse::<u64>().ok().filter(|bytes| *bytes > 0)?;
    asked.body.is_none().then(|| format!("its {bytes}-byte body isn't in the log, so it's sent without one"))
}

/// What goes with it, by name: what the spec tab remembers, not what the app's log saw.
pub fn remembered(asked: &Asked) -> Option<String> {
    let mut with: Vec<String> = asked.headers.iter().map(|(name, _)| name.clone()).collect();
    with.extend(asked.body.as_ref().map(|body| format!("a {}-byte body", body.len())));
    (!with.is_empty()).then(|| format!("with {}, as last sent from the spec tab", with.join(", ")))
}

/// Whether a header that says who's asking goes with it.
pub fn signed(asked: &Asked) -> bool {
    signed_headers(&asked.headers)
}

pub fn signed_headers(headers: &[(String, String)]) -> bool {
    headers.iter().any(|(name, _)| secret_header(name))
}

fn view_mut(ui: &mut Ui) -> Option<&mut View> {
    match &mut ui.overlay {
        Some(Overlay::Compare(view)) => Some(view),
        _ => None,
    }
}

/// `C`: compares `request` with another worktree - the one in `with` when it's known; why it can't goes to the log.
pub fn start(ui: &mut Ui, controller: &mut Controller, request: &Request, with: Option<&Path>) {
    controller.read_instances(std::time::Duration::ZERO);
    let others = match controller.comparable(&request.app) {
        Ok(others) => others,
        Err(why) => return controller.add_log(format!("Can't compare: {why}."), Hue::Yellow),
    };
    let place = |root: &Path| others.iter().position(|other| other.root == root);
    let known = with.and_then(place);
    if with.is_some() && known.is_none() {
        let (name, there) = (app_name(controller, &request.app), with.map(|root| controller.worktree_name(root)));
        let there = there.unwrap_or_default();
        return controller.add_log(format!("Can't compare: {name} doesn't run in {there}."), Hue::Yellow);
    }
    let there = known.or_else(|| ui.compared_with.as_deref().and_then(place)).unwrap_or(0);
    if let Err(why) = controller.compare_urls(request, &others[there]) {
        return controller.add_log(format!("Can't compare: {why}."), Hue::Yellow);
    }
    let from = |overlay: &mut Overlay| matches!(overlay, Overlay::Requests(_) | Overlay::CompareAll(_));
    let Some(back) = ui.overlay.take_if(from) else { return };
    let view = View {
        app: app_name(controller, &request.app),
        asked: asked(ui, request),
        request: request.clone(),
        stage: Stage::Picking(there),
        raw: false,
        index: 0,
        top: 0,
        there,
        others,
        back: Some(Box::new(back)),
    };
    let only = known.is_some() || view.others.len() == 1;
    ui.overlay = Some(Overlay::Compare(Box::new(view)));
    if only {
        picked(ui, controller, there);
    }
}

/// The worktree is known: sent at once, or asked about first when it changes data.
fn picked(ui: &mut Ui, controller: &mut Controller, there: usize) {
    let Some(view) = view_mut(ui) else { return };
    view.there = there;
    let root: PathBuf = view.other().root.clone();
    let writes = !REPLAYABLE.contains(&view.asked.method.as_str());
    if writes {
        view.stage = Stage::Asking;
    }
    ui.compared_with = Some(root);
    if !writes {
        send(ui, controller);
    }
}

fn send(ui: &mut Ui, controller: &mut Controller) {
    controller.read_instances(std::time::Duration::ZERO);
    let id = ui.comparing.last().map_or(0, |sent| sent.id + 1);
    let Some(view) = view_mut(ui) else { return };
    let urls = match controller.compare_urls(&view.request, view.other()) {
        Ok(urls) => urls,
        Err(why) => {
            view.stage = Stage::Failed(why);
            return;
        }
    };
    let (asked, ignore) = (view.asked.clone(), controller.project.compare_ignore.clone());
    let (sender, answer) = channel();
    std::thread::spawn(move || {
        let _ = sender.send(compare::compare(&asked, (&urls.0, &urls.1), &ignore).map(Answers::of));
    });
    (view.stage, view.index, view.top) = (Stage::Sending(id), 0, 0);
    let what = format!("{} {} with {}", view.request.method, view.request.path, view.other().name);
    let writes = !REPLAYABLE.contains(&view.asked.method.as_str());
    controller.add_log(format!("Δ Comparing {what}…"), Hue::DarkGray);
    ui.comparing.push(Sent { id, what, here: controller.worktree_name(&controller.root), writes, answer });
}

/// Each tick: the answers that came, in the log and in the view they were sent from while it's open.
pub fn poll(ui: &mut Ui, controller: &mut Controller) {
    let mut came = Vec::new();
    ui.comparing.retain(|sent| {
        let answer = match sent.answer.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return true,
            Err(TryRecvError::Disconnected) => Err(Failure { here: None, why: "sending it stopped".into() }),
        };
        came.push((sent.id, sent.what.clone(), sent.here.clone(), sent.writes, answer));
        false
    });
    for (id, what, here, writes, answer) in came {
        let stage = match answer {
            Ok(answers) => {
                let hue = if answers.comparison.same() { Hue::Green } else { Hue::Yellow };
                controller.add_log(format!("Δ {what}: {}", verdict(&answers.comparison)), hue);
                Stage::Done(Box::new(answers), ui.now)
            }
            Err(failure) => {
                let why = failed(&failure, &here, writes);
                controller.add_log(format!("✗ {what} couldn't be compared: {why}"), Hue::Red);
                Stage::Failed(why)
            }
        };
        // Another box may be open over it.
        let open = [ui.overlay.as_mut(), ui.behind.as_mut()].into_iter().flatten().find_map(|open| match open {
            Overlay::Compare(view) => Some(view),
            _ => None,
        });
        let Some(view) = open.filter(|view| matches!(view.stage, Stage::Sending(waiting) if waiting == id)) else {
            continue;
        };
        if let Stage::Done(answers, _) = &stage {
            view.index = targets(&answers.comparison).first().copied().unwrap_or(0);
        }
        view.stage = stage;
    }
}

/// Why it couldn't be compared; when only the second app didn't answer, that the first one did what was asked.
fn failed(failure: &Failure, here: &str, writes: bool) -> String {
    let said = match failure.here {
        Some(status) => format!("{here} answered {status}, then {}", failure.why),
        None => failure.why.clone(),
    };
    if writes { format!("{said} - it may have changed data all the same") } else { said }
}

/// How they compare, in words: `3 differences · 2 ignored`.
pub fn verdict(comparison: &Comparison) -> String {
    let mut said = match comparison.counted {
        0 if comparison.cut() => "the same as far as compared".to_string(),
        0 => "the same".to_string(),
        1 => "1 difference".to_string(),
        count => format!("{count} differences"),
    };
    if comparison.ignored > 0 {
        said.push_str(&format!(" · {} ignored", comparison.ignored));
    }
    said
}

/// The rows `n` and `N` step through: the differences that count.
fn targets(comparison: &Comparison) -> Vec<usize> {
    comparison.differences.iter().enumerate().filter(|(_, each)| !each.ignored).map(|(at, _)| at).collect()
}

/// Closes it, back to what it was opened from.
fn close(ui: &mut Ui) {
    if let Some(Overlay::Compare(view)) = ui.overlay.take() {
        ui.overlay = view.back.map(|back| *back);
    }
}

/// A key on it; false for one it doesn't use.
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    let Some(view) = view_mut(ui) else { return false };
    let count = view.others.len();
    match &mut view.stage {
        Stage::Picking(at) => {
            match name {
                "j" | "DownArrow" => *at = wrapped(*at, 1, count),
                "k" | "UpArrow" => *at = wrapped(*at, -1, count),
                "Enter" | "Space" => {
                    let at = *at;
                    picked(ui, controller, at);
                }
                "Escape" | "q" | "n" => close(ui),
                digit => {
                    if let Some(at) = digit.parse::<usize>().ok().filter(|at| (1..=count).contains(at)) {
                        picked(ui, controller, at - 1);
                    }
                }
            }
            true
        }
        Stage::Asking => {
            match name {
                "y" => send(ui, controller),
                "n" | "Escape" | "Enter" | "q" => close(ui),
                _ => {}
            }
            true
        }
        Stage::Sending(_) | Stage::Failed(_) | Stage::Done(..) => answer_key(ui, controller, name),
    }
}

fn answer_key(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    match name {
        "Escape" | "q" | "h" | "LeftArrow" => {
            close(ui);
            return true;
        }
        "H" => {
            ui.overlay = None;
            return true;
        }
        "y" => {
            copy_diff(ui, controller);
            return true;
        }
        _ => {}
    }
    let Some(view) = view_mut(ui) else { return false };
    let waiting = matches!(view.stage, Stage::Sending(_));
    match name {
        "." if !waiting => {
            let there = view.there;
            picked(ui, controller, there);
        }
        "C" if !waiting => {
            if view.others.len() > 1 {
                view.stage = Stage::Picking(view.there);
            } else {
                picked(ui, controller, 0);
            }
        }
        "." | "C" => {}
        "Tab" => view.raw = !view.raw,
        _ => return step(view, name),
    }
    true
}

/// The keys that move: over the differences, or down the two bodies.
fn step(view: &mut View, name: &str) -> bool {
    let Stage::Done(answers, _) = &view.stage else { return false };
    let comparison = &answers.comparison;
    let (at, last) = if view.raw {
        (view.top, answers.bodies.iter().map(Vec::len).max().unwrap_or(0).saturating_sub(1))
    } else {
        (view.index, comparison.differences.len().saturating_sub(1))
    };
    let targets = if view.raw { Vec::new() } else { targets(comparison) };
    let to = match name {
        "j" | "DownArrow" => at + 1,
        "k" | "UpArrow" => at.saturating_sub(1),
        "Ctrl+D" | "PageDown" => at + PAGE,
        "Ctrl+U" | "PageUp" => at.saturating_sub(PAGE),
        "g" | "Home" => 0,
        "G" | "End" => last,
        "n" => targets.iter().find(|target| **target > at).or(targets.first()).copied().unwrap_or(at),
        "N" => targets.iter().rev().find(|target| **target < at).or(targets.last()).copied().unwrap_or(at),
        _ => return false,
    };
    *(if view.raw { &mut view.top } else { &mut view.index }) = to.min(last);
    true
}

/// A click on a difference picks it; on a worktree, compares with it.
pub fn click(ui: &mut Ui, controller: &mut Controller, target: Option<super::mouse::Target>) -> bool {
    let Some(view) = view_mut(ui) else { return false };
    let Some(super::mouse::Target::Item(at)) = target else { return false };
    match &view.stage {
        Stage::Picking(_) if at < view.others.len() => picked(ui, controller, at),
        Stage::Done(answers, _) if !view.raw && at < answers.comparison.differences.len() => view.index = at,
        _ => {}
    }
    true
}

fn copy_diff(ui: &Ui, controller: &mut Controller) {
    let Some(Overlay::Compare(view)) = &ui.overlay else { return };
    let Stage::Done(answers, _) = &view.stage else { return };
    let here = controller.worktree_name(&controller.root);
    let text = diff_text(view, &answers.comparison, &here);
    copy::put(ui.clipboard, controller, &text, "the comparison");
}

/// The comparison as text: what was asked, each answer's status and time, then a line for each difference.
fn diff_text(view: &View, comparison: &Comparison, here: &str) -> String {
    let there = &view.other().name;
    let mut lines = vec![
        format!(
            "{} {} ({}): {here} against {there} - {}",
            view.request.method,
            view.request.path,
            view.app,
            verdict(comparison)
        ),
        format!("{here}: {} in {} ms", comparison.here.status, ms(comparison.here.ms)),
        format!("{there}: {} in {} ms", comparison.there.status, ms(comparison.there.ms)),
    ];
    let value = |value: &Option<String>| value.clone().unwrap_or_else(|| "(none)".into());
    lines.extend(comparison.differences.iter().map(|difference| {
        let ignored = if difference.ignored { "  (ignored)" } else { "" };
        let (mine, theirs) = (value(&difference.here), value(&difference.there));
        format!("{} {}: {mine} | {theirs}{ignored}", mark(difference.change), difference.at)
    }));
    lines.join("\n")
}

pub fn mark(change: Change) -> &'static str {
    match change {
        Change::Added => "+",
        Change::Removed => "−",
        Change::Changed => "~",
    }
}

/// `text`'s last `cells` cells, after an `…` when it's longer: a path's end says most.
pub fn ending(text: &str, cells: usize) -> String {
    if unicode_width::UnicodeWidthStr::width(text) <= cells {
        return text.to_string();
    }
    let over = unicode_width::UnicodeWidthStr::width(text) + 1 - cells.max(1);
    let skipped = super::seg::take_cells(text, over);
    format!("…{}", &text[skipped.len()..])
}
