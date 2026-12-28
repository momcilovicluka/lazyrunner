//! How every endpoint compared is drawn (#118): how far it is and how they compare, a line for each endpoint that
//! differs - the worst first, its status and time in both worktrees and what differs - then the other methods', and
//! the picked one in full at the bottom. A line drops in, lit, as its answers come; one that differs nudges sideways as
//! it lands. With reduced motion it's just there.

use std::f64::consts::PI;
use std::time::Duration;

use lazyrunner_core::run::compare_all::{Answers, Ending, Rank, Row, Side, State};
use lazyrunner_core::run::{Controller, format_age};
use unicode_width::UnicodeWidthStr;

use super::columns::{fit, spinner};
use super::compare::{ending, signed_headers};
use super::compare_all::{Item, Run, Stage, View, endpoints, place, said, slower, verdict};
use super::compare_paint::{over, which};
use super::icons::{self, Icon};
use super::jobs_motion::into;
use super::magi::screens::phase as nerv;
use super::mouse::Target;
use super::requests::{app_name, cut, status_color, took};
use super::seg::{self, Seg, aim, eighths, focus_row, pad, seg};
use super::theme::C;
use super::{Overlay, Ui, viewbar, worktrees};

/// How long a line that came stays lit, and how long one that differs nudges, this far.
const LIT: Duration = Duration::from_millis(160);
const NUDGE: Duration = Duration::from_millis(90);
const NUDGE_CELLS: f64 = 2.0;
/// A narrower list has the statuses alone, without the times, and no app.
const WIDE: usize = 90;
const MARK_CELLS: usize = 3;
const APP_CELLS: usize = 10;
const ANSWER_CELLS: usize = 14;
const STATUS_CELLS: usize = 5;
/// The share of what's left an endpoint takes, in hundredths; what differs has the rest.
const PATH_SHARE: usize = 45;
const BAR_CELLS: usize = 20;
/// The picked endpoint in full takes this many rows at most, and leaves the list this many.
const FOOT_ROWS: usize = 4;
const LIST_LEAST: usize = 4;
const NOTE_ROWS: usize = 2;
/// With fewer rows than this only how they compare and the list fit.
const TIGHT_ROWS: usize = 10;
/// Results older than this say so.
const OLD: Duration = Duration::from_secs(60);
const GOING_HINT: &str = " j k choose · Enter in full · Esc stops it · h back, it goes on";
const HINT: &str = " j k choose · Enter in full · v all of them · . again · C another worktree · y copy · Esc back";

pub fn rows(ui: &mut Ui, controller: &Controller, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(Overlay::CompareAll(mut view)) = ui.overlay.take() else { return Vec::new() };
    let out = match view.stage {
        Stage::Picking(at) => {
            ui.overlay = Some(Overlay::Requests(std::mem::take(&mut view.back)));
            let mut under = super::requests::rows(ui, controller, width, rows);
            // A click beside the box isn't one on the endpoint there.
            under.iter_mut().flatten().for_each(|seg| seg.target = None);
            if let Some(Overlay::Requests(back)) = ui.overlay.take() {
                view.back = back;
            }
            let others = view
                .others
                .iter()
                .map(|other| (other.root.as_path(), other.name.as_str(), apps(controller, &other.apps)));
            over(under, which((ui.nerd, Icon::Compare), others, at, (width, rows)))
        }
        Stage::Listed => match &ui.compare_all.run {
            Some(run) => listed(ui, controller, run, &mut view, (width, rows)),
            None => Vec::new(),
        },
    };
    ui.overlay = Some(Overlay::CompareAll(view));
    out.into_iter().map(|row| aim(fit(row, width), Target::Box)).collect()
}

/// The apps that run in both, by name.
fn apps(controller: &Controller, keys: &[String]) -> String {
    keys.iter().map(|key| app_name(controller, key)).collect::<Vec<_>>().join(", ")
}

/// Whether anything of it moves this frame.
pub fn animating(ui: &Ui) -> bool {
    let (Some(Overlay::CompareAll(_)), Some(run)) = (&ui.overlay, &ui.compare_all.run) else { return false };
    let going = run.now.ending.is_none() && super::stack::moving(ui);
    going || run.landed.iter().any(|landed| into(ui, *landed, LIT).is_some()) || nerv::growing(ui, run)
}

fn listed(
    ui: &Ui,
    controller: &Controller,
    run: &Run,
    view: &mut View,
    (width, rows): (usize, usize),
) -> Vec<Vec<Seg>> {
    let items = run.items(view.all);
    let at = place(run, view);
    let plot = nerv::Beside::of(ui, run, &items, (width, rows));
    let list = plot.as_ref().map_or(width, |plot| plot.list);
    let columns = Columns::of(list);
    let mut out = if rows < TIGHT_ROWS {
        // On a screen of a few rows the list matters most.
        vec![if run.now.ending.is_some() { title(ui, controller, run) } else { progress(ui, run, width) }]
    } else {
        over_list(ui, controller, (run, &items, at), &columns, (width, rows))
    };
    let foot = at.map(|at| in_full(run, items[at], width)).unwrap_or_default();
    let foot = if out.len() + LIST_LEAST + foot.len() <= rows { foot } else { Vec::new() };
    let room = rows.saturating_sub(out.len() + foot.len());
    let (lines, picked) = lines(ui, controller, (run, &items, at), &columns, list);
    let height = room - plot.as_ref().map_or(0, |plot| plot.under(&items, lines.len(), room));
    if let Some(picked) = picked {
        // What stands over the first one is seen with it.
        let wanted = if at == Some(0) { 0 } else { view.top };
        view.top = wanted.max((picked + 1).saturating_sub(height)).min(picked);
    }
    view.top = view.top.min(lines.len().saturating_sub(height));
    let shown = lines.into_iter().skip(view.top).take(height).collect();
    out.extend(match &plot {
        Some(plot) => plot.draw(ui, (run, &items, at), shown, (view.top, room)),
        None => shown,
    });
    out.resize(rows.saturating_sub(foot.len()), Vec::new());
    out.extend(foot);
    out
}

/// What stands over the list: how they compare, how far it is, the keys, the notes and the columns' names.
fn over_list(
    ui: &Ui,
    controller: &Controller,
    (run, items, picked): (&Run, &[Item], Option<usize>),
    columns: &Columns,
    (width, rows): (usize, usize),
) -> Vec<Vec<Seg>> {
    let told = progress(ui, run, width);
    let mut out = nerv::heading(ui, run, (names(ui, controller, run), told.clone()), width)
        .unwrap_or_else(|| vec![title(ui, controller, run), told]);
    out.extend(viewbar::keys(if run.now.ending.is_some() { HINT } else { GOING_HINT }, width));
    let notes = notes(controller, run).into_iter();
    let notes = notes.flat_map(|text| seg::wrap(&[seg(format!(" ▲ {text}"), C::Yellow)], width, 3, NOTE_ROWS));
    out.extend(notes.take(rows.saturating_sub(out.len() + 1 + LIST_LEAST)));
    let room = rows.saturating_sub(out.len() + 1 + LIST_LEAST + FOOT_ROWS);
    out.extend(nerv::band(ui, (run, items, picked), (width, rows, room)));
    out.push(columns.head(controller, run));
    out
}

fn title(ui: &Ui, controller: &Controller, run: &Run) -> Vec<Seg> {
    let mut row = names(ui, controller, run);
    row.push(seg(format!("   {}", verdict(run)), C::Gray));
    row
}

/// The view's name, and the two worktrees on either side of the seam.
fn names(ui: &Ui, controller: &Controller, run: &Run) -> Vec<Seg> {
    let icon = icons::icon(ui.nerd, Icon::Compare);
    let (here, there) = (worktrees::color(&controller.root), worktrees::color(&run.there.root));
    let (name, seam) = match nerv::name(ui) {
        Some([name, seam]) => (name, vec![seam]),
        None => (seg(format!(" {icon} Every endpoint  "), C::White), vec![seg(" ▌", here), seg("▐ ", there)]),
    };
    let mut row = vec![name, seg(controller.worktree_name(&controller.root), here)];
    row.extend(seam);
    row.push(seg(run.there.name.clone(), there));
    row
}

/// How far it is, as a bar while it goes on.
fn progress(ui: &Ui, run: &Run, width: usize) -> Vec<Seg> {
    let (done, all) = (run.now.finished(), run.now.rows.len());
    let seconds = run.now.elapsed.as_secs_f64();
    match run.now.ending {
        None => {
            let (share, cells) = (done as f64 / all.max(1) as f64, BAR_CELLS.min(width / 3));
            let bar = nerv::gauge(ui, share, cells).unwrap_or_else(|| eighths(share, cells));
            vec![
                seg(format!(" {} ", spinner(ui)), C::Cyan),
                seg(bar, C::Cyan),
                seg(format!(" {done} of {}", endpoints(all)), C::Gray),
            ]
        }
        Some(Ending::Complete) => {
            vec![seg(format!(" {} compared in {seconds:.1} s{}", endpoints(all), age(ui, run)), C::DarkGray)]
        }
        Some(Ending::Stopped) => {
            vec![seg(format!(" stopped: {done} of {} compared{}", endpoints(all), age(ui, run)), C::Yellow)]
        }
    }
}

/// How long ago that was, once it's a while: the code may have changed since.
fn age(ui: &Ui, run: &Run) -> String {
    let since = run.landed.iter().flatten().max().map(|last| ui.now.saturating_duration_since(*last));
    let old = since.filter(|since| *since >= OLD);
    old.map_or_else(String::new, |old| format!(", {} ago", format_age(old.as_secs_f64())))
}

/// What the list doesn't show by itself: apps left out, answers that say little, and what the data may explain.
fn notes(controller: &Controller, run: &Run) -> Vec<String> {
    let mut said: Vec<String> = run
        .every
        .left_out
        .iter()
        .map(|(app, why)| format!("{}'s endpoints aren't compared: {why}", app_name(controller, app)))
        .collect();
    if run.count(Rank::Refused) > 0 {
        let sent = run.now.rows.iter().any(|row| signed_headers(&row.target.headers));
        said.push(if sent {
            "some refused who's asking: only those last sent from the spec tab go with its Authorization header".into()
        } else {
            "some refused who's asking: the app's log keeps no Authorization header, so none was sent".into()
        });
    }
    if run.there.shared_database.is_none() && run.count(Rank::Differs) + run.count(Rank::Status) > 0 {
        said.push("they may not use the same database: other data shows as differences too".into());
    }
    said
}

/// The cells each part of a line has.
struct Columns {
    wide: bool,
    path: usize,
    app: usize,
    answer: usize,
    what: usize,
}

impl Columns {
    fn of(width: usize) -> Self {
        let wide = width >= WIDE;
        let (app, answer) = if wide { (APP_CELLS + 2, ANSWER_CELLS) } else { (0, STATUS_CELLS) };
        let left = width.saturating_sub(MARK_CELLS + app + 2 * answer);
        let path = left * PATH_SHARE / 100;
        Self { wide, path, app, answer, what: left - path }
    }

    fn head(&self, controller: &Controller, run: &Run) -> Vec<Seg> {
        let mut row = vec![seg(format!("{:MARK_CELLS$}{}", "", pad("ENDPOINT", self.path)), C::DarkCyan)];
        if self.wide {
            row.push(seg(pad("APP", self.app), C::DarkCyan));
        }
        let here = controller.worktree_name(&controller.root);
        for (name, root) in [(&here, &controller.root), (&run.there.name, &run.there.root)] {
            row.push(seg(pad(&cut(name, self.answer - 1), self.answer), worktrees::color(root)));
        }
        row
    }

    /// The method and endpoint, and its app when there's room.
    fn named(&self, controller: &Controller, run: &Run, item: Item, color: C) -> Vec<Seg> {
        let request = run.request(item);
        // A GET is what every line is until the other methods', which name theirs.
        let method = if matches!(item, Item::Other(_)) { format!("{} ", request.method) } else { String::new() };
        let cells = self.path.saturating_sub(method.width() + 1);
        let mut row = vec![seg(pad(&format!("{method}{}", ending(&request.endpoint, cells)), self.path), color)];
        if self.wide {
            let name = cut(&app_name(controller, &request.app), self.app - 2);
            row.push(seg(pad(&name, self.app), C::DarkGray));
        }
        row
    }

    /// Both answers' status and time.
    fn answered(&self, row: &Row) -> Vec<Seg> {
        let State::Done(Answers { statuses, ms, .. }) = &row.state else {
            let here = if let State::Failed(failure) = &row.state { failure.here } else { None };
            let (mine, theirs) = match here {
                Some(status) => (seg(pad(&status.to_string(), self.answer), status_color(status)), C::Red),
                None => (seg(pad("—", self.answer), C::Red), C::DarkGray),
            };
            return vec![mine, seg(pad("—", self.answer), theirs)];
        };
        let slow = slower(row);
        let side = |status: u16, ms: f64, which: Side| {
            let color = if slow == Some(which) { C::Yellow } else { C::DarkGray };
            let mut answer = vec![seg(pad(&status.to_string(), STATUS_CELLS), status_color(status))];
            if self.wide {
                answer.push(seg(pad(&took(ms), self.answer - STATUS_CELLS), color));
            }
            answer
        };
        [side(statuses.0, ms.0, Side::Here), side(statuses.1, ms.1, Side::There)].concat()
    }
}

/// A line's mark, and its colour once it's settled.
pub fn look(rank: Option<Rank>) -> (&'static str, C) {
    match rank {
        Some(Rank::Status | Rank::Failed) => ("✗", C::Red),
        Some(Rank::Differs) => ("~", C::Yellow),
        Some(Rank::Slower) => ("▲", C::Yellow),
        Some(Rank::Faster) => ("▼", C::Cyan),
        Some(Rank::Unsure | Rank::Refused) => ("?", C::Gray),
        _ => ("✓", C::Green),
    }
}

/// The list's lines, and which one is picked.
fn lines(
    ui: &Ui,
    controller: &Controller,
    (run, items, picked): (&Run, &[Item], Option<usize>),
    columns: &Columns,
    width: usize,
) -> (Vec<Vec<Seg>>, Option<usize>) {
    let mut out = Vec::new();
    let mut at = None;
    let compared = items.iter().filter(|item| matches!(item, Item::Compared(_))).count();
    let skipped = items.len() - run.every.skipped.len();
    out.extend(nothing(run, compared));
    for (index, item) in items.iter().enumerate() {
        if index == skipped {
            out.push(section("Not compared"));
        } else if index == compared {
            out.push(section("Other methods may change data: Enter asks, then compares that one"));
        }
        let line = match item {
            Item::Compared(place) => {
                let ((mark, color), row) = (look(run.row(*place).rank()), run.row(*place));
                let landed = run.landed[*place];
                let lit = into(ui, landed, LIT).is_some();
                let nudge = into(ui, landed, NUDGE).filter(|_| row.rank() <= Some(Rank::Differs));
                let aside = nudge.map_or(0, |through| ((through * PI).sin() * NUDGE_CELLS).round() as usize);
                let mut line = vec![seg(format!("{:aside$} {mark} ", ""), if lit { C::White } else { color })];
                line.extend(columns.named(controller, run, *item, C::White));
                line.extend(columns.answered(row));
                let what = cut(&said(row, &run.there.name), columns.what.saturating_sub(1));
                line.push(seg(what, if lit { C::White } else { color }));
                line
            }
            Item::Other(_) => {
                let mut line = vec![seg("   ", C::DarkGray)];
                line.extend(columns.named(controller, run, *item, C::Gray));
                line
            }
            Item::Skipped(place) => {
                let mut line = vec![seg("   ", C::DarkGray)];
                line.extend(columns.named(controller, run, *item, C::DarkGray));
                line.push(seg(run.every.skipped[*place].1.said(), C::DarkGray));
                line
            }
        };
        if picked == Some(index) {
            at = Some(out.len());
        }
        let line = aim(line, Target::Item(index));
        out.push(if picked == Some(index) { focus_row(line, width) } else { line });
    }
    (out, at)
}

fn section(text: &str) -> Vec<Seg> {
    vec![seg(format!(" ─ {text}"), C::DarkCyan)]
}

/// What stands where no endpoint that differs is listed, and that some answer the same.
fn nothing(run: &Run, compared: usize) -> Option<Vec<Seg>> {
    let same = run.count(Rank::Same);
    if compared > 0 || run.now.ending.is_none() {
        return None;
    }
    let text = match (same, run.now.ending) {
        (0, _) => " ─ None was compared".to_string(),
        (1, _) => " ✓ The only endpoint compared answers the same".to_string(),
        (_, Some(Ending::Stopped)) => format!(" ✓ The {} compared answer the same", endpoints(same)),
        _ => format!(" ✓ All {} answer the same", endpoints(same)),
    };
    Some(vec![seg(text, if same > 0 { C::Green } else { C::DarkGray })])
}

/// The picked line in full: the request it's compared by, and what's said of it.
fn in_full(run: &Run, item: Item, width: usize) -> Vec<Vec<Seg>> {
    let request = run.request(item);
    let said = match item {
        Item::Compared(place) => said(run.row(place), &run.there.name),
        Item::Other(_) => "not sent yet".into(),
        Item::Skipped(place) => format!("not compared: it's {}", run.every.skipped[place].1.said()),
    };
    let line = [seg(format!(" {} {}", request.method, request.path), C::White), seg(format!("   {said}"), C::Gray)];
    let mut rows = vec![vec![seg("─".repeat(width), C::DarkGray)]];
    rows.extend(seg::wrap(&line, width.saturating_sub(1), 1, FOOT_ROWS - 1));
    rows
}
