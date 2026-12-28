//! How a comparison of two worktrees' answers is drawn (#118): this worktree's on the left of a seam in both
//! worktrees' colours, the other's on the right; over them each one's status and time as a bar, under them the picked
//! difference in full. Once both answered the halves slide in from the edges and meet at the seam, the differences
//! light up in order, the bars race to their lengths - a tick on the faster, the slower's extra length lit once - and
//! when nothing differs a green sweep runs down the seam and `SAME` stamps into the title. With reduced motion it's all
//! there at once.

use std::path::Path;
use std::time::{Duration, Instant};

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::compare::{Change, Comparison, Difference, MOST_BODY, MOST_DIFFERENCES, Reply};
use lazyrunner_core::run::controller::compare::There;
use unicode_width::UnicodeWidthStr;

use super::columns::fit;
use super::compare::{self, Stage, View, ending, mark, verdict};
use super::icons::{self, Icon};
use super::jobs_motion::into;
use super::magi::screens::{phase, phase_pair as nerv};
use super::motion::ease;
use super::mouse::Target;
use super::requests::{ms, status_color};
use super::seg::{self, Seg, aim, cells, ellipsis, focus_row, on, seg, take_cells};
use super::theme::C;
use super::{Overlay, Ui, viewbar, worktrees};

const ZIP: Duration = Duration::from_millis(180);
/// The differences light up this far apart, all of them within the cascade; each settles from bright this long.
const APART: Duration = Duration::from_millis(12);
const CASCADE: Duration = Duration::from_millis(250);
const FLARE: Duration = Duration::from_millis(160);
const RACE: Duration = Duration::from_millis(300);
const EXTRA: Duration = Duration::from_millis(150);
const SWEEP: Duration = Duration::from_millis(300);
const STAMP: Duration = Duration::from_millis(120);
/// How far to the right a value only this worktree has starts.
const SLIDE_CELLS: f64 = 12.0;
/// The seam, and a side's least cells: a narrower screen has no room for two.
const SEAM: [&str; 2] = ["▌", "▐"];
const SEAM_CELLS: usize = 2;
/// The share of the left half a difference's place takes at most, in hundredths.
const PLACE_SHARE: usize = 60;
const NAME_MOST: usize = 24;
const STATUS_CELLS: usize = 5;
const TOOK_CELLS: usize = 14;
/// The picked difference's values take this many rows each at most.
const VALUE_ROWS: usize = 3;
const BOX_INNER: usize = 76;
const TICK: &str = "✓";
const SAME: &str = "SAME";
const SAME_WIDE: &str = "S A M E";
const IGNORED: &str = "ignored";
const NOTHING: &str = "—";
const HINT: &str = " j k choose · n N next difference · Tab the two bodies · y copy · . send again · C another worktree · \
                    Esc back";

/// A worktree's name and colour.
type Side = (String, C);

pub fn rows(ui: &mut Ui, controller: &Controller, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(Overlay::Compare(view)) = ui.overlay.take() else { return Vec::new() };
    let mut view = view;
    let out = match &view.stage {
        Stage::Picking(_) | Stage::Asking => {
            ui.overlay = view.back.take().map(|back| *back);
            let mut under = match &ui.overlay {
                Some(Overlay::CompareAll(_)) => super::compare_all_paint::rows(ui, controller, width, rows),
                _ => super::requests::rows(ui, controller, width, rows),
            };
            // A click beside the box isn't one on the request there.
            under.iter_mut().flatten().for_each(|seg| seg.target = None);
            view.back = ui.overlay.take().map(Box::new);
            over(under, question(ui, controller, &view, width, rows))
        }
        _ => answers(ui, controller, &mut view, (width, rows)),
    };
    ui.overlay = Some(Overlay::Compare(view));
    out.into_iter().map(|row| aim(fit(row, width), Target::Box)).collect()
}

/// A box's rows over the view it's asked from.
pub(super) fn over(under: Vec<Vec<Seg>>, asked: Vec<Vec<Seg>>) -> Vec<Vec<Seg>> {
    let mut asked = asked.into_iter();
    under.into_iter().map(|row| asked.next().filter(|line| !line.is_empty()).unwrap_or(row)).collect()
}

/// The box that asks which of the `others` - each its checkout, its name, and what runs there.
pub(super) fn which<'a>(
    (nerd, icon): (bool, Icon),
    others: impl Iterator<Item = (&'a Path, &'a str, String)>,
    at: usize,
    (width, rows): (usize, usize),
) -> Vec<Vec<Seg>> {
    let inner = super::overlays::box_inner(width, BOX_INNER);
    let lines = others.enumerate().map(|(each, (root, name, runs))| {
        let row = vec![
            seg(format!(" {} ", each + 1), C::DarkGray),
            seg("● ", worktrees::color(root)),
            seg(name, C::White),
            seg(format!("  {runs}"), C::DarkGray),
        ];
        aim(if each == at { focus_row(row, inner) } else { row }, Target::Item(each))
    });
    let title = icons::titled(nerd, icon, "Compare with which worktree?");
    let footer = "j k + Enter, or its number · Esc cancels";
    super::overlays::boxed(&title, lines.collect(), footer, width, rows, BOX_INNER)
}

/// The worktrees that run `app`, for [`which`].
pub(super) fn running<'a>(others: &'a [There], app: &'a str) -> impl Iterator<Item = (&'a Path, &'a str, String)> {
    others.iter().map(move |other| (other.root.as_path(), other.name.as_str(), format!("{app} on :{}", other.port)))
}

/// Which worktree, or whether to send what changes data.
fn question(ui: &Ui, controller: &Controller, view: &View, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    let what = format!("{} {}", view.request.method, view.request.path);
    let inner = super::overlays::box_inner(width, BOX_INNER);
    if let Stage::Picking(at) = view.stage {
        return which((ui.nerd, Icon::Compare), running(&view.others, &view.app), at, (width, rows));
    }
    let (here, there) = (controller.worktree_name(&controller.root), &view.other().name);
    let mut said = vec![(format!("Send {} in {here}, then in {there}?", ellipsis(&what, 40).trim_end()), C::White)];
    said.push(("It changes data: each one repeats what the request did.".into(), C::Gray));
    if let Some(database) = &view.other().shared_database {
        let text = format!("Both write to {database} - the second call sees the first one's data.");
        said.push((text, C::Yellow));
    }
    said.extend(compare::remembered(&view.asked).map(|with| (format!("It goes {with}."), C::Gray)));
    said.extend(
        compare::missing(&view.request, &view.asked)
            .map(|missing| (format!("{}{}.", missing[..1].to_uppercase(), &missing[1..]), C::Yellow)),
    );
    let mut lines: Vec<Vec<Seg>> =
        said.into_iter().flat_map(|(text, color)| seg::wrap(&[seg(text, color)], inner, 0, 2)).collect();
    let mut keys = seg::keycaps("y", C::Black, C::Yellow);
    keys.push(seg(" sends both   ", C::DarkGray));
    keys.extend(seg::keycaps("n", C::White, C::DarkGray));
    keys.push(seg(" / Enter / Esc no", C::DarkGray));
    lines.extend([Vec::new(), keys]);
    let title = icons::titled(ui.nerd, Icon::Compare, "Compare");
    super::overlays::boxed_in(C::Yellow, &title, lines, "", width, rows, BOX_INNER)
}

fn answers(ui: &Ui, controller: &Controller, view: &mut View, (width, rows): (usize, usize)) -> Vec<Vec<Seg>> {
    let here = (controller.worktree_name(&controller.root), worktrees::color(&controller.root));
    let there = (view.other().name.clone(), worktrees::color(&view.other().root));
    let sides = (&here, &there);
    let mut out = heading(ui, view, sides, (width, rows)).unwrap_or_else(|| vec![title(ui, view, sides)]);
    out.extend(viewbar::keys(HINT, width));
    let (answers, at) = match &view.stage {
        Stage::Done(answers, at) => (answers, *at),
        Stage::Failed(why) => {
            out.extend([Vec::new(), vec![seg(format!(" ✗ {why}"), C::Red)]]);
            return out;
        }
        _ => {
            let spin = super::columns::spinner(ui);
            out.extend([Vec::new(), vec![seg(format!(" {spin} asking {}, then {}…", here.0, there.0), C::Cyan)]]);
            return out;
        }
    };
    let comparison = &answers.comparison;
    out.extend(notes(view, comparison));
    out.extend(race(ui, comparison, at, (&here, &there), width));
    let left = width.saturating_sub(SEAM_CELLS) / 2;
    let right = width.saturating_sub(left + SEAM_CELLS);
    let halves = Halves { left, right, seams: [false, true].map(|lit| seam(ui, (here.1, there.1), lit)) };
    let picked = comparison.differences.get(view.index).filter(|_| !view.raw);
    let foot = picked.map(|picked| in_full(picked, (&here, &there), width));
    let foot = foot.filter(|foot| out.len() + foot.len() < rows).unwrap_or_default();
    let height = rows.saturating_sub(out.len() + foot.len());
    let body = if view.raw {
        bodies(&answers.bodies, &mut view.top, &halves, height)
    } else {
        differences(ui, (comparison, at), view.index, &halves, height)
    };
    let swept = comparison.same().then(|| into(ui, Some(at + zipping(ui)), SWEEP)).flatten();
    let away = into(ui, Some(at), ZIP).map_or(0.0, |through| 1.0 - ease(through));
    for (row, (mine, theirs, picked)) in body.into_iter().enumerate() {
        let lit = swept.is_some_and(|through| (through * height as f64) as usize == row);
        let line = halves.zipped(mine, theirs, away, lit);
        out.push(if picked { focus_row(line, width) } else { line });
    }
    out.resize(rows.saturating_sub(foot.len()), Vec::new());
    out.extend(foot);
    out
}

/// How long the halves take to meet, before the rest moves.
fn zipping(ui: &Ui) -> Duration {
    if super::stack::moving(ui) { ZIP } else { Duration::ZERO }
}

/// Whether anything of it moves this frame.
pub fn animating(ui: &Ui) -> bool {
    let Some(Overlay::Compare(view)) = &ui.overlay else { return false };
    match &view.stage {
        Stage::Done(_, at) => into(ui, Some(*at), ZIP + (CASCADE + FLARE).max(RACE + EXTRA)).is_some(),
        Stage::Sending(_) => super::stack::moving(ui),
        _ => false,
    }
}

/// The seam between the halves; `lit` where the sweep passes it.
fn seam(ui: &Ui, colors: (C, C), lit: bool) -> [Seg; 2] {
    let (mine, theirs) = if lit { (C::Green, C::Green) } else { colors };
    nerv::seam(ui, lit).unwrap_or_else(|| [seg(SEAM[0], mine), seg(SEAM[1], theirs)])
}

/// The title's rows in NERV mode: the names, what was sent, and how the answers compare once the halves meet.
fn heading(ui: &Ui, view: &View, (here, there): (&Side, &Side), size: (usize, usize)) -> Option<Vec<Vec<Seg>>> {
    let [name, seam] = phase::name(ui)?;
    let names = vec![name, seg(here.0.clone(), here.1), seam, seg(there.0.clone(), there.1)];
    let what = vec![
        seg(format!(" {} {}", view.request.method, view.request.path), C::White),
        seg(format!(" · {}", view.app), C::DarkGray),
    ];
    let (how, verdict) = match &view.stage {
        Stage::Done(answers, at) => {
            let comparison = &answers.comparison;
            let color = if comparison.same() { C::Green } else { C::Yellow };
            let mut how = vec![seg(format!(" {}", verdict(comparison)), color)];
            how.extend(nerv::times(ui, comparison));
            (how, (Some(nerv::of_answers(comparison)), Some(*at + zipping(ui))))
        }
        Stage::Failed(_) => (Vec::new(), (Some(phase::Phase::Undecided), None)),
        _ => (Vec::new(), (Some(phase::Phase::Measuring), None)),
    };
    nerv::heading(ui, [names, what, how], verdict, size)
}

fn title(ui: &Ui, view: &View, (here, there): (&Side, &Side)) -> Vec<Seg> {
    let icon = icons::icon(ui.nerd, Icon::Compare);
    let mut row = vec![
        seg(format!(" {icon} Compare  "), C::White),
        seg(here.0.clone(), here.1),
        seg(format!(" {}", SEAM[0]), here.1),
        seg(format!("{} ", SEAM[1]), there.1),
        seg(there.0.clone(), there.1),
        seg(format!("   {} {}", view.request.method, view.request.path), C::White),
        seg(format!(" · {}   ", view.app), C::DarkGray),
    ];
    let Stage::Done(answers, at) = &view.stage else { return row };
    let comparison = &answers.comparison;
    if !comparison.same() {
        row.push(seg(verdict(comparison), C::Yellow));
        return row;
    }
    let stamped = at.checked_add(zipping(ui)).unwrap_or(*at);
    if super::stack::moving(ui) && ui.now < stamped {
        return row;
    }
    let landing = into(ui, Some(stamped), STAMP).is_some();
    row.push(on(format!(" {} ", if landing { SAME_WIDE } else { SAME }), C::Black, C::Green));
    if comparison.ignored > 0 {
        row.push(seg(format!(" · {} {IGNORED}", comparison.ignored), C::DarkGray));
    }
    row
}

/// What the answers don't show by themselves: that something wasn't sent, that both refused, that a body was cut.
fn notes(view: &View, comparison: &Comparison) -> Vec<Vec<Seg>> {
    let mut said = Vec::new();
    if comparison.both_refused() {
        let status = comparison.here.status;
        said.push(if compare::signed(&view.asked) {
            format!("both answered {status} to who the spec tab last said is asking")
        } else {
            format!("both answered {status}: the app's log keeps no Authorization header, so none was sent")
        });
    }
    said.extend(compare::remembered(&view.asked).map(|with| format!("sent {with}")));
    said.extend(
        compare::missing(&view.request, &view.asked).map(|missing| missing.replace("it's sent", "it was sent")),
    );
    if comparison.cut() {
        let most = MOST_BODY / (1024 * 1024);
        said.push(format!("a body is longer than {most} MB: only whether its first {most} MB are the same is known"));
    }
    if comparison.counted.max(comparison.ignored) > MOST_DIFFERENCES {
        said.push(format!("only the first {MOST_DIFFERENCES} that count, and that many ignored, are listed"));
    }
    said.into_iter().map(|text| vec![seg(format!(" ▲ {text}"), C::Yellow)]).collect()
}

/// Each answer's status and time, the times as bars on one scale.
fn race(ui: &Ui, comparison: &Comparison, at: Instant, (here, there): (&Side, &Side), width: usize) -> Vec<Vec<Seg>> {
    let names = here.0.width().max(there.0.width()).min(NAME_MOST);
    let room = width.saturating_sub(names + STATUS_CELLS + TOOK_CELLS + 4);
    let (mine, theirs) = (comparison.here.ms, comparison.there.ms);
    let (longest, shortest) = (mine.max(theirs).max(f64::EPSILON), mine.min(theirs));
    let run = into(ui, Some(at), RACE).unwrap_or(1.0);
    let flashing = run >= 1.0 && into(ui, Some(at), RACE + EXTRA).is_some();
    let bar = |(name, color): &Side, reply: &Reply| {
        let share = (reply.ms / longest).min(run);
        let text = nerv::bar(ui, share, room).unwrap_or_else(|| seg::eighths(share, room));
        let faster = reply.ms < longest && run * longest >= reply.ms;
        let mut row = vec![
            seg(format!(" {} ", ellipsis(name, names)), *color),
            seg(format!("{:>3}  ", reply.status), status_color(reply.status)),
        ];
        let even = ((shortest / longest) * room as f64).round() as usize;
        if flashing && !faster && even < room {
            let kept = take_cells(&text, even);
            row.push(seg(kept.clone(), *color));
            row.push(seg(text[kept.len()..].to_string(), C::Yellow));
        } else {
            row.push(seg(text, *color));
        }
        row.push(seg(format!(" {} ms", ms(reply.ms)), C::Gray));
        if faster {
            row.push(seg(format!(" {TICK}"), C::Cyan));
        }
        row
    };
    vec![bar(here, &comparison.here), bar(there, &comparison.there)]
}

/// The two halves' cells, and the seam between them, as it is and lit.
struct Halves {
    left: usize,
    right: usize,
    seams: [[Seg; 2]; 2],
}

impl Halves {
    /// A row's halves with the seam between, each still `away` (1 to 0) of its width from it.
    fn zipped(&self, mine: Vec<Seg>, theirs: Vec<Seg>, away: f64, lit: bool) -> Vec<Seg> {
        let (left, right) = (fit(mine, self.left), fit(theirs, self.right));
        let (gone, late) = ((self.left as f64 * away) as usize, (self.right as f64 * away) as usize);
        let mut row = cells(&left, gone, self.left);
        row.push(seg(" ".repeat(self.left.saturating_sub(seg::width(&row))), C::Gray));
        row.extend(self.seams[usize::from(lit)].clone());
        row.push(seg(" ".repeat(late), C::Gray));
        row.extend(cells(&right, 0, self.right.saturating_sub(late)));
        row
    }
}

/// A row's two halves, and whether it's the picked one.
type Row = (Vec<Seg>, Vec<Seg>, bool);

/// The differences around the picked one, each lighting up in its turn.
fn differences(
    ui: &Ui,
    (comparison, at): (&Comparison, Instant),
    index: usize,
    halves: &Halves,
    height: usize,
) -> Vec<Row> {
    let list = &comparison.differences;
    if list.is_empty() {
        let mut rows = vec![(Vec::new(), Vec::new(), false); height];
        if let Some(row) = rows.get_mut(1) {
            row.0 = if comparison.cut() {
                vec![seg(" No difference in what was compared.", C::Yellow)]
            } else {
                vec![seg(" Status, headers and body are the same.", C::Green)]
            };
        }
        return rows;
    }
    let top = (index + 1).saturating_sub(height);
    let shown = list.len().min(height).max(1) as u32;
    let apart = APART.min(CASCADE / shown);
    let rows = list.iter().enumerate().skip(top).take(height).map(|(row, difference)| {
        let turn = at + zipping(ui) + apart * (row - top) as u32;
        let lit = into(ui, Some(turn), FLARE);
        let waiting = super::stack::moving(ui) && ui.now < turn;
        let (mine, theirs) = one(difference, halves, lit, waiting);
        (aim(mine, Target::Item(row)), aim(theirs, Target::Item(row)), row == index)
    });
    let mut rows: Vec<Row> = rows.collect();
    rows.resize(height, (Vec::new(), Vec::new(), false));
    rows
}

/// A difference's row: its mark, its place and this worktree's value; then the other's.
fn one(difference: &Difference, halves: &Halves, lit: Option<f64>, waiting: bool) -> (Vec<Seg>, Vec<Seg>) {
    let settled = match difference.change {
        _ if difference.ignored => C::DarkGray,
        Change::Added => C::Green,
        Change::Removed => C::DarkRed,
        Change::Changed => C::Yellow,
    };
    let color = match (waiting, lit, difference.change) {
        (true, ..) => C::DarkGray,
        (_, Some(_), _) if difference.ignored => C::Gray,
        (_, Some(_), Change::Removed) => C::Red,
        (_, Some(_), _) => C::White,
        _ => settled,
    };
    let most = halves.left * PLACE_SHARE / 100;
    let place = ending(&difference.at, most);
    let named = if difference.ignored || waiting { C::DarkGray } else { C::Gray };
    let value = |value: &Option<String>| value.clone().map_or_else(|| NOTHING.to_string(), |text| one_line(&text));
    let slide = match (difference.change, lit) {
        (Change::Added, Some(through)) => ((1.0 - ease(through)) * SLIDE_CELLS) as usize,
        _ => 0,
    };
    let here = if difference.here.is_some() { color } else { C::DarkGray };
    let there = if difference.there.is_some() { color } else { C::DarkGray };
    let mine = vec![
        seg(format!(" {} ", mark(difference.change)), color),
        seg(format!("{place}  "), named),
        seg(" ".repeat(slide), C::Gray),
        seg(value(&difference.here), here),
    ];
    let mut theirs = vec![seg(format!(" {}", value(&difference.there)), there)];
    if difference.ignored {
        let room = halves.right.saturating_sub(IGNORED.len() + 2);
        theirs = fit(theirs, room);
        theirs.push(seg(format!(" {IGNORED} "), C::DarkGray));
    }
    (mine, theirs)
}

fn one_line(text: &str) -> String {
    text.replace(char::is_control, " ")
}

/// The picked difference: where it is, and both values in full, as far as they fit.
fn in_full(picked: &Difference, (here, there): (&Side, &Side), width: usize) -> Vec<Vec<Seg>> {
    let names = here.0.width().max(there.0.width()).min(NAME_MOST);
    let ignored = if picked.ignored { "  ignored: it differs every time, or compareIgnore names it" } else { "" };
    let mut rows = vec![
        vec![seg("─".repeat(width), C::DarkGray)],
        vec![seg(format!(" {}", picked.at), C::White), seg(ignored, C::DarkGray)],
    ];
    for ((name, color), value) in [(here, &picked.here), (there, &picked.there)] {
        let text = value.as_deref().map_or_else(|| "not there".to_string(), one_line);
        let said = [seg(format!(" {}  ", ellipsis(name, names)), *color), seg(text, C::Gray)];
        rows.extend(seg::wrap(&said, width.saturating_sub(1), names + 3, VALUE_ROWS));
    }
    rows
}

/// A body in lines, JSON laid out and its secrets hidden.
pub fn body_of(reply: &Reply) -> Vec<String> {
    match reply.text() {
        Some(text) if text.trim().is_empty() => vec!["(no body)".to_string()],
        Some(text) => text.lines().map(|line| line.replace('\t', "  ")).collect(),
        None if reply.cut => vec![format!("(more than {} bytes, too long to show)", reply.body.len())],
        None => vec![format!("({} bytes that aren't text)", reply.body.len())],
    }
}

/// `Tab`: the two bodies side by side, JSON laid out, from line `top`.
fn bodies([mine, theirs]: &[Vec<String>; 2], top: &mut usize, halves: &Halves, height: usize) -> Vec<Row> {
    *top = (*top).min(mine.len().max(theirs.len()).saturating_sub(height));
    let line = |lines: &[String], at: usize, cells: usize| {
        lines.get(at).map(|line| vec![seg(format!(" {}", take_cells(line, cells.saturating_sub(1))), C::Gray)])
    };
    (*top..*top + height)
        .map(|at| {
            let (left, right) = (line(mine, at, halves.left), line(theirs, at, halves.right));
            (left.unwrap_or_default(), right.unwrap_or_default(), false)
        })
        .collect()
}
