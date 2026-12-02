//! Where screen A's panels go, in pixels. The classic three follow the periodic check's proportions: BALTHASAR on
//! top with its lower corners cut, CASPER lower left and MELCHIOR lower right, each cut where it faces the hub, so
//! the bars between them sit in the gaps. Four to six apps ring the hub, every panel cut where it faces it.

use super::poly::{Point, Poly};

/// A panel's shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub poly: Poly,
}

/// The panels, the hub, and the right side's heading and verdict box (cells).
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub slots: Vec<Slot>,
    pub hub: Point,
    /// A bar under the hub joining the two lower panels (the classic three only).
    pub floor: Option<(Point, Point)>,
    /// The right side: its left cell, the heading's row and the verdict box's caption row.
    pub right: usize,
    pub heading: usize,
    pub caption: usize,
}

/// A fraction of the width and of the pixel rows, in pixels.
fn at(width: f64, rows: f64, x: f64, y: f64) -> Point {
    (x * width, y * rows)
}

/// The classic three in `cells` × `rows` (cells): MELCHIOR, BALTHASAR, CASPER.
pub fn classic(cells: usize, rows: usize) -> Layout {
    let (w, h) = (cells as f64, rows as f64 * 2.0);
    let cut = |share: f64| share * w;
    let box_of = |l: f64, t: f64, r: f64, b: f64| (l * w, t * h, r * w, b * h);
    let melchior = box_of(0.62, 0.60, 0.985, 0.96);
    let balthasar = box_of(0.355, 0.03, 0.725, 0.56);
    let casper = box_of(0.015, 0.42, 0.47, 0.94);
    let slot = |(l, t, r, b): (f64, f64, f64, f64), cut: f64, corners| Slot {
        poly: Poly::chamfered(l, t, r, b, cut, corners),
    };
    let hub = at(w, h, 0.555, 0.665);
    let floor_y = hub.1 + 7.0;
    Layout {
        slots: vec![
            slot(melchior, cut(0.07), [true, false, false, false]),
            slot(balthasar, cut(0.06), [false, false, true, true]),
            slot(casper, cut(0.14), [false, true, false, false]),
        ],
        hub,
        floor: Some(((0.3 * w, floor_y), (0.8 * w, floor_y))),
        right: (0.745 * w) as usize,
        heading: (0.17 * rows as f64).round() as usize,
        caption: (0.40 * rows as f64).round() as usize,
    }
}

/// The angles of the six places round the hub, in the order apps take them (degrees, y down): MELCHIOR's, BALTHASAR's,
/// CASPER's, then between them.
const RING: [f64; 6] = [30.0, 270.0, 150.0, 330.0, 90.0, 210.0];

/// Four to six panels ringing the hub in `cells` × `rows`.
pub fn ring(cells: usize, rows: usize, count: usize) -> Layout {
    let (w, h) = (cells as f64, rows as f64 * 2.0);
    let hub = at(w, h, 0.53, 0.56);
    let (reach_x, reach_y) = (0.31 * w, 0.34 * h);
    let (half_w, half_h) = (0.105 * w, 0.105 * h);
    let slots = RING
        .iter()
        .take(count)
        .map(|degrees| {
            let angle = degrees.to_radians();
            let (cx, cy) = (hub.0 + reach_x * angle.cos(), hub.1 + reach_y * angle.sin());
            let towards = (degrees + 180.0) % 360.0;
            let faces = |corner: f64| {
                let apart = (corner - towards).abs() % 360.0;
                apart.min(360.0 - apart) <= 60.0
            };
            let corners = [faces(225.0), faces(315.0), faces(45.0), faces(135.0)];
            Slot { poly: Poly::chamfered(cx - half_w, cy - half_h, cx + half_w, cy + half_h, 0.05 * w, corners) }
        })
        .collect();
    Layout { slots, hub, floor: None, right: (0.74 * w) as usize, heading: 1, caption: 3 }
}

/// The cells a row of text can take inside `poly` over `rows` cell rows from `top`: the columns all of whose pixels
/// are in (a margin of `margin` cells left at each end).
pub fn span(poly: &Poly, top: i32, rows: i32, margin: i32) -> Option<(i32, i32)> {
    let (left, _, right, _) = poly.bounds();
    let inside = |x: i32| (top * 2..(top + rows) * 2).all(|y| poly.contains((f64::from(x) + 0.5, f64::from(y) + 0.5)));
    let columns: Vec<i32> = (left.floor() as i32..=right.ceil() as i32).filter(|x| inside(*x)).collect();
    let (first, last) = (*columns.first()? + margin, *columns.last()? - margin);
    (first <= last).then_some((first, last))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlap(a: &Poly, b: &Poly) -> bool {
        a.pixels().iter().any(|(x, y)| b.contains((f64::from(*x) + 0.5, f64::from(*y) + 0.5)))
    }

    #[test]
    fn the_classic_panels_and_the_ring_never_overlap() {
        for (cells, rows) in [(100, 29), (120, 35), (160, 45), (240, 60)] {
            for layout in [classic(cells, rows), ring(cells, rows, 6)] {
                for (at, slot) in layout.slots.iter().enumerate() {
                    for other in &layout.slots[at + 1..] {
                        assert!(!overlap(&slot.poly, &other.poly), "{cells}x{rows}: {at}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_row_of_text_keeps_inside_a_cut_corner() {
        let poly = Poly::chamfered(0.0, 0.0, 20.0, 20.0, 8.0, [false, true, false, false]);
        assert_eq!(span(&poly, 0, 1, 0), Some((0, 11)), "the cut corner takes the top row's end");
        assert_eq!(span(&poly, 6, 1, 1), Some((1, 18)));
    }
}
