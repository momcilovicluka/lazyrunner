//! Edges cut on a drawn map: a gap in each one's line - a cross between two loose ends, `─╴ ╳ ╶─▶` - near the box it
//! is cut from, and the line in one colour, but for the stretches it shares with an edge that isn't cut.

use std::collections::HashSet;

use super::super::theme::C;
use super::{ARROW, E, Edge, Map, N, S, W, route};

type At = (usize, usize);

/// The gaps, left to right or top to bottom: with loose ends, bare, down a line, and where there's no room the cross.
const WIDE: &[&str] = &["╴", " ", "╳", " ", "╶"];
const BARE: &[&str] = &[" ", "╳", " "];
const DOWN: &[&str] = &["╵", "╳", "╷"];
const CROSS: &[&str] = &["╳"];
const GAPS: [(&[&str], u8); 4] = [(WIDE, E | W), (BARE, E | W), (DOWN, N | S), (CROSS, E | W)];
/// The most cells of line left between a gap and the end of its stretch.
const LEAD: usize = 2;

impl Map {
    /// Cuts every edge into or out of the boxes `dead`, in `color`; one still drawing in isn't cut yet.
    pub fn cut(&mut self, edges: &[Edge], dead: &[usize], color: C) {
        if dead.is_empty() {
            return;
        }
        let path = |at: usize| route(&self.layout, &edges[at], at).map(|(path, ..)| path).unwrap_or_default();
        let paths: Vec<Vec<At>> = (0..edges.len()).map(path).collect();
        let is_cut = |at: usize| dead.contains(&edges[at].from) || dead.contains(&edges[at].to);
        let along = |others: &dyn Fn(usize) -> bool| -> HashSet<At> {
            paths.iter().enumerate().filter(|(at, _)| others(*at)).flat_map(|(_, path)| path).copied().collect()
        };
        let whole = along(&|at| !is_cut(at));
        for at in (0..edges.len()).filter(|&at| is_cut(at)) {
            let Some(&(x, y)) = paths[at].last() else { continue };
            if self.cell(x, y).and_then(|cell| cell.text.as_deref()) != Some(ARROW) {
                continue;
            }
            self.paint(&paths[at], &whole, color);
            self.open(&paths[at], &along(&|other| other != at), dead.contains(&edges[at].to), color);
        }
    }

    /// `path`'s cells in `color`, but for its label's and those in `kept`.
    pub(super) fn paint(&mut self, path: &[At], kept: &HashSet<At>, color: C) {
        for &(x, y) in path.iter().filter(|at| !kept.contains(at)) {
            if let Some(cell) = self.cell(x, y).filter(|cell| cell.mask != 0) {
                cell.color = color;
            }
        }
    }

    /// Opens the widest gap that fits a stretch of `path` no other edge runs along (`shared`): the stretch nearest
    /// its target when that's dead (`into`), else nearest its source.
    fn open(&mut self, path: &[At], shared: &HashSet<At>, into: bool, color: C) {
        let found = GAPS.into_iter().find_map(|(gap, mask)| {
            let free = |&(x, y): &At| {
                let cell = self.cells.get(y).and_then(|row| row.get(x));
                cell.is_some_and(|cell| cell.text.is_none() && cell.mask == mask) && !shared.contains(&(x, y))
            };
            let mut stretches = path.split(|at| !free(at)).filter(|stretch| stretch.len() >= gap.len());
            let stretch = if into { stretches.next_back() } else { stretches.next() }?;
            Some((gap, place(stretch, gap.len(), into)))
        });
        let Some((gap, cells)) = found else { return };
        for (glyph, (x, y)) in gap.iter().zip(cells) {
            if let Some(cell) = self.cell(x, y) {
                (cell.text, cell.color) = (Some((*glyph).into()), color);
            }
        }
    }
}

/// The `cells` of `stretch` a gap takes, left to right or top to bottom: near its far end (`into`) or its near one, up
/// to [`LEAD`] cells of line left before it.
fn place(stretch: &[At], cells: usize, into: bool) -> Vec<At> {
    let lead = ((stretch.len() - cells) / 2).min(LEAD);
    let from = if into { stretch.len() - lead - cells } else { lead };
    let mut taken = stretch[from..from + cells].to_vec();
    taken.sort_unstable();
    taken
}

#[cfg(test)]
mod tests {
    use super::super::super::seg::seg;
    use super::super::Node;
    use super::*;

    fn node(name: &str, rows: usize) -> Node {
        let lines = std::iter::once(name).chain(std::iter::repeat_n("", rows - 1));
        Node {
            lines: lines.map(|line| vec![seg(line, C::White)]).collect(),
            pad: 1,
            border: C::Gray,
            dashed: false,
            target: None,
            bare: false,
        }
    }

    fn edge(from: usize, to: usize, label: &str) -> Edge {
        Edge { from, to, color: C::Cyan, dashed: false, label: label.into(), quiet: false, top: false }
    }

    fn text(map: &Map) -> String {
        let row = |row: Vec<super::super::Seg>| row.iter().map(|part| part.text.as_str()).collect::<String>();
        map.rows(0, 200).into_iter().map(|line| row(line).trim_end().to_string()).collect::<Vec<_>>().join("\n")
    }

    fn drawn(nodes: &[Node], edges: &[Edge], dead: &[usize]) -> Map {
        let mut map = Map::draw(nodes, edges, &[]);
        map.cut(edges, dead, C::Red);
        map
    }

    #[test]
    fn a_dead_box_s_lines_in_and_out_are_cut_and_the_others_are_not() {
        let nodes = [node("Shop", 1), node("Orders", 1), node("Billing", 1), node("Docs", 1)];
        let edges = [edge(0, 1, ""), edge(1, 2, "3/min"), edge(0, 3, "")];
        let map = text(&drawn(&nodes, &edges, &[1]));
        let row = map.lines().find(|line| line.contains("Shop")).unwrap_or_default();
        assert!(row.contains("┬ ╳ ▶│ Orders │ ╳ 3/min───▶│ Billing"), "in, and out at its own end: \n{map}");
        assert_eq!(map.matches('╳').count(), 2, "Shop's line to Docs is whole: \n{map}");
    }

    #[test]
    fn nothing_dead_changes_nothing() {
        let nodes = [node("Shop", 1), node("Orders", 1)];
        let edges = [edge(0, 1, "2/s")];
        assert_eq!(text(&drawn(&nodes, &edges, &[])), text(&Map::draw(&nodes, &edges, &[])));
    }

    #[test]
    fn a_stretch_shared_with_a_whole_edge_keeps_its_colour_and_has_no_gap() {
        let nodes = [node("Shop", 1), node("Orders", 1), node("Billing", 1)];
        let edges = [edge(0, 1, ""), edge(0, 2, "")];
        let map = drawn(&nodes, &edges, &[2]);
        let whole = route(&map.layout, &edges[0], 0).map(|(path, ..)| path).unwrap_or_default();
        assert!(!whole.is_empty(), "{}", text(&map));
        for (x, y) in whole {
            let cell = &map.cells[y][x];
            assert!(cell.color == C::Cyan && cell.text.as_deref() != Some("╳"), "\n{}", text(&map));
        }
        assert_eq!(text(&map).matches('╳').count(), 1, "the other is cut: \n{}", text(&map));
    }

    #[test]
    fn several_lines_into_a_dead_box_are_each_cut() {
        let nodes = [node("Shop", 3), node("Docs", 3), node("Admin", 3), node("Orders", 3)];
        let edges = [edge(0, 3, ""), edge(1, 3, "9/min"), edge(2, 3, "")];
        let map = text(&drawn(&nodes, &edges, &[3]));
        assert_eq!(map.matches('╳').count(), 3, "\n{map}");
        assert_eq!(map.matches('▶').count(), 3, "their arrows stay: \n{map}");
    }

    #[test]
    fn an_edge_back_is_cut_left_to_right_too() {
        let nodes = [node("A", 1), node("B", 1)];
        let map = text(&drawn(&nodes, &[edge(0, 1, ""), edge(1, 0, "")], &[0]));
        assert_eq!(map.matches("╴ ╳ ╶").count(), 2, "\n{map}");
    }

    #[test]
    fn an_edge_still_drawing_in_is_not_cut_yet() {
        let nodes = [node("A", 1), node("B", 1)];
        let edges = [edge(0, 1, "")];
        let mut map = Map::draw(&nodes, &edges, &[super::super::Motion { shown: 0.5, ..Default::default() }]);
        map.cut(&edges, &[1], C::Red);
        assert!(!text(&map).contains('╳'), "\n{}", text(&map));
    }

    #[test]
    fn a_gap_keeps_a_little_line_at_the_dead_end() {
        let stretch: Vec<At> = (0..12).map(|x| (x, 0)).collect();
        assert_eq!(place(&stretch, 5, true), stretch[5..10]);
        assert_eq!(place(&stretch, 5, false), stretch[2..7]);
        let back: Vec<At> = stretch[..5].iter().rev().copied().collect();
        assert_eq!(place(&back, 5, true), stretch[..5], "left to right whichever way it runs");
    }
}
