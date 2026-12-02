//! Screen A, the verdict (定期検診): three mint panels round the MAGI hub, joined by orange bars, the status block on
//! the left and the verdict box on the right. A rejecting panel is eaten by the red mosaic and the headings turn to
//! 提訴 / 決議; a magi still deciding is pale blue. By app the panels are the apps - a ring of six past three, clusters
//! by side past six. Below 100 × 30 the panels stack, the verdict box under them.

use std::time::Instant;

use super::canvas::{AMBER, BLACK, BLUE, Canvas, GREEN, MINT, ORANGE, ORANGE_DIM, RED, Rgb, WHITE, mix};
use super::font;
use super::labels::{self, Labels};
use super::layout::{self, Layout, span};
use super::mosaic;
use super::motion::{self, Moves, ease};
use super::poly::{self, Point, Poly};
use super::verdict::{Board, Deal, Facts, LEAST_SHARE, Magus, SIX, Verdict, Vote};

/// The least room the full layout takes; below it the compact one.
pub const FULL: (usize, usize) = (100, 30);
/// The status block's lines start this far in.
const INDENT: i32 = 4;
/// How many cells the verdict box grows by as `終了` stamps in.
const STAMP_GROWTH: f64 = 3.0;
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

/// The layout the panels take.
pub fn layout_for(board: &Board, cells: usize, rows: usize) -> Layout {
    match board.magi.len() {
        count @ 4..=SIX => layout::ring(cells, rows, count),
        _ => layout::classic(cells, rows),
    }
}

/// The picking order: the panels from left to right.
pub fn order(board: &Board, cells: usize, rows: usize) -> Vec<usize> {
    let layout = layout_for(board, cells, rows);
    let mut order: Vec<usize> = (0..layout.slots.len().min(board.magi.len())).collect();
    order.sort_by(|a, b| {
        let (ca, cb) = (layout.slots[*a].poly.centre(), layout.slots[*b].poly.centre());
        ca.0.total_cmp(&cb.0).then(ca.1.total_cmp(&cb.1))
    });
    order
}

/// Draws screen A, its panels `fold` of the way out of the hub (1: in place).
pub fn draw(canvas: &mut Canvas, scene: &Scene, fold: f64) {
    if canvas.width < FULL.0 || canvas.height < FULL.1 {
        compact(canvas, scene);
        return;
    }
    let rows = canvas.height - 1;
    let layout = layout_for(scene.board, canvas.width, rows);
    let boot = scene.boot();
    if let Some(t) = boot.filter(|t| *t < motion::SCAN.as_secs_f64()) {
        scan(canvas, scene, t / motion::SCAN.as_secs_f64());
        return;
    }
    let opening = boot.map(|t| t - motion::SCAN.as_secs_f64());
    bars(canvas, scene, &layout, fold);
    for (at, magus) in scene.board.magi.iter().enumerate() {
        if let Some(poly) = placed(scene, &layout, at, fold) {
            panel(canvas, scene, magus, &poly, (at, layout.hub), opening);
        }
    }
    hub(canvas, &layout, fold);
    if fold < 1.0 || opening.is_some() {
        keys(canvas, scene);
        return;
    }
    for (at, magus) in scene.board.magi.iter().enumerate() {
        if let Some(poly) = placed(scene, &layout, at, fold) {
            words(canvas, scene, magus, &poly);
        }
    }
    status(canvas, scene, (0.34 * canvas.width as f64) as usize);
    verdict_box(canvas, scene, &layout);
    keys(canvas, scene);
}

/// A panel's shape where it is now: lifted when picked, shaken at its first failure, folded towards the hub.
fn placed(scene: &Scene, layout: &Layout, at: usize, fold: f64) -> Option<Poly> {
    let slot = layout.slots.get(at)?;
    let magus = scene.board.magi.get(at)?;
    let lift = if at == scene.pick { -2.0 } else { 0.0 };
    let shake = f64::from(scene.moves.shake(&magus.name, scene.now, scene.still));
    let poly = slot.poly.shifted(shake, lift);
    Some(if fold < 1.0 { poly.scaled(layout.hub, ease(fold).max(0.02)) } else { poly })
}

/// A panel's colour for a vote.
pub fn fill_of(vote: Vote, offline: bool) -> Rgb {
    match vote {
        _ if offline => BLUE,
        Vote::Approve | Vote::Reject => MINT,
        Vote::Deciding | Vote::Abstain => BLUE,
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
        let end = slot.poly.scaled(layout.hub, ease(fold).max(0.02)).centre();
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

/// A panel: filled (fading from its old colour after a vote changed, white for a frame), the mosaic on it, its
/// outline - traced, then flooded from the hub, while it opens.
fn panel(canvas: &mut Canvas, scene: &Scene, magus: &Magus, poly: &Poly, place: (usize, Point), opening: Option<f64>) {
    let (at, hub) = place;
    let count = scene.board.magi.len().max(1) as f64;
    let trace = motion::TRACE.as_secs_f64();
    if let Some(t) = opening.filter(|t| *t < trace) {
        let share = ((t - trace / count * at as f64) / (trace / count)).clamp(0.0, 1.0);
        let outline = poly.outline();
        for (x, y) in outline.iter().take((outline.len() as f64 * share) as usize) {
            canvas.set(*x, *y, ORANGE);
        }
        return;
    }
    let (before, faded, white) = scene.moves.fade(&magus.name, scene.now, scene.still);
    let now = fill_of(magus.vote, magus.offline);
    let fill = match before {
        _ if white => WHITE,
        Some(before) => mix(fill_of(before, magus.offline), now, faded),
        None => now,
    };
    let flood = opening.map(|t| {
        let left = (motion::BOOT - motion::SCAN - motion::TRACE).as_secs_f64();
        let reach = (canvas.width as f64).hypot(canvas.rows() as f64);
        ((t - trace) / left).clamp(0.0, 1.0) * reach
    });
    for (x, y) in poly.pixels() {
        let near = flood.is_none_or(|reach| (f64::from(x) - hub.0).hypot(f64::from(y) - hub.1) <= reach);
        if near {
            canvas.set(x, y, fill);
        }
    }
    if flood.is_none() {
        mosaic_on(canvas, scene, magus, poly);
    }
    outline(canvas, scene, magus, poly, at);
}

/// The red mosaic of a rejecting panel, and the clusters still dissolving.
fn mosaic_on(canvas: &mut Canvas, scene: &Scene, magus: &Magus, poly: &Poly) {
    let Some(lives) = scene.moves.mosaic.of(&magus.name) else { return };
    let shown = magus.causes.len().clamp(1, mosaic::MOST) as f64;
    let each = if magus.vote == Vote::Reject { magus.share / shown } else { LEAST_SHARE };
    let mut gone: Vec<&String> = lives.iter().filter(|(_, life)| life.gone.is_some()).map(|(cause, _)| cause).collect();
    gone.sort();
    let mut causes: Vec<&String> = lives.keys().collect();
    causes.sort();
    for cause in causes {
        if scene.still && lives.get(cause).is_some_and(|life| life.gone.is_some()) {
            continue;
        }
        let blocks = mosaic::cluster(cause, each);
        let delay = mosaic::STAGGER * gone.iter().position(|other| *other == cause).unwrap_or(0) as u32;
        let shown = mosaic::shown(lives.get(cause), blocks.len(), delay, scene.now, scene.still);
        mosaic::paint(canvas, poly, &blocks, shown, RED);
    }
}

/// A panel's edge: red when it rejects, bright when picked (a dash running round it once as it's picked).
fn outline(canvas: &mut Canvas, scene: &Scene, magus: &Magus, poly: &Poly, at: usize) {
    let picked = at == scene.pick;
    let color = match magus.vote {
        Vote::Reject => RED,
        _ if picked => AMBER,
        _ => ORANGE,
    };
    let edge = poly.outline();
    for (x, y) in &edge {
        canvas.set(*x, *y, color);
    }
    let dash = motion::progress(scene.moves.picked, motion::PICK, scene.now, scene.still);
    if picked && dash < 1.0 && !edge.is_empty() {
        let from = (edge.len() as f64 * dash) as usize;
        for (x, y) in edge.iter().cycle().skip(from).take(edge.len() / 8 + 2) {
            canvas.set(*x, *y, WHITE);
        }
    }
}

/// The hub: `MAGI` in orange on black, between the panels.
fn hub(canvas: &mut Canvas, layout: &Layout, fold: f64) {
    let wide = font::width(labels::MAGI) as i32;
    let (x, y) = ((layout.hub.0 as i32) - wide / 2, (layout.hub.1 as i32) - 2);
    let y = y - y.rem_euclid(2);
    for dy in -2..font::HEIGHT as i32 + 2 {
        for dx in -2..wide + 2 {
            canvas.unset(x + dx, y + dy);
        }
    }
    if fold > 0.5 {
        font::draw(canvas, x, y, labels::MAGI, ORANGE);
    }
}

/// A panel's words: its name (big when it fits), its stamp and its fact - or a cluster's apps, a row each.
fn words(canvas: &mut Canvas, scene: &Scene, magus: &Magus, poly: &Poly) {
    let (_, top, _, bottom) = poly.bounds();
    let (top, bottom) = ((top / 2.0).ceil() as i32, (bottom / 2.0).floor() as i32);
    let title = if magus.offline { magus.name.clone() } else { format!("{}·{}", magus.name, magus.number) };
    let lines = if magus.rows.is_empty() { 3 } else { 2 + magus.rows.len().min(4) as i32 };
    let big = (big_fits(poly, &title, top, bottom, lines)).then_some(font::ROWS as i32);
    let height = big.unwrap_or(1) + 1 + lines - 1;
    let mut row = if magus.rows.is_empty() { (top + bottom + 1) / 2 - height / 2 } else { top + 1 };
    match big {
        Some(cells) => {
            if let Some((left, right)) = span(poly, row, cells, 1) {
                let wide = font::width(&title) as i32;
                font::draw(canvas, left + (right - left + 1 - wide) / 2, row * 2, &title, BLACK);
            }
            row += cells + 1;
        }
        None => {
            centred(canvas, poly, row, &title, BLACK, None, true);
            row += 2;
        }
    }
    if magus.rows.is_empty() {
        let (stamp, fg, bg) = stamp(scene.labels, magus);
        centred(canvas, poly, row, stamp, fg, bg, true);
        centred(canvas, poly, row + 1, &magus.fact, BLACK, None, false);
        return;
    }
    cluster_rows(canvas, scene, magus, poly, row, bottom);
}

/// Whether the big name fits the panel with its other lines.
fn big_fits(poly: &Poly, title: &str, top: i32, bottom: i32, lines: i32) -> bool {
    let room = bottom - top;
    let middle = (top + bottom + 1) / 2 - (font::ROWS as i32 + lines) / 2;
    room > font::ROWS as i32 + lines
        && span(poly, middle.max(top), font::ROWS as i32, 1)
            .is_some_and(|(left, right)| right - left + 1 >= font::width(title) as i32)
}

/// A cluster's apps from page `scene.page`, each with its vote's stamp, and which page it is.
fn cluster_rows(canvas: &mut Canvas, scene: &Scene, magus: &Magus, poly: &Poly, from: i32, bottom: i32) {
    let room = (bottom - from - 1).max(1) as usize;
    let pages = magus.rows.len().div_ceil(room).max(1);
    let page = scene.page.min(pages - 1);
    for (at, (name, vote)) in magus.rows.iter().skip(page * room).take(room).enumerate() {
        let row = from + at as i32;
        let Some((left, right)) = span(poly, row, 1, 2) else { continue };
        let (mark, fg, bg) = stamp(scene.labels, &Magus { vote: *vote, ..Magus::default() });
        let mark_cells = unicode_width::UnicodeWidthStr::width(mark) as i32;
        let name = super::cut(name, (right - left - mark_cells - 1).max(1) as usize);
        canvas.put(left, row, &name, BLACK, None, false);
        canvas.put(right - mark_cells + 1, row, mark, fg, bg, true);
    }
    if pages > 1 {
        centred(canvas, poly, bottom - 1, &format!("[ {}/{pages} ]", page + 1), BLACK, None, false);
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

/// `text` centred in a panel's row, cut to fit.
fn centred(canvas: &mut Canvas, poly: &Poly, row: i32, text: &str, fg: Rgb, bg: Option<Rgb>, bold: bool) {
    let Some((left, right)) = span(poly, row, 1, 1) else { return };
    let room = (right - left + 1).max(0) as usize;
    let text = super::cut(text, room);
    let wide = unicode_width::UnicodeWidthStr::width(text.as_str()) as i32;
    canvas.put(left + (room as i32 - wide) / 2, row, &text, fg, bg, bold);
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

/// The status block, top left: the heading, `CODE` big, and the file, branch, mode and priority.
fn status(canvas: &mut Canvas, scene: &Scene, room: usize) {
    let board = scene.board;
    let heading = if board.appeal { scene.labels.appeal() } else { scene.labels.periodic() };
    canvas.put(2, 0, &spaced(heading), ORANGE, None, true);
    canvas.put(1, 1, &"═".repeat(room.saturating_sub(2)), GREEN, None, false);
    font::draw(canvas, 2, 4, &format!("{}:{}", labels::CODE, board.code), ORANGE);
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
    let cells = unicode_width::UnicodeWidthStr::width(text);
    canvas.put(left + (wide.saturating_sub(cells) / 2) as i32, row, text, color, None, bold);
}

/// The screen's keys, on its last row.
fn keys(canvas: &mut Canvas, scene: &Scene) {
    let deal = if scene.deal == Deal::Apps { "BY STATEMENT" } else { "BY APP" };
    let page = if scene.board.magi.iter().any(|magus| !magus.rows.is_empty()) { " · [ ] PAGE" } else { "" };
    let text = format!(" ← → PICK · Enter OPEN · r RUN · v TYPE-B · m {deal} · T TESTS{page} · Esc OFF");
    canvas.put(0, canvas.height as i32 - 1, &text, ORANGE_DIM, None, false);
}

/// The opening's first part: black, orange scan lines sweeping down while the system types in.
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
        canvas.put(2, 1 + at as i32, &shown, ORANGE, Some(BLACK), true);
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
    canvas.put(
        head,
        0,
        &format!("{}:{}", labels::EXTENTION, scene.facts.branch.to_uppercase()),
        ORANGE_DIM,
        None,
        false,
    );
    let clusters;
    let magi: &[Magus] = if board.magi.len() > 3 {
        clusters = super::verdict::clusters(scene.facts);
        &clusters
    } else {
        &board.magi
    };
    let tall = ((rows - 5) / 3).clamp(2, 5);
    let gap = i32::from(rows - 5 - tall * 3 >= 2);
    for (at, magus) in magi.iter().enumerate() {
        let top = 1 + at as i32 * (tall + gap);
        let corners = if at % 2 == 0 { [false, true, false, true] } else { [true, false, true, false] };
        let poly =
            Poly::chamfered(1.0, f64::from(top * 2), f64::from(wide - 1), f64::from((top + tall) * 2), 4.0, corners);
        poly::fill(canvas, &poly, fill_of(magus.vote, magus.offline));
        mosaic_on(canvas, scene, magus, &poly);
        outline(canvas, scene, magus, &poly, at);
        let middle = top + tall / 2;
        let (stamp, fg, bg) = stamp(scene.labels, magus);
        let Some((left, right)) = span(&poly, middle, 1, 2) else { continue };
        let title = format!("{}·{}", magus.name, magus.number);
        let used = canvas.put(left, middle, &title, BLACK, None, true) as i32;
        let used = used + 2 + canvas.put(left + used + 2, middle, stamp, fg, bg, true) as i32;
        let room = (right - left - used - 1).max(0) as usize;
        let fact = super::cut(&magus.fact, room);
        let cells = unicode_width::UnicodeWidthStr::width(fact.as_str()) as i32;
        canvas.put(right - cells + 1, middle, &fact, BLACK, None, false);
    }
    let top = 1 + 3 * (tall + gap) + 1 - gap;
    let (word, color, over, _) = verdict_words(scene);
    let word = spaced(&word);
    let box_wide = (unicode_width::UnicodeWidthStr::width(word.as_str()) as i32 + 8).max(24);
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
