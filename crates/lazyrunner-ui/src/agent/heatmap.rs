//! The requests heatmap for an agent (#122): `get_view heatmap` - each endpoint's p95, error rate or request count
//! (`kind`) in columns of `seconds` each, as a matrix, and the starts, builds, switches and alerts of that time.

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::heatmap::{COLUMNS, Grid, Metric, Span, USUAL_ZOOM, ZOOMS, clock};
use serde_json::{Value, json};

use super::Refusal;

/// The most endpoints and moments an answer has: the worst by its `kind`, and the newest.
const MOST_ROWS: usize = 40;
const MOST_MOMENTS: usize = 50;

const HINT: &str = "rows: the worst endpoints first, at most 40 of `endpoints`; columns: when each starts, those without a request left out; a row's values line up with them, \
                    null without a request (p95 in ms, errors in % of status 400 and over); the last column may \
                    still be filling; get_requests lists the requests behind a cell";

/// The grid at `now` (ms since the epoch), and the moments in it.
pub fn view(now: i64, controller: &Controller, args: &Value) -> Result<Value, Refusal> {
    let metric = match args["kind"].as_str() {
        None => Metric::default(),
        Some(wanted) => Metric::ALL.into_iter().find(|metric| metric.name() == wanted).ok_or_else(|| {
            let names = Metric::ALL.map(Metric::name).join(", ");
            ("bad_args", format!("\"kind\" of a heatmap is one of {names}, not '{wanted}'"))
        })?,
    };
    let seconds = match &args["seconds"] {
        Value::Null => ZOOMS[USUAL_ZOOM],
        wanted => wanted.as_i64().filter(|seconds| ZOOMS.contains(seconds)).ok_or_else(|| {
            let zooms = ZOOMS.map(|zoom| zoom.to_string()).join(", ");
            ("bad_args", format!("\"seconds\" is one of {zooms}, not {wanted}"))
        })?,
    };
    let span = Span::ending(now, seconds, COLUMNS);
    let mut grid = Grid::new(controller.requests.items.iter(), span, metric.worst_first());
    let endpoints = grid.rows.len();
    grid.rows.truncate(MOST_ROWS);
    let mut answer = grid.matrix(metric);
    answer["endpoints"] = json!(endpoints);
    let within: Vec<_> =
        controller.moments.items.iter().filter(|moment| span.place(moment.at.as_millisecond()).is_some()).collect();
    let moments: Vec<Value> = within[within.len().saturating_sub(MOST_MOMENTS)..]
        .iter()
        .map(|moment| {
            json!({
                "at": clock(moment.at.as_millisecond()), "kind": moment.kind.name(),
                "app": moment.app, "text": moment.text,
            })
        })
        .collect();
    answer["moments"] = json!(moments);
    if let Some(since) = crate::screen::heatmap::forgotten(controller, &span) {
        answer["kept_since"] = json!(since);
    }
    answer["hint"] = json!(HINT);
    Ok(answer)
}
