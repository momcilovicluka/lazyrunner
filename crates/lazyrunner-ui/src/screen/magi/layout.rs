//! Where screen A's panels go, in cells. The classic three follow the periodic check: BALTHASAR on top, its lower
//! corners cut, CASPER lower left with only its top right corner cut and MELCHIOR its mirror image, the same width,
//! their cuts facing BALTHASAR's in parallel pairs. Orange pipes join them panel to panel - two slanted ones from cut
//! to cut, square to both and centred on them, and a level one between the lower two - round `M A G I`, which sits on
//! the panels' centroid, clear of all three. The size is the largest that keeps all of that, no panel wider than
//! [`WIDEST`] of the screen. Four to six apps ring the hub instead, each cut where it faces it, a line to the hub
//! from each.

use super::poly::{ACROSS, Cell, DOWN, FALLING, Point, RISING, Shape};

/// The cells kept clear at the screen's sides.
const MARGIN: i32 = 2;
/// The widest a classic panel gets, of the screen's width, and the narrowest and shortest it is at all.
pub const WIDEST: f64 = 0.36;
const WIDE_LEAST: i32 = 16;
const TALL_LEAST: i32 = 5;
/// How far a slanted pipe runs from cut to cut, in rows, at least and at most.
const PIPE_LEAST: i32 = 2;
const PIPE_MOST: i32 = 6;
/// How much of BALTHASAR's height its cuts take.
const CUT_SHARE: f64 = 0.45;
/// The level pipe: a double line.
pub const LEVEL: char = '═';
/// The hub's word and its cells.
pub const HUB_WORD: &str = "M A G I";
const HUB_WIDE: i32 = 7;
/// The ring's gaps between panels (cells across, rows down), the least gap the hub sits in, and the rows kept for
/// the status block and the verdict box above its panels.
const GAP_X: i32 = 2;
const GAP_Y: i32 = 3;
const HUB_GAP: i32 = 13;
const BAND: i32 = 9;

/// A panel's place, and the slot whose mirror image it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub shape: Shape,
    pub mirror_of: Option<usize>,
}

/// The panels, the pipes between them, the hub's word, and the status block's and the verdict box's room (cells).
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub slots: Vec<Slot>,
    pub pipes: Vec<Vec<Cell>>,
    /// The hub's centre, and where its word starts.
    pub hub: Point,
    pub label: (i32, i32),
    /// The status block's width; the right side's left cell, its heading's row and its verdict box's caption row.
    pub status: usize,
    pub right: usize,
    pub heading: usize,
    pub caption: usize,
}

/// The classic three's sizes and places, before they're cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fit {
    wide: i32,
    tall: i32,
    lower: i32,
    cut: i32,
    /// The lower panels' top row, the hub's word's row, the level pipe's row.
    top: i32,
    label: i32,
    floor: i32,
}

/// The classic three in `cells` × `rows`: MELCHIOR, BALTHASAR, CASPER.
pub fn classic(cells: usize, rows: usize) -> Layout {
    let (w, h) = (cells as i32, rows as i32);
    let best = [true, false].into_iter().find_map(|strict| search(w, h, strict));
    let fit = best.unwrap_or(Fit {
        wide: WIDE_LEAST,
        tall: TALL_LEAST,
        lower: TALL_LEAST,
        cut: 3,
        top: 1,
        label: 0,
        floor: 0,
    });
    place(w, h, fit)
}

/// The largest fit: the widest panels, then the tallest, that keep the pipes, the hub's word and the room.
fn search(w: i32, h: i32, strict: bool) -> Option<Fit> {
    let widest = (f64::from(w) * WIDEST) as i32;
    let mut best: Option<Fit> = None;
    for wide in (WIDE_LEAST..=widest).rev().filter(|wide| (w - wide) % 2 == 0) {
        let found = (TALL_LEAST..=h).rev().find_map(|tall| {
            [tall, tall + 1, tall - 1].into_iter().find_map(|lower| fit(w, h, (wide, tall, lower), strict))
        });
        if let Some(found) = found {
            let area = |fit: &Fit| fit.wide * fit.tall.min(fit.lower);
            if best.is_none_or(|best| area(&found) > area(&best)) {
                best = Some(found);
            }
        }
    }
    best
}

/// Whether panels `wide` across, BALTHASAR `tall` and the lower two `lower` rows, fit in `w` × `h`: the lower ones
/// placed so the slanted pipes run square between the cuts' middles, the hub's word on the centroid (`strict`) and
/// clear of every panel, the level pipe below it in their lower third.
fn fit(w: i32, h: i32, (wide, tall, lower): (i32, i32, i32), strict: bool) -> Option<Fit> {
    if lower < TALL_LEAST {
        return None;
    }
    let (balthasar_left, casper_right) = ((w - wide) / 2, MARGIN + wide - 1);
    if w - 2 * (casper_right + 1) < HUB_WIDE + 4 {
        return None;
    }
    let reach = casper_right - balthasar_left;
    let bottom = tall - 1;
    let top = bottom - reach;
    if top < 1 || top + lower > h {
        return None;
    }
    let most = (PIPE_MOST + 1 + reach).min(tall / 2).min(lower / 2).min(wide / 3);
    let least = (PIPE_LEAST + 1 + reach).max(3);
    let want = (f64::from(tall) * CUT_SHARE).round() as i32;
    let cut = (least..=most).filter(|cut| cut % 2 == 1).min_by_key(|cut| (cut - want).abs())?;
    let centroid = (f64::from(bottom) / 2.0 + 2.0 * (f64::from(top) + f64::from(lower - 1) / 2.0)) / 3.0;
    let label = if strict { centroid.round() as i32 } else { (bottom + 2).max(top + cut) };
    if label < bottom + 2 {
        return None;
    }
    let floor = (top + lower * 2 / 3).max(label + 2).min(top + lower - 2);
    (floor >= label + 2 && floor >= top + cut).then_some(Fit { wide, tall, lower, cut, top, label, floor })
}

/// The classic three's shapes, pipes and room from a fit.
fn place(w: i32, h: i32, fit: Fit) -> Layout {
    let Fit { wide, tall, lower, cut, top, label, floor } = fit;
    let left = (w - wide) / 2;
    let balthasar = Shape { left, top: 0, right: left + wide, bottom: tall, cut, corners: [false, false, true, true] };
    let casper = Shape {
        left: MARGIN,
        top,
        right: MARGIN + wide,
        bottom: top + lower,
        cut,
        corners: [false, true, false, false],
    };
    let slanted = slanted_pipe(&balthasar, &casper);
    let mirrored: Vec<Cell> =
        slanted.iter().map(|(x, y, glyph)| (w - 1 - x, *y, super::poly::mirror(*glyph))).collect();
    let level: Vec<Cell> = (casper.right..w - casper.right).map(|x| (x, floor, LEVEL)).collect();
    let heading = ((f64::from(h) * 0.12).round() as i32).max(1);
    let caption = (heading + 4).min(top - 5).max(4);
    let label_x = (w - HUB_WIDE) / 2;
    Layout {
        slots: vec![
            Slot { shape: casper.mirrored(w), mirror_of: Some(2) },
            Slot { shape: balthasar, mirror_of: None },
            Slot { shape: casper, mirror_of: None },
        ],
        pipes: vec![mirrored, slanted, level],
        hub: (f64::from(w - 1) / 2.0, f64::from(label)),
        label: (label_x, label),
        status: (left - 2).max(0) as usize,
        right: (left + wide + 2) as usize,
        heading: heading.min(caption - 3).max(1) as usize,
        caption: caption as usize,
    }
}

/// The pipe from BALTHASAR's lower left cut down to CASPER's top right one: two parallel `╱` lines a cell apart,
/// square to both cuts and centred on them.
fn slanted_pipe(balthasar: &Shape, casper: &Shape) -> Vec<Cell> {
    let cut = balthasar.cut;
    let upper = balthasar.left - (balthasar.bottom - 1) + cut - 1;
    let lower = (casper.right - 1) - cut + 1 - casper.top;
    let sum = balthasar.left + balthasar.bottom - 1 - 1;
    let mut cells = Vec::new();
    for line in [sum, sum + 2] {
        for apart in (lower + 1..upper).rev().filter(|apart| (apart - line).rem_euclid(2) == 0) {
            cells.push(((line + apart) / 2, (line - apart) / 2, RISING));
        }
    }
    cells
}

/// Where a ring panel sits: its column (-1 left, 0 middle, 1 right) and its level (-2 top, -1 upper, 1 lower, 2
/// bottom), in the order apps take them.
fn ring_places(count: usize) -> &'static [(i32, i32)] {
    match count {
        4 => &[(1, 1), (-1, -1), (-1, 1), (1, -1)],
        5 => &[(1, 1), (0, -2), (-1, 1), (1, -1), (-1, -1)],
        _ => &[(1, 1), (0, -2), (-1, 1), (1, -1), (0, 2), (-1, -1)],
    }
}

/// Four to six panels ringing the hub in `cells` × `rows`, the same size and as big as fit: the corners below the
/// status block and the verdict box, a middle column between them past four.
pub fn ring(cells: usize, rows: usize, count: usize) -> Layout {
    let (w, h) = (cells as i32, rows as i32);
    let places = ring_places(count);
    let middle = places.iter().any(|(column, _)| *column == 0);
    let mut wide = if middle { (w - 2 * MARGIN - 4 * GAP_X) / 3 } else { (w - 2 * MARGIN - HUB_GAP) / 2 };
    wide -= (w - wide) % 2;
    let bottom_middle = places.contains(&(0, 2));
    let (tall, upper) = (3..=(h - GAP_Y) / 2)
        .rev()
        .find_map(|tall| {
            let half = (tall + GAP_Y) / 2;
            let upper = BAND.max(if middle { half } else { 0 });
            let lowest = upper + 2 * tall + GAP_Y + if bottom_middle { half } else { 0 };
            (lowest <= h).then_some((tall, upper))
        })
        .unwrap_or((3, BAND));
    let half = (tall + GAP_Y) / 2;
    let centre_left = (w - wide) / 2;
    let shape = |(column, level): (i32, i32)| {
        let top = match level {
            -2 => upper - half,
            -1 => upper,
            1 => upper + tall + GAP_Y,
            _ => upper + tall + GAP_Y + half,
        };
        let corners = match level {
            -2 => [false, false, true, true],
            -1 => [true, false, true, false],
            1 => [false, true, false, true],
            _ => [true, true, false, false],
        };
        let left = if column == 0 { centre_left } else { MARGIN };
        let shape = Shape { left, top, right: left + wide, bottom: top + tall, cut: (tall / 3).min(wide / 4), corners };
        if column > 0 { shape.mirrored(w) } else { shape }
    };
    let slots: Vec<Slot> = places
        .iter()
        .map(|place| {
            let source = (place.0 > 0).then(|| places.iter().position(|other| *other == (-place.0, place.1))).flatten();
            Slot { shape: shape(*place), mirror_of: source }
        })
        .collect();
    let label = (w - HUB_WIDE) / 2;
    let row = upper + tall + GAP_Y / 2;
    let hub = (f64::from(w - 1) / 2.0, f64::from(row));
    let pipes = slots.iter().map(|slot| link(&slot.shape, (label, row))).collect();
    let side = if middle { centre_left - 2 } else { (f64::from(w) * 0.34) as i32 };
    Layout {
        slots,
        pipes,
        hub,
        label: (label, row),
        status: side.max(0) as usize,
        right: (w - side) as usize,
        heading: 1,
        caption: 4,
    }
}

/// A line from `shape`'s outline cell nearest the hub's word (starting at `label`) towards it: slanting while it is
/// off both ways, then straight, stopping a cell short of the word.
fn link(shape: &Shape, (label, row): (i32, i32)) -> Vec<Cell> {
    let outline = shape.cells().outline;
    let target = (f64::from(label) + f64::from(HUB_WIDE - 1) / 2.0, f64::from(row));
    let far = |(x, y, _): &&Cell| (f64::from(*x) - target.0).hypot((f64::from(*y) - target.1) * 2.0);
    let Some(&(mut x, mut y, _)) = outline.iter().min_by(|a, b| far(a).total_cmp(&far(b))) else { return Vec::new() };
    let near = |x: i32, y: i32| (label - 1..=label + HUB_WIDE).contains(&x) && (row - 1..=row + 1).contains(&y);
    let mut cells = Vec::new();
    for _ in 0..(shape.right - shape.left + shape.bottom - shape.top) * 2 {
        let dx = match x {
            _ if x < label => 1,
            _ if x >= label + HUB_WIDE => -1,
            _ => 0,
        };
        let dy = (row - y).signum();
        if near(x + dx, y + dy) || (dx, dy) == (0, 0) {
            break;
        }
        (x, y) = (x + dx, y + dy);
        let glyph = match (dx, dy) {
            (0, _) => DOWN,
            (_, 0) => ACROSS,
            _ if dx == dy => FALLING,
            _ => RISING,
        };
        cells.push((x, y, glyph));
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layouts(cells: usize, rows: usize) -> Vec<Layout> {
        vec![classic(cells, rows), ring(cells, rows, 4), ring(cells, rows, 5), ring(cells, rows, 6)]
    }

    fn overlap(a: &Shape, b: &Shape) -> bool {
        let cells = |shape: &Shape| {
            let cells = shape.cells();
            cells.outline.iter().chain(&cells.fill).map(|(x, y, _)| (*x, *y)).collect::<Vec<_>>()
        };
        let b = cells(b);
        cells(a).iter().any(|cell| b.contains(cell))
    }

    #[test]
    fn the_panels_never_overlap_and_keep_on_the_screen() {
        for (cells, rows) in [(100, 29), (120, 35), (160, 45), (240, 60)] {
            for layout in layouts(cells, rows) {
                for (at, slot) in layout.slots.iter().enumerate() {
                    let shape = &slot.shape;
                    assert!(shape.left >= 0 && shape.right <= cells as i32, "{cells}x{rows}: {shape:?}");
                    assert!(shape.top >= 0 && shape.bottom <= rows as i32, "{cells}x{rows}: {shape:?}");
                    for other in &layout.slots[at + 1..] {
                        assert!(!overlap(shape, &other.shape), "{cells}x{rows}: {at}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_panel_is_the_same_width_and_the_layout_its_own_mirror_image() {
        for (cells, rows) in [(100, 29), (101, 30), (120, 35), (160, 45), (200, 49), (240, 60)] {
            for layout in layouts(cells, rows) {
                let widths: Vec<_> = layout.slots.iter().map(|slot| slot.shape.size().0).collect();
                assert!(widths.iter().all(|wide| *wide == widths[0]), "{cells}x{rows}: {widths:?}");
                let shapes: Vec<Shape> = layout.slots.iter().map(|slot| slot.shape).collect();
                for shape in &shapes {
                    assert!(shapes.contains(&shape.mirrored(cells as i32)), "{cells}x{rows}: {shape:?} unmatched");
                }
            }
        }
    }

    #[test]
    fn the_classic_three_are_no_wider_than_their_share_and_grow_with_the_screen() {
        for (cells, rows) in [(80, 23), (120, 39), (200, 59)] {
            let layout = classic(cells, rows);
            let [melchior, balthasar, casper] = [0, 1, 2].map(|at| layout.slots[at].shape);
            assert!(f64::from(balthasar.size().0) <= cells as f64 * WIDEST, "{cells}x{rows}: {balthasar:?}");
            assert_eq!(melchior.size(), casper.size());
            assert!((balthasar.size().1 - casper.size().1).abs() <= 1, "{cells}x{rows}: one row apart at most");
        }
        let area = |layout: &Layout| layout.slots[0].shape.size().0 * layout.slots[0].shape.size().1;
        assert!(area(&classic(200, 59)) > area(&classic(120, 35)) * 2);
    }

    #[test]
    fn only_the_faces_towards_the_hub_are_cut() {
        let layout = classic(120, 35);
        assert_eq!(layout.slots[2].shape.corners, [false, true, false, false], "CASPER: its top right only");
        assert_eq!(layout.slots[0].shape.corners, [true, false, false, false], "MELCHIOR: its top left only");
        assert_eq!(layout.slots[1].shape.corners, [false, false, true, true], "BALTHASAR: its lower two");
    }
}
