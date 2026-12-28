//! H's heatmap tab (#122): every endpoint over time - a row each, the busiest first, a column every few seconds of the
//! last minutes, each cell its p95, its error rate or how many requests it served (`v`) - with the starts, builds,
//! switches and alerts on the time axis, so a slow column lines up with its cause. `h j k l` move over the cells, `Enter`
//! lists one's requests, `y` copies the grid as a table.

use std::sync::Arc;
use std::time::Instant;

use jiff::Timestamp;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::format_duration;
use lazyrunner_core::run::heatmap::{COLUMNS, Cell, Grid, Metric, Row, Sort, Span, USUAL_ZOOM, ZOOMS, clock, shown};
use lazyrunner_core::run::moments::{Kind, Moment};
use lazyrunner_core::run::requests::MAX_REQUESTS;
use unicode_width::UnicodeWidthStr;

use super::heatmap_motion::{self as motion, Motion};
use super::heatmap_paint::{self as paint, CLEAN, Spot, UNKNOWN};
use super::icons::{self, Icon};
use super::magi::screens::heatmap as nerv;
use super::mouse::Target;
use super::requests::{self, Tab, Totals, View};
use super::seg::{Seg, focus_row, pad, seg};
use super::theme::C;
use super::{Overlay, Ui, copy};

/// Ctrl+d / Ctrl+u move this many rows.
const PAGE: isize = 10;
/// The least and the most cells the endpoints' names take, and the most a column does.
const NAME_LEAST: usize = 30;
const NAME_MOST: usize = 64;
const WIDEST: usize = 3;
/// The least columns shown, however narrow the screen.
const FEWEST: usize = 10;
/// A row's app and method, before its endpoint.
const APP_CELLS: usize = 8;
const METHOD_CELLS: usize = 6;
/// The least of its endpoint the line about the cursor's cell keeps.
const ENDPOINT_LEAST: usize = 12;
/// The rows under the grid: the cursor's cell, and what happened then.
const FOOT: usize = 2;
/// The space between what the legend says of the grid and of its shades.
const LEGEND_GAP: &str = "   ";
/// The times on the axis: the seconds between two of them, the first that leaves them room, and the space between.
const TICKS: [i64; 12] = [5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200];
const TICK_GAP: usize = 2;
const HOUR_MINUTE: &str = "%H:%M";
const AXIS: &str = "─";
const MINUTE: i64 = 60;
const MILLIS: i64 = 1000;

/// An endpoint, whatever its place: its app, method and endpoint.
type Name = (String, String, String);

/// The tab's state while lazyrunner runs: what its cells show, how it's sorted and zoomed, where its cursor is.
#[derive(Debug)]
pub struct State {
    pub metric: Metric,
    pub sort: Sort,
    pub zoom: usize,
    /// The cursor's row, the endpoint it stays on as the order changes, and its column's number (none: the newest).
    row: usize,
    endpoint: Option<Name>,
    column: Option<i64>,
    /// The first row shown: it moves only when the cursor leaves the rows on the screen.
    top: usize,
    /// The columns the screen last had room for.
    columns: usize,
    cache: Option<(Key, Arc<Grid>)>,
    pub motion: Motion,
    /// The time by the clock at an instant, for tests: none is the clock's own.
    pub clock: Option<(Instant, Timestamp)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            metric: Metric::default(),
            sort: Sort::default(),
            zoom: USUAL_ZOOM,
            row: 0,
            endpoint: None,
            column: None,
            top: 0,
            columns: COLUMNS,
            cache: None,
            motion: Motion::default(),
            clock: None,
        }
    }
}

/// What the grid was made from: it's made again only when one of these changes, not every frame.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    /// The newest request and how many are kept.
    requests: (u64, usize),
    span: Span,
    sort: Sort,
    app: Option<String>,
    filter: String,
}

impl Key {
    /// Whether `other` is the same view of the requests a little later: its new cells came just now.
    fn follows(&self, other: &Self) -> bool {
        let at = |key: &Self| Self {
            requests: (0, 0),
            span: Span { last: 0, ..key.span },
            sort: Sort::default(),
            ..key.clone()
        };
        self.requests.0 >= other.requests.0 && at(self) == at(other)
    }
}

/// How the screen's width is shared out: the endpoints' names, the columns and the cells each takes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Room {
    name: usize,
    columns: usize,
    wide: usize,
}

impl Room {
    fn of(width: usize) -> Self {
        // The names' space before the grid, and the filling column's edge after it.
        let left = width.saturating_sub(NAME_LEAST + 2);
        let wide = (left / COLUMNS).clamp(1, WIDEST);
        let columns = (left / wide).clamp(FEWEST, COLUMNS);
        let name = width.saturating_sub(columns * wide + 2).clamp(NAME_LEAST, NAME_MOST);
        Self { name, columns, wide }
    }
}

pub fn is_open(ui: &Ui) -> bool {
    matches!(&ui.overlay, Some(Overlay::Requests(view)) if view.tab == Tab::Heatmap)
}

/// Whether the grid last drawn had no rows.
pub fn empty(ui: &Ui) -> bool {
    ui.heatmap.cache.as_ref().is_some_and(|(_, grid)| grid.rows.is_empty())
}

/// The tab opens (`Tab` from the spec): the grid develops.
pub fn enter(ui: &mut Ui) {
    let now = ui.now;
    let Some(Overlay::Requests(view)) = &mut ui.overlay else { return };
    (view.tab, view.details) = (Tab::Heatmap, false);
    ui.heatmap.cache = None;
    ui.heatmap.motion.open(now);
}

/// The tab, opened when it isn't (an agent reads it).
pub fn show(ui: &mut Ui) {
    if is_open(ui) {
        return;
    }
    requests::open(ui);
    enter(ui);
}

/// The time by the clock, in ms since the epoch.
pub fn now(ui: &Ui) -> i64 {
    let millis = |at: Timestamp| at.as_millisecond();
    match ui.heatmap.clock {
        Some((instant, at)) => millis(at) + ui.now.saturating_duration_since(instant).as_millis() as i64,
        None => millis(Timestamp::now()),
    }
}

/// The grid as the view filters, sorts and zooms it.
fn grid(ui: &mut Ui, controller: &Controller) -> Arc<Grid> {
    let state = &ui.heatmap;
    let span = Span::ending(now(ui), ZOOMS[state.zoom], state.columns);
    let (app, filter) = match &ui.overlay {
        Some(Overlay::Requests(view)) => (view.app.clone(), view.filter.clone()),
        _ => (None, String::new()),
    };
    let requests = (controller.requests.seq, controller.requests.items.len());
    let key = Key { requests, span, sort: state.sort, app, filter };
    if let Some((_, grid)) = state.cache.as_ref().filter(|(had, _)| *had == key) {
        return grid.clone();
    }
    let wanted = controller
        .requests
        .items
        .iter()
        .filter(|request| requests::wanted((key.app.as_deref(), &key.filter), (&request.app, &request.path)));
    let made = Arc::new(Grid::new(wanted, span, state.sort));
    let moving = super::stack::moving(ui);
    let (state, now) = (&mut ui.heatmap, ui.now);
    if let Some((had, before)) = state.cache.take()
        && moving
        && key.follows(&had)
    {
        state.motion.compare(&before, &made, now);
    }
    state.cache = Some((key, made.clone()));
    made
}

fn name(row: &Row) -> Name {
    (row.app.clone(), row.method.clone(), row.endpoint.clone())
}

/// The cursor's row and column in `grid`: on its endpoint while that's shown, in its column until that has gone by.
fn cursor(state: &State, grid: &Grid) -> (usize, usize) {
    let on = state.endpoint.as_ref().and_then(|on| grid.rows.iter().position(|row| name(row) == *on));
    let row = on.unwrap_or(state.row).min(grid.rows.len().saturating_sub(1));
    let last = grid.span.columns - 1;
    let column = state.column.map_or(last, |number| (number - grid.span.first()).clamp(0, last as i64) as usize);
    (row, column)
}

/// Puts the cursor on a cell; on the newest column it stays there as time goes on.
fn put(ui: &mut Ui, grid: &Grid, (row, column): (usize, usize)) {
    let (now, before) = (ui.now, cursor(&ui.heatmap, grid));
    let state = &mut ui.heatmap;
    state.row = row;
    state.endpoint = grid.rows.get(row).map(name);
    state.column = (column + 1 < grid.span.columns).then(|| grid.span.first() + column as i64);
    let way = (row as isize - before.0 as isize, column as isize - before.1 as isize);
    state.motion.glide(way, now);
}

/// The endpoint the cursor is on: its app, method and endpoint.
pub fn picked(ui: &Ui) -> Option<Name> {
    let (_, grid) = ui.heatmap.cache.as_ref()?;
    grid.rows.get(cursor(&ui.heatmap, grid).0).map(name)
}

/// The tab's own keys; false for one the requests view handles for every tab (`a`, `/`, `c`, `o`, `O`).
pub fn key(ui: &mut Ui, controller: &mut Controller, key: &str) -> bool {
    let grid = grid(ui, controller);
    let (row, column) = cursor(&ui.heatmap, &grid);
    let (rows, columns) = (grid.rows.len(), grid.span.columns);
    let Some(Overlay::Requests(view)) = &mut ui.overlay else { return false };
    let to = match key {
        "Tab" => {
            (view.tab, view.index, view.follow) = (Tab::Requests, 0, true);
            return true;
        }
        "Escape" if !view.filter.is_empty() => {
            view.filter.clear();
            return true;
        }
        "Escape" | "q" | "H" => {
            ui.overlay = None;
            return true;
        }
        "v" => {
            let before = ui.heatmap.metric;
            ui.heatmap.metric = before.next();
            ui.heatmap.motion.wave(before, ui.now);
            return true;
        }
        "s" => {
            // The top row again, whichever endpoint is the worst now.
            let state = &mut ui.heatmap;
            (state.sort, state.row, state.endpoint) = (state.sort.next(), 0, None);
            return true;
        }
        "+" | "=" | "-" => {
            zoom(ui, &grid, key == "-");
            return true;
        }
        "Enter" | "Space" => {
            open_cell(ui, controller, &grid, (row, column));
            return true;
        }
        "y" => {
            copy_table(ui, controller, &grid);
            return true;
        }
        "e" => return true,
        "j" | "DownArrow" => (super::keys::wrapped(row, 1, rows), column),
        "k" | "UpArrow" => (super::keys::wrapped(row, -1, rows), column),
        "Ctrl+D" | "PageDown" => (row.saturating_add_signed(PAGE), column),
        "Ctrl+U" | "PageUp" => (row.saturating_add_signed(-PAGE), column),
        "g" | "<" => (0, column),
        "G" | ">" => (rows, column),
        "h" | "LeftArrow" => (row, column.saturating_sub(1)),
        "l" | "RightArrow" => (row, column + 1),
        "Home" => (row, 0),
        "End" => (row, columns),
        _ => return false,
    };
    put(ui, &grid, (to.0.min(rows.saturating_sub(1)), to.1.min(columns - 1)));
    true
}

/// `+` and `-`: shorter columns, or longer; the cursor stays at its time.
fn zoom(ui: &mut Ui, grid: &Grid, out: bool) {
    let at = cursor(&ui.heatmap, grid).1;
    let state = &mut ui.heatmap;
    let zoom = if out { (state.zoom + 1).min(ZOOMS.len() - 1) } else { state.zoom.saturating_sub(1) };
    if zoom == state.zoom {
        return;
    }
    state.zoom = zoom;
    let from = grid.span.bounds(at).0;
    state.column = state.column.map(|_| from.div_euclid(ZOOMS[zoom] * MILLIS));
}

/// `Enter`: the cell's requests, in the requests tab.
fn open_cell(ui: &mut Ui, controller: &mut Controller, grid: &Grid, (row, column): (usize, usize)) {
    let served = grid.rows.get(row).filter(|row| row.cells[column].is_some());
    let Some(row) = served else {
        let (from, to) = grid.span.bounds(column);
        let said = format!("No requests there from {} to {}.", clock(from), clock(to));
        controller.add_log(said, lazyrunner_core::output::Hue::DarkGray);
        return;
    };
    let Some(Overlay::Requests(view)) = &mut ui.overlay else { return };
    (view.tab, view.index, view.follow, view.errors_only) = (Tab::Requests, 0, true, false);
    view.endpoint = Some(name(row));
    view.window = Some(grid.span.bounds(column));
}

fn copy_table(ui: &Ui, controller: &mut Controller, grid: &Grid) {
    if grid.rows.is_empty() {
        controller.add_log("No requests to copy.", lazyrunner_core::output::Hue::DarkGray);
        return;
    }
    let names: Vec<(String, String)> = controller.apps.iter().map(|app| (app.key.clone(), app.name.clone())).collect();
    let named =
        |key: &str| names.iter().find(|(own, _)| own == key).map_or_else(|| key.to_string(), |(_, name)| name.clone());
    let table = grid.table(ui.heatmap.metric, named);
    copy::put(ui.clipboard, controller, &table, "the heatmap as a table");
}

/// A click puts the cursor on a cell, or on a row by its name; a double click lists the cell's requests.
pub fn click(ui: &mut Ui, controller: &mut Controller, target: Option<Target>, double: bool) -> bool {
    if !is_open(ui) {
        return false;
    }
    let grid = grid(ui, controller);
    let column = cursor(&ui.heatmap, &grid).1;
    let (row, column) = match target {
        Some(Target::Item(row)) => (row, column),
        Some(Target::Chart { app: row, cell }) => (row, cell),
        _ => return false,
    };
    if row >= grid.rows.len() || column >= grid.span.columns {
        return true;
    }
    put(ui, &grid, (row, column));
    if double {
        open_cell(ui, controller, &grid, (row, column));
    }
    true
}

// ---------------------------------------------------------------- the view

fn hint(state: &State) -> String {
    format!(
        " Tab requests · h j k l move · Enter the cell's requests · v shows ({}) · s sort ({}) · + - zoom ({} s) · \
         a app · / filter · y copy as a table · o log · O open in editor · c clear · Esc back",
        state.metric.title(),
        state.sort.name(),
        ZOOMS[state.zoom]
    )
}

pub fn rows(ui: &mut Ui, controller: &Controller, width: usize, height: usize) -> Vec<Vec<Seg>> {
    let room = Room::of(width);
    ui.heatmap.columns = room.columns;
    let grid = grid(ui, controller);
    let Some(Overlay::Requests(view)) = &ui.overlay else { return Vec::new() };
    let totals = Totals { count: grid.count, errors: grid.errors, timed: grid.timed, ms: grid.total_ms };
    let mut out = vec![requests::header(ui.nerd, view, controller, totals, width, ui.cursor())];
    out.extend(super::viewbar::keys(&hint(&ui.heatmap), width));
    out.push(legend(ui, &grid, width));
    if grid.rows.is_empty() {
        out.push(Vec::new());
        out.extend(nothing(view, controller, &grid.span));
        out.resize(height, Vec::new());
        return out;
    }
    out.extend(axis(ui, controller, &grid.span, room));
    let picked = cursor(&ui.heatmap, &grid);
    let foot = FOOT + nerv::plate_rows(ui, height.saturating_sub(out.len() + FOOT), grid.rows.len());
    let shown = height.saturating_sub(out.len() + foot);
    let top = scrolled(ui.heatmap.top, picked.0, shown, grid.rows.len());
    ui.heatmap.top = top;
    out.extend(cells(ui, controller, &grid, picked, (room, top, shown)));
    out.resize(height.saturating_sub(foot), Vec::new());
    if foot > FOOT {
        let said = cell_line(controller, &grid, picked, nerv::plate_room(width));
        let cell = grid.rows.get(picked.0).and_then(|row| row.cells[picked.1].as_ref());
        out.extend(nerv::cell_plate(ui, said, (ui.heatmap.metric, cell, grid.busiest), width));
    } else {
        out.push(cell_line(controller, &grid, picked, width));
    }
    out.push(then_line(ui, controller, &grid, picked.1, width));
    out
}

/// The first of `height` rows shown, when it was `top`: as it was while the cursor's row is on the screen.
fn scrolled(top: usize, row: usize, height: usize, rows: usize) -> usize {
    top.min(row).max((row + 1).saturating_sub(height)).min(rows.saturating_sub(height))
}

/// Why the grid is empty.
fn nothing(view: &View, controller: &Controller, span: &Span) -> Vec<Vec<Seg>> {
    if controller.requests.items.is_empty() {
        let mut out = vec![vec![seg("  No requests yet - they show up here as the apps serve them.", C::DarkGray)]];
        out.extend(requests::silent_apps(controller));
        return out;
    }
    let filtered = if view.app.is_some() || !view.filter.is_empty() { " that match the filters" } else { "" };
    vec![vec![seg(format!("  No requests{filtered} in {}.", last(span)), C::DarkGray)]]
}

/// The time the grid covers, in words.
fn last(span: &Span) -> String {
    let seconds = span.seconds * span.columns as i64;
    if seconds % MINUTE == 0 {
        let minutes = seconds / MINUTE;
        return if minutes == 1 { "the last minute".into() } else { format!("the last {minutes} minutes") };
    }
    format!("the last {}", format_duration(seconds as f64))
}

/// What the cells show, how long a column is, and what each shade means.
fn legend(ui: &Ui, grid: &Grid, width: usize) -> Vec<Seg> {
    let about = format!(" {} · {} s a column", ui.heatmap.metric.title(), grid.span.seconds);
    let covers = format!(" · {}", last(&grid.span));
    let shades = shades(ui, grid);
    let cells = about.width() + covers.width() + LEGEND_GAP.len() + super::seg::width(&shades);
    let covers = if nerv::shortens(ui, cells, width) { String::new() } else { covers };
    [vec![seg(format!("{about}{covers}{LEGEND_GAP}"), C::Gray)], shades].concat()
}

/// What each shade means.
fn shades(ui: &Ui, grid: &Grid) -> Vec<Seg> {
    let metric = ui.heatmap.metric;
    let mut out = Vec::new();
    let said = |says: [&str; 4]| says.map(|says| Some(says.to_string()));
    let says = match metric {
        Metric::P95 => said(["<50", "<200", "<1000", "slower"]),
        Metric::Errors => said(["<10", "<25", "<50", "more"]),
        Metric::Count => {
            nerv::counts(ui, grid.busiest).unwrap_or_else(|| said(["", "", "", &format!("{} at most", grid.busiest)]))
        }
    };
    if metric == Metric::Errors {
        out.push(seg(format!("{CLEAN} none  "), C::DarkGray));
    }
    if metric == Metric::P95 && grid.timed < grid.count {
        out.push(seg(format!("{UNKNOWN} not logged  "), C::DarkGray));
    }
    for (level, says) in says.into_iter().enumerate().filter_map(|(level, says)| Some((level, says?))) {
        out.push(paint::sample(ui, metric, level));
        out.push(seg(if says.is_empty() { " ".to_string() } else { format!(" {says}  ") }, C::DarkGray));
    }
    out
}

/// A moment's mark on the axis.
fn mark(nerd: bool, kind: Kind) -> (&'static str, C) {
    let (icon, color) = match kind {
        Kind::Started | Kind::Restarted => (Icon::Run, C::Green),
        Kind::Built => (Icon::Hammer, C::Blue),
        Kind::BuildFailed => (Icon::Hammer, C::Red),
        Kind::Branch => (Icon::Branch, C::Magenta),
        Kind::Worktree => (Icon::Worktree, C::Magenta),
        Kind::Alert => (Icon::Alert, C::Red),
    };
    (icons::icon(nerd, icon), color)
}

/// The moments in the column at `place`.
fn moments(controller: &Controller, span: Span, place: usize) -> impl Iterator<Item = &Moment> {
    controller.moments.items.iter().filter(move |moment| span.place(moment.at.as_millisecond()) == Some(place))
}

/// The most telling moment of each column, the newest of those, and how many more came in it.
fn marks<'a>(controller: &'a Controller, span: &Span) -> Vec<Option<(&'a Moment, usize)>> {
    let mut marks: Vec<Option<(&Moment, usize)>> = vec![None; span.columns];
    for moment in &controller.moments.items {
        let Some(place) = span.place(moment.at.as_millisecond()) else { continue };
        marks[place] = Some(match marks[place] {
            Some((had, more)) if moment.kind < had.kind => (had, more + 1),
            Some((_, more)) => (moment, more + 1),
            None => (moment, 0),
        });
    }
    marks
}

/// The time axis over the grid: the times, and under them what happened, each a mark in its column (the most telling
/// one where there are more), tagged in NERV mode; one that just came drops onto it.
fn axis(ui: &Ui, controller: &Controller, span: &Span, room: Room) -> [Vec<Seg>; 2] {
    let marks = marks(controller, span);
    let tagged: Vec<Option<nerv::Mark>> = marks
        .iter()
        .map(|marked| marked.map(|(at, more)| nerv::Mark { kind: at.kind, color: mark(ui.nerd, at.kind).1, more }))
        .collect();
    let tags = nerv::tags(ui, &tagged, room.wide);
    let margin = || seg(" ".repeat(room.name + 1), C::DarkGray);
    let (mut times, mut line) = (vec![margin()], vec![margin()]);
    let written = tick_text(span, room.wide);
    for (place, moment) in marks.iter().map(|marked| marked.map(|(moment, _)| moment)).enumerate() {
        let falling = moment.is_some_and(|moment| motion::above(ui, moment.seen));
        let blank: String = written[place * room.wide..(place + 1) * room.wide].iter().collect();
        let marked = moment.map(|moment| {
            let (glyph, color) = mark(ui.nerd, moment.kind);
            seg(pad(glyph, room.wide), color)
        });
        let bare = || match tags.get(place * room.wide..(place + 1) * room.wide) {
            Some(tag) => {
                tag.iter().map(|cell| cell.map_or(seg(AXIS, C::DarkGray), |(c, color)| seg(c, color))).collect()
            }
            None => vec![seg(AXIS.repeat(room.wide), C::DarkGray)],
        };
        let (above, on) = match marked {
            Some(marked) if falling => (marked, bare()),
            Some(marked) => (seg(blank, C::DarkGray), vec![marked]),
            None => (seg(blank, C::DarkGray), bare()),
        };
        times.push(above);
        line.extend(on);
    }
    [times, line]
}

/// The times along the axis, a character a cell: as many as there's room for, each over the column it starts.
fn tick_text(span: &Span, wide: usize) -> Vec<char> {
    let cells = span.columns * wide;
    let format = |tick: i64| if tick % MINUTE == 0 { HOUR_MINUTE } else { lazyrunner_core::time::CLOCK };
    let fits = |tick: &i64| {
        let taken = shown(0, format(*tick)).width() + TICK_GAP;
        tick % span.seconds == 0 && (tick / span.seconds) as usize * wide >= taken
    };
    let mut out = vec![' '; cells];
    let Some(tick) = TICKS.into_iter().find(|tick| fits(tick)) else { return out };
    for place in 0..span.columns {
        let from = span.bounds(place).0;
        if (from / MILLIS) % tick != 0 {
            continue;
        }
        let text: Vec<char> = shown(from, format(tick)).chars().collect();
        let at = place * wide;
        if at + text.len() <= cells {
            out[at..at + text.len()].copy_from_slice(&text);
        }
    }
    out
}

/// The endpoints' rows, `height` of them from `top`.
fn cells(
    ui: &Ui,
    controller: &Controller,
    grid: &Grid,
    picked: (usize, usize),
    (room, top, height): (Room, usize, usize),
) -> Vec<Vec<Seg>> {
    let (rows, columns) = (grid.rows.len(), grid.span.columns);
    let way = motion::way_left(ui);
    let near = |at: usize, way: isize, count: usize| at.saturating_add_signed(way).min(count - 1);
    let on_screen = near(picked.0, way.0, rows).max(top).min((top + height).saturating_sub(1));
    let drawn = (on_screen, near(picked.1, way.1, columns));
    let shape = (height.min(rows), columns);
    let metric = ui.heatmap.metric;
    let edge = paint::edge(ui, metric, motion::glow(ui));
    let shown = grid.rows.iter().enumerate().skip(top).take(height);
    shown
        .map(|(at, row)| {
            let id = motion::id(row);
            let label = label(controller, row, room.name);
            let label = if at == drawn.0 { focus_row(label, room.name) } else { label };
            let mut line: Vec<Seg> = label.into_iter().map(|part| part.at(Target::Item(at))).collect();
            line.push(seg(" ", C::Gray));
            line.extend(row.cells.iter().enumerate().map(|(column, cell)| {
                let spot = Spot {
                    place: (at - top, column),
                    shape,
                    id: (id, grid.span.first() + column as i64),
                    wide: room.wide,
                    cursor: (drawn.0.saturating_sub(top), drawn.1),
                    busiest: grid.busiest,
                };
                paint::cell(ui, &spot, metric, cell.as_ref()).at(Target::Chart { app: at, cell: column })
            }));
            line.push(edge.clone());
            line
        })
        .collect()
}

/// An endpoint's name before its cells, in `width`.
fn label(controller: &Controller, row: &Row, width: usize) -> Vec<Seg> {
    let app = pad(&requests::cut(&requests::app_name(controller, &row.app), APP_CELLS), APP_CELLS);
    let method = pad(&row.method, METHOD_CELLS);
    let before = format!(" {app} {method} ");
    let left = width.saturating_sub(before.width());
    vec![seg(before, C::DarkGray), seg(pad(&requests::cut(&row.endpoint, left), left), C::Gray)]
}

/// The cursor's cell in words: its endpoint, when, how many requests, how long they took and how many the server
/// failed. On a narrow screen it says only when the column starts, and cuts the endpoint, which its row names too.
fn cell_line(controller: &Controller, grid: &Grid, (row, column): (usize, usize), width: usize) -> Vec<Seg> {
    let Some(row) = grid.rows.get(row) else { return Vec::new() };
    let (from, to) = grid.span.bounds(column);
    let app = requests::app_name(controller, &row.app);
    let mut rest = Vec::new();
    match row.cells[column] {
        None => rest.push(seg("no requests", C::DarkGray)),
        Some(Cell { count, server_errors, p50, p95, .. }) => {
            let plural = if count == 1 { "" } else { "s" };
            rest.push(seg(format!("{count} request{plural}"), C::Gray));
            for (name, took) in [("p50", p50), ("p95", p95)] {
                let Some(took) = took else { continue };
                rest.push(seg(format!(" · {name} "), C::DarkGray));
                rest.push(seg(requests::took(took), requests::ms_color(took)));
            }
            if p95.is_none() {
                rest.push(seg(format!(" · {}", requests::lasted(None)), C::DarkGray));
            }
            rest.push(seg(" · ", C::DarkGray));
            rest.push(seg(format!("{server_errors} 5xx"), if server_errors > 0 { C::Red } else { C::DarkGray }));
        }
    }
    let left = width.saturating_sub(rest.iter().map(|part| part.text.width()).sum());
    let whole = format!(" · {app} · {}–{} · ", clock(from), clock(to));
    let fits = whole.width() + ENDPOINT_LEAST <= left;
    let when = if fits { whole } else { format!(" · {app} · {} · ", clock(from)) };
    let endpoint = format!(" {} {}", row.method, row.endpoint);
    let endpoint = requests::cut(&endpoint, left.saturating_sub(when.width()).max(ENDPOINT_LEAST));
    [seg(endpoint, C::White), seg(when, C::DarkGray)].into_iter().chain(rest).collect()
}

/// What happened in the cursor's column, the most telling and then the newest first, and how many more there's no room
/// for; and since when requests are kept, when the grid goes back further.
fn then_line(ui: &Ui, controller: &Controller, grid: &Grid, column: usize, width: usize) -> Vec<Seg> {
    let mut happened: Vec<&Moment> = moments(controller, grid.span, column).collect();
    happened.sort_by_key(|moment| std::cmp::Reverse((moment.kind, moment.at)));
    let since = forgotten(controller, &grid.span);
    if happened.is_empty() {
        let said = |since| format!(" Only the newest {MAX_REQUESTS} requests are kept: since {since}");
        return since.map(|since| seg(said(since), C::DarkGray)).into_iter().collect();
    }
    let kept = since.map_or_else(String::new, |since| format!(" · requests kept since {since}"));
    let more = |count: usize| if count == 0 { String::new() } else { format!(" +{count} more") };
    let mut left = width.saturating_sub(kept.width());
    let mut out = Vec::new();
    for (at, moment) in happened.iter().enumerate() {
        let (glyph, color) = mark(ui.nerd, moment.kind);
        let glyph = format!(" {glyph} ");
        let text = format!("{} {}", clock(moment.at.as_millisecond()), moment.text);
        let room = left.saturating_sub(glyph.width() + more(happened.len() - at - 1).width());
        if at > 0 && text.width() > room {
            out.push(seg(more(happened.len() - at), C::DarkGray));
            break;
        }
        let text = requests::cut(&text, room);
        left = left.saturating_sub(glyph.width() + text.width());
        out.extend([seg(glyph, color), seg(text, C::Gray)]);
    }
    out.push(seg(kept, C::DarkGray));
    out
}

/// Since when requests are kept, when older ones of the span no longer are.
pub fn forgotten(controller: &Controller, span: &Span) -> Option<String> {
    let requests = &controller.requests.items;
    let oldest = requests.front().filter(|_| requests.len() >= MAX_REQUESTS)?.at.timestamp().as_millisecond();
    (oldest > span.bounds(0).0).then(|| clock(oldest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_screen_widens_the_columns_and_a_narrow_one_shows_fewer() {
        assert_eq!(Room::of(160), Room { name: 38, columns: 60, wide: 2 });
        assert_eq!(Room::of(120), Room { name: 58, columns: 60, wide: 1 });
        assert_eq!(Room::of(80), Room { name: 30, columns: 48, wide: 1 });
        assert_eq!(Room::of(20).columns, FEWEST, "never none");
    }

    #[test]
    fn the_rows_scroll_only_when_the_cursor_leaves_the_screen() {
        assert_eq!(scrolled(0, 9, 10, 40), 0, "its last row");
        assert_eq!(scrolled(0, 10, 10, 40), 1);
        assert_eq!(scrolled(20, 25, 10, 40), 20);
        assert_eq!(scrolled(20, 19, 10, 40), 19);
        assert_eq!(scrolled(35, 39, 10, 40), 30, "no gap at the end");
        assert_eq!(scrolled(35, 0, 10, 3), 0, "all of them fit");
    }

    #[test]
    fn the_times_leave_room_for_each_other() {
        for (zoom, seconds) in ZOOMS.into_iter().enumerate() {
            for wide in 1..=WIDEST {
                let text: String = tick_text(&Span::ending(1_000_000_000, seconds, COLUMNS), wide).iter().collect();
                assert_eq!(text.chars().count(), COLUMNS * wide);
                let times: Vec<&str> = text.split_whitespace().collect();
                assert!(!times.is_empty(), "zoom {zoom}, {wide} wide");
                assert!(times.iter().all(|time| matches!(time.len(), 5 | 8)), "{times:?}");
            }
        }
    }

    #[test]
    fn a_later_view_of_the_same_requests_follows_the_one_before() {
        let key = |seq, last, filter: &str| Key {
            requests: (seq, 1),
            span: Span { seconds: 10, last, columns: COLUMNS },
            sort: Sort::Busiest,
            app: None,
            filter: filter.into(),
        };
        assert!(key(2, 5, "").follows(&key(1, 4, "")));
        assert!(!key(2, 5, "/api").follows(&key(1, 4, "")), "another filter shows other requests, not new ones");
    }
}
