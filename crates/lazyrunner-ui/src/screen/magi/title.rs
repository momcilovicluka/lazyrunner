//! The title card MAGI opens with, before its opening: the episode, counting up each time MAGI opens in a session
//! (`第 壱 話`, `第 弐 話`…), and a two-line title picked by the day - bold plain text, letter-spaced, on the
//! terminal's own background. Any key skips it; with reduced motion there is none.

use unicode_width::UnicodeWidthStr;

use super::canvas::{Canvas, hue};
use super::labels::Labels;
use super::letter_spaced;

/// The titles, a pair of lines each.
pub const TITLES: [(&str, &str); 6] = [
    ("TESTS", "ATTACK"),
    ("THE BUILD", "THAT CAME"),
    ("RED", "SPREADS"),
    ("ALL GREEN,", "AT LAST"),
    ("DO NOT", "RUN AWAY"),
    ("THE PORT", "LEFT OPEN"),
];
/// The episode's numerals, one to nine, and ten.
const DIGITS: [char; 9] = ['壱', '弐', '参', '四', '伍', '六', '七', '八', '九'];
const TEN: char = '拾';
const EPISODE: (char, char) = ('第', '話');
const EPISODE_ENGLISH: &str = "EPISODE";
/// The most episodes counted; past it the count starts over.
const MOST: u32 = 99;

/// Episode `number` in the series' numerals: 壱 to 九, 拾, 拾壱, 弐拾…
pub fn numeral(number: u32) -> String {
    let number = (number.max(1) - 1) % MOST + 1;
    let (tens, ones) = (number / 10, number % 10);
    let mut out = String::new();
    if tens > 1 {
        out.push(DIGITS[tens as usize - 1]);
    }
    if tens > 0 {
        out.push(TEN);
    }
    if ones > 0 {
        out.push(DIGITS[ones as usize - 1]);
    }
    out
}

/// The episode's line: `第 壱 話`, or `E P I S O D E   0 1` in English.
pub fn episode(number: u32, labels: Labels) -> String {
    if labels.english {
        return format!("{}   {}", letter_spaced(EPISODE_ENGLISH), letter_spaced(&format!("{number:02}")));
    }
    letter_spaced(&format!("{}{}{}", EPISODE.0, numeral(number), EPISODE.1))
}

/// Today's title.
#[cfg(not(test))]
fn today() -> usize {
    const DAY: u64 = 86_400;
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    (seconds / DAY) as usize % TITLES.len()
}

/// The tests' title doesn't change with the day.
#[cfg(test)]
fn today() -> usize {
    0
}

/// Draws the card for episode `number`: the episode, then the title, centred.
pub fn draw(canvas: &mut Canvas, number: u32, labels: Labels) {
    let (first, second) = TITLES[today()];
    let lines = [episode(number, labels), String::new(), letter_spaced(first), letter_spaced(second)];
    let top = (canvas.height as i32 - lines.len() as i32) / 2;
    let widest = lines.iter().map(|line| line.width()).max().unwrap_or(0) as i32;
    let left = (canvas.width as i32 - widest) / 2;
    for (at, line) in lines.iter().enumerate() {
        canvas.put(left, top + at as i32, line, hue::bright(), None, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episodes_count_in_the_series_numerals() {
        let numbers = [1, 2, 3, 5, 10, 11, 20, 26, 99, 100].map(numeral);
        assert_eq!(numbers, ["壱", "弐", "参", "伍", "拾", "拾壱", "弐拾", "弐拾六", "九拾九", "壱"]);
        assert_eq!(episode(1, Labels::default()), "第 壱 話");
        assert_eq!(episode(3, Labels { english: true }), "E P I S O D E   0 3");
    }
}
