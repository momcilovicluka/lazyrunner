//! NERV mode: what MAGI leaves on the rest of lazyrunner. It turns on with MAGI and outlives its screens - leaving them
//! by their own keys or `q` keeps it - until MAGI is turned off on one of them (`Esc` on screen A, `Alt+3` on either);
//! `Alt+3` where MAGI can show brings it back. Meanwhile the columns and the panel wear NERV's look over the theme -
//! orange borders, spaced headers with a Japanese subtitle, hazard stripes round the focused title, mint for good and
//! red for bad - the apps say their power as EVA units ([`eva`](super::eva)), a build reads as an activation in the
//! log and the status line, and the status line carries a small `MAGI` mark. No background is ever painted, and it's
//! forgotten when lazyrunner ends.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use ratatui::style::{Color, Modifier, Style};
use unicode_width::UnicodeWidthStr;

use super::super::seg::{Seg, seg, styled};
use super::super::theme::{C, Theme};
use super::super::{Ui, theme};
use super::canvas::{AMBER, MINT, MINT_DIM, ORANGE, ORANGE_DIM, RED, Rgb};
use super::labels::{Labels, MAGI};
use super::letter_spaced;
use super::poly::{ACROSS, RISING};

/// The panels' headers, and their subtitles.
pub const APPS: (&str, &str) = ("APPS", "機体");
pub const LOGS: (&str, &str) = ("LOGS", "記録");
/// The colours NERV mode lays over the theme's: focus orange, good mint, bad red, busy amber.
const DARK_RED: Rgb = (0x8A, 0x1A, 0x1F);
const OVER: [(C, Rgb); 6] = [
    (C::FocusBorder, ORANGE),
    (C::Green, MINT),
    (C::DarkGreen, MINT_DIM),
    (C::Red, RED),
    (C::DarkRed, DARK_RED),
    (C::Yellow, AMBER),
];
/// How long the status line keeps a build's end.
const SAID_FOR: Duration = Duration::from_secs(8);

/// NERV mode's state, for the session.
#[derive(Clone, Debug, Default)]
pub struct Nerv {
    pub on: bool,
    builds: Builds,
    /// The theme NERV's look was laid over last, and the look.
    dressed: Option<(String, Theme)>,
    /// When each app was first seen down, for an INTERNAL clock no crash says the start of.
    pub down: HashMap<String, Instant>,
}

/// The builds as the log has told them: the job announced, whether it said ACTIVATION, the last end told, and what
/// the status line says since when.
#[derive(Clone, Debug, Default)]
struct Builds {
    announced: Option<u64>,
    activated: bool,
    ended: Option<u64>,
    said: Option<(Phase, Instant)>,
}

/// A build's stages, as an EVA's activation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Connected,
    Activation,
    Contact,
    Failed,
}

impl Phase {
    /// What the log and the status line say.
    pub fn words(self, labels: Labels) -> &'static str {
        match (self, labels.english) {
            (Self::Connected, false) => "主電源接続 · MAIN POWER CONNECTED",
            (Self::Connected, true) => "MAIN POWER CONNECTED",
            (Self::Activation, false) => "起動 · ACTIVATION",
            (Self::Activation, true) => "ACTIVATION",
            (Self::Contact, false) => "接続完了 · CONTACT",
            (Self::Contact, true) => "CONTACT",
            (Self::Failed, false) => "起動失敗 · ACTIVATION FAILED",
            (Self::Failed, true) => "ACTIVATION FAILED",
        }
    }

    fn hue(self) -> Hue {
        match self {
            Self::Connected | Self::Activation => Hue::Yellow,
            Self::Contact => Hue::Green,
            Self::Failed => Hue::Red,
        }
    }

    fn color(self) -> C {
        match self {
            Self::Connected | Self::Activation => C::Yellow,
            Self::Contact => C::Green,
            Self::Failed => C::Red,
        }
    }
}

/// Whether the screens outside MAGI wear NERV's look now.
pub fn is_on(ui: &Ui) -> bool {
    ui.magi.nerv.on && super::showing(ui).is_none()
}

/// Turns it on (with MAGI), the builds under way and over already not told again.
pub fn wake(ui: &mut Ui, controller: &Controller) {
    let nerv = &mut ui.magi.nerv;
    if nerv.on {
        return;
    }
    nerv.on = true;
    nerv.builds = Builds {
        announced: controller.building.as_ref().map(|job| job.id),
        ended: controller.last_build_end.map(|(id, _)| id),
        ..Builds::default()
    };
}

/// Turns it off (MAGI turned off on its screen): the theme as it was, nothing kept.
pub fn sleep(ui: &mut Ui) {
    ui.magi.nerv = Nerv::default();
}

/// Each tick: a build's start, its first project compiled and its end, told in the log as an activation.
pub fn tick(ui: &mut Ui, controller: &mut Controller) {
    if !ui.magi.nerv.on {
        return;
    }
    let labels = ui.magi.labels.unwrap_or_default();
    let now = ui.now;
    let builds = &mut ui.magi.nerv.builds;
    let mut told = Vec::new();
    if let Some(job) = &controller.building {
        let name = controller.app(&job.key).map(|app| app.name.clone()).unwrap_or_default();
        if builds.announced != Some(job.id) {
            (builds.announced, builds.activated) = (Some(job.id), false);
            told.push((Phase::Connected, name.clone()));
        }
        if job.done > 0 && !builds.activated {
            builds.activated = true;
            told.push((Phase::Activation, name));
        }
    }
    if let Some((id, built)) = controller.last_build_end
        && builds.ended != Some(id)
    {
        builds.ended = Some(id);
        told.push((if built { Phase::Contact } else { Phase::Failed }, String::new()));
    }
    for (phase, name) in told {
        builds.said = Some((phase, now));
        let named = if name.is_empty() { String::new() } else { format!(" · {name}") };
        controller.add_log(format!("{}{named}", phase.words(labels)), phase.hue());
    }
}

/// What the status line says of the builds: the one under way's stage, else for a while how the last one ended.
pub fn build_label(ui: &Ui, controller: &Controller) -> Option<Seg> {
    if !is_on(ui) {
        return None;
    }
    let labels = ui.magi.labels.unwrap_or_default();
    let phase = match &controller.building {
        Some(job) if job.done > 0 => Phase::Activation,
        Some(_) => Phase::Connected,
        None => ui.magi.nerv.builds.said.filter(|(_, at)| ui.now.saturating_duration_since(*at) < SAID_FOR)?.0,
    };
    Some(seg(format!("  {}", phase.words(labels)), phase.color()))
}

/// A style of NERV's own in `color` - none with NO_COLOR, where only the boldness shows.
pub fn style(ui: &Ui, color: Rgb, bold: bool) -> Style {
    let style = if bold { Style::new().add_modifier(Modifier::BOLD) } else { Style::new() };
    if ui.theme.name == Theme::no_color().name || theme::no_color() {
        return style;
    }
    let (r, g, b) = color;
    style.fg(Color::Rgb(r, g, b))
}

/// The status line's mark that NERV mode is on, and the cells it takes.
pub fn mark(ui: &Ui) -> Option<Seg> {
    is_on(ui).then(|| styled(format!(" {MAGI} "), style(ui, ORANGE, true)))
}

/// A panel's header across `cells`: a dim orange rule with the name spaced out and its subtitle.
pub fn header(ui: &Ui, (name, subtitle): (&str, &str), cells: usize) -> Vec<Seg> {
    let labels = ui.magi.labels.unwrap_or_default();
    let subtitle = if labels.english { String::new() } else { format!("  {subtitle}") };
    let lead = format!("{ACROSS} ");
    let title = format!("{}{subtitle} ", letter_spaced(name));
    let rest = cells.saturating_sub(lead.width() + title.width());
    vec![
        styled(lead, style(ui, ORANGE_DIM, false)),
        styled(title, style(ui, ORANGE, true)),
        styled(ACROSS.to_string().repeat(rest), style(ui, ORANGE_DIM, false)),
    ]
}

/// A row of hazard stripe `cells` wide over the focused pane's title, else blank.
pub fn stripe(ui: &Ui, cells: usize, focused: bool) -> Vec<Seg> {
    if !focused {
        return vec![seg(" ".repeat(cells), C::Gray)];
    }
    vec![styled(RISING.to_string().repeat(cells), style(ui, ORANGE, false))]
}

/// The border beside a pane that isn't focused: dim orange.
pub fn border(ui: &Ui, text: &str) -> Seg {
    styled(text, style(ui, ORANGE_DIM, false))
}

/// Lays NERV's look over the theme while it's on and MAGI doesn't show (none with NO_COLOR), and gives the theme it
/// was to put back.
pub fn dress(ui: &mut Ui) -> Option<Theme> {
    if !is_on(ui) || ui.theme.name == Theme::no_color().name || theme::no_color() {
        return None;
    }
    let look = match ui.magi.nerv.dressed.take() {
        Some((known, look)) if known == worn(&ui.theme) => look,
        _ => ui.theme.recoloured(&OVER),
    };
    Some(std::mem::replace(&mut ui.theme, look))
}

/// Puts the theme back after a frame in NERV's look, the look kept for the next.
pub fn undress(ui: &mut Ui, theme: Option<Theme>) {
    if let Some(theme) = theme {
        let look = std::mem::replace(&mut ui.theme, theme);
        ui.magi.nerv.dressed = Some((worn(&ui.theme), look));
    }
}

/// What tells one theme from another for the look laid over it.
fn worn(theme: &Theme) -> String {
    format!("{}:{}", theme.id, theme.name)
}
