//! Screen B's sync ratio: the pass rate of the run under way, or of the last one, as `SYNC RATIO 98.7 %` - green above
//! 90 %, amber above 60 %, red below - beside a braille waveform that scrolls every frame: a smooth sine while all
//! passes, jagged and taller as failures rise, flat when nothing has run. With reduced motion it stands still.

use unicode_width::UnicodeWidthStr;

use super::canvas::{Canvas, Rgb, hue};

pub const LABEL: &str = "SYNC RATIO";
const UNKNOWN: &str = "--.-";
/// The waveform's cells across and rows down, and its braille dots in each.
pub const WAVE: (usize, usize) = (24, 2);
pub const DOTS: (usize, usize) = (2, 4);
const BRAILLE: u32 = 0x2800;
/// Braille's dot bits, by column and row in a cell.
const BITS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
/// The thresholds of its colours.
const GREEN_ABOVE: f64 = 0.9;
const AMBER_ABOVE: f64 = 0.6;
/// The wave: dots a cycle, cycles a second, its height all passing and how much failures add, how jagged they make it.
const WAVELENGTH: f64 = 12.0;
const SPEED: f64 = 0.8;
const CALM: f64 = 1.4;
const STORM: f64 = 2.2;
const JAGGED: f64 = 2.0;
/// The gap between the words and the wave.
const GAP: usize = 2;

/// The ratio's colour.
pub fn color(ratio: Option<f64>) -> Rgb {
    match ratio {
        None => hue::accent_dim(),
        Some(ratio) if ratio > GREEN_ABOVE => hue::good(),
        Some(ratio) if ratio > AMBER_ABOVE => hue::busy(),
        Some(_) => hue::bad(),
    }
}

/// The ratio's words: `SYNC RATIO 98.7 %`.
pub fn words(ratio: Option<f64>) -> String {
    let figure = ratio.map_or_else(|| UNKNOWN.to_string(), |ratio| format!("{:.1}", ratio * 100.0));
    format!("{LABEL} {figure} %")
}

/// The cells the line takes across.
pub fn wide(ratio: Option<f64>) -> usize {
    words(ratio).width() + GAP + WAVE.0
}

/// A whole number's own noise, -1 to 1.
pub fn noise(at: i64) -> f64 {
    let mut x = at.wrapping_mul(0x9E37_79B9_7F4A_7C15_u64 as i64) as u64;
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    (x % 2001) as f64 / 1000.0 - 1.0
}

/// The wave's dot row in each dot column, `clock` seconds on, for a share `failed` of the tests failing (none: flat).
pub fn wave(failed: Option<f64>, clock: f64) -> Vec<usize> {
    let columns = WAVE.0 * DOTS.0;
    let rows = WAVE.1 * DOTS.1;
    let middle = (rows as f64 - 1.0) / 2.0;
    let Some(failed) = failed else { return vec![rows / 2; columns] };
    let shift = clock * SPEED * WAVELENGTH;
    let height = (CALM + STORM * failed.sqrt()).min(middle);
    (0..columns)
        .map(|at| {
            let x = at as f64 + shift;
            let sine = (x / WAVELENGTH * std::f64::consts::TAU).sin() * height;
            let jag = noise(x.floor() as i64) * JAGGED * failed.sqrt();
            (middle - sine - jag).round().clamp(0.0, rows as f64 - 1.0) as usize
        })
        .collect()
}

/// The wave as braille, a string a row, each dot joined to the next by the dots between them.
pub fn braille(rows: &[usize]) -> Vec<String> {
    traced(rows, WAVE).iter().map(|row| row.iter().collect()).collect()
}

/// A line of dot rows (one a dot column) as braille `cells` wide and `rows` high, each dot joined to the next by the
/// dots between them.
pub fn traced(dots: &[usize], (cells, rows): (usize, usize)) -> Vec<Vec<char>> {
    let mut bits = vec![vec![0u32; cells]; rows];
    let mut set = |column: usize, row: usize| {
        if let Some(cell) = bits.get_mut(row / DOTS.1).and_then(|line| line.get_mut(column / DOTS.0)) {
            *cell |= BITS[column % DOTS.0][row % DOTS.1];
        }
    };
    for (column, row) in dots.iter().enumerate() {
        let next = dots.get(column + 1).copied().unwrap_or(*row);
        for between in (*row).min(next)..=(*row).max(next) {
            set(column, between);
        }
    }
    bits.iter().map(|line| line.iter().map(|bits| char::from_u32(BRAILLE + bits).unwrap_or(' ')).collect()).collect()
}

/// Draws the line from cell (`x`, `y`): the words on the first row, the wave beside them over two.
pub fn draw(canvas: &mut Canvas, (x, y): (i32, i32), ratio: Option<f64>, clock: f64, still: bool) {
    let words = words(ratio);
    let color = color(ratio);
    canvas.hush(x, y, wide(ratio), WAVE.1);
    let used = canvas.put(x, y, LABEL, hue::accent(), None, false) as i32;
    canvas.put(x + used, y, &words[LABEL.len()..], color, None, true);
    let rows = wave(ratio.map(|ratio| 1.0 - ratio), if still { 0.0 } else { clock });
    let left = x + (words.width() + GAP) as i32;
    for (at, line) in braille(&rows).iter().enumerate() {
        for (column, dot) in line.chars().enumerate() {
            if dot != char::from_u32(BRAILLE).unwrap_or(' ') {
                canvas.set(left + column as i32, y + at as i32, dot, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spread(rows: &[usize]) -> usize {
        rows.iter().max().unwrap_or(&0) - rows.iter().min().unwrap_or(&0)
    }

    #[test]
    fn green_above_ninety_amber_above_sixty_red_below() {
        assert_eq!(
            [Some(0.987), Some(0.75), Some(0.5), None].map(color),
            [hue::good(), hue::busy(), hue::bad(), hue::accent_dim()]
        );
        assert_eq!(words(Some(0.987)), "SYNC RATIO 98.7 %");
        assert_eq!(words(None), "SYNC RATIO --.- %");
    }

    #[test]
    fn flat_when_nothing_ran_smooth_when_all_pass_taller_and_jagged_as_failures_rise() {
        let flat = wave(None, 3.0);
        assert_eq!(spread(&flat), 0);
        let calm = wave(Some(0.0), 0.0);
        let storm = wave(Some(0.6), 0.0);
        assert!(spread(&storm) > spread(&calm), "taller: {calm:?} {storm:?}");
        let steps = |rows: &[usize]| rows.windows(2).map(|pair| pair[0].abs_diff(pair[1])).max().unwrap_or(0);
        assert!(steps(&calm) <= 1, "smooth: {calm:?}");
        assert!(steps(&storm) > steps(&calm), "jagged: {storm:?}");
        assert_ne!(wave(Some(0.0), 0.0), wave(Some(0.0), 0.1), "it scrolls");
    }

    #[test]
    fn the_wave_is_braille_two_rows_of_its_width() {
        let rows = braille(&wave(Some(0.1), 1.0));
        assert_eq!(rows.len(), WAVE.1);
        assert!(rows.iter().all(|row| row.chars().count() == WAVE.0));
        assert!(rows.concat().chars().all(|dot| ('\u{2800}'..='\u{28FF}').contains(&dot)));
    }
}
