//! The worktree list's databases (#36, 1.159.0). A worktree whose lazyrunner uses a database another checkout's
//! lazyrunner uses too says `shares Shop with main` - with `· migrations differ` in amber when one has migrations the
//! other hasn't - and an amber line down the list's side joins the rows that share, pulsing once as it first shows.
//! `c` copies the database for the picked worktree: its row shows the copy filling a bar, a highlight running along
//! it; once made, the bar collapses into a `⧉ copy` chip that pops in. A copy the worktree no longer uses (dropped,
//! or "use main's database again") dissolves. With reduced motion nothing moves: the values change in place. A
//! worktree removed with a copy left on its server is offered to drop it - a yes of its own, `y`, never `Enter`.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::worktrees::{self, Entry};
use ratatui::style::{Color, Modifier, Style};

use super::actions::{Action, Run, action};
use super::migrations::{Confirm, Risk, SavePointYes};
use super::motion::ease;
use super::seg::{Seg, on, seg, styled};
use super::theme::C;
use super::{Overlay, Ui};

/// The copy's chip: its text, and the cells it takes.
const CHIP: &str = " ⧉ copy ";
/// The copy's bar: its cells, a whole one and its eighths, the track beyond what's done.
const BAR_CELLS: usize = 12;
const FULL: &str = "█";
const EIGHTHS: [&str; 8] = ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"];
const TRACK: &str = "─";
/// The highlight runs a cell this often, and rests this many cells past the bar's end before it starts again.
const RUN_STEP: Duration = Duration::from_millis(45);
const RUN_REST: usize = 4;
/// Once made, the bar collapses into the chip over this long; then the chip pops from `POP_SCALE` to its size.
const COLLAPSE: Duration = Duration::from_millis(80);
const POP: Duration = Duration::from_millis(120);
const POP_SCALE: f64 = 1.3;
/// A chip that goes steps through these colours, this long each.
const DISSOLVE: [C; 3] = [C::Cyan, C::DarkCyan, C::DarkGray];
const DISSOLVE_STEP: Duration = Duration::from_millis(50);
/// The sharing line pulses once, this long, as it first shows.
const PULSE: Duration = Duration::from_millis(200);
/// The line down the side of the rows that share: their first, those between, their last.
const LINE_TOP: &str = "┌";
const LINE_MIDDLE: &str = "│";
const LINE_BOTTOM: &str = "└";
/// The cells the list widens by while a row has a database part, so it fits beside the path.
const PART_CELLS: usize = 48;

/// While the list shows, the worktrees' copies are read again this often.
const READ_EVERY: Duration = Duration::from_secs(1);
/// Where a pulse starts when the theme gives no colours: white.
const LIT: (u8, u8, u8) = (255, 255, 255);

/// What moves in the list's database part: the chips shown last frame (each with when it came and whether it came
/// from a bar), those going, the worktree a copy ran for, when the sharing line first showed.
#[derive(Debug, Default)]
pub struct Motion {
    open: bool,
    chips: HashMap<String, Option<(Instant, bool)>>,
    leaving: HashMap<String, Instant>,
    copying: Option<String>,
    copy_seen: Option<Instant>,
    line: Option<Option<Instant>>,
}

fn moving(ui: &Ui) -> bool {
    ui.motion.enabled && !ui.reduced_motion
}

/// How far `length` has gone since `at`, 0 to 1; done without motion.
fn gone(ui: &Ui, at: Instant, length: Duration) -> f64 {
    if !moving(ui) {
        return 1.0;
    }
    (ui.now.saturating_duration_since(at).as_secs_f64() / length.as_secs_f64()).min(1.0)
}

/// Each tick: a removed worktree's copy offered to drop; while the list shows, the copies read again and what
/// changed since the last frame noted - a chip that came pops, one that went dissolves, sharing that began pulses.
pub fn tick(ui: &mut Ui, controller: &mut Controller) {
    offer_drop(ui, controller);
    if !matches!(ui.overlay, Some(Overlay::Worktrees { .. })) {
        ui.worktree_db = Motion::default();
        return;
    }
    controller.read_copies(READ_EVERY);
    let now = ui.now;
    let entries: Vec<&Entry> = controller.worktrees.entries.iter().flatten().collect();
    let chips: Vec<String> = entries
        .iter()
        .filter(|entry| controller.copy_at(&entry.worktree.path).is_some_and(|record| record.active))
        .map(|entry| worktrees::normal(&entry.worktree.path))
        .collect();
    let sharing = entries.iter().any(|entry| !controller.sharing_of(&entry.worktree.path).is_empty());
    let copying = controller.copying().map(|(root, _)| worktrees::normal(root));
    let motion = &mut ui.worktree_db;
    let first = !std::mem::replace(&mut motion.open, true);
    for path in &chips {
        let collapsed = motion.copying.as_deref() == Some(path.as_str());
        motion.chips.entry(path.clone()).or_insert_with(|| (!first).then_some((now, collapsed)));
    }
    let went: Vec<String> = motion.chips.keys().filter(|path| !chips.contains(path)).cloned().collect();
    for path in went {
        motion.chips.remove(&path);
        motion.leaving.insert(path, now);
    }
    let dissolve = DISSOLVE_STEP.saturating_mul(DISSOLVE.len() as u32);
    motion.leaving.retain(|_, at| now.saturating_duration_since(*at) < dissolve);
    if copying.is_some() && motion.copying != copying {
        motion.copy_seen = Some(now);
    }
    motion.copying = copying;
    motion.line = match (sharing, motion.line) {
        (false, _) => None,
        (true, None) => Some((!first).then_some(now)),
        (true, kept) => kept,
    };
}

/// Whether anything in it moves: a bar, a chip coming or going, the line's pulse.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    if !moving(ui) || !matches!(ui.overlay, Some(Overlay::Worktrees { .. })) {
        return false;
    }
    let motion = &ui.worktree_db;
    let since = |at: &Instant| ui.now.saturating_duration_since(*at);
    let popping = motion.chips.values().flatten().any(|(at, _)| since(at) < COLLAPSE + POP);
    let pulsing = motion.line.flatten().is_some_and(|at| since(&at) < PULSE);
    controller.copying().is_some() || popping || pulsing || !motion.leaving.is_empty()
}

/// How much wider the list is for its rows' database parts: none while no row has one.
pub fn cells(ui: &Ui, controller: &Controller, list: &[&Entry]) -> usize {
    let has_part = |entry: &&&Entry| {
        let path = &entry.worktree.path;
        controller.copy_at(path).is_some_and(|record| record.active)
            || ui.worktree_db.leaving.contains_key(&worktrees::normal(path))
            || !controller.sharing_of(path).is_empty()
    };
    if controller.copying().is_some() || list.iter().any(|entry| has_part(&entry)) { PART_CELLS } else { 0 }
}

/// The row's database part, before its path: the copy's bar while it's made, the chip of the copy it uses (or one
/// going), what it shares and with whom.
pub fn status(ui: &Ui, controller: &Controller, entry: &Entry) -> Vec<Seg> {
    let path = &entry.worktree.path;
    let key = worktrees::normal(path);
    let mut segs = Vec::new();
    if let Some((_, done)) = controller.copying().filter(|(root, _)| worktrees::same_path(root, path)) {
        segs.extend(bar(ui, done));
    } else if controller.copy_at(path).is_some_and(|record| record.active) {
        segs.extend(chip(ui, ui.worktree_db.chips.get(&key).copied().flatten()));
    } else if let Some(at) = ui.worktree_db.leaving.get(&key) {
        segs.push(dissolving(ui, *at));
    }
    if let Some(sharer) = controller.sharing_of(path).into_iter().next() {
        segs.push(seg(format!("shares {} with {}", sharer.database, sharer.name), C::Gray));
        if sharer.migrations_differ {
            segs.push(seg(" · migrations differ", C::Yellow));
        }
        segs.push(seg(" ", C::Gray));
    }
    segs
}

/// `copying ▕███▌──────▏ 30%`: the copy's share done, a whole cell and its eighths; a highlight runs along what's
/// done while motion runs.
fn bar(ui: &Ui, done: f64) -> Vec<Seg> {
    let eighths = (done * (BAR_CELLS * EIGHTHS.len()) as f64).round() as usize;
    let (whole, part) = (eighths / EIGHTHS.len(), eighths % EIGHTHS.len());
    let started = ui.worktree_db.copy_seen.filter(|_| moving(ui));
    let lit = started.map(|at| {
        let steps = ui.now.saturating_duration_since(at).as_millis() / RUN_STEP.as_millis();
        (steps as usize) % (whole + RUN_REST)
    });
    let mut segs = vec![seg("copying ", C::Cyan), seg("▕", C::DarkGray)];
    segs.extend((0..whole).map(|cell| seg(FULL, if lit == Some(cell) { C::White } else { C::Cyan })));
    if part > 0 {
        segs.push(seg(EIGHTHS[part], C::Cyan));
    }
    let shown = whole + usize::from(part > 0);
    segs.push(seg(TRACK.repeat(BAR_CELLS.saturating_sub(shown)), C::DarkGray));
    segs.push(seg(format!("▏ {:>3}% ", (done * 100.0).round() as u32), C::DarkGray));
    segs
}

/// The `⧉ copy` chip: once its bar collapsed into it, popping from a little larger to its size.
fn chip(ui: &Ui, came: Option<(Instant, bool)>) -> Vec<Seg> {
    let cells = CHIP.chars().count();
    let Some((at, collapsed)) = came.filter(|_| moving(ui)) else {
        return vec![on(CHIP, C::Black, C::Cyan), seg(" ", C::Gray)];
    };
    let since = ui.now.saturating_duration_since(at);
    if collapsed && since < COLLAPSE {
        let left = 1.0 - ease(since.as_secs_f64() / COLLAPSE.as_secs_f64());
        let wide = cells + ((BAR_CELLS + 2).saturating_sub(cells) as f64 * left).round() as usize;
        return vec![seg(FULL.repeat(wide), C::Cyan), seg(" ", C::Gray)];
    }
    let popped = if collapsed { since.saturating_sub(COLLAPSE) } else { since };
    let share = ease(popped.as_secs_f64() / POP.as_secs_f64());
    let scale = POP_SCALE - (POP_SCALE - 1.0) * share;
    let extra = ((scale - 1.0) * cells as f64).round() as usize;
    let (before, after) = (extra / 2, extra - extra / 2);
    let text = format!("{}{CHIP}{}", " ".repeat(before), " ".repeat(after));
    let style = if extra > 0 { Modifier::BOLD } else { Modifier::empty() };
    let mut popping = on(text, C::Black, C::Cyan);
    popping.style = (extra > 0).then(|| chip_style(ui, style));
    vec![popping, seg(" ", C::Gray)]
}

/// The chip's colours as a style of their own, bold while it pops.
fn chip_style(ui: &Ui, modifier: Modifier) -> Style {
    ui.theme.style(C::Black, Some(C::Cyan)).add_modifier(modifier)
}

/// A chip on its way out: its colour steps down to the dim one, then it's gone.
fn dissolving(ui: &Ui, at: Instant) -> Seg {
    let step = (gone(ui, at, DISSOLVE_STEP.saturating_mul(DISSOLVE.len() as u32)) * DISSOLVE.len() as f64) as usize;
    match DISSOLVE.get(step) {
        Some(color) => on(CHIP, C::Black, *color),
        None => seg(" ".repeat(CHIP.chars().count()), C::Gray),
    }
}

/// The line down the side of the rows that share a database (`list` as the rows show): for each row, its cell of the
/// line, or none outside it. It pulses once as it first shows, then stays.
pub fn gutters(ui: &Ui, controller: &Controller, list: &[&Entry]) -> Vec<Option<Seg>> {
    let sharing: Vec<usize> = list
        .iter()
        .enumerate()
        .filter(|(_, entry)| !controller.sharing_of(&entry.worktree.path).is_empty())
        .map(|(at, _)| at)
        .collect();
    let (Some(&first), Some(&last)) = (sharing.first(), sharing.last()) else { return vec![None; list.len()] };
    let color = line_color(ui);
    (0..list.len())
        .map(|at| {
            let cell = match at {
                _ if first == last => return None,
                _ if at == first => LINE_TOP,
                _ if at == last => LINE_BOTTOM,
                _ if at > first && at < last => LINE_MIDDLE,
                _ => return None,
            };
            Some(color.clone().into_seg(cell))
        })
        .collect()
}

/// The line's colour: amber, lit a moment as it first shows.
#[derive(Clone)]
enum LineColor {
    Theme(C),
    Mixed(Color),
}

impl LineColor {
    fn into_seg(self, cell: &str) -> Seg {
        match self {
            Self::Theme(color) => seg(cell, color),
            Self::Mixed(color) => styled(cell, Style::new().fg(color)),
        }
    }
}

fn line_color(ui: &Ui) -> LineColor {
    let pulse = ui.worktree_db.line.flatten().map(|at| gone(ui, at, PULSE)).filter(|share| *share < 1.0);
    let (Some(share), Some(amber)) = (pulse, ui.theme.rgb(C::Yellow)) else { return LineColor::Theme(C::Yellow) };
    let lit = ui.theme.rgb(C::White).unwrap_or(LIT);
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * ease(share)).round() as u8;
    LineColor::Mixed(Color::Rgb(mix(lit.0, amber.0), mix(lit.1, amber.1), mix(lit.2, amber.2)))
}

/// `c` on a worktree: a copy of the database it uses, made for it; why not, said in the log.
pub fn copy(controller: &mut Controller, entry: &Entry) {
    if let Err(why) = controller.copy_database_for(&entry.worktree.path) {
        controller.add_log(format!("{}: {why}", entry.worktree.name()), Hue::Yellow);
    }
}

/// A removed worktree left a copy on its server: asked whether it's dropped too - `y` only, `Enter` keeps it.
fn offer_drop(ui: &mut Ui, controller: &mut Controller) {
    if matches!(ui.overlay, Some(Overlay::Confirm(_))) {
        return;
    }
    let Some((root, record)) = controller.worktree_db.left.take() else { return };
    let name = root.file_name().map_or_else(|| root.display().to_string(), |name| name.to_string_lossy().into());
    let lines = vec![
        format!("Drop {name}'s database copy too?"),
        format!("{} @ {} stays on the server after its worktree went.", record.copy, record.server),
        "y drops it - its data can't be brought back. Enter or n keeps it.".into(),
    ];
    let yes = SavePointYes::DropWorktreeCopy(root);
    if ui.overlay.is_some() {
        ui.behind = ui.overlay.take();
    }
    let confirm = Confirm { lines, jobs: Vec::new(), risk: Risk::LosesData, save_point: Some(yes) };
    ui.overlay = Some(Overlay::Confirm(Box::new(confirm)));
}

/// A yes on the drop: the removed worktree's copy dropped in the background.
pub fn drop_left(controller: &mut Controller, root: &Path) -> Result<(), String> {
    controller.drop_worktree_copy(root).map(drop)
}

/// The palette's database actions, in a linked worktree: a copy made for it (or, unused, in use again), and main's
/// database again while it uses its copy.
pub fn actions(controller: &Controller) -> Vec<Action> {
    if !controller.in_linked_worktree() {
        return Vec::new();
    }
    let copy = controller.database_copy();
    let (label, hint) = match &copy {
        Some(record) if record.active => return vec![shared_action(&record.copy)],
        Some(record) => ("Use this worktree's copy again", format!("{} - its apps restart on it", record.copy)),
        None => ("Copy the database for this worktree", "backup and restore - main's stays as it is".to_string()),
    };
    vec![action("Tools", "", label, &hint, Run::WorktreeDatabaseCopy)]
}

fn shared_action(copy: &str) -> Action {
    let hint = format!("{copy} stays on the server - its apps restart on main's");
    action("Tools", "", "Use main's database again", &hint, Run::WorktreeDatabaseShared)
}

/// A database action of the palette's, run: why not, said in the log.
pub fn run(controller: &mut Controller, run: &Run) {
    if let Some(Err(why)) = act(controller, run) {
        controller.add_log(why, Hue::Yellow);
    }
}

/// What a database action did, or why not - none for another action.
pub fn act(controller: &mut Controller, run: &Run) -> Option<Result<String, String>> {
    Some(match run {
        Run::WorktreeDatabaseCopy if controller.database_copy().is_some() => controller.use_database_copy(),
        Run::WorktreeDatabaseCopy => {
            let root = controller.root.clone();
            controller.copy_database_for(&root)
        }
        Run::WorktreeDatabaseShared => controller.use_shared_database(),
        _ => return None,
    })
}
