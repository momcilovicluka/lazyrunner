//! MAGI's big lettering: a block font three pixels wide and five tall in half blocks - three rows of cells - bold and
//! condensed like the originals' labels. Capitals, digits and a few marks; anything else is a gap.

use super::canvas::{Canvas, Rgb};

/// A glyph's rows, top first: `#` lit.
type Glyph = [&'static str; 5];

const GLYPHS: [(char, Glyph); 44] = [
    ('A', [".#.", "#.#", "###", "#.#", "#.#"]),
    ('B', ["##.", "#.#", "##.", "#.#", "##."]),
    ('C', [".##", "#..", "#..", "#..", ".##"]),
    ('D', ["##.", "#.#", "#.#", "#.#", "##."]),
    ('E', ["###", "#..", "##.", "#..", "###"]),
    ('F', ["###", "#..", "##.", "#..", "#.."]),
    ('G', [".##", "#..", "#.#", "#.#", ".##"]),
    ('H', ["#.#", "#.#", "###", "#.#", "#.#"]),
    ('I', ["###", ".#.", ".#.", ".#.", "###"]),
    ('J', ["..#", "..#", "..#", "#.#", ".#."]),
    ('K', ["#.#", "#.#", "##.", "#.#", "#.#"]),
    ('L', ["#..", "#..", "#..", "#..", "###"]),
    ('M', ["#.#", "###", "###", "#.#", "#.#"]),
    ('N', ["##.", "#.#", "#.#", "#.#", "#.#"]),
    ('O', [".#.", "#.#", "#.#", "#.#", ".#."]),
    ('P', ["##.", "#.#", "##.", "#..", "#.."]),
    ('Q', [".#.", "#.#", "#.#", "##.", ".##"]),
    ('R', ["##.", "#.#", "##.", "#.#", "#.#"]),
    ('S', [".##", "#..", ".#.", "..#", "##."]),
    ('T', ["###", ".#.", ".#.", ".#.", ".#."]),
    ('U', ["#.#", "#.#", "#.#", "#.#", "###"]),
    ('V', ["#.#", "#.#", "#.#", "#.#", ".#."]),
    ('W', ["#.#", "#.#", "###", "###", "#.#"]),
    ('X', ["#.#", "#.#", ".#.", "#.#", "#.#"]),
    ('Y', ["#.#", "#.#", ".#.", ".#.", ".#."]),
    ('Z', ["###", "..#", ".#.", "#..", "###"]),
    ('0', ["###", "#.#", "#.#", "#.#", "###"]),
    ('1', [".#.", "##.", ".#.", ".#.", "###"]),
    ('2', ["##.", "..#", ".#.", "#..", "###"]),
    ('3', ["##.", "..#", ".#.", "..#", "##."]),
    ('4', ["#.#", "#.#", "###", "..#", "..#"]),
    ('5', ["###", "#..", "##.", "..#", "##."]),
    ('6', [".##", "#..", "###", "#.#", "###"]),
    ('7', ["###", "..#", ".#.", ".#.", ".#."]),
    ('8', ["###", "#.#", "###", "#.#", "###"]),
    ('9', ["###", "#.#", "###", "..#", "##."]),
    ('-', ["...", "...", "###", "...", "..."]),
    ('/', ["..#", "..#", ".#.", "#..", "#.."]),
    ('+', ["...", ".#.", "###", ".#.", "..."]),
    ('.', [".", ".", ".", ".", "#"]),
    ('·', [".", ".", "#", ".", "."]),
    (':', [".", "#", ".", "#", "."]),
    ('_', ["...", "...", "...", "...", "###"]),
    (' ', ["..", "..", "..", "..", ".."]),
];

/// The pixel rows a glyph takes, and the cells: three (the sixth pixel row left blank).
pub const HEIGHT: usize = 5;
pub const ROWS: usize = 3;
/// The pixels between two glyphs.
const GAP: usize = 1;

fn glyph(symbol: char) -> Glyph {
    let upper = symbol.to_ascii_uppercase();
    GLYPHS.iter().find(|(known, _)| *known == upper).map_or(["..", "..", "..", "..", ".."], |(_, glyph)| *glyph)
}

/// How many pixels (so cells) `text` takes across.
pub fn width(text: &str) -> usize {
    let glyphs: usize = text.chars().map(|symbol| glyph(symbol)[0].len() + GAP).sum();
    glyphs.saturating_sub(GAP)
}

/// Writes `text` with its top left at pixel (`x`, `y`).
pub fn draw(canvas: &mut Canvas, x: i32, y: i32, text: &str, color: Rgb) {
    let mut left = x;
    for symbol in text.chars() {
        let rows = glyph(symbol);
        for (dy, row) in rows.iter().enumerate() {
            for (dx, lit) in row.chars().enumerate() {
                if lit == '#' {
                    canvas.set(left + dx as i32, y + dy as i32, color);
                }
            }
        }
        left += (rows[0].len() + GAP) as i32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_are_three_wide_with_a_gap_and_dots_narrow() {
        assert_eq!(width("MAGI"), 4 * 3 + 3);
        assert_eq!(width("A·1"), 3 + 1 + 1 + 1 + 3);
        assert_eq!(width(""), 0);
        assert!(GLYPHS.iter().all(|(_, rows)| rows.iter().all(|row| row.len() == rows[0].len())));
    }

    #[test]
    fn a_letter_lights_its_pixels() {
        let mut canvas = Canvas::new(3, 3);
        draw(&mut canvas, 0, 0, "T", (1, 2, 3));
        assert!(canvas.get(0, 0).is_some() && canvas.get(1, 4).is_some() && canvas.get(0, 4).is_none());
    }
}
