//! Where screen A's panels go, in pixels. Every panel is the same size, worked out from the terminal's: the same size
//! first, as big as fits second. The classic three follow the periodic check: BALTHASAR on top with its lower corners
//! cut, CASPER lower left and MELCHIOR lower right, each cut where it faces the hub, so the bars between them sit in
//! the gaps; four to six apps ring the hub, every panel cut where it faces it. Both are mirror images left to right,
//! and every panel has two corners cut, so all are alike pixel for pixel.

use super::poly::{Point, Poly};

/// The cells kept clear at the screen's sides, the least gap the hub sits in, and the gaps between panels (cells
/// across, pixels down).
const MARGIN: i32 = 1;
const HUB_GAP: i32 = 13;
const GAP_X: i32 = 2;
const GAP_Y: i32 = 2;
/// The widest the classic panels get, of the screen's width.
const WIDEST: f64 = 0.44;
/// The ring's panels keep below the status block and the verdict box (pixels).
const BAND: i32 = 18;

/// A panel's shape: a box in pixels (right and bottom just outside it) with some corners cut, `cut` pixels each way.
/// A pixel is in or out by whole numbers alone, so a panel and its mirror image match pixel for pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shape {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub cut: i32,
    /// Top left, top right, bottom right, bottom left.
    pub corners: [bool; 4],
}

impl Shape {
    /// Whether pixel (`x`, `y`) is in.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        if x < self.left || x >= self.right || y < self.top || y >= self.bottom {
            return false;
        }
        let cut = |dx: i32, dy: i32| dx + dy + 1 < self.cut;
        let (left, right, top, bottom) = (x - self.left, self.right - 1 - x, y - self.top, self.bottom - 1 - y);
        let [top_left, top_right, bottom_right, bottom_left] = self.corners;
        !(top_left && cut(left, top)
            || top_right && cut(right, top)
            || bottom_right && cut(right, bottom)
            || bottom_left && cut(left, bottom))
    }

    /// Width and height in pixels.
    pub fn size(&self) -> (i32, i32) {
        (self.right - self.left, self.bottom - self.top)
    }

    pub fn centre(&self) -> Point {
        (f64::from(self.left + self.right) / 2.0, f64::from(self.top + self.bottom) / 2.0)
    }

    /// Its mirror image in a screen `width` pixels across.
    pub fn mirrored(&self, width: i32) -> Self {
        let [a, b, c, d] = self.corners;
        Self { left: width - self.right, right: width - self.left, corners: [b, a, d, c], ..*self }
    }

    pub fn shifted(&self, dx: i32) -> Self {
        Self { left: self.left + dx, right: self.right + dx, ..*self }
    }

    /// Shrunk `by` towards `about` (the panels folding into the hub).
    pub fn scaled(&self, about: Point, by: f64) -> Self {
        let x = |value: i32| (about.0 + (f64::from(value) - about.0) * by).round() as i32;
        let y = |value: i32| (about.1 + (f64::from(value) - about.1) * by).round() as i32;
        let cut = (f64::from(self.cut) * by).round() as i32;
        Self { left: x(self.left), top: y(self.top), right: x(self.right), bottom: y(self.bottom), cut, ..*self }
    }

    /// The pixels in, row by row.
    pub fn pixels(&self) -> Vec<(i32, i32)> {
        let rows = self.top..self.bottom;
        rows.flat_map(|y| (self.left..self.right).map(move |x| (x, y))).filter(|(x, y)| self.contains(*x, *y)).collect()
    }

    /// The same shape as a polygon (its outline walked in order: the opening's trace, the pick's dash).
    pub fn poly(&self) -> Poly {
        let (left, top, right, bottom) =
            (f64::from(self.left), f64::from(self.top), f64::from(self.right), f64::from(self.bottom));
        Poly::chamfered(left, top, right, bottom, f64::from(self.cut), self.corners)
    }
}

/// A panel's place.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub shape: Shape,
}

/// The panels, the hub, and the status block's and the verdict box's room (cells).
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub slots: Vec<Slot>,
    pub hub: Point,
    /// A bar under the hub joining the two lower panels (the classic three only).
    pub floor: Option<(Point, Point)>,
    /// The status block's width; the right side's left cell, its heading's row and its verdict box's caption row.
    pub status: usize,
    pub right: usize,
    pub heading: usize,
    pub caption: usize,
}

/// The classic three in `cells` × `rows` (cells): MELCHIOR, BALTHASAR, CASPER, the same size, as big as fits with the
/// hub between the lower two and room beside the top one.
pub fn classic(cells: usize, rows: usize) -> Layout {
    let (w, h) = (cells as i32, rows as i32 * 2);
    let mut wide = ((f64::from(w) * WIDEST) as i32).min((w - 2 * MARGIN - HUB_GAP) / 2);
    wide -= (w - wide) % 2;
    let tall = (h - GAP_Y) / 2;
    let cut = (tall * 2 / 5).min(wide / 3);
    let left = (w - wide) / 2;
    let balthasar = Shape { left, top: 0, right: left + wide, bottom: tall, cut, corners: [false, false, true, true] };
    let lower = tall + GAP_Y;
    let casper = Shape {
        left: MARGIN,
        top: lower,
        right: MARGIN + wide,
        bottom: lower + tall,
        cut,
        corners: [false, true, false, true],
    };
    let hub = (f64::from(w) / 2.0, f64::from(lower + 3));
    let floor_y = hub.1 + 7.0;
    let heading = ((rows as f64 * 0.12).round() as usize).max(1);
    Layout {
        slots: [casper.mirrored(w), balthasar, casper].map(|shape| Slot { shape }).to_vec(),
        hub,
        floor: Some(((f64::from(casper.right) - 4.0, floor_y), (f64::from(w - casper.right) + 4.0, floor_y))),
        status: (left - 2).max(0) as usize,
        right: (left + wide + 2) as usize,
        heading,
        caption: heading + 4,
    }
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
    let (w, h) = (cells as i32, rows as i32 * 2);
    let places = ring_places(count);
    let middle = places.iter().any(|(column, _)| *column == 0);
    let mut wide = if middle { (w - 2 * MARGIN - 4 * GAP_X) / 3 } else { (w - 2 * MARGIN - HUB_GAP) / 2 };
    wide -= (w - wide) % 2;
    let bottom_middle = places.contains(&(0, 2));
    let (tall, upper) = (4..=(h - GAP_Y) / 2)
        .rev()
        .find_map(|tall| {
            let half = (tall + GAP_Y) / 2;
            let upper = BAND.max(if middle { half } else { 0 });
            let lowest = upper + 2 * tall + GAP_Y + if bottom_middle { half } else { 0 };
            (lowest <= h).then_some((tall, upper))
        })
        .unwrap_or((4, BAND));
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
    let side = if middle { centre_left - 2 } else { (f64::from(w) * 0.34) as i32 };
    Layout {
        slots: places.iter().map(|place| Slot { shape: shape(*place) }).collect(),
        hub: (f64::from(w) / 2.0, f64::from(upper + tall + GAP_Y / 2)),
        floor: None,
        status: side.max(0) as usize,
        right: (w - side) as usize,
        heading: 1,
        caption: 4,
    }
}

/// The cells a row of text can take inside `shape` over `rows` cell rows from `top`: the columns all of whose pixels
/// are in (a margin of `margin` cells left at each end).
pub fn span(shape: &Shape, top: i32, rows: i32, margin: i32) -> Option<(i32, i32)> {
    let inside = |x: i32| (top * 2..(top + rows) * 2).all(|y| shape.contains(x, y));
    let first = (shape.left..shape.right).find(|x| inside(*x))?;
    let last = (shape.left..shape.right).rev().find(|x| inside(*x))?;
    let (first, last) = (first + margin, last - margin);
    (first <= last).then_some((first, last))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlap(a: &Shape, b: &Shape) -> bool {
        a.pixels().iter().any(|(x, y)| b.contains(*x, *y))
    }

    fn layouts(cells: usize, rows: usize) -> Vec<Layout> {
        vec![classic(cells, rows), ring(cells, rows, 4), ring(cells, rows, 5), ring(cells, rows, 6)]
    }

    #[test]
    fn the_panels_never_overlap_and_keep_on_the_screen() {
        for (cells, rows) in [(100, 29), (120, 35), (160, 45), (240, 60)] {
            for layout in layouts(cells, rows) {
                for (at, slot) in layout.slots.iter().enumerate() {
                    let shape = &slot.shape;
                    assert!(shape.left >= 0 && shape.right <= cells as i32, "{cells}x{rows}: {shape:?}");
                    assert!(shape.top >= 0 && shape.bottom <= rows as i32 * 2, "{cells}x{rows}: {shape:?}");
                    for other in &layout.slots[at + 1..] {
                        assert!(!overlap(shape, &other.shape), "{cells}x{rows}: {at}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_panel_is_the_same_size_and_the_layout_its_own_mirror_image() {
        for (cells, rows) in [(100, 29), (101, 30), (120, 35), (160, 45), (200, 49), (240, 60)] {
            for layout in layouts(cells, rows) {
                let sizes: Vec<_> = layout.slots.iter().map(|slot| slot.shape.size()).collect();
                assert!(sizes.iter().all(|size| *size == sizes[0]), "{cells}x{rows}: {sizes:?}");
                let counts: Vec<_> = layout.slots.iter().map(|slot| slot.shape.pixels().len()).collect();
                assert!(counts.iter().all(|count| *count == counts[0]), "{cells}x{rows}: {counts:?}");
                let shapes: Vec<Shape> = layout.slots.iter().map(|slot| slot.shape).collect();
                for shape in &shapes {
                    assert!(shapes.contains(&shape.mirrored(cells as i32)), "{cells}x{rows}: {shape:?} unmatched");
                }
                assert_eq!(layout.hub.0, cells as f64 / 2.0);
            }
        }
    }

    #[test]
    fn the_panels_grow_with_the_screen() {
        let area = |layout: &Layout| layout.slots[0].shape.pixels().len();
        assert!(area(&classic(200, 49)) > area(&classic(120, 35)) * 2);
        assert!(classic(120, 35).slots[0].shape.size().0 >= 50, "{:?}", classic(120, 35).slots[0].shape);
    }

    #[test]
    fn a_row_of_text_keeps_inside_a_cut_corner() {
        let shape = Shape { left: 0, top: 0, right: 20, bottom: 20, cut: 8, corners: [false, true, false, false] };
        assert_eq!(span(&shape, 0, 1, 0), Some((0, 12)), "the cut corner takes the top row's end");
        assert_eq!(span(&shape, 6, 1, 1), Some((1, 18)));
    }
}
