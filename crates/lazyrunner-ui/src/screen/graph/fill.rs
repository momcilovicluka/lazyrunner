//! A box filling from its left: a style over the cells it has reached, their text as it was.

use ratatui::style::Style;

use super::super::theme::C;
use super::{Map, Rect};

/// A cell being filled: its colours, and how much of it the fill covers (0 to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reached {
    pub color: C,
    pub bg: Option<C>,
    pub covered: f64,
}

impl Map {
    /// Box `at` filled from its left for `share` of its width (0 to 1) - inside its border, a `bare` one all of it -
    /// each cell the fill has reached in the style `paint` gives it.
    pub fn fill(&mut self, at: usize, bare: bool, share: f64, paint: impl Fn(Reached) -> Option<Style>) {
        let Some(&Rect { x, y, w, h }) = self.layout.boxes.get(at) else { return };
        let edge = usize::from(!bare);
        let width = w.saturating_sub(2 * edge);
        let filled = share.clamp(0.0, 1.0) * width as f64;
        for step in 0..(filled.ceil() as usize).min(width) {
            let covered = (filled - step as f64).min(1.0);
            for row in y + edge..(y + h).saturating_sub(edge) {
                let Some(cell) = self.cell(x + edge + step, row) else { continue };
                cell.style = paint(Reached { color: cell.color, bg: cell.bg, covered });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::style::Color;

    use super::super::super::seg::seg;
    use super::super::Node;
    use super::*;

    fn map(bare: bool) -> Map {
        let lines = vec![vec![seg("Orders", C::White)], vec![seg("4 files", C::DarkGray)]];
        Map::draw(&[Node { lines, pad: 1, border: C::Gray, dashed: false, target: None, bare }], &[], &[])
    }

    /// How much of each cell of `row` is filled, in percent, as the fill's red says it.
    fn covered(map: &Map, row: usize) -> Vec<u8> {
        let red = |style: Style| match style.bg {
            Some(Color::Rgb(red, ..)) => red,
            _ => 0,
        };
        map.cells[row].iter().take(map.layout.boxes[0].w).map(|cell| cell.style.map_or(0, red)).collect()
    }

    fn filled(bare: bool, share: f64) -> Map {
        let mut map = map(bare);
        map.fill(0, bare, share, |reached| {
            Some(Style::new().bg(Color::Rgb((reached.covered * 100.0).round() as u8, 0, 0)))
        });
        map
    }

    #[test]
    fn a_box_fills_inside_its_border_and_its_edge_is_part_of_a_cell() {
        let before = map(false).rows(0, 40);
        let map = filled(false, 0.5);
        assert_eq!(covered(&map, 1), [0, 100, 100, 100, 100, 50, 0, 0, 0, 0, 0], "half of nine cells");
        assert_eq!(covered(&map, 1), covered(&map, 2), "every line of it");
        assert_eq!(covered(&map, 0), [0; 11], "its border stays");
        let text = |rows: Vec<Vec<super::super::Seg>>| -> Vec<String> {
            rows.iter().map(|row| row.iter().map(|part| part.text.as_str()).collect()).collect()
        };
        assert_eq!(text(before), text(map.rows(0, 40)), "and its text");
    }

    #[test]
    fn a_bare_box_fills_all_of_its_name_and_none_of_it_at_nothing() {
        assert_eq!(covered(&filled(true, 1.0), 0), [100; 7]);
        assert_eq!(covered(&filled(true, 0.0), 0), [0; 7]);
        assert_eq!(covered(&filled(true, 7.0), 0), [100; 7], "never past its end");
    }
}
