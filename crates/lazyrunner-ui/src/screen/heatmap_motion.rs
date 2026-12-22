//! What moves on the requests heatmap (#122): the grid developing like a photo as it opens, a new cell fading in, a
//! 5xx's flare, the wave as `v` recolours the cells, the cursor's glide, the filling edge's glow and a marker dropping
//! onto the axis. None of it with reduced motion: the cells take their colour at once.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use lazyrunner_core::run::heatmap::{Grid, Metric, Row};

use super::Ui;
use super::jobs_motion::{into, phase};
use super::motion::{BAR_STEP, ease};

/// How long the grid takes to develop, and each cell of it.
const DEVELOP: Duration = Duration::from_millis(300);
const DEVELOP_CELL: Duration = Duration::from_millis(80);
/// How long a new cell fades in, and a 5xx's flare settles.
const FADE: Duration = Duration::from_millis(200);
const FLARE: Duration = Duration::from_millis(250);
/// How long `v`'s wave crosses the grid, and the part of that a cell takes to change.
const WAVE: Duration = Duration::from_millis(250);
const WAVE_CELL: f64 = 0.3;
/// How long a marker drops, and where in that it lands, bounces and lands for good.
const DROP: Duration = Duration::from_millis(320);
const LANDS: f64 = 0.45;
const BOUNCES: f64 = 0.6;
const RESTS: f64 = 0.8;
/// The filling edge glows and dims once in this long.
const GLOW: Duration = Duration::from_millis(1600);
/// A longer way than this many cells the cursor jumps, as the selection bar does.
const MOST_GLIDED: isize = 4;

/// Which cell: its row's id and its column's number since the epoch.
type CellId = (u64, i64);

/// When each thing that moves began.
#[derive(Debug, Default)]
pub struct Motion {
    opened: Option<Instant>,
    /// `v`: when, and what the cells showed before.
    waved: Option<(Instant, Metric)>,
    appeared: HashMap<CellId, Instant>,
    flared: HashMap<CellId, Instant>,
    /// The cursor's way when it last moved: the rows and columns it had to go, and when.
    glide: Option<(isize, isize, Instant)>,
}

impl Motion {
    pub fn open(&mut self, now: Instant) {
        *self = Self { opened: Some(now), ..Self::default() };
    }

    pub fn wave(&mut self, from: Metric, now: Instant) {
        self.waved = Some((now, from));
    }

    /// The cursor moved by `rows` and `columns`: it glides there from where it was drawn.
    pub fn glide(&mut self, (rows, columns): (isize, isize), now: Instant) {
        let (rows_left, columns_left) = self.left(now);
        let way = (rows_left - rows, columns_left - columns);
        let near = way.0.abs() <= MOST_GLIDED && way.1.abs() <= MOST_GLIDED;
        self.glide = near.then_some((way.0, way.1, now));
    }

    /// How far from its cell the cursor still is.
    fn left(&self, now: Instant) -> (isize, isize) {
        let Some((rows, columns, at)) = self.glide else { return (0, 0) };
        let steps = (now.saturating_duration_since(at).as_secs_f64() / BAR_STEP.as_secs_f64()) as isize;
        let left = |way: isize| way.signum() * (way.abs() - steps).max(0);
        (left(rows), left(columns))
    }

    /// The same endpoints and columns with new requests in them: the cells that weren't there fade in, those with a new
    /// 5xx flare.
    pub fn compare(&mut self, before: &Grid, after: &Grid, now: Instant) {
        self.appeared.retain(|_, at| now.saturating_duration_since(*at) < FADE);
        self.flared.retain(|_, at| now.saturating_duration_since(*at) < FLARE);
        let had: HashMap<u64, &Row> = before.rows.iter().map(|row| (id(row), row)).collect();
        for row in &after.rows {
            let id = id(row);
            let old = had.get(&id);
            for (column, cell) in row.cells.iter().enumerate() {
                let Some(cell) = cell else { continue };
                let number = after.span.first() + column as i64;
                let place = usize::try_from(number - before.span.first()).ok();
                let was = place.and_then(|place| old?.cells.get(place).copied().flatten());
                if was.is_none() {
                    self.appeared.insert((id, number), now);
                }
                if cell.server_errors > was.map_or(0, |was| was.server_errors) {
                    self.flared.insert((id, number), now);
                }
            }
        }
    }
}

/// A row's id: its app, method and endpoint, whatever its place.
pub fn id(row: &Row) -> u64 {
    let mut hasher = DefaultHasher::new();
    (&row.app, &row.method, &row.endpoint).hash(&mut hasher);
    hasher.finish()
}

/// Where the cursor is drawn on its way to its cell, from there.
pub fn way_left(ui: &Ui) -> (isize, isize) {
    if super::stack::moving(ui) { ui.heatmap.motion.left(ui.now) } else { (0, 0) }
}

/// How far a cell has developed since the grid opened, 0 to 1: at random, a hotter one later and the hottest last.
pub fn developed(ui: &Ui, cell: CellId, heat: f64) -> f64 {
    let Some(opened) = ui.heatmap.motion.opened.filter(|_| into(ui, ui.heatmap.motion.opened, DEVELOP).is_some())
    else {
        return 1.0;
    };
    let mut hasher = DefaultHasher::new();
    cell.hash(&mut hasher);
    let chance = hasher.finish() as f64 / u64::MAX as f64;
    let turn = chance + (1.0 - chance) * heat;
    let starts = (DEVELOP - DEVELOP_CELL).mul_f64(turn);
    let since = ui.now.saturating_duration_since(opened);
    since.checked_sub(starts).map_or(0.0, |since| (since.as_secs_f64() / DEVELOP_CELL.as_secs_f64()).min(1.0))
}

/// How far a cell that just got its first request has faded in, while it does.
pub fn fading(ui: &Ui, cell: CellId) -> Option<f64> {
    into(ui, ui.heatmap.motion.appeared.get(&cell).copied(), FADE).map(ease)
}

/// How far a cell's flare has settled, while it does.
pub fn flaring(ui: &Ui, cell: CellId) -> Option<f64> {
    into(ui, ui.heatmap.motion.flared.get(&cell).copied(), FLARE).map(ease)
}

/// While `v`'s wave crosses the grid, from the top left to the bottom right: what the cells showed before, and how far
/// the cell at `place` of a grid of `shape` has changed from it.
pub fn waving(ui: &Ui, place: (usize, usize), shape: (usize, usize)) -> Option<(Metric, f64)> {
    let (at, from) = ui.heatmap.motion.waved?;
    let through = into(ui, Some(at), WAVE)?;
    let far = (place.0 + place.1) as f64 / (shape.0 + shape.1).saturating_sub(2).max(1) as f64;
    Some((from, ((through - far * (1.0 - WAVE_CELL)) / WAVE_CELL).clamp(0.0, 1.0)))
}

/// Whether a marker that came at `seen` is still above the axis: it falls, lands, bounces and lands again.
pub fn above(ui: &Ui, seen: Instant) -> bool {
    into(ui, Some(seen), DROP).is_some_and(|through| through < LANDS || (BOUNCES..RESTS).contains(&through))
}

/// How brightly the filling column's edge glows, 0 to 1; none when nothing moves.
pub fn glow(ui: &Ui) -> Option<f64> {
    super::stack::moving(ui).then(|| (1.0 - (phase(ui, GLOW) * std::f64::consts::TAU).cos()) / 2.0)
}

/// Whether the heatmap moves: its edge glows as long as it's open and has a row.
pub fn animating(ui: &Ui) -> bool {
    super::heatmap::is_open(ui) && super::stack::moving(ui) && !super::heatmap::empty(ui)
}
