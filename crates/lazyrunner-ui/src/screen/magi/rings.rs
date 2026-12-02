//! The defense screen's rings: concentric circles of green braille dots round the hub, broken into arcs, under
//! everything else. A brightness wave travels out from the hub at a speed that follows how busy lazyrunner is; still,
//! they're dim. A red pulse runs out along them from a suite that failed.

use std::f64::consts::PI;

use super::canvas::{Canvas, GREEN, GREEN_DIM, RED, Rgb, mix};

/// The rings' spacing and thickness, in cell widths (a cell is two tall).
const SPACING: f64 = 4.0;
const THICKNESS: f64 = 0.36;
/// The wave's length, and the rings left out round the hub.
const WAVE: f64 = 14.0;
const INNER: f64 = 1.0;
/// How fast a pulse runs out, how wide it is.
const PULSE_SPEED: f64 = 60.0;
const PULSE_WIDTH: f64 = 2.2;
/// How bright the rings are without a wave.
const STILL: f64 = 0.3;
/// A braille cell's dots: their bits by column and row.
const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];

/// How the rings move this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ripple {
    /// Cell widths a second the wave travels (0: still).
    pub speed: f64,
    pub clock: f64,
    /// Red pulses: where each began (cells), and how long ago (seconds).
    pub pulses: Vec<((f64, f64), f64)>,
    /// How far out the rings reach yet, 0 to 1 (the star unfolding).
    pub reach: f64,
}

/// The rings round `centre` (cells), under what's drawn.
pub fn draw(canvas: &mut Canvas, centre: (f64, f64), ripple: &Ripple) {
    let (cx, cy) = (centre.0, centre.1 * 2.0);
    let farthest = (canvas.width as f64).hypot(canvas.rows() as f64);
    for y in 0..canvas.height {
        for x in 0..canvas.width {
            let mut bits = 0;
            for (column, rows) in DOTS.iter().enumerate() {
                for (row, bit) in rows.iter().enumerate() {
                    let (dx, dy) = (
                        x as f64 + (column as f64 * 2.0 + 1.0) / 4.0,
                        (y as f64 + (row as f64 * 2.0 + 1.0) / 8.0) * 2.0,
                    );
                    if lit(dx - cx, dy - cy, farthest * ripple.reach) {
                        bits |= bit;
                    }
                }
            }
            if bits == 0 {
                continue;
            }
            let (px, py) = (x as f64 + 0.5, (y as f64 + 0.5) * 2.0);
            let color = color(ripple, (px - cx).hypot(py - cy), (px, py));
            canvas.under(x as i32, y as i32, char::from_u32(0x2800 + bits).unwrap_or(' '), color);
        }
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
            return RED;
        }
    }
    if ripple.speed <= 0.0 {
        return mix(GREEN_DIM, GREEN, STILL);
    }
    let phase = (distance - ripple.speed * ripple.clock) / WAVE;
    let bright = 0.5 + 0.5 * (phase * 2.0 * PI).cos();
    mix(GREEN_DIM, GREEN, 0.2 + 0.8 * bright)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rings(ripple: &Ripple) -> String {
        let mut canvas = Canvas::new(40, 12);
        draw(&mut canvas, (20.0, 6.0), ripple);
        let area = ratatui::layout::Rect::new(0, 0, 40, 12);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        canvas.flush(&mut buf, area, false);
        crate::dump::text(&buf)
    }

    #[test]
    fn braille_rings_leave_the_hub_clear_and_reach_out() {
        let drawn = rings(&Ripple { reach: 1.0, ..Ripple::default() });
        let lines: Vec<&str> = drawn.lines().collect();
        assert!(lines[6].chars().skip(17).take(6).all(|c| c == ' '), "the hub: {drawn}");
        assert!(drawn.chars().filter(|c| ('\u{2801}'..='\u{28FF}').contains(c)).count() > 100, "{drawn}");
        assert_eq!(rings(&Ripple { reach: 0.0, ..Ripple::default() }).trim(), "", "nothing before they unfold");
    }

    #[test]
    fn the_wave_moves_with_the_clock_only_when_busy() {
        let still = Ripple { reach: 1.0, ..Ripple::default() };
        assert_eq!(color(&still, 10.0, (0.0, 0.0)), color(&Ripple { clock: 3.0, ..still.clone() }, 10.0, (0.0, 0.0)));
        let busy = Ripple { speed: 8.0, ..still.clone() };
        assert_ne!(color(&busy, 10.0, (0.0, 0.0)), color(&Ripple { clock: 0.5, ..busy.clone() }, 10.0, (0.0, 0.0)));
        let pulsing = Ripple { pulses: vec![((0.0, 0.0), 0.1)], ..still };
        assert_eq!(color(&pulsing, 0.0, (6.0, 0.0)), RED, "a pulse 0.1 s out");
    }
}
