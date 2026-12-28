//! D: how long each build, app start and npm ci took over its last runs, full screen like the other views. The table
//! has a row per item (bars per run, the last, the usual and the trend), so one that got slower stands out; `j` `k`
//! pick one, and its details show its runs as a taller chart - growing in as it's picked - and each run listed: when,
//! how long, and whether it failed. The details sit beside the table on a wide terminal, under it on a narrow one.
//!
//! Each group's title (Builds, Projects built…) folds it (#113), as every screen's groups fold (#116, `fold`): `Enter`
//! or `Space` on it, a click on it, or `Space` on one of its items; `z` folds them all. A folded title says how many it
//! holds and how many got slower or failed; picked, its details list its slowest.

use std::time::{Duration, Instant};

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::format_duration;
use lazyrunner_core::run::history::{Item, Kind, Timed, Trend, trend};
use unicode_width::UnicodeWidthStr;

use super::columns::{SPARKS, fit};
use super::fold;
use super::icons::{self, Icon};
use super::list_filter;
use super::magi::labels::Labels;
use super::magi::screens::{self as nerv_screens, durations as nerv};
use super::mouse::Target;
use super::screens::Screen;
use super::seg::{Seg, aim, pad, seg, take_cells};
use super::theme::C;
use super::{Overlay, Ui};

/// The run count shows from this wide a table (at 80 columns too).
const COUNT_FROM: usize = 64;
/// What a row takes besides the name and the bars: "  " name " ", last, usual and the trend.
const ROW_FIXED: usize = 3 + 9 + 9 + 10;
/// The run count's cells.
const COUNT_CELLS: usize = 10;
/// The cells a title wider than the names takes besides theirs and the bars': up to the last run's header.
const SPILL: usize = 8;
/// The fewest cells a name gets, and in NERV mode, where its plate needs one more.
const LABEL_FLOOR: usize = 8;
const PLATED_LABEL_FLOOR: usize = 7;
/// The tallest bar is ▇, not █: a full block touches the bars in the row below and the rows blur together.
const TALLEST: usize = 6;
/// From this wide the picked item's details go beside the table (this wide), else under it.
const BESIDE_FROM: usize = 110;
const DETAIL_WIDTH: usize = 44;
/// The picked item's chart: up to this many rows tall (fewer when the details have little room), its bars growing in
/// over `GROW` as it's picked; the details' rows besides the chart and the runs.
const CHART_ROWS: usize = 6;
const GROW: Duration = Duration::from_millis(200);
const DETAIL_FIXED: usize = 7;
/// What leads the count while something is under way.
const RUNNING: &str = "◉ running";
/// The screen's folds, and its groups' keys in them.
const LIST: &str = "durations";
/// A picked group's slowest, by name: at most this many cells of it.
const GROUP_NAME: usize = 26;
const KEYS: &str = " j k choose · Enter a build's map · Space folds its group · z folds all · g G first / last · / filter · y copy the \
     row · Esc closes · usual = median of the earlier successful runs · red = failed";

/// A line of the table that can be picked: a group's title, or an item (its place in `items`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    Group(Kind),
    Item(usize),
}

/// What a key or a click on the table does.
enum Act {
    Fold(Kind),
    FoldAll,
    Map,
    Move(usize),
}

pub fn open(ui: &mut Ui, controller: &mut Controller) {
    if controller.durations.is_empty() {
        controller.add_log("No durations yet: they're recorded from the next build, start or npm ci.", Hue::DarkGray);
        return;
    }
    let index = entries(&ui.folds, &items(ui, controller))
        .iter()
        .position(|entry| matches!(entry, Entry::Item(_)))
        .unwrap_or(0);
    ui.overlay = Some(Overlay::Durations { index, picked: ui.now });
}

/// The items as the table lists them: by kind, each kind's by name - those the filter lets through.
fn items<'a>(ui: &Ui, controller: &'a Controller) -> Vec<(Kind, &'a Item)> {
    grouped(ui, controller)
        .into_iter()
        .flat_map(|(kind, items)| items.into_iter().map(move |item| (kind, item)))
        .collect()
}

/// The groups and their items the filter lets through (`/`: an item's name or key, or its group's title); a group
/// with none left goes.
fn grouped<'a>(ui: &Ui, controller: &'a Controller) -> Vec<(Kind, Vec<&'a Item>)> {
    let mut groups = controller.durations.grouped();
    for (kind, items) in &mut groups {
        items.retain(|item| list_filter::passes(ui, Screen::Durations, &words(*kind, item)));
    }
    groups.retain(|(_, items)| !items.is_empty());
    groups
}

/// An item's words for the filter and `y`: its name, its key and its group.
fn words(kind: Kind, item: &Item) -> String {
    format!("{} {} {}", item.label, item.key, kind.title())
}

/// `y`'s text: the picked item - its name and group, its last run and its usual - or a group's title and how many it
/// holds.
fn row_text(controller: &Controller, entry: Option<Entry>, all: &[(Kind, &Item)]) -> Option<String> {
    let text = match entry {
        Some(Entry::Item(at)) => {
            let (kind, item) = all.get(at)?;
            let last = item.runs.last().map_or("no run".to_string(), |run| format_duration(run.sec));
            let usual = controller
                .durations
                .usual(*kind, &item.key)
                .map_or(String::new(), |usual| format!(" · usual {}", format_duration(usual)));
            format!("{} · {} · last {last}{usual}", item.label, kind.title())
        }
        Some(Entry::Group(kind)) => {
            let count = all.iter().filter(|(of, _)| *of == kind).count();
            format!("{} · {count}", kind.title())
        }
        None => return None,
    };
    Some(text)
}

/// What can be picked, in order: each group's title, then its items while it's open.
fn entries(folds: &fold::Folds, all: &[(Kind, &Item)]) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut last = None;
    for (at, &(kind, _)) in all.iter().enumerate() {
        if last != Some(kind) {
            out.push(Entry::Group(kind));
            last = Some(kind);
        }
        if !folds.folded(LIST, kind.title()) {
            out.push(Entry::Item(at));
        }
    }
    out
}

/// j k choose a title or an item, g G (Home End) the first and the last, Enter a build's map or folds a group, Space
/// folds the picked one's group, z folds them all, Esc q D close.
/// The screen's keys; false for one it doesn't use (it does what it does on the columns).
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    if list_filter::key(ui, Screen::Durations, name) {
        let first = entries(&ui.folds, &items(ui, controller)).iter().position(|entry| matches!(entry, Entry::Item(_)));
        pick(ui, first.unwrap_or(0));
        return true;
    }
    if matches!(name, "Escape" | "q" | "D") {
        ui.overlay = None;
        return true;
    }
    if name == "y" {
        let index = match &ui.overlay {
            Some(Overlay::Durations { index, .. }) => *index,
            _ => 0,
        };
        let all = items(ui, controller);
        if let Some(text) = row_text(controller, entries(&ui.folds, &all).get(index).copied(), &all) {
            super::copy::put(ui.clipboard, controller, &text, "the picked row");
        }
        return true;
    }
    let Some(Overlay::Durations { index, .. }) = &ui.overlay else { return false };
    let act = {
        let all = items(ui, controller);
        let entries = entries(&ui.folds, &all);
        let last = entries.len().saturating_sub(1);
        match (name, entries.get(*index).copied()) {
            (fold::ALL_KEY, _) => Act::FoldAll,
            ("Enter" | "Space", Some(Entry::Group(kind))) => Act::Fold(kind),
            ("Space", Some(Entry::Item(at))) => Act::Fold(all[at].0),
            ("Enter", _) => Act::Map,
            ("j" | "DownArrow", _) => Act::Move(super::keys::wrapped(*index, 1, entries.len().max(1))),
            ("k" | "UpArrow", _) => Act::Move(super::keys::wrapped(*index, -1, entries.len().max(1))),
            ("Ctrl+D" | "PageDown", _) => Act::Move((*index + 10).min(last)),
            ("Ctrl+U" | "PageUp", _) => Act::Move(index.saturating_sub(10)),
            ("g" | "Home" | "<", _) => Act::Move(0),
            ("G" | "End" | ">", _) => Act::Move(last),
            _ => return false,
        }
    };
    match act {
        Act::Fold(kind) => toggle(ui, controller, kind),
        Act::FoldAll => fold_all(ui, controller),
        Act::Map => open_build(ui, controller),
        Act::Move(to) => pick(ui, to),
    }
    true
}

/// Picks entry `to`; its details grow in again when it's another.
fn pick(ui: &mut Ui, to: usize) {
    let now = ui.now;
    if let Some(Overlay::Durations { index, picked }) = &mut ui.overlay
        && *index != to
    {
        (*index, *picked) = (to, now);
    }
}

/// Folds group `kind`, or unfolds it, and picks its title.
fn toggle(ui: &mut Ui, controller: &Controller, kind: Kind) {
    ui.folds.toggle(LIST, kind.title(), ui.now);
    let title = entries(&ui.folds, &items(ui, controller)).iter().position(|entry| *entry == Entry::Group(kind));
    pick(ui, title.unwrap_or(0));
}

/// `z`: folds every group, or opens them all; the picked item's group's title is picked once it's folded.
fn fold_all(ui: &mut Ui, controller: &Controller) {
    let Some(Overlay::Durations { index, .. }) = &ui.overlay else { return };
    let was = {
        let all = items(ui, controller);
        entries(&ui.folds, &all).get(*index).copied()
    };
    let kinds: Vec<String> = grouped(ui, controller).iter().map(|(kind, _)| kind.title().to_string()).collect();
    ui.folds.all(LIST, &kinds, ui.now);
    let all = items(ui, controller);
    let entries = entries(&ui.folds, &all);
    let at = entries.iter().position(|entry| Some(*entry) == was).or_else(|| match was {
        Some(Entry::Item(at)) => {
            all.get(at).and_then(|(kind, _)| entries.iter().position(|entry| *entry == Entry::Group(*kind)))
        }
        _ => None,
    });
    pick(ui, at.unwrap_or(0));
}

/// Enter on a build (or a project built): its app's build as a map, as it was kept.
fn open_build(ui: &mut Ui, controller: &mut Controller) {
    let Some(Overlay::Durations { index, .. }) = &ui.overlay else { return };
    let picked = {
        let all = items(ui, controller);
        match entries(&ui.folds, &all).get(*index) {
            Some(Entry::Item(at)) => all.get(*at).map(|(kind, item)| (*kind, (*item).clone())),
            _ => None,
        }
    };
    let Some((kind, item)) = picked else { return };
    let app = match kind {
        Kind::Build => item.key.clone(),
        Kind::Project => item.key.split('/').next().unwrap_or_default().to_string(),
        _ => return,
    };
    if controller.build_run(&app).is_none() {
        controller
            .add_log(format!("No build map of {} kept yet: its next build makes one.", item.label), Hue::DarkGray);
        return;
    }
    ui.overlay = None;
    super::code::open_build(ui, controller, app);
}

/// A click on an item picks it; one on a group's title folds the group, or unfolds it.
pub fn click(ui: &mut Ui, controller: &Controller, target: Option<Target>) -> bool {
    if !matches!(ui.overlay, Some(Overlay::Durations { .. })) {
        return false;
    }
    let Some(Target::Item(at)) = target else { return false };
    match entries(&ui.folds, &items(ui, controller)).get(at) {
        Some(Entry::Group(kind)) => toggle(ui, controller, *kind),
        _ => pick(ui, at),
    }
    true
}

/// Whether the picked item's chart is still growing in (a group folding moves with every screen's, `fold`).
pub fn animating(ui: &Ui) -> bool {
    let Some(Overlay::Durations { picked, .. }) = &ui.overlay else { return false };
    ui.motion.enabled && !ui.reduced_motion && ui.now.saturating_duration_since(*picked) < GROW
}

/// How far the picked item's chart has grown: 1 at rest.
fn grown(ui: &Ui, picked: Instant) -> f64 {
    if !ui.motion.enabled || ui.reduced_motion {
        return 1.0;
    }
    super::motion::ease(ui.now.saturating_duration_since(picked).as_secs_f64() / GROW.as_secs_f64())
}

/// The trend in words: slower or faster by how much (a failed run has none; a small change is "≈").
fn change(trend: Option<&Trend>, nerd: bool) -> (String, C) {
    let Some(trend) = trend else { return (String::new(), C::DarkGray) };
    let percent = |change: f64| (change * 100.0).round().min(9999.0);
    match (trend.change, trend.notable()) {
        (None, _) => (String::new(), C::DarkGray),
        (Some(_), Some(change)) if change > 0.0 => {
            (format!("{} +{}%", icons::icon(nerd, Icon::Slower), percent(change)), C::Red)
        }
        (Some(_), Some(change)) => (format!("{} {}%", icons::icon(nerd, Icon::Faster), percent(change)), C::Green),
        (Some(_), None) => ("≈".to_string(), C::DarkGray),
    }
}

/// `label` in `cells` at most, cut with "…".
fn cut(label: &str, cells: usize) -> String {
    match label.width() > cells {
        true => format!("{}…", take_cells(label, cells.saturating_sub(1))),
        false => label.to_string(),
    }
}

/// An item's row: its name, a bar per run, the last run, the usual, the trend, in NERV mode its plate (`plates`), and
/// (with room) how many runs there are.
fn line(item: &Item, label: usize, bars: usize, (count, nerd): (bool, bool), plates: Option<Labels>) -> Vec<Seg> {
    let Some(trend) = trend(&item.runs) else { return Vec::new() };
    let mut segs = vec![seg(format!("  {} ", pad(&cut(&item.label, label), label)), C::Gray)];
    segs.extend(bar_segs(item, bars));
    segs.push(seg(format!("  {:>7}", format_duration(trend.last)), if trend.last_ok { C::White } else { C::Red }));
    segs.push(seg(format!("  {:>7}", trend.usual.map_or("–".to_string(), format_duration)), C::DarkGray));
    let (text, color) = change(Some(&trend), nerd);
    segs.push(seg(format!("  {}", pad(&text, 8)), color));
    if let Some(labels) = plates {
        segs.push(nerv::slowed(labels, trend.notable().filter(|change| *change > 0.0)));
    }
    if count {
        let runs = item.runs.len();
        segs.push(seg(format!("  {runs:>3} run{}", if runs == 1 { "" } else { "s" }), C::DarkGray));
    }
    segs
}

/// A group's title: its fold mark, its name and how many it holds; open, the columns' names, folded, how many got
/// slower or failed (fading in as it folds). A title wider than the names takes the runs' header's place.
fn group_line(ui: &Ui, kind: Kind, items: &[&Item], (label, bars): (usize, usize), runs: &str) -> Vec<Seg> {
    let title = format!("{} {} ({})", fold::mark(ui, LIST, kind.title()), nerv::group(ui, kind), items.len());
    let spills = title.width() > label + 2;
    let room = if spills { label + bars + SPILL } else { label + 2 };
    let mut segs = vec![seg(pad(&title, room), C::DarkCyan)];
    if !ui.folds.folded(LIST, kind.title()) {
        let header = match spills {
            true => format!("last  {:>7}", "usual"),
            false => format!(" {runs}  {:>7}  {:>7}", "last", "usual"),
        };
        segs.push(seg(header, C::DarkCyan));
        return segs;
    }
    let trends: Vec<Trend> = items.iter().filter_map(|item| trend(&item.runs)).collect();
    let slower = trends.iter().filter(|trend| trend.notable().is_some_and(|change| change > 0.0)).count();
    let failed = trends.iter().filter(|trend| !trend.last_ok).count();
    let mut summary = vec![seg(" folded", C::DarkGray)];
    if slower > 0 {
        summary.push(seg(format!(" · {} {slower} slower", icons::icon(ui.nerd, Icon::Slower)), C::Red));
    }
    if failed > 0 {
        summary.push(seg(format!(" · {failed} failed"), C::Red));
    }
    segs.extend(fold::summary(ui, LIST, kind.title(), summary));
    segs
}

/// One bar per run (the last `bars` of them), scaled to the slowest of those; a failed run's is red.
fn bar_segs(item: &Item, bars: usize) -> Vec<Seg> {
    let recent = &item.runs[item.runs.len().saturating_sub(bars)..];
    let max = recent.iter().map(|run| run.sec).fold(1.0, f64::max);
    let mut segs: Vec<Seg> = recent
        .iter()
        .map(|run| {
            let level = ((run.sec / max * (TALLEST as f64 + 0.999)).floor() as usize).min(TALLEST);
            seg(SPARKS[level].to_string(), if run.ok { C::DarkCyan } else { C::Red })
        })
        .collect();
    segs.push(seg(" ".repeat(bars - recent.len()), C::Gray));
    segs
}

/// The table: a title row per group and a row per item of an open group (each aimed at its entry, for a click); and
/// each entry's row in it - a group folding up or unfolding down shows as many of its rows as it has got to.
fn table(ui: &Ui, groups: Vec<(Kind, Vec<&Item>)>, width: usize) -> (Vec<Vec<Seg>>, Vec<usize>) {
    let (nerd, plates) = (ui.nerd, nerv_screens::labels(ui));
    let bars = width.saturating_sub(66).clamp(5, 20);
    let count = width >= COUNT_FROM;
    let fixed = bars + ROW_FIXED + if count { COUNT_CELLS } else { 0 } + nerv::plate_cells(ui);
    let floor = if plates.is_some() { PLATED_LABEL_FLOOR } else { LABEL_FLOOR };
    let label = width.saturating_sub(fixed).max(floor);
    let runs = pad(&if bars >= 11 { format!("last {bars} runs") } else { "runs".to_string() }, bars);
    let (mut rows, mut at_entry) = (Vec::new(), Vec::new());
    for (kind, items) in groups {
        let open = !ui.folds.folded(LIST, kind.title());
        rows.push(aim(group_line(ui, kind, &items, (label, bars), &runs), Target::Item(at_entry.len())));
        let title = rows.len() - 1;
        at_entry.push(title);
        let shown = fold::shown(ui, LIST, kind.title(), items.len());
        for (at, each) in items.into_iter().enumerate() {
            match (open, at < shown) {
                (true, true) => {
                    rows.push(aim(line(each, label, bars, (count, nerd), plates), Target::Item(at_entry.len())));
                    at_entry.push(rows.len() - 1);
                }
                (true, false) => at_entry.push(title),
                (false, true) => rows.push(line(each, label, bars, (count, nerd), plates)),
                (false, false) => {}
            }
        }
    }
    (rows, at_entry)
}

/// The picked item's chart: a column per run (as many of the last as fit), `height` rows tall in eighths, scaled to
/// the slowest of them and grown to `grown`; a failed run's in red, the last one bright.
fn chart(runs: &[Timed], width: usize, height: usize, grown: f64) -> Vec<Vec<Seg>> {
    let fit_runs = (width.saturating_sub(2) / 2).max(1);
    let recent = &runs[runs.len().saturating_sub(fit_runs)..];
    let max = recent.iter().map(|run| run.sec).fold(0.1, f64::max);
    let eighths: Vec<usize> =
        recent.iter().map(|run| ((run.sec / max * grown * (height * 8) as f64).round() as usize).max(1)).collect();
    (0..height)
        .map(|row| {
            let floor = (height - 1 - row) * 8;
            let mut line = vec![seg(" ", C::Gray)];
            for (at, (run, height)) in recent.iter().zip(&eighths).enumerate() {
                let filled = height.saturating_sub(floor).min(8);
                let block = if filled == 0 { " ".to_string() } else { SPARKS[filled - 1].to_string() };
                let color = match () {
                    _ if !run.ok => C::Red,
                    _ if at + 1 == recent.len() => C::Cyan,
                    _ => C::DarkCyan,
                };
                line.extend([seg(block, color), seg(" ", C::Gray)]);
            }
            line
        })
        .collect()
}

/// What's under way since `since`, counted up against its `usual`: red once past it.
fn running(now: Instant, since: Instant, usual: Option<f64>) -> Vec<Seg> {
    let seconds = now.saturating_duration_since(since).as_secs_f64();
    let over = usual.is_some_and(|usual| seconds > usual);
    let usual = usual.map_or(String::new(), |usual| format!(" · usual {}", format_duration(usual)));
    vec![seg(format!(" {RUNNING} {}{usual}", format_duration(seconds)), if over { C::Red } else { C::Cyan })]
}

/// When a run finished, as it was recorded: 05 Nov 10:42.
fn when(run: &Timed) -> String {
    let at = lazyrunner_core::time::as_written(&run.at);
    at.map_or_else(|| run.at.clone(), |at| at.strftime("%d %b %H:%M").to_string())
}

/// The picked item's details: its name and kind, its last and usual and the trend, its chart, and its runs, newest
/// first, as many as fit in `room`.
fn details(
    ui: &Ui,
    controller: &Controller,
    kind: Kind,
    item: &Item,
    width: usize,
    room: usize,
    picked: Instant,
) -> Vec<Vec<Seg>> {
    let mut out = vec![vec![
        seg(format!(" {}", item.label.to_uppercase()), C::White),
        seg(format!(" · {}", kind.title()), C::DarkCyan),
    ]];
    let since = controller.under_way(kind, &item.key);
    let usual = since.and_then(|_| trend(&item.runs)).and_then(|trend| trend.usual);
    if let Some(since) = since {
        let big = nerv::roomy(room, true);
        out.extend(nerv::elapsed(ui, since, usual, big).unwrap_or_else(|| vec![running(ui.now, since, usual)]));
    }
    if let Some(trend) = trend(&item.runs) {
        let usual = trend.usual.map_or("–".to_string(), format_duration);
        let (text, color) = change(Some(&trend), ui.nerd);
        let runs = item.runs.len();
        let big = since.is_none() && nerv::roomy(room, false);
        let run = (trend.last, trend.last_ok, big);
        if let Some(clock) = nerv::clock(ui, run, trend.usual, (text.clone(), color), runs) {
            out.extend(clock);
        } else {
            out.push(vec![
                seg(format!(" last {} · usual {usual} · ", format_duration(trend.last)), C::Gray),
                seg(if text.is_empty() { "–".into() } else { text }, color),
                seg(format!(" · {runs} run{}", if runs == 1 { "" } else { "s" }), C::DarkGray),
            ]);
        }
    }
    let slowest = item.runs.iter().map(|run| run.sec).fold(0.0, f64::max);
    out.extend([Vec::new(), vec![seg(format!(" {} the slowest", format_duration(slowest)), C::DarkGray)]]);
    let height = room.saturating_sub(DETAIL_FIXED + 2).clamp(2, CHART_ROWS);
    out.extend(chart(&item.runs, width, height, grown(ui, picked)));
    out.extend([vec![seg(" oldest … newest", C::DarkGray)], Vec::new(), vec![seg(" RUNS", C::DarkCyan)]]);
    let left = room.saturating_sub(out.len());
    for run in item.runs.iter().rev().take(left) {
        let (mark, color) = if run.ok { ("✓", C::Green) } else { ("× failed", C::Red) };
        out.push(vec![seg(format!(" {}  {:>7}  ", when(run), format_duration(run.sec)), C::Gray), seg(mark, color)]);
    }
    out
}

/// A picked group's details: its name and how many it holds, their last runs' time together, how to fold it, and
/// its slowest last runs, as many as fit in `room`.
fn group_details(kind: Kind, items: &[&Item], open: bool, nerd: bool, room: usize) -> Vec<Vec<Seg>> {
    let plural = if items.len() == 1 { "" } else { "s" };
    let mut ranked: Vec<(&Item, Trend)> = items.iter().filter_map(|item| Some((*item, trend(&item.runs)?))).collect();
    ranked.sort_by(|a, b| b.1.last.total_cmp(&a.1.last));
    let total: f64 = ranked.iter().map(|(_, trend)| trend.last).sum();
    let verb = if open { "folds" } else { "unfolds" };
    let mut out = vec![
        vec![
            seg(format!(" {}", kind.title().to_uppercase()), C::White),
            seg(format!(" · {} item{plural}", items.len()), C::DarkCyan),
        ],
        vec![seg(format!(" their last runs: {} in all", format_duration(total)), C::Gray)],
        vec![seg(format!(" Enter, Space or a click {verb} it"), C::DarkGray)],
        Vec::new(),
        vec![seg(" THE SLOWEST LAST", C::DarkCyan)],
    ];
    let left = room.saturating_sub(out.len());
    for (item, trend) in ranked.into_iter().take(left) {
        let (text, color) = change(Some(&trend), nerd);
        let last = if trend.last_ok { C::Gray } else { C::Red };
        out.push(vec![
            seg(
                format!(" {} {:>7}  ", pad(&cut(&item.label, GROUP_NAME), GROUP_NAME), format_duration(trend.last)),
                last,
            ),
            seg(text, color),
        ]);
    }
    out
}

/// The picked entry's details: an item's runs, or a group's slowest.
fn picked_details(
    ui: &Ui,
    controller: &Controller,
    all: &[(Kind, &Item)],
    entry: Entry,
    width: usize,
    room: usize,
    picked: Instant,
) -> Vec<Vec<Seg>> {
    match entry {
        Entry::Item(at) => {
            all.get(at).map_or_else(Vec::new, |(kind, item)| details(ui, controller, *kind, item, width, room, picked))
        }
        Entry::Group(kind) => {
            let members: Vec<&Item> = all.iter().filter(|(of, _)| *of == kind).map(|(_, item)| *item).collect();
            group_details(kind, &members, !ui.folds.folded(LIST, kind.title()), ui.nerd, room)
        }
    }
}

/// The header: the view, how many items, the one that got the most slower, and how many groups are folded.
fn header(all: &[(Kind, &Item)], folded: usize, nerd: bool) -> Vec<Seg> {
    let mut segs = Vec::new();
    let plural = if all.len() == 1 { "" } else { "s" };
    segs.push(seg(format!("  {} item{plural}", all.len()), C::Gray));
    let slower = all
        .iter()
        .filter_map(|(_, item)| Some((item, trend(&item.runs)?.notable()?)))
        .filter(|(_, change)| *change > 0.0)
        .max_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((item, change)) = slower {
        let icon = icons::icon(nerd, Icon::Slower);
        segs.push(seg(format!(" · slowed down most: {} {icon} +{}%", item.label, (change * 100.0).round()), C::Red));
    }
    if folded > 0 {
        let plural = if folded == 1 { "" } else { "s" };
        segs.push(seg(format!(" · {folded} group{plural} folded"), C::DarkGray));
    }
    segs
}

/// The rows that fit in `room`, the `selected` one in view.
fn window(rows: &[Vec<Seg>], selected: usize, room: usize) -> Vec<Vec<Seg>> {
    if rows.len() <= room {
        return rows.to_vec();
    }
    let first = selected.saturating_sub(room / 2).min(rows.len() - room);
    rows[first..first + room].to_vec()
}

/// The row lit across, as the selection bar is.
fn light(row: &mut [Seg]) {
    for part in row.iter_mut().filter(|part| part.bg.is_none()) {
        part.bg = Some(C::FocusBack);
        if matches!(part.fg, C::Gray | C::DarkGray | C::White | C::DarkCyan) {
            part.fg = C::FocusText;
        }
    }
}

/// The view: its header and keys, then the table beside (or above) the picked entry's details.
pub fn rows(ui: &mut Ui, controller: &Controller, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(Overlay::Durations { index, picked }) = &ui.overlay else { return Vec::new() };
    let (index, picked) = (*index, *picked);
    let all = items(ui, controller);
    let entries = entries(&ui.folds, &all);
    let index = index.min(entries.len().saturating_sub(1));
    let Some(&entry) = entries.get(index) else { return Vec::new() };
    let beside = cells >= BESIDE_FROM;
    let table_width = if beside { cells.saturating_sub(DETAIL_WIDTH + 3) } else { cells };
    let groups = grouped(ui, controller);
    let folded = ui.folds.count(LIST, groups.iter().map(|(kind, _)| kind.title()));
    let (mut table, at_entry) = table(ui, groups, table_width);
    let row = at_entry.get(index).copied().unwrap_or(0);
    let bar = ui.motion.bar(row, ui.now);
    if let Some(line) = table.get_mut(bar) {
        light(line);
    }
    let mut keys = super::viewbar::keys(list_filter::hint(ui, Screen::Durations).unwrap_or(KEYS), cells);
    keys.extend(list_filter::line(ui, Screen::Durations));
    let body = rows.saturating_sub(2 + keys.len());
    let mut out = vec![header(&all, folded, ui.nerd)];
    out.extend(keys);
    out.push(Vec::new());
    if beside {
        let table = window(&table, row, body);
        let details = picked_details(ui, controller, &all, entry, DETAIL_WIDTH, body, picked);
        for at in 0..body {
            let mut line = fit(table.get(at).cloned().unwrap_or_default(), table_width);
            line.push(seg(" │ ", C::DarkGray));
            line.extend(fit(details.get(at).cloned().unwrap_or_default(), DETAIL_WIDTH));
            out.push(line);
        }
    } else {
        let room = table.len().min(body / 2).max(3);
        out.extend(window(&table, row, room));
        out.push(vec![seg("─".repeat(cells), C::DarkGray)]);
        out.extend(picked_details(ui, controller, &all, entry, cells, body.saturating_sub(room + 1), picked));
    }
    out.truncate(rows);
    out.into_iter().map(|line| aim(fit(line, cells), Target::Box)).collect()
}
