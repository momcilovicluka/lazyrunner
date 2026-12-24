//! The requests heatmap's grid (#122): the endpoints served over a span of time, cut into columns of a few seconds -
//! each cell what one endpoint did in one column. As a table to copy and a matrix for agents too.

use std::collections::HashMap;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

use super::requests::{Request, slowest_first};
use crate::time::CLOCK;

/// The seconds a column can take (`+` and `-` step through them), the place of the usual one, and the columns shown
/// where there's room: ten minutes at the usual zoom.
pub const ZOOMS: [i64; 6] = [1, 2, 5, 10, 30, 60];
pub const USUAL_ZOOM: usize = 3;
pub const COLUMNS: usize = 60;

const MILLIS: i64 = 1000;
/// From these statuses on a request failed, and its server did.
const FAILED: u16 = 400;
const SERVER_FAILED: u16 = 500;
/// An empty cell in the copied table, and one whose requests' times aren't known.
const NOTHING: &str = "-";
const UNKNOWN: &str = "?";

/// The requests of each of a row's columns: how long each took (ms, when it's known) and its status.
type Columns = Vec<Vec<(Option<f64>, u16)>>;

/// What the cells show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Metric {
    #[default]
    P95,
    Errors,
    Count,
}

impl Metric {
    pub const ALL: [Self; 3] = [Self::P95, Self::Errors, Self::Count];

    /// Its name for agents, and as they ask for it.
    pub fn name(self) -> &'static str {
        match self {
            Self::P95 => "p95",
            Self::Errors => "errors",
            Self::Count => "count",
        }
    }

    /// Its name on the screen and in the copied table.
    pub fn title(self) -> &'static str {
        match self {
            Self::P95 => "p95 ms",
            Self::Errors => "error rate %",
            Self::Count => "requests",
        }
    }

    /// The one after it (`v`).
    /// The order that puts the rows worst by it first.
    pub fn worst_first(self) -> Sort {
        match self {
            Self::P95 => Sort::WorstP95,
            Self::Errors => Sort::MostErrors,
            Self::Count => Sort::Busiest,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::P95 => Self::Errors,
            Self::Errors => Self::Count,
            Self::Count => Self::P95,
        }
    }
}

/// The rows' order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Busiest,
    WorstP95,
    MostErrors,
}

impl Sort {
    pub const ALL: [Self; 3] = [Self::Busiest, Self::WorstP95, Self::MostErrors];

    pub fn name(self) -> &'static str {
        match self {
            Self::Busiest => "busiest",
            Self::WorstP95 => "worst p95",
            Self::MostErrors => "most errors",
        }
    }

    /// The one after it (`s`).
    pub fn next(self) -> Self {
        match self {
            Self::Busiest => Self::WorstP95,
            Self::WorstP95 => Self::MostErrors,
            Self::MostErrors => Self::Busiest,
        }
    }
}

/// The time the grid covers: `columns` columns of `seconds` each, the last one - still filling - number `last`. A
/// column's number counts from the epoch, so a moment always falls in the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub seconds: i64,
    pub last: i64,
    pub columns: usize,
}

impl Span {
    /// The span ending with the column `now` (ms since the epoch) is in.
    pub fn ending(now: i64, seconds: i64, columns: usize) -> Self {
        Self { seconds, last: now.div_euclid(seconds * MILLIS), columns: columns.max(1) }
    }

    /// Its first column's number.
    pub fn first(&self) -> i64 {
        self.last + 1 - self.columns as i64
    }

    /// The column at `place`, from when until when, in ms since the epoch.
    pub fn bounds(&self, place: usize) -> (i64, i64) {
        let from = (self.first() + place as i64) * self.seconds * MILLIS;
        (from, from + self.seconds * MILLIS)
    }

    /// The place of the column a moment falls in, when it's in the span.
    pub fn place(&self, millis: i64) -> Option<usize> {
        let place = millis.div_euclid(self.seconds * MILLIS) - self.first();
        usize::try_from(place).ok().filter(|place| *place < self.columns)
    }
}

/// What an endpoint did in one column.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell {
    pub count: usize,
    /// The requests that failed (400 and over), and those the server failed (500 and over).
    pub errors: usize,
    pub server_errors: usize,
    /// None when none of its requests' times is known.
    pub p50: Option<f64>,
    pub p95: Option<f64>,
}

impl Cell {
    /// What it shows; none for a time that isn't known.
    pub fn value(&self, metric: Metric) -> Option<f64> {
        match metric {
            Metric::P95 => self.p95,
            Metric::Errors => Some(self.errors as f64 / self.count.max(1) as f64 * 100.0),
            Metric::Count => Some(self.count as f64),
        }
    }

    /// Its value as the table writes it: an error rate too small to round to anything isn't none.
    fn written(&self, metric: Metric) -> String {
        match self.value(metric) {
            None => UNKNOWN.into(),
            Some(value) if metric == Metric::Errors && value > 0.0 && value < 1.0 => "<1".into(),
            Some(value) => format!("{value:.0}"),
        }
    }

    /// Its value as the matrix has it: whole, an error rate to a tenth and never 0 when a request failed.
    fn rounded(&self, metric: Metric) -> Option<f64> {
        const TENTHS: f64 = 10.0;
        self.value(metric).map(|value| match metric {
            Metric::Errors if value > 0.0 => (value * TENTHS).round().max(1.0) / TENTHS,
            _ => value.round(),
        })
    }

    /// Its requests' times summed up: percentiles as the endpoints tab takes them.
    fn of(requests: &[(Option<f64>, u16)]) -> Option<Self> {
        if requests.is_empty() {
            return None;
        }
        let mut times: Vec<f64> = requests.iter().filter_map(|(ms, _)| *ms).collect();
        times.sort_by(f64::total_cmp);
        let percentile = |share: f64| times.get((times.len() as f64 * share).floor() as usize).copied();
        let from = |least: u16| requests.iter().filter(|(_, status)| *status >= least).count();
        let (errors, server_errors) = (from(FAILED), from(SERVER_FAILED));
        Some(Self { count: requests.len(), errors, server_errors, p50: percentile(0.5), p95: percentile(0.95) })
    }
}

/// An endpoint's row: its totals over the span, and its cells, oldest first (none without a request).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub app: String,
    pub method: String,
    pub endpoint: String,
    pub count: usize,
    pub errors: usize,
    /// Its slowest column's p95, when a time is known.
    pub worst_p95: Option<f64>,
    pub cells: Vec<Option<Cell>>,
}

/// The grid, its rows in the order asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub span: Span,
    pub rows: Vec<Row>,
    pub count: usize,
    pub errors: usize,
    /// The requests' times together and how many are known, for their average.
    pub total_ms: f64,
    pub timed: usize,
    /// The most requests in one cell.
    pub busiest: usize,
}

impl Grid {
    /// The requests in `span`, by endpoint and column.
    pub fn new<'a>(requests: impl Iterator<Item = &'a Request>, span: Span, sort: Sort) -> Self {
        let mut places: HashMap<(&str, &str, &str), usize> = HashMap::new();
        let mut found: Vec<(&Request, Columns)> = Vec::new();
        let (mut total_ms, mut timed) = (0.0, 0);
        for request in requests {
            let Some(column) = span.place(request.at.timestamp().as_millisecond()) else { continue };
            let key = (request.app.as_str(), request.method.as_str(), request.endpoint.as_str());
            let row = *places.entry(key).or_insert_with(|| {
                found.push((request, vec![Vec::new(); span.columns]));
                found.len() - 1
            });
            found[row].1[column].push((request.ms, request.status));
            total_ms += request.ms.unwrap_or_default();
            timed += usize::from(request.ms.is_some());
        }
        let mut rows: Vec<Row> = found.into_iter().map(|(request, columns)| row(request, columns)).collect();
        rows.sort_by(|a, b| {
            let first = match sort {
                Sort::Busiest => b.count.cmp(&a.count),
                Sort::WorstP95 => slowest_first(a.worst_p95, b.worst_p95),
                Sort::MostErrors => b.errors.cmp(&a.errors),
            };
            let name = |row: &Row| (row.endpoint.clone(), row.method.clone(), row.app.clone());
            first.then_with(|| b.count.cmp(&a.count)).then_with(|| name(a).cmp(&name(b)))
        });
        let busiest = rows.iter().flat_map(|row| row.cells.iter().flatten()).map(|cell| cell.count).max();
        Self {
            span,
            count: rows.iter().map(|row| row.count).sum(),
            errors: rows.iter().map(|row| row.errors).sum(),
            total_ms,
            timed,
            busiest: busiest.unwrap_or_default(),
            rows,
        }
    }

    /// The columns in which something was served: the table and the matrix leave the others out.
    fn served(&self) -> Vec<usize> {
        (0..self.span.columns).filter(|column| self.rows.iter().any(|row| row.cells[*column].is_some())).collect()
    }

    /// The grid as a text table (`y`), a column's time over its cells; `name` gives an app's name.
    pub fn table(&self, metric: Metric, name: impl Fn(&str) -> String) -> String {
        let columns = self.served();
        let mut lines = vec![vec!["endpoint".to_string(), "app".to_string()]];
        lines[0].extend(columns.iter().map(|column| clock(self.span.bounds(*column).0)));
        lines.extend(self.rows.iter().map(|row| {
            let mut line = vec![format!("{} {}", row.method, row.endpoint), name(&row.app)];
            line.extend(
                columns
                    .iter()
                    .map(|column| row.cells[*column].map_or_else(|| NOTHING.to_string(), |cell| cell.written(metric))),
            );
            line
        }));
        let cells: Vec<usize> = (0..lines[0].len())
            .map(|at| lines.iter().map(|line| line[at].chars().count()).max().unwrap_or_default())
            .collect();
        let mut out = vec![format!("{}, {} s a column", metric.title(), self.span.seconds)];
        out.extend(lines.iter().map(|line| {
            let line: Vec<String> = line
                .iter()
                .zip(&cells)
                .enumerate()
                .map(|(at, (text, cells))| if at < 2 { format!("{text:<cells$}") } else { format!("{text:>cells$}") })
                .collect();
            line.join("  ").trim_end().to_string()
        }));
        out.join("\n")
    }

    /// The grid as a matrix for agents: the columns' times, and each row's values under them (null without a request, or
    /// when their time isn't known).
    pub fn matrix(&self, metric: Metric) -> Value {
        let columns = self.served();
        let times: Vec<String> = columns.iter().map(|column| clock(self.span.bounds(*column).0)).collect();
        let rows: Vec<Value> = self
            .rows
            .iter()
            .map(|row| {
                let values: Vec<Option<f64>> =
                    columns.iter().map(|column| row.cells[*column].and_then(|cell| cell.rounded(metric))).collect();
                json!({
                    "app": row.app, "endpoint": format!("{} {}", row.method, row.endpoint),
                    "count": row.count, "errors": row.errors, "values": values,
                })
            })
            .collect();
        json!({
            "metric": metric.name(),
            "seconds": self.span.seconds,
            "from": clock(self.span.bounds(0).0),
            "to": clock(self.span.bounds(self.span.columns - 1).1),
            "columns": times,
            "rows": rows,
        })
    }
}

fn row(first: &Request, columns: Columns) -> Row {
    let cells: Vec<Option<Cell>> = columns.iter().map(|column| Cell::of(column)).collect();
    let all = || cells.iter().flatten();
    Row {
        app: first.app.clone(),
        method: first.method.clone(),
        endpoint: first.endpoint.clone(),
        count: all().map(|cell| cell.count).sum(),
        errors: all().map(|cell| cell.errors).sum(),
        worst_p95: all().filter_map(|cell| cell.p95).reduce(f64::max),
        cells,
    }
}

/// A moment (ms since the epoch) as the local time of day.
pub fn clock(millis: i64) -> String {
    shown(millis, CLOCK)
}

/// A moment (ms since the epoch) in the local time zone, in `format`.
pub fn shown(millis: i64, format: &str) -> String {
    let at = Timestamp::from_millisecond(millis).unwrap_or_default().to_zoned_datetime(TimeZone::system());
    at.strftime(format).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::requests::{Finished, Requests};

    /// 2026-10-22 09:41:07, wherever the tests run.
    fn start() -> jiff::ZonedDateTime {
        jiff::civil::date(2026, 10, 22).at(9, 41, 7, 0).to_zoned_datetime(TimeZone::system()).unwrap()
    }

    fn requests(served: &[(&str, &str, u16, f64, i64)]) -> Requests {
        let mut requests = Requests::default();
        for (app, path, status, ms, after) in served {
            let request = Finished {
                method: "GET".into(),
                path: (*path).into(),
                status: *status,
                ms: Some(*ms),
                ..Finished::default()
            };
            requests.add(app, request, &start() + jiff::SignedDuration::from_secs(*after));
        }
        requests
    }

    fn sample() -> Requests {
        requests(&[
            ("orders", "/api/orders/1", 200, 10.0, 0),
            ("orders", "/api/orders/2", 200, 30.0, 1),
            ("orders", "/api/orders/3", 200, 20.0, 12),
            ("billing", "/api/invoices/7", 500, 1500.0, 11),
            ("billing", "/api/invoices/8", 404, 5.0, 12),
        ])
    }

    fn grid(requests: &Requests, sort: Sort) -> Grid {
        let now = start().timestamp().as_millisecond() + 15 * MILLIS;
        Grid::new(requests.items.iter(), Span::ending(now, 10, 6), sort)
    }

    #[test]
    fn requests_fall_in_their_endpoints_cells() {
        let grid = grid(&sample(), Sort::Busiest);
        assert_eq!((grid.count, grid.errors, grid.busiest), (5, 2, 2));
        let orders = &grid.rows[0];
        assert_eq!((orders.app.as_str(), orders.count, orders.cells.len()), ("orders", 3, 6));
        // 09:41:00 has two, 09:41:10 one, and 09:41:20 is filling.
        let counts: Vec<usize> = orders.cells.iter().map(|cell| cell.map_or(0, |cell| cell.count)).collect();
        assert_eq!(counts, [0, 0, 0, 2, 1, 0]);
        let first = orders.cells[3].unwrap();
        assert_eq!((first.p50, first.p95), (Some(30.0), Some(30.0)));
        let invoices = grid.rows[1].cells[4].unwrap();
        assert_eq!((invoices.errors, invoices.server_errors), (2, 1));
        assert_eq!(invoices.value(Metric::Errors), Some(100.0));
    }

    #[test]
    fn rows_sort_by_the_busiest_the_slowest_and_the_most_failing() {
        let requests = sample();
        let first = |sort| grid(&requests, sort).rows[0].app.clone();
        assert_eq!(
            Sort::ALL.map(first),
            ["orders".to_string(), "billing".to_string(), "billing".to_string()],
            "count, worst p95, errors"
        );
        assert_eq!(Sort::ALL.map(Sort::next), [Sort::WorstP95, Sort::MostErrors, Sort::Busiest]);
        assert_eq!(Metric::ALL.map(Metric::next), [Metric::Errors, Metric::Count, Metric::P95]);
    }

    #[test]
    fn a_moment_keeps_its_column_as_the_span_moves_on() {
        let span = Span::ending(100_500, 10, 6);
        assert_eq!((span.first(), span.last), (5, 10));
        assert_eq!(span.bounds(5), (100_000, 110_000));
        assert_eq!((span.place(99_999), span.place(100_000)), (Some(4), Some(5)));
        assert_eq!((span.place(49_999), span.place(110_000)), (None, None), "before it and after it");
        assert_eq!(Span::ending(110_000, 10, 6).place(99_999), Some(3), "one to the left");
    }

    #[test]
    fn requests_out_of_the_span_are_left_out() {
        let requests = requests(&[("orders", "/old", 200, 1.0, -300), ("orders", "/new", 200, 1.0, 0)]);
        let grid = grid(&requests, Sort::Busiest);
        assert_eq!(grid.rows.len(), 1);
        assert_eq!(grid.rows[0].endpoint, "/new");
    }

    #[test]
    fn the_table_and_the_matrix_have_the_columns_that_served_something() {
        let grid = grid(&sample(), Sort::Busiest);
        let table = grid.table(Metric::P95, str::to_uppercase);
        let lines: Vec<&str> = table.lines().collect();
        assert_eq!(lines[0], "p95 ms, 10 s a column");
        assert_eq!(lines[1], "endpoint                app      09:41:00  09:41:10");
        assert_eq!(lines[2], "GET /api/orders/{id}    ORDERS         30        20");
        assert_eq!(lines[3], "GET /api/invoices/{id}  BILLING         -      1500");
        let matrix = grid.matrix(Metric::Errors);
        assert_eq!(matrix["columns"], json!(["09:41:00", "09:41:10"]));
        assert_eq!(matrix["rows"][0]["values"], json!([0.0, 0.0]));
        assert_eq!(matrix["rows"][1]["values"], json!([null, 100.0]));
        assert_eq!((&matrix["from"], &matrix["to"]), (&json!("09:40:30"), &json!("09:41:30")));
    }

    #[test]
    fn a_failure_among_many_requests_is_never_none() {
        let cell = |errors, count| Cell { count, errors, ..Cell::default() };
        let said = |cell: Cell| (cell.written(Metric::Errors), cell.rounded(Metric::Errors));
        assert_eq!(said(cell(1, 300)), ("<1".into(), Some(0.3)));
        assert_eq!(said(cell(1, 5000)), ("<1".into(), Some(0.1)));
        assert_eq!(said(cell(1, 3)), ("33".into(), Some(33.3)));
        assert_eq!(said(cell(0, 300)), ("0".into(), Some(0.0)));
    }

    #[test]
    fn requests_whose_time_isnt_known_count_but_never_as_fast_ones() {
        let mut requests = requests(&[("shop", "/cart", 200, 40.0, 0)]);
        for (path, after) in [("/cart", 1), ("/cart", 12), ("/orders", 1)] {
            let request = Finished { method: "GET".into(), path: path.into(), status: 200, ..Finished::default() };
            requests.add("shop", request, &start() + jiff::SignedDuration::from_secs(after));
        }
        let grid = grid(&requests, Sort::WorstP95);
        assert_eq!((grid.count, grid.timed, grid.total_ms), (4, 1, 40.0));
        let cart = &grid.rows[0];
        assert_eq!((cart.endpoint.as_str(), cart.count, cart.worst_p95), ("/cart", 3, Some(40.0)));
        let first = cart.cells[3].unwrap();
        assert_eq!((first.count, first.p50, first.p95), (2, Some(40.0), Some(40.0)));
        assert_eq!(grid.rows[1].worst_p95, None, "no time known: after the others");
        let table = grid.table(Metric::P95, str::to_string);
        assert!(table.lines().nth(2).unwrap().ends_with(" ?"), "{table}");
        assert_eq!(grid.matrix(Metric::P95)["rows"][0]["values"], json!([40.0, null]));
        assert_eq!(grid.matrix(Metric::Count)["rows"][0]["values"], json!([2.0, 1.0]));
    }

    #[test]
    fn nothing_served_is_an_empty_grid() {
        let grid = grid(&Requests::default(), Sort::Busiest);
        assert!(grid.rows.is_empty() && grid.busiest == 0);
        assert_eq!(grid.matrix(Metric::Count)["columns"], json!([]));
        assert_eq!(grid.table(Metric::Count, str::to_string).lines().count(), 2, "its title and its heading");
    }
}
