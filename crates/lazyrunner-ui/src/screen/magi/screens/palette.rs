//! The command palette (`:`) in NERV mode: a SOUND ONLY monolith - a tall double-line frame, its title letter-spaced
//! in red with a small 01 in the corner. The prompt, the results and their keys are the palette's own.

use super::super::super::Ui;
use super::super::super::overlays::Frame;
use super::super::super::seg::styled;
use super::super::canvas::hue;
use super::super::{letter_spaced, nerv};
use super::labels;

const TITLE: &str = "SOUND ONLY";
const BADGE: &str = "01";
const CORNERS: [&str; 4] = ["╔", "╗", "╚", "╝"];
const LEVEL: &str = "═";
const SIDE: &str = "║";

/// The monolith's title, letter-spaced; none outside NERV mode.
pub fn title(ui: &Ui) -> Option<String> {
    labels(ui).map(|_| letter_spaced(TITLE))
}

/// The monolith's frame; none outside NERV mode.
pub fn frame(ui: &Ui) -> Option<Frame> {
    labels(ui)?;
    Some(Frame {
        corners: CORNERS,
        level: LEVEL,
        side: SIDE,
        ink: styled("", nerv::style(ui, hue::accent_dim(), false)),
        title: styled("", nerv::style(ui, hue::bad(), true)),
        badge: BADGE.into(),
    })
}
