//! How a suite's comparison is drawn (#118): while it runs what each worktree's run is doing, then both runs' counts
//! over the tests that differ - those that pass in one and fail in the other first, then those only one has, then
//! those whose time changed. A failing test's mark turns from ✓ to ✗ as the list comes on screen, each row a moment
//! after the one above; with reduced motion it's all there at once. `Enter` puts the picked test's two results side by
//! side, this worktree's on the left of a seam in both worktrees' colours. With few rows the headings, the blank lines
//! and what's said twice give way to the tests.

use std::time::{Duration, Instant};

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::compare_all::Side;
use lazyrunner_core::run::compare_suites::{Counts, SuiteComparison};
use lazyrunner_core::run::controller::compare_suites::SuiteThere;
use lazyrunner_core::run::suite_there::Doing;
use lazyrunner_core::run::suites::Outcome;
use unicode_width::UnicodeWidthStr;

use super::columns::{chunk, fit, spinner};
use super::compare_suites::{Ending, Has, Listed, Run, Stage, View, listed, verdict};
use super::icons::{self, Icon};
use super::jobs_motion::into;
use super::magi::screens::{phase, phase_pair as nerv};
use super::mouse::Target;
use super::seg::{self, Seg, aim, eighths, ellipsis, focus_row, seg};
use super::suites::end_of;
use super::theme::C;
use super::{Overlay, Ui, compare_paint, viewbar, worktrees};

/// A failing test's mark turns through these, all of them within `SPIN`; each row starts `APART` after the one above
/// it, the last within `CASCADE`.
const TURNS: [&str; 4] = ["◐", "◓", "◑", "◒"];
const SPIN: Duration = Duration::from_millis(160);
const APART: Duration = Duration::from_millis(20);
const CASCADE: Duration = Duration::from_millis(240);
const SEAM: [&str; 2] = ["▌", "▐"];
const SEAM_CELLS: usize = 2;
const NAME_MOST: usize = 24;
/// A row's marks before a test's name, and the share of the rest its name takes, in hundredths.
const MARK_CELLS: usize = 6;
const NAME_SHARE: usize = 55;
/// A run's bar, as long as the screen has room for it.
const BAR_CELLS: usize = 30;
/// Fewer rows than this and it's drawn tight.
const ROOMY_ROWS: usize = 12;
const RUNNING_HINT: &str = " Esc stops both · h back to the tests, it goes on · T close";
const OVER_HINT: &str = " j k choose · Enter both results · y copy · . again · C another worktree · Esc back";
const DETAIL_HINT: &str = " j k scroll · n N another test · y copy it · Enter / Esc back to the list";
const OVER_HINT_TIGHT: &str = " j k · Enter both · y copy · . again · C another · Esc back";
const DETAIL_HINT_TIGHT: &str = " j k scroll · n N another test · y copy it · Esc back";

pub fn rows(ui: &mut Ui, controller: &Controller, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(Overlay::CompareSuites(mut view)) = ui.overlay.take() else { return Vec::new() };
    let out = if let Stage::Picking(others, at) = &view.stage {
        ui.overlay = Some(*std::mem::replace(&mut view.back, Box::new(Overlay::Help)));
        let mut under = super::suites::rows(ui, controller, width, rows);
        // A click beside the box isn't one on the suite there.
        under.iter_mut().flatten().for_each(|seg| seg.target = None);
        if let Some(tests) = ui.overlay.take() {
            *view.back = tests;
        }
        compare_paint::over(under, which(ui, (others, *at), (width, rows)))
    } else {
        match ui.suites_compared.run.take() {
            Some(mut run) => {
                let out = watching(ui, controller, &mut view, &mut run, (width, rows));
                ui.suites_compared.run = Some(run);
                out
            }
            None => Vec::new(),
        }
    };
    ui.overlay = Some(Overlay::CompareSuites(view));
    out.into_iter().map(|row| aim(fit(row, width), Target::Box)).collect()
}

/// The box that asks which worktree.
fn which(ui: &Ui, (others, at): (&[SuiteThere], usize), (width, rows): (usize, usize)) -> Vec<Vec<Seg>> {
    let others = others.iter().map(|other| {
        let shares = other.shared_database.as_ref().map(|database| format!("both use {database}"));
        (other.root.as_path(), other.name.as_str(), shares.unwrap_or_default())
    });
    compare_paint::which((ui.nerd, Icon::Compare), others, at, (width, rows))
}

/// Whether anything of it moves this frame.
pub fn animating(ui: &Ui) -> bool {
    let watching = |view: &View| matches!(view.stage, Stage::Watching);
    if !matches!(&ui.overlay, Some(Overlay::CompareSuites(view)) if watching(view)) {
        return false;
    }
    match ui.suites_compared.run.as_ref().map(|run| &run.over) {
        Some(None) => super::stack::moving(ui),
        Some(Some(over)) => into(ui, over.shown, CASCADE + SPIN).is_some(),
        None => false,
    }
}

fn watching(
    ui: &mut Ui,
    controller: &Controller,
    view: &mut View,
    run: &mut Run,
    (width, rows): (usize, usize),
) -> Vec<Vec<Seg>> {
    if view.of != Some(run.id) {
        (view.of, view.index, view.detail) = (Some(run.id), 0, None);
    }
    if let Some(over) = &mut run.over {
        over.shown.get_or_insert(ui.now);
    }
    let tight = rows < ROOMY_ROWS;
    let mut out = heading(ui, run, (width, rows)).unwrap_or_else(|| vec![title(ui, run)]);
    let Some(over) = &run.over else {
        out.extend(viewbar::keys(RUNNING_HINT, width));
        out.extend(progress(ui, controller, run, width));
        out.retain(|row| !tight || !row.is_empty());
        return out;
    };
    let hint = match (view.detail.is_some(), tight) {
        (true, false) => DETAIL_HINT,
        (true, true) => DETAIL_HINT_TIGHT,
        (false, false) => OVER_HINT,
        (false, true) => OVER_HINT_TIGHT,
    };
    out.extend(viewbar::keys(hint, width));
    let found = match &over.ending {
        Ending::Compared(found) => found,
        Ending::Stopped => {
            out.extend([Vec::new(), vec![seg(" It was stopped: . starts it again.", C::Gray)]]);
            return out;
        }
        Ending::Failed(why) => {
            out.push(Vec::new());
            let text = [seg(format!(" ✗ {why}"), C::Red)];
            out.extend(seg::wrap(&text, width, 3, rows));
            return out;
        }
    };
    let all = listed(found);
    view.index = view.index.min(all.len().saturating_sub(1));
    if let Some((top, test)) = view.detail.as_mut().zip(all.get(view.index)) {
        if tight {
            out.remove(0);
        }
        let height = rows.saturating_sub(out.len());
        out.extend(side_by_side(ui, run, *test, top, (width, height), tight));
        return out;
    }
    out.extend(if tight { counts_tight(ui, run, found) } else { counts(ui, run, found, width) });
    let height = rows.saturating_sub(out.len());
    out.extend(list(ui, run, (&all, view.index), over.shown.unwrap_or(ui.now), (width, height)));
    out
}

fn side_color(run: &Run, side: Side) -> C {
    match side {
        Side::Here => worktrees::color(&run.root),
        Side::There => worktrees::color(&run.there.root),
    }
}

/// The title's rows in NERV mode: the names, the suite, how many of its tests are in phase and what differs.
fn heading(ui: &Ui, run: &Run, size: (usize, usize)) -> Option<Vec<Vec<Seg>>> {
    let [name, seam] = phase::name(ui)?;
    let side = |side: Side| seg(run.name(side).to_string(), side_color(run, side));
    let names = vec![name, side(Side::Here), seam, side(Side::There)];
    let what = vec![seg(format!(" {}", run.suite), C::White)];
    let (found, shown) = (run.found(), run.over.as_ref().and_then(|over| over.shown));
    let phase = match run.over.as_ref().map(|over| &over.ending) {
        None => Some(phase::Phase::Measuring),
        Some(Ending::Compared(found)) => Some(nerv::of_runs(found)),
        Some(Ending::Failed(_)) => Some(phase::Phase::Undecided),
        Some(Ending::Stopped) => None,
    };
    let mut how = found.and_then(|found| nerv::in_phase(ui, found)).unwrap_or_default();
    how.extend(found.map(|found| {
        let color = if found.same() { C::Green } else { C::Yellow };
        seg(format!("   {}", verdict(found)), color)
    }));
    nerv::heading(ui, [names, what, how], (phase, shown), size)
}

fn title(ui: &Ui, run: &Run) -> Vec<Seg> {
    let (here, there) = (side_color(run, Side::Here), side_color(run, Side::There));
    let mut row = vec![
        seg(format!(" {} Compare  ", icons::icon(ui.nerd, Icon::Compare)), C::White),
        seg(run.here.clone(), here),
        seg(format!(" {}", SEAM[0]), here),
        seg(format!("{} ", SEAM[1]), there),
        seg(run.there.name.clone(), there),
        seg(format!("   {}   ", run.suite), C::White),
    ];
    if let Some(found) = run.found() {
        row.push(seg(verdict(found), if found.same() { C::Green } else { C::Yellow }));
    }
    row
}

fn names_cells(run: &Run) -> usize {
    run.here.width().max(run.there.name.width()).min(NAME_MOST)
}

/// While it runs: what each worktree's run is doing, with how far it is once that's known.
fn progress(ui: &Ui, controller: &Controller, run: &Run, width: usize) -> Vec<Vec<Seg>> {
    let names = names_cells(run);
    let bar = BAR_CELLS.min(width.saturating_sub(names + 30));
    let mut rows = vec![Vec::new()];
    for (side, doing) in [Side::Here, Side::There].into_iter().zip(run.doing(controller)) {
        let color = side_color(run, side);
        let mut row = vec![seg(format!(" {}  ", ellipsis(run.name(side), names)), color)];
        let spin = spinner(ui);
        match doing {
            None => row.push(seg(format!("{} done", icons::icon(ui.nerd, Icon::Ok)), C::Green)),
            Some(Doing::Asking) => row.push(seg(format!("{spin} asking its lazyrunner…"), C::Cyan)),
            Some(Doing::Waiting(what)) => row.push(seg(format!("… {what}"), C::Yellow)),
            Some(Doing::Testing(Some((done, total)))) if total > 0 => {
                row.push(seg(format!("{spin} testing  "), C::Cyan));
                let share = f64::from(done) / f64::from(total);
                row.push(seg(phase::gauge(ui, share, bar).unwrap_or_else(|| eighths(share, bar)), color));
                row.push(seg(format!(" {done}/{total}"), C::Gray));
            }
            Some(Doing::Testing(_)) => row.push(seg(format!("{spin} testing…"), C::Cyan)),
        }
        rows.push(row);
    }
    if let Some(database) = &run.there.shared_database {
        let text = format!(" ▲ Both use {database}, so they run one after the other.");
        rows.push(Vec::new());
        rows.extend(seg::wrap(&[seg(text, C::Yellow)], width, 3, 2));
    }
    rows
}

/// Both runs' counts in one row, and the database they shared.
fn counts_tight(ui: &Ui, run: &Run, found: &SuiteComparison) -> Vec<Vec<Seg>> {
    let mut row = Vec::new();
    for (side, counts) in [(Side::Here, &found.here), (Side::There, &found.there)] {
        row.push(seg(format!(" {} ", ellipsis(run.name(side), names_cells(run))), side_color(run, side)));
        row.push(seg(format!(" {} {}", icons::icon(ui.nerd, Icon::Ok), counts.passed), C::Green));
        row.push(seg(format!(" {} {}  ", icons::icon(ui.nerd, Icon::Fail), counts.failed), C::Red));
    }
    let shared = run.there.shared_database.as_ref();
    let shared =
        shared.map(|database| vec![seg(format!(" ▲ Both use {database}, one ran after the other."), C::Yellow)]);
    std::iter::once(row).chain(shared).collect()
}

/// Both runs' counts, then what the list leaves out and what may explain a difference.
fn counts(ui: &Ui, run: &Run, found: &SuiteComparison, width: usize) -> Vec<Vec<Seg>> {
    let names = names_cells(run);
    let line = |side: Side, counts: &Counts| {
        let mut row = vec![seg(format!(" {}  ", ellipsis(run.name(side), names)), side_color(run, side))];
        let each = [(Icon::Ok, counts.passed, C::Green), (Icon::Fail, counts.failed, C::Red)];
        for (icon, count, color) in each {
            let color = if count > 0 { color } else { C::DarkGray };
            row.push(seg(format!("{} {count:<5}", icons::icon(ui.nerd, icon)), color));
        }
        if counts.skipped > 0 {
            row.push(seg(format!("{} {} skipped", icons::icon(ui.nerd, Icon::Skip), counts.skipped), C::DarkGray));
        }
        row
    };
    let mut rows = vec![line(Side::Here, &found.here), line(Side::There, &found.there)];
    let left_out = [(found.fail_in_both, "fail in both"), (found.skipped_in_one, "skipped in one of them")];
    let left_out: Vec<String> =
        left_out.iter().filter(|(count, _)| *count > 0).map(|(count, what)| format!("{count} {what}")).collect();
    if !left_out.is_empty() {
        rows.push(vec![seg(format!(" not listed: {}", left_out.join(" · ")), C::DarkGray)]);
    }
    if let Some(database) = &run.there.shared_database {
        let text = format!(" ▲ Both use {database}: {} ran on what {} left there.", run.there.name, run.here);
        rows.extend(seg::wrap(&[seg(text, C::Yellow)], width, 3, 2));
    }
    rows
}

/// Fewer rows than this for the list and it has no headings: the marks say which kind each test is.
const HEADED_ROWS: usize = 6;

/// The heading a listed test is under.
fn section(test: &Listed) -> &'static str {
    match test {
        Listed::Flipped(_) => "PASS IN ONE, FAIL IN THE OTHER",
        Listed::Only(_) => "ONLY IN ONE",
        Listed::Timed(_) => "MUCH SLOWER IN ONE",
    }
}

/// The tests under their headings, scrolled to the picked one.
fn list(
    ui: &Ui,
    run: &Run,
    (all, index): (&[Listed], usize),
    shown: Instant,
    (width, height): (usize, usize),
) -> Vec<Vec<Seg>> {
    if all.is_empty() {
        let text = " The same tests pass and fail in both, and none got much slower.";
        return vec![Vec::new(), vec![seg(text, C::Green)]];
    }
    let mut lines = Vec::new();
    let mut picked = 0;
    let mut under = "";
    for (at, test) in all.iter().enumerate() {
        if section(test) != under && height >= HEADED_ROWS {
            under = section(test);
            lines.push(vec![seg(format!(" {under}"), C::DarkGray)]);
        }
        if at == index {
            picked = lines.len();
        }
        let turn = shown + (APART * u32::try_from(at).unwrap_or(u32::MAX).min(CASCADE_ROWS));
        let row = row(ui, run, test, turn, width);
        lines.push(aim(if at == index { focus_row(row, width) } else { row }, Target::Item(at)));
    }
    // The first test comes with its heading.
    let top = if index == 0 { 0 } else { (picked + 1).saturating_sub(height) };
    lines.into_iter().skip(top).take(height).collect()
}

/// The rows that start one after the other; those below start with the last of them.
const CASCADE_ROWS: u32 = (CASCADE.as_millis() / APART.as_millis()) as u32;

/// A test's row: its marks here and there, its name's end, and how it differs.
fn row(ui: &Ui, run: &Run, test: &Listed, turn: Instant, width: usize) -> Vec<Seg> {
    let mut row = vec![seg(" ", C::Gray)];
    let flipped = matches!(test, Listed::Flipped(_));
    for has in test.results() {
        let (mark, color) = mark(ui, &has, flipped.then_some(turn));
        row.push(seg(format!("{mark} "), color));
    }
    row.push(seg(" ", C::Gray));
    let room = width.saturating_sub(MARK_CELLS);
    let name = room * NAME_SHARE / 100;
    let color = match test {
        Listed::Flipped(_) => C::Red,
        Listed::Only(only) if only.test.outcome == Outcome::Failed => C::Red,
        Listed::Only(_) => C::Cyan,
        Listed::Timed(_) => C::Yellow,
    };
    row.push(seg(seg::pad(&end_of(test.name(), name.saturating_sub(1)), name), C::White));
    row.push(seg(ellipsis(&test.said(run), room - name), color));
    row
}

/// One result's mark; a failure's turns from ✓ to ✗ from `turn` on.
fn mark(ui: &Ui, has: &Has, turn: Option<Instant>) -> (&'static str, C) {
    let passed = (icons::icon(ui.nerd, Icon::Ok), C::Green);
    match has.outcome {
        Some(Outcome::Passed) => passed,
        Some(Outcome::Skipped) => (icons::icon(ui.nerd, Icon::Skip), C::DarkGray),
        None => ("·", C::DarkGray),
        Some(Outcome::Failed) => {
            if super::stack::moving(ui) && turn.is_some_and(|turn| ui.now < turn) {
                return passed;
            }
            match into(ui, turn, SPIN) {
                Some(through) => {
                    let at = (through * TURNS.len() as f64) as usize;
                    (TURNS[at.min(TURNS.len() - 1)], C::Yellow)
                }
                None => (icons::icon(ui.nerd, Icon::Fail), C::Red),
            }
        }
    }
}

/// `Enter`: the test's whole name, then its two results around the seam, from line `top`.
fn side_by_side(
    ui: &Ui,
    run: &Run,
    test: Listed,
    top: &mut usize,
    (width, height): (usize, usize),
    tight: bool,
) -> Vec<Vec<Seg>> {
    let room = width.saturating_sub(1);
    let name = if tight { vec![end_of(test.name(), room)] } else { chunk(test.name(), room) };
    let mut out: Vec<Vec<Seg>> = name.into_iter().map(|line| vec![seg(format!(" {line}"), C::White)]).collect();
    let left = width.saturating_sub(SEAM_CELLS) / 2;
    let right = width.saturating_sub(left + SEAM_CELLS);
    let [here, there] = test.results();
    let seam = nerv::seam(ui, false)
        .unwrap_or_else(|| [seg(SEAM[0], side_color(run, Side::Here)), seg(SEAM[1], side_color(run, Side::There))]);
    let joined = |mine: Vec<Seg>, theirs: Vec<Seg>| {
        let mut row = fit(mine, left);
        row.extend(seam.clone());
        row.extend(fit(theirs, right));
        row
    };
    let head = |side: Side, has: &Has| {
        let (mark, color) = mark(ui, has, None);
        vec![seg(format!(" {} ", run.name(side)), side_color(run, side)), seg(format!("{mark} {}", has.said()), color)]
    };
    out.push(joined(head(Side::Here, &here), head(Side::There, &there)));
    let (mine, theirs) = (told(&here, left), told(&there, right));
    let height = height.saturating_sub(out.len());
    *top = (*top).min(mine.len().max(theirs.len()).saturating_sub(height));
    let line = |lines: &[Vec<Seg>], at: usize| lines.get(at).cloned().unwrap_or_default();
    out.extend((*top..*top + height).map(|at| joined(line(&mine, at), line(&theirs, at))));
    out
}

/// A result's message, then its stack, in lines of at most `cells`.
fn told(has: &Has, cells: usize) -> Vec<Vec<Seg>> {
    let room = cells.saturating_sub(2).max(1);
    let lines = |text: &str, color: C| -> Vec<Vec<Seg>> {
        let text = text.replace('\t', "  ");
        let parts = text.lines().flat_map(|line| chunk(line.trim_end(), room));
        parts.map(|part| vec![seg(format!(" {part}"), color)]).collect()
    };
    let mut out = lines(has.message, C::Gray);
    if !has.message.is_empty() && !has.stack.is_empty() {
        out.push(Vec::new());
    }
    out.extend(lines(has.stack, C::DarkGray));
    out
}
