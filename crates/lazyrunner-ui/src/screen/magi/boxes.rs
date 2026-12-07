//! Screen A's text round the panels: the status block (提訴 / CODE / FILE…), the verdict box (決議), the keys on the
//! last row, the opening's scan, and the compact layout below 100 × 30.

use unicode_width::UnicodeWidthStr;

use super::canvas::{Canvas, Rgb, hue};
use super::check::{self, Scene};
use super::labels;
use super::layout::Layout;
use super::letter_spaced;
use super::mosaic;
use super::motion::{self, ease};
use super::poly::ACROSS;
use super::verdict::{Deal, Verdict, Vote};

/// How far the status block's lines sit in.
const INDENT: i32 = 4;
/// How many cells the verdict box starts out wider each side as it stamps in.
const STAMP_GROWTH: f64 = 3.0;
/// The split-flap's kanji and letters, turning.
const FLAP_KANJI: [char; 10] = ['承', '認', '否', '決', '審', '議', '中', '待', '機', '終'];
const FLAP_LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
/// Rows between the opening's scan lines.
const SCAN_EVERY: usize = 3;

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
pub fn status(canvas: &mut Canvas, scene: &Scene, room: usize) {
    let board = scene.board;
    let heading = if board.appeal { scene.labels.appeal() } else { scene.labels.periodic() };
    canvas.put(2, 0, &spaced(heading), hue::accent(), None, true);
    canvas.put(1, 1, &"═".repeat(room.saturating_sub(2)), hue::good(), None, false);
    let code = format!("{}:{}", labels::CODE, board.code);
    let spread = letter_spaced(&code);
    let code = if spread.width() + 2 <= room { spread } else { super::cut(&code, room.saturating_sub(2)) };
    canvas.put(2, 3, &code, hue::accent(), None, true);
    let mode = if scene.facts.watching { labels::ON } else { labels::OFF };
    let lines = [
        format!("{}:{}", labels::FILE, scene.facts.project.to_uppercase()),
        format!("{}:{}", labels::EXTENTION, scene.facts.branch.to_uppercase()),
        format!("{}:{mode}", labels::EX_MODE),
        format!("{}:{}", labels::PRIORITY, board.priority),
    ];
    for (at, line) in lines.iter().enumerate() {
        let line = super::cut(line, room.saturating_sub(INDENT as usize));
        canvas.put(INDENT, 5 + at as i32, &line, hue::accent(), None, false);
    }
}

/// The verdict's word, colour, the line over its box and the one under it.
fn verdict_words(scene: &Scene) -> (String, Rgb, String, String) {
    let labels = scene.labels;
    let by_app = scene.deal == Deal::Apps;
    match &scene.board.verdict {
        Verdict::AllGreen => (labels.complete().into(), hue::good(), labels::ALL_GREEN.into(), String::new()),
        Verdict::Majority { approve, voted, dissent } => {
            let word =
                if by_app { format!("{} {approve} OF {voted}", labels.passed()) } else { labels.passed().to_string() };
            (word, hue::busy(), format!("MAJORITY {approve} OF {voted}"), format!("DISSENT · {}", dissent.join(", ")))
        }
        Verdict::Rejected => {
            let against: Vec<&str> = scene
                .board
                .magi
                .iter()
                .filter(|magus| magus.vote == Vote::Reject)
                .map(|magus| magus.name.as_str())
                .collect();
            (labels.rejected().into(), hue::bad(), "REJECTED".into(), format!("AGAINST · {}", against.join(", ")))
        }
        Verdict::Deliberating => {
            (labels.deliberating().into(), hue::accent(), "UNDER DELIBERATION".into(), String::new())
        }
        Verdict::Standby => (labels.standby().into(), hue::calm(), "NO DATA".into(), String::new()),
    }
}

/// The verdict's word for the motion (its split-flap turns when this changes).
pub fn word(scene: &Scene) -> String {
    verdict_words(scene).0
}

/// The right side: the heading between double lines, and the verdict box - flipping over to a new word, `終了`
/// stamping in, `審議中` blinking.
pub fn verdict_box(canvas: &mut Canvas, scene: &Scene, layout: &Layout) {
    let (left, wide) = (layout.right as i32, canvas.width.saturating_sub(layout.right + 1));
    let heading = if scene.board.appeal { scene.labels.resolution() } else { scene.labels.periodic() };
    let line = "═".repeat(wide);
    let row = layout.heading as i32;
    canvas.put(left, row - 1, &line, hue::good(), None, false);
    put_centred(canvas, left, wide, row, &spaced(heading), hue::accent(), true);
    canvas.put(left, row + 1, &line, hue::good(), None, false);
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
        let inside = (box_wide - 2).max(0) as usize;
        put_centred(canvas, box_left + 1, inside, top + 2, &flap(scene, &spaced(&word)), color, true);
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
pub fn keys(canvas: &mut Canvas, scene: &Scene) {
    let deal = if scene.deal == Deal::Apps { "BY STATEMENT" } else { "BY APP" };
    let page = if scene.board.magi.iter().any(|magus| !magus.rows.is_empty()) { " · [ ] PAGE" } else { "" };
    let text = format!(" ← → PICK · Enter OPEN · r RUN · v TYPE-B · m {deal} · T TESTS{page} · Esc OFF · q LEAVE");
    canvas.put(0, canvas.height as i32 - 1, &text, hue::accent_dim(), None, false);
}

/// The opening's first part: orange scan lines sweeping down while the system types in.
pub fn scan(canvas: &mut Canvas, scene: &Scene, through: f64) {
    let rows = canvas.height as i32 - 1;
    let sweep = (f64::from(rows) * through) as i32;
    for y in (0..=sweep).rev().step_by(SCAN_EVERY) {
        let color = if y == sweep { hue::accent() } else { hue::accent_dim() };
        for x in 0..canvas.width as i32 {
            canvas.set(x, y, ACROSS, color);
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
        canvas.put(2, row, &shown, hue::accent(), None, true);
    }
}

/// The compact layout: the panels stacked, the verdict box under them.
pub fn compact(canvas: &mut Canvas, scene: &Scene) {
    let rows = canvas.height as i32 - 1;
    let wide = canvas.width as i32;
    let board = scene.board;
    let heading = if board.appeal { scene.labels.appeal() } else { scene.labels.periodic() };
    let mut head = canvas.put(1, 0, heading, hue::accent(), None, true) as i32 + 2;
    let line = format!("{}:{} · {}:{}", labels::CODE, board.code, labels::PRIORITY, board.priority);
    head += canvas.put(head, 0, &line, hue::accent(), None, false) as i32 + 2;
    let branch = format!("{}:{}", labels::EXTENTION, scene.facts.branch.to_uppercase());
    canvas.put(head, 0, &branch, hue::accent_dim(), None, false);
    let magi = check::shown(board, scene.facts, canvas.width, canvas.height);
    for (at, (magus, tile)) in magi.iter().zip(&scene.geometry.panels).enumerate() {
        let fill = check::fill_now(scene, magus);
        for (x, y, glyph) in &tile.cells.fill {
            canvas.set(*x, *y, *glyph, fill);
        }
        let shown = scene.moves.mosaic.shown(&magus.name, scene.now);
        mosaic::paint(canvas, &tile.blocks, shown, hue::bad(), 0);
        check::edge(canvas, scene, magus, tile, at == scene.pick, 0);
        let middle = (tile.shape.top + tile.shape.bottom - 1) / 2;
        let Some((left, right)) = tile.cells.span(middle, 1) else { continue };
        let (ink, under) = check::patch(canvas, (left, right), middle, (hue::ink(), None));
        canvas.fill(left, middle, (right - left + 1) as usize, 1, Some(under));
        let (stamp, fg, bg) = check::stamp(scene.labels, magus);
        let title = format!("{}·{}", magus.name, magus.number);
        let used = canvas.put(left, middle, &title, ink, None, true) as i32;
        let used = used + 2 + canvas.put(left + used + 2, middle, stamp, fg, bg, true) as i32;
        let room = (right - left - used - 1).max(0) as usize;
        let fact = super::cut(&magus.fact, room);
        let cells = fact.width() as i32;
        canvas.put(right - cells + 1, middle, &fact, ink, None, false);
    }
    let (tall, gap) = check::compact_rows(rows);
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
    let beside = (wide - left - box_wide - 1).max(0) as usize;
    put_centred(canvas, left + box_wide + 1, beside, top + 1, &over, color, false);
    keys(canvas, scene);
}
