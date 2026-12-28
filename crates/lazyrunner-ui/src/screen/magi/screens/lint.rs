//! Lint (`I`) in NERV mode, as 構文検査 · LINT: over its projects a wall of slabs, one each in the list's order and a
//! click away - shut when it's clean, amber when it only warns, split open and red with its errors, bolted shut and
//! LOCKED when it can't lint, dashed while nothing is known of it. While a run lints, the projects that wait stand
//! open, a light runs along the one linting, and each shuts (or stays open, red) as its result lands. One or two
//! projects make no wall: each has a `╔═╗` plate instead.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::lint::{Level, LintResult, Status, Target as Project};
use unicode_width::UnicodeWidthStr;

use super::super::super::lint::Tab;
use super::super::super::mouse::Target;
use super::super::super::seg::{Seg, aim, pad, seg, styled};
use super::super::super::theme::C;
use super::super::super::{Overlay, Ui, stack};
use super::super::canvas::{Rgb, hue, mix};
use super::super::motion::{ease, progress, within};
use super::super::nerv;
use super::super::poly::{ACROSS, RISING};
use super::{labels, pair, plate_box};

/// A wall from this many projects on; plates for the fewer.
const WALL_FROM: usize = 3;
/// A slab's rows: its edge, its project, its state, its edge.
const HIGH: usize = 4;
/// The cells inside a slab, at least and at most, those round its name, and those a slab takes besides.
const INSIDE: (usize, usize) = (14, 20);
const MARGIN: usize = 2;
const SIDES: usize = 3;
/// The cells left of the wall's lowest row.
const LEFT: usize = 1;
/// The wall is one row of slabs from this many rows of list on, two from more, and the plates come from fewer.
const WALL_ROWS: [usize; 2] = [10, 20];
const PLATE_ROWS: usize = 8;
/// The cells of a plate besides its name and its state.
const FRAME: usize = 7;
/// A slab's edge: shut, bolted, and while nothing is known.
const BOLTED: char = '═';
const DASHED: char = '╌';
/// How much of its edges a slab standing open misses, and how long it takes to open or shut.
const OPEN: f64 = 0.5;
const SHUTS: Duration = Duration::from_millis(450);
/// The light along a slab linting: how fast it runs and how far it trails, in cells.
const LIGHT: f64 = 24.0;
const TRAIL: f64 = 7.0;

/// How a project stands: what its last result says, or the run's doing with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Unknown,
    Waiting,
    Linting,
    Clean,
    Warned(usize),
    Errors(usize),
    /// It failed without a finding to show for it.
    Failed,
    Locked,
    Stopped,
}

impl State {
    fn of(controller: &Controller, project: &Project) -> Self {
        match controller.lint_results().get(&project.key) {
            _ if controller.lint_running() == Some(project.key.as_str()) => Self::Linting,
            _ if controller.lint_waits(&project.key) => Self::Waiting,
            Some(result) => Self::found(result),
            None => Self::Unknown,
        }
    }

    fn found(result: &LintResult) -> Self {
        let (errors, warnings) = (result.count(Level::Error), result.count(Level::Warning));
        match result.status {
            Status::SetupError => Self::Locked,
            Status::Cancelled => Self::Stopped,
            _ if errors > 0 => Self::Errors(errors),
            Status::Failed => Self::Failed,
            _ if warnings > 0 => Self::Warned(warnings),
            Status::Passed => Self::Clean,
        }
    }

    /// What it says, in Japanese and in English.
    fn words(self) -> (&'static str, String) {
        let counted = |count: usize, what: &str| format!("{count} {what}{}", if count == 1 { "" } else { "S" });
        match self {
            Self::Unknown => ("未検査", "NOT LINTED".into()),
            Self::Waiting => ("待機", "WAITING".into()),
            Self::Linting => ("検査中", "LINTING".into()),
            Self::Clean => ("合格", "CLEAN".into()),
            Self::Warned(count) => ("注意", counted(count, "WARNING")),
            Self::Errors(count) => ("不合格", counted(count, "ERROR")),
            Self::Failed => ("不合格", "FAILED".into()),
            Self::Locked => ("施錠", "LOCKED".into()),
            Self::Stopped => ("中止", "STOPPED".into()),
        }
    }

    fn color(self) -> Rgb {
        match self {
            Self::Unknown | Self::Stopped => hue::accent_dim(),
            Self::Waiting => hue::accent(),
            Self::Linting => hue::calm(),
            Self::Clean => hue::good(),
            Self::Warned(_) | Self::Locked => hue::busy(),
            Self::Errors(_) | Self::Failed => hue::bad(),
        }
    }

    /// Whether its slab stands open.
    fn open(self) -> bool {
        matches!(self, Self::Waiting | Self::Linting | Self::Errors(_) | Self::Failed)
    }

    fn edge(self) -> char {
        match self {
            Self::Locked => BOLTED,
            Self::Unknown | Self::Stopped => DASHED,
            _ => ACROSS,
        }
    }
}

/// A project's state as last seen, the one before, and when it changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slab {
    state: State,
    before: State,
    at: Option<Instant>,
}

/// The projects' slabs, by key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wall(BTreeMap<String, Slab>);

impl Wall {
    /// The wall as the projects stand now: one that changed moves from what it was, one first seen just stands. None
    /// outside NERV mode.
    pub fn seen(&self, ui: &Ui, controller: &Controller) -> Option<Self> {
        labels(ui)?;
        let slab = |project: &Project| {
            let state = State::of(controller, project);
            match self.0.get(&project.key) {
                Some(slab) if slab.state == state => *slab,
                Some(slab) => Slab { state, before: slab.state, at: Some(ui.now) },
                None => Slab { state, before: state, at: None },
            }
        };
        Some(Self(controller.lint_targets().iter().map(|project| (project.key.clone(), slab(project))).collect()))
    }
}

/// Whether a slab opens or shuts this frame.
pub fn moving(ui: &Ui) -> bool {
    let Some(Overlay::Lint(view)) = &ui.overlay else { return false };
    let listed = view.tab == Tab::Projects && view.findings.is_none();
    let moves = view.wall.0.values().any(|slab| within(slab.at, SHUTS, ui.now));
    listed && moves && stack::moving(ui) && labels(ui).is_some()
}

/// What's over the projects' list, for those of its rows that show (`shown`, by place) with the `picked` one's page
/// in view: the wall, or the plates of one or two - none outside NERV mode or without room.
pub fn over(
    ui: &Ui,
    controller: &Controller,
    wall: &Wall,
    (shown, picked): (&[usize], usize),
    (cells, room): (usize, usize),
) -> Vec<Vec<Seg>> {
    let projects = controller.lint_targets();
    let slabs: Vec<(usize, &str, Slab)> = shown
        .iter()
        .filter_map(|at| projects.get(*at).map(|project| (*at, project)))
        .filter_map(|(at, project)| Some((at, project.name.as_str(), *wall.0.get(&project.key)?)))
        .collect();
    if labels(ui).is_none() || slabs.is_empty() {
        return Vec::new();
    }
    if projects.len() < WALL_FROM {
        return if room >= PLATE_ROWS { plates(ui, &slabs, cells) } else { Vec::new() };
    }
    let high = WALL_ROWS.iter().filter(|rows| room >= **rows).count();
    let inside = inside(projects);
    let across = cells.saturating_sub(LEFT + HIGH - 1) / (inside + SIDES);
    if high * across == 0 {
        return Vec::new();
    }
    let page = slabs.iter().position(|(at, ..)| *at == picked).unwrap_or(0) / (high * across);
    let on_page = slabs.chunks(high * across).nth(page).unwrap_or_default();
    let mut lines: Vec<Vec<Seg>> = on_page.chunks(across).flat_map(|row| slab_row(ui, row, picked, inside)).collect();
    let rest = slabs.len() - on_page.len();
    lines.push(if rest > 0 { vec![seg(format!(" … +{rest} more in the list"), C::DarkGray)] } else { Vec::new() });
    lines
}

/// The cells inside each slab: the longest name's, within bounds.
fn inside(projects: &[Project]) -> usize {
    let longest = projects.iter().map(|project| project.name.width()).max().unwrap_or(0);
    (longest + MARGIN).clamp(INSIDE.0, INSIDE.1)
}

/// A row of slabs, leaning into each other, each a click on its project.
fn slab_row(ui: &Ui, slabs: &[(usize, &str, Slab)], picked: usize, inside: usize) -> Vec<Vec<Seg>> {
    let mut lines: Vec<Vec<Seg>> = (0..HIGH).map(|row| vec![seg(" ".repeat(LEFT + HIGH - 1 - row), C::Gray)]).collect();
    for (at, name, slab) in slabs {
        for (line, drawn) in lines.iter_mut().zip(drawn(ui, name, *slab, (inside, *at == picked))) {
            line.extend(aim(drawn, Target::Item(*at)));
            line.push(seg(" ", C::Gray));
        }
    }
    lines
}

/// A slab's rows, `inside` cells between its sides: its name bright when it's the `picked` one.
fn drawn(ui: &Ui, name: &str, slab: Slab, (inside, picked): (usize, bool)) -> [Vec<Seg>; HIGH] {
    let through = ease(progress(slab.at, SHUTS, ui.now, !stack::moving(ui)));
    let color = mix(slab.before.color(), slab.state.color(), through);
    let wide = |state: State| if state.open() { OPEN } else { 0.0 };
    let gap = wide(slab.before) + (wide(slab.state) - wide(slab.before)) * through;
    let edge = edge(ui, slab.state, (inside, (gap * inside as f64).round() as usize), color);
    let side = || styled(RISING.to_string(), nerv::style(ui, color, false));
    let written = |words: &str, color: Rgb, bold: bool| {
        let words = super::super::cut(words, inside - MARGIN);
        vec![side(), styled(pad(&format!(" {words}"), inside), nerv::style(ui, color, bold)), side()]
    };
    let name_color = if picked { hue::bright() } else { hue::accent() };
    let edged = || std::iter::once(side()).chain(edge.clone()).chain([side()]).collect();
    [edged(), written(&name.to_uppercase(), name_color, picked), written(&slab.state.words().1, color, true), edged()]
}

/// A slab's edge `inside` cells wide with a `gap` in its middle, a light running along it while it lints.
fn edge(ui: &Ui, state: State, (inside, gap): (usize, usize), color: Rgb) -> Vec<Seg> {
    let from = (inside - gap) / 2;
    let glyph = |at: usize| if (from..from + gap).contains(&at) { ' ' } else { state.edge() };
    if state != State::Linting || !stack::moving(ui) {
        let line: String = (0..inside).map(glyph).collect();
        return vec![styled(line, nerv::style(ui, color, false))];
    }
    let head = (ui.seconds() * LIGHT) % (inside as f64 + TRAIL);
    let lit = |at: usize| {
        let behind = head - at as f64;
        if (0.0..TRAIL).contains(&behind) { 1.0 - behind / TRAIL } else { 0.0 }
    };
    let cell = |at: usize| styled(glyph(at).to_string(), nerv::style(ui, mix(color, hue::bright(), lit(at)), false));
    (0..inside).map(cell).collect()
}

/// One or two projects' plates side by side, each with its name and how it stands.
fn plates(ui: &Ui, slabs: &[(usize, &str, Slab)], cells: usize) -> Vec<Vec<Seg>> {
    let labels = labels(ui).unwrap_or_default();
    let most = (cells.saturating_sub(LEFT) / slabs.len()).saturating_sub(1);
    let mut lines = vec![vec![seg(" ".repeat(LEFT), C::Gray)]; HIGH - 1];
    for (at, name, slab) in slabs {
        let (japanese, english) = slab.state.words();
        let state = pair(labels, (japanese, &english));
        let name = super::super::cut(&name.to_uppercase(), most.saturating_sub(state.width() + FRAME));
        let words = format!(" {name}   {state} ");
        let through = ease(progress(slab.at, SHUTS, ui.now, !stack::moving(ui)));
        let color = mix(slab.before.color(), slab.state.color(), through);
        let plate = plate_box(ui, &words, color, (words.width() + 2).min(most));
        for (line, drawn) in lines.iter_mut().zip(plate) {
            line.extend(aim(drawn, Target::Item(*at)));
            line.push(seg(" ", C::Gray));
        }
    }
    lines.push(Vec::new());
    lines
}
