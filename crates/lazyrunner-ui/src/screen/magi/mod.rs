//! MAGI mode: three old computers vote on whether all is well. A mode, not a screen - `Alt+3` turns it on over the
//! columns and the Tests screen, and again off. Over the columns it shows the verdict (screen A, [`check`]), over the
//! Tests screen the defense screen (screen B, [`defense`]) with every Tests key still working; it stays on going from
//! one to the other, and is forgotten when lazyrunner ends. It's in no list of keys or actions: typing `magi` whole
//! in the palette finds it, and the key editor names it once it has been opened.

pub mod canvas;
pub mod check;
pub mod defense;
pub mod labels;
pub mod layout;
pub mod mosaic;
pub mod motion;
pub mod poly;
pub mod rings;
pub mod verdict;

use std::time::Instant;

use lazyrunner_core::run::Controller;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::actions::Run;
use super::{Overlay, Ui};
use canvas::{Canvas, ORANGE, WHITE};
use check::Geometry;
use labels::Labels;
use motion::{Face, Moves, ease, progress, within};
use verdict::{Board, Deal, Facts, Vote};

/// The least room MAGI draws in; below it, a line saying so.
pub const SMALLEST: (u16, u16) = (60, 16);
/// The power-down: the picture squashing to a line, then the line to nothing.
const SQUASH: f64 = 0.6;

/// MAGI mode's state, for the session.
#[derive(Clone, Debug, Default)]
pub struct Magi {
    pub on: bool,
    /// Opened this session: the key editor names it.
    pub seen: bool,
    /// By statement or by app (`m`), kept while lazyrunner runs.
    pub deal: Deal,
    /// The panel picked, and the page of a cluster's apps.
    pub pick: usize,
    pub page: usize,
    pub labels: Option<Labels>,
    pub moves: Moves,
    /// The screen last drawn, whether the opening has played since it was turned on, and the size drawn in.
    face: Option<Face>,
    booted: bool,
    size: (usize, usize),
    /// Screen B raised by a test run (it goes back when the run ends), and whether tests ran last frame.
    auto: bool,
    testing: bool,
    raised: Option<Instant>,
    cache: Cache,
}

/// What a frame needn't work out again: the facts and the board while their fingerprint stays, screen A's geometry
/// while the size and the panels stay, the rings' dots, and the surface's room.
#[derive(Clone, Debug, Default)]
struct Cache {
    known: Option<(u64, Facts, Board)>,
    geometry: Option<Geometry>,
    rings: rings::Grid,
    canvas: Canvas,
}

impl Magi {
    /// The fingerprint of the facts the last frame drew.
    #[cfg(test)]
    pub fn known(&self) -> Option<u64> {
        self.cache.known.as_ref().map(|(key, ..)| *key)
    }
}

/// `text` letter-spaced: a space between every two characters.
pub(super) fn letter_spaced(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for (at, c) in text.chars().enumerate() {
        if at > 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// `text` cut with … to `cells` (not padded).
pub(super) fn cut(text: &str, cells: usize) -> String {
    if unicode_width::UnicodeWidthStr::width(text) <= cells {
        return text.to_string();
    }
    super::seg::ellipsis(text, cells)
}

/// The keys that turn it on and off.
pub fn keys(ui: &Ui) -> Vec<String> {
    ui.keymap.keys(labels::ACTION, &[labels::KEY]).0
}

fn still(ui: &Ui) -> bool {
    ui.reduced_motion || !ui.motion.enabled
}

/// The screen MAGI would show now: A over the columns, B over the Tests screen, none over anything else.
fn face_now(ui: &Ui) -> Option<Face> {
    if ui.follow.on || ui.picker.is_some() || ui.search.as_ref().is_some_and(|search| search.typing) {
        return None;
    }
    match ui.overlay {
        None => Some(Face::Check),
        Some(Overlay::Tests { .. }) => Some(Face::Defense),
        _ => None,
    }
}

/// The screen MAGI shows now, if any (also while it powers down).
pub fn showing(ui: &Ui) -> Option<Face> {
    if ui.magi.on {
        return face_now(ui);
    }
    let (face, at) = ui.magi.moves.closing?;
    (within(Some(at), motion::CLOSE, ui.now) && face_now(ui).is_some()).then_some(face)
}

/// Turns it on (not while following the agent), or off with the power-down.
pub fn toggle(ui: &mut Ui, controller: &Controller) {
    let (now, still) = (ui.now, still(ui));
    if ui.magi.on {
        let magi = &mut ui.magi;
        magi.on = false;
        magi.auto = false;
        magi.moves.closing = magi.face.filter(|_| !still).map(|face| (face, now));
        return;
    }
    if ui.follow.on {
        return;
    }
    let magi = &mut ui.magi;
    let labels = *magi.labels.get_or_insert_with(read_labels);
    *magi = Magi {
        on: true,
        seen: true,
        deal: magi.deal,
        labels: Some(labels),
        testing: controller.tests_active(),
        ..Magi::default()
    };
}

#[cfg(not(test))]
fn read_labels() -> Labels {
    Labels::from_env(|name| std::env::var(name).ok())
}

/// The tests' frames don't depend on the terminal they run in.
#[cfg(test)]
fn read_labels() -> Labels {
    Labels::default()
}

/// A key: its own key turns it on or off (over the columns or the Tests screen, never in a prompt); on screen A every
/// key is MAGI's, on screen B the Tests screen's. True when MAGI took it.
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str, bound: Option<&str>) -> bool {
    let ours = bound.is_some_and(|bound| keys(ui).iter().any(|key| key == bound));
    if ours && face_now(ui).is_some() && !super::keys::prompt(ui) {
        toggle(ui, controller);
        return true;
    }
    if !ui.magi.on {
        return false;
    }
    match face_now(ui) {
        Some(Face::Check) => {
            check_key(ui, controller, name);
            true
        }
        Some(Face::Defense) => {
            ui.magi.auto = false;
            false
        }
        None => false,
    }
}

fn board(ui: &Ui, controller: &Controller) -> Board {
    verdict::board(&verdict::gather(ui, controller), ui.magi.deal)
}

/// Screen A's keys: pick a magi, open what it watches, run it again, switch to B or by app, page, off. A key while
/// the opening plays only ends it.
fn check_key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let now = ui.now;
    if within(ui.magi.moves.boot, motion::BOOT, now) && !still(ui) {
        ui.magi.moves.boot = None;
        return;
    }
    let board = board(ui, controller);
    match name {
        "LeftArrow" | "h" | "Shift+Tab" => step(ui, &board, -1),
        "RightArrow" | "l" | "Tab" => step(ui, &board, 1),
        "Enter" => open(ui, controller, &board),
        "r" => again(ui, controller, &board),
        "v" | "T" => super::suites::open(ui, controller),
        "m" => {
            let deal = if ui.magi.deal == Deal::Apps { Deal::Statements } else { Deal::Apps };
            (ui.magi.deal, ui.magi.pick, ui.magi.page) = (deal, 0, 0);
            ui.magi.moves.votes.clear();
            ui.magi.moves.word = None;
        }
        "[" => ui.magi.page = ui.magi.page.saturating_sub(1),
        "]" => {
            let most = board.magi.iter().map(|magus| magus.rows.len()).max().unwrap_or(0);
            ui.magi.page = (ui.magi.page + 1).min(most);
        }
        "Escape" | "q" => toggle(ui, controller),
        _ => {}
    }
}

/// Picks the magi `by` panels to the left or right, round the ends.
fn step(ui: &mut Ui, board: &Board, by: isize) {
    let (width, height) = ui.magi.size;
    let order = if width >= check::FULL.0 && height >= check::FULL.1 {
        check::order(board, width, height.saturating_sub(1))
    } else {
        (0..board.magi.len().min(3)).collect()
    };
    if order.is_empty() {
        return;
    }
    let at = order.iter().position(|at| *at == ui.magi.pick).unwrap_or(0) as isize;
    let next = (at + by).rem_euclid(order.len() as isize) as usize;
    ui.magi.pick = order[next];
    ui.magi.page = 0;
    ui.magi.moves.picked = Some(ui.now);
}

/// The apps a panel stands for: its app, or a cluster's apps by name.
fn apps_of(controller: &Controller, magus: &verdict::Magus) -> Vec<usize> {
    if let Some(key) = &magus.app {
        return controller.apps.iter().position(|app| app.key == *key).into_iter().collect();
    }
    let named = |name: &str| controller.apps.iter().position(|app| app.name.to_uppercase() == name);
    let worst = magus.rows.iter().filter(|(_, vote)| *vote != Vote::Approve).chain(&magus.rows);
    worst.filter_map(|(name, _)| named(name)).collect()
}

/// Enter: what the picked magi watches - MELCHIOR the build map, BALTHASAR the tests (screen B), CASPER the
/// problems; by app, MAGI goes off and the app's column is focused.
fn open(ui: &mut Ui, controller: &mut Controller, board: &Board) {
    let Some(magus) = board.magi.get(ui.magi.pick) else { return };
    if ui.magi.deal == Deal::Apps {
        if let Some(at) = apps_of(controller, magus).first() {
            ui.focus = *at;
            toggle(ui, controller);
        }
        return;
    }
    match ui.magi.pick {
        0 => super::keys::run(ui, controller, &Run::BuildMap),
        1 => super::suites::open(ui, controller),
        _ => super::keys::run(ui, controller, &Run::Problems),
    }
}

/// r: MELCHIOR builds everything again; the others run the tests again; by app, the app's tests.
fn again(ui: &mut Ui, controller: &mut Controller, board: &Board) {
    if ui.magi.deal == Deal::Statements && ui.magi.pick == 0 {
        super::keys::run(ui, controller, &Run::BuildAll);
        return;
    }
    let Some(all) = controller.suites.as_deref() else {
        super::suites::open(ui, controller);
        return;
    };
    let apps: Vec<String> = match ui.magi.deal {
        Deal::Statements => Vec::new(),
        Deal::Apps => board
            .magi
            .get(ui.magi.pick)
            .map(|magus| apps_of(controller, magus).iter().map(|at| controller.apps[*at].key.clone()).collect())
            .unwrap_or_default(),
    };
    let keys: Vec<String> = all
        .iter()
        .filter(|suite| !suite.untested)
        .filter(|suite| ui.magi.deal == Deal::Statements || suite.app.as_ref().is_some_and(|app| apps.contains(app)))
        .map(|suite| suite.key.clone())
        .collect();
    if keys.is_empty() {
        controller.add_log("No test suites to run here.", lazyrunner_core::output::Hue::DarkGray);
        return;
    }
    controller.run_tests(&keys, false);
    ui.again = Some(super::repeat::Again::Tests { keys, failed_only: false });
}

/// A test run starting over screen A raises screen B; when it ends, B goes back to A (unless a key was pressed on B).
fn follow_run(ui: &mut Ui, controller: &Controller) {
    let testing = controller.tests_active();
    let started = testing && !ui.magi.testing;
    let ended = !testing && ui.magi.testing;
    ui.magi.testing = testing;
    if !ui.magi.on {
        return;
    }
    if started && ui.overlay.is_none() && face_now(ui) == Some(Face::Check) {
        (ui.tests_only, ui.tests_run, ui.tests_typing) = (super::suites::Only::All, None, false);
        ui.tests_query.clear();
        ui.overlay = Some(Overlay::Tests { index: super::suites::FIRST_SUITE, scroll: 0, picking: None });
        ui.magi.auto = true;
    }
    if ended && ui.magi.auto && matches!(ui.overlay, Some(Overlay::Tests { .. })) {
        ui.overlay = None;
        ui.magi.auto = false;
    }
}

/// Notes the screen shown: the opening the first time A shows, the fold between A and B, when B was raised.
fn note_face(ui: &mut Ui, face: Face) {
    let now = ui.now;
    let magi = &mut ui.magi;
    if magi.face != Some(face) {
        if magi.face.is_some() && magi.on {
            magi.moves.switch = Some((face, now));
        }
        if face == Face::Defense {
            magi.raised = Some(now);
        }
        magi.face = Some(face);
    }
    if face == Face::Check && !magi.booted && magi.on {
        magi.booted = true;
        if magi.moves.switch.is_none() {
            magi.moves.boot = Some(now);
        }
    }
    if face == Face::Defense {
        magi.booted = true;
    }
}

/// This frame's motion: votes and the verdict changing, each panel's red spreading or dissolving, the suites that
/// newly failed.
fn note_board(ui: &mut Ui, controller: &Controller, (board, facts): (&Board, &Facts), geometry: &Geometry, word: &str) {
    let (now, still) = (ui.now, still(ui));
    let (cells, height) = ui.magi.size;
    let moves = &mut ui.magi.moves;
    moves.note(board, word, now);
    for (magus, pixels) in check::shown(board, facts, cells, height).iter().zip(&geometry.panels) {
        let reject = magus.vote == Vote::Reject;
        let target = if reject { mosaic::count(magus.share, pixels.blocks.len()) } else { 0 };
        moves.mosaic.update(&magus.name, target, pixels.blocks.len(), now, still);
    }
    for suite in controller.suites.iter().flatten() {
        match moves.failures.get_mut(&suite.key) {
            Some(before) => {
                if suite.failed > *before {
                    moves.pulses.push((suite.key.clone(), now));
                }
                *before = suite.failed;
            }
            None => {
                moves.failures.insert(suite.key.clone(), suite.failed);
            }
        }
    }
    moves.settle(now);
}

/// Draws MAGI over the whole screen when it shows; false when it doesn't.
pub fn paint(buf: &mut Buffer, area: Rect, ui: &mut Ui, controller: &Controller) -> bool {
    follow_run(ui, controller);
    let Some(face) = showing(ui) else {
        ui.magi.face = None;
        return false;
    };
    note_face(ui, face);
    ui.last_screen = super::screens::current(ui);
    let (cells, height) = (usize::from(area.width), usize::from(area.height));
    ui.magi.size = (cells, height);
    if area.width < SMALLEST.0 || area.height < SMALLEST.1 {
        too_small(buf, area);
        return true;
    }
    let mut cache = std::mem::take(&mut ui.magi.cache);
    let key = verdict::fingerprint(ui, controller, ui.magi.deal);
    if cache.known.as_ref().is_none_or(|(known, ..)| *known != key) {
        let facts = verdict::gather(ui, controller);
        let board = verdict::board(&facts, ui.magi.deal);
        cache.known = Some((key, facts, board));
    }
    let Cache { known: Some((_, facts, board)), geometry, rings, canvas } = &mut cache else { return false };
    ui.magi.pick = ui.magi.pick.min(board.magi.len().saturating_sub(1));
    let shapes = check::geometry(board, cells, height, geometry.take());
    let labels = ui.magi.labels.unwrap_or_default();
    let clock = ui.now.saturating_duration_since(ui.started).as_secs_f64();
    let word = check::word(&scene(ui, (board, facts), labels, clock, &shapes));
    note_board(ui, controller, (board, facts), &shapes, &word);
    canvas.reset(cells, height);
    draw(canvas, ui, controller, face, (board, facts, &shapes), rings);
    canvas.flush(buf, area, ui.theme.name == super::theme::Theme::no_color().name);
    *geometry = Some(shapes);
    ui.magi.cache = cache;
    if !ui.magi.on {
        let closing = ui.magi.moves.closing.map(|(_, at)| at);
        power_down(buf, area, progress(closing, motion::CLOSE, ui.now, still(ui)));
    }
    true
}

/// Draws the screen showing - or, while they switch, the one folding away and then the one unfolding.
fn draw(
    canvas: &mut Canvas,
    ui: &Ui,
    controller: &Controller,
    face: Face,
    (board, facts, geometry): (&Board, &Facts, &Geometry),
    rings: &mut rings::Grid,
) {
    let (now, still) = (ui.now, still(ui));
    let labels = ui.magi.labels.unwrap_or_default();
    let clock = now.saturating_duration_since(ui.started).as_secs_f64();
    let switch = ui.magi.moves.switch.filter(|_| !still);
    let t = progress(switch.map(|(_, at)| at), motion::SWITCH, now, still);
    let (a, b) = match (face, switch.is_some() && t < 1.0) {
        (Face::Check, true) if t < 0.5 => (None, Some(1.0 - t * 2.0)),
        (Face::Check, true) => (Some((t - 0.5) * 2.0), None),
        (Face::Defense, true) if t < 0.5 => (Some(1.0 - t * 2.0), None),
        (Face::Defense, true) => (None, Some((t - 0.5) * 2.0)),
        (Face::Check, false) => (Some(1.0), None),
        (Face::Defense, false) => (None, Some(1.0)),
    };
    if let Some(fold) = a {
        check::draw(canvas, &scene(ui, (board, facts), labels, clock, geometry), fold);
    }
    if let Some(reach) = b {
        let raised = ui.magi.raised.unwrap_or(now);
        let mut stage = defense::stage(ui, controller, ui.magi.deal, now, raised);
        stage.pulses = ui
            .magi
            .moves
            .pulses
            .iter()
            .map(|(key, at)| (key.clone(), now.saturating_duration_since(*at).as_secs_f64()))
            .collect();
        defense::draw(canvas, &stage, ease(reach), still, rings);
    }
}

fn scene<'a>(
    ui: &'a Ui,
    (board, facts): (&'a Board, &'a Facts),
    labels: Labels,
    clock: f64,
    geometry: &'a Geometry,
) -> check::Scene<'a> {
    check::Scene {
        board,
        facts,
        labels,
        deal: ui.magi.deal,
        pick: ui.magi.pick,
        page: ui.magi.page,
        moves: &ui.magi.moves,
        now: ui.now,
        still: still(ui),
        clock,
        geometry,
    }
}

/// Below the least room: a line saying so, nothing else.
fn too_small(buf: &mut Buffer, area: Rect) {
    buf.set_style(area, Style::reset());
    let text = labels::TOO_SMALL;
    let cells = text.len() as u16;
    let x = area.x + area.width.saturating_sub(cells) / 2;
    let (r, g, b) = ORANGE;
    let style = Style::reset().fg(Color::Rgb(r, g, b));
    buf.set_stringn(x, area.y + area.height / 2, text, usize::from(area.width), style);
}

/// The power-down, `t` of the way: the picture squashes to a white line across the middle, the line to nothing - the
/// terminal's own background where it's gone.
fn power_down(buf: &mut Buffer, area: Rect, t: f64) {
    let middle = area.height / 2;
    let blank = Style::reset();
    let squashed = (t / SQUASH).min(1.0);
    let half = (f64::from(area.height) / 2.0 * (1.0 - ease(squashed))).round() as u16;
    for y in 0..area.height {
        if y + half < middle || y > middle + half || squashed >= 1.0 {
            for x in 0..area.width {
                if let Some(cell) = buf.cell_mut((area.x + x, area.y + y)) {
                    cell.set_char(' ').set_style(blank);
                }
            }
        }
    }
    if (SQUASH..1.0).contains(&t) {
        let left = 1.0 - ease((t - SQUASH) / (1.0 - SQUASH));
        let cells = (f64::from(area.width) * left).round() as u16;
        let (r, g, b) = WHITE;
        let line = "━".repeat(usize::from(cells));
        let x = area.x + (area.width - cells) / 2;
        buf.set_stringn(x, area.y + middle, &line, usize::from(cells), blank.fg(Color::Rgb(r, g, b)));
    }
}

/// Whether MAGI moves this frame: always on screen B (the clock and the rings), on screen A while something moves or
/// is under way.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    let Some(face) = showing(ui) else { return false };
    if still(ui) {
        return false;
    }
    face == Face::Defense
        || !ui.magi.on
        || ui.magi.moves.moving(ui.now)
        || controller.tests_active()
        || controller.building.is_some()
        || !controller.build_queue.is_empty()
        || controller.states.iter().any(|state| state.is_running() && !state.is_up())
}
