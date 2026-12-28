//! Digits drawn with box lines, three rows of three cells each: the drift meter's tubes ([`divergence`]
//! (super::divergence)) and NERV mode's big clock.

/// The rows a digit takes, and how many digits there are.
pub const ROWS: usize = 3;
pub const COUNT: usize = 10;
/// 0 to 9.
const DIGITS: [[&str; ROWS]; COUNT] = [
    ["┌─┐", "│ │", "└─┘"],
    ["  ╷", "  │", "  ╵"],
    ["╶─┐", "┌─┘", "└─╴"],
    ["╶─┐", "╶─┤", "╶─┘"],
    ["╷ ╷", "└─┤", "  ╵"],
    ["┌─╴", "└─┐", "╶─┘"],
    ["┌─╴", "├─┐", "└─┘"],
    ["╶─┐", "  │", "  ╵"],
    ["┌─┐", "├─┤", "└─┘"],
    ["┌─┐", "└─┤", "╶─┘"],
];
pub const POINT: [&str; ROWS] = [" ", " ", "•"];
const COLON: [&str; ROWS] = ["•", " ", "•"];
/// Between two digits.
const GAP: &str = " ";

/// A digit's rows; past 9, its last figure's.
pub fn digit(digit: usize) -> [&'static str; ROWS] {
    DIGITS[digit % COUNT]
}

/// A clock's face (`02:05`) in rows, a cell between its digits.
pub fn face(clock: &str) -> [String; ROWS] {
    let glyphs: Vec<[&str; ROWS]> =
        clock.chars().map(|c| c.to_digit(10).map_or(COLON, |figure| digit(figure as usize))).collect();
    std::array::from_fn(|row| glyphs.iter().map(|glyph| glyph[row]).collect::<Vec<_>>().join(GAP))
}

#[cfg(test)]
mod tests {
    use unicode_width::UnicodeWidthStr;

    use super::*;

    #[test]
    fn every_digit_is_three_cells_wide() {
        assert!(DIGITS.iter().flatten().all(|row| row.width() == 3));
    }

    #[test]
    fn a_clock_s_face_lines_up_with_its_colon_between() {
        assert_eq!(face("02:17"), ["┌─┐ ╶─┐ •   ╷ ╶─┐", "│ │ ┌─┘     │   │", "└─┘ └─╴ •   ╵   ╵"]);
        assert!(face("1:02:05").iter().all(|row| row.width() == 5 * 3 + 2 + 6));
    }
}
