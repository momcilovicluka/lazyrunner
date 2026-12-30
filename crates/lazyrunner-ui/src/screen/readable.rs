//! A colour's shade that reads on a background: a theme's red is picked for its own background, and can vanish on the
//! selection bar's.

type Rgb = (u8, u8, u8);

/// The contrast text needs to read well (WCAG's AA), as a ratio to 1.
pub const ENOUGH: f64 = 4.5;
/// How far a try moves the lightness (0 to 1).
const STEP: f64 = 0.02;

/// `color` when it reads on `back`, else its hue darker or lighter - to the side `text`, which is made for `back`, is
/// on - until it does, or reads as well as `text`.
pub fn on(color: Rgb, back: Rgb, text: Rgb) -> Rgb {
    reaching(color, back, text, ENOUGH)
}

/// As [`on`], for a contrast of `wanted`.
pub fn reaching(color: Rgb, back: Rgb, text: Rgb, wanted: f64) -> Rgb {
    let least = contrast(text, back).min(wanted);
    if contrast(color, back) >= least {
        return color;
    }
    let (hue, saturation, lightness) = hsl(color);
    let is_dark = luminance(text) < luminance(back);
    let tries = (1..=(1.0 / STEP) as usize).map(|step| {
        let moved = if is_dark { lightness - STEP * step as f64 } else { lightness + STEP * step as f64 };
        rgb(hue, saturation, moved.clamp(0.0, 1.0))
    });
    tries.into_iter().find(|&shade| contrast(shade, back) >= least).unwrap_or(text)
}

/// How far apart two colours' brightness is, from 1 (the same) to 21 (black and white), as WCAG counts it.
pub fn contrast(one: Rgb, other: Rgb) -> f64 {
    let (one, other) = (luminance(one), luminance(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

fn luminance((r, g, b): Rgb) -> f64 {
    let linear = |channel: u8| {
        let share = f64::from(channel) / 255.0;
        if share <= 0.040_45 { share / 12.92 } else { ((share + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// The hue (0 to 6, from red), the saturation and the lightness (0 to 1).
fn hsl((r, g, b): Rgb) -> (f64, f64, f64) {
    let [r, g, b] = [r, g, b].map(|channel| f64::from(channel) / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (range, lightness) = (most - least, f64::midpoint(most, least));
    if range == 0.0 {
        return (0.0, 0.0, lightness);
    }
    let hue = if most == r {
        ((g - b) / range).rem_euclid(6.0)
    } else if most == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    (hue, range / (1.0 - (2.0 * lightness - 1.0).abs()), lightness)
}

fn rgb(hue: f64, saturation: f64, lightness: f64) -> Rgb {
    let range = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let channel = |from: f64| {
        let away = (hue - from).rem_euclid(6.0);
        let share = (away.min(6.0 - away) - 1.0).clamp(0.0, 1.0);
        ((lightness + range * (0.5 - share)) * 255.0).round() as u8
    };
    (channel(0.0), channel(2.0), channel(4.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAUVE: Rgb = (0xcb, 0xa6, 0xf7);
    const CRUST: Rgb = (0x11, 0x11, 0x1b);

    #[test]
    fn a_colour_goes_to_hue_saturation_and_lightness_and_back() {
        for color in [(255, 0, 0), (0, 255, 0), (0, 0, 255), (0xf3, 0x8b, 0xa8), (0x89, 0xb4, 0xfa), (7, 7, 7), CRUST] {
            let (hue, saturation, lightness) = hsl(color);
            assert_eq!(rgb(hue, saturation, lightness), color);
        }
    }

    #[test]
    fn contrast_goes_from_one_to_twenty_one() {
        assert!((contrast((0, 0, 0), (255, 255, 255)) - 21.0).abs() < 1e-9);
        assert!((contrast(MAUVE, MAUVE) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_shade_that_reads_stays_and_one_that_doesnt_goes_to_the_texts_side() {
        assert_eq!(on(CRUST, MAUVE, CRUST), CRUST);
        let red = on((0xf3, 0x8b, 0xa8), MAUVE, CRUST);
        assert!(contrast(red, MAUVE) >= ENOUGH && red.0 > 2 * red.1, "a dark red: {red:?}");
        let blue = (0x1f, 0x3f, 0x9f);
        let pale = on((0xcd, 0x00, 0x00), blue, (255, 255, 255));
        assert!(contrast(pale, blue) >= ENOUGH && pale.0 > pale.1, "a pale red: {pale:?}");
    }

    #[test]
    fn it_asks_no_more_than_the_text_itself_has() {
        let (bar, text) = ((0x5c, 0x5c, 0xff), (0xff, 0xff, 0xff));
        let shade = on((0x00, 0xff, 0x00), (0x80, 0x80, 0x80), (0xa0, 0xa0, 0xa0));
        assert!(contrast(shade, (0x80, 0x80, 0x80)) >= contrast((0xa0, 0xa0, 0xa0), (0x80, 0x80, 0x80)));
        assert!(contrast(on((0xff, 0, 0), bar, text), bar) >= contrast(text, bar).min(ENOUGH));
    }
}
