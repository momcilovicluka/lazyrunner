//! The deliberation's red: a rejecting panel eaten from its outer corner - the one farthest from the hub - inwards,
//! one ragged piece as in the deliberation scene, never scattered dots. It takes whole cells of the fill, a wedge where
//! the fill meets a cut, and never the outline. The order it spreads in is seeded by the panel's name, so the same
//! failures always cover the same place, and more of them reach further in (every share is one piece, and covers what
//! a smaller one does). It spreads a few cells at a time and recedes the same way.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::time::{Duration, Instant};

use super::canvas::{Canvas, Rgb, hue};
use super::poly::{Cell, Cells, Point, Shape};

/// The red spreads (or recedes) a step this long after the one before - a cell, or as many as a panel's whole
/// takes [`STEPS`] steps to - and the newest flickers orange its first moment.
pub const STEP: Duration = Duration::from_millis(25);
pub const STEPS: usize = 60;
pub const FLICKER: Duration = Duration::from_millis(50);
/// How much the spreading order follows the distance from the corner, and how much the coarse and the fine noise
/// bend it (a ragged front).
const COARSE: f64 = 0.45;
const FINE: f64 = 0.15;
/// The coarse noise's patches, in cells.
const PATCH: (i32, i32) = (4, 2);

/// A name's number, mixed with more numbers: the same inputs, the same output.
fn hash(seed: u64, a: i32, b: i32) -> u64 {
    let mut value = seed ^ (u64::from(a as u32) << 32 | u64::from(b as u32)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn unit(value: u64) -> f64 {
    (value >> 11) as f64 / (1u64 << 53) as f64
}

fn seed_of(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

/// How far apart two points are on screen (a cell is about twice as tall as it is wide).
fn apart(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot((a.1 - b.1) * 2.0)
}

/// `shape`'s corner farthest from `hub`: the top left of two as far.
pub fn corner(shape: &Shape, hub: Point) -> Point {
    let (left, top, right, bottom) =
        (f64::from(shape.left), f64::from(shape.top), f64::from(shape.right - 1), f64::from(shape.bottom - 1));
    let corners = [(left, top), (right, top), (right, bottom), (left, bottom)];
    corners
        .into_iter()
        .fold(corners[0], |best, each| if apart(each, hub) > apart(best, hub) + 0.5 { each } else { best })
}

/// The fill's cells in the order the red takes them for `name`, from the cell nearest `seed`: the next always beside
/// one already taken, so the first so many are always one piece.
pub fn order(name: &str, cells: &Cells, seed: Point) -> Vec<Cell> {
    let seed_value = seed_of(name);
    let at: HashMap<(i32, i32), char> = cells.fill.iter().map(|(x, y, glyph)| ((*x, *y), *glyph)).collect();
    let reach = cells.fill.iter().map(|(x, y, _)| apart((f64::from(*x), f64::from(*y)), seed)).fold(1.0, f64::max);
    let cost = |x: i32, y: i32| {
        let near = apart((f64::from(x), f64::from(y)), seed) / reach;
        let coarse = unit(hash(seed_value, x.div_euclid(PATCH.0) + 1000, y.div_euclid(PATCH.1)));
        let fine = unit(hash(seed_value, x, y));
        ((near + COARSE * coarse + FINE * fine) * 1e6) as i64
    };
    let Some(&(sx, sy, _)) = cells.fill.iter().min_by(|a, b| {
        let far = |(x, y, _): &&Cell| apart((f64::from(*x), f64::from(*y)), seed);
        far(a).total_cmp(&far(b))
    }) else {
        return Vec::new();
    };
    let mut seen: HashMap<(i32, i32), bool> = HashMap::from([((sx, sy), true)]);
    let mut frontier = BinaryHeap::from([Reverse((cost(sx, sy), (sx, sy)))]);
    let mut taken = Vec::with_capacity(cells.fill.len());
    while let Some(Reverse((_, (x, y)))) = frontier.pop() {
        taken.push((x, y, at[&(x, y)]));
        for next in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
            if at.contains_key(&next) && seen.insert(next, true).is_none() {
                frontier.push(Reverse((cost(next.0, next.1), next)));
            }
        }
    }
    taken
}

/// How many of `cells` cells a `share` of the panel takes (one at least for any share).
pub fn count(share: f64, cells: usize) -> usize {
    if share <= 0.0 || cells == 0 {
        return 0;
    }
    ((share.min(1.0) * cells as f64).round() as usize).clamp(1, cells)
}

/// Paints the first `shown` of `cells`, moved `dx` cells: red, the newest orange while it flickers.
pub fn paint(canvas: &mut Canvas, cells: &[Cell], shown: (usize, bool), color: Rgb, dx: i32) {
    for (at, (x, y, glyph)) in cells.iter().take(shown.0).enumerate() {
        let ink = if shown.1 && at + 1 == shown.0 { hue::accent() } else { color };
        canvas.set(x + dx, *y, *glyph, ink);
    }
}

/// A panel's red as it moves: how many cells show, how many should, of how many, and since when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spread {
    pub shown: usize,
    pub target: usize,
    pub of: usize,
    pub at: Instant,
    pub newest: Option<Instant>,
}

/// Each panel's red, by the panel's name.
#[derive(Clone, Debug, Default)]
pub struct Growth(HashMap<String, Spread>);

impl Growth {
    /// This frame's red for `panel`: `target` of its `of` cells. It spreads or recedes a step at a time towards that
    /// (at once, still); a panel seen for the first time starts with none.
    pub fn update(&mut self, panel: &str, target: usize, of: usize, now: Instant, still: bool) {
        if !self.0.contains_key(panel) {
            self.0.insert(panel.to_string(), Spread { shown: 0, target, of, at: now, newest: None });
        }
        let Some(spread) = self.0.get_mut(panel) else { return };
        if spread.of != of {
            spread.shown = (spread.shown * of).checked_div(spread.of).unwrap_or(0);
            spread.of = of;
        }
        spread.target = target;
        if still || spread.shown == target {
            spread.shown = if still { target } else { spread.shown };
            spread.at = now.checked_sub(STEP).unwrap_or(now);
            return;
        }
        let steps = (now.saturating_duration_since(spread.at).as_nanos() / STEP.as_nanos()) as usize;
        if steps == 0 {
            return;
        }
        let cells = steps * (of / STEPS).max(1);
        if spread.shown < target {
            spread.shown = (spread.shown + cells).min(target);
            spread.newest = Some(now);
        } else {
            spread.shown = spread.shown.saturating_sub(cells).max(target);
        }
        spread.at += STEP * steps as u32;
    }

    /// How many of `panel`'s cells show, and whether the newest flickers.
    pub fn shown(&self, panel: &str, now: Instant) -> (usize, bool) {
        self.0.get(panel).map_or((0, false), |spread| {
            let flicker = spread.newest.is_some_and(|at| now.saturating_duration_since(at) < FLICKER);
            (spread.shown, flicker && spread.shown <= spread.target)
        })
    }

    /// Whether any red still spreads or recedes.
    pub fn moving(&self, now: Instant) -> bool {
        self.0.values().any(|spread| {
            spread.shown != spread.target || spread.newest.is_some_and(|at| now.saturating_duration_since(at) < FLICKER)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn panel() -> Shape {
        Shape { left: 3, top: 5, right: 63, bottom: 25, cut: 7, corners: [false, true, false, false] }
    }

    fn one_piece(cells: &[Cell]) -> bool {
        let all: HashSet<(i32, i32)> = cells.iter().map(|(x, y, _)| (*x, *y)).collect();
        let Some(&(x, y, _)) = cells.first() else { return true };
        let mut reached = HashSet::from([(x, y)]);
        let mut stack = vec![(x, y)];
        while let Some((x, y)) = stack.pop() {
            for next in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if all.contains(&next) && reached.insert(next) {
                    stack.push(next);
                }
            }
        }
        reached.len() == all.len()
    }

    #[test]
    fn the_red_is_one_piece_at_every_share_from_the_corner_and_a_bigger_share_covers_a_smaller_ones() {
        let shape = panel();
        let seed = corner(&shape, (70.0, 2.0));
        assert_eq!(seed, (3.0, 24.0), "the corner farthest from the hub: bottom left");
        for name in ["BALTHASAR", "MELCHIOR", "CASPER", "ORDERS"] {
            let order = order(name, &shape.cells(), seed);
            assert_eq!(order.len(), shape.cells().fill.len(), "{name}: every cell");
            let unique: HashSet<(i32, i32)> = order.iter().map(|(x, y, _)| (*x, *y)).collect();
            assert_eq!(unique.len(), order.len(), "{name}: every cell once");
            assert_eq!((order[0].0, order[0].1), (4, 23), "{name}: it starts in the corner");
            for share in [0.0005, 0.05, 0.12, 0.3, 0.5, 0.8, 1.0] {
                let shown = &order[..count(share, order.len())];
                assert!(one_piece(shown), "{name} at {share}");
                assert!(shown.iter().any(|(x, y, _)| (*x, *y) == (4, 23)), "{name} at {share}: the corner is red");
            }
        }
    }

    #[test]
    fn the_same_name_always_spreads_the_same_way() {
        let shape = panel();
        let seed = corner(&shape, (70.0, 2.0));
        assert_eq!(order("BALTHASAR", &shape.cells(), seed), order("BALTHASAR", &shape.cells(), seed));
        assert_ne!(
            order("BALTHASAR", &shape.cells(), seed),
            order("CASPER", &shape.cells(), seed),
            "ragged its own way"
        );
    }

    #[test]
    fn the_share_sets_how_much_is_red_and_one_failure_still_bites() {
        let shape = panel();
        let cells = shape.cells();
        let red = |share: f64| {
            let order = order("BALTHASAR", &cells, corner(&shape, (70.0, 2.0)));
            let mut canvas = Canvas::new(70, 30);
            paint(&mut canvas, &order, (count(share, order.len()), false), (255, 0, 0), 0);
            cells.fill.iter().filter(|(x, y, _)| canvas.get(*x, *y).is_some()).count() as f64 / cells.fill.len() as f64
        };
        let (small, large) = (red(0.12), red(0.6));
        assert!((0.1..0.14).contains(&small), "{small}");
        assert!((0.58..0.62).contains(&large), "{large}");
        assert_eq!(count(0.0, 100), 0);
        assert_eq!(count(0.001, 100), 1, "one failure shows");
    }

    #[test]
    fn the_red_on_a_cut_is_its_wedge_and_the_outline_is_never_red() {
        let shape = panel();
        let cells = shape.cells();
        let order = order("CASPER", &cells, corner(&shape, (70.0, 2.0)));
        let mut canvas = Canvas::new(70, 30);
        paint(&mut canvas, &order, (order.len(), false), (255, 0, 0), 0);
        assert!(cells.outline.iter().all(|(x, y, _)| canvas.get(*x, *y).is_none()));
        assert!(cells.fill.iter().all(|(x, y, glyph)| canvas.glyph(*x, *y) == Some(*glyph)), "wedges stay wedges");
    }

    #[test]
    fn it_spreads_a_step_at_a_time_and_recedes_the_same_way_at_once_when_still() {
        let start = Instant::now();
        let mut growth = Growth::default();
        growth.update("BALTHASAR", 10, 100, start, false);
        assert_eq!(growth.shown("BALTHASAR", start).0, 0, "new: none yet");
        growth.update("BALTHASAR", 10, 100, start + STEP * 3, false);
        assert_eq!(growth.shown("BALTHASAR", start + STEP * 3), (3, true), "three steps, the newest flickering");
        assert!(growth.moving(start + STEP * 3));
        growth.update("BALTHASAR", 10, 100, start + STEP * 30, false);
        assert_eq!(growth.shown("BALTHASAR", start + STEP * 33), (10, false));
        growth.update("BALTHASAR", 0, 100, start + STEP * 32, false);
        assert_eq!(growth.shown("BALTHASAR", start + STEP * 32).0, 8, "receding");
        growth.update("BALTHASAR", 0, 600, start + STEP * 33, false);
        assert_eq!(growth.shown("BALTHASAR", start + STEP * 33).0, 38, "a bigger panel: as many again, ten a step");
        growth.update("BALTHASAR", 6, 600, start + STEP * 35, true);
        assert_eq!(growth.shown("BALTHASAR", start + STEP * 35).0, 6, "still: at once");
        assert!(!growth.moving(start + STEP * 40));
    }
}
