//! H: the HTTP requests the apps served, newest (or slowest) first, or summed up per endpoint: count, errors,
//! average, 95th percentile, slowest. Errors only, one app, a path filter; y copies a row, w opens a GET request.
//! Enter (or Space) shows the selected row's details in a panel on the right: a request's log lines, database
//! commands and how it compares with its endpoint; an endpoint's times, statuses, slowest and failing requests.

use std::sync::mpsc::{TryRecvError, channel};

use crossterm::event::KeyEvent;
use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::event_filter::Followed;
use lazyrunner_core::run::heatmap::clock;
use lazyrunner_core::run::requests::{self, Endpoint, REPLAYABLE, Request, Source, Times, endpoints, slowest_first};
use unicode_width::UnicodeWidthStr;

use super::columns::{contains_ignore_case, fit, line_color};
use super::icons::{self, Icon};
use super::magi::labels::Labels;
use super::magi::screens::{self as nerv_screens, drift, requests as nerv};
use super::mouse::Target;
use super::seg::{Seg, aim, focus_row, on, pad, seg, take_cells};
use super::theme::C;
use super::{Overlay, Ui, copy};

/// Ctrl+d / Ctrl+u move this far.
const PAGE: usize = 10;
/// Responses this slow are yellow, and this slow red.
const SLOW_MS: f64 = 1000.0;
const VERY_SLOW_MS: f64 = 3000.0;
/// The app's name in a row, at most.
const APP_CELLS: usize = 8;
/// What the rows take besides the path (requests) and the endpoint (endpoints).
const REQUEST_FIXED: usize = 46;
const ENDPOINT_FIXED: usize = 57;
const SORTS: [&str; 2] = ["time", "slowest"];
/// The details panel takes at least this many columns; on a screen too narrow for it the selected request fits the
/// last row.
const PANEL_MIN: usize = 40;
/// The list's share of a wide screen, in twentieths, and the least room it leaves the path (or endpoint).
const LIST_SHARE: usize = 9;
const LIST_PATH: usize = 20;
/// A log line wraps onto this many rows at most.
const LOG_WRAP: usize = 4;
/// An endpoint's slowest and failing requests listed, at most.
const LISTED: usize = 5;
/// An endpoint's latest request times in its sparkline, at most.
const SPARK_MAX: usize = 60;
/// The repeated query in an N+1's details, at most.
const N_PLUS_ONE_SQL: usize = 160;
/// An endpoint with fewer requests isn't compared with.
const USUAL_MIN: usize = 5;
/// A time that isn't known, in a table.
const UNKNOWN: &str = "-";
/// What a request read from an access line has no more to say of.
const ACCESS_LINE: &str = "From its app's access line, which says no more: not what it sent and returned, what it logged \
                           or its database commands.";
/// What a request's details say of one read from its app's structured events.
const FROM_EVENTS: &str = " · from its events";
const SPARKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
/// The endpoints' names' title.
const ENDPOINT: &str = "ENDPOINT";
const ENDPOINT_SORTS: [&str; 5] = ["total", "avg", "max", "count", "errors"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Requests,
    Endpoints,
    /// The running .NET apps' endpoints from their OpenAPI documents (#100).
    Spec,
    /// Every endpoint over time (#122).
    Heatmap,
}

/// What the view shows: the tab, the selected row, the filters and the sort.
#[derive(Clone, Debug)]
pub struct View {
    pub tab: Tab,
    pub index: usize,
    /// The top row follows new requests; any other row stays on its request (`selected`) as new ones arrive.
    pub follow: bool,
    pub selected: u64,
    pub errors_only: bool,
    /// Only this app's requests (its key).
    pub app: Option<String>,
    pub sort: usize,
    pub endpoint_sort: usize,
    pub filter: String,
    pub typing: bool,
    /// The details panel is open (Enter / Space).
    pub details: bool,
    /// Only one endpoint's requests (l on its row): app, method and endpoint; and its row, to go back to (h).
    pub endpoint: Option<(String, String, String)>,
    /// Only the requests of one of the heatmap's cells (Enter on it): from when until when, in ms since the epoch.
    pub window: Option<(i64, i64)>,
    pub endpoint_row: usize,
    /// y on a request: the box asking what to copy it as is open, on this choice.
    pub copying: Option<usize>,
    /// `m`: the request others are compared with (#38), by its seq.
    pub baseline: Option<u64>,
    /// `u`: the URL being edited before the request is sent again; `]` `[`: the picked bar of its timeline (#97).
    pub url_edit: Option<String>,
    pub bar: Option<usize>,
    /// The spec tab's picked endpoint, and the one being filled in to send (#100).
    pub spec_index: usize,
    pub form: Option<super::spec::Form>,
}

/// What `y` copies a request as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyAs {
    Row,
    Curl,
    PowerShell,
    CurlExe,
    Http,
    Fetch,
    Url,
}

/// y's choices: what, its key, and how the box and the log say it.
const COPY_AS: [(CopyAs, &str, &str, &str); 7] = [
    (CopyAs::Row, "y", "the row, as it reads", "the selected row"),
    (CopyAs::Curl, "c", "curl - bash, zsh, Git Bash", "curl"),
    (CopyAs::PowerShell, "p", "PowerShell - Invoke-WebRequest", "PowerShell"),
    (CopyAs::CurlExe, "w", "curl.exe - Windows cmd", "curl.exe"),
    (CopyAs::Http, "h", ".http - REST Client, Rider, Visual Studio", "an .http request"),
    (CopyAs::Fetch, "f", "fetch - JavaScript", "fetch"),
    (CopyAs::Url, "u", "the URL", "a URL"),
];

impl Default for View {
    fn default() -> Self {
        Self {
            tab: Tab::Requests,
            index: 0,
            follow: true,
            selected: 0,
            errors_only: false,
            app: None,
            sort: 0,
            endpoint_sort: 0,
            filter: String::new(),
            typing: false,
            details: false,
            endpoint: None,
            window: None,
            endpoint_row: 0,
            copying: None,
            baseline: None,
            url_edit: None,
            bar: None,
            spec_index: super::spec::FIRST_OP,
            form: None,
        }
    }
}

/// H.
pub fn open(ui: &mut Ui) {
    ui.overlay = Some(Overlay::Requests(Box::default()));
}

/// The request whose details are open, to follow through the events - when its log says its RequestId or its trace.
pub fn followed(ui: &Ui, controller: &Controller) -> Option<Followed> {
    let Some(Overlay::Requests(view)) = &ui.overlay else { return None };
    let picked = (view.details && view.tab == Tab::Requests).then(|| shown(view, controller).get(view.index).copied());
    Followed::request(picked.flatten()?)
}

/// The request the view is on, in its list or its details.
pub(super) fn picked<'a>(view: &View, controller: &'a Controller) -> Option<&'a Request> {
    shown(view, controller).get(view.index).copied().filter(|_| view.tab == Tab::Requests)
}

/// The requests the filters let through, newest (or slowest) first.
fn shown<'a>(view: &View, controller: &'a Controller) -> Vec<&'a Request> {
    let mut list: Vec<&Request> = controller
        .requests
        .items
        .iter()
        .rev()
        .filter(|request| !view.errors_only || request.status >= 400)
        .filter(|request| wanted((view.app.as_deref(), &view.filter), (&request.app, &request.path)))
        .filter(|request| {
            view.window.is_none_or(|(from, to)| (from..to).contains(&request.at.timestamp().as_millisecond()))
        })
        .filter(|request| {
            view.endpoint.as_ref().is_none_or(|(app, method, endpoint)| {
                request.app == *app && request.method == *method && request.endpoint == *endpoint
            })
        })
        .collect();
    if SORTS[view.sort] == "slowest" {
        list.sort_by(|a, b| slowest_first(a.ms, b.ms));
    }
    list
}

/// Whether the app picked (`a`) and the path filter (`/`) let a request to `path` of `app` through.
pub(super) fn wanted((only, filter): (Option<&str>, &str), (app, path): (&str, &str)) -> bool {
    only.is_none_or(|only| only == app) && (filter.is_empty() || contains_ignore_case(path, filter))
}

/// Where `endpoint` is in the view's Endpoints tab.
pub(super) fn endpoint_index(view: &View, controller: &Controller, endpoint: &Endpoint) -> Option<usize> {
    let key = |row: &Endpoint| (row.app.clone(), row.method.clone(), row.endpoint.clone());
    summed(view, controller).iter().position(|row| key(row) == key(endpoint))
}

/// The shown requests per endpoint, by the chosen sort (the most first).
fn summed(view: &View, controller: &Controller) -> Vec<Endpoint> {
    let mut list = endpoints(shown(&View { sort: 0, ..view.clone() }, controller).into_iter());
    let time = |endpoint: &Endpoint, of: fn(Times) -> f64| endpoint.times.map(of);
    let key = |endpoint: &Endpoint| match ENDPOINT_SORTS[view.endpoint_sort] {
        "avg" => time(endpoint, |times| times.avg),
        "max" => time(endpoint, |times| times.max),
        "count" => Some(endpoint.count as f64),
        "errors" => Some(endpoint.errors as f64),
        _ => time(endpoint, |times| times.total),
    };
    list.sort_by(|a, b| slowest_first(key(a), key(b)).then(b.count.cmp(&a.count)));
    list
}

/// Tab requests / endpoints / spec / heatmap, j k choose, Enter / Space details, l an endpoint's requests (h, Esc back
/// to it), v errors only, a app, s sort, / filter by path, y copy (a request: as the row, curl, PowerShell, ...), p profile its app, .
/// send a GET again, w open a GET request, o the app's log, O its place in code, c clear (asked first), Esc the details
/// or back, q / H back; false for a key it doesn't use.
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) -> bool {
    let spec = matches!(&ui.overlay, Some(Overlay::Requests(view)) if view.tab == Tab::Spec && view.form.is_none());
    let Some(Overlay::Requests(view)) = &mut ui.overlay else { return false };
    if spec && !view.typing {
        match name {
            "/" => view.typing = true,
            "Escape" if !view.filter.is_empty() => view.filter.clear(),
            _ => return super::spec::key(ui, controller, name, key),
        }
        view.spec_index = super::spec::FIRST_OP;
        return true;
    }
    if matches!(&ui.overlay, Some(Overlay::Requests(view)) if view.tab == Tab::Spec && view.form.is_some()) {
        return super::spec::key(ui, controller, name, key);
    }
    let Some(Overlay::Requests(view)) = &mut ui.overlay else { return false };
    if view.typing {
        match name {
            "Escape" => {
                view.filter.clear();
                view.typing = false;
            }
            "Enter" => view.typing = false,
            "Backspace" => {
                view.filter.pop();
            }
            _ => view.filter.extend(super::keys::typed(key)),
        }
        (view.index, view.follow, view.spec_index) = (0, true, super::spec::FIRST_OP);
        return true;
    }
    if let Some(path) = view.url_edit.as_mut() {
        match name {
            "Escape" => view.url_edit = None,
            "Enter" => {
                let path = path.clone();
                let request = shown(view, controller).get(view.index).map(|request| (*request).clone());
                (view.url_edit, view.index, view.follow) = (None, 0, true);
                if let Some(request) = request {
                    send_again(ui, controller, &request, &path);
                }
            }
            "Backspace" => {
                path.pop();
            }
            _ => path.extend(super::keys::typed(key)),
        }
        return true;
    }
    if let Some(at) = view.copying {
        let at = at.min(COPY_AS.len() - 1);
        let kind = match name {
            "Escape" | "q" => None,
            "j" | "DownArrow" => {
                view.copying = Some(super::keys::wrapped(at, 1, COPY_AS.len()));
                return true;
            }
            "k" | "UpArrow" => {
                view.copying = Some(super::keys::wrapped(at, -1, COPY_AS.len()));
                return true;
            }
            "Enter" | "Space" => Some(COPY_AS[at].0),
            other => match COPY_AS.iter().find(|(_, key, ..)| *key == other) {
                Some((kind, ..)) => Some(*kind),
                None => return true,
            },
        };
        view.copying = None;
        if let Some(kind) = kind {
            let view = view.clone();
            copy_as(ui, controller, &view, kind);
        }
        return true;
    }
    if view.tab == Tab::Heatmap && super::heatmap::key(ui, controller, name) {
        return true;
    }
    let Some(Overlay::Requests(view)) = &mut ui.overlay else { return false };
    let count = match view.tab {
        Tab::Requests => shown(view, controller).len(),
        Tab::Endpoints => summed(view, controller).len(),
        Tab::Spec | Tab::Heatmap => 0,
    };
    match name {
        "Escape" if view.bar.is_some() => view.bar = None,
        "Escape" if view.details => view.details = false,
        "]" | "[" if view.tab == Tab::Requests && view.details => {
            let Some(request) = shown(view, controller).get(view.index).map(|request| (*request).clone()) else {
                return true;
            };
            let count = super::request_waterfall::timed_count(controller, &request);
            view.bar = match (view.bar, name) {
                (_, _) if count == 0 => None,
                (None, "]") => Some(0),
                (None, _) => Some(count - 1),
                (Some(bar), "]") => Some((bar + 1).min(count - 1)),
                (Some(bar), _) => Some(bar.saturating_sub(1)),
            };
        }
        "Enter" if view.details && view.bar.is_some() => {
            let request = shown(view, controller).get(view.index).map(|request| (*request).clone());
            let line = request.and_then(|request| {
                super::request_waterfall::bar_line(controller, &request, view.bar.unwrap_or_default())
            });
            if let Some((app, number)) = line {
                ui.overlay = None;
                super::marks::go_to(ui, controller, app, number);
            }
        }
        "u" if view.tab == Tab::Requests => {
            view.url_edit = shown(view, controller).get(view.index).map(|request| request.path.clone());
        }
        "Escape" | "h" | "LeftArrow" | "Tab" if view.endpoint.is_some() => back_to_endpoints(view),
        "Escape" if !view.filter.is_empty() => {
            view.filter.clear();
            (view.index, view.follow) = (0, true);
        }
        "Escape" | "q" | "H" => ui.overlay = None,
        "Enter" | "Space" => view.details = !view.details,
        "l" | "RightArrow" if view.tab == Tab::Endpoints => {
            let Some(endpoint) = summed(view, controller).into_iter().nth(view.index) else { return true };
            view.endpoint = Some((endpoint.app, endpoint.method, endpoint.endpoint));
            view.endpoint_row = view.index;
            view.tab = Tab::Requests;
            (view.index, view.follow) = (0, true);
        }
        "Tab" => {
            view.tab = match view.tab {
                Tab::Requests => Tab::Endpoints,
                Tab::Endpoints => Tab::Spec,
                Tab::Spec | Tab::Heatmap => Tab::Requests,
            };
            (view.index, view.follow) = (0, true);
        }
        "j" | "DownArrow" => step(view, controller, 1, count),
        "k" | "UpArrow" => step(view, controller, -1, count),
        "Ctrl+D" | "PageDown" => step(view, controller, PAGE as isize, count),
        "Ctrl+U" | "PageUp" => step(view, controller, -(PAGE as isize), count),
        "g" | "Home" | "<" => (view.index, view.follow) = (0, true),
        "G" | "End" | ">" => step(view, controller, count as isize, count),
        "v" | "e" => {
            view.errors_only = !view.errors_only;
            (view.index, view.follow) = (0, true);
        }
        "a" => {
            let apps: Vec<String> =
                controller.apps.iter().filter(|app| app.traits().counts_requests).map(|app| app.key.clone()).collect();
            let at = view.app.as_ref().and_then(|app| apps.iter().position(|key| key == app));
            view.app = match at {
                None => apps.first().cloned(),
                Some(at) => apps.get(at + 1).cloned(),
            };
            (view.index, view.follow) = (0, true);
        }
        "s" => {
            match view.tab {
                Tab::Requests => view.sort = (view.sort + 1) % SORTS.len(),
                Tab::Endpoints => view.endpoint_sort = (view.endpoint_sort + 1) % ENDPOINT_SORTS.len(),
                Tab::Spec | Tab::Heatmap => {}
            }
            (view.index, view.follow) = (0, true);
        }
        "/" => view.typing = true,
        "c" => ask_clear(ui, controller),
        "y" if view.tab == Tab::Requests && count > 0 => view.copying = Some(0),
        "y" => {
            let view = view.clone();
            copy_row(ui, controller, &view);
        }
        "C" if view.tab == Tab::Requests => {
            let Some(request) = shown(view, controller).get(view.index).map(|request| (*request).clone()) else {
                return true;
            };
            super::compare::start(ui, controller, &request, None);
        }
        "C" if view.tab == Tab::Endpoints => super::compare_all::open(ui, controller),
        "b" if view.tab == Tab::Requests => {
            let Some(request) = shown(view, controller).get(view.index).map(|request| (*request).clone()) else {
                return true;
            };
            super::burst::open(ui, controller, &request);
        }
        "p" | "f" if view.tab == Tab::Requests => {
            let Some(app) = shown(view, controller).get(view.index).map(|request| request.app.clone()) else {
                return true;
            };
            super::flame::start(ui, controller, &app);
        }
        "m" if view.tab == Tab::Requests => {
            let Some(seq) = shown(view, controller).get(view.index).map(|request| request.seq) else { return true };
            let marked = view.baseline != Some(seq);
            view.baseline = marked.then_some(seq);
            let text = if marked {
                format!("★ #{seq} is the baseline: another request's details compare with it (m on it again unmarks).")
            } else {
                format!("#{seq} is no longer the baseline.")
            };
            controller.add_log(text, Hue::DarkGray);
        }
        "." if view.tab == Tab::Requests => {
            let snapshot = view.clone();
            (view.index, view.follow) = (0, true);
            replay(ui, controller, &snapshot);
        }
        "w" => {
            let view = view.clone();
            open_row(ui, controller, &view);
        }
        "o" => {
            let view = view.clone();
            open_log(ui, controller, &view);
        }
        "O" => {
            let view = view.clone();
            open_in_editor(ui, controller, &view);
        }
        _ => return false,
    }
    true
}

/// `c`: a y/n box before every request kept is cleared.
fn ask_clear(ui: &mut Ui, controller: &Controller) {
    let count = controller.requests.items.len();
    let lines = vec![
        format!("Clear the {count} requests kept?"),
        "H and an agent's get_requests start empty; new requests keep coming.".to_string(),
    ];
    let yes = super::migrations::SavePointYes::ClearRequests;
    let confirm = super::migrations::Confirm {
        lines,
        jobs: Vec::new(),
        risk: super::migrations::Risk::LosesData,
        save_point: Some(yes),
    };
    ui.behind = ui.overlay.take();
    ui.overlay = Some(Overlay::Confirm(Box::new(confirm)));
}

/// The yes to `c`: the requests cleared, the view back on its top row.
pub fn clear(ui: &mut Ui, controller: &mut Controller) {
    controller.requests.items.clear();
    if let Some(Overlay::Requests(view)) = ui.behind.as_mut().or(ui.overlay.as_mut()) {
        (view.index, view.follow) = (0, true);
    }
    controller.add_log("Requests cleared.", Hue::DarkGray);
}

/// O: the selected request's place in code (from its log lines), or the selected endpoint's controller.
fn open_in_editor(ui: &mut Ui, controller: &mut Controller, view: &View) {
    match view.tab {
        Tab::Requests => {
            let Some(request) = shown(view, controller).get(view.index).map(|request| (*request).clone()) else {
                return;
            };
            let app = controller.apps.iter().position(|app| app.key == request.app);
            let lines = log_lines(controller, &request);
            let found = super::editor::places(controller, app, &lines);
            super::editor::open(ui, controller, found, &format!("the log of {} {}", request.method, request.path));
        }
        Tab::Endpoints => {
            if let Some(endpoint) = summed(view, controller).into_iter().nth(view.index) {
                super::editor::handler(ui, controller, &endpoint.endpoint);
            }
        }
        Tab::Heatmap => {
            if let Some((_, _, endpoint)) = super::heatmap::picked(ui) {
                super::editor::handler(ui, controller, &endpoint);
            }
        }
        Tab::Spec => {
            controller.add_log("O opens a request's code or an endpoint's controller - Tab to them", Hue::DarkGray)
        }
    }
}

/// The log lines a request caused, as its details show them.
fn log_lines(controller: &Controller, request: &Request) -> Vec<String> {
    let Some(state) = controller.state(&request.app) else { return Vec::new() };
    match (&request.exact, request.logs) {
        (Some(numbers), _) => numbers
            .iter()
            .filter_map(|number| state.output.numbered(*number, *number).next())
            .map(|line| line.text.clone())
            .collect(),
        (None, Some((first, last))) => state.output.numbered(first, last).map(|line| line.text.clone()).collect(),
        (None, None) => Vec::new(),
    }
}

/// h: from one endpoint's requests back to the endpoints, on its row - or from a cell's to the heatmap.
fn back_to_endpoints(view: &mut View) {
    view.endpoint = None;
    if view.window.take().is_some() {
        view.tab = Tab::Heatmap;
        return;
    }
    view.tab = Tab::Endpoints;
    view.index = view.endpoint_row;
    view.follow = view.index == 0;
}

/// Moves the selection; the top row follows new requests, another one stays on its request.
fn step(view: &mut View, controller: &Controller, by: isize, count: usize) {
    view.index = super::keys::wrapped(view.index, by, count);
    view.follow = view.index == 0;
    view.selected = match view.tab {
        Tab::Requests => shown(view, controller).get(view.index).map_or(0, |request| request.seq),
        Tab::Endpoints | Tab::Spec | Tab::Heatmap => 0,
    };
}

pub(super) fn app_name(controller: &Controller, key: &str) -> String {
    controller.app(key).map_or_else(|| key.to_string(), |app| app.name.clone())
}

fn url(controller: &Controller, request: &Request) -> String {
    requests::local_url(request, controller.port(&request.app))
        .unwrap_or_else(|| format!("http://localhost{}", request.path))
}

/// y then a key: the selected request as the row, as something to send it again with, or its URL.
fn copy_as(ui: &Ui, controller: &mut Controller, view: &View, kind: CopyAs) {
    if kind == CopyAs::Row {
        copy_row(ui, controller, view);
        return;
    }
    let Some(request) = shown(view, controller).get(view.index).map(|request| (*request).clone()) else { return };
    let text = command(kind, &request.method, &url(controller, &request), &request.sent_content);
    let name = COPY_AS.iter().find(|(choice, ..)| *choice == kind).map_or("", |(.., name)| *name);
    copy::put(ui.clipboard, controller, &text, &format!("{} {} as {name}", request.method, request.path));
    let body = request.sent_length.parse::<u64>().is_ok_and(|bytes| bytes > 0);
    if body && kind != CopyAs::Url {
        controller.add_log(
            format!("Its body ({} bytes) isn't in the app's log: add it before sending it.", request.sent_length),
            Hue::DarkGray,
        );
    }
}

/// A request as a command or snippet that sends it: `method` to `url`, with the content type it sent and an empty
/// body (the log doesn't keep bodies).
pub fn command(kind: CopyAs, method: &str, url: &str, content_type: &str) -> String {
    command_with(kind, method, url, content_type, "")
}

/// A request as a command or snippet that sends it, with its body (the spec tab's, #100).
pub fn command_with(kind: CopyAs, method: &str, url: &str, content_type: &str, body: &str) -> String {
    let typed = !content_type.is_empty();
    let header = format!("Content-Type: {content_type}");
    match kind {
        CopyAs::Row | CopyAs::Url => url.to_string(),
        CopyAs::Curl | CopyAs::CurlExe => {
            let quote = |text: &str| match kind {
                CopyAs::Curl => format!("'{}'", text.replace('\'', "'\\''")),
                _ => format!("\"{}\"", text.replace('"', "\\\"")),
            };
            let mut parts = vec![if kind == CopyAs::Curl { "curl" } else { "curl.exe" }.to_string()];
            match method {
                "GET" => {}
                "HEAD" => parts.push("-I".into()),
                other => parts.push(format!("-X {other}")),
            }
            parts.push(quote(url));
            if typed {
                parts.extend([format!("-H {}", quote(&header)), format!("--data-raw {}", quote(body))]);
            }
            parts.join(" ")
        }
        CopyAs::PowerShell => {
            let quote = |text: &str| format!("'{}'", text.replace('\'', "''"));
            let mut parts = vec![format!("Invoke-WebRequest -Uri {}", quote(url))];
            if method != "GET" {
                parts.push(format!("-Method {method}"));
            }
            if typed {
                parts.push(format!("-ContentType {} -Body {}", quote(content_type), quote(body)));
            }
            parts.join(" ")
        }
        CopyAs::Http => {
            let headers = if typed { format!("{header}\n") } else { String::new() };
            format!("{method} {url}\n{headers}\n{body}")
        }
        CopyAs::Fetch => {
            let quote = |text: &str| format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"));
            let mut options = Vec::new();
            if method != "GET" {
                options.push(format!("method: {}", quote(method)));
            }
            if typed {
                options.push(format!("headers: {{ 'Content-Type': {} }}", quote(content_type)));
                options.push(format!("body: {}", quote(body)));
            }
            if options.is_empty() {
                format!("await fetch({});", quote(url))
            } else {
                format!("await fetch({}, {{ {} }});", quote(url), options.join(", "))
            }
        }
    }
}

/// p: sends the selected request again when that changes nothing (GET, HEAD, OPTIONS). The app logs it, so it shows
/// here as the newest; how it went goes to the log.
fn replay(ui: &mut Ui, controller: &mut Controller, view: &View) {
    let Some(request) = shown(view, controller).get(view.index).map(|request| (*request).clone()) else { return };
    let path = request.path.clone();
    send_again(ui, controller, &request, &path);
}

/// Sends `request` again to `path` (its own, or as `u` edited it): its answer in the log, the new request at the top.
pub(super) fn send_again(ui: &mut Ui, controller: &mut Controller, request: &Request, path: &str) {
    let (method, path) = (request.method.clone(), path.to_string());
    if !REPLAYABLE.contains(&method.as_str()) {
        controller.add_log(
            format!(
                ". sends GET, HEAD and OPTIONS requests again; a {method} changes data and its body isn't in the log - \
                 y then c copies it as curl."
            ),
            Hue::DarkGray,
        );
        return;
    }
    if !controller.is_running(&request.app) {
        let name = app_name(controller, &request.app);
        controller.add_log(format!("{name} isn't running - start it to send {method} {path} again."), Hue::DarkGray);
        return;
    }
    let url = url(controller, &Request { path: path.clone(), ..request.clone() });
    ui.again = Some(super::repeat::Again::Request { request: Box::new(request.clone()), path: path.clone() });
    let (sender, results) = channel();
    let (sent_method, sent_path) = (method.clone(), path.clone());
    std::thread::spawn(move || {
        let outcome = match requests::replay(&sent_method, &url) {
            Ok((status, took)) => {
                let hue = if status >= 400 { Hue::Yellow } else { Hue::Cyan };
                (hue, format!("↻ {sent_method} {sent_path} sent again → {status} in {} ms", ms(took)))
            }
            Err(error) => (Hue::Red, format!("✗ {sent_method} {sent_path} couldn't be sent again: {error}")),
        };
        let _ = sender.send(outcome);
    });
    ui.replays.push(results);
    controller.add_log(format!("↻ Sending {method} {path} again…"), Hue::DarkGray);
}

/// How the requests sent again went, to the log.
pub fn poll_replays(ui: &mut Ui, controller: &mut Controller) {
    super::compare::poll(ui, controller);
    super::compare_all::poll(ui, controller);
    super::burst::poll(ui, controller);
    super::compare_suites::poll(ui, controller);
    ui.replays.retain(|results| match results.try_recv() {
        Ok((hue, line)) => {
            controller.add_log(line, hue);
            false
        }
        Err(TryRecvError::Empty) => true,
        Err(TryRecvError::Disconnected) => false,
    });
}

fn copy_icon(kind: CopyAs) -> Icon {
    match kind {
        CopyAs::Row => Icon::Copy,
        CopyAs::Curl | CopyAs::PowerShell | CopyAs::CurlExe => Icon::Terminal,
        CopyAs::Http => Icon::Globe,
        CopyAs::Fetch => Icon::JavaScript,
        CopyAs::Url => Icon::Link,
    }
}

/// y on a request: what to copy it as, in a box over the list.
fn copy_menu(ui: &mut Ui, at: usize, title: &str, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    const INNER: usize = 50;
    const KEYS: usize = 5;
    let bar = ui.motion.bar(at, ui.now);
    let lines = COPY_AS
        .iter()
        .enumerate()
        .map(|(choice, (kind, key, label, _))| {
            let mut segs = super::overlays::key_caps(key, choice == bar, KEYS);
            let caps = segs.len();
            segs.push(seg(icons::titled(ui.nerd, copy_icon(*kind), label), C::White));
            if choice == bar { super::overlays::on_bar(ui, segs, (caps, caps), INNER) } else { segs }
        })
        .collect();
    let title = icons::titled(ui.nerd, Icon::Clipboard, &format!("Copy {title} as"));
    super::overlays::boxed(&title, lines, "a key, or j k + Enter · Esc close", cells, rows, INNER)
}

fn copy_row(ui: &Ui, controller: &mut Controller, view: &View) {
    let text = match view.tab {
        Tab::Requests => shown(view, controller).get(view.index).map(|request| {
            let (name, url) = (app_name(controller, &request.app), url(controller, request));
            let at = request.at.strftime(lazyrunner_core::time::DAY_CLOCK);
            let took = request.ms.map_or(String::new(), |took| format!(" in {} ms", ms(took)));
            format!("{} {url} -> {}{took} ({name}, {at})", request.method, request.status)
        }),
        Tab::Endpoints => summed(view, controller).get(view.index).map(|endpoint| {
            let name = app_name(controller, &endpoint.app);
            let times = endpoint.times.map_or(String::new(), |Times { avg, p95, max, .. }| {
                format!(", avg {} ms, p95 {} ms, max {} ms", ms(avg), ms(p95), ms(max))
            });
            let Endpoint { method, endpoint, count, errors, .. } = endpoint;
            format!("{method} {endpoint} ({name}): {count} requests, {errors} errors{times}")
        }),
        Tab::Spec | Tab::Heatmap => None,
    };
    if let Some(text) = text {
        copy::put(ui.clipboard, controller, &text, "the selected row");
    }
}

fn open_row(ui: &Ui, controller: &mut Controller, view: &View) {
    let found = match view.tab {
        Tab::Requests => shown(view, controller)
            .get(view.index)
            .filter(|request| request.method == "GET")
            .map(|request| url(controller, request)),
        Tab::Endpoints | Tab::Spec | Tab::Heatmap => None,
    };
    match found {
        Some(url) if (ui.opener)(&url) => controller.add_log(format!("Opening {url}"), Hue::DarkGray),
        Some(url) => controller.add_log(format!("✗ Couldn't open {url}"), Hue::Red),
        None => controller.add_log("w opens a GET request from the requests tab.", Hue::DarkGray),
    }
}

/// o: the log of the selected row's app - all it printed, the request lines too.
fn open_log(ui: &Ui, controller: &mut Controller, view: &View) {
    let app = match view.tab {
        Tab::Requests => shown(view, controller).get(view.index).map(|request| request.app.clone()),
        Tab::Endpoints => summed(view, controller).get(view.index).map(|endpoint| endpoint.app.clone()),
        Tab::Heatmap => super::heatmap::picked(ui).map(|(app, ..)| app),
        Tab::Spec => None,
    };
    let Some(state) = app.and_then(|app| controller.states.iter_mut().find(|state| state.key == app)) else { return };
    state.flush_log();
    match state.log_path.clone().filter(|path| path.exists()) {
        Some(path) if (ui.opener)(&path.display().to_string()) => {
            controller.add_log(format!("Opened {}", path.display()), Hue::DarkGray);
        }
        Some(path) => controller.add_log(format!("✗ Couldn't open {}", path.display()), Hue::Red),
        None => controller.add_log("No log yet.", Hue::DarkGray),
    }
}

// ---------------------------------------------------------------- the view

pub(super) fn ms(ms: f64) -> String {
    if ms >= 10_000.0 { format!("{:.1}s", ms / 1000.0) } else { format!("{ms:.0}") }
}

/// A time in a table's cell: `-` when it isn't known.
fn cell(time: Option<f64>) -> String {
    time.map_or(UNKNOWN.into(), ms)
}

/// How long a request took in a sentence.
pub(super) fn lasted(time: Option<f64>) -> String {
    time.map_or("time not logged".into(), |time| format!("{} ms", ms(time)))
}

/// The colour of a time, grey when it isn't known.
fn cell_color(time: Option<f64>) -> C {
    time.map_or(C::DarkGray, ms_color)
}

/// How long a request took, with its unit.
pub(super) fn took(took: f64) -> String {
    let unit = if took >= 10_000.0 { "" } else { " ms" };
    format!("{}{unit}", ms(took))
}

pub(super) fn status_color(status: u16) -> C {
    match status {
        500.. => C::Red,
        400.. => C::Yellow,
        300.. => C::Cyan,
        _ => C::Green,
    }
}

pub(super) fn ms_color(ms: f64) -> C {
    if ms >= VERY_SLOW_MS {
        C::Red
    } else if ms >= SLOW_MS {
        C::Yellow
    } else {
        C::Gray
    }
}

/// Cut to `cells`, with "…" when it was longer.
pub(super) fn cut(text: &str, cells: usize) -> String {
    if text.chars().count() > cells { format!("{}…", take_cells(text, cells.saturating_sub(1))) } else { text.into() }
}

pub fn rows(ui: &mut Ui, controller: &Controller, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    if super::heatmap::is_open(ui) {
        let out = super::heatmap::rows(ui, controller, width, rows);
        return out.into_iter().map(|row| aim(fit(row, width), Target::Box)).collect();
    }
    let nerd = ui.nerd;
    let cursor = ui.cursor();
    let spin = super::columns::spinner(ui).to_string();
    let opened = match &ui.overlay {
        Some(Overlay::Requests(view)) if view.details => {
            shown(view, controller).get(view.index).map(|request| request.seq)
        }
        _ => None,
    };
    if opened.is_some() && ui.waterfall_seen.map(|(seq, _)| seq) != opened {
        ui.waterfall_seen = opened.map(|seq| (seq, ui.now));
        if let Some(Overlay::Requests(view)) = &mut ui.overlay {
            view.bar = None;
        }
    }
    let reveal = super::request_waterfall::reveal(ui);
    let moving = super::stack::moving(ui);
    let Some(Overlay::Requests(view)) = &ui.overlay else { return Vec::new() };
    let keys = super::viewbar::keys(&hint(view, controller, &super::seq_web::hint(ui, controller)), width);
    let (band, labels) = (nerv::band(ui, controller, (width, rows)), nerv_screens::labels(ui));
    let drift = drift::look(ui, controller, rows);
    let band = drift.as_ref().map_or(band, |look| vec![look.legend(width)]);
    let Some(Overlay::Requests(view)) = &mut ui.overlay else { return Vec::new() };
    let list = shown(view, controller);
    if !view.follow && view.selected != 0 {
        // Stay on the selected request while new ones arrive above it.
        if let Some(at) = list.iter().position(|request| request.seq == view.selected) {
            view.index = at;
        }
    }
    let running = if view.tab == Tab::Requests {
        ui.requests_running.rows(controller, ui.now, width, moving)
    } else {
        Vec::new()
    };
    let editing = view.url_edit.as_ref().map(|path| {
        let method = list.get(view.index).map_or("GET", |request| request.method.as_str());
        vec![seg(format!(" ↻ {method} {path}{cursor}"), C::Cyan), seg("   Enter sends it · Esc cancels", C::DarkGray)]
    });
    let height = rows.saturating_sub(3 + keys.len() + running.len() + usize::from(editing.is_some()) + band.len());
    let mut out = vec![header(nerd, view, controller, Totals::of(&list), width, cursor)];
    out.extend(keys);
    out.extend(editing);
    out.extend(running);
    out.extend(band);
    let least = if view.tab == Tab::Requests { REQUEST_FIXED } else { ENDPOINT_FIXED } + LIST_PATH;
    let side_width = (width * LIST_SHARE / 20).max(least);
    let side = view.details && width >= side_width + 2 + PANEL_MIN;
    let list_width = if side { side_width } else { width };
    let panel = (width.saturating_sub(list_width + 2), height + 2);
    match view.tab {
        Tab::Requests if side => {
            view.index = view.index.min(list.len().saturating_sub(1));
            let looked = ui.motion.looked_requests(ui.now);
            let left = request_rows(view, controller, &list, (list_width, height + 1), looked, labels);
            let picked = list.get(view.index).copied();
            let baseline = view
                .baseline
                .filter(|seq| picked.is_none_or(|picked| picked.seq != *seq))
                .and_then(|seq| controller.requests.items.iter().find(|request| request.seq == seq));
            let right = request_details(controller, picked, baseline, ui.nerd, panel, (view.bar, reveal));
            out.extend(beside(left, right, list_width, panel));
        }
        Tab::Requests => {
            view.index = view.index.min(list.len().saturating_sub(1));
            let picked = list.get(view.index).copied();
            let strip = nerv::detail(labels, detail(controller, picked), picked.map(|request| request.status), width);
            let table = height.saturating_sub(strip.len() - 1);
            out.extend(request_rows(
                view,
                controller,
                &list,
                (width, table),
                ui.motion.looked_requests(ui.now),
                labels,
            ));
            out.resize(rows.saturating_sub(strip.len()), Vec::new());
            out.extend(strip);
        }
        Tab::Spec => {
            let (specs, memory) = (&mut ui.specs, &mut ui.spec_memory);
            let look = (cursor, spin.as_str(), ui.now, ui.reduced_motion);
            let moves = ui.motion.enabled && !ui.reduced_motion;
            let sight = super::fold::Sight { folds: &ui.folds, moves, now: ui.now, nerd: ui.nerd };
            out.extend(super::spec::rows((view, sight), specs, memory, controller, (width, height + 1), look));
        }
        Tab::Endpoints => {
            let summed = summed(view, controller);
            view.index = view.index.min(summed.len().saturating_sub(1));
            let left = endpoint_rows(view, controller, &summed, (list_width, height + 1), drift.as_ref());
            if side {
                let right = endpoint_details(view, controller, summed.get(view.index), panel, drift.as_ref());
                out.extend(beside(left, right, list_width, panel));
            } else {
                out.extend(left);
            }
        }
        Tab::Heatmap => {}
    }
    let (copying, picked) =
        (view.copying, list.get(view.index).map(|request| format!("{} {}", request.method, request.path)));
    out.resize(rows, Vec::new());
    if let (Some(at), Some(picked)) = (copying, picked) {
        for (row, line) in out.iter_mut().zip(copy_menu(ui, at, &picked, width, rows)) {
            if !line.is_empty() {
                *row = line;
            }
        }
    }
    out.into_iter().map(|row| aim(fit(row, width), Target::Box)).collect()
}

/// The selected request in full, on the last row.
fn detail(controller: &Controller, request: Option<&Request>) -> String {
    let Some(request) = request else { return String::new() };
    let length = if request.length.is_empty() { String::new() } else { format!(" · {} bytes", request.length) };
    let content = if request.content.is_empty() { String::new() } else { format!(" · {}", request.content) };
    let (name, at) = (app_name(controller, &request.app), request.at.strftime(lazyrunner_core::time::CLOCK));
    let (method, path, status) = (&request.method, &request.path, request.status);
    format!(" {method} {path}   {status} · {}{length}{content} · {name} · {at}", lasted(request.ms))
}

/// The list on the left, the details on the right.
pub(super) fn beside(
    left: Vec<Vec<Seg>>,
    right: Vec<Vec<Seg>>,
    list_width: usize,
    (width, rows): (usize, usize),
) -> Vec<Vec<Seg>> {
    (0..rows)
        .map(|row| {
            let mut line = fit(left.get(row).cloned().unwrap_or_default(), list_width);
            line.push(seg("│ ", C::FocusBorder));
            line.extend(fit(right.get(row).cloned().unwrap_or_default(), width));
            line
        })
        .collect()
}

/// `text` in lines of `cells`, at most `most` of them (the last one cut with "…").
fn wrap(text: &str, cells: usize, most: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut lines: Vec<String> = chars.chunks(cells.max(1)).map(|chunk| chunk.iter().collect()).collect();
    if lines.len() > most {
        let rest: String = lines[most - 1..].concat();
        lines.truncate(most - 1);
        lines.push(cut(&rest, cells));
    }
    lines
}

/// `text` in lines of at most `cells`, broken between words.
pub(super) fn words(text: &str, cells: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("a line");
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > cells {
            lines.push(word.to_string());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "",
    }
}

/// A body's content type and length, or that there was none.
fn body(content: &str, length: &str) -> String {
    let length = if length.is_empty() || length == "0" { String::new() } else { format!("{length} bytes") };
    match (content.is_empty(), length.is_empty()) {
        (true, true) => "no body".into(),
        (false, false) => format!("{content} · {length}"),
        _ => format!("{content}{length}"),
    }
}

/// The selected request: what it was, how it compares with its endpoint, what it sent and returned, what it logged.
fn request_details(
    controller: &Controller,
    request: Option<&Request>,
    baseline: Option<&Request>,
    nerd: bool,
    (width, height): (usize, usize),
    (bar, reveal): (Option<usize>, Option<f64>),
) -> Vec<Vec<Seg>> {
    let Some(request) = request else { return vec![vec![seg("No request selected.", C::DarkGray)]] };
    let mut lines: Vec<Vec<Seg>> = wrap(&format!("{} {}", request.method, request.path), width, 3)
        .into_iter()
        .map(|line| vec![seg(line, C::White)])
        .collect();
    let proto = if request.proto.is_empty() { String::new() } else { format!(" · {}", request.proto) };
    let (name, at) = (app_name(controller, &request.app), request.at.strftime(lazyrunner_core::time::CLOCK));
    lines.push(vec![
        seg(
            format!("{} {}", request.status, reason(request.status)).trim_end().to_string(),
            status_color(request.status),
        ),
        seg(format!(" · {}", lasted(request.ms)), cell_color(request.ms)),
    ]);
    let source = if request.source == Source::Events { FROM_EVENTS } else { "" };
    lines.push(vec![seg(format!("{name} · {at}{proto}{source}"), C::DarkGray)]);
    let same = controller.requests.items.iter().filter(|other| {
        other.app == request.app && other.method == request.method && other.endpoint == request.endpoint
    });
    let usual = endpoints(same).pop().filter(|usual| usual.count >= USUAL_MIN);
    if let Some((usual, times, took)) = usual.and_then(|usual| Some((usual.count, usual.times?, request.ms?))) {
        let (verdict, color) = if took > times.p95 {
            ("slower than 95% of them", C::Yellow)
        } else if took <= times.p50 {
            ("faster than half of them", C::Green)
        } else {
            ("as usual", C::DarkGray)
        };
        lines.push(vec![
            seg(format!("{usual} requests · p50 {} · p95 {} ms · ", ms(times.p50), ms(times.p95)), C::DarkGray),
            seg(verdict, color),
        ]);
    }
    if let Some(baseline) = baseline {
        lines.extend(super::request_waterfall::compare(request, baseline, width));
    }
    lines.push(Vec::new());
    if request.source == Source::AccessLine {
        lines.extend(words(ACCESS_LINE, width).into_iter().map(|line| vec![seg(line, C::DarkGray)]));
        return lines;
    }
    lines.push(vec![seg("sent      ", C::DarkGray), seg(body(&request.sent_content, &request.sent_length), C::Gray)]);
    lines.push(vec![seg("returned  ", C::DarkGray), seg(body(&request.content, &request.length), C::Gray)]);
    lines.push(Vec::new());
    let state = controller.state(&request.app);
    let (logged, expected): (Vec<_>, usize) = match (&request.exact, request.logs) {
        (Some(numbers), _) => (
            state.map_or_else(Vec::new, |state| {
                numbers.iter().filter_map(|number| state.output.numbered(*number, *number).next()).collect()
            }),
            numbers.len(),
        ),
        (None, Some((first, last))) => (
            state.map_or_else(Vec::new, |state| state.output.numbered(first, last).collect()),
            (last + 1).saturating_sub(first) as usize,
        ),
        (None, None) => {
            let why = "Its log lines aren't known: the app logs no \"Request starting\" line for it (Serilog's \
                       request log says only when one finished).";
            lines.extend(words(why, width).into_iter().map(|line| vec![seg(line, C::DarkGray)]));
            return lines;
        }
    };
    let errors = logged.iter().filter(|line| line_color(line) == C::Red).count();
    lines.push(vec![
        seg("Log ", C::White),
        seg(format!(" {expected} lines"), C::Gray),
        seg(format!(" · {errors} errors"), if errors > 0 { C::Red } else { C::DarkGray }),
        seg(if request.exact.is_some() { " · its own, by RequestId" } else { "" }, C::DarkGray),
    ]);
    if let Some(db) = &request.db {
        let share = request.ms.filter(|took| *took > 0.0);
        let share = share.map_or(String::new(), |took| format!(" · {:.0}% of its time", db.total_ms / took * 100.0));
        let (commands, total, slowest) = (db.commands, ms(db.total_ms), ms(db.slowest_ms));
        let text = format!("DB {commands} commands · {total} ms{share} · slowest {slowest} ms");
        lines.extend(words(&text, width).into_iter().map(|line| vec![seg(line, C::Cyan)]));
        if let Some(repeated) = &db.repeated {
            let text = format!(
                "N+1? The same query ran {} times ({} ms) - a loop loading one row at a time; Include() or one query \
                 for all of them fixes it: {}",
                repeated.count,
                ms(repeated.total_ms),
                cut(&repeated.sql, N_PLUS_ONE_SQL)
            );
            lines.extend(words(&text, width).into_iter().map(|line| vec![seg(line, C::Yellow)]));
        }
    }
    if request.mixed {
        let text = "Possibly mixed: other requests of the app ran meanwhile, some lines may be theirs.";
        lines.extend(words(text, width).into_iter().map(|line| vec![seg(line, C::Yellow)]));
    }
    lines.extend(super::request_waterfall::timeline(nerd, controller, request, baseline, width, (bar, reveal)));
    let lit = bar
        .and_then(|bar| super::request_waterfall::bar_line(controller, request, bar))
        .and_then(|(_, number)| state.and_then(|state| state.output.numbered(number, number).next()));
    if expected == 0 {
        lines.push(vec![seg("It logged nothing.", C::DarkGray)]);
        return lines;
    }
    if logged.len() < expected {
        lines.push(vec![seg(format!("{} older lines aren't kept any more.", expected - logged.len()), C::DarkGray)]);
    }
    let wrapped: Vec<Vec<Vec<Seg>>> = logged
        .iter()
        .map(|line| {
            let text = line.text.strip_prefix("      ").map_or_else(|| line.text.clone(), |rest| format!("  {rest}"));
            let picked = lit.is_some_and(|lit| std::ptr::eq(lit, *line));
            let paint = |row: String| if picked { on(row, C::Black, C::Yellow) } else { seg(row, line_color(line)) };
            wrap(&text, width, LOG_WRAP).into_iter().map(|row| vec![paint(row)]).collect()
        })
        .collect();
    // The newest lines that fit, below a note of how many more there are.
    let room = height.saturating_sub(lines.len()).max(1);
    let mut kept = wrapped.len();
    if wrapped.iter().map(Vec::len).sum::<usize>() > room {
        let mut used = 1;
        kept = wrapped
            .iter()
            .rev()
            .take_while(|rows| (used + rows.len() <= room).then(|| used += rows.len()).is_some())
            .count();
        lines.push(vec![seg(format!("… {} more lines above (o opens the log)", wrapped.len() - kept), C::DarkGray)]);
    }
    let skip = wrapped.len() - kept;
    lines.extend(wrapped.into_iter().skip(skip).flatten());
    lines
}

/// An endpoint's times and a sparkline of the latest; or that its app logs none.
fn endpoint_times(endpoint: &Endpoint, requests: &[&Request], width: usize) -> Vec<Vec<Seg>> {
    let Some(Times { avg, p50, p95, max, .. }) = endpoint.times else {
        return vec![vec![seg("times not known: its app's access lines have none", C::DarkGray)]];
    };
    let mut times = vec![seg("avg", C::DarkGray)];
    for (label, value) in [("", avg), (" · p50", p50), (" · p95", p95), (" · max", max)] {
        times.push(seg(format!("{label} "), C::DarkGray));
        times.push(seg(ms(value), ms_color(value)));
    }
    times.push(seg(" ms", C::DarkGray));
    let latest: Vec<f64> = requests.iter().filter_map(|request| request.ms).take(width.min(SPARK_MAX)).collect();
    let top = latest.iter().copied().fold(1.0, f64::max);
    let spark: String = latest.iter().rev().map(|ms| SPARKS[((ms / top * 7.999).floor() as usize).min(7)]).collect();
    vec![times, vec![seg(spark, C::Cyan), seg("  latest", C::DarkGray)]]
}

/// The selected endpoint: its times, a sparkline of the latest, its statuses, its slowest and latest failing requests.
fn endpoint_details(
    view: &View,
    controller: &Controller,
    endpoint: Option<&Endpoint>,
    (width, height): (usize, usize),
    drift: Option<&drift::Look>,
) -> Vec<Vec<Seg>> {
    let Some(endpoint) = endpoint else { return vec![vec![seg("No endpoint selected.", C::DarkGray)]] };
    let all = shown(&View { sort: 0, ..view.clone() }, controller);
    let requests: Vec<&Request> = all
        .into_iter()
        .filter(|request| {
            request.app == endpoint.app && request.method == endpoint.method && request.endpoint == endpoint.endpoint
        })
        .collect();
    let mut lines: Vec<Vec<Seg>> = wrap(&format!("{} {}", endpoint.method, endpoint.endpoint), width, 2)
        .into_iter()
        .map(|line| vec![seg(line, C::White)])
        .collect();
    let share = endpoint.errors * 100 / endpoint.count.max(1);
    lines.push(vec![
        seg(format!("{} · {} requests · ", app_name(controller, &endpoint.app), endpoint.count), C::DarkGray),
        seg(format!("{} errors ({share}%)", endpoint.errors), if endpoint.errors > 0 { C::Red } else { C::DarkGray }),
    ]);
    lines.extend(endpoint_times(endpoint, &requests, width));
    lines.extend(drift.into_iter().flat_map(|look| look.details(endpoint, width)));
    let mut statuses: Vec<(u16, usize)> = Vec::new();
    for request in &requests {
        match statuses.iter_mut().find(|(status, _)| *status == request.status) {
            Some((_, count)) => *count += 1,
            None => statuses.push((request.status, 1)),
        }
    }
    statuses.sort_unstable();
    let mut row = vec![seg("statuses", C::DarkGray)];
    row.extend(statuses.iter().map(|(status, count)| seg(format!("  {status} ×{count}"), status_color(*status))));
    lines.push(row);
    if endpoint.n_plus_one > 0 {
        let text = format!(
            "N+1 in {} of its {} requests: the same query over and over (a request's details show it)",
            endpoint.n_plus_one, endpoint.count
        );
        lines.extend(words(&text, width).into_iter().map(|line| vec![seg(line, C::Yellow)]));
    }
    let listed = |request: &Request, first: Seg| {
        let at = request.at.strftime(lazyrunner_core::time::CLOCK);
        let path = cut(&request.path, width.saturating_sub(20));
        vec![seg("  ", C::Gray), first, seg(format!("  {at}  "), C::DarkGray), seg(path, C::Gray)]
    };
    let mut slowest: Vec<(&Request, f64)> =
        requests.iter().filter_map(|request| Some((*request, request.ms?))).collect();
    slowest.sort_by(|a, b| b.1.total_cmp(&a.1));
    if !slowest.is_empty() {
        lines.push(Vec::new());
        lines.push(vec![seg("Slowest", C::White)]);
    }
    for (request, took) in slowest.into_iter().take(LISTED) {
        lines.push(listed(request, seg(format!("{:>7} ms", ms(took)), ms_color(took))));
    }
    let failing: Vec<&&Request> = requests.iter().filter(|request| request.status >= 400).take(LISTED).collect();
    if !failing.is_empty() {
        lines.push(Vec::new());
        lines.push(vec![seg("Latest failing", C::White)]);
        for request in failing {
            lines.push(listed(request, seg(format!("{:>7}   ", request.status), status_color(request.status))));
        }
    }
    lines.truncate(height);
    lines
}

/// What the header says of the requests shown: how many, how many failed, and the time together of the `timed` ones,
/// whose time is known.
#[derive(Clone, Copy, Debug)]
pub(super) struct Totals {
    pub count: usize,
    pub errors: usize,
    pub timed: usize,
    pub ms: f64,
}

impl Totals {
    fn of(list: &[&Request]) -> Self {
        let errors = list.iter().filter(|request| request.status >= 400).count();
        let times: Vec<f64> = list.iter().filter_map(|request| request.ms).collect();
        Self { count: list.len(), errors, timed: times.len(), ms: times.iter().sum() }
    }
}

pub(super) fn header(
    nerd: bool,
    view: &View,
    controller: &Controller,
    Totals { count, errors, timed, ms: total }: Totals,
    width: usize,
    cursor: &str,
) -> Vec<Seg> {
    let avg = match timed {
        0 if count > 0 => "times not logged".to_string(),
        0 => "avg 0 ms".to_string(),
        _ if timed < count => format!("avg {} ms of the {timed} with a time", ms(total / timed as f64)),
        _ => format!("avg {} ms", ms(total / timed as f64)),
    };
    let mut filters = Vec::new();
    if view.errors_only && view.tab != Tab::Heatmap {
        filters.push("errors only".to_string());
    }
    if let Some(app) = &view.app {
        filters.push(app_name(controller, app));
    }
    if !view.filter.is_empty() || view.typing {
        filters.push(format!("/{}{}", view.filter, if view.typing { cursor } else { "" }));
    }
    if let Some((app, method, endpoint)) = &view.endpoint {
        filters.push(format!("{method} {endpoint} · {}", app_name(controller, app)));
    }
    if let Some((from, to)) = view.window {
        filters.push(format!("{}–{}", clock(from), clock(to)));
    }
    let mut segs = Vec::new();
    for (tab, icon, label) in [
        (Tab::Requests, (Icon::Requests, C::Blue), "requests"),
        (Tab::Endpoints, (Icon::Endpoints, C::Green), "endpoints"),
        (Tab::Spec, (Icon::Spec, C::Yellow), "spec"),
        (Tab::Heatmap, (Icon::Heatmap, C::Red), "heatmap"),
    ] {
        segs.extend(super::viewbar::tab(nerd, icon, label, view.tab == tab));
    }
    segs.push(seg(format!("   {count} shown · "), C::DarkGray));
    let plural = if errors == 1 { "" } else { "s" };
    segs.push(seg(format!("{errors} error{plural}"), if errors > 0 { C::Red } else { C::DarkGray }));
    segs.push(seg(format!(" · {avg}"), C::DarkGray));
    if !filters.is_empty() {
        segs.push(seg(format!("   [{}]", filters.join(" · ")), C::Yellow));
    }
    fit(segs, width)
}

fn hint(view: &View, controller: &Controller, in_seq: &str) -> String {
    if !controller.apps.iter().any(|app| app.traits().counts_requests) {
        return " No app here logs its requests: a .NET app does, and a command app with \"requests\" in its profile."
            .into();
    }
    let sort = match view.tab {
        Tab::Requests => SORTS[view.sort],
        Tab::Endpoints => ENDPOINT_SORTS[view.endpoint_sort],
        Tab::Spec | Tab::Heatmap => "",
    };
    match (view.tab, view.endpoint.is_some()) {
        (Tab::Spec | Tab::Heatmap, _) => super::spec::hint(view).to_string(),
        (Tab::Endpoints, _) => format!(
            " Tab requests/endpoints · j k choose · l its requests · Enter details · v errors only · a app · \
             s sort ({sort}) · / filter · C compare every one · y copy · o log · O open in editor · c clear · Esc back"
        ),
        (Tab::Requests, filtered) => format!(
            " {} · j k choose · Enter details · v errors only · a app · s sort ({sort}) · / filter · y copy (curl…) · \
             m baseline · C compare · b burst · p profile its app · . send again · u edit its URL and send · ] [ its bars · w open · o log · \
             O open in editor{in_seq} · c clear · Esc back",
            match (filtered, view.window) {
                (true, Some(_)) => "h heatmap",
                (true, None) => "h endpoints",
                (false, _) => "Tab requests/endpoints",
            }
        ),
    }
}

/// The requests list; those an agent just read (`looked`) outlined.
fn request_rows(
    view: &View,
    controller: &Controller,
    list: &[&Request],
    (width, height): (usize, usize),
    looked: Option<&std::collections::HashSet<u64>>,
    labels: Option<Labels>,
) -> Vec<Vec<Seg>> {
    let path_cells = width.saturating_sub(REQUEST_FIXED).max(10);
    let title = format!(" {:<8}  {:<8}  {:<6} {:>6} {:>7}  {}", "TIME", "APP", "METHOD", "STATUS", "MS", "PATH");
    let mut out = vec![vec![seg(title, C::DarkCyan)]];
    if list.is_empty() {
        let why = if controller.requests.items.is_empty() {
            "No requests yet - they show up here as the apps serve them."
        } else {
            "No request matches the filters."
        };
        out.push(vec![seg(format!("  {why}"), C::DarkGray)]);
        if controller.requests.items.is_empty() {
            out.extend(silent_apps(controller));
        }
    }
    let top = view.index.saturating_sub(height / 2).min(list.len().saturating_sub(height));
    for (index, request) in list.iter().enumerate().skip(top).take(height) {
        let time = request.at.strftime(lazyrunner_core::time::CLOCK).to_string();
        let app = pad(&cut(&app_name(controller, &request.app), APP_CELLS), APP_CELLS);
        let n_plus_one = request.db.as_ref().is_some_and(|db| db.repeated.is_some());
        let tag = format!("{}{}", if n_plus_one { "  N+1" } else { "" }, if request.outside { "  ⇄" } else { "" });
        let flag = nerv::flag(labels, (request.status, request.ms));
        let flagged = flag.as_ref().map_or(0, |flag| flag.text.width());
        let path = cut(&request.path, path_cells.saturating_sub(tag.len() + flagged));
        let (method, status, took) = (&request.method, request.status, cell(request.ms));
        let mark = if view.baseline == Some(request.seq) { "★" } else { " " };
        let text = format!("{mark}{time:<8}  {app}  {method:<6} {status:>6} {took:>7}  {path}{tag}");
        let row = vec![
            seg(mark, C::Yellow),
            seg(format!("{time:<8}  {app}  {method:<6}"), C::DarkGray),
            seg(format!(" {status:>6}"), status_color(status)),
            seg(format!(" {took:>7}"), cell_color(request.ms)),
            seg(format!("  {path}"), C::Gray),
            seg(tag, C::Yellow),
        ];
        let row = match flag {
            Some(flag) => [fit(row, width.saturating_sub(flagged)), vec![flag]].concat(),
            None => row,
        };
        let row = if index == view.index {
            focus_row(row, width)
        } else if looked.is_some_and(|read| read.contains(&request.seq)) {
            vec![on(pad(&text, width), C::Black, C::Magenta)]
        } else {
            row
        };
        out.push(aim(row, Target::Item(index)));
    }
    out
}

/// The .NET apps up but without ASP.NET's own log in their output ("Now listening on") nor events sent to lazyrunner:
/// they log somewhere else (Serilog to Seq, say), so their requests can't show here - and what to do about it.
pub(super) fn silent_apps(controller: &Controller) -> Vec<Vec<Seg>> {
    let silent: Vec<&str> = controller
        .apps
        .iter()
        .zip(&controller.states)
        .filter(|(app, state)| {
            app.is_dotnet()
                && state.is_up()
                && controller.logs.events.received(&app.key) == 0
                && !state.output.newest_first(0).any(|line| line.text.contains("Now listening on"))
        })
        .map(|(app, _)| app.name.as_str())
        .collect();
    if silent.is_empty() {
        return Vec::new();
    }
    let (names, print) =
        if silent.len() == 1 { (silent[0].to_string(), "prints") } else { (silent.join(", "), "print") };
    vec![
        Vec::new(),
        vec![seg(
            format!("  {names} {print} no ASP.NET log to the console: it logs somewhere else (Serilog to Seq, say),"),
            C::Yellow,
        )],
        vec![seg(
            "  so its requests can't show here. \"args\" in its profile can switch that off for local runs,",
            C::Yellow,
        )],
        vec![seg("  e.g. \"args\": [\"--Seq:ApiKey=\"] - README, Requests.", C::Yellow)],
    ]
}

fn endpoint_rows(
    view: &View,
    controller: &Controller,
    list: &[Endpoint],
    (width, height): (usize, usize),
    drift: Option<&drift::Look>,
) -> Vec<Vec<Seg>> {
    let name_cells = width.saturating_sub(ENDPOINT_FIXED).max(10);
    let longest = list.iter().map(|endpoint| endpoint.endpoint.width()).chain([ENDPOINT.len()]).max();
    let title = format!(
        " {:<8}  {:<6} {:>6} {:>6} {:>7} {:>7} {:>7}  ",
        "APP", "METHOD", "COUNT", "ERRORS", "AVG", "P95", "MAX"
    );
    let room = width.saturating_sub(title.width());
    let column = drift.map(|look| look.column(longest.unwrap_or_default(), room));
    let mut title = vec![seg(title, C::DarkCyan)];
    title.extend(column.as_ref().map_or_else(|| vec![seg(ENDPOINT, C::DarkCyan)], |column| column.title(ENDPOINT)));
    let mut out = vec![title];
    if list.is_empty() {
        out.push(vec![seg("  No requests yet.", C::DarkGray)]);
    }
    let top = view.index.saturating_sub(height / 2).min(list.len().saturating_sub(height));
    for (index, endpoint) in list.iter().enumerate().skip(top).take(height) {
        let app = pad(&cut(&app_name(controller, &endpoint.app), APP_CELLS), APP_CELLS);
        let name = cut(&endpoint.endpoint, name_cells);
        let (count, errors) = (format!(" {:>6}", endpoint.count), format!(" {:>6}", endpoint.errors));
        let times = endpoint.times.map_or([None; 3], |times| [times.avg, times.p95, times.max].map(Some));
        let gap = column.as_ref().and_then(|column| column.mark(endpoint));
        let mut row = vec![
            seg(format!(" {app}"), C::DarkGray),
            gap.unwrap_or_else(|| seg("  ", C::DarkGray)),
            seg(format!("{:<6}", endpoint.method), C::DarkGray),
            seg(count, C::Gray),
            seg(errors, if endpoint.errors > 0 { C::Red } else { C::DarkGray }),
        ];
        row.extend(times.iter().map(|time| seg(format!(" {:>7}", cell(*time)), cell_color(*time))));
        row.push(seg(format!("  {name}"), C::Gray));
        row.extend(column.iter().flat_map(|column| column.cells(endpoint, &name)));
        let row = if index == view.index { focus_row(row, width) } else { row };
        out.push(aim(row, Target::Item(index)));
    }
    out
}
