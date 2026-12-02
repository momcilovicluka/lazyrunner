//! Screen A, the verdict (定期検診): three mint panels round the MAGI hub, joined by orange bars, the status block on
//! the left and the verdict box on the right. A rejecting panel is eaten by the red mosaic and the headings turn to
//! 提訴 / 決議; a magi still deciding is pale blue. By app the panels are the apps - a ring of six past three, clusters
//! by side past six. Below 100 × 30 the panels stack, the verdict box under them. The panels' pixels - where they are,
//! their edges, the order their red spreads in - are worked out once for a size ([`Geometry`]); a frame only paints.

use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Instant;

use unicode_width::UnicodeWidthStr;

use super::canvas::{AMBER, BLACK, BLUE, Canvas, GREEN, MINT, ORANGE, ORANGE_DIM, RED, Rgb, WHITE, mix};
use super::labels::{self, Labels};
use super::layout::{self, Layout, Shape, span};
use super::letter_spaced;
use super::mosaic::{self, Block};
use super::motion::{self, Moves, ease};
use super::poly;
use super::verdict::{Board, Deal, Facts, Magus, SIX, Side, Verdict, Vote};

/// The least room the full layout takes; below it the compact one.
pub const FULL: (usize, usize) = (100, 30);
/// The status block's lines start this far in.
const INDENT: i32 = 4;
/// How many cells the verdict box grows by as `終了` stamps in.
const STAMP_GROWTH: f64 = 3.0;
/// A panel's edge, pixels thick: picked, it's thicker.
const EDGE: i32 = 1;
const EDGE_PICKED: i32 = 2;
/// The hub's word, and its box's width.
const HUB_WORD: &str = "M A G I";
const HUB_WIDE: i32 = 9;
/// The kanji and letters the split-flap turns through.
const FLAP_KANJI: [char; 10] = ['承', '認', '否', '決', '審', '議', '中', '待', '機', '終'];
const FLAP_LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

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
    fn since(&self, at: Instant) -> f64 {
        self.now.saturating_duration_since(at).as_secs_f64()
    }

    /// How long the opening has played, while it plays.
    fn boot(&self) -> Option<f64> {
        self.moves.boot.filter(|_| !self.still).map(|at| self.since(at)).filter(|t| *t < motion::BOOT.as_secs_f64())
    }
}

/// A panel's pixels: its shape, the pixels in it, its edge thin and thick, and the order its red spreads in.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels {
    pub shape: Shape,
    pub inside: Vec<(i32, i32)>,
    pub edges: [Vec<(i32, i32)>; 2],
    pub blocks: Vec<Block>,
}

impl Pixels {
    fn of(shape: Shape, name: &str) -> Self {
        let inside = shape.pixels();
        let edge = |thick: i32| -> Vec<(i32, i32)> {
            let out =
                |x: i32, y: i32| (-thick..=thick).any(|dy| (-thick..=thick).any(|dx| !shape.contains(x + dx, y + dy)));
            inside.iter().copied().filter(|(x, y)| out(*x, *y)).collect()
        };
        let edges = [edge(EDGE), edge(EDGE_PICKED)];
        Self { shape, blocks: mosaic::order(name, &shape), inside, edges }
    }
}

/// Screen A's panels worked out for a size and the panels' names: kept while those stay.
#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    key: (usize, usize, u64),
    /// The full layout (none: the compact one).
    pub layout: Option<Layout>,
    pub panels: Vec<Pixels>,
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

/// The geometry for `board` on `cells` × `height`: `known` again when it's still right, else worked out.
pub fn geometry(board: &Board, cells: usize, height: usize, known: Option<Geometry>) -> Geometry {
    let names = names(board, cells, height);
    let mut hasher = DefaultHasher::new();
    names.hash(&mut hasher);
    let key = (cells, height, hasher.finish());
    if let Some(known) = known.filter(|known| known.key == key) {
        return known;
    }
    let (layout, shapes) = if compact_size(cells, height) {
        (None, compact_shapes(cells, height))
    } else {
        let layout = layout_for(names.len(), cells, height - 1);
        let shapes = layout.slots.iter().map(|slot| slot.shape).collect();
        (Some(layout), shapes)
    };
    let panels = shapes.into_iter().zip(&names).map(|(shape, name)| Pixels::of(shape, name)).collect();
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
            Shape { left: 1, top: top * 2, right: cells as i32 - 1, bottom: (top + tall) * 2, cut: 4, corners }
        })
        .collect()
}

/// The compact panels' rows, and the gap between them.
fn compact_rows(rows: i32) -> (i32, i32) {
    let tall = ((rows - 5) / 3).clamp(2, 5);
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
        compact(canvas, scene);
        return;
    };
    let boot = scene.boot();
    if let Some(t) = boot.filter(|t| *t < motion::SCAN.as_secs_f64()) {
        scan(canvas, scene, t / motion::SCAN.as_secs_f64());
        return;
    }
    let opening = boot.map(|t| t - motion::SCAN.as_secs_f64());
    bars(canvas, scene, layout, fold);
    for (at, (magus, pixels)) in scene.board.magi.iter().zip(&scene.geometry.panels).enumerate() {
        if fold < 1.0 {
            folding(canvas, magus, &pixels.shape.scaled(layout.hub, ease(fold).max(0.02)));
        } else {
            panel(canvas, scene, magus, pixels, (at, layout.hub), opening);
        }
    }
    hub(canvas, layout, fold);
    if fold < 1.0 || opening.is_some() {
        keys(canvas, scene);
        return;
    }
    for (magus, pixels) in scene.board.magi.iter().zip(&scene.geometry.panels) {
        words(canvas, scene, magus, &pixels.shape.shifted(shake(scene, magus)));
    }
    status(canvas, scene, layout.status);
    verdict_box(canvas, scene, layout);
    keys(canvas, scene);
}

/// A panel's sideways shake at its first failure, in cells.
fn shake(scene: &Scene, magus: &Magus) -> i32 {
    scene.moves.shake(&magus.name, scene.now, scene.still)
}

/// A panel's colour for a vote.
pub fn fill_of(vote: Vote, offline: bool) -> Rgb {
    match vote {
        _ if offline => BLUE,
        Vote::Approve | Vote::Reject => MINT,
        Vote::Deciding | Vote::Abstain => BLUE,
    }
}

/// A panel's colour now: fading from its old one after its vote changed, white for a frame.
fn fill_now(scene: &Scene, magus: &Magus) -> Rgb {
    let (before, faded, white) = scene.moves.fade(&magus.name, scene.now, scene.still);
    let now = fill_of(magus.vote, magus.offline);
    match before {
        _ if white => WHITE,
        Some(before) => mix(fill_of(before, magus.offline), now, faded),
        None => now,
    }
}

/// The orange bars from the hub to each panel (the classic three also joined under the hub): pulsing round while
/// they deliberate, a glint running out as all turns green.
fn bars(canvas: &mut Canvas, scene: &Scene, layout: &Layout, fold: f64) {
    let deliberating = scene.board.verdict == Verdict::Deliberating && !scene.still;
    let turn = scene.clock / motion::PASS.as_secs_f64();
    for (at, slot) in layout.slots.iter().enumerate().take(scene.board.magi.len()) {
        let lit = deliberating && (turn as usize) % layout.slots.len().max(1) == at;
        let color = if lit {
            AMBER
        } else if deliberating {
            ORANGE_DIM
        } else {
            ORANGE
        };
        let end = slot.shape.scaled(layout.hub, ease(fold).max(0.02)).centre();
        poly::bar(canvas, layout.hub, end, 3.0, color);
        let stamp = motion::progress(scene.moves.stamp, motion::STAMP, scene.now, scene.still);
        if stamp < 1.0 {
            let glint = (layout.hub.0 + (end.0 - layout.hub.0) * stamp, layout.hub.1 + (end.1 - layout.hub.1) * stamp);
            poly::bar(canvas, glint, (glint.0 + 1.0, glint.1), 3.0, WHITE);
        }
    }
    if let Some((from, to)) = layout.floor.filter(|_| fold >= 1.0) {
        poly::bar(canvas, from, to, 2.0, if deliberating { ORANGE_DIM } else { ORANGE });
    }
}

/// A panel folding into the hub or out of it: its fill and its edge, worked out as it goes.
fn folding(canvas: &mut Canvas, magus: &Magus, shape: &Shape) {
    let fill = fill_of(magus.vote, magus.offline);
    for (x, y) in shape.pixels() {
        let edge = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|(dx, dy)| !shape.contains(x + dx, y + dy));
        canvas.set(x, y, if edge { ORANGE } else { fill });
    }
}

/// A panel: filled (fading from its old colour after a vote changed), the red on it, then its edge over both in one
/// colour - thicker when picked, a dash running round it once as it's picked - traced, then flooded from the hub,
/// while it opens. Picking it never moves it.
fn panel(
    canvas: &mut Canvas,
    scene: &Scene,
    magus: &Magus,
    pixels: &Pixels,
    place: (usize, (f64, f64)),
    opening: Option<f64>,
) {
    let (at, hub) = place;
    let dx = shake(scene, magus);
    let count = scene.board.magi.len().max(1) as f64;
    let trace = motion::TRACE.as_secs_f64();
    if let Some(t) = opening.filter(|t| *t < trace) {
        let share = ((t - trace / count * at as f64) / (trace / count)).clamp(0.0, 1.0);
        let outline = pixels.shape.poly().outline();
        for (x, y) in outline.iter().take((outline.len() as f64 * share) as usize) {
            canvas.set(*x, *y, ORANGE);
        }
        return;
    }
    let fill = fill_now(scene, magus);
    let flood = opening.map(|t| {
        let left = (motion::BOOT - motion::SCAN - motion::TRACE).as_secs_f64();
        let reach = (canvas.width as f64).hypot(canvas.rows() as f64);
        ((t - trace) / left).clamp(0.0, 1.0) * reach
    });
    for (x, y) in &pixels.inside {
        if flood.is_none_or(|reach| (f64::from(*x) - hub.0).hypot(f64::from(*y) - hub.1) <= reach) {
            canvas.set(x + dx, *y, fill);
        }
    }
    if flood.is_none() {
        let shown = scene.moves.mosaic.shown(&magus.name, scene.now);
        mosaic::paint(canvas, &pixels.shape, &pixels.blocks, shown, RED, dx);
    }
    edge(canvas, scene, magus, pixels, at == scene.pick, dx);
}

/// A panel's edge colour: red when it rejects, bright when picked.
fn edge_color(vote: Vote, picked: bool) -> Rgb {
    match vote {
        Vote::Reject if picked => mix(RED, WHITE, 0.35),
        Vote::Reject => RED,
        _ if picked => AMBER,
        _ => ORANGE,
    }
}

/// A panel's edge, over everything on it.
fn edge(canvas: &mut Canvas, scene: &Scene, magus: &Magus, pixels: &Pixels, picked: bool, dx: i32) {
    let color = edge_color(magus.vote, picked);
    for (x, y) in &pixels.edges[usize::from(picked)] {
        canvas.set(x + dx, *y, color);
    }
    let dash = motion::progress(scene.moves.picked, motion::PICK, scene.now, scene.still);
    if picked && dash < 1.0 {
        let walk = pixels.shape.poly().outline();
        let from = (walk.len() as f64 * dash) as usize;
        for (x, y) in walk.iter().cycle().skip(from).take(walk.len() / 8 + 2) {
            canvas.set(x + dx, *y, WHITE);
        }
    }
}

/// The hub: `M A G I` in a box between the panels, nothing behind it.
fn hub(canvas: &mut Canvas, layout: &Layout, fold: f64) {
    let (x, row) = (layout.hub.0 as i32 - HUB_WIDE / 2, (layout.hub.1 / 2.0) as i32 - 1);
    canvas.fill(x - 1, row, (HUB_WIDE + 2) as usize, 3, None);
    if fold <= 0.5 {
        return;
    }
    let line = "─".repeat((HUB_WIDE - 2) as usize);
    canvas.put(x, row, &format!("┌{line}┐"), ORANGE, None, false);
    canvas.put(x, row + 1, "│", ORANGE, None, false);
    canvas.put(x + 1, row + 1, HUB_WORD, ORANGE, None, true);
    canvas.put(x + HUB_WIDE - 1, row + 1, "│", ORANGE, None, false);
    canvas.put(x, row + 2, &format!("└{line}┘"), ORANGE, None, false);
}

/// A label in a panel's row, centred: letter-spaced when asked and it fits, else cut to fit - on a solid patch, white
/// on red where the red covers most of it, else on the panel's colour.
fn label(canvas: &mut Canvas, shape: &Shape, row: i32, text: &str, ink: (Rgb, Option<Rgb>), spread: bool, bold: bool) {
    let Some((left, right)) = span(shape, row, 1, 2) else { return };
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
/// most is red, else its ink on the colour under it.
fn patch(canvas: &Canvas, (from, to): (i32, i32), row: i32, (fg, bg): (Rgb, Option<Rgb>)) -> (Rgb, Rgb) {
    if let Some(bg) = bg {
        return (fg, bg);
    }
    let red = |x: i32| canvas.get(x, row * 2) == Some(RED) || canvas.get(x, row * 2 + 1) == Some(RED);
    let reds = (from..=to).filter(|x| red(*x)).count() as i32;
    if reds * 2 > to - from + 1 {
        return (WHITE, RED);
    }
    let under = (from..=to).find_map(|x| canvas.get(x, row * 2 + 1).filter(|color| *color != RED)).unwrap_or(MINT);
    (fg, under)
}

/// A panel's words: its name, its stamp and its fact - or a cluster's apps, a row each.
fn words(canvas: &mut Canvas, scene: &Scene, magus: &Magus, shape: &Shape) {
    let (top, bottom) = ((shape.top + 1) / 2, (shape.bottom - 2) / 2);
    let title = if magus.offline { magus.name.clone() } else { format!("{}·{}", magus.name, magus.number) };
    if magus.rows.is_empty() {
        let middle = (top + bottom) / 2;
        label(canvas, shape, middle - 1, &title, (BLACK, None), true, true);
        let (stamp, fg, bg) = stamp(scene.labels, magus);
        if !stamp.is_empty() {
            label(canvas, shape, middle + 1, stamp, (fg, bg), false, true);
        }
        label(canvas, shape, middle + 2, &magus.fact, (BLACK, None), false, false);
        return;
    }
    label(canvas, shape, top + 1, &title, (BLACK, None), true, true);
    cluster_rows(canvas, scene, magus, shape, top + 3, bottom);
}

/// A cluster's apps from page `scene.page`, each with its vote's stamp, and which page it is.
fn cluster_rows(canvas: &mut Canvas, scene: &Scene, magus: &Magus, shape: &Shape, from: i32, bottom: i32) {
    let room = (bottom - from).max(1) as usize;
    let pages = magus.rows.len().div_ceil(room).max(1);
    let page = scene.page.min(pages - 1);
    for (at, (name, vote)) in magus.rows.iter().skip(page * room).take(room).enumerate() {
        let row = from + at as i32;
        let Some((left, right)) = span(shape, row, 1, 2) else { continue };
        let (mark, fg, bg) = stamp(scene.labels, &Magus { vote: *vote, ..Magus::default() });
        let mark_cells = mark.width() as i32;
        let name = super::cut(name, (right - left - mark_cells - 1).max(1) as usize);
        let (ink, under) = patch(canvas, (left, right), row, (BLACK, None));
        canvas.fill(left, row, (right - left + 1) as usize, 1, Some(under));
        canvas.put(left, row, &name, ink, None, false);
        canvas.put(right - mark_cells + 1, row, mark, fg, bg, true);
    }
    if pages > 1 {
        label(canvas, shape, bottom, &format!("[ {}/{pages} ]", page + 1), (BLACK, None), false, false);
    }
}

/// A vote's stamp: `承認`, `否決` white on red, `審議中`, or a dash for none.
fn stamp(labels: Labels, magus: &Magus) -> (&'static str, Rgb, Option<Rgb>) {
    match magus.vote {
        _ if magus.offline => ("", BLACK, None),
        Vote::Approve => (labels.approve(), BLACK, None),
        Vote::Reject => (labels.rejected(), WHITE, Some(RED)),
        Vote::Deciding => (labels.deliberating(), BLACK, None),
        Vote::Abstain => ("—", BLACK, None),
    }
}

/// A heading's kanji spaced out (letters and figures as they are).
fn spaced(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    for (at, c) in chars.iter().enumerate() {
        out.push(*c);
        if !c.is_ascii() && chars.get(at + 1).is_some_and(|next| !next.is_ascii()) {
            out.push(' ');
        }
    }
    out
}

/// The status block, top left: the heading, `CODE` in bold, and the file, branch, mode and priority.
fn status(canvas: &mut Canvas, scene: &Scene, room: usize) {
    let board = scene.board;
    let heading = if board.appeal { scene.labels.appeal() } else { scene.labels.periodic() };
    canvas.put(2, 0, &spaced(heading), ORANGE, None, true);
    canvas.put(1, 1, &"═".repeat(room.saturating_sub(2)), GREEN, None, false);
    let code = format!("{}:{}", labels::CODE, board.code);
    let spread = letter_spaced(&code);
    let code = if spread.width() + 2 <= room { spread } else { super::cut(&code, room.saturating_sub(2)) };
    canvas.put(2, 3, &code, ORANGE, None, true);
    let mode = if scene.facts.watching { labels::ON } else { labels::OFF };
    let lines = [
        format!("{}:{}", labels::FILE, scene.facts.project.to_uppercase()),
        format!("{}:{}", labels::EXTENTION, scene.facts.branch.to_uppercase()),
        format!("{}:{mode}", labels::EX_MODE),
        format!("{}:{}", labels::PRIORITY, board.priority),
    ];
    for (at, line) in lines.iter().enumerate() {
        let line = super::cut(line, room.saturating_sub(INDENT as usize));
        canvas.put(INDENT, 5 + at as i32, &line, ORANGE, None, false);
    }
}

/// The verdict's word, colour, the line over its box and the one under it.
fn verdict_words(scene: &Scene) -> (String, Rgb, String, String) {
    let labels = scene.labels;
    let by_app = scene.deal == Deal::Apps;
    match &scene.board.verdict {
        Verdict::AllGreen => (labels.complete().into(), GREEN, labels::ALL_GREEN.into(), String::new()),
        Verdict::Majority { approve, voted, dissent } => {
            let word =
                if by_app { format!("{} {approve} OF {voted}", labels.passed()) } else { labels.passed().to_string() };
            (word, AMBER, format!("MAJORITY {approve} OF {voted}"), format!("DISSENT · {}", dissent.join(", ")))
        }
        Verdict::Rejected => {
            let against: Vec<&str> = scene
                .board
                .magi
                .iter()
                .filter(|magus| magus.vote == Vote::Reject)
                .map(|magus| magus.name.as_str())
                .collect();
            (labels.rejected().into(), RED, "REJECTED".into(), format!("AGAINST · {}", against.join(", ")))
        }
        Verdict::Deliberating => (labels.deliberating().into(), ORANGE, "UNDER DELIBERATION".into(), String::new()),
        Verdict::Standby => (labels.standby().into(), BLUE, "NO DATA".into(), String::new()),
    }
}

/// The verdict's word for the motion (its split-flap turns when this changes).
pub fn word(scene: &Scene) -> String {
    verdict_words(scene).0
}

/// The right side: the heading between double lines, and the verdict box - flipping over to a new word, `終了`
/// stamping in, `審議中` blinking.
fn verdict_box(canvas: &mut Canvas, scene: &Scene, layout: &Layout) {
    let (left, wide) = (layout.right as i32, canvas.width.saturating_sub(layout.right + 1));
    let heading = if scene.board.appeal { scene.labels.resolution() } else { scene.labels.periodic() };
    let line = "═".repeat(wide);
    let row = layout.heading as i32;
    canvas.put(left, row - 1, &line, GREEN, None, false);
    put_centred(canvas, left, wide, row, &spaced(heading), ORANGE, true);
    canvas.put(left, row + 1, &line, GREEN, None, false);
    let (word, color, over, under) = verdict_words(scene);
    let top = layout.caption as i32;
    put_centred(canvas, left, wide, top, &over, color, false);
    let stamp = motion::progress(scene.moves.stamp, motion::STAMP, scene.now, scene.still);
    let grow = ((1.0 - ease(stamp)) * STAMP_GROWTH).round() as i32;
    let (box_left, box_wide) = (left + 2 - grow, wide as i32 - 4 + grow * 2);
    let inner = "═".repeat((box_wide - 2).max(0) as usize);
    canvas.put(box_left, top + 1, &format!("╔{inner}╗"), color, None, false);
    canvas.put(box_left, top + 2, "║", color, None, false);
    canvas.put(box_left + box_wide - 1, top + 2, "║", color, None, false);
    canvas.put(box_left, top + 3, &format!("╚{inner}╝"), color, None, false);
    let blink = scene.board.verdict == Verdict::Deliberating
        && !scene.still
        && scene.clock % motion::BLINK.as_secs_f64() > motion::BLINK.as_secs_f64() * 0.66;
    if !blink {
        put_centred(
            canvas,
            box_left + 1,
            (box_wide - 2).max(0) as usize,
            top + 2,
            &flap(scene, &spaced(&word)),
            color,
            true,
        );
    }
    put_centred(canvas, left, wide, top + 4, &super::cut(&under, wide), color, false);
}

/// The word as the split-flap shows it: the letters still turning are others for now.
fn flap(scene: &Scene, word: &str) -> String {
    let Some((_, _, at)) = &scene.moves.word else { return word.to_string() };
    let turned = motion::progress(Some(*at), motion::FLIP, scene.now, scene.still);
    if turned >= 1.0 {
        return word.to_string();
    }
    let count = word.chars().count().max(1);
    let tick = (scene.since(*at) * 40.0) as usize;
    word.chars()
        .enumerate()
        .map(|(at, c)| {
            if c == ' ' || turned >= (at + 1) as f64 / count as f64 {
                return c;
            }
            if c.is_ascii() {
                FLAP_LETTERS.chars().nth((tick + at * 7) % FLAP_LETTERS.len()).unwrap_or(c)
            } else {
                FLAP_KANJI[(tick + at * 3) % FLAP_KANJI.len()]
            }
        })
        .collect()
}

fn put_centred(canvas: &mut Canvas, left: i32, wide: usize, row: i32, text: &str, color: Rgb, bold: bool) {
    let cells = text.width();
    canvas.put(left + (wide.saturating_sub(cells) / 2) as i32, row, text, color, None, bold);
}

/// The screen's keys, on its last row.
fn keys(canvas: &mut Canvas, scene: &Scene) {
    let deal = if scene.deal == Deal::Apps { "BY STATEMENT" } else { "BY APP" };
    let page = if scene.board.magi.iter().any(|magus| !magus.rows.is_empty()) { " · [ ] PAGE" } else { "" };
    let text = format!(" ← → PICK · Enter OPEN · r RUN · v TYPE-B · m {deal} · T TESTS{page} · Esc OFF");
    canvas.put(0, canvas.height as i32 - 1, &text, ORANGE_DIM, None, false);
}

/// The opening's first part: orange scan lines sweeping down while the system types in.
fn scan(canvas: &mut Canvas, scene: &Scene, through: f64) {
    let rows = canvas.rows() as i32;
    let sweep = (f64::from(rows) * through) as i32;
    for y in (0..=sweep).rev().step_by(6) {
        let color = if y == sweep { ORANGE } else { ORANGE_DIM };
        for x in 0..canvas.width as i32 {
            canvas.set(x, y, color);
        }
    }
    let typed = (through * 80.0) as usize;
    let mut left = typed;
    let lines = labels::BOOT_LINES.iter().map(|line| line.to_string()).chain([scene.labels.boot().to_string()]);
    for (at, line) in lines.enumerate() {
        let shown: String = line.chars().take(left).collect();
        left = left.saturating_sub(line.chars().count());
        let row = 1 + at as i32;
        canvas.fill(2, row, shown.width(), 1, None);
        canvas.put(2, row, &shown, ORANGE, None, true);
    }
}

/// The compact layout: the panels stacked, the verdict box under them.
fn compact(canvas: &mut Canvas, scene: &Scene) {
    let rows = canvas.height as i32 - 1;
    let wide = canvas.width as i32;
    let board = scene.board;
    let heading = if board.appeal { scene.labels.appeal() } else { scene.labels.periodic() };
    let mut head = canvas.put(1, 0, heading, ORANGE, None, true) as i32 + 2;
    let line = format!("{}:{} · {}:{}", labels::CODE, board.code, labels::PRIORITY, board.priority);
    head += canvas.put(head, 0, &line, ORANGE, None, false) as i32 + 2;
    let branch = format!("{}:{}", labels::EXTENTION, scene.facts.branch.to_uppercase());
    canvas.put(head, 0, &branch, ORANGE_DIM, None, false);
    let magi = shown(board, scene.facts, canvas.width, canvas.height);
    for (at, (magus, pixels)) in magi.iter().zip(&scene.geometry.panels).enumerate() {
        let shape = &pixels.shape;
        for (x, y) in &pixels.inside {
            canvas.set(*x, *y, fill_now(scene, magus));
        }
        let shown = scene.moves.mosaic.shown(&magus.name, scene.now);
        mosaic::paint(canvas, shape, &pixels.blocks, shown, RED, 0);
        edge(canvas, scene, magus, pixels, at == scene.pick, 0);
        let middle = (shape.top / 2 + shape.bottom / 2 - 1) / 2;
        let Some((left, right)) = span(shape, middle, 1, 2) else { continue };
        let (ink, under) = patch(canvas, (left, right), middle, (BLACK, None));
        canvas.fill(left, middle, (right - left + 1) as usize, 1, Some(under));
        let (stamp, fg, bg) = stamp(scene.labels, magus);
        let title = format!("{}·{}", magus.name, magus.number);
        let used = canvas.put(left, middle, &title, ink, None, true) as i32;
        let used = used + 2 + canvas.put(left + used + 2, middle, stamp, fg, bg, true) as i32;
        let room = (right - left - used - 1).max(0) as usize;
        let fact = super::cut(&magus.fact, room);
        let cells = fact.width() as i32;
        canvas.put(right - cells + 1, middle, &fact, ink, None, false);
    }
    let (tall, gap) = compact_rows(rows);
    let top = 1 + 3 * (tall + gap) + 1 - gap;
    let (word, color, over, _) = verdict_words(scene);
    let word = spaced(&word);
    let box_wide = (word.width() as i32 + 8).max(24);
    let left = (wide - box_wide) / 2;
    let inner = "═".repeat((box_wide - 2) as usize);
    canvas.put(left, top, &format!("╔{inner}╗"), color, None, false);
    canvas.put(left, top + 1, "║", color, None, false);
    canvas.put(left + box_wide - 1, top + 1, "║", color, None, false);
    put_centred(canvas, left + 1, (box_wide - 2) as usize, top + 1, &flap(scene, &word), color, true);
    canvas.put(left, top + 2, &format!("╚{inner}╝"), color, None, false);
    put_centred(
        canvas,
        left + box_wide + 1,
        (wide - left - box_wide - 1).max(0) as usize,
        top + 1,
        &over,
        color,
        false,
    );
    keys(canvas, scene);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::magi::verdict::{self, AppFacts, Tests};

    fn board(failed: usize) -> (Facts, Board) {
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
        for (magus, pixels) in board.magi.iter().zip(&geometry.panels) {
            let target = if magus.vote == Vote::Reject { mosaic::count(magus.share, pixels.blocks.len()) } else { 0 };
            moves.mosaic.update(&magus.name, target, pixels.blocks.len(), Instant::now(), true);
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

    /// The pixels a panel's fill colour or edge lights.
    fn lit(canvas: &Canvas, shape: &Shape) -> Vec<(i32, i32)> {
        let rows = shape.top - 4..shape.bottom + 4;
        rows.flat_map(|y| (shape.left - 4..shape.right + 4).map(move |x| (x, y)))
            .filter(|(x, y)| shape.contains(*x, *y))
            .filter(|(x, y)| matches!(canvas.get(*x, *y), Some(color) if color == MINT || color == ORANGE || color == AMBER))
            .collect()
    }

    #[test]
    fn picking_a_panel_only_brightens_its_edge_it_never_moves_or_grows() {
        let (_, board) = board(0);
        let geometry = geometry(&board, 120, 36, None);
        for (at, panel) in geometry.panels.iter().enumerate().take(3) {
            let shape = panel.shape;
            let (picked, other) = (drawn(at, 0), drawn((at + 1) % 3, 0));
            let (bounds, before) = (lit(&picked, &shape), lit(&other, &shape));
            let extent = |pixels: &[(i32, i32)]| {
                let xs = pixels.iter().map(|(x, _)| *x);
                let ys = pixels.iter().map(|(_, y)| *y);
                (xs.clone().min(), xs.max(), ys.clone().min(), ys.max())
            };
            assert_eq!(extent(&bounds), extent(&before), "panel {at}: the same place and size");
            assert_eq!(
                extent(&before),
                (Some(shape.left), Some(shape.right - 1), Some(shape.top), Some(shape.bottom - 1))
            );
            let amber = |canvas: &Canvas| bounds.iter().filter(|(x, y)| canvas.get(*x, *y) == Some(AMBER)).count();
            assert!(amber(&picked) > 0 && amber(&other) == 0, "panel {at}: picked, its edge is bright");
        }
    }

    #[test]
    fn a_panels_edge_is_one_colour_all_round() {
        let canvas = drawn(1, 0);
        let (_, board) = board(0);
        let geometry = geometry(&board, 120, 36, None);
        for (at, pixels) in geometry.panels.iter().enumerate() {
            let colors: std::collections::HashSet<_> =
                pixels.edges[usize::from(at == 1)].iter().map(|(x, y)| canvas.get(*x, *y)).collect();
            assert_eq!(colors.len(), 1, "panel {at}: {colors:?}");
        }
    }

    #[test]
    fn the_red_eats_in_as_one_piece_and_labels_sit_on_a_solid_patch() {
        let canvas = drawn(0, 60);
        let (_, board) = board(60);
        let geometry = geometry(&board, 120, 36, None);
        let shape = geometry.panels[1].shape;
        let red: Vec<(i32, i32)> =
            shape.pixels().into_iter().filter(|(x, y)| canvas.get(*x, *y) == Some(RED)).collect();
        assert!(red.len() * 4 > shape.pixels().len(), "60 of 160 failed: much of BALTHASAR is red");
        assert!(geometry.panels[0].inside.iter().all(|(x, y)| canvas.get(*x, *y) != Some(RED)), "MELCHIOR approves");

        let mut patchy = Canvas::new(10, 2);
        patchy.fill(0, 0, 10, 2, Some(MINT));
        assert_eq!(patch(&patchy, (0, 9), 0, (BLACK, None)), (BLACK, MINT), "on the panel's colour");
        patchy.fill(0, 0, 7, 1, Some(RED));
        assert_eq!(patch(&patchy, (0, 9), 0, (BLACK, None)), (WHITE, RED), "mostly red: white on red");
        assert_eq!(patch(&patchy, (0, 9), 1, (BLACK, None)), (BLACK, MINT));
        assert_eq!(patch(&patchy, (0, 9), 0, (WHITE, Some(RED))), (WHITE, RED), "a stamp keeps its own");
    }

    #[test]
    fn the_geometry_is_kept_while_the_size_and_the_panels_stay() {
        let (_, board) = board(0);
        let first = geometry(&board, 120, 36, None);
        let kept = geometry(&board, 120, 36, Some(first.clone()));
        assert_eq!(kept, first);
        let resized = geometry(&board, 130, 36, Some(first.clone()));
        assert_ne!(resized.key, first.key);
        assert!(resized.panels[0].shape.size().0 > first.panels[0].shape.size().0);
    }
}
