//! The deliberation's red mosaic: a rejecting panel eaten by red from one side or corner, one blocky region as in the
//! deliberation scene, never scattered dots. Where it starts and the order it spreads in are seeded by the panel's
//! name, so the same failures always cover the same place, and more of them reach further out from it (every share
//! is one piece, and covers what a smaller one does). It spreads a block at a time and dissolves the same way.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::time::{Duration, Instant};

use super::canvas::{Canvas, ORANGE, Rgb};
use super::layout::Shape;

/// The red spreads (or dissolves) a step this long after the one before - a block, or as many as a panel's whole
/// takes [`STEPS`] steps to - and the newest flickers orange its first moment.
pub const STEP: Duration = Duration::from_millis(25);
pub const STEPS: usize = 60;
pub const FLICKER: Duration = Duration::from_millis(50);
/// A block's pixels across and down: two cells by one.
const BLOCK: i32 = 2;
/// How much the spreading order follows the distance from where it starts, and how much the coarse and the fine
/// noise bend it (blocky, uneven edges).
const COARSE: f64 = 0.55;
const FINE: f64 = 0.2;
/// The coarse noise's patches, in blocks.
const PATCH: (i32, i32) = (3, 2);

/// A block, by its top left pixel.
pub type Block = (i32, i32);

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

/// Where `name`'s red starts in `shape`: a side's middle or a corner, picked and nudged by the name (pixels).
fn anchor(seed: u64, shape: &Shape) -> (f64, f64) {
    const PLACES: [(f64, f64); 8] =
        [(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (1.0, 0.5), (1.0, 1.0), (0.5, 1.0), (0.0, 1.0), (0.0, 0.5)];
    let (ax, ay) = PLACES[(hash(seed, 1, 0) % 8) as usize];
    let nudge = |at: f64, salt: i32| if at == 0.5 { 0.2 + 0.6 * unit(hash(seed, 2, salt)) } else { at };
    let (w, h) = shape.size();
    (f64::from(shape.left) + nudge(ax, 0) * f64::from(w), f64::from(shape.top) + nudge(ay, 1) * f64::from(h))
}

/// The blocks of `shape` (whole cells, any pixel in) in the order the red takes them for `name`: out from where it
/// starts, the next always beside one already taken, so the first so many are always one piece.
pub fn order(name: &str, shape: &Shape) -> Vec<Block> {
    let seed = seed_of(name);
    let top = shape.top.div_euclid(BLOCK) * BLOCK;
    let (columns, rows) = ((shape.right - shape.left + BLOCK - 1) / BLOCK, (shape.bottom - top + BLOCK - 1) / BLOCK);
    let block = |column: i32, row: i32| (shape.left + column * BLOCK, top + row * BLOCK);
    let inside = |(x, y): Block| (0..BLOCK).any(|dy| (0..BLOCK).any(|dx| shape.contains(x + dx, y + dy)));
    let index = |column: i32, row: i32| (row * columns + column) as usize;
    let kept: Vec<bool> = (0..rows)
        .flat_map(|row| (0..columns).map(move |column| (column, row)))
        .map(|(column, row)| inside(block(column, row)))
        .collect();
    let (ax, ay) = anchor(seed, shape);
    let reach = f64::from(shape.size().0).hypot(f64::from(shape.size().1)).max(1.0);
    let cost = |column: i32, row: i32| {
        let (x, y) = block(column, row);
        let near = (f64::from(x + 1) - ax).hypot(f64::from(y + 1) - ay) / reach;
        let coarse = unit(hash(seed, column.div_euclid(PATCH.0) + 1000, row.div_euclid(PATCH.1)));
        let fine = unit(hash(seed, column, row));
        ((near + COARSE * coarse + FINE * fine) * 1e6) as i64
    };
    let Some(start) = (0..rows)
        .flat_map(|row| (0..columns).map(move |column| (column, row)))
        .filter(|(column, row)| kept[index(*column, *row)])
        .min_by_key(|(column, row)| {
            let (x, y) = block(*column, *row);
            ((f64::from(x + 1) - ax).hypot(f64::from(y + 1) - ay) * 1000.0) as i64
        })
    else {
        return Vec::new();
    };
    let mut seen = vec![false; kept.len()];
    let mut frontier = BinaryHeap::from([Reverse((cost(start.0, start.1), start))]);
    seen[index(start.0, start.1)] = true;
    let mut taken = Vec::new();
    while let Some(Reverse((_, (column, row)))) = frontier.pop() {
        taken.push(block(column, row));
        for (next_column, next_row) in [(column - 1, row), (column + 1, row), (column, row - 1), (column, row + 1)] {
            if !(0..columns).contains(&next_column) || !(0..rows).contains(&next_row) {
                continue;
            }
            let at = index(next_column, next_row);
            if kept[at] && !seen[at] {
                seen[at] = true;
                frontier.push(Reverse((cost(next_column, next_row), (next_column, next_row))));
            }
        }
    }
    taken
}

/// How many of `blocks` blocks a `share` of the panel takes (one at least for any share).
pub fn count(share: f64, blocks: usize) -> usize {
    if share <= 0.0 || blocks == 0 {
        return 0;
    }
    ((share.min(1.0) * blocks as f64).round() as usize).clamp(1, blocks)
}

/// Paints the first `shown` of `blocks` inside `shape`, moved `dx` cells: red, the newest orange while it flickers.
pub fn paint(canvas: &mut Canvas, shape: &Shape, blocks: &[Block], shown: (usize, bool), color: Rgb, dx: i32) {
    for (at, (x, y)) in blocks.iter().take(shown.0).enumerate() {
        let ink = if shown.1 && at + 1 == shown.0 { ORANGE } else { color };
        for py in *y..y + BLOCK {
            for px in *x..x + BLOCK {
                if shape.contains(px, py) {
                    canvas.set(px + dx, py, ink);
                }
            }
        }
    }
}

/// A panel's red as it moves: how many blocks show, how many should, of how many, and since when.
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
    /// This frame's red for `panel`: `target` of its `of` blocks. It spreads or dissolves a block a step towards that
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
        let blocks = steps * (of / STEPS).max(1);
        if spread.shown < target {
            spread.shown = (spread.shown + blocks).min(target);
            spread.newest = Some(now);
        } else {
            spread.shown = spread.shown.saturating_sub(blocks).max(target);
        }
        spread.at += STEP * steps as u32;
    }

    /// How many of `panel`'s blocks show, and whether the newest flickers.
    pub fn shown(&self, panel: &str, now: Instant) -> (usize, bool) {
        self.0.get(panel).map_or((0, false), |spread| {
            let flicker = spread.newest.is_some_and(|at| now.saturating_duration_since(at) < FLICKER);
            (spread.shown, flicker && spread.shown <= spread.target)
        })
    }

    /// Whether any red still spreads or dissolves.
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
        Shape { left: 3, top: 5, right: 63, bottom: 45, cut: 12, corners: [false, true, false, true] }
    }

    fn one_piece(blocks: &[Block]) -> bool {
        let all: HashSet<Block> = blocks.iter().copied().collect();
        let Some(first) = blocks.first() else { return true };
        let mut reached = HashSet::from([*first]);
        let mut stack = vec![*first];
        while let Some((x, y)) = stack.pop() {
            for next in [(x - BLOCK, y), (x + BLOCK, y), (x, y - BLOCK), (x, y + BLOCK)] {
                if all.contains(&next) && reached.insert(next) {
                    stack.push(next);
                }
            }
        }
        reached.len() == all.len()
    }

    #[test]
    fn the_red_is_one_piece_at_every_share_and_a_bigger_share_covers_a_smaller_ones() {
        for name in ["BALTHASAR", "MELCHIOR", "CASPER", "ORDERS"] {
            let order = order(name, &panel());
            assert!(order.len() > 200, "{name}: {}", order.len());
            let unique: HashSet<&Block> = order.iter().collect();
            assert_eq!(unique.len(), order.len(), "{name}: every block once");
            for share in [0.05, 0.12, 0.3, 0.5, 0.8, 1.0] {
                let shown = &order[..count(share, order.len())];
                assert!(one_piece(shown), "{name} at {share}");
            }
        }
    }

    #[test]
    fn the_same_name_always_spreads_the_same_way_another_name_elsewhere() {
        assert_eq!(order("BALTHASAR", &panel()), order("BALTHASAR", &panel()));
        let starts: HashSet<Block> = ["BALTHASAR", "MELCHIOR", "CASPER", "ORDERS", "BILLING", "SHOP"]
            .iter()
            .map(|name| order(name, &panel())[0])
            .collect();
        assert!(starts.len() > 1, "not every panel from the same place");
    }

    #[test]
    fn it_starts_at_the_panels_edge() {
        for name in ["BALTHASAR", "MELCHIOR", "CASPER", "ORDERS", "BILLING", "SHOP"] {
            let (x, y) = order(name, &panel())[0];
            let shape = panel();
            let near = |value: i32, low: i32, high: i32| {
                value - low <= shape.cut + BLOCK || high - value <= shape.cut + 2 * BLOCK
            };
            assert!(near(x, shape.left, shape.right) || near(y, shape.top, shape.bottom), "{name}: {x},{y}");
        }
    }

    #[test]
    fn the_share_sets_how_much_is_red() {
        let shape = panel();
        let red = |share: f64| {
            let blocks = order("BALTHASAR", &shape);
            let mut canvas = Canvas::new(70, 25);
            paint(&mut canvas, &shape, &blocks, (count(share, blocks.len()), false), (255, 0, 0), 0);
            shape.pixels().iter().filter(|(x, y)| canvas.get(*x, *y).is_some()).count() as f64
                / shape.pixels().len() as f64
        };
        let (small, large) = (red(0.12), red(0.6));
        assert!((0.08..0.18).contains(&small), "{small}");
        assert!((0.5..0.7).contains(&large), "{large}");
        assert_eq!(count(0.0, 100), 0);
        assert_eq!(count(0.001, 100), 1, "one failure shows");
    }

    #[test]
    fn it_spreads_a_block_a_step_and_dissolves_the_same_way_at_once_when_still() {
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
        assert_eq!(growth.shown("BALTHASAR", start + STEP * 32).0, 8, "dissolving");
        growth.update("BALTHASAR", 0, 600, start + STEP * 33, false);
        assert_eq!(growth.shown("BALTHASAR", start + STEP * 33).0, 38, "a bigger panel: as many again, ten a step");
        growth.update("BALTHASAR", 6, 600, start + STEP * 35, true);
        assert_eq!(growth.shown("BALTHASAR", start + STEP * 35).0, 6, "still: at once");
        assert!(!growth.moving(start + STEP * 40));
    }
}
