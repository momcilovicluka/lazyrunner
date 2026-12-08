//! A dive into the network, turned on and off by a word typed whole in the palette: the stack map as a green
//! wireframe - the links with calls bright, the quiet ones dark - with the packets the calls make travelling them.
//! Failures, warnings, the packets and the picked box keep their own colours.

use lazyrunner_core::run::Controller;

use super::graph::Map;
use super::seg::{Seg, seg};
use super::theme::C;
use super::{Overlay, Ui};

/// The word that turns it on or off, and what the palette calls it.
pub const WORD: &str = "dive";
pub const NAME: &str = "Network dive";
const HEADING: &str = "  ⌁ NETWORK DIVE";

/// Turns it on (opening the stack map) or off.
pub fn toggle(ui: &mut Ui, controller: &mut Controller) {
    ui.dive = !ui.dive;
    if ui.dive && !matches!(ui.overlay, Some(Overlay::Stack { .. })) {
        super::stack::open(ui, controller);
    }
}

/// The stack map as a wireframe, while diving.
pub fn dress(ui: &Ui, map: &mut Map) {
    if ui.dive {
        map.recolor(wire);
    }
}

/// A colour in the wireframe: what warns or is picked as it was, what's quiet dark green, the rest green.
fn wire(color: C) -> C {
    match color {
        C::Red | C::Yellow | C::Magenta | C::White | C::FocusBorder | C::FocusText | C::FocusBack => color,
        C::DarkGray | C::DarkGreen | C::DarkCyan | C::DarkMagenta | C::DarkBlue => C::DarkGreen,
        _ => C::Green,
    }
}

/// The map's heading while diving.
pub fn heading(ui: &Ui) -> Option<Seg> {
    ui.dive.then(|| seg(HEADING, C::Green))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wireframe_keeps_what_warns() {
        assert_eq!(wire(C::Cyan), C::Green, "a link with calls");
        assert_eq!(wire(C::DarkGray), C::DarkGreen, "a quiet one");
        assert_eq!(wire(C::Red), C::Red, "a failure");
        assert_eq!(wire(C::White), C::White, "a packet");
    }
}
