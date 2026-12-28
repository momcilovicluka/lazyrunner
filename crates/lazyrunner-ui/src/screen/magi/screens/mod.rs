//! The screens outside MAGI as NERV has them, while NERV mode is on: the requests as harmonics ([`requests`]), the
//! problems as a contamination alert ([`problems`]), the stack map as an operation map ([`map`]), the health as life
//! support ([`health`]), the migrations as TERMINAL DOGMA ([`migrations`]), the durations as operation time
//! ([`durations`]), the ports as a honeycomb ([`ports`]), the timeline as a forecast ([`timeline`]), a crash as a lost
//! signal ([`crashes`]), the background jobs' next run on the big clock ([`jobs`]), the database as the data banks
//! ([`database`]), the audit as an Angel scan ([`audit`]), the faults as an experiment ([`faults`]), the events as an
//! intercept ([`events`]), lint as a wall of slabs ([`lint`]), the code map as a schematic ([`code`]) a change spreads
//! over ([`code_spread`]), the flame chart as a heat analysis ([`flame`]), the heat map as a load field ([`heatmap`]),
//! the endpoints compared as a phase plot ([`phase`]), one request or a suite with its plate ([`phase_pair`]), each
//! endpoint held against its own median ([`drift`]), a burst as an output test ([`burst`]) and the palette as a SOUND
//! ONLY monolith ([`palette`]); a screen change switches feeds ([`feed`]). They only add - a title, a band, plates, a
//! frame - and every figure, row and key stays.

pub mod audit;
pub mod burst;
pub mod burst_chart;
pub mod clock;
pub mod code;
pub mod code_spread;
pub mod crashes;
pub mod database;
pub mod drift;
pub mod durations;
pub mod events;
pub mod faults;
pub mod flame;
pub mod health;
pub mod health_runtime;
pub mod heatmap;
pub mod jobs;
pub mod lint;
pub mod map;
pub mod migrations;
pub mod palette;
pub mod phase;
pub mod phase_pair;
mod phase_plot;
pub mod plugs;
pub mod ports;
pub mod problems;
pub mod recorder;
pub mod requests;
pub mod settings;
pub mod timeline;

use lazyrunner_core::run::Controller;
use unicode_width::UnicodeWidthStr;

use super::super::screens::Screen;
use super::super::seg::{Seg, seg, styled};
use super::super::theme::C;
use super::super::{Overlay, Ui};
use super::canvas::hue;
use super::labels::Labels;
use super::nerv;

/// The screens' names in the bar.
const REQUESTS: (&str, &str) = ("通信記録", "REQUESTS");
const LOAD_FIELD: (&str, &str) = ("負荷分布", "LOAD FIELD");
const PROBLEMS: (&str, &str) = ("汚染警報", "PROBLEMS");
const MAP: (&str, &str) = ("作戦行動予想図", "OPERATION MAP");
const HEALTH: (&str, &str) = ("生命維持", "LIFE SUPPORT");
const DATABASE: (&str, &str) = ("記憶装置", "DATABASE");
const AUDIT: (&str, &str) = ("使徒識別", "AUDIT");
const CODE: (&str, &str) = ("系統図", "CODE MAP");
const FLAME: (&str, &str) = ("熱源分析", "FLAME");
const DURATIONS: (&str, &str) = ("活動時間", "DURATIONS");
const EVENTS: (&str, &str) = ("傍受記録", "INTERCEPT");
const LINT: (&str, &str) = ("構文検査", "LINT");
const PORTS: (&str, &str) = ("港湾管制", "PORTS");
const TIMELINE: (&str, &str) = ("予想図", "TIMELINE");
/// A level bar, the gap the SAFETY LINE leaves between bars, and its words.
const LEVEL_BAR: &str = "┃";
const SAFETY_GAP: &str = "╌";
const SAFETY_LINE: &str = " SAFETY LINE";
/// A screen change in NERV mode: the scanline and the glow it trails.
const SCANLINE: &str = "━";
const GLOW: &str = "─";
/// The migrations' name, the same in either language.
const MIGRATIONS: &str = "TERMINAL DOGMA · MIGRATIONS";

/// The decoration while NERV mode is on, else none.
pub fn labels(ui: &Ui) -> Option<Labels> {
    nerv::is_on(ui).then(|| ui.magi.labels.unwrap_or_default())
}

/// `japanese · ENGLISH`, or the English alone.
pub fn pair(labels: Labels, (japanese, english): (&str, &str)) -> String {
    if labels.english { english.into() } else { format!("{japanese} · {english}") }
}

/// A plate's words: `japanese ENGLISH`, or the English alone.
pub fn plate(labels: Labels, (japanese, english): (&str, &str)) -> String {
    if labels.english { english.into() } else { format!("{japanese} {english}") }
}

/// `words` in a `╔═╗` plate `inner` cells wide, in `color` (bold): cut to fit, padded to the right edge.
pub fn plate_box(ui: &Ui, words: &str, color: super::canvas::Rgb, inner: usize) -> Vec<Vec<Seg>> {
    plate_lines(ui, &[words], color, inner)
}

/// Lines of words in a `╔═╗` plate `inner` cells wide, in `color` (bold): each cut to fit, padded to the right edge.
pub fn plate_lines(ui: &Ui, lines: &[impl AsRef<str>], color: super::canvas::Rgb, inner: usize) -> Vec<Vec<Seg>> {
    let ink = nerv::style(ui, color, true);
    let wide = inner.saturating_sub(2);
    let mut plate = vec![vec![styled(format!("╔{}╗", "═".repeat(wide)), ink)]];
    for words in lines {
        let words = super::cut(words.as_ref(), wide);
        let pad = wide.saturating_sub(words.width());
        plate.push(vec![styled("║", ink), styled(words, ink), seg(" ".repeat(pad), C::Gray), styled("║", ink)]);
    }
    plate.push(vec![styled(format!("╚{}╝", "═".repeat(wide)), ink)]);
    plate
}

/// Level bars, one for each of `shares`, `rows` high and each row `step` of a share, the `╌` SAFETY LINE on the row
/// that reaches `safe` and a bar past it red; the first bar `lead` cells in, each `every` cells after the last.
pub fn level_bars(ui: &Ui, shares: &[f64], scale: (usize, f64, f64), (lead, every): (usize, usize)) -> Vec<Vec<Seg>> {
    let bars: Vec<(f64, usize)> = shares.iter().map(|&share| (share, every)).collect();
    spaced_bars(ui, &bars, scale, lead)
}

/// [`level_bars`], each with the cells it takes: the bar, and the gap to the next.
pub fn spaced_bars(
    ui: &Ui,
    bars: &[(f64, usize)],
    (rows, step, safe): (usize, f64, f64),
    lead: usize,
) -> Vec<Vec<Seg>> {
    let ink = |share: f64| nerv::style(ui, if share > safe { hue::bad() } else { hue::good() }, false);
    let dim = nerv::style(ui, hue::accent_dim(), false);
    let line = |row: usize| {
        let reach = row as f64 * step;
        let safety = (reach - safe).abs() < f64::EPSILON;
        let gap = if safety { SAFETY_GAP } else { " " };
        let bars = bars.iter().flat_map(|&(share, every)| {
            let bar = if share >= reach { styled(LEVEL_BAR, ink(share)) } else { styled(gap, dim) };
            [bar, styled(gap.repeat(every.saturating_sub(1)), dim)]
        });
        let words = safety.then(|| styled(SAFETY_LINE, dim));
        std::iter::once(styled(format!(" {}", gap.repeat(lead.saturating_sub(1))), dim))
            .chain(bars)
            .chain(words)
            .collect()
    };
    (1..=rows).rev().map(line).collect()
}

/// A screen change in NERV mode, `t` of the way (0 to 1): a feed switching - the new screen drawn down to a scanline
/// sweeping top to bottom, a fainter line glowing behind it, nothing under it yet.
pub fn feed(ui: &Ui, body: Vec<Vec<Seg>>, t: f64, cells: usize) -> Vec<Vec<Seg>> {
    let line = (t.clamp(0.0, 1.0) * body.len() as f64) as usize;
    let rule = |glyph: &str, color, bold| vec![styled(glyph.repeat(cells), nerv::style(ui, color, bold))];
    body.into_iter()
        .enumerate()
        .map(|(row, drawn)| match row {
            _ if row == line => rule(SCANLINE, hue::bright(), true),
            _ if row + 1 == line => rule(GLOW, hue::accent(), false),
            _ if row < line => drawn,
            _ => Vec::new(),
        })
        .collect()
}

/// The open screen's name in the bar in NERV mode, for the screens that have one.
pub fn title(ui: &Ui, screen: Screen) -> Option<String> {
    let labels = labels(ui)?;
    let name = match (screen, &ui.overlay) {
        (Screen::Requests, _) if super::super::heatmap::is_open(ui) => LOAD_FIELD,
        (Screen::Requests, _) => REQUESTS,
        (Screen::Problems, _) => PROBLEMS,
        (Screen::Stack, Some(Overlay::Stack { .. })) => MAP,
        (Screen::Stack, Some(Overlay::Health { .. })) => HEALTH,
        (Screen::Stack, Some(Overlay::Code(_))) => CODE,
        (Screen::Stack, Some(Overlay::Flame(_))) => FLAME,
        (Screen::Durations, _) => DURATIONS,
        (Screen::Events, _) => EVENTS,
        (Screen::Lint, _) => LINT,
        (Screen::Ports, _) => PORTS,
        (Screen::Timeline, _) => TIMELINE,
        (Screen::Database, _) => DATABASE,
        (Screen::Audit, _) => AUDIT,
        (Screen::Migrations, _) => return Some(MIGRATIONS.into()),
        _ => return None,
    };
    Some(pair(labels, name))
}

/// Whether a NERV screen moves this frame: the harmonics running, the BORDER LINE marching, a lost signal's static,
/// a recorder's dot breathing.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    requests::moving(ui, controller)
        || problems::moving(ui)
        || crashes::moving(ui)
        || flame::moving(ui, controller)
        || durations::moving(ui, controller)
        || recorder::moving(ui, controller)
        || events::moving(ui)
        || lint::moving(ui)
}
