//! Panels on the cell grid: a box with some corners cut at 45° - a column a row - drawn as one closed outline of line
//! glyphs (`─ │` for the edges, `╱ ╲` for the cuts, `┌ ┐ └ ┘` for the square corners, the slant itself where a cut
//! meets an edge) walked in order round it, and filled with whole cells `█`, a wedge `◢ ◣ ◤ ◥` beside each cut so the
//! fill's edge runs parallel to the line. A mirror image swaps the slants, corners and wedges, cell for cell.

/// A point in cells: x across, y down.
pub type Point = (f64, f64);
/// A cell and its glyph.
pub type Cell = (i32, i32, char);

pub const ACROSS: char = '─';
pub const DOWN: char = '│';
/// A slant down to the right, and up to the right.
pub const FALLING: char = '╲';
pub const RISING: char = '╱';
const TOP_LEFT: char = '┌';
const TOP_RIGHT: char = '┐';
const BOTTOM_LEFT: char = '└';
const BOTTOM_RIGHT: char = '┘';
/// The wedges, by the corner they fill.
const WEDGE_LOWER_RIGHT: char = '◢';
const WEDGE_LOWER_LEFT: char = '◣';
const WEDGE_UPPER_LEFT: char = '◤';
const WEDGE_UPPER_RIGHT: char = '◥';
pub const BLOCK: char = super::canvas::BLOCK;

/// `symbol` seen in a mirror: slants, corners and wedges the other way round.
pub fn mirror(symbol: char) -> char {
    match symbol {
        FALLING => RISING,
        RISING => FALLING,
        TOP_LEFT => TOP_RIGHT,
        TOP_RIGHT => TOP_LEFT,
        BOTTOM_LEFT => BOTTOM_RIGHT,
        BOTTOM_RIGHT => BOTTOM_LEFT,
        WEDGE_LOWER_RIGHT => WEDGE_LOWER_LEFT,
        WEDGE_LOWER_LEFT => WEDGE_LOWER_RIGHT,
        WEDGE_UPPER_LEFT => WEDGE_UPPER_RIGHT,
        WEDGE_UPPER_RIGHT => WEDGE_UPPER_LEFT,
        other => other,
    }
}

/// Whether `symbol` is a slant.
pub fn slant(symbol: char) -> bool {
    matches!(symbol, FALLING | RISING)
}

/// A panel's shape in cells: a box (right and bottom just outside it) with some corners cut, `cut` cells each way.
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

/// A panel's cells: its outline in order round it, and its fill.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cells {
    pub outline: Vec<Cell>,
    pub fill: Vec<Cell>,
}

impl Shape {
    /// Width and height in cells.
    pub fn size(&self) -> (i32, i32) {
        (self.right - self.left, self.bottom - self.top)
    }

    pub fn centre(&self) -> Point {
        (f64::from(self.left + self.right - 1) / 2.0, f64::from(self.top + self.bottom - 1) / 2.0)
    }

    /// Its mirror image in a screen `width` cells across.
    pub fn mirrored(&self, width: i32) -> Self {
        let [a, b, c, d] = self.corners;
        Self { left: width - self.right, right: width - self.left, corners: [b, a, d, c], ..*self }
    }

    /// Shrunk `by` towards `about` (the panels folding into the hub).
    pub fn scaled(&self, about: Point, by: f64) -> Self {
        let x = |value: i32| (about.0 + (f64::from(value) - about.0) * by).round() as i32;
        let y = |value: i32| (about.1 + (f64::from(value) - about.1) * by).round() as i32;
        let cut = (f64::from(self.cut) * by).round() as i32;
        Self { left: x(self.left), top: y(self.top), right: x(self.right), bottom: y(self.bottom), cut, ..*self }
    }

    /// The cut as it fits: no more than leaves an edge between two cuts.
    fn fitted_cut(&self) -> i32 {
        let (wide, tall) = self.size();
        self.cut.min((wide - 1) / 2).min((tall - 1) / 2).max(0)
    }

    /// The cells on its left and right edges in row `y`.
    fn sides(&self, y: i32) -> (Cell, Cell) {
        let (l, t, r, b) = (self.left, self.top, self.right - 1, self.bottom - 1);
        let c = self.fitted_cut();
        let [tl, tr, br, bl] = self.corners;
        let left = match () {
            _ if tl && y < t + c => (l + c - 1 - (y - t), y, RISING),
            _ if bl && y > b - c => (l + (y - (b + 1 - c)), y, FALLING),
            _ => (l, y, DOWN),
        };
        let right = match () {
            _ if tr && y < t + c => (r + 1 - c + (y - t), y, FALLING),
            _ if br && y > b - c => (r - (y - (b + 1 - c)), y, RISING),
            _ => (r, y, DOWN),
        };
        (left, right)
    }

    /// Its outline, clockwise from the top left, and its fill.
    pub fn cells(&self) -> Cells {
        let (wide, tall) = self.size();
        if wide < 2 || tall < 2 {
            return Cells::default();
        }
        let (l, t, r, b) = (self.left, self.top, self.right - 1, self.bottom - 1);
        let c = self.fitted_cut();
        let [tl, tr, br, bl] = self.corners.map(|on| on && c > 0);
        let mut outline = Vec::new();
        if tl {
            outline.extend((0..c).rev().map(|j| (l + c - 1 - j, t + j, RISING)));
        } else {
            outline.push((l, t, TOP_LEFT));
        }
        let (from, to) = (if tl { l + c } else { l + 1 }, if tr { r - c } else { r - 1 });
        outline.extend((from..=to).map(|x| (x, t, ACROSS)));
        if tr {
            outline.extend((0..c).map(|j| (r + 1 - c + j, t + j, FALLING)));
        } else {
            outline.push((r, t, TOP_RIGHT));
        }
        let (from, to) = (if tr { t + c } else { t + 1 }, if br { b - c } else { b - 1 });
        outline.extend((from..=to).map(|y| (r, y, DOWN)));
        if br {
            outline.extend((0..c).map(|j| (r - j, b + 1 - c + j, RISING)));
        } else {
            outline.push((r, b, BOTTOM_RIGHT));
        }
        let (from, to) = (if br { r - c } else { r - 1 }, if bl { l + c } else { l + 1 });
        outline.extend((to..=from).rev().map(|x| (x, b, ACROSS)));
        if bl {
            outline.extend((0..c).rev().map(|j| (l + j, b + 1 - c + j, FALLING)));
        } else {
            outline.push((l, b, BOTTOM_LEFT));
        }
        let (from, to) = (if bl { b - c } else { b - 1 }, if tl { t + c } else { t + 1 });
        outline.extend((to..=from).rev().map(|y| (l, y, DOWN)));
        let mut fill = Vec::new();
        for y in t + 1..b {
            let ((left, _, left_glyph), (right, _, right_glyph)) = self.sides(y);
            for x in left + 1..right {
                let glyph = match () {
                    _ if x == left + 1 && left_glyph == RISING => WEDGE_LOWER_RIGHT,
                    _ if x == left + 1 && left_glyph == FALLING => WEDGE_UPPER_RIGHT,
                    _ if x == right - 1 && right_glyph == FALLING => WEDGE_LOWER_LEFT,
                    _ if x == right - 1 && right_glyph == RISING => WEDGE_UPPER_LEFT,
                    _ => BLOCK,
                };
                fill.push((x, y, glyph));
            }
        }
        Cells { outline, fill }
    }
}

impl Cells {
    /// Its mirror image in a screen `width` cells across, cell for cell.
    pub fn mirrored(&self, width: i32) -> Self {
        let flip = |cells: &[Cell]| cells.iter().map(|(x, y, glyph)| (width - 1 - x, *y, mirror(*glyph))).collect();
        Self { outline: flip(&self.outline), fill: flip(&self.fill) }
    }

    /// The whole cells of fill a row of text can take in row `y`, a margin of `margin` cells left at each end.
    pub fn span(&self, y: i32, margin: i32) -> Option<(i32, i32)> {
        let whole = self.fill.iter().filter(|(_, row, glyph)| *row == y && *glyph == BLOCK).map(|(x, ..)| *x);
        let (first, last) = whole.fold(None, |range: Option<(i32, i32)>, x| match range {
            Some((first, last)) => Some((first.min(x), last.max(x))),
            None => Some((x, x)),
        })?;
        let (first, last) = (first + margin, last - margin);
        (first <= last).then_some((first, last))
    }

    /// Whether (`x`, `y`) is on the fill.
    pub fn inside(&self, x: i32, y: i32) -> bool {
        self.fill.iter().any(|(fx, fy, _)| (*fx, *fy) == (x, y))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn shape(corners: [bool; 4]) -> Shape {
        Shape { left: 2, top: 1, right: 18, bottom: 9, cut: 3, corners }
    }

    fn drawn(cells: &Cells, width: usize, height: usize) -> String {
        let mut grid = vec![vec![' '; width]; height];
        for (x, y, glyph) in cells.outline.iter().chain(&cells.fill) {
            grid[*y as usize][*x as usize] = *glyph;
        }
        grid.iter().map(|row| row.iter().collect::<String>().trim_end().to_string()).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn a_cut_runs_a_column_a_row_with_a_wedge_beside_it() {
        let cells = shape([false, true, false, false]).cells();
        let expected = [
            "",
            "  ┌────────────╲",
            "  │████████████◣╲",
            "  │█████████████◣╲",
            "  │██████████████│",
            "  │██████████████│",
            "  │██████████████│",
            "  │██████████████│",
            "  └──────────────┘",
        ];
        assert_eq!(drawn(&cells, 20, 9), expected.join("\n"));
    }

    #[test]
    fn the_outline_is_one_closed_loop_walked_in_order() {
        for corners in [[false; 4], [true, false, true, false], [false, false, true, true], [true; 4]] {
            let outline = shape(corners).cells().outline;
            let unique: HashSet<(i32, i32)> = outline.iter().map(|(x, y, _)| (*x, *y)).collect();
            assert_eq!(unique.len(), outline.len(), "{corners:?}: no cell twice");
            let next = outline.iter().cycle().skip(1);
            for ((x, y, _), (nx, ny, _)) in outline.iter().zip(next) {
                assert!((x - nx).abs() <= 1 && (y - ny).abs() <= 1, "{corners:?}: a gap at {x},{y}");
            }
        }
    }

    #[test]
    fn a_mirror_image_swaps_slants_corners_and_wedges() {
        let left = shape([false, true, false, true]);
        let mirrored = left.cells().mirrored(20);
        let direct = left.mirrored(20).cells();
        let set = |cells: &[Cell]| cells.iter().copied().collect::<HashSet<Cell>>();
        assert_eq!(set(&mirrored.outline), set(&direct.outline));
        assert_eq!(set(&mirrored.fill), set(&direct.fill));
        assert_eq!(mirror(mirror('◥')), '◥');
    }

    #[test]
    fn text_keeps_to_whole_cells() {
        let cells = shape([false, true, false, false]).cells();
        assert_eq!(cells.span(2, 0), Some((3, 14)), "the wedge is no room for text");
        assert_eq!(cells.span(5, 1), Some((4, 15)));
        assert_eq!(cells.span(0, 0), None);
    }
}
