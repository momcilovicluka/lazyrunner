//! The settings editor in NERV mode as the operational parameters: 作戦 · OPERATIONAL PARAMETERS in the header where
//! it fits, the sections plated in capitals, a switch 有効 ENABLED or 無効 DISABLED.

use super::super::super::Ui;
use super::super::super::seg::{Seg, styled};
use super::super::canvas::hue;
use super::super::nerv;
use super::{labels, pair, plate};

const PARAMETERS: (&str, &str) = ("作戦", "OPERATIONAL PARAMETERS");
const ENABLED: (&str, &str) = ("有効", "ENABLED");
const DISABLED: (&str, &str) = ("無効", "DISABLED");

/// The header's heading, in NERV mode.
pub fn heading(ui: &Ui) -> Option<Seg> {
    let labels = labels(ui)?;
    Some(styled(format!(" {} ", pair(labels, PARAMETERS)), nerv::style(ui, hue::accent(), true)))
}

/// A section in the tree, plated in capitals, in NERV mode.
pub fn section(ui: &Ui, marker: &str, name: &str, picked: bool) -> Option<Seg> {
    labels(ui)?;
    let color = if picked { hue::accent() } else { hue::accent_dim() };
    Some(styled(format!(" {marker}{}", name.to_uppercase()), nerv::style(ui, color, picked)))
}

/// What a switch says, in NERV mode.
pub fn switch(ui: &Ui, on: bool) -> Option<Seg> {
    let labels = labels(ui)?;
    let (words, color) = if on { (ENABLED, hue::good()) } else { (DISABLED, hue::calm_dim()) };
    Some(styled(format!(" {}", plate(labels, words)), nerv::style(ui, color, on)))
}
