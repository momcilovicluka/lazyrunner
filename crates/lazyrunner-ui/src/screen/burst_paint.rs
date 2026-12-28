//! How a burst is drawn (#121): its form and its questions as boxes over the requests; while it runs, a lane for the
//! requests in flight - out to the app, waiting there, back in their answers' colours - over a histogram of the
//! answers' times with the percentiles marked, and the app's CPU, memory and thread pool; once it's over the verdict
//! takes the lanes' place: a glow when it's faster, a shake when it's slower, nothing when it's the same.

use std::time::{Duration, Instant};

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::burst::{Length, Settings};
use lazyrunner_core::run::burst_figures::{Bucket, Ending, Figures, Outcome};
use lazyrunner_core::run::burst_summary::{Change, Measure, Summary, Verdict};
use lazyrunner_core::run::controller::compare::There;
use unicode_width::UnicodeWidthStr;

use super::burst::{FIELDS, Field, Form, Over, Run, Stage, View, asked_for, verdict_line};
use super::burst_motion::MARKS;
use super::columns::{fit, spinner};
use super::icons::{self, Icon};
use super::jobs_motion::into;
use super::magi::screens::{burst as nerv, burst_chart};
use super::mouse::Target;
use super::requests::{ms, status_color};
use super::seg::{self, Seg, aim, cells, on, pad, seg};
use super::theme::C;
use super::{Overlay, Ui, compare, compare_paint, viewbar};

const STAMP: Duration = Duration::from_millis(150);
const GLOW: Duration = Duration::from_millis(450);
const SHAKE: Duration = Duration::from_millis(300);
const SHAKE_CELLS: f64 = 2.0;
const SHAKE_SWINGS: f64 = 3.0;
/// The dots in flight when it's stopped dissolve in this long.
const DISSOLVE: Duration = Duration::from_millis(120);
/// A request that has waited this long at the app is a slow one.
const SLOW: Duration = Duration::from_millis(500);
const BOX_INNER: usize = 66;
const LABEL_CELLS: usize = 14;
/// The rows for the lanes, then for the verdict, and the histogram's: at most, and the fewest it's drawn in.
const STAGE_MOST: usize = 10;
const BARS_MOST: usize = 10;
const BARS_LEAST: usize = 2;
/// Of the rows left for both, the stage's share in hundredths.
const STAGE_SHARE: usize = 50;
/// A bar's cells at most, and the fewest bars: a histogram of one bar says nothing.
const BAR_CELLS: usize = 9;
const BARS_SHOWN: usize = 8;
/// The rows under the bars: the axis, the markers, and the app's load.
const UNDER: usize = 3;
/// The bars' rows the verdict leaves when it can.
const BARS_KEPT: usize = 3;
/// With fewer rows than this only the verdict and the figures fit.
const TIGHT_ROWS: usize = 9;
/// The cells of a measure beside another one.
const MEASURE_CELLS: usize = 50;
const LEVELS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
const MARKERS: [(&str, C); MARKS] = [("p50", C::Green), ("p95", C::Yellow), ("p99", C::Red)];
const DOT: &str = "•";
const WAITING: &str = "●";
const FADED: &str = "·";
const FORM_FOOTER: &str = "↑ ↓ · Space count or time · Enter start · Esc back";
const RUNNING_HINT: &str = " Esc stops it · h back to the requests, it goes on · H close";
const OVER_HINT: &str = " . again · b another · m baseline · C another worktree's app · y copy · Esc back";

pub fn rows(ui: &mut Ui, controller: &Controller, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(Overlay::Burst(mut view)) = ui.overlay.take() else { return Vec::new() };
    let out = if matches!(view.stage, Stage::Watching) {
        let moving = super::stack::moving(ui);
        match ui.burst.run.take() {
            Some(mut run) => {
                super::burst::refresh(&mut run);
                run.motion.step(&run.figures, ui.now, moving);
                let out = watching(ui, controller, &run, (width, rows));
                ui.burst.run = Some(run);
                out
            }
            None => Vec::new(),
        }
    } else {
        ui.overlay = Some(Overlay::Requests(std::mem::take(&mut view.back)));
        let mut under = super::requests::rows(ui, controller, width, rows);
        under.iter_mut().flatten().for_each(|seg| seg.target = None);
        if let Some(Overlay::Requests(back)) = ui.overlay.take() {
            view.back = back;
        }
        compare_paint::over(under, question(ui, controller, &view, width, rows))
    };
    ui.overlay = Some(Overlay::Burst(view));
    out.into_iter().map(|row| aim(fit(row, width), Target::Box)).collect()
}

/// Whether it moves this frame.
pub fn animating(ui: &Ui) -> bool {
    if !matches!(&ui.overlay, Some(Overlay::Burst(view)) if matches!(view.stage, Stage::Watching)) {
        return false;
    }
    let Some(run) = &ui.burst.run else { return false };
    match &run.over {
        None => super::stack::moving(ui),
        Some(over) => super::stack::moving(ui) && (into(ui, Some(over.at), GLOW).is_some() || run.motion.settling()),
    }
}

/// The form, which worktree, or whether to send what changes data that often.
fn question(ui: &Ui, controller: &Controller, view: &View, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    let title = icons::titled(ui.nerd, Icon::Burst, &format!("Burst {} {}", view.request.method, view.request.path));
    match &view.stage {
        Stage::Form(form) => {
            let lines = form_rows(view, form, super::overlays::box_inner(width, BOX_INNER));
            super::overlays::boxed(&title, lines, FORM_FOOTER, width, rows, BOX_INNER)
        }
        Stage::Picking(others, at) => {
            compare_paint::which((ui.nerd, Icon::Burst), compare_paint::running(others, &view.app), *at, (width, rows))
        }
        Stage::Asking(settings, there) => {
            let inner = super::overlays::box_inner(width, BOX_INNER);
            let lines = asking(controller, view, settings, there.as_ref(), inner);
            super::overlays::boxed_in(C::Yellow, &title, lines, "", width, rows, BOX_INNER)
        }
        Stage::Watching => Vec::new(),
    }
}

fn form_rows(view: &View, form: &Form, inner: usize) -> Vec<Vec<Seg>> {
    let mut lines: Vec<Vec<Seg>> = FIELDS.iter().enumerate().map(|(at, field)| field_row(form, at, *field)).collect();
    lines.push(Vec::new());
    let mut said = Vec::new();
    said.extend(compare::remembered(&view.asked).map(|with| seg(format!(" It goes {with}."), C::Gray)));
    said.extend(compare::missing(&view.request, &view.asked).map(|text| seg(format!(" ▲ {text}"), C::Yellow)));
    said.push(match &form.error {
        Some(why) => seg(format!(" ✗ {why}"), C::Red),
        None => seg(format!(" Only to {} on this machine.", view.app), C::DarkGray),
    });
    lines.extend(said.into_iter().flat_map(|text| seg::wrap(&[text], inner, 1, 2)));
    lines
}

fn field_row(form: &Form, at: usize, field: Field) -> Vec<Seg> {
    let picked = form.at == at;
    let (label, after) = match field {
        Field::Length if form.by_time => ("For", " seconds"),
        Field::Length => ("How many", " requests"),
        Field::AtOnce => ("At once", ""),
        Field::RampUp => ("Ramp-up", " seconds"),
    };
    let mut row = vec![
        seg(if picked { " ▸ " } else { "   " }, C::Cyan),
        seg(pad(label, LABEL_CELLS), if picked { C::White } else { C::Gray }),
        seg(form.field(field).to_string(), if picked { C::Cyan } else { C::White }),
    ];
    row.extend(picked.then(|| seg("▏", C::Cyan)));
    row.push(seg(after, C::DarkGray));
    row
}

/// The question names how often it's sent: `Send POST /api/orders 200 times?`
fn asking(
    controller: &Controller,
    view: &View,
    settings: &Settings,
    there: Option<&There>,
    inner: usize,
) -> Vec<Vec<Seg>> {
    let often = match settings.length {
        Length::Requests(count) => format!("{count} times"),
        Length::Seconds(time) => format!("for {} s, as often as it answers", time.as_secs_f64()),
    };
    let to = there.map_or_else(|| controller.worktree_name(&controller.root), |there| there.name.clone());
    let what = format!("Send {} {} in {to} {often}?", view.request.method, view.request.path);
    let mut said = vec![(what, C::White), ("It changes data: each one repeats what the request did.".into(), C::Gray)];
    if let Some(database) = there.and_then(|there| there.shared_database.as_ref()) {
        said.push((format!("Both worktrees write to {database}."), C::Yellow));
    }
    said.extend(compare::remembered(&view.asked).map(|with| (format!("It goes {with}."), C::Gray)));
    said.extend(
        compare::missing(&view.request, &view.asked)
            .map(|text| (format!("{}{}.", text[..1].to_uppercase(), &text[1..]), C::Yellow)),
    );
    let mut lines: Vec<Vec<Seg>> =
        said.into_iter().flat_map(|(text, color)| seg::wrap(&[seg(text, color)], inner, 0, 2)).collect();
    let mut keys = seg::keycaps("y", C::Black, C::Yellow);
    keys.push(seg(" sends them   ", C::DarkGray));
    keys.extend(seg::keycaps("n", C::White, C::DarkGray));
    keys.push(seg(" / Enter / Esc no", C::DarkGray));
    lines.extend([Vec::new(), keys]);
    lines
}

fn watching(ui: &Ui, controller: &Controller, run: &Run, (width, rows): (usize, usize)) -> Vec<Vec<Seg>> {
    if rows < TIGHT_ROWS {
        return tight(ui, run, (width, rows));
    }
    let mut out = vec![title(ui, run)];
    out.extend(viewbar::keys(if run.over.is_some() { OVER_HINT } else { RUNNING_HINT }, width));
    out.extend(nerv::tiles(ui, &run.figures, (width, rows)).unwrap_or_else(|| vec![figures_row(&run.figures)]));
    out.push(answers_row(&run.figures));
    out.extend(notes(run).into_iter().map(|text| vec![seg(format!(" ▲ {text}"), C::Yellow)]));
    let left = rows.saturating_sub(out.len() + UNDER);
    let share = (left * STAGE_SHARE / 100).min(STAGE_MOST);
    let chart = if left > BARS_KEPT { nerv::chart_cells(ui, run.over.as_ref(), width) } else { width };
    let mut shown = match &run.over {
        Some(over) if into(ui, stopped_at(over), DISSOLVE).is_none() => {
            let room = if left > BARS_KEPT { left - BARS_KEPT } else { left };
            verdict_rows(ui, run, over, (width, room), chart < width)
        }
        _ => lanes(ui, run, share, width),
    };
    let stage = shown.len().max(share);
    let bars = (left - stage).min(BARS_MOST);
    shown.resize(stage, Vec::new());
    out.extend(shown);
    if bars >= BARS_LEAST {
        let drawn = histogram(ui, run, bars, chart);
        out.extend(match run.over.as_ref().filter(|_| chart < width) {
            Some(over) => nerv::plated(ui, drawn, over, run.there.is_some()),
            None => drawn,
        });
    }
    out.push(load_row(controller, run));
    out.truncate(rows);
    out
}

/// On a screen of a few rows: the verdict and the figures.
fn tight(ui: &Ui, run: &Run, (width, rows): (usize, usize)) -> Vec<Vec<Seg>> {
    let mut out = vec![title(ui, run)];
    out.extend(run.over.iter().flat_map(|over| verdict_rows(ui, run, over, (width, 1), false)));
    out.extend([figures_row(&run.figures), answers_row(&run.figures)]);
    out.extend(viewbar::keys(if run.over.is_some() { OVER_HINT } else { RUNNING_HINT }, width));
    out.truncate(rows);
    out
}

/// When it was stopped: the dots it had in flight dissolve then.
fn stopped_at(over: &Over) -> Option<Instant> {
    (over.summary.ending == Ending::Stopped).then_some(over.at)
}

fn title(ui: &Ui, run: &Run) -> Vec<Seg> {
    let icon = icons::icon(ui.nerd, Icon::Burst);
    let mut row = vec![
        nerv::name(ui).unwrap_or_else(|| seg(format!(" {icon} Burst  "), C::White)),
        seg(run.what(), C::White),
        seg(format!(" · {}", run.app), C::DarkGray),
    ];
    if let Some((there, _)) = &run.there {
        row.push(seg(format!(" in {}", there.name), super::worktrees::color(&there.root)));
    }
    row.push(seg(format!("   {}   ", asked_for(&run.settings)), C::Gray));
    row.push(match &run.over {
        None => seg(format!("{} {:.1} s", spinner(ui), run.figures.elapsed.as_secs_f64()), C::Cyan),
        Some(over) => {
            seg(format!("{} in {:.1} s", ending(over.summary.ending), over.summary.elapsed_ms / 1000.0), C::Gray)
        }
    });
    row.extend(run.over.as_ref().filter(|over| over.marked).map(|_| seg("  ★ baseline", C::Yellow)));
    row
}

/// How it ended, in words.
pub fn ending(ending: Ending) -> &'static str {
    match ending {
        Ending::Complete => "done",
        Ending::Stopped => "stopped",
        Ending::TimeLimit => "ended by the 60 s limit",
        Ending::RequestLimit => "ended by the 10 000 requests limit",
    }
}

/// `127 of 200 · 10 in flight · 412/s   p50 12 ms · p95 34 ms · p99 51 ms · max 80 ms`.
fn figures_row(figures: &Figures) -> Vec<Seg> {
    let mut row = vec![seg(format!(" {} answered", figures.done), C::White)];
    if figures.ending.is_none() {
        row.push(seg(format!(" · {} in flight", figures.in_flight), C::Gray));
    } else if figures.given_up > 0 {
        row.push(seg(format!(" · {} given up", figures.given_up), C::Gray));
    }
    let rate = if figures.ending.is_none() { figures.recent_rate } else { figures.rate };
    row.push(seg(format!(" · {rate:.0}/s"), C::Cyan));
    let Some(latency) = figures.latency else { return row };
    let shown = [latency.p50, latency.p95, latency.p99].into_iter().zip(MARKERS);
    for (time, (name, color)) in shown {
        row.extend([seg(format!("   {name} "), color), seg(format!("{} ms", ms(time)), C::White)]);
    }
    row.push(seg(format!("   max {} ms", ms(latency.max)), C::Gray));
    row
}

/// The answers by status, and the requests without one by why.
fn answers_row(figures: &Figures) -> Vec<Seg> {
    let mut row = vec![seg(" ", C::Gray)];
    for (status, count) in &figures.statuses {
        row.extend([seg(format!("{status}"), status_color(*status)), seg(format!(" ×{count}   "), C::Gray)]);
    }
    for (failure, count) in &figures.failures {
        row.extend([seg(failure.title(), C::Red), seg(format!(" ×{count}   "), C::Gray)]);
    }
    row
}

/// What the figures don't say by themselves.
fn notes(run: &Run) -> Vec<String> {
    const REFUSED: [u16; 2] = [401, 403];
    let figures = &run.figures;
    let refused: usize = REFUSED.iter().filter_map(|status| figures.statuses.get(status)).sum();
    let mut said = Vec::new();
    if refused > 0 && refused < figures.done {
        said.push(format!("{refused} answers refused who's asking: its sign-in may have ended meanwhile"));
    } else if refused > 0 {
        said.push(match compare::signed(&run.asked) {
            true => "every answer refused who the spec tab last said is asking".into(),
            false => "every answer refused it: the app's log keeps no Authorization header, so none was sent".into(),
        });
    }
    said.extend(figures.first_failure.as_ref().map(|why| format!("no answer: {why}")));
    said
}

/// The lanes: lazyrunner on the left, the app on the right, and every request in flight between them.
fn lanes(ui: &Ui, run: &Run, rows: usize, width: usize) -> Vec<Vec<Seg>> {
    let flying = &run.figures.lanes;
    if rows == 0 || flying.is_empty() || !super::stack::moving(ui) {
        return Vec::new();
    }
    let shown = flying.len().min(rows);
    let room = width.saturating_sub(run.app.width() + 6);
    let mut grid: Vec<Vec<Option<(&str, C)>>> = vec![vec![None; room]; shown];
    let gone = run.over.as_ref().and_then(|over| into(ui, Some(over.at), DISSOLVE));
    let now = run.over.as_ref().map_or(ui.now, |over| over.at);
    let shot = nerv::shot(ui).unwrap_or(DOT);
    for (at, lane) in flying.iter().enumerate() {
        for dot in run.motion.dots(at, lane, now) {
            let place = (dot.at * room.saturating_sub(1) as f64).round() as usize;
            let (glyph, color) = match (&dot.answer, gone) {
                (_, Some(through)) if through > 0.5 => (FADED, C::DarkGray),
                (Some(answer), _) => (shot, answer_color(answer)),
                (None, _) if dot.waited >= SLOW => (WAITING, C::Yellow),
                (None, _) => (shot, C::White),
            };
            for cell in nerv::trail(ui, &dot, (place, room)) {
                grid[at % shown][cell].get_or_insert((nerv::TRAIL, color));
            }
            if let Some(cell) = grid[at % shown].get_mut(place) {
                *cell = Some((glyph, color));
            }
        }
    }
    let ([left, right], app) =
        nerv::walls(ui, &run.app).unwrap_or_else(|| ([seg(" ▌", C::Cyan), seg("▐ ", C::Magenta)], run.app.clone()));
    let row = |(at, cells): (usize, Vec<Option<(&str, C)>>)| {
        let mut row = vec![left.clone()];
        row.extend(
            cells.into_iter().map(|cell| cell.map_or_else(|| seg(" ", C::Gray), |(dot, color)| seg(dot, color))),
        );
        row.push(right.clone());
        row.extend((at == shown / 2).then(|| seg(app.clone(), C::White)));
        row
    };
    grid.into_iter().enumerate().map(row).collect()
}

fn answer_color(answer: &Outcome) -> C {
    match answer {
        Outcome::Answered(status) => status_color(*status),
        Outcome::Failed(..) => C::Red,
    }
}

/// The verdict, what changed measure by measure, and how it did against the other one it's compared with.
///
/// With too few `rows` the measures give way first. `plated`: NERV's plate says the verdict's word elsewhere.
fn verdict_rows(ui: &Ui, run: &Run, over: &Over, (width, rows): (usize, usize), plated: bool) -> Vec<Vec<Seg>> {
    let there = run.there.as_ref().map(|(there, _)| there.name.as_str());
    let (head, changes): (Vec<Seg>, Vec<Vec<Seg>>) = match over.against.first() {
        None => (vec![seg(format!(" {}", alone(&over.summary, there.is_some())), C::Gray)], Vec::new()),
        Some((name, comparison)) => {
            let line = verdict_line(name, comparison, there.is_some());
            let changes = comparison.changes.iter().filter(|change| change.measure != Measure::P95);
            let changes: Vec<Vec<Seg>> = changes.map(change_row).collect();
            let head = nerv::verdict_line(ui, &line, comparison, plated)
                .unwrap_or_else(|| stamped(ui, over.at, (&line, comparison.verdict), width));
            (head, side_by_side(changes, width))
        }
    };
    let whose = there.filter(|_| !changes.is_empty()).map(|there| vec![seg(format!("   {there} → here"), C::DarkGray)]);
    let measures: Vec<Vec<Seg>> = whose.into_iter().chain(changes).collect();
    let others: Vec<Vec<Seg>> = over
        .against
        .iter()
        .skip(1)
        .map(|(name, other)| vec![seg(format!(" {}", verdict_line(name, other, there.is_some())), C::DarkGray)])
        .collect();
    let fixed = 1 + others.len();
    let gap = usize::from(rows > fixed + measures.len());
    let mut out = vec![Vec::new(); gap];
    out.push(head);
    out.extend(measures.into_iter().take(rows.saturating_sub(fixed + gap)));
    out.extend(others);
    out.truncate(rows);
    out
}

/// Why there's nothing it's compared with.
fn alone(summary: &Summary, there: bool) -> &'static str {
    match summary.ending {
        Ending::Stopped => "Stopped: it isn't kept, nor compared with.",
        _ if summary.latency.is_none() => "Nothing answered, so there's nothing to compare.",
        _ if there => "This worktree's own burst was stopped or got no answer, so there's nothing to compare it with.",
        _ => "The first burst of this endpoint here: the next one is compared with it.",
    }
}

/// The verdict stamped in: wide, then in place; a cyan glow when it's faster, a shake when it's slower.
fn stamped(ui: &Ui, at: Instant, (line, verdict): (&str, Option<Verdict>), width: usize) -> Vec<Seg> {
    let color = match verdict {
        Some(Verdict::Better) => C::Cyan,
        Some(Verdict::Worse) => C::Red,
        _ => C::Green,
    };
    let wide = if into(ui, Some(at), STAMP).is_some() { "   " } else { " " };
    let row = vec![seg(" ", C::Gray), on(format!("{wide}{line}{wide}"), C::Black, color)];
    match verdict {
        Some(Verdict::Better) => match into(ui, Some(at), GLOW) {
            Some(through) => {
                let reach = seg::width(&row);
                let glow = ((1.0 - through) * (width.saturating_sub(reach)) as f64 / 4.0) as usize;
                [row, vec![on(" ".repeat(glow), C::Black, C::DarkCyan)]].concat()
            }
            None => row,
        },
        Some(Verdict::Worse) => match into(ui, Some(at), SHAKE) {
            Some(through) => {
                let swing = (through * SHAKE_SWINGS * std::f64::consts::TAU).sin() * SHAKE_CELLS * (1.0 - through);
                match swing.round() as isize {
                    left if left < 0 => cells(&row, left.unsigned_abs(), usize::MAX),
                    right => [vec![seg(" ".repeat(right.unsigned_abs()), C::Gray)], row].concat(),
                }
            }
            None => row,
        },
        _ => row,
    }
}

fn change_row(change: &Change) -> Vec<Seg> {
    let color = match change.verdict {
        Verdict::Better => C::Cyan,
        Verdict::Worse => C::Red,
        Verdict::Same => C::DarkGray,
    };
    let share = match change.percent {
        Some(percent) if change.verdict != Verdict::Same => format!("{percent:+.0}%"),
        _ => String::new(),
    };
    vec![
        seg(format!("   {}", pad(change.measure.title(), LABEL_CELLS)), C::Gray),
        seg(format!("{:>9} → {:<9}", figure(change.before), figure(change.after)), C::White),
        seg(share, color),
    ]
}

/// The measures two to a row when there's room, down the left and then the right.
fn side_by_side(measures: Vec<Vec<Seg>>, width: usize) -> Vec<Vec<Seg>> {
    if width < 2 * MEASURE_CELLS {
        return measures;
    }
    let (left, right) = measures.split_at(measures.len().div_ceil(2));
    let beside = |(at, row): (usize, &Vec<Seg>)| match right.get(at) {
        Some(other) => {
            let gap = seg(" ".repeat(MEASURE_CELLS.saturating_sub(seg::width(row))), C::Gray);
            [row.clone(), vec![gap], other.clone()].concat()
        }
        None => row.clone(),
    };
    left.iter().enumerate().map(beside).collect()
}

/// A figure: to a tenth when it's small.
fn figure(value: f64) -> String {
    if value < 10.0 && value.fract() != 0.0 { format!("{value:.1}") } else { format!("{value:.0}") }
}

/// The answers by how long they took: the bars, the times under them, and where p50, p95 and p99 are.
fn histogram(ui: &Ui, run: &Run, rows: usize, width: usize) -> Vec<Vec<Seg>> {
    let buckets = &run.figures.histogram;
    let used = |bar: &(usize, &Bucket)| bar.1.count > 0;
    let first = buckets.iter().enumerate().find(used).map_or(0, |(at, _)| at);
    let last = buckets.iter().enumerate().rev().find(used).map_or(first, |(at, _)| at);
    let shown = (last + 1 - first).max(BARS_SHOWN).min(buckets.len());
    let first = first.min(buckets.len() - shown);
    let cell = (width.saturating_sub(2) / shown).clamp(1, BAR_CELLS);
    let axis = axis(&buckets[first..first + shown], cell);
    let scale = burst_chart::Scale { first, shown, cell };
    if let Some(chart) = burst_chart::drawn(ui, &run.motion, scale, rows) {
        return [chart, vec![axis]].concat();
    }
    let mut out: Vec<Vec<Seg>> = (0..rows)
        .rev()
        .map(|row| {
            let mut line = vec![seg(" ", C::Gray)];
            for bar in &run.motion.bars[first..first + shown] {
                let filled = (bar.at.clamp(0.0, 1.0) * (rows * 8) as f64).ceil() as usize;
                let level = LEVELS[filled.saturating_sub(row * 8).min(8)];
                line.push(seg(level.repeat(cell.saturating_sub(1).max(1)), C::Cyan));
                line.extend((cell > 1).then(|| seg(" ", C::Gray)));
            }
            line
        })
        .collect();
    out.push(axis);
    out.push(markers(run, first, cell));
    out
}

/// The time each bar goes up to, under it.
fn axis(buckets: &[Bucket], cell: usize) -> Vec<Seg> {
    let mut axis = vec![seg(" ", C::Gray)];
    for bucket in buckets {
        let label = bucket.to.map_or_else(
            || "more".to_string(),
            |to| if to < 1000.0 { ms_label(to) } else { format!("{}s", to / 1000.0) },
        );
        let text = if label.width() < cell { format!("{label:>room$} ", room = cell - 1) } else { " ".repeat(cell) };
        axis.push(seg(text, C::DarkGray));
    }
    axis.push(seg("ms", C::DarkGray));
    axis
}

fn ms_label(ms: f64) -> String {
    format!("{ms}")
}

/// `▲p50` under the bar it's in, each after the one before it.
fn markers(run: &Run, first: usize, cell: usize) -> Vec<Seg> {
    let Some(marks) = &run.motion.marks else { return Vec::new() };
    let mut row = Vec::new();
    let mut at = 0;
    for (mark, (name, color)) in marks.iter().zip(MARKERS) {
        let place = 1 + ((mark.at - first as f64).max(0.0) * cell as f64 + (cell / 2) as f64) as usize;
        row.push(seg(" ".repeat(place.saturating_sub(at)), C::Gray));
        row.push(seg(format!("▲{name} "), color));
        at = at.max(place) + name.len() + 2;
    }
    row
}

/// The app meanwhile: its CPU, memory and, when it's read, its thread pool.
fn load_row(controller: &Controller, run: &Run) -> Vec<Seg> {
    if run.there.is_some() {
        return vec![seg(" its CPU and memory aren't measured in another worktree", C::DarkGray)];
    }
    let mut row = vec![seg(format!(" {}", run.app), C::Gray)];
    if let Some(load) = run.over.as_ref().and_then(|over| over.summary.load) {
        row.push(seg(format!("  CPU {:.0}%, {:.0}% at most", load.cpu, load.cpu_max), C::White));
        row.push(seg(format!("  memory {:.0} MB", load.memory_max), C::White));
        return row;
    }
    if run.over.is_some() {
        row.push(seg("  its CPU and memory weren't measured: they're read every 2 s", C::DarkGray));
        return row;
    }
    if let Some((cpu, memory)) = controller.load_of(&run.request.app) {
        row.push(seg(format!("  CPU {cpu:.0}%  memory {memory:.0} MB"), C::White));
    }
    if let Some(runtime) = controller.runtime_now(&run.request.app) {
        row.push(seg(format!("  threads {:.0}  queue {:.0}", runtime.threads, runtime.queue), C::White));
    }
    row
}

/// The burst as text, for the clipboard.
pub fn as_text(run: &Run, over: &Over) -> String {
    let summary = &over.summary;
    let to = run.there.as_ref().map_or(String::new(), |(there, _)| format!(" in {}", there.name));
    let mut lines = vec![
        format!("{} ({}){to}: {}, {}", run.what(), run.app, asked_for(&run.settings), ending(summary.ending)),
        format!("{} answered, {} errors, {:.0} answers/s", summary.done, summary.errors, summary.rate),
    ];
    lines.extend(summary.latency.map(|latency| {
        let [p50, p95, p99, max] = [latency.p50, latency.p95, latency.p99, latency.max].map(ms);
        format!("p50 {p50} ms, p95 {p95} ms, p99 {p99} ms, max {max} ms")
    }));
    let here = run.there.is_some();
    lines.extend(over.against.iter().map(|(name, comparison)| verdict_line(name, comparison, here)));
    lines.join("\n")
}
