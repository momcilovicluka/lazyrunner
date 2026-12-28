//! The requests heatmap's cells (#122): how hot a value is, and its shade and colour. The shade alone says it - `░ ▒ ▓
//! █`, denser as it's hotter - so the grid reads in greyscale, by a colour-blind eye and with NO_COLOR (#87); the
//! colour goes from near the background to the theme's own along with it. A cell without requests stays empty.

use lazyrunner_core::run::heatmap::{Cell, Metric};
use ratatui::style::{Color, Style};

use super::heatmap_motion::{developed, fading, flaring, waving};
use super::magi::screens::heatmap as nerv;
use super::seg::{Seg, on, seg, styled};
use super::theme::C;
use super::{Ui, stack};

/// The shades, the coolest first, and the one of a cell none of whose requests failed.
pub const SHADES: [&str; 4] = ["░", "▒", "▓", "█"];
pub const CLEAN: &str = "·";
/// A cell of requests whose time isn't known.
pub const UNKNOWN: &str = "?";
/// From these values on a cell takes the next shade, and from the last on it's as hot as it gets: ms, and percent.
const P95_STEPS: [f64; 4] = [50.0, 200.0, 1000.0, 3000.0];
const ERROR_STEPS: [f64; 4] = [10.0, 25.0, 50.0, 100.0];
/// The coolest cell's colour, from the background (0) to the theme's (1).
const COOLEST: f64 = 0.4;
/// A flare's colour: the theme's red, this much of the way to white.
const FLARE_WHITE: f64 = 0.35;
/// The crosshair's glow on the background, beside the cursor and at the grid's far end.
const CROSS_NEAR: f64 = 0.24;
const CROSS_FAR: f64 = 0.08;
const BLACK: Rgb = (0, 0, 0);
const WHITE: Rgb = (255, 255, 255);

type Rgb = (u8, u8, u8);

/// Where a cell is drawn, and how.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    /// Its row and column, and how many of each there are.
    pub place: (usize, usize),
    pub shape: (usize, usize),
    /// Its row's id and its column's number.
    pub id: (u64, i64),
    pub wide: usize,
    /// The cursor's row and column as drawn.
    pub cursor: (usize, usize),
    /// The most requests in one cell of the grid.
    pub busiest: usize,
}

/// The colour a metric's hottest cell has.
pub fn hue(metric: Metric) -> C {
    match metric {
        Metric::P95 => C::Yellow,
        Metric::Errors => C::Red,
        Metric::Count => C::Cyan,
    }
}

/// How hot a value is, 0 to 1, each quarter a shade: against fixed steps, so a cell's shade never changes because of
/// another's - a count against the busiest cell.
pub fn heat(metric: Metric, value: f64, busiest: usize) -> f64 {
    let steps = match metric {
        Metric::P95 => P95_STEPS,
        Metric::Errors => ERROR_STEPS,
        Metric::Count => [0.25, 0.5, 0.75, 1.0].map(|share| share * busiest.max(1) as f64),
    };
    let at = steps.iter().take(SHADES.len() - 1).filter(|step| value >= **step).count();
    let from = if at == 0 { 0.0 } else { steps[at - 1] };
    (at as f64 + ((value - from) / (steps[at] - from)).clamp(0.0, 1.0)) / SHADES.len() as f64
}

/// The shade of a value that hot.
pub fn shade(metric: Metric, value: f64, heat: f64) -> &'static str {
    if metric == Metric::Errors && value == 0.0 {
        return CLEAN;
    }
    SHADES[((heat * SHADES.len() as f64) as usize).min(SHADES.len() - 1)]
}

fn mix(from: Rgb, to: Rgb, share: f64) -> Rgb {
    let part = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * share.clamp(0.0, 1.0)).round() as u8;
    (part(from.0, to.0), part(from.1, to.1), part(from.2, to.2))
}

fn color((r, g, b): Rgb) -> Color {
    Color::Rgb(r, g, b)
}

/// The theme's background, or what the terminal's likely is.
fn background(ui: &Ui) -> Rgb {
    ui.theme.background().unwrap_or(if ui.theme.light { WHITE } else { BLACK })
}

/// The ramp's colour at `heat`; none when the theme leaves its colours to the terminal.
pub fn ramp(ui: &Ui, metric: Metric, heat: f64) -> Option<Rgb> {
    let hottest = ui.theme.rgb(hue(metric))?;
    let coolest = nerv::coolest(ui).unwrap_or(COOLEST);
    Some(mix(background(ui), hottest, coolest + (1.0 - coolest) * heat))
}

/// A cell of the legend: a shade in its colour.
pub fn sample(ui: &Ui, metric: Metric, level: usize) -> Seg {
    let heat = (level as f64 + 0.5) / SHADES.len() as f64;
    let shade = nerv::weight(ui, SHADES[level]);
    match ramp(ui, metric, heat) {
        Some(rgb) => styled(shade, Style::new().fg(color(rgb))),
        None => seg(shade, hue(metric)),
    }
}

/// The filling column's edge, `glow` of the way lit.
pub fn edge(ui: &Ui, metric: Metric, glow: Option<f64>) -> Seg {
    const EDGE: &str = "▏";
    const FAINT: f64 = 0.15;
    const LIT: f64 = 0.45;
    match (glow, ui.theme.rgb(hue(metric))) {
        (Some(glow), Some(lit)) => {
            styled(EDGE, Style::new().fg(color(mix(background(ui), lit, FAINT + (LIT - FAINT) * glow))))
        }
        _ => seg(" ", C::DarkGray),
    }
}

/// The crosshair's glow under a cell on the cursor's row or column.
fn cross(ui: &Ui, spot: &Spot) -> Option<Rgb> {
    if !stack::moving(ui) || (spot.place.0 != spot.cursor.0 && spot.place.1 != spot.cursor.1) {
        return None;
    }
    let share = |far: usize, of: usize| far as f64 / of.max(1) as f64;
    let far = share(spot.place.0.abs_diff(spot.cursor.0), spot.shape.0)
        + share(spot.place.1.abs_diff(spot.cursor.1), spot.shape.1);
    Some(mix(background(ui), ui.theme.rgb(C::Cyan)?, CROSS_NEAR + (CROSS_FAR - CROSS_NEAR) * far.min(1.0)))
}

/// One cell of the grid as it's drawn now.
pub fn cell(ui: &Ui, spot: &Spot, metric: Metric, found: Option<&Cell>) -> Seg {
    let under = cross(ui, spot);
    let (glyph, over, plain) = match found {
        Some(cell) => look(ui, spot, metric, cell),
        None => (" ", None, C::Gray),
    };
    let text = nerv::text(ui, glyph, spot.wide);
    if spot.place == spot.cursor {
        return on(text, C::FocusText, C::FocusBack);
    }
    if over.is_none() && under.is_none() {
        return seg(text, plain);
    }
    let mut style = over.map_or_else(|| ui.theme.style(plain, None), |over| Style::new().fg(color(over)));
    if let Some(under) = under {
        style = style.bg(color(under));
    }
    styled(text, style)
}

/// A cell's shade and colour, as far as it has developed, faded in, flared or changed; and its plain colour, for a
/// theme that leaves its colours to the terminal.
fn look(ui: &Ui, spot: &Spot, metric: Metric, cell: &Cell) -> (&'static str, Option<Rgb>, C) {
    let shown = |metric: Metric| {
        let Some(value) = cell.value(metric) else { return (UNKNOWN, None, 0.0) };
        let heat = heat(metric, value, spot.busiest);
        (shade(metric, value, heat), ramp(ui, metric, heat), heat)
    };
    let (mut glyph, mut rgb, heat) = shown(metric);
    let mut plain = hue(metric);
    if let Some((before, share)) = waving(ui, spot.place, spot.shape) {
        let (old, from, _) = shown(before);
        if share < 0.5 {
            (glyph, plain) = (old, hue(before));
        }
        rgb = from.zip(rgb).map(|(from, to)| mix(from, to, share));
    }
    if glyph == CLEAN || glyph == UNKNOWN {
        (rgb, plain) = (None, C::DarkGray);
    }
    let developed = developed(ui, spot.id, heat);
    if developed == 0.0 {
        return (" ", None, plain);
    }
    let faded = fading(ui, spot.id).unwrap_or(1.0).min(developed);
    rgb = rgb.map(|rgb| mix(background(ui), rgb, faded));
    if let Some(settled) = flaring(ui, spot.id) {
        let bright = ui.theme.rgb(C::Red).map(|red| mix(red, WHITE, FLARE_WHITE));
        rgb = bright.map(|bright| mix(bright, rgb.unwrap_or(bright), settled));
        if rgb.is_none() {
            plain = C::Red;
        }
    }
    (glyph, rgb, plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_step_takes_the_next_shade() {
        let of = |metric, value| shade(metric, value, heat(metric, value, 8));
        let p95 = [0.0, 49.0, 50.0, 199.0, 200.0, 999.0, 1000.0, 60_000.0].map(|value| of(Metric::P95, value));
        assert_eq!(p95, ["░", "░", "▒", "▒", "▓", "▓", "█", "█"]);
        let errors = [0.0, 5.0, 10.0, 25.0, 50.0, 100.0].map(|value| of(Metric::Errors, value));
        assert_eq!(errors, ["·", "░", "▒", "▓", "█", "█"], "a cell without a failure isn't shaded");
        let counts = [1.0, 2.0, 4.0, 6.0, 8.0].map(|value| of(Metric::Count, value));
        assert_eq!(counts, ["░", "▒", "▓", "█", "█"], "against the busiest cell");
    }

    #[test]
    fn a_hotter_value_is_never_cooler() {
        for metric in Metric::ALL {
            let heats: Vec<f64> = (0..5000).map(|value| heat(metric, f64::from(value), 700)).collect();
            assert!(heats.is_sorted(), "{metric:?}");
            assert!(heats.iter().all(|heat| (0.0..=1.0).contains(heat)), "{metric:?}");
        }
    }
}
