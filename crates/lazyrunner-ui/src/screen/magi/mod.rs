//! MAGI mode: three old computers vote on whether all is well. A mode, not a screen - `Alt+3` turns it on over the
//! columns and the Tests screen, and again off. Over the columns it shows the verdict (screen A, [`check`]), over the
//! Tests screen the defense screen (screen B, [`defense`]) with every Tests key still working; it stays on going from
//! one to the other, and is forgotten when lazyrunner ends. Each time it opens, an episode's title card comes first
//! ([`title`]). Turning it on turns on NERV mode ([`nerv`]), which outlives its screens when they're left by `q`. It's
//! in no list of keys or actions: typing `magi` whole in the palette finds it, and the key editor names it once it has
//! been opened.

pub mod alert;
pub mod arms;
pub mod boxes;
pub mod canvas;
pub mod check;
pub mod defense;
pub mod doctor;
pub mod eva;
#[cfg(test)]
mod geometry_tests;
pub mod labels;
pub mod layout;
pub mod mosaic;
pub mod motion;
pub mod nerv;
pub mod poly;
pub mod rings;
pub mod rows;
pub mod screens;
pub mod scroll;
pub mod sync;
pub mod title;
pub mod verdict;

use std::time::Instant;

use lazyrunner_core::run::Controller;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::actions::Run;
use super::suites::{self, Row};
use super::{Overlay, Ui};
use canvas::{Canvas, hue};
use check::Geometry;
use defense::{Stage, Unfold};
use labels::Labels;
use motion::{Face, Moves, ease, progress, within};
use rows::Line;
use scroll::{Arms, WHEEL_ROWS};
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
    /// NERV mode, and the episodes opened this session.
    pub nerv: nerv::Nerv,
    pub episode: u32,
    /// The screen last drawn, whether the opening has played since it was turned on, and the size drawn in.
    face: Option<Face>,
    booted: bool,
    size: (usize, usize),
    /// Screen B raised by a test run (it goes back when the run ends), and whether tests ran last frame.
    auto: bool,
    testing: bool,
    raised: Option<Instant>,
    /// Screen B's arms: their slots, their windows, where they were drawn.
    pub arms: Arms,
    cache: Cache,
    /// The endpoints' drifts, worked out once a request or a stretch.
    drift: screens::drift::Cache,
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
    if ui.picker.is_some() || ui.search.as_ref().is_some_and(|search| search.typing) {
        return None;
    }
    face_over(ui.overlay.as_ref())
}

fn face_over(overlay: Option<&Overlay>) -> Option<Face> {
    match overlay {
        None => Some(Face::Check),
        Some(Overlay::Tests { .. }) => Some(Face::Defense),
        _ => None,
    }
}

/// The screen MAGI draws: as [face_now], and with the theme picker open, the one it was opened over - its keys stay
/// the picker's.
fn face_drawn(ui: &Ui) -> Option<Face> {
    match ui.overlay {
        Some(Overlay::Themes { .. }) if ui.picker.is_none() => face_over(ui.behind.as_ref()),
        _ => face_now(ui),
    }
}

/// Whether one of its screens is up: screen A while it's on, screen B over the Tests screen whenever NERV mode is.
fn live(ui: &Ui) -> bool {
    ui.magi.on || (ui.magi.nerv.on && face_now(ui) == Some(Face::Defense))
}

/// The screen MAGI shows now, if any (also while it powers down).
pub fn showing(ui: &Ui) -> Option<Face> {
    let drawn = face_drawn(ui);
    if ui.magi.on || (ui.magi.nerv.on && drawn == Some(Face::Defense)) {
        return drawn;
    }
    let (face, at) = ui.magi.moves.closing?;
    (within(Some(at), motion::CLOSE, ui.now) && drawn.is_some()).then_some(face)
}

/// Turns it on (also while following the agent), or off with the power-down.
pub fn toggle(ui: &mut Ui, controller: &Controller) {
    if live(ui) {
        off(ui);
    } else {
        open(ui, controller);
    }
}

/// Turns it and NERV mode off, with the power-down.
fn off(ui: &mut Ui) {
    let (now, still) = (ui.now, still(ui));
    let magi = &mut ui.magi;
    magi.on = false;
    magi.auto = false;
    magi.moves.closing = magi.face.filter(|_| !still).map(|face| (face, now));
    nerv::sleep(ui);
}

/// Over any other screen its key turns NERV mode on or off right there, its own screens left shut.
fn nerv_here(ui: &mut Ui, controller: &Controller) {
    if ui.magi.nerv.on {
        leave(ui);
        nerv::sleep(ui);
    } else {
        ui.magi.labels.get_or_insert_with(read_labels);
        nerv::wake(ui, controller);
    }
}

/// Leaves its screens for the columns, NERV mode kept.
fn leave(ui: &mut Ui) {
    ui.magi.on = false;
    ui.magi.auto = false;
}

/// Opens it as the next episode, its title card first, NERV mode on.
fn open(ui: &mut Ui, controller: &Controller) {
    let (now, still) = (ui.now, still(ui));
    let magi = &mut ui.magi;
    let labels = *magi.labels.get_or_insert_with(read_labels);
    *magi = Magi {
        on: true,
        seen: true,
        deal: magi.deal,
        labels: Some(labels),
        testing: controller.tests_active(),
        nerv: std::mem::take(&mut magi.nerv),
        episode: magi.episode + 1,
        ..Magi::default()
    };
    magi.moves.title = (!still).then_some(now);
    nerv::wake(ui, controller);
}

/// Whether the title card shows now.
fn titling(ui: &Ui) -> bool {
    ui.magi.on && !still(ui) && within(ui.magi.moves.title, motion::TITLE, ui.now) && face_now(ui).is_some()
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

/// A key: its own key turns it on or off over the columns or the Tests screen, and NERV mode on or off over any other
/// screen (never in a prompt); screen A takes its own keys and leaves the rest as the columns have them, screen B
/// gives the Tests screen the ones it doesn't use. True when MAGI took it.
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str, bound: Option<&str>) -> bool {
    if titling(ui) {
        ui.magi.moves.title = None;
        return true;
    }
    let ours = bound.is_some_and(|bound| keys(ui).iter().any(|key| key == bound));
    if ours && !super::keys::prompt(ui) {
        match face_now(ui) {
            Some(_) => toggle(ui, controller),
            None => nerv_here(ui, controller),
        }
        return true;
    }
    if !live(ui) {
        return false;
    }
    match face_now(ui) {
        Some(Face::Check) => check_key(ui, controller, name),
        Some(Face::Defense) => {
            ui.magi.auto = false;
            defense_key(ui, controller, name, bound)
        }
        None => false,
    }
}

/// Screen B's own keys - `j` `k` through the arms in Y order, the picked arm's window by a page or to an end - unless
/// a test is being picked or the filter typed; the Tests screen's keys do the rest.
fn defense_key(ui: &mut Ui, controller: &Controller, name: &str, bound: Option<&str>) -> bool {
    if ui.tests_typing || matches!(ui.overlay, Some(Overlay::Tests { picking: Some(_), .. })) {
        return false;
    }
    let scrolled = bound.and_then(|bound| {
        labels::SCROLL_KEYS
            .iter()
            .position(|(id, default, _)| ui.keymap.keys(id, &[default]).0.iter().any(|key| key == bound))
    });
    let (now, arm) = (ui.now, ui.magi.arms.picked);
    let window = &mut ui.magi.arms.scroll[arm];
    match (scrolled, name) {
        (Some(0), _) => window.scroll(-window.page(), now),
        (Some(1), _) => window.scroll(window.page(), now),
        (Some(at), _) => window.ends(at == 3, now),
        (None, "j" | "DownArrow") => step_suite(ui, controller, 1),
        (None, "k" | "UpArrow") => step_suite(ui, controller, -1),
        _ => return false,
    }
    true
}

/// Picks the suite `by` (1 or -1) from the picked one through the arms in Y order - the upper, the main, the lower -
/// round the ends, keeping it in its arm's window.
fn step_suite(ui: &mut Ui, controller: &Controller, by: isize) {
    let stage = defense::stage(ui, controller, ui.magi.deal, ui.now, ui.now);
    let order: Vec<(usize, usize)> = ui
        .magi
        .arms
        .slots
        .order()
        .into_iter()
        .flat_map(|arm| (0..stage.arms[arm].lines.len()).map(move |at| (arm, at)))
        .collect();
    if order.is_empty() {
        return;
    }
    let picked = order.iter().position(|(arm, at)| stage.arms[*arm].lines[*at].picked);
    let next = match picked {
        Some(at) => super::keys::wrapped(at, by, order.len()),
        None if by > 0 => 0,
        None => order.len() - 1,
    };
    let (arm, at) = order[next];
    let key = stage.arms[arm].lines[at].key.clone();
    let suite = controller.suites.iter().flatten().position(|suite| suite.key == key);
    let rows = suites::shown_rows(controller, ui.tests_only, &ui.tests_query);
    let row = suite.and_then(|suite| rows.iter().position(|row| *row == Row::Suite(suite)));
    if let (Some(row), Some(Overlay::Tests { index, scroll, .. })) = (row, &mut ui.overlay) {
        (*index, *scroll, ui.tests_run) = (row, 0, None);
    }
    let window = &mut ui.magi.arms.scroll[arm];
    window.follow(at);
    window.touched = Some(ui.now);
    (ui.magi.arms.picked, ui.magi.arms.pick) = (arm, Some(key));
}

/// The wheel over one of screen B's arms scrolls that arm (`back`: up); false anywhere else.
pub fn wheel(ui: &mut Ui, x: u16, y: u16, back: bool) -> bool {
    if showing(ui) != Some(Face::Defense) {
        return false;
    }
    let Some(arm) = ui.magi.arms.at(i32::from(x), i32::from(y)) else { return false };
    let rows = WHEEL_ROWS as isize;
    ui.magi.arms.scroll[arm].scroll(if back { -rows } else { rows }, ui.now);
    true
}

fn board(ui: &Ui, controller: &Controller) -> Board {
    verdict::board(&verdict::gather(ui, controller), ui.magi.deal)
}

/// Screen A's keys: pick a magi, open what it watches, run it again, switch to B or by app, page, off; true when the
/// key was one of them. A key while the opening plays only ends it.
fn check_key(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    let now = ui.now;
    if within(ui.magi.moves.boot, motion::BOOT, now) && !still(ui) {
        ui.magi.moves.boot = None;
        return true;
    }
    let board = board(ui, controller);
    match name {
        "LeftArrow" | "h" | "Shift+Tab" => step(ui, &board, -1),
        "RightArrow" | "l" | "Tab" => step(ui, &board, 1),
        "Enter" => enter(ui, controller, &board),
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
        "Escape" => off(ui),
        "q" => leave(ui),
        _ => return false,
    }
    true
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
/// problems; by app, MAGI is left for the app's column.
fn enter(ui: &mut Ui, controller: &mut Controller, board: &Board) {
    let Some(magus) = board.magi.get(ui.magi.pick) else { return };
    if ui.magi.deal == Deal::Apps {
        if let Some(at) = apps_of(controller, magus).first() {
            ui.focus = *at;
            leave(ui);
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

/// Notes the screen shown: the opening the first time A or B shows, the fold between A and B, when B was raised.
fn note_face(ui: &mut Ui, face: Face) {
    let (now, live) = (ui.now, live(ui));
    let magi = &mut ui.magi;
    if magi.face != Some(face) {
        if magi.face.is_some() && live {
            magi.moves.switch = Some((face, now));
        }
        if face == Face::Defense {
            magi.raised = Some(now);
        }
        magi.face = Some(face);
    }
    if face == Face::Check && !magi.booted && live {
        magi.booted = true;
        if magi.moves.switch.is_none() {
            magi.moves.boot = Some(now);
        }
    }
    if face == Face::Defense && !magi.booted && live {
        magi.booted = true;
        if magi.moves.switch.is_none() {
            magi.moves.opening = Some(now);
        }
    }
}

/// This frame's motion: votes and the verdict changing, each panel's red spreading or dissolving, the suites that
/// newly failed.
fn note_board(ui: &mut Ui, controller: &Controller, (board, facts): (&Board, &Facts), geometry: &Geometry, word: &str) {
    let (now, still) = (ui.now, still(ui));
    let (cells, height) = ui.magi.size;
    let moves = &mut ui.magi.moves;
    moves.note(board, word, now);
    for (magus, tile) in check::shown(board, facts, cells, height).iter().zip(&geometry.panels) {
        let reject = magus.vote == Vote::Reject;
        let target = if reject { mosaic::count(magus.share, tile.blocks.len()) } else { 0 };
        moves.mosaic.update(&magus.name, target, tile.blocks.len(), now, still);
    }
    for suite in controller.suites.iter().flatten() {
        let mut rose = false;
        match moves.failures.get_mut(&suite.key) {
            Some(before) => {
                rose = suite.failed > *before;
                if rose {
                    moves.pulses.push((suite.key.clone(), now));
                }
                *before = suite.failed;
            }
            None => {
                moves.failures.insert(suite.key.clone(), suite.failed);
            }
        }
        moves.alerts.note(suite, rose, controller.test_history.suite(&suite.key));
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
    let mono = ui.theme.name == super::theme::Theme::no_color().name;
    let (cells, height) = (usize::from(area.width), usize::from(area.height));
    if titling(ui) {
        let (episode, labels) = (ui.magi.episode, ui.magi.labels.unwrap_or_default());
        let canvas = &mut ui.magi.cache.canvas;
        canvas.reset(cells, height);
        title::draw(canvas, episode, labels);
        canvas.flush(buf, area, mono);
        return true;
    }
    note_face(ui, face);
    ui.last_screen = super::screens::current(ui);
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
    let word = boxes::word(&scene(ui, (board, facts), labels, clock, &shapes));
    note_board(ui, controller, (board, facts), &shapes, &word);
    let (a, b) = folds(ui, face);
    let stage = b.map(|_| defense_stage(ui, controller));
    if let Some(stage) = &stage {
        settle_arms(ui, stage);
    }
    canvas.reset(cells, height);
    if let Some(fold) = a {
        check::draw(canvas, &scene(ui, (board, facts), labels, clock, &shapes), fold);
    }
    let unfold = match b {
        Some(reach) if reach < 1.0 => Unfold::whole(ease(reach)),
        _ => {
            let (rings, arms, typed) =
                motion::opening(progress(ui.magi.moves.opening, motion::OPENING, ui.now, still(ui)));
            Unfold { rings, arms, typed }
        }
    };
    let spans = match (b, &stage) {
        (Some(_), Some(stage)) => defense::draw(canvas, stage, &ui.magi.arms, (unfold, still(ui), ui.now), rings),
        _ => Vec::new(),
    };
    if let Some(shown) = ui.magi.moves.alerts.shown(ui.now) {
        alert::draw(canvas, shown, labels, still(ui));
    }
    let at = |span: scroll::Span| scroll::Span {
        y: span.y + i32::from(area.y),
        left: span.left + i32::from(area.x),
        right: span.right + i32::from(area.x),
        ..span
    };
    ui.magi.arms.spans = spans.into_iter().map(at).collect();
    canvas.flush(buf, area, mono);
    *geometry = Some(shapes);
    ui.magi.cache = cache;
    if !live(ui) {
        let closing = ui.magi.moves.closing.map(|(_, at)| at);
        power_down(buf, area, progress(closing, motion::CLOSE, ui.now, still(ui)));
    }
    true
}

/// How far each screen is drawn: the one showing - or, while they switch, the one folding away and then the one
/// unfolding.
fn folds(ui: &Ui, face: Face) -> (Option<f64>, Option<f64>) {
    let (now, still) = (ui.now, still(ui));
    let switch = ui.magi.moves.switch.filter(|_| !still);
    let t = progress(switch.map(|(_, at)| at), motion::SWITCH, now, still);
    match (face, switch.is_some() && t < 1.0) {
        (Face::Check, true) if t < 0.5 => (None, Some(1.0 - t * 2.0)),
        (Face::Check, true) => (Some((t - 0.5) * 2.0), None),
        (Face::Defense, true) if t < 0.5 => (Some(1.0 - t * 2.0), None),
        (Face::Defense, true) => (None, Some((t - 0.5) * 2.0)),
        (Face::Check, false) => (Some(1.0), None),
        (Face::Defense, false) => (None, Some(1.0)),
    }
}

/// Screen B's stage, the red pulses on it.
fn defense_stage(ui: &Ui, controller: &Controller) -> Stage {
    let now = ui.now;
    let raised = ui.magi.raised.unwrap_or(now);
    let mut stage = defense::stage(ui, controller, ui.magi.deal, now, raised);
    stage.pulses = ui
        .magi
        .moves
        .pulses
        .iter()
        .map(|(key, at)| (key.clone(), now.saturating_duration_since(*at).as_secs_f64()))
        .collect();
    stage
}

/// Screen B's arms this frame: their slots for the suites on them, each window following the suite running unless
/// scrolled a moment ago, and the picked arm's following a suite picked anew.
fn settle_arms(ui: &mut Ui, stage: &Stage) {
    let (now, still) = (ui.now, still(ui));
    let (width, height) = ui.magi.size;
    let names = stage.arms.each_ref().map(|arm| arm.name.clone());
    let counts = stage.arms.each_ref().map(|arm| arm.lines.len());
    let arms = &mut ui.magi.arms;
    arms.reslot(stage.key, (counts, &names), defense::sides(width, height), now, still);
    let layout = defense::layout(width, height, arms.slots, stage, 1.0);
    for ((arm, frame), window) in stage.arms.iter().zip(&layout.frames).zip(&mut arms.scroll) {
        let running = arm.lines.iter().position(Line::running).filter(|_| stage.running);
        window.settle((arm.lines.len(), frame.rows.len()), running, now, still);
    }
    let picked = &stage.arms[stage.picked];
    let at = picked.lines.iter().position(|line| line.picked);
    let key = at.map(|at| picked.lines[at].key.clone());
    if key != arms.pick {
        if let Some(at) = at {
            arms.scroll[stage.picked].follow(at);
        }
        arms.pick = key;
    }
    arms.picked = stage.picked;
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
    let (r, g, b) = hue::accent();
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
        let (r, g, b) = hue::bright();
        let line = "━".repeat(usize::from(cells));
        let x = area.x + (area.width - cells) / 2;
        buf.set_stringn(x, area.y + middle, &line, usize::from(cells), blank.fg(Color::Rgb(r, g, b)));
    }
}

/// Whether MAGI moves this frame: always on screen B (the clock and the rings), on screen A while something moves or
/// is under way; outside them, an EVA's power in NERV mode.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    if still(ui) {
        return false;
    }
    let Some(face) = showing(ui) else {
        return nerv::is_on(ui) && (eva::moving(ui, controller) || screens::animating(ui, controller));
    };
    face == Face::Defense
        || !live(ui)
        || ui.magi.moves.moving(ui.now)
        || controller.tests_active()
        || controller.building.is_some()
        || !controller.build_queue.is_empty()
        || controller.states.iter().any(|state| state.is_running() && !state.is_up())
}
