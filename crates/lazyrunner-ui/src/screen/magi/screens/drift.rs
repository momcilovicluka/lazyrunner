//! The endpoints (`H`, Tab) in NERV mode: beside each one's name how its p95 stood over the last minutes against its
//! own median then, a cell a stretch, and whether it's in 位相同期 · LOCK now, in 位相ずれ · DRIFT or 位相差 · OUT OF
//! PHASE. The reference is named in the row over the table; a time that isn't known is `?`, and too few requests to
//! judge by say so. What's told and from when on is core's ([`lazyrunner_core::run::drift`]).

use std::collections::HashMap;
use std::sync::Arc;

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::drift::{
    DRIFT_TIMES, Drift, FEWEST, LEAST, Name, OUT_TIMES, STRETCH_SECONDS, STRETCHES, State, Stretch, drifts, window,
};
use lazyrunner_core::run::requests::Endpoint;
use unicode_width::UnicodeWidthStr;

use super::super::super::requests::{Tab, ms, words};
use super::super::super::seg::{Seg, pad, seg, width};
use super::super::super::theme::C;
use super::super::super::{Overlay, Ui, heatmap};
use super::super::labels::Labels;
use super::{labels, pair, plate};

const NAME: (&str, &str) = ("位相", "PHASE");
const LOCK: (&str, &str) = ("位相同期", "LOCK");
const DRIFT: (&str, &str) = ("位相ずれ", "DRIFT");
const OUT: (&str, &str) = ("位相差", "OUT OF PHASE");
/// What's said of an endpoint not judged: not served lately, its times not known, too few of them.
const QUIET: &str = "QUIET";
const UNKNOWN: &str = "TIME UNKNOWN";
const TOO_FEW: &str = "TOO FEW";
/// A stretch's cell, and an endpoint's mark: nothing served, a time not known, a time with no median to go by, and
/// the states'.
const NONE_CELL: &str = "·";
const UNKNOWN_CELL: &str = "?";
const FEW_CELL: &str = "╌";
const LOCK_CELL: &str = "─";
const DRIFT_CELL: &str = "┴";
const OUT_CELL: &str = "╂";
/// The cells before the column, those between the strip and the state's words, and what the words take, in both
/// languages and in English.
const LEAD: usize = 3;
const GAP: usize = 2;
const BOTH_CELLS: usize = 19;
const ENGLISH_CELLS: usize = 12;
const WINDOW_MINUTES: i64 = STRETCHES as i64 * STRETCH_SECONDS / 60;
/// Fewer rows than this have no room for the row that names the reference, so nothing is said by it either.
const ROWS_LEAST: usize = 8;

type Drifts = Arc<HashMap<Name, Drift>>;
/// What they're worked out from: the last request, how many are kept, and the stretch it is.
type Key = (u64, usize, i64);

/// The endpoints' drifts as last worked out.
#[derive(Clone, Debug, Default)]
pub struct Cache(Option<(Key, Drifts)>);

/// Every endpoint's drift while the endpoints tab is open in NERV mode, worked out again only once a request or a
/// stretch is new.
pub fn fresh(ui: &mut Ui, controller: &Controller) -> Option<Drifts> {
    labels(ui)?;
    if !matches!(&ui.overlay, Some(Overlay::Requests(view)) if view.tab == Tab::Endpoints) {
        return None;
    }
    let (requests, span) = (&controller.requests, window(heatmap::now(ui)));
    let key = (requests.seq, requests.items.len(), span.last);
    if let Some((known, found)) = &ui.magi.drift.0
        && *known == key
    {
        return Some(found.clone());
    }
    let found = Arc::new(drifts(requests.items.iter(), span));
    ui.magi.drift = Cache(Some((key, found.clone())));
    Some(found)
}

/// What the tab says of its endpoints' phase this frame.
pub struct Look {
    drifts: Drifts,
    labels: Labels,
}

/// None outside NERV mode, on another tab, without a request or without the room.
pub fn look(ui: &mut Ui, controller: &Controller, rows: usize) -> Option<Look> {
    let drifts = fresh(ui, controller)?;
    let labels = labels(ui)?;
    (rows >= ROWS_LEAST && !controller.requests.items.is_empty()).then_some(Look { drifts, labels })
}

/// How much the column says, the most first; the mark alone is before the method, where every row has room.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Both,
    English,
    Words,
    Mark,
}

impl Form {
    /// What it takes beside a name.
    fn cells(self) -> usize {
        match self {
            Self::Both => LEAD + STRETCHES + GAP + BOTH_CELLS,
            Self::English => LEAD + STRETCHES + GAP + ENGLISH_CELLS,
            Self::Words => LEAD + ENGLISH_CELLS,
            Self::Mark => 0,
        }
    }
}

/// What each endpoint's row says of its phase, beside names of `names` cells at most.
pub struct Column<'a> {
    look: &'a Look,
    form: Form,
    names: usize,
}

impl Look {
    /// The row over the table: what the times are held against, and what the marks mean.
    pub fn legend(&self, cells: usize) -> Vec<Seg> {
        let name = pair(self.labels, NAME);
        let (seconds, minutes) = (STRETCH_SECONDS, WINDOW_MINUTES);
        let row = |reference: String, [lock, drift, out]: [String; 3]| {
            vec![
                seg(format!(" {name}"), C::White),
                seg(format!("   {reference}   "), C::DarkGray),
                seg(format!("{LOCK_CELL} {lock}"), C::Green),
                seg(format!("  {DRIFT_CELL} {drift}"), C::Yellow),
                seg(format!("  {OUT_CELL} {out}"), C::Red),
            ]
        };
        let short = || [LOCK.1.to_string(), DRIFT.1.to_string(), "OUT".to_string()];
        let long =
            || [LOCK.1.into(), format!("{} from {DRIFT_TIMES}×", DRIFT.1), format!("{} from {OUT_TIMES}×", OUT.1)];
        let whose = "against the endpoint's own median of the last";
        let forms = [
            row(format!("each {seconds} s's p95 {whose} {minutes} min, nothing stored"), long()),
            row(format!("each {seconds} s's p95 against its own median of the last {minutes} min"), short()),
        ];
        let least = || row(format!("p95 to its own {minutes} min median"), short());
        forms.into_iter().find(|row| width(row) <= cells).unwrap_or_else(least)
    }

    /// The column with the most to say that leaves the `longest` name whole of the `cells` there are.
    pub fn column(&self, longest: usize, cells: usize) -> Column<'_> {
        let fits = |form: &Form| longest + form.cells() <= cells;
        let form = [Form::Both, Form::English, Form::Words].into_iter().find(fits).unwrap_or(Form::Mark);
        Column { look: self, form, names: longest }
    }

    fn of(&self, endpoint: &Endpoint) -> Option<&Drift> {
        self.drifts.get(&(endpoint.app.clone(), endpoint.method.clone(), endpoint.endpoint.clone()))
    }

    /// The selected endpoint's strip and state, and the median it goes by.
    pub fn details(&self, endpoint: &Endpoint, cells: usize) -> Vec<Vec<Seg>> {
        let drift = self.of(endpoint);
        let (state, ink, _) = told(drift);
        let mut first = strip(drift);
        first.push(seg(format!("{}{}", " ".repeat(GAP), self.words(state, false)), ink));
        let reference = match drift {
            None => format!("no request in the last {WINDOW_MINUTES} min"),
            Some(Drift { timed: 0, .. }) => format!("no time known in the last {WINDOW_MINUTES} min"),
            Some(Drift { median: Some(median), timed, .. }) => {
                format!("its own median of the last {WINDOW_MINUTES} min: {} ms ({timed} requests)", ms(*median))
            }
            Some(Drift { timed, .. }) => {
                let requests = if *timed == 1 { "request" } else { "requests" };
                format!("{timed} {requests} with a time in the last {WINDOW_MINUTES} min: its median takes {LEAST}")
            }
        };
        std::iter::once(first)
            .chain(words(&reference, cells).into_iter().map(|line| vec![seg(line, C::DarkGray)]))
            .collect()
    }

    fn words(&self, state: (&str, &str), english: bool) -> String {
        if english || state.0.is_empty() { state.1.into() } else { plate(self.labels, state) }
    }
}

impl Column<'_> {
    /// Its title, after a name's title padded to `names`.
    pub fn title(&self, name: &str) -> Vec<Seg> {
        let strip = pad(&format!("LAST {WINDOW_MINUTES} MIN"), STRETCHES + GAP);
        let words = match self.form {
            Form::Both | Form::English => format!("{strip}{}", NAME.1),
            Form::Words => NAME.1.into(),
            Form::Mark => return vec![seg(name, C::DarkCyan)],
        };
        vec![seg(format!("{}{}{words}", pad(name, self.names), " ".repeat(LEAD)), C::DarkCyan)]
    }

    /// The endpoint's mark in the gap before its method, where that's all there's room for.
    pub fn mark(&self, endpoint: &Endpoint) -> Option<Seg> {
        let (_, ink, mark) = told(self.look.of(endpoint));
        (self.form == Form::Mark).then(|| seg(format!("{mark} "), ink))
    }

    /// The endpoint's cells, after its `name`.
    pub fn cells(&self, endpoint: &Endpoint, name: &str) -> Vec<Seg> {
        let drift = self.look.of(endpoint);
        let (state, ink, _) = told(drift);
        let words = self.look.words(state, self.form != Form::Both);
        let lead = seg(" ".repeat(self.names.saturating_sub(name.width()) + LEAD), C::Gray);
        match self.form {
            Form::Mark => Vec::new(),
            Form::Words => vec![lead, seg(words, ink)],
            Form::Both | Form::English => std::iter::once(lead)
                .chain(strip(drift))
                .chain([seg(format!("{}{words}", " ".repeat(GAP)), ink)])
                .collect(),
        }
    }
}

/// What an endpoint's state is called, its colour and its mark.
fn told(drift: Option<&Drift>) -> ((&'static str, &'static str), C, &'static str) {
    match drift {
        None => (("", QUIET), C::DarkGray, NONE_CELL),
        Some(Drift { timed: 0, .. }) => (("", UNKNOWN), C::DarkGray, UNKNOWN_CELL),
        Some(Drift { state: None, .. }) => (("", TOO_FEW), C::DarkGray, FEW_CELL),
        Some(Drift { state: Some(State::Lock), .. }) => (LOCK, C::Green, LOCK_CELL),
        Some(Drift { state: Some(State::Drift), .. }) => (DRIFT, C::Yellow, DRIFT_CELL),
        Some(Drift { state: Some(State::Out), .. }) => (OUT, C::Red, OUT_CELL),
    }
}

/// A cell a stretch, oldest first; one with too few requests to judge by has no colour.
fn strip(drift: Option<&Drift>) -> Vec<Seg> {
    let Some(drift) = drift else { return vec![seg(NONE_CELL.repeat(STRETCHES), C::DarkGray)] };
    let cell = |stretch: &Option<Stretch>| {
        let Some(stretch) = stretch else { return seg(NONE_CELL, C::DarkGray) };
        let (glyph, ink) = match (stretch.p95, stretch.state) {
            (None, _) => (UNKNOWN_CELL, C::DarkGray),
            (_, None) => (FEW_CELL, C::DarkGray),
            (_, Some(State::Lock)) => (LOCK_CELL, C::Green),
            (_, Some(State::Drift)) => (DRIFT_CELL, C::Yellow),
            (_, Some(State::Out)) => (OUT_CELL, C::Red),
        };
        seg(glyph, if stretch.count < FEWEST { C::DarkGray } else { ink })
    };
    drift.stretches.iter().map(cell).collect()
}
