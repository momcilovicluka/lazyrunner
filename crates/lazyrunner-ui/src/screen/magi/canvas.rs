//! MAGI's drawing surface: pixels two to a cell (half blocks, so a slanted edge steps by half a cell), text over them,
//! and faint glyphs under both (the rings' braille). It ignores the theme - the look is the point - but never paints
//! the empty space: what nothing is drawn on keeps the terminal's own background. With NO_COLOR it draws in plain
//! glyphs instead: lit (`█` and the half blocks), struck (`▒`, the red) or pale (`░`, the blue), text on a lit cell in
//! reverse video.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use unicode_width::UnicodeWidthChar;

/// A colour, as the terminal gets it (the 256-colour palette's nearest where truecolor isn't there).
pub type Rgb = (u8, u8, u8);

pub const BLACK: Rgb = (0, 0, 0);
pub const ORANGE: Rgb = (0xFF, 0x7A, 0x1A);
pub const ORANGE_DIM: Rgb = (0x8A, 0x40, 0x0E);
pub const MINT: Rgb = (0x86, 0xF5, 0xB8);
pub const RED: Rgb = (0xE0, 0x26, 0x2E);
pub const BLUE: Rgb = (0x9D, 0xC3, 0xE6);
pub const WHITE: Rgb = (0xFF, 0xFF, 0xFF);
pub const GREEN: Rgb = (0x2B, 0xD9, 0x6B);
pub const GREEN_DIM: Rgb = (0x10, 0x52, 0x28);
pub const AMBER: Rgb = (0xFF, 0xC2, 0x3D);

/// `a` on the way to `b`, `t` of the way.
pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let one = |from: u8, to: u8| (f64::from(from) + (f64::from(to) - f64::from(from)) * t).round() as u8;
    (one(a.0, b.0), one(a.1, b.1), one(a.2, b.2))
}

/// What a colour is without colours: dark, lit, struck (red) or pale (blue).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Plain {
    Dark,
    Lit,
    Pale,
    Struck,
}

const PLAIN: [(Rgb, Plain); 10] = [
    (BLACK, Plain::Dark),
    (GREEN_DIM, Plain::Dark),
    (ORANGE_DIM, Plain::Lit),
    (ORANGE, Plain::Lit),
    (MINT, Plain::Lit),
    (WHITE, Plain::Lit),
    (GREEN, Plain::Lit),
    (AMBER, Plain::Lit),
    (RED, Plain::Struck),
    (BLUE, Plain::Pale),
];

fn plain(color: Rgb) -> Plain {
    let distance = |(r, g, b): Rgb| {
        let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2);
        d(r, color.0) + d(g, color.1) + d(b, color.2)
    };
    PLAIN.iter().min_by_key(|(known, _)| distance(*known)).map_or(Plain::Dark, |(_, kind)| *kind)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Text {
    symbol: char,
    fg: Rgb,
    bg: Option<Rgb>,
    bold: bool,
    /// The right half of a wide character.
    tail: bool,
}

/// The surface: `width` × `height` cells, so `width` × 2·`height` pixels.
#[derive(Clone, Debug, Default)]
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pixels: Vec<Option<Rgb>>,
    text: Vec<Option<Text>>,
    under: Vec<Option<(char, Rgb)>>,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![None; width * height * 2],
            text: vec![None; width * height],
            under: vec![None; width * height],
        }
    }

    /// Cleared for a frame `width` × `height`, the room it had kept.
    pub fn reset(&mut self, width: usize, height: usize) {
        (self.width, self.height) = (width, height);
        self.pixels.clear();
        self.pixels.resize(width * height * 2, None);
        self.text.clear();
        self.text.resize(width * height, None);
        self.under.clear();
        self.under.resize(width * height, None);
    }

    /// The pixel rows: two to a cell.
    pub fn rows(&self) -> usize {
        self.height * 2
    }

    fn pixel_at(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        (x < self.width && y < self.rows()).then(|| y * self.width + x)
    }

    fn cell_at(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        (x < self.width && y < self.height).then(|| y * self.width + x)
    }

    /// Lights pixel (`x`, `y`); outside the surface it's nothing.
    pub fn set(&mut self, x: i32, y: i32, color: Rgb) {
        if let Some(at) = self.pixel_at(x, y) {
            self.pixels[at] = Some(color);
        }
    }

    /// Darkens pixel (`x`, `y`).
    pub fn unset(&mut self, x: i32, y: i32) {
        if let Some(at) = self.pixel_at(x, y) {
            self.pixels[at] = None;
        }
    }

    pub fn get(&self, x: i32, y: i32) -> Option<Rgb> {
        self.pixel_at(x, y).and_then(|at| self.pixels[at])
    }

    /// Fills cells (both their pixels) with `color`, the text on them gone.
    pub fn fill(&mut self, x: i32, y: i32, cells: usize, rows: usize, color: Option<Rgb>) {
        for row in y..y + rows as i32 {
            for column in x..x + cells as i32 {
                for half in 0..2 {
                    if let Some(at) = self.pixel_at(column, row * 2 + half) {
                        self.pixels[at] = color;
                    }
                }
                if let Some(at) = self.cell_at(column, row) {
                    self.text[at] = None;
                }
            }
        }
    }

    /// Writes `text` from cell (`x`, `y`) - over the pixels, on `bg` or on what's under it - and returns the cells it
    /// took; what doesn't fit is left out.
    pub fn put(&mut self, x: i32, y: i32, text: &str, fg: Rgb, bg: Option<Rgb>, bold: bool) -> usize {
        let mut column = x;
        for symbol in text.chars() {
            let cells = symbol.width().unwrap_or(0);
            if cells == 0 {
                continue;
            }
            if self.cell_at(column + cells as i32 - 1, y).is_none() {
                if column >= self.width as i32 {
                    break;
                }
                column += cells as i32;
                continue;
            }
            self.clear_wide(column, y);
            if let Some(at) = self.cell_at(column, y) {
                self.text[at] = Some(Text { symbol, fg, bg, bold, tail: false });
            }
            if cells == 2 {
                self.clear_wide(column + 1, y);
                if let Some(at) = self.cell_at(column + 1, y) {
                    self.text[at] = Some(Text { symbol: ' ', fg, bg, bold, tail: true });
                }
            }
            column += cells as i32;
        }
        (column - x).max(0) as usize
    }

    /// A cell about to be written: a wide character it's half of goes.
    fn clear_wide(&mut self, x: i32, y: i32) {
        let Some(at) = self.cell_at(x, y) else { return };
        match self.text[at] {
            Some(Text { tail: true, .. }) => {
                if let Some(head) = self.cell_at(x - 1, y) {
                    self.text[head] = None;
                }
            }
            Some(Text { symbol, .. }) if symbol.width() == Some(2) => {
                if let Some(tail) = self.cell_at(x + 1, y) {
                    self.text[tail] = None;
                }
            }
            _ => {}
        }
        self.text[at] = None;
    }

    /// A faint glyph under everything else at cell (`x`, `y`).
    pub fn under(&mut self, x: i32, y: i32, symbol: char, color: Rgb) {
        if let Some(at) = self.cell_at(x, y) {
            self.under[at] = Some((symbol, color));
        }
    }

    /// Clears the faint glyphs under cells: where big figures go, so nothing shows between their strokes.
    pub fn hush(&mut self, x: i32, y: i32, cells: usize, rows: usize) {
        for row in y..y + rows as i32 {
            for column in x..x + cells as i32 {
                if let Some(at) = self.cell_at(column, row) {
                    self.under[at] = None;
                }
            }
        }
    }

    /// Whether cell (`x`, `y`) has text or a lit pixel.
    pub fn taken(&self, x: i32, y: i32) -> bool {
        self.cell_at(x, y).is_some_and(|at| self.text[at].is_some())
            || self.get(x, y * 2).is_some()
            || self.get(x, y * 2 + 1).is_some()
    }

    /// The cell as drawn: its symbol, and its colours (none: the plain version's own glyphs and reverse video). Only
    /// what is drawn has a background; the empty space keeps the terminal's.
    fn cell(&self, x: usize, y: usize, mono: bool) -> (char, Style) {
        let at = y * self.width + x;
        let (top, bottom) = (self.pixels[y * 2 * self.width + x], self.pixels[(y * 2 + 1) * self.width + x]);
        if let Some(text) = self.text[at] {
            let bg = text.bg.or(top).or(bottom);
            let bold = if text.bold { Modifier::BOLD } else { Modifier::empty() };
            if mono {
                let reverse =
                    if bg.is_none_or(|bg| plain(bg) == Plain::Dark) { Modifier::empty() } else { Modifier::REVERSED };
                return (text.symbol, Style::reset().add_modifier(bold | reverse));
            }
            return (text.symbol, Style::reset().fg(rgb(text.fg)).bg(clear(bg)).add_modifier(bold));
        }
        if mono {
            return (plain_block(top.map(plain), bottom.map(plain)), Style::reset());
        }
        match (top, bottom) {
            (None, None) => match self.under[at] {
                Some((symbol, color)) => (symbol, Style::reset().fg(rgb(color))),
                None => (' ', Style::reset()),
            },
            (Some(top), Some(bottom)) if top == bottom => ('█', Style::reset().fg(rgb(top))),
            (Some(top), bottom) => ('▀', Style::reset().fg(rgb(top)).bg(clear(bottom))),
            (None, Some(bottom)) => ('▄', Style::reset().fg(rgb(bottom))),
        }
    }

    /// Puts the surface on the frame, at `area`'s corner.
    pub fn flush(&self, buf: &mut Buffer, area: Rect, mono: bool) {
        for y in 0..self.height.min(usize::from(area.height)) {
            for x in 0..self.width.min(usize::from(area.width)) {
                if self.text[y * self.width + x].is_some_and(|text| text.tail) {
                    continue;
                }
                let (symbol, style) = self.cell(x, y, mono);
                if let Some(cell) = buf.cell_mut((area.x + x as u16, area.y + y as u16)) {
                    cell.set_char(symbol).set_style(style);
                }
            }
        }
        if mono {
            self.flush_under(buf, area);
        }
    }

    /// The faint glyphs without colours, where nothing else is.
    fn flush_under(&self, buf: &mut Buffer, area: Rect) {
        for y in 0..self.height.min(usize::from(area.height)) {
            for x in 0..self.width.min(usize::from(area.width)) {
                let at = y * self.width + x;
                if self.taken(x as i32, y as i32) {
                    continue;
                }
                if let Some((symbol, _)) = self.under[at]
                    && let Some(cell) = buf.cell_mut((area.x + x as u16, area.y + y as u16))
                {
                    cell.set_char(symbol).set_style(Style::reset());
                }
            }
        }
    }
}

fn rgb((r, g, b): Rgb) -> Color {
    Color::Rgb(r, g, b)
}

/// A background: a colour, or none (the terminal's own).
fn clear(color: Option<Rgb>) -> Color {
    color.map_or(Color::Reset, rgb)
}

/// A cell's two pixels without colours.
fn plain_block(top: Option<Plain>, bottom: Option<Plain>) -> char {
    let lit = |kind: Option<Plain>| kind.filter(|kind| *kind != Plain::Dark);
    let shade = |kind: Plain| match kind {
        Plain::Struck => '▒',
        Plain::Pale => '░',
        _ => '█',
    };
    match (lit(top), lit(bottom)) {
        (None, None) => ' ',
        (Some(Plain::Lit), None) => '▀',
        (None, Some(Plain::Lit)) => '▄',
        (Some(kind), None) | (None, Some(kind)) => shade(kind),
        (Some(top), Some(bottom)) => shade(top.max(bottom)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(canvas: &Canvas, mono: bool) -> String {
        let area = Rect::new(0, 0, canvas.width as u16, canvas.height as u16);
        let mut buf = Buffer::empty(area);
        canvas.flush(&mut buf, area, mono);
        crate::dump::text(&buf)
    }

    #[test]
    fn two_pixels_a_cell_as_half_blocks_and_text_over_them() {
        let mut canvas = Canvas::new(4, 1);
        canvas.set(0, 0, MINT);
        canvas.set(1, 1, MINT);
        canvas.set(2, 0, MINT);
        canvas.set(2, 1, MINT);
        canvas.put(3, 0, "X", BLACK, None, true);
        assert_eq!(drawn(&canvas, false), "▀▄█X\n");
    }

    #[test]
    fn a_wide_character_takes_two_cells_and_one_written_over_goes_whole() {
        let mut canvas = Canvas::new(4, 1);
        assert_eq!(canvas.put(0, 0, "終了", ORANGE, None, false), 4);
        canvas.put(1, 0, "x", ORANGE, None, false);
        assert_eq!(drawn(&canvas, false), " x了\n");
    }

    #[test]
    fn without_colours_red_is_struck_and_blue_pale() {
        let mut canvas = Canvas::new(3, 1);
        for (x, color) in [(0, MINT), (1, RED), (2, BLUE)] {
            canvas.set(x, 0, color);
            canvas.set(x, 1, color);
        }
        assert_eq!(drawn(&canvas, true), "█▒░\n");
    }
}
