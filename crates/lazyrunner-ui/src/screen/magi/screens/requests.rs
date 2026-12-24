//! The requests (`H`) in NERV mode: a 高調波 · HARMONICS band over the table - a braille lane for each app that logs
//! requests, its wave as tall as its last minute was busy, jagged as its 5xx rose, flat while it's quiet, a bright
//! crest running along it for each request it serves (red for a 5xx) and NORMAL or 異常 · ABNORMAL at its end - a plate
//! at the end of a failing or slow request's row, and the picked request's line in a `╔═╗` strip.

use std::f64::consts::TAU;
use std::time::Duration;

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::requests::Request;
use unicode_width::UnicodeWidthStr;

use super::super::super::requests::Tab;
use super::super::super::seg::{Seg, pad, seg, styled};
use super::super::super::theme::C;
use super::super::super::{Overlay, Ui, stack};
use super::super::canvas::{Rgb, hue, mix};
use super::super::labels::Labels;
use super::super::nerv;
use super::super::sync::{DOTS, noise, traced};
use super::{labels, pair, plate};

const TITLE: (&str, &str) = ("高調波", "HARMONICS");
const NORMAL: &str = "NORMAL";
const ABNORMAL: (&str, &str) = ("異常", "ABNORMAL");
const DANGER: (&str, &str) = ("危険", "DANGER");
const DELAY: (&str, &str) = ("遅延", "DELAY");
const RESPONSE: &str = "ABNORMAL RESPONSE";
/// The last stretch a lane's wave tells.
const WINDOW: Duration = Duration::from_secs(60);
/// A lane is two rows from this many rows on, one from the fewer, and the band is gone below; this many lanes at most.
const TALL_FROM: usize = 22;
const SHORT_FROM: usize = 16;
const LANES_MOST: usize = 4;
/// The cells a lane's name takes, its verdict's, the frame's and its padding round a lane, and the least wave.
const NAME_CELLS: usize = 9;
const VERDICT_CELLS: usize = 17;
const FRAME_CELLS: usize = 5;
const WAVE_LEAST: usize = 10;
/// The wave: its length in dots while calm and at the busiest, the requests a second it's busiest at, how long a
/// request counts toward that (seconds), the waves a second that go by, its least height (a share of the most), the
/// share of the room it takes before a crest swells it, how much a crest swells it and over how many cells, how
/// jagged an app all 5xx makes it and how fast that runs on (dots a second).
const CALM_WAVELENGTH: f64 = 30.0;
const BUSY_WAVELENGTH: f64 = 8.0;
const BUSIEST_RATE: f64 = 5.0;
const RATE_SPAN: f64 = 5.0;
const CYCLES: f64 = 0.6;
const QUIETEST: f64 = 0.35;
const SETTLED: f64 = 0.75;
const SWELL: f64 = 0.6;
const SWELL_CELLS: f64 = 3.0;
const JAGGED: f64 = 1.5;
const DRIFT: f64 = 10.8;
/// A request's crest: how long it takes across, how wide it is and how long it trails, in cells.
const ACROSS: Duration = Duration::from_millis(1500);
const CREST: f64 = 1.5;
const TRAIL: f64 = 8.0;
/// The wave between crests (this far from dim good to good), and at a crest (the pale good this far to white).
const BASE: f64 = 0.45;
const PALEST: f64 = 0.6;
/// Responses this slow are a delay (as the table turns their time amber).
const SLOW_MS: f64 = 1000.0;

/// An app's lane: its name, its requests and 5xx over the last minute, its requests a second lately, and its crests -
/// how far each request's has gone (seconds since it ended) and whether it failed.
struct Lane {
    name: String,
    count: usize,
    failed: usize,
    rate: f64,
    crests: Vec<(f64, bool)>,
}

fn lanes(ui: &Ui, controller: &Controller) -> Vec<Lane> {
    let recent = |request: &Request| {
        let age = ui.now.saturating_duration_since(request.ended?);
        (age <= WINDOW).then_some(age)
    };
    controller
        .apps
        .iter()
        .filter(|app| app.traits().counts_requests)
        .take(LANES_MOST)
        .map(|app| {
            let mine: Vec<(&Request, Duration)> = controller
                .requests
                .items
                .iter()
                .filter(|request| request.app == app.key)
                .filter_map(|request| Some((request, recent(request)?)))
                .collect();
            let crests = mine
                .iter()
                .filter(|(_, age)| *age < ACROSS)
                .map(|(request, age)| (age.as_secs_f64(), request.status >= 500))
                .collect();
            let failed = mine.iter().filter(|(request, _)| request.status >= 500).count();
            let rate = mine.iter().map(|(_, age)| (-age.as_secs_f64() / RATE_SPAN).exp()).sum::<f64>() / RATE_SPAN;
            Lane { name: app.name.to_uppercase(), count: mine.len(), failed, rate, crests }
        })
        .collect()
}

/// Whether the band shows: the requests tab in NERV mode, with room and an app that logs requests.
fn shown(ui: &Ui, controller: &Controller, rows: usize) -> bool {
    let tab = matches!(&ui.overlay, Some(Overlay::Requests(view)) if view.tab == Tab::Requests);
    tab && rows >= SHORT_FROM && labels(ui).is_some() && controller.apps.iter().any(|app| app.traits().counts_requests)
}

/// Whether the harmonics run this frame: a lane not flat.
pub fn moving(ui: &Ui, controller: &Controller) -> bool {
    stack::moving(ui) && shown(ui, controller, SHORT_FROM) && lanes(ui, controller).iter().any(|lane| lane.count > 0)
}

/// How busy a lane is, from 0 (a request now and then) to 1 (the busiest rate or more), on a log scale: by its rate
/// lately, or (`still`) by its minute's count, which changes only as requests come and go.
fn level(lane: &Lane, still: bool) -> f64 {
    let rate = if still { lane.count as f64 / WINDOW.as_secs_f64() } else { lane.rate };
    ((1.0 + rate).ln() / (1.0 + BUSIEST_RATE).ln()).min(1.0)
}

/// How much the crests swell the wave at `cell` of `cells`: 1 right under one, fading either side.
fn crested(lane: &Lane, cell: f64, cells: f64) -> f64 {
    let at = |age: f64| age / ACROSS.as_secs_f64() * cells;
    lane.crests.iter().map(|(age, _)| (-((cell - at(*age)) / SWELL_CELLS).powi(2)).exp()).fold(0.0, f64::max)
}

/// A lane's wave: its dot row in each of `columns` dot columns, `dots` rows high, `clock` seconds on - taller and
/// tighter the more requests a second its app serves, swelling where a request's crest runs (unless `still`), jagged
/// with its 5xx.
fn wave(lane: &Lane, clock: f64, (columns, dots): (usize, usize), still: bool) -> Vec<usize> {
    let middle = (dots as f64 - 1.0) / 2.0;
    if lane.count == 0 {
        return vec![dots / 2; columns];
    }
    let level = level(lane, still);
    let height = (QUIETEST + (1.0 - QUIETEST) * level) * middle * SETTLED;
    let wavelength = CALM_WAVELENGTH + (BUSY_WAVELENGTH - CALM_WAVELENGTH) * level;
    let failed = (lane.failed as f64 / lane.count as f64).sqrt();
    let (cells, centre) = (columns as f64 / DOTS.0 as f64, columns as f64 / 2.0);
    (0..columns)
        .map(|at| {
            let x = at as f64;
            let swell = if still { 1.0 } else { 1.0 + SWELL * crested(lane, x / DOTS.0 as f64, cells) };
            let jag = noise((x + clock * DRIFT).floor() as i64) * JAGGED * failed;
            let phase = ((x - centre) / wavelength + clock * CYCLES) * TAU;
            let y = middle - phase.sin() * (height * swell).min(middle) - jag;
            y.round().clamp(0.0, dots as f64 - 1.0) as usize
        })
        .collect()
}

/// How bright a cell is `behind` cells after a crest passed it: lit under the crest, fading over its trail.
fn bright(behind: f64) -> f64 {
    match behind {
        _ if behind < 0.0 => 0.0,
        _ if behind < CREST => 1.0,
        _ if behind < CREST + TRAIL => (1.0 - (behind - CREST) / TRAIL).powi(3),
        _ => 0.0,
    }
}

/// The wave between crests.
fn base() -> Rgb {
    mix(hue::good_dim(), hue::good(), BASE)
}

/// A cell's colour: the wave's dark green, lit toward pale (or red, for a 5xx) by the crests that passed it.
fn shade(lane: &Lane, cell: usize, cells: usize, still: bool) -> Rgb {
    let base = if lane.count == 0 { hue::good_dim() } else { base() };
    if still {
        return base;
    }
    let lit = lane.crests.iter().map(|(age, failed)| {
        let at = age / ACROSS.as_secs_f64() * cells as f64;
        (bright(at - cell as f64), *failed)
    });
    let (most, failed) = lit.fold((0.0, false), |best, each| if each.0 > best.0 { each } else { best });
    mix(base, if failed { hue::bad() } else { mix(hue::pale(), hue::bright(), PALEST) }, most)
}

/// A row of braille cells, each in its colour, joined where the colours meet.
fn painted(ui: &Ui, cells: impl Iterator<Item = (char, Rgb)>) -> Vec<Seg> {
    let mut runs: Vec<(String, Rgb)> = Vec::new();
    for (glyph, color) in cells {
        match runs.last_mut() {
            Some((text, last)) if *last == color => text.push(glyph),
            _ => runs.push((glyph.to_string(), color)),
        }
    }
    runs.into_iter().map(|(text, color)| styled(text, nerv::style(ui, color, false))).collect()
}

/// A lane's rows: its name, its wave and its verdict on the first.
fn lane_rows(ui: &Ui, lane: &Lane, (cells, height): (usize, usize), labels: Labels) -> Vec<Vec<Seg>> {
    let still = !stack::moving(ui);
    let clock = if still { 0.0 } else { ui.seconds() };
    let dots = wave(lane, clock, (cells * DOTS.0, height * DOTS.1), still);
    let frame = |text: &str| styled(text.to_string(), nerv::style(ui, hue::accent_dim(), false));
    let (verdict, color) =
        if lane.failed > 0 { (pair(labels, ABNORMAL), C::Red) } else { (NORMAL.to_string(), C::Green) };
    traced(&dots, (cells, height))
        .into_iter()
        .enumerate()
        .map(|(row, glyphs)| {
            let name = if row == 0 { lane.name.as_str() } else { "" };
            let said = if row == 0 { verdict.as_str() } else { "" };
            let mut line = vec![frame(" │ "), styled(pad(name, NAME_CELLS), nerv::style(ui, hue::accent(), row == 0))];
            let shades = glyphs.into_iter().enumerate().map(|(cell, glyph)| (glyph, shade(lane, cell, cells, still)));
            line.extend(painted(ui, shades));
            line.push(seg(format!("{}{said}", " ".repeat(VERDICT_CELLS.saturating_sub(said.width()))), color));
            line.push(frame(" │"));
            line
        })
        .collect()
}

/// The band over the requests table, `width` cells wide on a screen `rows` high: none outside NERV mode, on another
/// tab, without an app that logs requests or without room.
pub fn band(ui: &Ui, controller: &Controller, (width, rows): (usize, usize)) -> Vec<Vec<Seg>> {
    let Some(labels) = labels(ui).filter(|_| shown(ui, controller, rows)) else { return Vec::new() };
    let cells = width.saturating_sub(FRAME_CELLS + NAME_CELLS + VERDICT_CELLS);
    if cells < WAVE_LEAST {
        return Vec::new();
    }
    let height = if rows >= TALL_FROM { 2 } else { 1 };
    let lanes = lanes(ui, controller);
    let inner = width.saturating_sub(2);
    let title = format!(" {} ", pair(labels, TITLE));
    let edge = |text: String| styled(text, nerv::style(ui, hue::accent_dim(), false));
    let mut out = vec![vec![
        edge(" ┌".into()),
        styled(title.clone(), nerv::style(ui, hue::accent(), true)),
        edge(format!("{}┐", "─".repeat(inner.saturating_sub(title.width() + 1)))),
    ]];
    for lane in &lanes {
        out.extend(lane_rows(ui, lane, (cells, height), labels));
    }
    out.push(vec![edge(format!(" └{}┘", "─".repeat(inner.saturating_sub(1))))]);
    out
}

/// The plate at the end of a request's row: 危険 for a 5xx, 遅延 for a slow one.
pub fn flag(labels: Option<Labels>, (status, ms): (u16, Option<f64>)) -> Option<Seg> {
    let labels = labels?;
    match () {
        _ if status >= 500 => Some(seg(format!(" {}", plate(labels, DANGER)), C::Red)),
        _ if ms.is_some_and(|ms| ms >= SLOW_MS) => Some(seg(format!(" {}", plate(labels, DELAY)), C::Yellow)),
        _ => None,
    }
}

/// The picked request's line under the table: as it is, or in NERV mode in a strip `width` wide - red, and saying so
/// on its top edge, for a 5xx.
pub fn detail(labels: Option<Labels>, text: String, status: Option<u16>, width: usize) -> Vec<Vec<Seg>> {
    let Some(labels) = labels else { return vec![vec![seg(text, C::White)]] };
    let inner = width.saturating_sub(3);
    let failed = status.filter(|status| *status >= 500);
    let color = if failed.is_some() { C::Red } else { C::FocusBorder };
    let said = failed.map_or(String::new(), |status| match labels.english {
        true => format!("═ {status} · {RESPONSE} "),
        false => format!("═ {} · {status} · {RESPONSE} ", ABNORMAL.0),
    });
    let top = format!(" ╔{said}{}╗", "═".repeat(inner.saturating_sub(said.width())));
    vec![
        vec![seg(top, color)],
        vec![seg(" ║", color), seg(pad(&text, inner), C::White), seg("║", color)],
        vec![seg(format!(" ╚{}╝", "═".repeat(inner)), color)],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lane(count: usize, failed: usize, rate: f64) -> Lane {
        Lane { name: "ORDERS".into(), count, failed, rate, crests: Vec::new() }
    }

    fn spread(dots: &[usize]) -> usize {
        dots.iter().max().unwrap_or(&0) - dots.iter().min().unwrap_or(&0)
    }

    #[test]
    fn a_lane_is_flat_while_quiet_taller_and_tighter_when_busier_and_jagged_with_5xx() {
        let size = (80, 8);
        assert_eq!(spread(&wave(&lane(0, 0, 0.0), 0.0, size, false)), 0);
        let (calm, busy) = (wave(&lane(10, 0, 0.2), 0.0, size, false), wave(&lane(10, 0, 6.0), 0.0, size, false));
        assert!(spread(&busy) > spread(&calm), "{calm:?} {busy:?}");
        let turns = |dots: &[usize]| {
            let moves: Vec<i64> =
                dots.windows(2).map(|pair| pair[1] as i64 - pair[0] as i64).filter(|step| *step != 0).collect();
            moves.windows(2).filter(|pair| pair[0].signum() != pair[1].signum()).count()
        };
        assert!(turns(&busy) > turns(&calm), "more waves when busier: {calm:?} {busy:?}");
        let steps = |dots: &[usize]| dots.windows(2).map(|pair| pair[0].abs_diff(pair[1])).max().unwrap_or(0);
        let failing = wave(&lane(10, 10, 0.2), 0.0, size, false);
        assert!(steps(&failing) > steps(&calm), "{calm:?} {failing:?}");
        assert_ne!(calm, wave(&lane(10, 0, 0.2), 0.5, size, false), "it runs on");
    }

    #[test]
    fn a_crest_swells_the_wave_where_it_runs_but_not_with_reduced_motion() {
        let (size, peak) = ((80, 16), 1.0 / (4.0 * CYCLES));
        let mut swelling = lane(10, 0, 0.2);
        swelling.crests = vec![(0.75, false)];
        let calm = wave(&lane(10, 0, 0.2), peak, size, false);
        assert!(wave(&swelling, peak, size, false)[40] < calm[40], "taller right under the crest: {calm:?}");
        let still = wave(&lane(10, 0, 0.2), peak, size, true);
        assert_eq!(wave(&swelling, peak, size, true), still, "not with reduced motion");
    }

    #[test]
    fn a_crest_lights_the_cells_it_passes_and_a_5xx_is_red() {
        let mut lit = lane(1, 1, 0.2);
        lit.crests = vec![(0.75, true)];
        let at = 20;
        assert_eq!(shade(&lit, at, 40, false), hue::bad(), "under the crest");
        assert_eq!(shade(&lit, 39, 40, false), base(), "ahead of it, dark");
        assert_eq!(shade(&lit, at, 40, true), base(), "never with reduced motion");
        assert!(bright(CREST + 1.0) < 1.0 && bright(CREST + TRAIL) == 0.0, "the trail fades");
    }

    #[test]
    fn plates_and_the_strip_say_it_in_english_alone_when_asked() {
        let english = Labels { english: true };
        assert_eq!(flag(Some(english), (503, Some(10.0))).map(|flag| flag.text), Some(" DANGER".into()));
        assert_eq!(flag(Some(Labels::default()), (503, Some(10.0))).map(|flag| flag.text), Some(" 危険 DANGER".into()));
        assert_eq!(flag(Some(english), (200, Some(1500.0))).map(|flag| flag.text), Some(" DELAY".into()));
        assert!(flag(None, (503, Some(10.0))).is_none() && flag(Some(english), (200, Some(10.0))).is_none());
        let strip = detail(Some(english), "GET /x".into(), Some(503), 40);
        assert!(strip[0][0].text.contains("503 · ABNORMAL RESPONSE"), "{:?}", strip[0][0].text);
        assert_eq!(detail(None, "GET /x".into(), Some(503), 40).len(), 1);
    }
}
