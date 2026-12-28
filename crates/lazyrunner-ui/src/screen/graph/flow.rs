//! Something spreading over a drawn map against its arrows: an edge's line coloured from its target back, and a box
//! tagged on its top edge.

use std::collections::HashSet;

use super::super::theme::C;
use super::{Edge, Map, route};

/// Where a box's tag starts on its top edge, and the cells it leaves of it at least.
const TAG_AT: usize = 2;

impl Map {
    /// Edge `at`'s line coloured from its target back for `share` of it (0 to 1) - in `color`, or as it is without one
    /// - with `head` where that has got to, until it's all of it.
    pub fn flow(&mut self, edges: &[Edge], at: usize, share: f64, (color, head): (Option<C>, (&str, C))) {
        let Some((path, ..)) = edges.get(at).and_then(|edge| route(&self.layout, edge, at)) else { return };
        let reached = (share.clamp(0.0, 1.0) * path.len() as f64) as usize;
        let from = path.len() - reached;
        if let Some(color) = color {
            self.paint(&path[from..], &HashSet::new(), color);
        }
        let Some(&(x, y)) = path.get(from).filter(|_| from > 0) else { return };
        if let Some(cell) = self.cell(x, y).filter(|cell| cell.mask != 0 && cell.text.is_none()) {
            (cell.text, cell.color) = (Some(head.0.into()), head.1);
        }
    }

    /// The first of `texts` that leaves some of the edge on both sides, in `color` on box `at`'s top edge.
    pub fn tag(&mut self, at: usize, texts: &[String], color: C) {
        let Some(&at) = self.layout.boxes.get(at).filter(|at| at.h > 1) else { return };
        let Some(text) = texts.iter().find(|text| text.chars().count() + 2 * TAG_AT <= at.w) else { return };
        for (step, glyph) in text.chars().enumerate() {
            if let Some(cell) = self.cell(at.x + TAG_AT + step, at.y) {
                (cell.text, cell.color) = (Some(glyph.into()), color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::seg::seg;
    use super::super::Node;
    use super::*;

    fn map() -> (Map, [Edge; 1]) {
        let node = |name: &str| Node {
            lines: vec![vec![seg(name, C::White)]],
            pad: 1,
            border: C::Gray,
            dashed: false,
            target: None,
            bare: false,
        };
        let edges =
            [Edge { from: 0, to: 1, color: C::Cyan, dashed: false, label: String::new(), quiet: false, top: false }];
        (Map::draw(&[node("Shop"), node("Orders")], &edges, &[]), edges)
    }

    /// The colours along the edge, from its source to its target, and its glyphs that aren't a line's.
    fn line(map: &Map, edges: &[Edge]) -> (Vec<C>, Vec<String>) {
        let path = route(&map.layout, &edges[0], 0).map(|(path, ..)| path).unwrap_or_default();
        let cells = path.iter().map(|&(x, y)| &map.cells[y][x]);
        (cells.clone().map(|cell| cell.color).collect(), cells.filter_map(|cell| cell.text.clone()).collect())
    }

    #[test]
    fn a_line_is_coloured_from_its_arrow_back_behind_its_head() {
        let (mut map, edges) = map();
        map.flow(&edges, 0, 0.5, (Some(C::Yellow), ("◆", C::White)));
        let (colors, glyphs) = line(&map, &edges);
        assert_eq!((colors.first(), colors.last()), (Some(&C::Cyan), Some(&C::Yellow)));
        assert_eq!(colors.iter().filter(|color| **color == C::White).count(), 1, "its head: {colors:?}");
        assert_eq!(glyphs, ["◆", "▶"]);
        map.flow(&edges, 0, 1.0, (Some(C::Yellow), ("◆", C::White)));
        assert!(line(&map, &edges).0.iter().all(|color| *color == C::Yellow));
    }

    #[test]
    fn without_a_colour_only_the_head_passes() {
        let (mut map, edges) = map();
        map.flow(&edges, 0, 1.0, (None, ("◆", C::White)));
        assert!(line(&map, &edges).0.iter().all(|color| *color == C::Cyan));
        map.flow(&edges, 0, 0.5, (None, ("◆", C::White)));
        assert_eq!(line(&map, &edges).1, ["◆", "▶"]);
    }

    #[test]
    fn a_tag_sits_on_the_top_edge_as_long_as_it_fits() {
        let top = |texts: [&str; 2]| {
            let (mut map, _) = map();
            let texts = texts.map(String::from);
            (0..2).for_each(|at| map.tag(at, &texts, C::Yellow));
            map.rows(0, 80)[0].iter().map(|part| part.text.as_str()).collect::<String>()
        };
        let tagged = top(["┤ +1 ├", "+1"]);
        assert!(tagged.starts_with("╭─+1───╮") && tagged.contains("╭─┤ +1 ├─╮"), "{tagged}");
        assert!(top(["┤ +1000 ├", "+100000"]).starts_with("╭──────╮"));
    }
}
