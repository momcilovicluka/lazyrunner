//! The defense screen's rings: concentric circles of green braille dots round the hub, broken into arcs, under
//! everything else. Between waves they're a deep green; a wave is a narrow bright crest - past green to a pale mint -
//! sweeping out from the hub with a short trail behind it, like sonar, as fast as lazyrunner is busy, and a slow faint
//! one every few seconds when it isn't. With reduced motion they're an even mid-green. A red pulse runs out along them
//! from a suite that failed. Which dots are lit is worked out once for a size and kept, and a dot's shade comes from
//! a curve worked out once for the theme's colours: a frame only looks them up.

#![allow(
    clippy::missing_const_for_thread_local,
    reason = "clippy 1.99 flags `thread_local!` blocks whose statics are already `const { .. }`"
)]

use std::cell::RefCell;
use std::rc::Rc;

use super::canvas::{Canvas, Palette, Rgb, hue, mix, worn};

/// The rings' spacing and thickness, in cell widths (a cell is two tall).
const SPACING: f64 = 4.0;
const THICKNESS: f64 = 0.36;
/// The wave's length, and the rings left out round the hub.
const WAVE: f64 = 14.0;
const INNER: f64 = 1.0;
/// How fast a pulse runs out, how wide it is.
const PULSE_SPEED: f64 = 60.0;
const PULSE_WIDTH: f64 = 2.2;
/// The deep green between waves: this share of green's brightness.
const BASE: f64 = 0.25;
/// The crest: its width in cell widths, the cell width it rises over ahead of it, and how far past green it goes
/// towards the pale mint.
const CREST: f64 = 1.5;
const RISE: f64 = 1.0;
const PAST_GREEN: f64 = 0.6;
/// How far the palest a crest gets is from the pale good towards white.
const PALEST: f64 = 0.6;
/// The trail behind the crest, in cell widths.
const TRAIL: f64 = 6.0;
/// When nothing is busy: a wave as faint as this passes every [`IDLE_EVERY`] seconds.
const FAINT: f64 = 0.35;
const IDLE_EVERY: f64 = 4.0;
/// The shade with reduced motion: half way from the deep green to green.
const EVEN: f64 = 0.5;
/// The curve's steps a cell width.
const STEPS: f64 = 8.0;
/// A braille cell's dots: their bits by column and row.
const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];

/// How the rings move this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ripple {
    /// Cell widths a second the wave travels (0: nothing busy, the faint wave).
    pub speed: f64,
    pub clock: f64,
    /// Red pulses: where each began (cells), and how long ago (seconds).
    pub pulses: Vec<((f64, f64), f64)>,
    /// How far out the rings reach yet, 0 to 1 (the star unfolding).
    pub reach: f64,
    /// Reduced motion: no wave, an even shade.
    pub still: bool,
}

/// A cell with dots lit: where, its braille bits, its centre's distance from the hub and its farthest dot's.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lit {
    x: i32,
    y: i32,
    bits: u32,
    distance: f64,
    farthest: f64,
}

/// The rings' dots for a size and a hub, worked out once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    key: Option<(usize, usize, i64, i64)>,
    cells: Vec<Lit>,
}

impl Grid {
    /// The dots for a `width` × `height` surface round `centre` (cells): kept while those stay.
    fn ready(&mut self, width: usize, height: usize, centre: (f64, f64)) {
        let key = (width, height, (centre.0 * 2.0) as i64, (centre.1 * 2.0) as i64);
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        self.cells.clear();
        let (cx, cy) = (centre.0, centre.1 * 2.0);
        for y in 0..height {
            for x in 0..width {
                let (bits, farthest) = dots(x, y, (cx, cy), f64::MAX);
                if bits > 0 {
                    let (px, py) = (x as f64 + 0.5, (y as f64 + 0.5) * 2.0);
                    let distance = (px - cx).hypot(py - cy);
                    self.cells.push(Lit { x: x as i32, y: y as i32, bits, distance, farthest });
                }
            }
        }
    }
}

/// A cell's lit dots within `reach` of the hub at `cx`, `cy` (pixels), and the farthest one's distance.
fn dots(x: usize, y: usize, (cx, cy): (f64, f64), reach: f64) -> (u32, f64) {
    let (mut bits, mut farthest) = (0, 0.0_f64);
    for (column, rows) in DOTS.iter().enumerate() {
        for (row, bit) in rows.iter().enumerate() {
            let (dx, dy) = (
                x as f64 + (column as f64 * 2.0 + 1.0) / 4.0 - cx,
                (y as f64 + (row as f64 * 2.0 + 1.0) / 8.0) * 2.0 - cy,
            );
            if lit(dx, dy, reach) {
                bits |= bit;
                farthest = farthest.max(dx.hypot(dy));
            }
        }
    }
    (bits, farthest)
}

/// The rings round `centre` (cells), under what's drawn.
pub fn draw(canvas: &mut Canvas, grid: &mut Grid, centre: (f64, f64), ripple: &Ripple) {
    grid.ready(canvas.width, canvas.height, centre);
    let (cx, cy) = (centre.0, centre.1 * 2.0);
    let reach = (canvas.width as f64).hypot(canvas.height as f64 * 2.0) * ripple.reach;
    for cell in &grid.cells {
        let bits = if cell.farthest <= reach {
            cell.bits
        } else if cell.distance - 2.0 > reach {
            continue;
        } else {
            dots(cell.x as usize, cell.y as usize, (cx, cy), reach).0
        };
        if bits == 0 {
            continue;
        }
        let at = (f64::from(cell.x) + 0.5, (f64::from(cell.y) + 0.5) * 2.0);
        let color = color(ripple, cell.distance, at);
        canvas.under(cell.x, cell.y, char::from_u32(0x2800 + bits).unwrap_or(' '), color);
    }
}

/// Whether a dot `dx`, `dy` from the centre is on a ring: near one, outside the hub, on an arc, within `reach`.
fn lit(dx: f64, dy: f64, reach: f64) -> bool {
    let distance = dx.hypot(dy);
    let ring = (distance / SPACING).round();
    if ring <= INNER || distance > reach || (distance - ring * SPACING).abs() > THICKNESS {
        return false;
    }
    let angle = dy.atan2(dx);
    (angle * (ring + 3.0) + ring * 1.7).sin() > -0.7
}

/// A ring cell's colour: the wave's brightness at its distance, red under a pulse.
fn color(ripple: &Ripple, distance: f64, at: (f64, f64)) -> Rgb {
    for ((ox, oy), age) in &ripple.pulses {
        let from = (at.0 - ox).hypot(at.1 - oy * 2.0);
        if (from - age * PULSE_SPEED).abs() < PULSE_WIDTH {
            return hue::bad();
        }
    }
    if ripple.still {
        return mix(deep(), hue::good(), EVEN);
    }
    let (speed, curve) = if ripple.speed > 0.0 { (ripple.speed, 0) } else { (WAVE / IDLE_EVERY, 1) };
    let behind = (speed * ripple.clock - distance).rem_euclid(WAVE);
    let shades = &curves()[curve];
    shades[((behind * STEPS) as usize).min(shades.len() - 1)]
}

/// The deep green between waves.
fn deep() -> Rgb {
    mix(hue::ink(), hue::good(), BASE)
}

/// A wave's brightness `behind` cell widths after its crest passed (just under [`WAVE`]: the crest coming): 0 the
/// deep green, 1 green, past 1 towards the pale mint.
fn bright(behind: f64) -> f64 {
    let crest = 1.0 + PAST_GREEN;
    match behind {
        _ if behind < CREST => crest,
        _ if behind < CREST + TRAIL => crest * (1.0 - (behind - CREST) / TRAIL).powi(3),
        _ if behind > WAVE - RISE => crest * (1.0 - (WAVE - behind) / RISE),
        _ => 0.0,
    }
}

/// A shade for a brightness, as faint as `strength`.
fn shade(bright: f64, strength: f64) -> Rgb {
    let bright = bright * strength;
    if bright <= 1.0 { mix(deep(), hue::good(), bright) } else { mix(hue::good(), palest(), bright - 1.0) }
}

/// The shades over a wave, a step at a time: busy, and faint.
fn curves() -> Rc<[Vec<Rgb>; 2]> {
    type Curves = Rc<[Vec<Rgb>; 2]>;
    thread_local! {
        static CURVES: RefCell<Option<(Palette, Curves)>> = const { RefCell::new(None) };
    }
    let worn = worn();
    CURVES.with(|curves| {
        let mut curves = curves.borrow_mut();
        if let Some((palette, shades)) = curves.as_ref()
            && *palette == worn
        {
            return Rc::clone(shades);
        }
        let steps = (WAVE * STEPS) as usize;
        let shades = Rc::new(
            [1.0, FAINT].map(|strength| (0..steps).map(|at| shade(bright(at as f64 / STEPS), strength)).collect()),
        );
        *curves = Some((worn, Rc::clone(&shades)));
        shades
    })
}

/// The palest a crest gets.
fn palest() -> Rgb {
    mix(hue::pale(), hue::bright(), PALEST)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rings(ripple: &Ripple, grid: &mut Grid) -> String {
        let mut canvas = Canvas::new(40, 12);
        draw(&mut canvas, grid, (20.0, 6.0), ripple);
        let area = ratatui::layout::Rect::new(0, 0, 40, 12);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        canvas.flush(&mut buf, area, false);
        crate::dump::text(&buf)
    }

    #[test]
    fn braille_rings_leave_the_hub_clear_and_reach_out() {
        let mut grid = Grid::default();
        let drawn = rings(&Ripple { reach: 1.0, ..Ripple::default() }, &mut grid);
        let lines: Vec<&str> = drawn.lines().collect();
        assert!(lines[6].chars().skip(17).take(6).all(|c| c == ' '), "the hub: {drawn}");
        assert!(drawn.chars().filter(|c| ('\u{2801}'..='\u{28FF}').contains(c)).count() > 100, "{drawn}");
        assert_eq!(
            rings(&Ripple { reach: 0.0, ..Ripple::default() }, &mut grid).trim(),
            "",
            "nothing before they unfold"
        );
        let half = rings(&Ripple { reach: 0.3, ..Ripple::default() }, &mut grid);
        let braille = |text: &str| text.chars().filter(|c| ('\u{2801}'..='\u{28FF}').contains(c)).count();
        assert!(braille(&half) > 0 && braille(&half) < braille(&drawn), "part of the way out");
    }

    #[test]
    fn the_dots_are_worked_out_once_for_a_size() {
        let mut grid = Grid::default();
        rings(&Ripple { reach: 1.0, ..Ripple::default() }, &mut grid);
        let kept = grid.clone();
        rings(&Ripple { reach: 1.0, clock: 4.0, speed: 6.0, ..Ripple::default() }, &mut grid);
        assert_eq!(grid, kept, "the same size and hub: the same dots, not worked out again");
        let mut canvas = Canvas::new(30, 10);
        draw(&mut canvas, &mut grid, (15.0, 5.0), &Ripple::default());
        assert_ne!(grid, kept, "another size: worked out again");
    }

    fn sum((r, g, b): Rgb) -> u32 {
        u32::from(r) + u32::from(g) + u32::from(b)
    }

    #[test]
    fn the_wave_is_a_narrow_bright_crest_over_a_deep_green_with_a_short_trail() {
        let busy = Ripple { speed: 8.0, clock: 5.0, reach: 1.0, ..Ripple::default() };
        let crest = busy.speed * busy.clock % WAVE + WAVE;
        let at = |distance: f64| color(&busy, distance, (0.0, 0.0));
        assert!(sum(at(crest - 0.5)) > sum(hue::good()) + 60, "the crest is past green: {:?}", at(crest - 0.5));
        let between = at(crest - 10.0);
        assert!(sum(between) * 10 <= sum(hue::good()) * 3, "between waves at most about 30 %: {between:?}");
        let samples = (0..(WAVE * 10.0) as usize).map(|step| crest - WAVE + step as f64 / 10.0);
        let wide = samples.filter(|distance| sum(at(*distance)) > sum(hue::good())).count() as f64 / 10.0;
        assert!(wide > 0.0 && wide <= 3.0, "the crest is {wide} cells wide");
        assert!(sum(at(crest - 3.0)) > sum(between) && sum(at(crest - 7.5)) == sum(between), "a trail of about 6");
        assert!(sum(at(crest + 2.0)) == sum(between), "nothing lit ahead of it");
    }

    #[test]
    fn the_wave_moves_with_the_clock_faint_when_idle_and_not_at_all_with_reduced_motion() {
        let idle = Ripple { reach: 1.0, ..Ripple::default() };
        let shades = |ripple: &Ripple| (0..80).map(|at| color(ripple, at as f64 / 4.0, (0.0, 0.0))).collect::<Vec<_>>();
        let brightest = |ripple: &Ripple| shades(ripple).into_iter().map(sum).max().unwrap_or(0);
        assert_ne!(shades(&idle), shades(&Ripple { clock: 1.0, ..idle.clone() }), "idle: a slow wave still passes");
        assert!(brightest(&idle) < sum(hue::good()), "idle: faint");
        let busy = Ripple { speed: 8.0, ..idle.clone() };
        assert_ne!(shades(&busy), shades(&Ripple { clock: 0.5, ..busy.clone() }));
        let still = Ripple { still: true, ..busy };
        let even = shades(&still);
        assert!(even.iter().all(|shade| *shade == even[0]), "reduced motion: one even shade");
        assert_eq!(even, shades(&Ripple { clock: 9.0, ..still }));
        let pulsing = Ripple { pulses: vec![((0.0, 0.0), 0.1)], ..idle };
        assert_eq!(color(&pulsing, 0.0, (6.0, 0.0)), hue::bad(), "a pulse 0.1 s out");
    }
}
