//! Polygons in MAGI's half-block pixels: filled (a pixel is in when its centre is), their outlines walked edge by edge
//! in order (the opening traces them), and thick lines (the connector bars).

use super::canvas::{Canvas, Rgb};

/// A point in pixels: x across, y down (two to a cell).
pub type Point = (f64, f64);

#[derive(Clone, Debug, PartialEq)]
pub struct Poly(pub Vec<Point>);

impl Poly {
    /// A box with corners cut by `cut` pixels where `corners` says (top left, top right, bottom right, bottom left).
    pub fn chamfered(left: f64, top: f64, right: f64, bottom: f64, cut: f64, corners: [bool; 4]) -> Self {
        let (cut_x, cut_y) = (cut.min((right - left) / 2.0), cut.min((bottom - top) / 2.0));
        let mut points = Vec::new();
        let mut corner = |on: bool, at: Point, before: Point, after: Point| {
            if on {
                points.extend([before, after]);
            } else {
                points.push(at);
            }
        };
        corner(corners[0], (left, top), (left, top + cut_y), (left + cut_x, top));
        corner(corners[1], (right, top), (right - cut_x, top), (right, top + cut_y));
        corner(corners[2], (right, bottom), (right, bottom - cut_y), (right - cut_x, bottom));
        corner(corners[3], (left, bottom), (left + cut_x, bottom), (left, bottom - cut_y));
        Self(points)
    }

    /// Whether `point` is inside (even-odd).
    pub fn contains(&self, (x, y): Point) -> bool {
        let points = &self.0;
        let mut inside = false;
        for at in 0..points.len() {
            let (a, b) = (points[at], points[(at + 1) % points.len()]);
            if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) {
                inside = !inside;
            }
        }
        inside
    }

    /// Left, top, right, bottom.
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        self.0.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |(l, t, r, b), (x, y)| {
            (l.min(*x), t.min(*y), r.max(*x), b.max(*y))
        })
    }

    pub fn centre(&self) -> Point {
        let (left, top, right, bottom) = self.bounds();
        ((left + right) / 2.0, (top + bottom) / 2.0)
    }

    /// Grown (or shrunk) `by` about `about`.
    pub fn scaled(&self, about: Point, by: f64) -> Self {
        Self(self.0.iter().map(|(x, y)| (about.0 + (x - about.0) * by, about.1 + (y - about.1) * by)).collect())
    }

    pub fn shifted(&self, dx: f64, dy: f64) -> Self {
        Self(self.0.iter().map(|(x, y)| (x + dx, y + dy)).collect())
    }

    /// The pixels inside.
    pub fn pixels(&self) -> Vec<(i32, i32)> {
        let (left, top, right, bottom) = self.bounds();
        let mut inside = Vec::new();
        for y in top.floor() as i32..=bottom.ceil() as i32 {
            for x in left.floor() as i32..=right.ceil() as i32 {
                if self.contains((f64::from(x) + 0.5, f64::from(y) + 0.5)) {
                    inside.push((x, y));
                }
            }
        }
        inside
    }

    /// The outline's pixels, corner to corner round the edge from the first.
    pub fn outline(&self) -> Vec<(i32, i32)> {
        let points = &self.0;
        let mut walked: Vec<(i32, i32)> = Vec::new();
        for at in 0..points.len() {
            let (a, b) = (points[at], points[(at + 1) % points.len()]);
            for pixel in line(inset(a, self.centre()), inset(b, self.centre())) {
                if walked.last() != Some(&pixel) && walked.first() != Some(&pixel) {
                    walked.push(pixel);
                }
            }
        }
        walked
    }
}

/// A corner moved half a pixel in, so its outline lies on the fill's own edge pixels.
fn inset((x, y): Point, (cx, cy): Point) -> Point {
    let step = |value: f64, centre: f64| if value < centre { value + 0.5 } else { value - 0.5 };
    (step(x, cx), step(y, cy))
}

/// The pixels from `a` to `b` (Bresenham's).
pub fn line(a: Point, b: Point) -> Vec<(i32, i32)> {
    let (mut x, mut y) = (a.0.floor() as i32, a.1.floor() as i32);
    let (x1, y1) = (b.0.floor() as i32, b.1.floor() as i32);
    let (dx, dy) = ((x1 - x).abs(), -(y1 - y).abs());
    let (sx, sy) = (if x < x1 { 1 } else { -1 }, if y < y1 { 1 } else { -1 });
    let mut error = dx + dy;
    let mut pixels = Vec::new();
    loop {
        pixels.push((x, y));
        if x == x1 && y == y1 {
            return pixels;
        }
        let twice = 2 * error;
        if twice >= dy {
            error += dy;
            x += sx;
        }
        if twice <= dx {
            error += dx;
            y += sy;
        }
    }
}

/// Fills `poly` with `color`.
pub fn fill(canvas: &mut Canvas, poly: &Poly, color: Rgb) {
    for (x, y) in poly.pixels() {
        canvas.set(x, y, color);
    }
}

/// A bar `thickness` pixels across from `a` to `b`.
pub fn bar(canvas: &mut Canvas, a: Point, b: Point, thickness: f64, color: Rgb) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot(dy).max(f64::EPSILON);
    let (nx, ny) = (-dy / length * thickness / 2.0, dx / length * thickness / 2.0);
    let shape = Poly(vec![(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)]);
    fill(canvas, &shape, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chamfered_box_cuts_only_its_corners() {
        let poly = Poly::chamfered(0.0, 0.0, 10.0, 10.0, 4.0, [false, false, true, true]);
        assert_eq!(poly.0.len(), 6);
        assert!(poly.contains((0.5, 0.5)) && poly.contains((9.5, 0.5)));
        assert!(!poly.contains((9.5, 9.5)) && !poly.contains((0.5, 9.5)), "the bottom corners are cut");
        assert!(poly.contains((5.0, 9.5)));
    }

    #[test]
    fn the_outline_walks_round_once_in_order() {
        let poly = Poly::chamfered(0.0, 0.0, 6.0, 4.0, 0.0, [false; 4]);
        let outline = poly.outline();
        assert_eq!(outline.first(), Some(&(0, 0)));
        let unique: std::collections::HashSet<_> = outline.iter().collect();
        assert_eq!(unique.len(), outline.len(), "no pixel twice");
        assert!(
            outline.windows(2).all(|pair| (pair[0].0 - pair[1].0).abs() <= 1 && (pair[0].1 - pair[1].1).abs() <= 1)
        );
        assert_eq!(outline.len(), 6 * 2 + 2 * 2, "every edge pixel of a 6 x 4 box");
    }

    #[test]
    fn a_line_reaches_both_ends() {
        let pixels = line((0.0, 0.0), (5.0, 2.0));
        assert_eq!((pixels.first(), pixels.last()), (Some(&(0, 0)), Some(&(5, 2))));
    }
}
