//! MAGI's drawing surface: a grid of cells, each a glyph (a line, a whole-cell fill `█` or a wedge), text over them,
//! and faint glyphs under both (the rings' braille). It draws in the theme's colours ([`Palette`]) and never paints
//! the empty space: what nothing is drawn on keeps the terminal's own background, and only text on a fill takes the
//! fill's colour behind it. With NO_COLOR it draws in plain glyphs instead: a fill lit (`█`), struck (`▒`, the red) or
//! pale (`░`, the blue), lines as they are, text on a lit fill in reverse video.

#![allow(
    clippy::missing_const_for_thread_local,
    reason = "clippy 1.99 flags `thread_local!` blocks whose statics are already `const { .. }`"
)]

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use std::cell::Cell;

use ratatui::style::{Color, Modifier, Style};
use unicode_width::UnicodeWidthChar;

use super::super::theme::{C, Theme};

/// A colour, as the terminal gets it (the 256-colour palette's nearest where truecolor isn't there).
pub type Rgb = (u8, u8, u8);

/// MAGI's colours by what each is for: text on a fill, text over red, the accent (frames, the focus), good, the pale
/// good of a vote's panel, bad, busy and calm, each with a dimmer one for what's in the background.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub ink: Rgb,
    pub bright: Rgb,
    pub accent: Rgb,
    pub accent_dim: Rgb,
    pub good: Rgb,
    pub good_dim: Rgb,
    pub pale: Rgb,
    pub pale_dim: Rgb,
    pub bad: Rgb,
    pub bad_dim: Rgb,
    pub busy: Rgb,
    pub calm: Rgb,
    pub calm_dim: Rgb,
}

/// How much of a colour its dim one keeps (the rest the background): the accent's, good's, the pale panel's, calm's.
/// The pale good is good this far to white.
const DIM_ACCENT: f64 = 0.54;
const DIM_GOOD: f64 = 0.38;
const DIM_PALE: f64 = 0.8;
const DIM_CALM: f64 = 0.77;
const PALER: f64 = 0.4;

impl Palette {
    /// MAGI's own - NERV orange, terminal green, alarm red - for what a theme leaves to the terminal.
    pub const MAGI: Self = Self {
        ink: (0, 0, 0),
        bright: (0xFF, 0xFF, 0xFF),
        accent: (0xFF, 0x7A, 0x1A),
        accent_dim: (0x8A, 0x40, 0x0E),
        good: (0x2B, 0xD9, 0x6B),
        good_dim: (0x10, 0x52, 0x28),
        pale: (0x86, 0xF5, 0xB8),
        pale_dim: (0x5E, 0xC4, 0x8E),
        bad: (0xE0, 0x26, 0x2E),
        bad_dim: (0x8A, 0x1A, 0x1F),
        busy: (0xFF, 0xC2, 0x3D),
        calm: (0x9D, 0xC3, 0xE6),
        calm_dim: (0x74, 0x9A, 0xBE),
    };

    /// The theme's: its focus border the accent, Green good, Red bad, Yellow busy, Blue calm, Black and White the
    /// text, the dim ones towards its background. What it leaves to the terminal stays MAGI's.
    pub fn of(theme: &Theme) -> Self {
        let own = Self::MAGI;
        let ground = theme.background().unwrap_or(if theme.light { own.bright } else { own.ink });
        let dim = |color: Rgb, keep: f64| mix(ground, color, keep);
        let slot = |color: C, or: Rgb| theme.rgb(color).unwrap_or(or);
        let bright = slot(C::White, own.bright);
        let (accent, accent_dim) =
            theme.rgb(C::FocusBorder).map_or((own.accent, own.accent_dim), |accent| (accent, dim(accent, DIM_ACCENT)));
        let (good, good_dim, pale, pale_dim) =
            theme.rgb(C::Green).map_or((own.good, own.good_dim, own.pale, own.pale_dim), |good| {
                let pale = mix(good, bright, PALER);
                (good, dim(good, DIM_GOOD), pale, dim(pale, DIM_PALE))
            });
        let (calm, calm_dim) = theme.rgb(C::Blue).map_or((own.calm, own.calm_dim), |calm| (calm, dim(calm, DIM_CALM)));
        Self {
            ink: slot(C::Black, own.ink),
            bright,
            accent,
            accent_dim,
            good,
            good_dim,
            pale,
            pale_dim,
            bad: slot(C::Red, own.bad),
            bad_dim: slot(C::DarkRed, own.bad_dim),
            busy: slot(C::Yellow, own.busy),
            calm,
            calm_dim,
        }
    }
}

thread_local! {
    /// The palette the frame being drawn wears.
    static WORN: Cell<Palette> = const { Cell::new(Palette::MAGI) };
}

/// Wears `palette` until the guard goes, the one before back then.
pub fn wear(palette: Palette) -> Worn {
    Worn(WORN.with(|worn| worn.replace(palette)))
}

/// The palette to put back.
pub struct Worn(Palette);

impl Drop for Worn {
    fn drop(&mut self) {
        WORN.with(|worn| worn.set(self.0));
    }
}

/// The palette worn now.
pub fn worn() -> Palette {
    WORN.with(Cell::get)
}

/// The colours of the palette worn now, one by one.
pub mod hue {
    use super::{Rgb, worn};

    pub fn ink() -> Rgb {
        worn().ink
    }
    pub fn bright() -> Rgb {
        worn().bright
    }
    pub fn accent() -> Rgb {
        worn().accent
    }
    pub fn accent_dim() -> Rgb {
        worn().accent_dim
    }
    pub fn good() -> Rgb {
        worn().good
    }
    pub fn good_dim() -> Rgb {
        worn().good_dim
    }
    pub fn pale() -> Rgb {
        worn().pale
    }
    pub fn pale_dim() -> Rgb {
        worn().pale_dim
    }
    pub fn bad() -> Rgb {
        worn().bad
    }
    pub fn bad_dim() -> Rgb {
        worn().bad_dim
    }
    pub fn busy() -> Rgb {
        worn().busy
    }
    pub fn calm() -> Rgb {
        worn().calm
    }
    pub fn calm_dim() -> Rgb {
        worn().calm_dim
    }
}

/// A whole cell of colour.
pub const BLOCK: char = '█';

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

fn plain(color: Rgb) -> Plain {
    let worn = worn();
    let kinds = [
        (worn.ink, Plain::Dark),
        (worn.good_dim, Plain::Dark),
        (worn.accent_dim, Plain::Lit),
        (worn.accent, Plain::Lit),
        (worn.pale, Plain::Lit),
        (worn.pale_dim, Plain::Lit),
        (worn.bright, Plain::Lit),
        (worn.good, Plain::Lit),
        (worn.busy, Plain::Lit),
        (worn.bad, Plain::Struck),
        (worn.calm, Plain::Pale),
        (worn.calm_dim, Plain::Pale),
    ];
    let distance = |(r, g, b): Rgb| {
        let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2);
        d(r, color.0) + d(g, color.1) + d(b, color.2)
    };
    kinds.iter().min_by_key(|(known, _)| distance(*known)).map_or(Plain::Dark, |(_, kind)| *kind)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Glyph {
    symbol: char,
    fg: Rgb,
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

/// The surface: `width` × `height` cells.
#[derive(Clone, Debug, Default)]
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    glyphs: Vec<Option<Glyph>>,
    text: Vec<Option<Text>>,
    under: Vec<Option<(char, Rgb)>>,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        let mut canvas = Self::default();
        canvas.reset(width, height);
        canvas
    }

    /// Cleared for a frame `width` × `height`, the room it had kept.
    pub fn reset(&mut self, width: usize, height: usize) {
        (self.width, self.height) = (width, height);
        self.text.clear();
        self.text.resize(width * height, None);
        self.glyphs.clear();
        self.glyphs.resize(width * height, None);
        self.under.clear();
        self.under.resize(width * height, None);
    }

    fn cell_at(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        (x < self.width && y < self.height).then(|| y * self.width + x)
    }

    /// Draws `symbol` in `color` at cell (`x`, `y`), the text there gone; outside the surface it's nothing.
    pub fn set(&mut self, x: i32, y: i32, symbol: char, color: Rgb) {
        if let Some(at) = self.cell_at(x, y) {
            self.glyphs[at] = Some(Glyph { symbol, fg: color });
            self.text[at] = None;
        }
    }

    /// The colour of the glyph at cell (`x`, `y`).
    pub fn get(&self, x: i32, y: i32) -> Option<Rgb> {
        self.cell_at(x, y).and_then(|at| self.glyphs[at]).map(|glyph| glyph.fg)
    }

    /// The glyph at cell (`x`, `y`).
    pub fn glyph(&self, x: i32, y: i32) -> Option<char> {
        self.cell_at(x, y).and_then(|at| self.glyphs[at]).map(|glyph| glyph.symbol)
    }

    /// Fills cells whole with `color` (none: clears them), the text on them gone.
    pub fn fill(&mut self, x: i32, y: i32, cells: usize, rows: usize, color: Option<Rgb>) {
        for row in y..y + rows as i32 {
            for column in x..x + cells as i32 {
                if let Some(at) = self.cell_at(column, row) {
                    self.glyphs[at] = color.map(|fg| Glyph { symbol: BLOCK, fg });
                    self.text[at] = None;
                }
            }
        }
    }

    /// Writes `text` from cell (`x`, `y`) - over the glyphs, on `bg` or on the fill under it - and returns the cells
    /// it took; what doesn't fit is left out.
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

    /// Clears the faint glyphs under cells: where rows of text go, so nothing shows between their letters.
    pub fn hush(&mut self, x: i32, y: i32, cells: usize, rows: usize) {
        for row in y..y + rows as i32 {
            for column in x..x + cells as i32 {
                if let Some(at) = self.cell_at(column, row) {
                    self.under[at] = None;
                }
            }
        }
    }

    /// Whether cell (`x`, `y`) has text or a glyph.
    pub fn taken(&self, x: i32, y: i32) -> bool {
        self.cell_at(x, y).is_some_and(|at| self.text[at].is_some() || self.glyphs[at].is_some())
    }

    /// The cell as drawn: its symbol, and its colours (none: the plain version's own glyphs and reverse video). Only
    /// text on a fill has a background; the empty space keeps the terminal's.
    fn cell(&self, at: usize, mono: bool) -> (char, Style) {
        let glyph = self.glyphs[at];
        let fill = glyph.filter(|glyph| glyph.symbol == BLOCK).map(|glyph| glyph.fg);
        if let Some(text) = self.text[at] {
            let bg = text.bg.or(fill);
            let bold = if text.bold { Modifier::BOLD } else { Modifier::empty() };
            if mono {
                let reverse =
                    if bg.is_none_or(|bg| plain(bg) == Plain::Dark) { Modifier::empty() } else { Modifier::REVERSED };
                return (text.symbol, Style::reset().add_modifier(bold | reverse));
            }
            return (text.symbol, Style::reset().fg(rgb(text.fg)).bg(clear(bg)).add_modifier(bold));
        }
        match glyph {
            Some(Glyph { symbol, fg }) if mono && symbol == BLOCK => (plain_block(plain(fg)), Style::reset()),
            Some(Glyph { symbol, .. }) if mono => (symbol, Style::reset()),
            Some(Glyph { symbol, fg }) => (symbol, Style::reset().fg(rgb(fg))),
            None => match self.under[at] {
                Some((symbol, color)) if !mono => (symbol, Style::reset().fg(rgb(color))),
                Some((symbol, _)) => (symbol, Style::reset()),
                None => (' ', Style::reset()),
            },
        }
    }

    /// The surface as rows of runs of text in one style each, for a box drawn as rows of text.
    pub fn runs(&self, mono: bool) -> Vec<Vec<(String, Style)>> {
        (0..self.height)
            .map(|y| {
                let mut row: Vec<(String, Style)> = Vec::new();
                for at in y * self.width..(y + 1) * self.width {
                    if self.text[at].is_some_and(|text| text.tail) {
                        continue;
                    }
                    let (symbol, style) = self.cell(at, mono);
                    match row.last_mut() {
                        Some((text, last)) if *last == style => text.push(symbol),
                        _ => row.push((symbol.to_string(), style)),
                    }
                }
                row
            })
            .collect()
    }

    /// Puts the surface on the frame, at `area`'s corner.
    pub fn flush(&self, buf: &mut Buffer, area: Rect, mono: bool) {
        for y in 0..self.height.min(usize::from(area.height)) {
            for x in 0..self.width.min(usize::from(area.width)) {
                let at = y * self.width + x;
                if self.text[at].is_some_and(|text| text.tail) {
                    continue;
                }
                let (symbol, style) = self.cell(at, mono);
                if let Some(cell) = buf.cell_mut((area.x + x as u16, area.y + y as u16)) {
                    cell.set_char(symbol).set_style(style);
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

/// A whole-cell fill without colours.
fn plain_block(kind: Plain) -> char {
    match kind {
        Plain::Dark => ' ',
        Plain::Lit => BLOCK,
        Plain::Struck => '▒',
        Plain::Pale => '░',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_colours_are_the_theme_s_and_magi_s_own_where_the_theme_has_none() {
        let (themes, _) = crate::screen::theme::load(None);
        let evangelion = themes.iter().find(|theme| theme.id == "evangelion").unwrap();
        let palette = Palette::of(evangelion);
        assert_eq!(palette.accent, (0x87, 0xFF, 0x5F), "its focus border");
        assert_eq!(
            (palette.good, palette.bad, palette.busy),
            ((0x87, 0xFF, 0x5F), (0xDB, 0x60, 0x88), (0xE6, 0xBB, 0x85))
        );
        assert_eq!(
            palette.accent_dim,
            mix((0x20, 0x14, 0x30), palette.accent, DIM_ACCENT),
            "dim towards its background"
        );
        assert_eq!(Palette::of(&Theme::no_color()), Palette::MAGI);
        let _worn = wear(palette);
        assert_eq!(hue::accent(), palette.accent);
    }

    fn drawn(canvas: &Canvas, mono: bool) -> String {
        let area = Rect::new(0, 0, canvas.width as u16, canvas.height as u16);
        let mut buf = Buffer::empty(area);
        canvas.flush(&mut buf, area, mono);
        crate::dump::text(&buf)
    }

    #[test]
    fn glyphs_a_cell_each_and_text_over_them_on_the_fill() {
        let mut canvas = Canvas::new(4, 1);
        canvas.set(0, 0, '╲', hue::accent());
        canvas.set(1, 0, '◢', hue::pale());
        canvas.fill(2, 0, 2, 1, Some(hue::pale()));
        canvas.put(3, 0, "X", hue::ink(), None, true);
        assert_eq!(drawn(&canvas, false), "╲◢█X\n");
        let area = Rect::new(0, 0, 4, 1);
        let mut buf = Buffer::empty(area);
        canvas.flush(&mut buf, area, false);
        assert_eq!(
            buf[(3, 0)].bg,
            Color::Rgb(hue::pale().0, hue::pale().1, hue::pale().2),
            "text on a fill takes its colour behind it"
        );
        assert_eq!(buf[(0, 0)].bg, Color::Reset, "a line keeps the terminal's background");
    }

    #[test]
    fn a_wide_character_takes_two_cells_and_one_written_over_goes_whole() {
        let mut canvas = Canvas::new(4, 1);
        assert_eq!(canvas.put(0, 0, "終了", hue::accent(), None, false), 4);
        canvas.put(1, 0, "x", hue::accent(), None, false);
        assert_eq!(drawn(&canvas, false), " x了\n");
    }

    #[test]
    fn without_colours_red_is_struck_and_blue_pale() {
        let mut canvas = Canvas::new(4, 1);
        for (x, color) in [(0, hue::pale_dim()), (1, hue::bad()), (2, hue::calm_dim())] {
            canvas.fill(x, 0, 1, 1, Some(color));
        }
        canvas.set(3, 0, '╱', hue::bad());
        assert_eq!(drawn(&canvas, true), "█▒░╱\n");
    }
}
