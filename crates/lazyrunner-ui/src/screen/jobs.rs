//! `Alt+j` (#120): the background jobs of the apps that run Hangfire, in three tabs. Recurring: a row each with its id,
//! its schedule in words (its cron dimmed beside it), a fuse burning down to its next run with the countdown, and its
//! last run's state and time. Jobs: those processing with how long they've run, those failed with their exception and
//! message, those scheduled, and how many wait in each queue. Servers: each with its workers, its queues and its
//! heartbeat - a dead one red. The jobs are read every 2 s while it's open, every 30 s otherwise (the panel's `jobs 2
//! failed` chip, a click on it opens it here).
//!
//! `Enter` on a failed job shows its exception - the app's own frames bright, as the errors view shows them - `o` the
//! app's log around the job's run, `w` the app's Hangfire dashboard at the job; `t` triggers a recurring job and `r`
//! requeues a failed one, after a yes, through that dashboard: lazyrunner never writes Hangfire's tables.

use std::time::{Duration, Instant};

use lazyrunner_core::links;
use lazyrunner_core::run::jobs::{Job, Recurring, Server, Snapshot, State, Storage};
use lazyrunner_core::run::jobs_dashboard::Kind;
use lazyrunner_core::run::{Controller, cron, entries, format_age, format_duration};

use super::columns::{chunk, linked};
use super::icons::{self, Icon};
use super::jobs_motion as motion;
use super::magi::screens::jobs as nerv;
use super::migrations::{Confirm, Risk, SavePointYes};
use super::seg::{self, Seg, ellipsis, focus_row, pad, seg};
use super::theme::C;
use super::{Overlay, Ui, keys};

/// The jobs are read this often while the overlay's open, and this often otherwise (for the panel's chip).
pub const OPEN_EVERY: Duration = Duration::from_secs(2);
pub const ELSEWHERE_EVERY: Duration = Duration::from_secs(30);
const TITLE: &str = "Background jobs";
const TAB_GAP: &str = " · ";
const BAR_LIST: &str = "jobs";
/// How wide the box is at most, and the rows it keeps for its frame, header and notes.
const INNER: usize = 132;
const FRAME_ROWS: usize = 8;
/// The cells of a recurring row's columns.
const ID_CELLS: usize = 24;
const WORDS_CELLS: usize = 26;
const CRON_CELLS: usize = 16;
const COUNTDOWN_CELLS: usize = 13;
/// The cells of a job row's id and name, and of a server row's id, queues and heartbeat.
const JOB_ID_CELLS: usize = 9;
const NAME_CELLS: usize = 26;
const SERVER_CELLS: usize = 34;
const WORKERS_CELLS: usize = 12;
const QUEUES_CELLS: usize = 24;
const FAILED: &str = "✗";
const ALIVE: &str = "●";
const ELLIPSIS: &str = "…";
const MS_PER_SECOND: u64 = 1000;
const MS_PER_MINUTE: u64 = 60 * MS_PER_SECOND;
const FOOTERS: [&str; 3] = [
    "j k pick · t triggers (asks) · o log · w dashboard · Tab jobs · Esc closes",
    "j k pick · Enter exception · r requeues (asks) · o log · w dashboard · Tab servers · Esc closes",
    "j k pick · w dashboard · Tab recurring · Esc closes",
];
const EXCEPTION_FOOTER: &str = "j k scroll · r requeues (asks) · o log · w dashboard · Esc back";

/// The overlay's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    #[default]
    Recurring,
    Jobs,
    Servers,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Recurring, Tab::Jobs, Tab::Servers];

    pub fn place(self) -> usize {
        match self {
            Self::Recurring => 0,
            Self::Jobs => 1,
            Self::Servers => 2,
        }
    }

    fn next(self) -> Self {
        Self::ALL[(self.place() + 1) % Self::ALL.len()]
    }

    fn label(self) -> &'static str {
        match self {
            Self::Recurring => "Recurring",
            Self::Jobs => "Jobs",
            Self::Servers => "Servers",
        }
    }
}

/// What the overlay shows: its tab, the row picked on each, and the failed job whose exception is open with how far
/// it's scrolled.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub tab: Tab,
    pub picks: [usize; 3],
    pub exception: Option<String>,
    pub scroll: usize,
}

pub fn open(ui: &mut Ui, controller: &mut Controller) {
    open_on(ui, controller, Tab::Recurring);
}

/// The overlay opened on `tab` (the chip's click: the failed jobs), the jobs read at once.
pub fn open_on(ui: &mut Ui, controller: &mut Controller, tab: Tab) {
    ui.overlay = Some(Overlay::Jobs(Box::new(View { tab, ..View::default() })));
    ui.jobs.note = None;
    controller.jobs.seen();
    match controller.jobs.hosted {
        None => controller.find_jobs(),
        Some(_) if controller.jobs.reads() && !controller.jobs.reading => controller.read_jobs(),
        Some(_) => {}
    }
}

/// Whether the overlay's open.
pub fn showing(ui: &Ui) -> bool {
    matches!(ui.overlay, Some(Overlay::Jobs(_)))
}

/// Each tick: the jobs read when due - every 2 s while the overlay's open (and its failures seen), every 30 s
/// otherwise - and what changed noted for the motion.
pub fn tick(ui: &mut Ui, controller: &mut Controller) {
    if showing(ui) {
        controller.jobs.seen();
    }
    controller.poll_jobs(if showing(ui) { OPEN_EVERY } else { ELSEWHERE_EVERY });
    motion::note(ui, controller);
}

fn view(ui: &Ui) -> Option<&View> {
    match &ui.overlay {
        Some(Overlay::Jobs(view)) => Some(view),
        _ => None,
    }
}

fn view_mut(ui: &mut Ui) -> Option<&mut View> {
    match &mut ui.overlay {
        Some(Overlay::Jobs(view)) => Some(view),
        _ => None,
    }
}

/// The rows a tab picks among.
fn count(controller: &Controller, tab: Tab) -> usize {
    let Some(snapshot) = controller.jobs.snapshot() else { return 0 };
    match tab {
        Tab::Recurring => snapshot.recurring.len(),
        Tab::Jobs => snapshot.jobs.len(),
        Tab::Servers => snapshot.servers.len(),
    }
}

/// What's picked on the tab showing.
enum Picked {
    Recurring(Recurring),
    Job(Job),
    Server,
}

fn picked(ui: &Ui, controller: &Controller) -> Option<Picked> {
    let view = view(ui)?;
    let snapshot = controller.jobs.snapshot()?;
    let at = view.picks[view.tab.place()];
    match view.tab {
        Tab::Recurring => snapshot.recurring.get(at).cloned().map(Picked::Recurring),
        Tab::Jobs => snapshot.jobs.get(at).cloned().map(Picked::Job),
        Tab::Servers => snapshot.servers.get(at).map(|_| Picked::Server),
    }
}

pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let Some(view) = view(ui).cloned() else { return };
    let rows = count(controller, view.tab);
    match name {
        "Escape" | "q" if view.exception.is_some() => close_exception(ui),
        "Escape" | "q" | "Alt+j" => ui.overlay = None,
        "Tab" => switch_tab(ui, view.tab.next()),
        "j" | "DownArrow" => step(ui, 1, rows),
        "k" | "UpArrow" => step(ui, -1, rows),
        _ => act(ui, controller, name),
    }
}

fn close_exception(ui: &mut Ui) {
    if let Some(view) = view_mut(ui) {
        (view.exception, view.scroll) = (None, 0);
    }
}

/// `Tab`: the next tab, sliding in.
fn switch_tab(ui: &mut Ui, to: Tab) {
    let Some(view) = view_mut(ui) else { return };
    let from = view.tab;
    (view.tab, view.exception, view.scroll) = (to, None, 0);
    motion::tab_switched(ui, from, to);
}

fn step(ui: &mut Ui, by: isize, rows: usize) {
    let Some(view) = view_mut(ui) else { return };
    if view.exception.is_some() {
        view.scroll = view.scroll.saturating_add_signed(by);
        return;
    }
    let at = &mut view.picks[view.tab.place()];
    *at = keys::wrapped(*at, by, rows.max(1));
}

/// A key on the picked row: `Enter` a failed job's exception, `o` the log, `w` the dashboard, `t` a trigger, `r` a
/// requeue.
fn act(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let Some(picked) = picked(ui, controller) else { return };
    match (name, &picked) {
        ("Enter", Picked::Job(job)) if job.state == State::Failed => {
            controller.read_job_failure(&job.id);
            if let Some(view) = view_mut(ui) {
                (view.exception, view.scroll) = (Some(job.id.clone()), 0);
            }
        }
        ("o", _) => log(ui, controller, &picked),
        ("w", _) => dashboard(ui, controller, &picked),
        ("t", Picked::Recurring(recurring)) => ask(ui, controller, Kind::Trigger, &recurring.id),
        ("r", Picked::Job(job)) if job.state == State::Failed => ask(ui, controller, Kind::Requeue, &job.id),
        ("r", Picked::Job(job)) => {
            ui.jobs.note = Some(format!("#{} isn't failed - only a failed job is requeued", job.id));
        }
        _ => {}
    }
}

/// The dashboard page of what's picked.
fn page(picked: &Picked) -> String {
    match picked {
        Picked::Recurring(_) => "/recurring".into(),
        Picked::Job(job) => format!("/jobs/details/{}", job.id),
        Picked::Server => "/servers".into(),
    }
}

/// `w`: the app's Hangfire dashboard at what's picked; why not, said in the box.
fn dashboard(ui: &mut Ui, controller: &mut Controller, picked: &Picked) {
    match controller.jobs_dashboard_url(&page(picked)) {
        Ok(url) => super::links::open_url(ui, controller, &url),
        Err(why) => ui.jobs.note = Some(why),
    }
}

/// When what's picked last ran (or ran into its state), by the read's clock.
fn ran_at(controller: &Controller, picked: &Picked) -> Option<Instant> {
    let seconds = match picked {
        Picked::Recurring(recurring) => recurring.last_ago?,
        Picked::Job(job) if job.state != State::Scheduled => job.since?,
        _ => return None,
    };
    let read_at = controller.jobs.read_at?;
    read_at.checked_sub(Duration::from_secs(u64::try_from(seconds.max(0)).unwrap_or_default()))
}

/// The app whose log a job ran in: the one with the dashboard, else the first that reads Hangfire's tables.
fn log_app(controller: &Controller) -> Option<usize> {
    let board = &controller.jobs;
    let hosted =
        board.dashboard_app().or_else(|| board.apps().iter().find(|hosted| hosted.storage == Storage::SqlServer))?;
    controller.apps.iter().position(|app| app.key == hosted.key)
}

/// `o`: the app's log at the first line from the job's run on (the overlay closes); why not, said in the box.
fn log(ui: &mut Ui, controller: &mut Controller, picked: &Picked) {
    let (Some(app), Some(when)) = (log_app(controller), ran_at(controller, picked)) else {
        ui.jobs.note = Some("it hasn't run - there's no log of it yet".into());
        return;
    };
    let output = &controller.states[app].output;
    let found = (0..output.len()).find(|at| output.at(*at).is_some_and(|line| line.born >= when));
    let Some(position) = found else {
        let name = &controller.apps[app].name;
        ui.jobs.note = Some(format!("{name}'s log has nothing from its run on - it ran before the log's oldest line"));
        return;
    };
    let number = output.number_at(position);
    ui.overlay = None;
    super::marks::go_to(ui, controller, app, number);
}

/// `t` / `r`: the yes before the dashboard is asked - refused at once without a dashboard to ask.
fn ask(ui: &mut Ui, controller: &mut Controller, kind: Kind, id: &str) {
    let url = match controller.jobs_dashboard_url("") {
        Ok(url) => url,
        Err(why) => {
            ui.jobs.note = Some(why);
            return;
        }
    };
    let what = match kind {
        Kind::Trigger => format!("Trigger recurring job {id} now?"),
        Kind::Requeue => format!("Requeue failed job #{id}?"),
    };
    let lines = vec![
        what,
        format!("The app's own Hangfire dashboard does it ({url}) - lazyrunner never writes Hangfire's tables."),
        "A dashboard that wants a sign-in refuses it: then do it there.".into(),
    ];
    let yes = SavePointYes::Jobs(kind, id.to_string());
    ui.behind = ui.overlay.take();
    ui.overlay =
        Some(Overlay::Confirm(Box::new(Confirm { lines, jobs: Vec::new(), risk: Risk::Apply, save_point: Some(yes) })));
}

/// A yes: the dashboard asked; a trigger's pulse sets off from its row to the app's column.
pub fn send(ui: &mut Ui, controller: &mut Controller, kind: Kind, id: &str) -> Result<(), String> {
    controller.send_to_dashboard(kind, id)?;
    if kind == Kind::Trigger {
        motion::triggered(ui, id);
    }
    Ok(())
}

/// The panel's chip: `jobs 2 failed` while failures came in elsewhere, sliding in from the panel's edge.
pub fn chip(ui: &Ui, controller: &Controller) -> Option<Vec<Seg>> {
    let count = controller.jobs.unseen_failures;
    (count > 0 && !showing(ui))
        .then(|| motion::chip(ui, &format!("{} jobs {count} failed", icons::icon(ui.nerd, Icon::Jobs))))
}

/// Whether anything on the overlay moves, or the chip slides.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    motion::animating(ui, controller)
}

/// Whether the overlay's countdowns tick, though nothing moves.
pub fn stepping(ui: &Ui) -> bool {
    showing(ui)
}

pub fn rows(ui: &mut Ui, controller: &Controller, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(view) = view(ui).cloned() else { return Vec::new() };
    let inner = cells.saturating_sub(8).clamp(20, INNER);
    let room = rows.saturating_sub(FRAME_ROWS).max(1);
    let (mut lines, footer, from) = match (controller.jobs.snapshot(), &view.exception) {
        (Some(_), Some(id)) => (exception(ui, controller, id, view.scroll, (inner, room)), EXCEPTION_FOOTER, None),
        (Some(snapshot), None) => {
            let (lines, from) = body(ui, controller, snapshot, &view, (inner, room));
            (lines, FOOTERS[view.tab.place()], from)
        }
        (None, _) => (absent(controller), FOOTERS[view.tab.place()], None),
    };
    if let Some(note) = &ui.jobs.note {
        lines.extend([Vec::new(), vec![seg(format!(" {note}"), C::Yellow)]]);
    }
    let lines = motion::slide(ui, lines, inner);
    let title = title(ui, controller);
    let boxed = super::overlays::boxed(&title.0, lines, footer, cells, rows, inner);
    motion::place_row(ui, from, (cells, rows, inner), boxed.len());
    tabbed(boxed, &title, view.tab)
}

/// The title: the overlay's name and its tabs with their counts - the failed jobs' rolling as they change.
fn title(ui: &Ui, controller: &Controller) -> (String, Vec<(String, bool)>) {
    let snapshot = controller.jobs.snapshot();
    let recurring = snapshot.map_or(0, |snapshot| snapshot.recurring.len());
    let servers = snapshot.map_or(0, |snapshot| snapshot.servers.len());
    let failed = motion::odometer(ui, snapshot.map_or(0, |snapshot| snapshot.counts.failed));
    let tabs = vec![
        (format!("{} {recurring}", Tab::Recurring.label()), false),
        (format!("{} {failed}", Tab::Jobs.label()), failed > 0),
        (format!("{} {servers}", Tab::Servers.label()), false),
    ];
    let lead = icons::titled(ui.nerd, Icon::Jobs, TITLE);
    let joined: Vec<&str> = tabs.iter().map(|(text, _)| text.as_str()).collect();
    (format!("{lead}  {}", joined.join(TAB_GAP)), tabs)
}

/// The box's title as its tabs: the one showing bright, the others dim, the failed count red.
fn tabbed(rows: Vec<Vec<Seg>>, (title, tabs): &(String, Vec<(String, bool)>), tab: Tab) -> Vec<Vec<Seg>> {
    let framed = format!(" {title} ");
    let lead = title.split("  ").next().unwrap_or_default().to_string();
    rows.into_iter()
        .map(|row| {
            row.into_iter()
                .flat_map(|part| {
                    if part.text != framed {
                        return vec![part];
                    }
                    let mut segs = vec![Seg { text: format!(" {lead}  "), fg: C::White, ..part.clone() }];
                    for (at, (text, alarm)) in tabs.iter().enumerate() {
                        let fg = match (at == tab.place(), alarm) {
                            (_, true) => C::Red,
                            (true, false) => C::White,
                            (false, false) => C::DarkGray,
                        };
                        if at > 0 {
                            segs.push(Seg { text: TAB_GAP.to_string(), fg: C::DarkGray, ..part.clone() });
                        }
                        segs.push(Seg { text: text.clone(), fg, ..part.clone() });
                    }
                    segs.push(Seg { text: " ".into(), ..part });
                    segs
                })
                .collect()
        })
        .collect()
}

/// What shows before there are jobs to show: why there are none.
fn absent(controller: &Controller) -> Vec<Vec<Seg>> {
    let board = &controller.jobs;
    let said = |text: String, color: C| vec![seg(format!(" {text}"), color)];
    let Some(apps) = &board.hosted else {
        return vec![said("Looking for the apps that run Hangfire…".into(), C::DarkGray)];
    };
    if apps.is_empty() {
        return vec![said("No app here references a Hangfire package.".into(), C::DarkGray)];
    }
    let mut lines: Vec<Vec<Seg>> = apps
        .iter()
        .filter_map(|hosted| {
            let name = controller.app(&hosted.key).map_or(hosted.key.as_str(), |app| app.name.as_str());
            let text = match &hosted.storage {
                Storage::SqlServer => return None,
                Storage::Quartz => format!("{name} runs its jobs on Quartz.NET - not supported yet (Hangfire only)."),
                Storage::Other(package) => {
                    format!("{name} keeps its jobs in {package} - not supported yet (SQL Server storage only).")
                }
            };
            Some(said(text, C::Yellow))
        })
        .collect();
    if board.reads() {
        let line = match &board.problem {
            Some(problem) => said(problem.clone(), C::Yellow),
            None => said("Reading the jobs…".into(), C::DarkGray),
        };
        lines.push(line);
    }
    lines
}

/// The tab's lines: its header, then its rows around the picked one (on the bar); and the line the triggered
/// recurring job is on, for its pulse.
fn body(
    ui: &mut Ui,
    controller: &Controller,
    snapshot: &Snapshot,
    view: &View,
    (inner, room): (usize, usize),
) -> (Vec<Vec<Seg>>, Option<usize>) {
    let rows: Vec<Vec<Seg>> = match view.tab {
        Tab::Recurring => {
            snapshot.recurring.iter().map(|recurring| recurring_row(ui, controller, recurring, inner)).collect()
        }
        Tab::Jobs => snapshot.jobs.iter().map(|job| job_row(ui, controller, job, inner)).collect(),
        Tab::Servers => snapshot.servers.iter().map(|server| server_row(ui, server, inner)).collect(),
    };
    let mut lines = vec![header(controller, snapshot, view.tab)];
    lines.extend(match view.tab {
        Tab::Recurring => nerv::next_run(ui, controller, snapshot, (inner, room)),
        Tab::Jobs => vec![Vec::new()],
        Tab::Servers => nerv::lost(ui, snapshot, (inner, room)),
    });
    let tail = if view.tab == Tab::Jobs { queues(snapshot) } else { Vec::new() };
    if rows.is_empty() {
        lines.push(vec![seg(format!(" No {} jobs.", empty_word(view.tab)), C::DarkGray)]);
        lines.extend(tail);
        return (lines, None);
    }
    let index = view.picks[view.tab.place()].min(rows.len() - 1);
    let bar = ui.motion.bar_of(BAR_LIST, index, ui.now);
    let room = room.saturating_sub(lines.len() + tail.len()).max(1);
    let first = index.saturating_sub(room.saturating_sub(1)).min(rows.len().saturating_sub(room));
    let pulsed = (view.tab == Tab::Recurring).then(|| motion::pulsed_row(ui, snapshot)).flatten();
    let mut from = None;
    for (at, row) in rows.into_iter().enumerate().skip(first).take(room) {
        if pulsed == Some(at) {
            from = Some(lines.len());
        }
        let row = motion::row_motion(ui, view.tab, snapshot, at, row, inner);
        lines.push(if at == bar { focus_row(row, inner) } else { row });
    }
    lines.extend(tail);
    (lines, from)
}

fn empty_word(tab: Tab) -> &'static str {
    match tab {
        Tab::Recurring => "recurring",
        Tab::Jobs => "processing, failed or scheduled",
        Tab::Servers => "server's",
    }
}

/// The header: where the jobs were read from and the tab's counts.
fn header(controller: &Controller, snapshot: &Snapshot, tab: Tab) -> Vec<Seg> {
    let counts = &snapshot.counts;
    let said = match tab {
        Tab::Recurring => format!(" {} recurring", snapshot.recurring.len()),
        Tab::Jobs => format!(
            " {} processing · {} failed · {} scheduled · {} enqueued",
            counts.processing, counts.failed, counts.scheduled, counts.enqueued
        ),
        Tab::Servers => {
            let dead = snapshot.servers.iter().filter(|server| server.dead()).count();
            format!(" {} servers · {dead} dead", snapshot.servers.len())
        }
    };
    let mut head = vec![seg(said, C::White)];
    if let Some(found) = &controller.jobs.found {
        head.push(seg(format!(" · {} @ {}", found.database, found.server), C::DarkGray));
    }
    if let Some(problem) = &controller.jobs.problem {
        head.push(seg(format!(" · {problem}"), C::Yellow));
    }
    head
}

/// Seconds since the jobs were read.
fn since_read(ui: &Ui, controller: &Controller) -> i64 {
    let read_at = controller.jobs.read_at.unwrap_or(ui.now);
    i64::try_from(ui.now.saturating_duration_since(read_at).as_secs()).unwrap_or_default()
}

/// How long until a recurring job's next run, now.
pub(super) fn next_in(ui: &Ui, controller: &Controller, recurring: &Recurring) -> Option<i64> {
    recurring.next_in.map(|next| next - since_read(ui, controller))
}

/// A run's time: `320ms`, `4.2s`, `1m05s`.
fn took(ms: u64) -> String {
    match ms {
        _ if ms < MS_PER_SECOND => format!("{ms}ms"),
        _ if ms < MS_PER_MINUTE => format!("{:.1}s", ms as f64 / MS_PER_SECOND as f64),
        _ => format_duration(ms as f64 / MS_PER_SECOND as f64),
    }
}

fn ago(seconds: i64) -> String {
    format!("{} ago", format_age(seconds.max(0) as f64))
}

/// A recurring job's row: its last run's mark, its id, its schedule in words with the cron dimmed beside it, its
/// fuse and countdown, and how its last run went.
fn recurring_row(ui: &Ui, controller: &Controller, recurring: &Recurring, inner: usize) -> Vec<Seg> {
    let (words, cron) = match cron::words(&recurring.cron) {
        Some(words) => (words, recurring.cron.clone()),
        None => (recurring.cron.clone(), String::new()),
    };
    let left = next_in(ui, controller, recurring);
    let countdown = match left {
        Some(left) if left > 0 => format!("in {}", format_age(left as f64)),
        Some(_) => "due".into(),
        None => String::new(),
    };
    let mut row = vec![
        motion::mark(ui, recurring),
        seg(pad(&ellipsis(&recurring.id, ID_CELLS - 1), ID_CELLS), C::White),
        seg(pad(&ellipsis(&words, WORDS_CELLS - 1), WORDS_CELLS), C::Cyan),
        seg(pad(&ellipsis(&cron, CRON_CELLS - 1), CRON_CELLS), C::DarkGray),
    ];
    row.extend(motion::fuse(ui, controller, recurring));
    row.push(seg(pad(&format!(" {countdown}"), COUNTDOWN_CELLS), C::Gray));
    row.extend(last_run(ui, recurring));
    seg::limit(&row, inner)
}

/// How a recurring job's last run went: its time when it succeeded, `failed`, running, or never run - and when.
fn last_run(ui: &Ui, recurring: &Recurring) -> Vec<Seg> {
    if let Some(error) = &recurring.error {
        return vec![seg(format!("{FAILED} {error}"), C::Red)];
    }
    let when = recurring.last_ago.map_or_else(String::new, |seconds| format!(" · {}", ago(seconds)));
    let (said, color) = match recurring.last_state.as_deref() {
        _ if recurring.succeeded() => (recurring.last_ms.map_or_else(|| "succeeded".into(), took), C::Green),
        _ if recurring.failed() => ("failed".into(), C::Red),
        _ if recurring.running() => {
            (format!("{} running", ui.spinner.frame(ui.now.saturating_duration_since(ui.started))), C::Cyan)
        }
        Some(state) => (state.to_lowercase(), C::Gray),
        None => ("never run".into(), C::DarkGray),
    };
    vec![seg(said, color), seg(when, C::DarkGray)]
}

/// A job's row: its mark, its id and what it runs, then by its state how long it's run and where, its exception and
/// message, or when it's enqueued.
fn job_row(ui: &Ui, controller: &Controller, job: &Job, inner: usize) -> Vec<Seg> {
    let since = job.since.map(|since| since + since_read(ui, controller));
    let mut row = vec![
        motion::job_mark(ui, job),
        seg(pad(&format!("#{}", job.id), JOB_ID_CELLS), C::Gray),
        seg(pad(&ellipsis(&job.name, NAME_CELLS - 1), NAME_CELLS), C::White),
    ];
    match job.state {
        State::Processing => {
            row.extend(motion::ants(ui));
            let ran = since.map_or_else(String::new, |since| format!(" running {}", format_age(since as f64)));
            row.push(seg(ran, C::Cyan));
            row.extend(job.server.as_ref().map(|server| seg(format!(" on {server}"), C::DarkGray)));
        }
        State::Failed => {
            let kind = job.exception.as_deref().unwrap_or("failed");
            let short = kind.rsplit('.').next().unwrap_or(kind);
            let when = since.map_or_else(String::new, |since| format!("{}  ", ago(since)));
            row.push(seg(pad(&when, COUNTDOWN_CELLS), C::DarkGray));
            row.push(seg(short.to_string(), C::Red));
            let message = job.message.as_deref().or(job.reason.as_deref()).unwrap_or_default();
            row.push(seg(format!(": {}", message.replace(['\r', '\n'], " ")), C::Gray));
        }
        State::Scheduled => {
            let due = job.due_in.map(|due| due - since_read(ui, controller));
            let said = match due {
                Some(due) if due > 0 => format!("enqueued in {}", format_age(due as f64)),
                Some(_) => "enqueued any moment".into(),
                None => "scheduled".into(),
            };
            row.push(seg(said, C::DarkCyan));
        }
    }
    if let Some(recurring) = &job.recurring {
        row.push(seg(format!(" · {recurring}"), C::DarkGray));
    }
    if seg::width(&row) <= inner {
        return row;
    }
    let mut row = seg::limit(&row, inner.saturating_sub(1));
    row.push(seg(ELLIPSIS, C::DarkGray));
    row
}

/// The queues under the jobs: each with its jobs waiting and fetched.
fn queues(snapshot: &Snapshot) -> Vec<Vec<Seg>> {
    if snapshot.queues.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![Vec::new(), vec![seg(" Queues", C::DarkCyan)]];
    for queue in &snapshot.queues {
        let color = if queue.enqueued > 0 { C::Yellow } else { C::DarkGray };
        lines.push(vec![
            seg(format!("   {}", pad(&ellipsis(&queue.name, NAME_CELLS - 1), NAME_CELLS)), C::Gray),
            seg(format!("{} enqueued", queue.enqueued), color),
            seg(format!(" · {} fetched", queue.fetched), C::DarkGray),
        ]);
    }
    lines
}

/// A server's row: alive or dead, its id, its workers and queues, its heartbeat's line and age.
fn server_row(ui: &Ui, server: &Server, inner: usize) -> Vec<Seg> {
    let dead = server.dead();
    let (mark, color) = if dead { (FAILED, C::Red) } else { (ALIVE, C::Green) };
    let workers = format!("{} workers", server.workers);
    let mut row = vec![
        seg(format!(" {mark} "), color),
        seg(pad(&ellipsis(&server.id, SERVER_CELLS - 1), SERVER_CELLS), if dead { C::Red } else { C::White }),
        seg(pad(&workers, WORKERS_CELLS), C::Gray),
        seg(pad(&ellipsis(&server.queues.join(", "), QUEUES_CELLS - 1), QUEUES_CELLS), C::DarkCyan),
    ];
    row.extend(motion::heartbeat(ui, server));
    let beat =
        server.heartbeat_ago.map_or_else(|| "no heartbeat".into(), |ago| format!("heartbeat {}", self::ago(ago)));
    let said = if dead { format!(" dead · last {beat}") } else { format!(" {beat}") };
    row.push(seg(said, if dead { C::Red } else { C::DarkGray }));
    seg::limit(&row, inner)
}

/// A failed job's exception: its heading, its type and message, and its stack - the app's own frames bright and
/// clickable, the libraries' dim - `scroll` lines down.
fn exception(
    ui: &mut Ui,
    controller: &Controller,
    id: &str,
    scroll: usize,
    (inner, room): (usize, usize),
) -> Vec<Vec<Seg>> {
    let job = controller.jobs.snapshot().and_then(|snapshot| snapshot.jobs.iter().find(|job| job.id == id).cloned());
    let name = job.as_ref().map_or("?", |job| job.name.as_str());
    let mut lines = vec![vec![seg(format!(" #{id} {name}"), C::White), seg(" · failed", C::Red)], Vec::new()];
    let failure = match controller.jobs.failures.get(id) {
        None | Some(None) => return [lines, vec![vec![seg(" Reading its exception…", C::DarkGray)]]].concat(),
        Some(Some(Err(why))) => return [lines, vec![vec![seg(format!(" {why}"), C::Yellow)]]].concat(),
        Some(Some(Ok(failure))) => failure.clone(),
    };
    let width = inner.saturating_sub(2).max(10);
    lines.push(vec![seg(format!(" {}", failure.exception), C::Red)]);
    lines.extend(chunk(&failure.message, width).into_iter().map(|piece| vec![seg(format!(" {piece}"), C::Gray)]));
    lines.push(Vec::new());
    let app = log_app(controller);
    let frames = app.and_then(|app| controller.states.get(app)).and_then(|state| state.frames().cloned());
    let mut stack = Vec::new();
    for text in failure.details.lines().skip(1) {
        let library = links::library_frame(text, frames.as_ref());
        let found = links::find_with(text, frames.as_ref());
        let own = entries::is_frame(text) && !library && !found.is_empty();
        let color = if own {
            C::White
        } else if entries::is_frame(text) {
            C::DarkGray
        } else {
            C::Gray
        };
        let ids: Vec<usize> = found
            .iter()
            .map(|link| {
                ui.links.push(link.target.clone());
                ui.links.len() - 1
            })
            .collect();
        let mut start = 0;
        for piece in chunk(text, width) {
            let mut line = vec![seg(" ", color)];
            line.extend(linked(&piece, start, &found, &ids, color, app.unwrap_or_default()));
            stack.push(line);
            start += piece.len();
        }
    }
    let room = room.saturating_sub(lines.len()).max(1);
    let scroll = scroll.min(stack.len().saturating_sub(room));
    lines.extend(stack.into_iter().skip(scroll).take(room));
    lines
}

/// An agent read the jobs (following): the overlay shows.
pub fn show(ui: &mut Ui, controller: &mut Controller) {
    if !showing(ui) {
        ui.overlay = None;
        open(ui, controller);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runs_time_reads_in_milliseconds_under_a_second() {
        assert_eq!(took(320), "320ms");
        assert_eq!(took(4_230), "4.2s");
        assert_eq!(took(65_000), format_duration(65.0));
    }

    #[test]
    fn tab_moves_through_the_three_tabs_and_round() {
        assert_eq!(Tab::Recurring.next(), Tab::Jobs);
        assert_eq!(Tab::Jobs.next(), Tab::Servers);
        assert_eq!(Tab::Servers.next(), Tab::Recurring);
    }
}
