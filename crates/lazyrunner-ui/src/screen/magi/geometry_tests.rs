//! Screen A's geometry as drawn: MELCHIOR CASPER's mirror image cell for cell, BALTHASAR its own, every outline a
//! closed loop of line glyphs whose slants step a column a row, the fill inside it with a wedge along each slant, the
//! pipes joining the panels and keeping off `M A G I`, and `M A G I` on the panels' centroid.

use std::collections::HashSet;

use super::check::{self, Geometry};
use super::layout::{self, HUB_WORD, WIDEST};
use super::poly::{Cell, Cells, mirror, slant};
use super::verdict::{self, Deal, Facts};

const LINE_GLYPHS: [char; 8] = ['─', '│', '╱', '╲', '┌', '┐', '└', '┘'];
const SIZES: [(usize, usize); 4] = [(100, 30), (120, 36), (160, 46), (200, 60)];

fn geometry(width: usize, height: usize) -> Geometry {
    let board = verdict::board(&Facts::default(), Deal::Statements);
    check::geometry(&board, width, height, None)
}

fn set(cells: &[Cell]) -> HashSet<Cell> {
    cells.iter().copied().collect()
}

#[test]
fn melchior_is_caspers_mirror_image_and_balthasar_its_own() {
    for (width, height) in SIZES {
        let geometry = geometry(width, height);
        let [melchior, balthasar, casper] = [0, 1, 2].map(|at| &geometry.panels[at].cells);
        let mirrored = casper.mirrored(width as i32);
        assert_eq!(set(&melchior.outline), set(&mirrored.outline), "{width}x{height}");
        assert_eq!(set(&melchior.fill), set(&mirrored.fill), "{width}x{height}");
        let own = balthasar.mirrored(width as i32);
        assert_eq!(set(&balthasar.outline), set(&own.outline), "{width}x{height}: BALTHASAR");
        assert_eq!(set(&balthasar.fill), set(&own.fill), "{width}x{height}: BALTHASAR");
        let slants = |cells: &Cells| cells.outline.iter().filter(|(.., glyph)| slant(*glyph)).count();
        assert!(slants(casper) > 0 && slants(casper) == slants(melchior), "{width}x{height}: ╲ swapped for ╱");
        assert!(melchior.outline.iter().all(|(x, y, glyph)| casper.outline.contains(&(
            width as i32 - 1 - x,
            *y,
            mirror(*glyph)
        ))));
    }
}

#[test]
fn every_outline_is_one_closed_loop_of_line_glyphs_its_slants_a_column_a_row() {
    for (width, height) in SIZES {
        for (at, tile) in geometry(width, height).panels.iter().enumerate() {
            let outline = &tile.cells.outline;
            assert!(outline.iter().all(|(.., glyph)| LINE_GLYPHS.contains(glyph)), "{width}x{height} {at}");
            let unique: HashSet<(i32, i32)> = outline.iter().map(|(x, y, _)| (*x, *y)).collect();
            assert_eq!(unique.len(), outline.len(), "{width}x{height} {at}: a cell twice");
            for ((x, y, glyph), (nx, ny, next)) in outline.iter().zip(outline.iter().cycle().skip(1)) {
                assert!((x - nx).abs() <= 1 && (y - ny).abs() <= 1, "{width}x{height} {at}: broken at {x},{y}");
                if slant(*glyph) && slant(*next) {
                    assert_eq!(((x - nx).abs(), (y - ny).abs()), (1, 1), "{width}x{height} {at}: a slant's step");
                }
            }
        }
    }
}

#[test]
fn the_fill_keeps_inside_its_outline_with_the_wedge_its_slant_needs() {
    for (width, height) in SIZES {
        for (at, tile) in geometry(width, height).panels.iter().enumerate() {
            let cells = &tile.cells;
            let outline: HashSet<(i32, i32)> = cells.outline.iter().map(|(x, y, _)| (*x, *y)).collect();
            for (x, y, glyph) in &cells.fill {
                assert!(!outline.contains(&(*x, *y)), "{width}x{height} {at}: fill on the outline");
                let row: Vec<i32> = cells.outline.iter().filter(|(_, oy, _)| oy == y).map(|(ox, ..)| *ox).collect();
                assert!(row.iter().any(|ox| ox < x) && row.iter().any(|ox| ox > x), "{width}x{height} {at}: {x},{y}");
                let beside =
                    |dx: i32| cells.outline.iter().find(|(ox, oy, _)| (*ox, *oy) == (x + dx, *y)).map(|cell| cell.2);
                let wedge = match (beside(-1), beside(1)) {
                    (Some('╱'), _) => '◢',
                    (Some('╲'), _) => '◥',
                    (_, Some('╲')) => '◣',
                    (_, Some('╱')) => '◤',
                    _ => '█',
                };
                assert_eq!(*glyph, wedge, "{width}x{height} {at}: {x},{y}");
            }
        }
    }
}

#[test]
fn the_pipes_join_the_panels_and_keep_off_magi_which_sits_on_their_centroid() {
    for (width, height) in SIZES {
        let geometry = geometry(width, height);
        let layout = geometry.layout.as_ref().expect("the full layout");
        let (label_x, label_y) = layout.label;
        let word: Vec<(i32, i32)> = (0..HUB_WORD.len() as i32).map(|dx| (label_x + dx, label_y)).collect();
        let near = |a: (i32, i32), b: (i32, i32)| (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1;
        let joins = |pipe: &[Cell], panel: usize| {
            let outline = &geometry.panels[panel].cells.outline;
            pipe.iter().any(|(x, y, _)| outline.iter().any(|(ox, oy, _)| near((*x, *y), (*ox, *oy))))
        };
        for (pipe, ends) in layout.pipes.iter().zip([[1, 0], [1, 2], [2, 0]]) {
            assert!(!pipe.is_empty(), "{width}x{height}");
            assert!(ends.iter().all(|panel| joins(pipe, *panel)), "{width}x{height}: {ends:?} not joined");
            let touches = pipe.iter().any(|(x, y, _)| word.iter().any(|cell| near(*cell, (*x, *y))));
            assert!(!touches, "{width}x{height}: a pipe touches M A G I");
        }
        let centres: Vec<(f64, f64)> = geometry.panels.iter().map(|tile| tile.shape.centre()).collect();
        let centroid = (centres.iter().map(|c| c.0).sum::<f64>() / 3.0, centres.iter().map(|c| c.1).sum::<f64>() / 3.0);
        let middle = (f64::from(label_x) + (HUB_WORD.len() as f64 - 1.0) / 2.0, f64::from(label_y));
        assert!(
            (middle.0 - centroid.0).abs() <= 1.0 && (middle.1 - centroid.1).abs() <= 1.0,
            "{width}x{height}: {middle:?} {centroid:?}"
        );
    }
}

#[test]
fn the_panels_take_no_more_than_their_share_and_never_overlap() {
    for (width, height) in [(80, 24), (120, 40), (200, 60)] {
        let layout = layout::classic(width, height - 1);
        let cells: Vec<HashSet<(i32, i32)>> = layout
            .slots
            .iter()
            .map(|slot| {
                let cells = slot.shape.cells();
                cells.outline.iter().chain(&cells.fill).map(|(x, y, _)| (*x, *y)).collect()
            })
            .collect();
        for (at, slot) in layout.slots.iter().enumerate() {
            assert!(f64::from(slot.shape.size().0) <= width as f64 * WIDEST, "{width}x{height} {at}");
            for other in &cells[at + 1..] {
                assert!(cells[at].is_disjoint(other), "{width}x{height}: {at} overlaps");
            }
        }
    }
}
