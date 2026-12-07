//! The problems (`E`) in NERV mode: a 汚染度 · CONTAMINATION meter under the header - a bar of `┃` for each app, as
//! high as its warnings, through a `╱╱ BORDER LINE ╱╱` once it has an error and red past it - that marches for a
//! moment when a new problem arrives, the app with the most errors 汚染区域 · POLLUTED AREA · ALERT under it; each row's mark a 危険 DANGER or 注意 CAUTION plate, and the details headed
//! 被害報告 · DAMAGE REPORT.

use std::cmp::Reverse;
use std::time::Duration;

use lazyrunner_core::run::Controller;
use unicode_width::UnicodeWidthStr;

use super::super::super::problems;
use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::super::{Ui, stack};
use super::super::canvas::hue;
use super::super::labels::Labels;
use super::super::nerv;
use super::super::poly::RISING;
use super::{labels, pair, plate};

const TITLE: (&str, &str) = ("汚染度", "CONTAMINATION");
const BORDER_LINE: &str = " BORDER LINE ";
const DANGER: (&str, &str) = ("危険", "DANGER");
const CAUTION: (&str, &str) = ("注意", "CAUTION");
const REPORT: (&str, &str) = ("被害報告", "DAMAGE REPORT");
const POLLUTED: (&str, &str) = ("汚染区域", "POLLUTED AREA");
const ALERT: &str = "ALERT";
const POINTS: &str = "▲";
const MUTED: &str = "~";
const BAR: &str = "┃";
const CROSSING: &str = "╂";
/// The meter shows from this many rows; its bars' levels, the BORDER LINE between the two under it and the two over.
const FROM_ROWS: usize = 20;
const LEVELS: usize = 4;
const UNDER: usize = 2;
/// The cells before the first bar, between an app's name and the next, and before the meter's title.
const LEFT: usize = 1;
const GAP: usize = 2;
const TITLE_GAP: usize = 4;
/// The stripes: so many on, one off; how long they march after a problem arrives, and how fast.
const STRIPE_RUN: usize = 3;
const MARCHES: Duration = Duration::from_secs(1);
const MARCH: f64 = 12.0;

/// An app's problems: its errors and warnings, each problem counted once for every time it happened there.
#[derive(Clone, Copy, Default)]
struct Counts {
    errors: usize,
    warnings: usize,
}

fn counts(ui: &Ui, controller: &Controller) -> Vec<Counts> {
    let mut counts = vec![Counts::default(); controller.apps.len()];
    let live = ui.problems.list.iter().filter(|problem| !ui.problems.muted.contains(&problem.shape));
    for problem in live {
        for occurrence in &problem.occurrences {
            let Some(app) = counts.get_mut(occurrence.app) else { continue };
            *(if problem.error { &mut app.errors } else { &mut app.warnings }) += 1;
        }
    }
    counts
}

/// A bar's height in levels: its warnings under the BORDER LINE, its errors past it.
fn height(app: Counts, most: Counts) -> usize {
    let share = |count: usize, of: usize| ((count as f64 / of.max(1) as f64) * UNDER as f64).round().max(1.0) as usize;
    match () {
        _ if app.errors > 0 => UNDER + share(app.errors, most.errors).min(LEVELS - UNDER),
        _ if app.warnings > 0 => share(app.warnings, most.warnings).min(UNDER),
        _ => 0,
    }
}

/// How far the BORDER LINE has marched: on for a moment after a new problem arrives, never with reduced motion.
fn march(ui: &Ui) -> Option<usize> {
    let since = ui.now.saturating_duration_since(problems::arrived(ui)?);
    (stack::moving(ui) && since < MARCHES).then_some((since.as_secs_f64() * MARCH) as usize)
}

/// Whether the BORDER LINE marches this frame.
pub fn moving(ui: &Ui) -> bool {
    labels(ui).is_some() && march(ui).is_some()
}

/// The BORDER LINE `cells` wide, marched on `step`, its words in the middle, a bar crossing it at each of `crossing`.
fn border_line(ui: &Ui, cells: usize, step: usize, crossing: &[usize]) -> Vec<Seg> {
    let start = cells.saturating_sub(BORDER_LINE.width()) / 2;
    let stripes = |cells: std::ops::Range<usize>| {
        let mut out = Vec::new();
        let mut run = String::new();
        for at in cells {
            if crossing.contains(&at) {
                out.push(styled(std::mem::take(&mut run), nerv::style(ui, hue::accent_dim(), false)));
                out.push(seg(CROSSING, C::Red));
                continue;
            }
            run.push(if (at + step) % (STRIPE_RUN + 1) < STRIPE_RUN { RISING } else { ' ' });
        }
        out.push(styled(run, nerv::style(ui, hue::accent_dim(), false)));
        out
    };
    let mut out = stripes(0..start);
    out.push(styled(BORDER_LINE, nerv::style(ui, hue::accent(), true)));
    out.extend(stripes(start + BORDER_LINE.width()..cells));
    out
}

/// The meter under the header, `cells` wide on a screen `rows` high: none outside NERV mode or without room.
pub fn meter(ui: &Ui, controller: &Controller, (cells, rows): (usize, usize)) -> Vec<Vec<Seg>> {
    let Some(labels) = labels(ui).filter(|_| rows >= FROM_ROWS && !controller.apps.is_empty()) else {
        return Vec::new();
    };
    let counts = counts(ui, controller);
    let most = Counts {
        errors: counts.iter().map(|app| app.errors).max().unwrap_or(0),
        warnings: counts.iter().map(|app| app.warnings).max().unwrap_or(0),
    };
    let mut columns = Vec::new();
    let mut x = LEFT;
    for (app, count) in controller.apps.iter().zip(&counts) {
        let name = app.name.to_uppercase();
        if x + name.width() > cells {
            break;
        }
        columns.push((x, x + name.width() / 2, name.clone(), height(*count, most), count.warnings > 0));
        x += name.width() + GAP;
    }
    let title = pair(labels, TITLE);
    let line_cells = (x + TITLE_GAP + title.width()).min(cells);
    let crossing: Vec<usize> = columns.iter().filter(|column| column.3 > UNDER).map(|column| column.1).collect();
    let mut out = Vec::new();
    for level in (1..=LEVELS).rev() {
        let mut line: Vec<Seg> = Vec::new();
        let mut used = 0;
        for (_, bar, _, height, warned) in &columns {
            line.push(seg(" ".repeat(bar - used), C::Gray));
            let color = if level > UNDER {
                C::Red
            } else if *warned {
                C::Yellow
            } else {
                C::Green
            };
            line.push(seg(if *height >= level { BAR } else { " " }, color));
            used = bar + 1;
        }
        if level == LEVELS {
            line.push(seg(" ".repeat((x + TITLE_GAP).saturating_sub(used)), C::Gray));
            line.push(styled(title.clone(), nerv::style(ui, hue::accent(), true)));
        }
        out.push(line);
        if level == UNDER + 1 {
            out.push(border_line(ui, line_cells, march(ui).unwrap_or(0), &crossing));
        }
    }
    let mut names: Vec<Seg> = Vec::new();
    for (start, _, name, height, _) in &columns {
        let used = names.iter().map(|part| part.text.width()).sum::<usize>();
        names.push(seg(" ".repeat(start - used), C::Gray));
        names.push(styled(
            name.clone(),
            nerv::style(ui, if *height > 0 { hue::accent() } else { hue::accent_dim() }, false),
        ));
    }
    out.push(names);
    let starts: Vec<usize> = columns.iter().map(|column| column.0).collect();
    out.push(alert(ui, labels, &counts, &starts, cells));
    out
}

/// Under the meter, the app with the most errors (the first of them) as POLLUTED AREA · ALERT, under its name (from
/// `starts`); blank without one.
fn alert(ui: &Ui, labels: Labels, counts: &[Counts], starts: &[usize], cells: usize) -> Vec<Seg> {
    let worst =
        counts.iter().enumerate().filter(|(_, app)| app.errors > 0).max_by_key(|(at, app)| (app.errors, Reverse(*at)));
    let Some(start) = worst.and_then(|(at, _)| starts.get(at)) else { return Vec::new() };
    let said = format!("{POINTS} {} · {ALERT}", pair(labels, POLLUTED));
    let start = (*start).min(cells.saturating_sub(said.width()));
    vec![seg(" ".repeat(start), C::Gray), styled(said, nerv::style(ui, hue::bad(), true))]
}

/// A row's mark in NERV mode: its plate - 危険 DANGER, 注意 CAUTION, or `~` muted - all as wide.
pub fn mark(labels: Labels, muted: bool, error: bool) -> String {
    let wide = plate(labels, CAUTION).width();
    let said = match (muted, error) {
        (true, _) => MUTED.to_string(),
        (_, true) => plate(labels, DANGER),
        _ => plate(labels, CAUTION),
    };
    format!("▌{said}{} ", " ".repeat(wide - said.width()))
}

/// The details' heading in NERV mode.
pub fn report(ui: &Ui) -> Option<Vec<Seg>> {
    Some(vec![styled(pair(labels(ui)?, REPORT), nerv::style(ui, hue::accent(), true))])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warnings_stay_under_the_border_line_and_an_error_crosses_it() {
        let most = Counts { errors: 4, warnings: 6 };
        assert_eq!(height(Counts::default(), most), 0);
        assert_eq!(height(Counts { errors: 0, warnings: 1 }, most), 1);
        assert_eq!(height(Counts { errors: 0, warnings: 6 }, most), UNDER);
        assert_eq!(height(Counts { errors: 1, warnings: 0 }, most), UNDER + 1);
        assert_eq!(height(Counts { errors: 4, warnings: 6 }, most), LEVELS);
    }

    #[test]
    fn the_plates_are_as_wide_in_either_language() {
        let japanese = Labels::default();
        assert_eq!(mark(japanese, false, true), "▌危険 DANGER  ");
        assert_eq!(mark(japanese, false, true).width(), mark(japanese, false, false).width());
        assert_eq!(mark(Labels { english: true }, true, false), "▌~       ");
    }
}
