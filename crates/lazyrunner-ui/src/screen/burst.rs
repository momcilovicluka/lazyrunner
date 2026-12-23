//! `b` on a request in `H` (#121): the same request sent many times over to its app, several at once, and how it held
//! up - a small form first, then its figures live, then how it did against the endpoint's last burst and its baseline
//! (`m`), or against another worktree's app (`C`). One burst at a time: two would slow each other down. It goes on when
//! its view closes, and says in the log how it went; `Esc` stops it. Drawn by [`super::burst_paint`].

use std::time::{Duration, Instant};

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::burst::{Burst, Length, Settings, Target, starts_at_once};
use lazyrunner_core::run::burst_figures::Figures;
use lazyrunner_core::run::burst_store::worth_keeping;
use lazyrunner_core::run::burst_summary::{Comparison, Summary, Verdict, compare};
use lazyrunner_core::run::compare::Asked;
use lazyrunner_core::run::controller::compare::There;
use lazyrunner_core::run::requests::Request;

use super::burst_motion::Motion;
use super::keys::wrapped;
use super::requests::{self, app_name};
use super::{Overlay, Ui, copy};

/// The app's CPU and memory are measured this often: a sample more often would be the last one again.
const SAMPLE_EVERY: Duration = Duration::from_secs(2);
/// The characters a field takes.
const FIELD_CHARS: usize = 6;
pub const LAST: &str = "the last burst";
pub const BASELINE: &str = "the baseline";

/// The form's fields, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Length,
    AtOnce,
    RampUp,
}

pub const FIELDS: [Field; 3] = [Field::Length, Field::AtOnce, Field::RampUp];

/// What's typed: a number of requests or, after `Space`, of seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub at: usize,
    pub by_time: bool,
    pub length: String,
    pub at_once: String,
    pub ramp_up: String,
    pub error: Option<String>,
}

impl Form {
    pub fn of(settings: &Settings) -> Self {
        let (by_time, length) = match settings.length {
            Length::Requests(count) => (false, count.to_string()),
            Length::Seconds(time) => (true, time.as_secs_f64().to_string()),
        };
        Self {
            at: 0,
            by_time,
            length,
            at_once: settings.concurrency.to_string(),
            ramp_up: settings.ramp_up.as_secs_f64().to_string(),
            error: None,
        }
    }

    pub fn field(&self, field: Field) -> &str {
        match field {
            Field::Length => &self.length,
            Field::AtOnce => &self.at_once,
            Field::RampUp => &self.ramp_up,
        }
    }

    fn picked(&mut self) -> &mut String {
        match FIELDS[self.at] {
            Field::Length => &mut self.length,
            Field::AtOnce => &mut self.at_once,
            Field::RampUp => &mut self.ramp_up,
        }
    }

    /// What it asks for, or what's wrong with it.
    pub fn settings(&self) -> Result<Settings, String> {
        let whole = |text: &str, what: &str| text.parse::<usize>().map_err(|_| format!("{what} is a whole number"));
        let seconds = |text: &str, what: &str| {
            let read = text.parse::<f64>().ok().and_then(|seconds| Duration::try_from_secs_f64(seconds).ok());
            read.ok_or_else(|| format!("{what} is a number of seconds"))
        };
        let length = if self.by_time {
            Length::Seconds(seconds(&self.length, "how long")?)
        } else {
            Length::Requests(whole(&self.length, "how many")?)
        };
        let ramp_up = if self.ramp_up.is_empty() { Duration::ZERO } else { seconds(&self.ramp_up, "the ramp-up")? };
        let settings = Settings { length, concurrency: whole(&self.at_once, "how many at once")?, ramp_up };
        settings.check().map(|()| settings)
    }
}

pub enum Stage {
    Form(Form),
    /// Which other worktree gets the same burst.
    Picking(Vec<There>, usize),
    /// Whether to send what changes data that often.
    Asking(Settings, Option<There>),
    /// The burst under way, or the one that's over.
    Watching,
}

pub struct View {
    pub request: Request,
    /// Its app's name.
    pub app: String,
    pub asked: Asked,
    pub stage: Stage,
    /// The requests it was opened from, shown again when it closes.
    pub back: Box<requests::View>,
}

/// A burst that's over: what came of it, and how it did against others - the first of them is the verdict.
pub struct Over {
    pub summary: Summary,
    /// What it's compared with, and how it did.
    pub against: Vec<(String, Comparison)>,
    pub at: Instant,
    pub marked: bool,
}

/// The burst under way or, until the next one, the last one of this run.
pub struct Run {
    pub request: Request,
    pub app: String,
    pub asked: Asked,
    pub settings: Settings,
    /// The worktree whose app it's sent to when that isn't this one, and this one's burst it's compared with.
    pub there: Option<(There, Option<Summary>)>,
    burst: Burst,
    pub figures: Figures,
    sampled: Instant,
    pub over: Option<Over>,
    pub motion: Motion,
}

impl Run {
    pub fn what(&self) -> String {
        format!("{} {}", self.request.method, self.request.path)
    }

    /// This worktree's burst: itself, or the one it's compared with when another worktree's app got it.
    fn ours(&self) -> Option<&Summary> {
        match &self.there {
            Some((_, ours)) => ours.as_ref(),
            None => self.over.as_ref().map(|over| &over.summary),
        }
    }
}

/// How the last form was filled in, and the burst.
#[derive(Default)]
pub struct State {
    settings: Option<Settings>,
    pub run: Option<Run>,
    /// The agent whose burst is under way, and until when unless it's heard from again.
    agents: Option<(String, Instant)>,
}

/// An agent's burst is over when nothing was heard of it for this long: it asks for the app's load every 2 s.
const AGENT_QUIET: Duration = Duration::from_secs(15);

impl State {
    /// Whether one is under way.
    pub fn running(&self) -> bool {
        self.run.as_ref().is_some_and(|run| run.over.is_none())
    }

    /// Whose burst is under way, when one is: another would slow both down.
    pub fn busy(&self, now: Instant) -> Option<String> {
        if self.running() {
            return Some("the user's own burst".into());
        }
        self.agents.as_ref().filter(|(_, until)| now < *until).map(|(client, _)| format!("{client}'s burst"))
    }

    pub fn agent_starts(&mut self, client: &str, now: Instant) {
        self.agents = Some((client.to_string(), now + AGENT_QUIET));
    }

    pub fn agent_goes_on(&mut self, now: Instant) {
        self.agents = self.agents.take().map(|(client, _)| (client, now + AGENT_QUIET));
    }

    pub fn agent_done(&mut self) {
        self.agents = None;
    }
}

/// The question open before a burst that changes data, if one is.
pub fn asking(ui: &Ui) -> Option<String> {
    let Some(Overlay::Burst(view)) = &ui.overlay else { return None };
    let Stage::Asking(settings, _) = &view.stage else { return None };
    Some(format!("a burst of {} {} - {}?", view.request.method, view.request.path, asked_for(settings)))
}

fn view_mut(ui: &mut Ui) -> Option<&mut View> {
    match &mut ui.overlay {
        Some(Overlay::Burst(view)) => Some(view),
        _ => None,
    }
}

/// `b`: the form for a burst of `request`; the burst under way when there's one.
pub fn open(ui: &mut Ui, controller: &mut Controller, request: &Request) {
    let running = ui.burst.run.as_ref().filter(|run| run.over.is_none());
    let (request, stage) = match running {
        Some(run) => (run.request.clone(), Stage::Watching),
        None => {
            if let Err(why) = controller.burst_url(request) {
                return controller.add_log(format!("No burst: {why}."), Hue::Yellow);
            }
            (request.clone(), Stage::Form(Form::of(&ui.burst.settings.unwrap_or_default())))
        }
    };
    let Some(Overlay::Requests(back)) = ui.overlay.take_if(|overlay| matches!(overlay, Overlay::Requests(_))) else {
        return;
    };
    let asked = super::compare::asked(ui, &request);
    let app = app_name(controller, &request.app);
    ui.overlay = Some(Overlay::Burst(Box::new(View { request, app, asked, stage, back })));
}

/// Starts it, or asks first when it changes data.
fn ready(ui: &mut Ui, controller: &mut Controller, settings: Settings, there: Option<There>) {
    let Some(view) = view_mut(ui) else { return };
    if starts_at_once(&view.asked.method) {
        start(ui, controller, settings, there);
    } else {
        view.stage = Stage::Asking(settings, there);
    }
}

fn start(ui: &mut Ui, controller: &mut Controller, settings: Settings, there: Option<There>) {
    let now = ui.now;
    controller.read_instances(Duration::ZERO);
    let ours = ui.burst.run.as_ref().and_then(Run::ours).cloned();
    let busy = ui.burst.busy(now);
    let Some(view) = view_mut(ui) else { return };
    let url = match &there {
        None => controller.burst_url(&view.request),
        Some(there) => controller.compare_urls(&view.request, there).map(|(_, there)| there),
    };
    let target = url.map(|url| Target {
        method: view.asked.method.clone(),
        url,
        headers: view.asked.headers.clone(),
        body: view.asked.body.clone(),
    });
    let free = busy.map_or(Ok(()), |whose| Err(format!("{whose} is under way: try again once it's over")));
    let burst = match free.and(target).and_then(|target| Burst::start(target, settings)) {
        Ok(burst) => burst,
        Err(why) if there.is_some() => {
            view.stage = Stage::Watching;
            return controller.add_log(format!("Can't compare: {why}."), Hue::Yellow);
        }
        Err(why) => {
            view.stage = Stage::Form(Form { error: Some(why), ..Form::of(&settings) });
            return;
        }
    };
    let to = there.as_ref().map_or(String::new(), |there| format!(" to {}", there.name));
    let said = format!("⚒ {} {}: {}{to}…", view.request.method, view.request.path, asked_for(&settings));
    let run = Run {
        request: view.request.clone(),
        app: view.app.clone(),
        asked: view.asked.clone(),
        settings,
        there: there.map(|there| (there, ours)),
        figures: burst.figures(),
        burst,
        sampled: now,
        over: None,
        motion: Motion::new(now),
    };
    view.stage = Stage::Watching;
    controller.add_log(said, Hue::DarkGray);
    (ui.burst.settings, ui.burst.run) = (Some(settings), Some(run));
}

/// What a burst was asked for: `200 requests, 10 at once`.
pub fn asked_for(settings: &Settings) -> String {
    let length = match settings.length {
        Length::Requests(1) => "1 request".to_string(),
        Length::Requests(count) => format!("{count} requests"),
        Length::Seconds(time) => format!("{} s", time.as_secs_f64()),
    };
    let ramp_up = match settings.ramp_up {
        Duration::ZERO => String::new(),
        time => format!(", ramped up over {} s", time.as_secs_f64()),
    };
    format!("{length}, {} at once{ramp_up}", settings.concurrency)
}

/// Each tick: the app's CPU and memory for the burst under way; once it's over, how it did, in the log too.
pub fn poll(ui: &mut Ui, controller: &mut Controller) {
    let now = ui.now;
    let Some(run) = ui.burst.run.as_mut().filter(|run| run.over.is_none()) else { return };
    if run.there.is_none() && now.saturating_duration_since(run.sampled) >= SAMPLE_EVERY {
        run.sampled = now;
        if let Some((cpu, memory)) = controller.load_of(&run.request.app) {
            run.burst.sample(cpu, memory);
        }
    }
    let Some(summary) = run.burst.summary() else { return };
    run.figures = run.burst.figures();
    let over = finished(controller, run, summary, now);
    let to = run.there.as_ref().map(|(there, _)| there.name.as_str());
    let (said, hue) = said(&over.summary, &over.against, to);
    controller.add_log(format!("⚒ {}: {said}", run.what()), hue);
    run.over = Some(over);
}

/// What a finished burst is compared with: this worktree's burst when it was another's app that got it, else the
/// endpoint's baseline and its last one, from before this one took its place.
fn finished(controller: &mut Controller, run: &Run, summary: Summary, at: Instant) -> Over {
    let against = match &run.there {
        Some((there, ours)) => {
            let ours = ours.iter().filter(|ours| worth_keeping(ours) && worth_keeping(&summary));
            ours.map(|ours| (there.name.clone(), compare(&summary, ours))).collect()
        }
        None => {
            let kept = controller.keep_burst(&run.request.app, &summary);
            compared(&summary, kept.baseline.as_ref(), kept.last.as_ref())
        }
    };
    Over { summary, against, at, marked: false }
}

/// A burst against the endpoint's baseline, then its last one; one that was stopped says nothing about either.
pub fn compared(summary: &Summary, baseline: Option<&Summary>, last: Option<&Summary>) -> Vec<(String, Comparison)> {
    if !worth_keeping(summary) {
        return Vec::new();
    }
    let last = last.filter(|last| baseline.is_none_or(|baseline| baseline.at != last.at));
    [(BASELINE, baseline), (LAST, last)]
        .into_iter()
        .filter_map(|(name, before)| Some((name.to_string(), compare(before?, summary))))
        .collect()
}

/// How it went in one line, and its colour: the verdict, else its own figures.
pub fn said(summary: &Summary, against: &[(String, Comparison)], to: Option<&str>) -> (String, Hue) {
    if let Some((name, comparison)) = against.first() {
        let hue = match comparison.verdict {
            Some(Verdict::Better) => Hue::Cyan,
            Some(Verdict::Worse) => Hue::Red,
            _ => Hue::Green,
        };
        return (verdict_line(name, comparison, to.is_some()), hue);
    }
    let p95 =
        summary.latency.map_or("no answer".to_string(), |latency| format!("p95 {} ms", requests::ms(latency.p95)));
    let errors = if summary.errors > 0 { format!(" · {} errors", summary.errors) } else { String::new() };
    let ended = super::burst_paint::ending(summary.ending);
    let to = to.map_or(String::new(), |to| format!(" in {to}"));
    let hue = if summary.errors > 0 { Hue::Yellow } else { Hue::Green };
    (format!("{p95} · {} answers/s{errors} · {ended}{to}", summary.rate.round()), hue)
}

/// The verdict: `p95 182 ms · 12% faster than main`; when the two weren't sent alike it says so, and that it's `here`
/// when the figures beside it are the other worktree's.
pub fn verdict_line(name: &str, comparison: &Comparison, here: bool) -> String {
    let whose = if here { "here: " } else { "" };
    let unlike = if comparison.alike { "" } else { " · they weren't sent alike" };
    format!("{whose}{}{unlike}", comparison.line(name))
}

/// Closes it, back to the requests; the burst goes on.
fn close(ui: &mut Ui) {
    if let Some(Overlay::Burst(view)) = ui.overlay.take() {
        ui.overlay = Some(Overlay::Requests(view.back));
    }
}

/// A key on it; false for one it doesn't use.
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    let running = ui.burst.running();
    let Some(view) = view_mut(ui) else { return false };
    match &mut view.stage {
        Stage::Form(form) => form_key(form, name).is_none_or(|settings| {
            match settings {
                Some(settings) => ready(ui, controller, settings, None),
                None => close(ui),
            }
            true
        }),
        Stage::Picking(others, at) => {
            let count = others.len();
            match name {
                "j" | "DownArrow" => *at = wrapped(*at, 1, count),
                "k" | "UpArrow" => *at = wrapped(*at, -1, count),
                "Enter" | "Space" => {
                    let there = others[*at].clone();
                    against(ui, controller, there);
                }
                "Escape" | "q" | "n" => view.stage = Stage::Watching,
                digit => {
                    let picked = digit.parse::<usize>().ok().and_then(|at| others.get(at.checked_sub(1)?)).cloned();
                    if let Some(there) = picked {
                        against(ui, controller, there);
                    }
                }
            }
            true
        }
        Stage::Asking(settings, there) => {
            match name {
                "y" => {
                    let (settings, there) = (*settings, there.clone());
                    start(ui, controller, settings, there);
                }
                "n" | "Escape" | "Enter" | "q" if there.is_some() => view.stage = Stage::Watching,
                "n" | "Escape" | "Enter" | "q" => view.stage = Stage::Form(Form::of(settings)),
                _ => {}
            }
            true
        }
        Stage::Watching if running => running_key(ui, controller, name),
        Stage::Watching => over_key(ui, controller, name),
    }
}

/// The form's keys: what to start (`Some(Some)`), closed (`Some(None)`), or still being filled in.
fn form_key(form: &mut Form, name: &str) -> Option<Option<Settings>> {
    match name {
        "Escape" => return Some(None),
        "Enter" => match form.settings() {
            Ok(settings) => return Some(Some(settings)),
            Err(why) => form.error = Some(why),
        },
        "DownArrow" | "Tab" => form.at = wrapped(form.at, 1, FIELDS.len()),
        "UpArrow" | "Shift+Tab" | "BackTab" => form.at = wrapped(form.at, -1, FIELDS.len()),
        "Space" => {
            let usual = if form.by_time { Settings::default().length } else { Length::Seconds(USUAL_TIME) };
            let other = Form::of(&Settings { length: usual, ..Settings::default() });
            (form.by_time, form.length, form.at) = (other.by_time, other.length, 0);
        }
        "Backspace" => {
            form.picked().pop();
        }
        typed
            if typed.len() == 1
                && typed.starts_with(|c: char| c.is_ascii_digit() || c == '.')
                && form.picked().len() < FIELD_CHARS =>
        {
            form.picked().push_str(typed);
        }
        _ => {}
    }
    if name != "Enter" {
        form.error = None;
    }
    None
}

/// The seconds `Space` starts with.
const USUAL_TIME: Duration = Duration::from_secs(10);

/// While it's under way only `Esc` is its own: the keys that open other views leave it going.
fn running_key(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    match name {
        "Escape" => {
            if let Some(run) = &ui.burst.run {
                run.burst.stop();
            }
            poll(ui, controller);
        }
        "h" | "q" | "LeftArrow" => close(ui),
        "H" => ui.overlay = None,
        _ => return false,
    }
    true
}

fn over_key(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    match name {
        "Escape" | "h" | "q" | "LeftArrow" => close(ui),
        "H" => ui.overlay = None,
        "." => {
            let Some(run) = &ui.burst.run else { return true };
            let (settings, there) = (run.settings, run.there.clone());
            match there {
                Some((there, _)) => against(ui, controller, there),
                None => ready(ui, controller, settings, None),
            }
        }
        "b" => {
            let settings = ui.burst.settings.unwrap_or_default();
            if let Some(view) = view_mut(ui) {
                view.stage = Stage::Form(Form::of(&settings));
            }
        }
        "m" => mark(ui, controller),
        "C" => pick(ui, controller),
        "y" => copy_run(ui, controller),
        _ => return false,
    }
    true
}

/// `m`: this burst is the endpoint's baseline, or isn't any more.
fn mark(ui: &mut Ui, controller: &mut Controller) {
    let Some(run) = ui.burst.run.as_mut() else { return };
    let what = run.what();
    if let Some((there, _)) = &run.there {
        let text = format!("The baseline is this worktree's: a burst in {} can't be it.", there.name);
        return controller.add_log(text, Hue::Yellow);
    }
    let Some(over) = run.over.as_mut() else { return };
    if !worth_keeping(&over.summary) {
        return controller.add_log("A burst that was stopped, or got no answer, can't be a baseline.", Hue::Yellow);
    }
    over.marked = controller.mark_burst(&run.request.app, &over.summary);
    let text = if over.marked {
        format!("★ This burst of {what} is the baseline: the next ones are compared with it (m again unmarks).")
    } else {
        format!("{what} has no baseline any more.")
    };
    controller.add_log(text, Hue::DarkGray);
}

/// `C`: the same burst to another worktree's app; asks which when there's more than one.
fn pick(ui: &mut Ui, controller: &mut Controller) {
    controller.read_instances(Duration::ZERO);
    let last = ui.compared_with.clone();
    let Some(view) = view_mut(ui) else { return };
    match controller.comparable(&view.request.app) {
        Err(why) => controller.add_log(format!("Can't compare: {why}."), Hue::Yellow),
        Ok(others) if others.len() == 1 => against(ui, controller, others[0].clone()),
        Ok(others) => {
            let at = last.and_then(|last| others.iter().position(|other| other.root == last)).unwrap_or(0);
            view.stage = Stage::Picking(others, at);
        }
    }
}

/// The same burst to `there`, compared with this worktree's when it's over.
fn against(ui: &mut Ui, controller: &mut Controller, there: There) {
    ui.compared_with = Some(there.root.clone());
    let settings = ui.burst.run.as_ref().map_or_else(Settings::default, |run| run.settings);
    ready(ui, controller, settings, Some(there));
}

fn copy_run(ui: &Ui, controller: &mut Controller) {
    let Some(run) = &ui.burst.run else { return };
    let Some(over) = &run.over else { return };
    copy::put(ui.clipboard, controller, &super::burst_paint::as_text(run, over), "the burst");
}

/// A click on a worktree picks it.
pub fn click(ui: &mut Ui, controller: &mut Controller, target: Option<super::mouse::Target>) -> bool {
    let Some(view) = view_mut(ui) else { return false };
    let Some(super::mouse::Target::Item(at)) = target else { return false };
    if let Stage::Picking(others, _) = &view.stage
        && let Some(there) = others.get(at).cloned()
    {
        against(ui, controller, there);
    }
    true
}

/// The figures as of this frame.
pub fn refresh(run: &mut Run) {
    if run.over.is_none() {
        run.figures = run.burst.figures();
    }
}
