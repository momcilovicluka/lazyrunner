//! The deliberation's red mosaic: a rejecting panel eaten by red blocks in uneven rectangles, as in the hacking scene.
//! Each cause (a failed test, a failed build, a crash) is a cluster at a place seeded by its name, so the same failure
//! always lands in the same spot and a run again doesn't move it. The red share of the panel is about the rejected
//! share; clusters pop in a block at a time and dissolve back to green when their cause is gone.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::canvas::{Canvas, ORANGE, Rgb};
use super::poly::Poly;

/// The most clusters a panel shows: past that each takes a bigger share.
pub const MOST: usize = 24;
/// Each block of a cluster pops in this long after the one before (and dissolves as fast); its first moment it
/// flickers orange.
pub const STEP: Duration = Duration::from_millis(70);
pub const FLICKER: Duration = Duration::from_millis(50);
/// A cluster gone dissolves this long after the one before it.
pub const STAGGER: Duration = Duration::from_millis(90);

/// A block of a cluster, in fractions of the panel's bounds: left, top, right, bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block(pub f64, pub f64, pub f64, pub f64);

/// A small random walk from a name: the same name, the same numbers.
struct Seeded(u64);

impl Seeded {
    fn new(seed: &str) -> Self {
        let hash = seed
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
        Self(hash | 1)
    }

    /// The next number in 0..1.
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next()
    }
}

/// The cluster `seed` makes, taking about `area` of the panel: two to four uneven blocks round a seeded place.
pub fn cluster(seed: &str, area: f64) -> Vec<Block> {
    let mut random = Seeded::new(seed);
    let (cx, cy) = (random.between(0.08, 0.92), random.between(0.1, 0.9));
    let count = 2 + (random.next() * 3.0) as usize;
    let each = area.clamp(0.0, 1.0) / count as f64;
    (0..count)
        .map(|_| {
            let wide = random.between(0.6, 1.6);
            let (w, h) = ((each * wide).sqrt() * 1.3, (each / wide).sqrt() * 1.3);
            let (x, y) = (cx + random.between(-0.6, 0.6) * w, cy + random.between(-0.6, 0.6) * h);
            Block((x - w / 2.0).max(0.0), (y - h / 2.0).max(0.0), (x + w / 2.0).min(1.0), (y + h / 2.0).min(1.0))
        })
        .collect()
}

/// The clusters of a panel's causes, sharing `share` of it.
pub fn clusters(causes: &[String], share: f64) -> Vec<(String, Vec<Block>)> {
    let shown = causes.len().min(MOST);
    let each = share / shown.max(1) as f64;
    causes.iter().take(MOST).map(|cause| (cause.clone(), cluster(cause, each))).collect()
}

/// A cluster's life on screen: when it came, and when its cause went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Life {
    pub born: Instant,
    pub gone: Option<Instant>,
}

/// Each panel's clusters and their lives, by the panel's name.
#[derive(Clone, Debug, Default)]
pub struct Lives(HashMap<String, HashMap<String, Life>>);

impl Lives {
    /// This frame's causes of `panel`: new ones are born, missing ones go (and are forgotten once dissolved).
    pub fn update(&mut self, panel: &str, causes: &[String], share: f64, now: Instant) {
        let lives = self.0.entry(panel.to_string()).or_default();
        for cause in causes.iter().take(MOST) {
            let life = lives.entry(cause.clone()).or_insert(Life { born: now, gone: None });
            life.gone = None;
        }
        let shown: Vec<&String> = causes.iter().take(MOST).collect();
        let mut going: Vec<(&String, &mut Life)> =
            lives.iter_mut().filter(|(cause, _)| !shown.contains(cause)).collect();
        going.sort_by_key(|(cause, _)| (*cause).clone());
        for (_, life) in going {
            life.gone.get_or_insert(now);
        }
        let blocks = |cause: &str| cluster(cause, share).len() as u32;
        lives.retain(|cause, life| {
            life.gone.is_none_or(|gone| now.saturating_duration_since(gone) < STEP * blocks(cause) + STAGGER * 8)
        });
    }

    pub fn of(&self, panel: &str) -> Option<&HashMap<String, Life>> {
        self.0.get(panel)
    }

    /// Whether a cluster is still popping in or dissolving.
    pub fn moving(&self, now: Instant) -> bool {
        self.0.values().flat_map(HashMap::values).any(|life| match life.gone {
            Some(gone) => now.saturating_duration_since(gone) < STEP * 4 + STAGGER * 8,
            None => now.saturating_duration_since(life.born) < STEP * 4 + FLICKER,
        })
    }
}

/// How many of a cluster's `count` blocks show at `now`, and whether the newest flickers: popping in a block at a
/// time, dissolving a block at a time `delay` after its cause went (all of them, still).
pub fn shown(life: Option<&Life>, count: usize, delay: Duration, now: Instant, still: bool) -> (usize, bool) {
    let Some(life) = life.filter(|_| !still) else { return (count, false) };
    if let Some(gone) = life.gone {
        let since = now.saturating_duration_since(gone + delay);
        let left = count.saturating_sub((since.as_secs_f64() / STEP.as_secs_f64()) as usize);
        return (if now < gone + delay { count } else { left }, false);
    }
    let since = now.saturating_duration_since(life.born);
    let steps = (since.as_secs_f64() / STEP.as_secs_f64()) as usize;
    let flicker = steps < count && since.saturating_sub(STEP * steps as u32) < FLICKER;
    ((steps + 1).min(count), flicker)
}

/// Paints `blocks` (as many as show) inside `poly`: red, the newest one orange while it flickers.
pub fn paint(canvas: &mut Canvas, poly: &Poly, blocks: &[Block], shown: (usize, bool), color: Rgb) {
    let (left, top, right, bottom) = poly.bounds();
    let (wide, tall) = (right - left, bottom - top);
    for (at, block) in blocks.iter().take(shown.0).enumerate() {
        let ink = if shown.1 && at + 1 == shown.0 { ORANGE } else { color };
        let (x0, y0) = ((left + block.0 * wide).floor() as i32, (top + block.1 * tall).floor() as i32);
        let (x1, y1) = ((left + block.2 * wide).ceil() as i32, (top + block.3 * tall).ceil() as i32);
        for y in y0..y1 {
            for x in x0..x1 {
                if poly.contains((f64::from(x) + 0.5, f64::from(y) + 0.5)) {
                    canvas.set(x, y, ink);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_name_lands_in_the_same_place_and_another_elsewhere() {
        let first = cluster("Orders.Tests.CartTests.Totals(2, 3)", 0.1);
        assert_eq!(first, cluster("Orders.Tests.CartTests.Totals(2, 3)", 0.1), "stable across runs");
        assert_ne!(first, cluster("Orders.Tests.CartTests.Adds", 0.1));
        assert!((2..=4).contains(&first.len()));
        assert!(first.iter().all(|block| block.0 <= block.2 && block.1 <= block.3 && block.2 <= 1.0 && block.3 <= 1.0));
    }

    #[test]
    fn the_red_share_follows_the_share_asked_for() {
        let poly = Poly::chamfered(0.0, 0.0, 60.0, 40.0, 0.0, [false; 4]);
        let red = |share: f64| {
            let causes: Vec<String> = (0..4).map(|at| format!("test {at}")).collect();
            let mut canvas = Canvas::new(60, 20);
            for (_, blocks) in clusters(&causes, share) {
                paint(&mut canvas, &poly, &blocks, (blocks.len(), false), (255, 0, 0));
            }
            (0..40).flat_map(|y| (0..60).map(move |x| (x, y))).filter(|(x, y)| canvas.get(*x, *y).is_some()).count()
                as f64
                / 2400.0
        };
        let (small, large) = (red(0.12), red(0.6));
        assert!(small > 0.04 && small < 0.2, "{small}");
        assert!(large > small * 2.0, "{small} {large}");
    }

    #[test]
    fn clusters_pop_in_block_by_block_and_dissolve_after_their_cause_goes() {
        let born = Instant::now();
        let life = Life { born, gone: None };
        assert_eq!(shown(Some(&life), 3, Duration::ZERO, born, false), (1, true), "the first block, flickering");
        assert_eq!(shown(Some(&life), 3, Duration::ZERO, born + STEP * 5, false), (3, false));
        assert_eq!(shown(Some(&life), 3, Duration::ZERO, born, true), (3, false), "still: all at once");
        let gone = Life { born, gone: Some(born + STEP * 10) };
        assert_eq!(shown(Some(&gone), 3, Duration::ZERO, born + STEP * 11, false).0, 2);
        assert_eq!(shown(Some(&gone), 3, Duration::ZERO, born + STEP * 20, false).0, 0);

        let mut lives = Lives::default();
        lives.update("BALTHASAR", &["a".into(), "b".into()], 0.2, born);
        lives.update("BALTHASAR", &["a".into()], 0.2, born + STEP);
        assert!(lives.of("BALTHASAR").unwrap()["b"].gone.is_some(), "b was fixed");
        lives.update("BALTHASAR", &["a".into()], 0.2, born + Duration::from_secs(5));
        assert!(!lives.of("BALTHASAR").unwrap().contains_key("b"), "and forgotten once dissolved");
    }
}
