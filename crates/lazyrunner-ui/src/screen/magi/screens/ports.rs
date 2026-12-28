//! The ports (`P`) in NERV mode, as 港湾管制 · PORTS: the occupancy strip a honeycomb, a hex a port in the table's
//! order, side by side so it reads as the table does - its number in it, its state's mark under that - mint while free,
//! orange while its own app holds it, red while something else does, dim and crossed `╳` where Windows reserved it;
//! filling left to right as the view opens, a hex flashing as its port changes; and while one is in the way the header
//! says 港湾封鎖 BLOCKADE.

use lazyrunner_core::run::ports::Holding;
use ratatui::style::Style;
use unicode_width::UnicodeWidthStr;

use super::super::super::Ui;
use super::super::super::seg::{Seg, seg, styled};
use super::super::super::theme::C;
use super::super::canvas::hue;
use super::super::nerv;
use super::{labels, plate};

const BLOCKADE: (&str, &str) = ("港湾封鎖", "BLOCKADE");
/// A hex: its cells across and inside, its rows top to bottom.
const HEX: usize = 8;
const INSIDE: usize = 6;
const TOP: &str = " ╱────╲ ";
const BOTTOM: &str = " ╲────╱ ";
const SIDES: [(&str, &str); 2] = [("╱", "╲"), ("╲", "╱")];
const CROSSED: &str = " ╳";
/// The cells before the first hex, and what says how many more there are.
const LEFT: usize = 1;
const MORE: usize = 8;
const ABOUT: &str = "  a hex per port, in the table's order";
/// The honeycomb shows from this many rows; else the strip.
const FROM_ROWS: usize = 20;

/// A port as a hex: its number, its state's mark, how it's held, and whether it flashes now.
pub struct Cell<'a> {
    pub port: u16,
    pub mark: &'a str,
    pub holding: Holding,
    pub flash: bool,
}

/// `text` in the middle of a hex's inside.
fn centred(text: &str) -> String {
    let room = INSIDE.saturating_sub(text.width());
    format!("{}{text}{}", " ".repeat(room / 2), " ".repeat(room - room / 2))
}

/// A hex's ink by how its port is held.
fn ink(ui: &Ui, cell: &Cell) -> Style {
    let color = match cell.holding {
        _ if cell.flash => hue::bright(),
        Holding::Free => hue::pale(),
        Holding::Own => hue::accent(),
        Holding::Other => hue::bad(),
        Holding::Reserved => hue::accent_dim(),
    };
    nerv::style(ui, color, false)
}

/// The honeycomb `cells` wide with the first `arrived` of `ports` in it (they come in as the view opens), on a screen
/// `rows` high: none outside NERV mode or without room.
pub fn honeycomb(ui: &Ui, ports: &[Cell], arrived: usize, (cells, rows): (usize, usize)) -> Option<Vec<Vec<Seg>>> {
    labels(ui).filter(|_| rows >= FROM_ROWS)?;
    let fit = cells.saturating_sub(LEFT) / HEX;
    let shown = if ports.len() > fit { fit.saturating_sub(MORE.div_ceil(HEX)) } else { ports.len() };
    let mut out: Vec<Vec<Seg>> = vec![vec![seg(" ".repeat(LEFT), C::Gray)]; 4];
    for cell in ports.iter().take(shown.min(arrived)) {
        let style = ink(ui, cell);
        let mark = if cell.holding == Holding::Reserved { format!("{}{CROSSED}", cell.mark) } else { cell.mark.into() };
        out[0].push(styled(TOP, style));
        for (row, (text, (left, right))) in [cell.port.to_string(), mark].iter().zip(SIDES).enumerate() {
            out[row + 1].push(styled(format!("{left}{}{right}", centred(text)), style));
        }
        out[3].push(styled(BOTTOM, style));
    }
    if ports.len() > shown && arrived >= shown {
        out[1].push(seg(format!(" … +{}", ports.len() - shown), C::DarkGray));
    }
    out[2].push(seg(ABOUT, C::DarkGray));
    Some(out)
}

/// The header's word while a port is in the way, in NERV mode.
pub fn blockade(ui: &Ui, conflicts: usize) -> Option<Seg> {
    let labels = labels(ui).filter(|_| conflicts > 0)?;
    Some(styled(format!("  {}", plate(labels, BLOCKADE)), nerv::style(ui, hue::bad(), true)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_sits_in_the_middle_of_its_hex() {
        assert_eq!(centred("5001"), " 5001 ");
        assert_eq!(centred("47201"), "47201 ");
        assert_eq!(centred("●"), "  ●   ");
        assert_eq!(TOP.width(), HEX);
        assert_eq!(format!("╱{}╲", centred("5001")).width(), HEX);
    }
}
