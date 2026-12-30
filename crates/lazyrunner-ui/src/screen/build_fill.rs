//! The build map's boxes fill as they build: from the left, a quiet tint for a project's own time so far against its
//! usual, its edge moving through each cell; amber once it's past it. A done one's tint fades. A project without a
//! usual time doesn't fill - there's nothing to say how far it is. NERV mode's entry plugs fill by the same time.

use std::time::Duration;

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::build_map::{BuildRun, ProjectState};
use lazyrunner_core::run::history::{Durations, Kind};
use ratatui::style::{Color, Style};

use super::Ui;
use super::code::moving;
use super::follow::blend;
use super::graph::Reached;
use super::magi::screens::labels;
use super::readable::{self, ENOUGH, contrast};
use super::theme::{C, Theme};

type Rgb = (u8, u8, u8);

/// A done project's tint fades out in this long.
pub(super) const FADE: Duration = Duration::from_millis(400);
/// How far the tint is from the background to its colour - further on the selection bar, which has one already.
const QUIET: f64 = 0.22;
const ON_BAR: f64 = 0.4;
/// Two colours nearer than this look like one.
const NEAR: u32 = 90;
/// A cell the fill covers this much of is filled, where there are no shades between.
const HALF: f64 = 0.5;
const BLACK: Rgb = (0, 0, 0);
const WHITE: Rgb = (255, 255, 255);

/// A project's fill: how much of its box, whether it's past its usual time, and how much of its tint is left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fill {
    pub share: f64,
    pub is_over: bool,
    pub strength: f64,
}

/// How far the build is, in seconds from its start - and on after its end; none for one of another session.
pub(super) fn elapsed(ui: &Ui, controller: &Controller, run: &BuildRun) -> Option<f64> {
    let began = controller.builds_began.get(&run.key)?;
    Some(ui.now.saturating_duration_since(*began).as_secs_f64())
}

/// A building project's own time so far, `elapsed` seconds into the build.
pub(super) fn so_far(run: &BuildRun, at: usize, elapsed: f64) -> f64 {
    (elapsed - run.ready_at(at)).max(0.0)
}

/// How long the build's project usually takes; once this build's times are kept, how long it did before them.
pub(super) fn usual(controller: &Controller, run: &BuildRun, at: usize) -> Option<f64> {
    let key = format!("{}/{}", run.key, run.projects[at].name);
    let durations = &controller.durations;
    let usual = if run.ok == Some(true) { Durations::usual_before } else { Durations::usual };
    usual(durations, Kind::Project, &key).filter(|usual| *usual > 0.0)
}

/// Each project's fill: a building one's, and a done one's while it fades. None at all in NERV mode, whose entry plugs
/// say it.
pub(super) fn fills(ui: &Ui, controller: &Controller, run: &BuildRun) -> Vec<Option<Fill>> {
    let Some(elapsed) = elapsed(ui, controller, run).filter(|_| labels(ui).is_none()) else { return Vec::new() };
    let fill = |at: usize| {
        let (own, strength) = match run.state(at) {
            ProjectState::Building => (so_far(run, at, elapsed), 1.0),
            ProjectState::Done => (run.own_seconds(at)?, fading(ui, elapsed - run.projects[at].done_at?)?),
            _ => return None,
        };
        let usual = usual(controller, run, at)?;
        Some(Fill { share: (own / usual).min(1.0), is_over: own > usual, strength })
    };
    (0..run.projects.len()).map(fill).collect()
}

/// How much is left of the tint of a project done `since` seconds ago; none once it's gone, or when nothing moves.
fn fading(ui: &Ui, since: f64) -> Option<f64> {
    let left = 1.0 - since.max(0.0) / FADE.as_secs_f64();
    (moving(ui) && left > 0.0).then_some(left)
}

/// Whether the build's last projects may still be fading, now that it's over.
pub(super) fn lingers(ui: &Ui, controller: &Controller, run: &BuildRun) -> bool {
    run.seconds.zip(elapsed(ui, controller, run)).is_some_and(|(took, elapsed)| elapsed < took + FADE.as_secs_f64())
}

/// A cell of a box as the fill has it: its text's colour - made to read on the tint where it wouldn't - on the
/// background, as much of the way to the tint as the fill covers the cell. Without colours, reversed.
pub(super) fn paint(theme: &Theme, fill: Fill, cell: Reached) -> Option<Style> {
    let Some(hue) = theme.rgb(if fill.is_over { C::Yellow } else { C::Green }) else {
        let is_filled = cell.bg.is_none() && cell.covered >= HALF && fill.strength >= 1.0;
        return is_filled.then(|| theme.style(cell.color, Some(C::DarkGray)));
    };
    let bar = cell.bg.and_then(|bg| theme.back_rgb(bg));
    let ground = bar.or_else(|| theme.background()).unwrap_or(if theme.light { WHITE } else { BLACK });
    let hue = if bar.is_some() { apart(hue, ground) } else { hue };
    let most = if bar.is_some() { ON_BAR } else { QUIET };
    let back = blend(ground, hue, most * fill.strength * cell.covered);
    let style = theme.style(cell.color, cell.bg);
    let shown = theme.rgb(cell.color).map(|color| (color, reading(color, ground, back)));
    let style = match shown {
        Some((color, shown)) if shown != color => style.fg(rgb(shown)),
        _ => style,
    };
    Some(style.bg(rgb(back)))
}

/// `hue`, or white or black where it's too near the bar's own colour to be seen on it: the one further from it.
fn apart(hue: Rgb, bar: Rgb) -> Rgb {
    let further = if contrast(WHITE, bar) > contrast(BLACK, bar) { WHITE } else { BLACK };
    if distance(hue, bar) < NEAR { further } else { hue }
}

/// How far two colours are apart, their channels added up.
fn distance(a: Rgb, b: Rgb) -> u32 {
    let of = |a: u8, b: u8| u32::from(a.abs_diff(b));
    of(a.0, b.0) + of(a.1, b.1) + of(a.2, b.2)
}

/// `color` on `back` as readable as it was on `ground`: a shade of it where the tint took too much.
fn reading(color: Rgb, ground: Rgb, back: Rgb) -> Rgb {
    let text = if contrast(WHITE, back) > contrast(BLACK, back) { WHITE } else { BLACK };
    readable::reaching(color, back, text, contrast(color, ground).min(ENOUGH))
}

fn rgb((r, g, b): Rgb) -> Color {
    Color::Rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use super::super::theme::{PALETTE, load};
    use super::*;

    const FULL: f64 = 1.0;
    /// Channels this far apart in all are two colours, one beside the other.
    const SEEN: u32 = 30;
    /// What rounding a shade to whole numbers takes.
    const ROUNDED: f64 = 0.05;

    fn fill(is_over: bool, strength: f64) -> Fill {
        Fill { share: FULL, is_over, strength }
    }

    fn colors(style: Style) -> Option<(Rgb, Rgb)> {
        let rgb = |color: Option<Color>| match color {
            Some(Color::Rgb(r, g, b)) => Some((r, g, b)),
            _ => None,
        };
        rgb(style.fg).zip(rgb(style.bg))
    }

    #[test]
    fn text_on_the_tint_reads_as_it_did_in_every_theme() {
        for theme in load(None).0 {
            for (name, color) in PALETTE.into_iter().filter(|(_, color)| *color != C::Black) {
                for (is_over, covered) in [(false, FULL), (true, FULL), (false, HALF)] {
                    let cell = Reached { color, bg: None, covered };
                    let style = paint(&theme, fill(is_over, FULL), cell).expect("a colour");
                    let Some(Color::Rgb(r, g, b)) = style.bg else { panic!("{}: a tint", theme.id) };
                    let shown = colors(style).map(|(fg, _)| fg).or_else(|| theme.rgb(color)).unwrap();
                    let ground = theme.background().unwrap_or(if theme.light { WHITE } else { BLACK });
                    let before = contrast(theme.rgb(color).unwrap(), ground).min(ENOUGH);
                    let after = contrast(shown, (r, g, b));
                    assert!(after >= before - ROUNDED, "{}: {name} is {after:.1} to 1, was {before:.1}", theme.id);
                }
            }
        }
    }

    #[test]
    fn a_tint_is_on_the_picked_name_too_and_is_seen_there() {
        for theme in load(None).0 {
            let cell = Reached { color: C::FocusText, bg: Some(C::FocusBack), covered: FULL };
            for is_over in [false, true] {
                let style = paint(&theme, fill(is_over, FULL), cell).expect("a colour");
                let (Some(Color::Rgb(r, g, b)), Some(bar)) = (style.bg, theme.back_rgb(C::FocusBack)) else {
                    panic!("{}: a tint", theme.id)
                };
                assert!(distance((r, g, b), bar) >= SEEN, "{}: {:?} on {bar:?}", theme.id, (r, g, b));
            }
        }
    }

    #[test]
    fn without_colours_a_filled_cell_is_reversed_and_half_a_one_is_not_yet() {
        let theme = Theme::no_color();
        let cell = |covered: f64| Reached { color: C::Gray, bg: None, covered };
        assert_eq!(paint(&theme, fill(false, FULL), cell(FULL)), Some(theme.style(C::Gray, Some(C::DarkGray))));
        assert_eq!(paint(&theme, fill(false, FULL), cell(0.4)), None);
        assert_eq!(paint(&theme, fill(false, HALF), cell(FULL)), None, "nothing to fade");
    }
}
