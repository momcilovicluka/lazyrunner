//! Screen A, the verdict (定期検診): three panels drawn in line glyphs round `M A G I`, joined panel to panel by
//! orange pipes, the status block on the left and the verdict box on the right ([`boxes`]). Each panel's outline takes
//! its vote's colour - mint, pale blue while it decides, red when it rejects, amber when picked - round a fill of the
//! same a step dimmer; a rejecting panel is eaten by red from its outer corner and the headings turn to 提訴 / 決議. By
//! app the panels are the apps - a ring of six past three, clusters by side past six. Below 100 × 30 the panels stack,
//! the verdict box under them. The panels' cells - where they are, their outline, the order their red spreads in - are
//! worked out once for a size ([`Geometry`]); a frame only paints.

use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Instant;

use unicode_width::UnicodeWidthStr;

use super::boxes;
use super::canvas::{Canvas, Rgb, hue, mix};
use super::labels::Labels;
use super::layout::{self, HUB_WORD, Layout};
use super::letter_spaced;
use super::mosaic;
use super::motion::{self, Moves, ease};
use super::poly::{Cell, Cells, Point, Shape};
use super::verdict::{Board, Deal, Facts, Magus, SIX, Side, Verdict, Vote};

/// The least room the full layout takes; below it the compact one.
pub const FULL: (usize, usize) = (100, 30);
/// How much of a panel's edge the pick's dash takes.
const DASH: usize = 8;

/// What screen A draws from.
pub struct Scene<'a> {
    pub board: &'a Board,
    pub facts: &'a Facts,
    pub labels: Labels,
    pub deal: Deal,
    pub pick: usize,
    pub page: usize,
    pub moves: &'a Moves,
    pub now: Instant,
    /// Nothing moves (reduced motion).
    pub still: bool,
    /// Seconds on a clock that keeps running, for what loops.
    pub clock: f64,
    pub geometry: &'a Geometry,
}

impl Scene<'_> {
    pub(super) fn since(&self, at: Instant) -> f64 {
        self.now.saturating_duration_since(at).as_secs_f64()
    }

    /// How long the opening has played, while it plays.
    fn boot(&self) -> Option<f64> {
        self.moves.boot.filter(|_| !self.still).map(|at| self.since(at)).filter(|t| *t < motion::BOOT.as_secs_f64())
    }
}

/// A panel's cells: its shape, its outline and fill, and the order its red spreads in.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub shape: Shape,
    pub cells: Cells,
    pub blocks: Vec<Cell>,
}

/// Screen A's panels worked out for a size and the panels' names: kept while those stay.
#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    key: (usize, usize, u64),
    /// The full layout (none: the compact one).
    pub layout: Option<Layout>,
    pub panels: Vec<Tile>,
}

/// Whether `cells` × `height` takes the compact layout.
fn compact_size(cells: usize, height: usize) -> bool {
    cells < FULL.0 || height < FULL.1
}

/// The panels the compact layout shows: the clusters past three.
fn compact_names(board: &Board) -> Vec<String> {
    if board.magi.len() > 3 {
        Side::ALL.iter().map(|side| side.name().to_string()).collect()
    } else {
        board.magi.iter().map(|magus| magus.name.clone()).collect()
    }
}

/// The panels' names for `cells` × `height`, as the geometry's seeds.
fn names(board: &Board, cells: usize, height: usize) -> Vec<String> {
    if compact_size(cells, height) {
        compact_names(board)
    } else {
        board.magi.iter().map(|magus| magus.name.clone()).collect()
    }
}

/// The geometry for `board` on `cells` × `height`: `known` again when it's still right, else worked out - each panel
/// once, its mirror image cell for cell from it.
pub fn geometry(board: &Board, cells: usize, height: usize, known: Option<Geometry>) -> Geometry {
    let names = names(board, cells, height);
    let mut hasher = DefaultHasher::new();
    names.hash(&mut hasher);
    let key = (cells, height, hasher.finish());
    if let Some(known) = known.filter(|known| known.key == key) {
        return known;
    }
    let (layout, slots) = if compact_size(cells, height) {
        (None, compact_shapes(cells, height).into_iter().map(|shape| (shape, None)).collect::<Vec<_>>())
    } else {
        let layout = layout_for(names.len(), cells, height - 1);
        let slots = layout.slots.iter().map(|slot| (slot.shape, slot.mirror_of)).collect();
        (Some(layout), slots)
    };
    let hub = layout.as_ref().map_or((cells as f64 / 2.0, height as f64 / 2.0), |layout| layout.hub);
    let mut outlines: Vec<Option<Cells>> =
        slots.iter().map(|(shape, mirror)| mirror.is_none().then(|| shape.cells())).collect();
    for (at, (_, mirror)) in slots.iter().enumerate() {
        if let Some(source) = mirror.and_then(|source| outlines.get(source).cloned().flatten()) {
            outlines[at] = Some(source.mirrored(cells as i32));
        }
    }
    let panels = slots
        .iter()
        .zip(outlines)
        .zip(&names)
        .map(|(((shape, _), cells), name)| {
            let cells = cells.unwrap_or_else(|| shape.cells());
            let blocks = mosaic::order(name, &cells, mosaic::corner(shape, hub));
            Tile { shape: *shape, cells, blocks }
        })
        .collect();
    Geometry { key, layout, panels }
}

/// The layout `count` panels take.
pub fn layout_for(count: usize, cells: usize, rows: usize) -> Layout {
    match count {
        4..=SIX => layout::ring(cells, rows, count),
        _ => layout::classic(cells, rows),
    }
}

/// The compact layout's three panels, stacked.
fn compact_shapes(cells: usize, height: usize) -> Vec<Shape> {
    let rows = height as i32 - 1;
    let (tall, gap) = compact_rows(rows);
    (0..3)
        .map(|at| {
            let top = 1 + at * (tall + gap);
            let corners = if at % 2 == 0 { [false, true, false, true] } else { [true, false, true, false] };
            Shape { left: 1, top, right: cells as i32 - 1, bottom: top + tall, cut: 2, corners }
        })
        .collect()
}

/// The compact panels' rows, and the gap between them.
pub(super) fn compact_rows(rows: i32) -> (i32, i32) {
    let tall = ((rows - 5) / 3).clamp(3, 5);
    (tall, i32::from(rows - 5 - tall * 3 >= 2))
}

/// The picking order: the panels from left to right.
pub fn order(board: &Board, cells: usize, rows: usize) -> Vec<usize> {
    let layout = layout_for(board.magi.len(), cells, rows);
    let mut order: Vec<usize> = (0..layout.slots.len().min(board.magi.len())).collect();
    order.sort_by(|a, b| {
        let (ca, cb) = (layout.slots[*a].shape.centre(), layout.slots[*b].shape.centre());
        ca.0.total_cmp(&cb.0).then(ca.1.total_cmp(&cb.1))
    });
    order
}

/// The panels drawn: the board's, or in the compact layout the clusters past three.
pub fn shown<'a>(board: &'a Board, facts: &Facts, cells: usize, height: usize) -> Cow<'a, [Magus]> {
    if compact_size(cells, height) && board.magi.len() > 3 {
        Cow::Owned(super::verdict::clusters(facts))
    } else {
        Cow::Borrowed(&board.magi)
    }
}

/// Draws screen A, its panels `fold` of the way out of the hub (1: in place).
pub fn draw(canvas: &mut Canvas, scene: &Scene, fold: f64) {
    let Some(layout) = &scene.geometry.layout else {
        boxes::compact(canvas, scene);
        return;
    };
    let boot = scene.boot();
    if let Some(t) = boot.filter(|t| *t < motion::SCAN.as_secs_f64()) {
        boxes::scan(canvas, scene, t / motion::SCAN.as_secs_f64());
        return;
    }
    let opening = boot.map(|t| t - motion::SCAN.as_secs_f64());
    if fold >= 1.0 && opening.is_none_or(|t| t >= motion::TRACE.as_secs_f64()) {
        pipes(canvas, scene, layout);
    }
    for (at, (magus, tile)) in scene.board.magi.iter().zip(&scene.geometry.panels).enumerate() {
        if fold < 1.0 {
            folding(canvas, magus, &tile.shape.scaled(layout.hub, ease(fold).max(0.02)));
        } else {
            panel(canvas, scene, magus, tile, (at, layout.hub), opening);
        }
    }
    if fold > 0.5 {
        hub(canvas, layout);
    }
    if fold < 1.0 || opening.is_some() {
        boxes::keys(canvas, scene);
        return;
    }
    for (magus, tile) in scene.board.magi.iter().zip(&scene.geometry.panels) {
        words(canvas, scene, magus, tile, shake(scene, magus));
    }
    boxes::status(canvas, scene, layout.status);
    boxes::verdict_box(canvas, scene, layout);
    boxes::keys(canvas, scene);
}

/// A panel's sideways shake at its first failure, in cells.
fn shake(scene: &Scene, magus: &Magus) -> i32 {
    scene.moves.shake(&magus.name, scene.now, scene.still)
}

/// A panel's colour for a vote: its outline's, and (`dim`) its fill's.
pub fn color_of(vote: Vote, offline: bool, dim: bool) -> Rgb {
    let blue = if dim { hue::calm_dim() } else { hue::calm() };
    match vote {
        _ if offline => blue,
        Vote::Approve | Vote::Reject if dim => hue::pale_dim(),
        Vote::Approve | Vote::Reject => hue::pale(),
        Vote::Deciding | Vote::Abstain => blue,
    }
}

/// A panel's fill now: fading from its old colour after its vote changed, white for a frame.
pub(super) fn fill_now(scene: &Scene, magus: &Magus) -> Rgb {
    let (before, faded, white) = scene.moves.fade(&magus.name, scene.now, scene.still);
    let now = color_of(magus.vote, magus.offline, true);
    match before {
        _ if white => hue::bright(),
        Some(before) => mix(color_of(before, magus.offline, true), now, faded),
        None => now,
    }
}

/// The orange pipes between the panels: passing a pulse round while they deliberate, a glint running along them as
/// all turns green.
fn pipes(canvas: &mut Canvas, scene: &Scene, layout: &Layout) {
    let deliberating = scene.board.verdict == Verdict::Deliberating && !scene.still;
    let turn = (scene.clock / motion::PASS.as_secs_f64()) as usize;
    let stamp = motion::progress(scene.moves.stamp, motion::STAMP, scene.now, scene.still);
    for (at, pipe) in layout.pipes.iter().enumerate().take(scene.board.magi.len().max(3)) {
        let color = match () {
            _ if deliberating && turn % layout.pipes.len().max(1) == at => hue::busy(),
            _ if deliberating => hue::accent_dim(),
            _ => hue::accent(),
        };
        let glint = (stamp < 1.0).then_some((pipe.len() as f64 * stamp) as usize);
        for (step, (x, y, glyph)) in pipe.iter().enumerate() {
            let lit = glint.is_some_and(|glint| step.abs_diff(glint) <= 1);
            canvas.set(*x, *y, *glyph, if lit { hue::bright() } else { color });
        }
    }
}

/// A panel folding into the hub or out of it: its outline and fill, worked out as it goes.
fn folding(canvas: &mut Canvas, magus: &Magus, shape: &Shape) {
    let cells = shape.cells();
    for (x, y, glyph) in &cells.fill {
        canvas.set(*x, *y, *glyph, color_of(magus.vote, magus.offline, true));
    }
    for (x, y, glyph) in &cells.outline {
        canvas.set(*x, *y, *glyph, edge_color(magus, false));
    }
}

/// A panel: filled (fading from its old colour after a vote changed), the red on it, then its outline in one colour,
/// a dash running round it once as it's picked, traced, then flooded from the hub, while it opens. Picking it never
/// moves or grows it.
fn panel(
    canvas: &mut Canvas,
    scene: &Scene,
    magus: &Magus,
    tile: &Tile,
    (at, hub): (usize, Point),
    opening: Option<f64>,
) {
    let dx = shake(scene, magus);
    let count = scene.board.magi.len().max(1) as f64;
    let trace = motion::TRACE.as_secs_f64();
    if let Some(t) = opening.filter(|t| *t < trace) {
        let share = ((t - trace / count * at as f64) / (trace / count)).clamp(0.0, 1.0);
        let outline = &tile.cells.outline;
        for (x, y, glyph) in outline.iter().take((outline.len() as f64 * share) as usize) {
            canvas.set(*x, *y, *glyph, hue::accent());
        }
        return;
    }
    let fill = fill_now(scene, magus);
    let flood = opening.map(|t| {
        let left = (motion::BOOT - motion::SCAN - motion::TRACE).as_secs_f64();
        let reach = (canvas.width as f64).hypot(canvas.height as f64 * 2.0);
        ((t - trace) / left).clamp(0.0, 1.0) * reach
    });
    for (x, y, glyph) in &tile.cells.fill {
        if flood.is_none_or(|reach| (f64::from(*x) - hub.0).hypot((f64::from(*y) - hub.1) * 2.0) <= reach) {
            canvas.set(x + dx, *y, *glyph, fill);
        }
    }
    if flood.is_none() {
        let shown = scene.moves.mosaic.shown(&magus.name, scene.now);
        mosaic::paint(canvas, &tile.blocks, shown, hue::bad(), dx);
    }
    edge(canvas, scene, magus, tile, at == scene.pick, dx);
}

/// A panel's outline colour: red when it rejects, amber when picked, else its vote's.
fn edge_color(magus: &Magus, picked: bool) -> Rgb {
    match magus.vote {
        Vote::Reject if picked => mix(hue::bad(), hue::bright(), 0.35),
        Vote::Reject => hue::bad(),
        _ if picked => hue::busy(),
        _ => color_of(magus.vote, magus.offline, false),
    }
}

/// A panel's outline, over everything on it.
pub(super) fn edge(canvas: &mut Canvas, scene: &Scene, magus: &Magus, tile: &Tile, picked: bool, dx: i32) {
    let color = edge_color(magus, picked);
    let outline = &tile.cells.outline;
    for (x, y, glyph) in outline {
        canvas.set(x + dx, *y, *glyph, color);
    }
    let dash = motion::progress(scene.moves.picked, motion::PICK, scene.now, scene.still);
    if picked && dash < 1.0 && !outline.is_empty() {
        let from = (outline.len() as f64 * dash) as usize;
        for (x, y, glyph) in outline.iter().cycle().skip(from).take(outline.len() / DASH + 2) {
            canvas.set(x + dx, *y, *glyph, hue::bright());
        }
    }
}

/// The hub: `M A G I` alone between the pipes, bold, nothing round it.
fn hub(canvas: &mut Canvas, layout: &Layout) {
    let (x, row) = layout.label;
    canvas.fill(x, row, HUB_WORD.len(), 1, None);
    canvas.put(x, row, HUB_WORD, hue::accent(), None, true);
}

/// A label in a panel's row, centred: letter-spaced when asked and it fits, else cut to fit - on a solid patch, white
/// on red where the red covers most of it, else on the panel's fill.
fn label(
    canvas: &mut Canvas,
    (tile, dx): (&Tile, i32),
    row: i32,
    text: &str,
    ink: (Rgb, Option<Rgb>),
    spread: bool,
    bold: bool,
) {
    let Some((left, right)) = tile.cells.span(row, 2) else { return };
    let (left, right) = (left + dx, right + dx);
    let room = (right - left + 1).max(0) as usize;
    let spaced = letter_spaced(text);
    let text = if spread && spaced.width() + 2 <= room { spaced } else { super::cut(text, room.saturating_sub(2)) };
    let wide = text.width() as i32;
    let x = left + (room as i32 - wide) / 2;
    let (fg, bg) = patch(canvas, (x - 1, x + wide), row, ink);
    canvas.put(x - 1, row, " ", fg, Some(bg), false);
    canvas.put(x, row, &text, fg, Some(bg), bold);
    canvas.put(x + wide, row, " ", fg, Some(bg), false);
}

/// The colours a label takes over cells `from` to `to` of `row`: its own background if it has one, white on red where
/// most is red, else its ink on the fill under it.
pub(super) fn patch(canvas: &Canvas, (from, to): (i32, i32), row: i32, (fg, bg): (Rgb, Option<Rgb>)) -> (Rgb, Rgb) {
    if let Some(bg) = bg {
        return (fg, bg);
    }
    let reds = (from..=to).filter(|x| canvas.get(*x, row) == Some(hue::bad())).count() as i32;
    if reds * 2 > to - from + 1 {
        return (hue::bright(), hue::bad());
    }
    let under =
        (from..=to).find_map(|x| canvas.get(x, row).filter(|color| *color != hue::bad())).unwrap_or(hue::pale_dim());
    (fg, under)
}

/// A panel's words: its name, its stamp and its fact - or a cluster's apps, a row each.
fn words(canvas: &mut Canvas, scene: &Scene, magus: &Magus, tile: &Tile, dx: i32) {
    let (top, bottom) = (tile.shape.top + 1, tile.shape.bottom - 2);
    let title = if magus.offline { magus.name.clone() } else { format!("{}·{}", magus.name, magus.number) };
    if magus.rows.is_empty() {
        let middle = (top + bottom) / 2;
        label(canvas, (tile, dx), middle - 1, &title, (hue::ink(), None), true, true);
        let (stamp, fg, bg) = stamp(scene.labels, magus);
        if !stamp.is_empty() {
            label(canvas, (tile, dx), middle + 1, stamp, (fg, bg), false, true);
        }
        label(canvas, (tile, dx), middle + 2, &magus.fact, (hue::ink(), None), false, false);
        return;
    }
    label(canvas, (tile, dx), top + 1, &title, (hue::ink(), None), true, true);
    cluster_rows(canvas, scene, magus, tile, (top + 3, bottom));
}

/// A cluster's apps from page `scene.page`, each with its vote's stamp, and which page it is.
fn cluster_rows(canvas: &mut Canvas, scene: &Scene, magus: &Magus, tile: &Tile, (from, bottom): (i32, i32)) {
    let room = (bottom - from).max(1) as usize;
    let pages = magus.rows.len().div_ceil(room).max(1);
    let page = scene.page.min(pages - 1);
    for (at, (name, vote)) in magus.rows.iter().skip(page * room).take(room).enumerate() {
        let row = from + at as i32;
        let Some((left, right)) = tile.cells.span(row, 2) else { continue };
        let (mark, fg, bg) = stamp(scene.labels, &Magus { vote: *vote, ..Magus::default() });
        let mark_cells = mark.width() as i32;
        let name = super::cut(name, (right - left - mark_cells - 1).max(1) as usize);
        let (ink, under) = patch(canvas, (left, right), row, (hue::ink(), None));
        canvas.fill(left, row, (right - left + 1) as usize, 1, Some(under));
        canvas.put(left, row, &name, ink, None, false);
        canvas.put(right - mark_cells + 1, row, mark, fg, bg, true);
    }
    if pages > 1 {
        label(canvas, (tile, 0), bottom, &format!("[ {}/{pages} ]", page + 1), (hue::ink(), None), false, false);
    }
}

/// A vote's stamp: `承認`, `否決` white on red, `審議中`, or a dash for none.
pub(super) fn stamp(labels: Labels, magus: &Magus) -> (&'static str, Rgb, Option<Rgb>) {
    match magus.vote {
        _ if magus.offline => ("", hue::ink(), None),
        Vote::Approve => (labels.approve(), hue::ink(), None),
        Vote::Reject => (labels.rejected(), hue::bright(), Some(hue::bad())),
        Vote::Deciding => (labels.deliberating(), hue::ink(), None),
        Vote::Abstain => ("—", hue::ink(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::magi::verdict::{self, AppFacts, Tests};

    pub(crate) fn board(failed: usize) -> (Facts, Board) {
        let up = |key: &str| AppFacts {
            key: key.into(),
            name: key.into(),
            built: true,
            running: true,
            up: true,
            ..AppFacts::default()
        };
        let failing: Vec<String> = (0..failed).map(|at| format!("Case{at}")).collect();
        let facts = Facts {
            apps: vec![up("orders"), up("billing")],
            tests: Tests { passed: 100, failed, ran: 2, failing, ..Tests::default() },
            ..Facts::default()
        };
        let board = verdict::board(&facts, Deal::Statements);
        (facts, board)
    }

    fn drawn(pick: usize, failed: usize) -> Canvas {
        let (facts, board) = board(failed);
        let geometry = geometry(&board, 120, 36, None);
        let mut moves = Moves::default();
        for (magus, tile) in board.magi.iter().zip(&geometry.panels) {
            let target = if magus.vote == Vote::Reject { mosaic::count(magus.share, tile.blocks.len()) } else { 0 };
            moves.mosaic.update(&magus.name, target, tile.blocks.len(), Instant::now(), true);
        }
        let scene = Scene {
            board: &board,
            facts: &facts,
            labels: Labels::default(),
            deal: Deal::Statements,
            pick,
            page: 0,
            moves: &moves,
            now: Instant::now(),
            still: true,
            clock: 0.0,
            geometry: &geometry,
        };
        let mut canvas = Canvas::new(120, 36);
        draw(&mut canvas, &scene, 1.0);
        canvas
    }

    #[test]
    fn picking_a_panel_only_turns_its_outline_amber_it_never_moves_or_grows() {
        let (_, board) = board(0);
        let geometry = geometry(&board, 120, 36, None);
        for (at, tile) in geometry.panels.iter().enumerate().take(3) {
            let (picked, other) = (drawn(at, 0), drawn((at + 1) % 3, 0));
            for (x, y, glyph) in &tile.cells.outline {
                assert_eq!(picked.glyph(*x, *y), Some(*glyph), "panel {at}: the same cells");
                assert_eq!(other.glyph(*x, *y), Some(*glyph));
                assert_eq!(picked.get(*x, *y), Some(hue::busy()), "panel {at}: picked, its outline is amber");
                assert_eq!(other.get(*x, *y), Some(hue::pale()), "panel {at}: else its vote's colour");
            }
        }
    }

    #[test]
    fn the_red_eats_in_from_the_corner_and_labels_sit_on_a_solid_patch() {
        let canvas = drawn(0, 60);
        let (_, board) = board(60);
        let geometry = geometry(&board, 120, 36, None);
        let tile = &geometry.panels[1];
        let red = tile.cells.fill.iter().filter(|(x, y, _)| canvas.get(*x, *y) == Some(hue::bad())).count();
        assert!(red * 4 > tile.cells.fill.len(), "60 of 160 failed: much of BALTHASAR is red");
        let corner = tile.cells.fill.iter().min_by_key(|(x, y, _)| x + y * 2).unwrap();
        assert_eq!(canvas.get(corner.0, corner.1), Some(hue::bad()), "from its top left");
        assert!(
            tile.cells.outline.iter().all(|(x, y, _)| canvas.get(*x, *y) == Some(hue::bad())),
            "rejecting: a red outline"
        );
        assert!(
            geometry.panels[0].cells.fill.iter().all(|(x, y, _)| canvas.get(*x, *y) != Some(hue::bad())),
            "MELCHIOR approves"
        );

        let mut patchy = Canvas::new(10, 2);
        patchy.fill(0, 0, 10, 2, Some(hue::pale_dim()));
        assert_eq!(patch(&patchy, (0, 9), 0, (hue::ink(), None)), (hue::ink(), hue::pale_dim()), "on the panel's fill");
        patchy.fill(0, 0, 7, 1, Some(hue::bad()));
        assert_eq!(
            patch(&patchy, (0, 9), 0, (hue::ink(), None)),
            (hue::bright(), hue::bad()),
            "mostly red: white on red"
        );
        assert_eq!(patch(&patchy, (0, 9), 1, (hue::ink(), None)), (hue::ink(), hue::pale_dim()));
        assert_eq!(
            patch(&patchy, (0, 9), 0, (hue::bright(), Some(hue::bad()))),
            (hue::bright(), hue::bad()),
            "a stamp keeps its own"
        );
    }

    #[test]
    fn the_geometry_is_kept_while_the_size_and_the_panels_stay() {
        let (_, board) = board(0);
        let first = geometry(&board, 120, 36, None);
        let kept = geometry(&board, 120, 36, Some(first.clone()));
        assert_eq!(kept, first);
        let resized = geometry(&board, 160, 46, Some(first.clone()));
        assert_ne!(resized.key, first.key);
        assert!(resized.panels[0].shape.size().0 > first.panels[0].shape.size().0);
    }
}
