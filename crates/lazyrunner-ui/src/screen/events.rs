//! `V`: the structured events the apps sent (`"logs": "lazyrunner"`), narrowed by level (`v`), app (`a`), one request
//! (`f`) and a filter (`/`: words, `StatusCode=500`, `SourceContext~Orders`, `Region!=EU`) - the newest first, or a
//! followed request's from its first on, each by how long after it came. `Enter` opens an event's details: its message,
//! its properties - `]` `[` pick one, `Enter` narrows to its value and `x` leaves it out - and its exception.

use crossterm::event::KeyEvent;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::event_filter::{Followed, Is, Narrowed, written};
use lazyrunner_core::run::log_events::{EventLevel, LogEvent, shown};
use lazyrunner_core::run::requests::Request;
use serde_json::Value;

use super::columns::{fit, hue_color};
use super::icons::Icon;
use super::magi::screens::events as nerv;
use super::mouse::Target;
use super::seg::{Seg, aim, focus_row, on, pad, seg, wrap};
use super::theme::C;
use super::{Overlay, Ui, copy, keys, requests, viewbar};

/// What says how to turn the events on, for a project whose profile doesn't.
pub const OFF: &str = "Structured logs are off: \"logs\": \"lazyrunner\" in the profile has the apps that log to Seq \
                       or over OpenTelemetry send their events here.";
const NONE_YET: &str = "No events yet - they show up here as the apps that log to Seq or over OpenTelemetry do; the \
                        startup checklist's Logs row says which can.";
/// The profile asks for them, but no port could be had.
const NO_PORT: &str = "lazyrunner couldn't open a port for the structured logs: none come in until it's opened again.";
const NONE_PASS: &str = "No event passes - Esc takes off the filter, the request and the level one by one, a changes the \
                         app.";
const MORE: &str = "… more below · y copies it all";
const NO_REQUEST: &str = "That event wasn't logged in a request.";
const NOT_LISTED: &str = "Its request isn't in H: it hasn't finished, or it's gone.";
/// Ctrl+d / Ctrl+u move this far.
const PAGE: usize = 10;
/// `v` goes round these: every level, then each of these and those above it.
const LEVELS: [EventLevel; 3] = [EventLevel::Information, EventLevel::Warning, EventLevel::Error];
const APP_CELLS: usize = 10;
const TIME_CELLS: usize = 12;
/// The cells a row's time takes with those either side, and its level's.
const WHEN_CELLS: usize = TIME_CELLS + 2;
const BADGE_CELLS: usize = 4;
const CLOCK: &str = "%H:%M:%S%.3f";
/// The details go beside the list on a screen this wide, under it on a narrower one; and their share of either.
const BESIDE: usize = 110;
const DETAILS_SHARE: (usize, usize) = (1, 2);
/// A property's name in the details, at most, and the rows a value and the message take.
const NAME_CELLS: usize = 24;
const VALUE_ROWS: usize = 3;
/// The filter and the followed request in the header, at most.
const NAMED_CELLS: usize = 120;
const MESSAGE_ROWS: usize = 6;
const BAR: &str = "events";
const KEYS: &str = " j k choose · Enter details · v level · a app · / filter (Name=value, Name~part, Name!=value, words) \
                    · f follow its request · r its request in H · ] [ a property · y copy · g G newest / oldest · Esc back";
const PROPERTY_KEYS: &str = " ] [ another property · Enter only its value · x without its value · y copy the event · \
                             Esc back to the event";

/// The events passing, as last read: for what, and up to which event.
#[derive(Clone, Debug, Default)]
struct Read {
    narrowed: Narrowed,
    newest: u64,
    numbers: Vec<u64>,
    errors: usize,
    warnings: usize,
    /// When the followed request's first event came, passing or not, and its way through the apps.
    first: Option<Timestamp>,
    trail: nerv::Trail,
}

/// What the screen shows: what narrows the events, the event picked (none: the first row, whichever it is - never while
/// its details are open), whether they are and the property picked in them.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub narrowed: Narrowed,
    pub typing: bool,
    pub picked: Option<u64>,
    pub details: bool,
    pub property: Option<usize>,
    /// A followed request's path being drawn, in NERV mode.
    pub drawing: nerv::Drawing,
    read: Read,
}

impl View {
    /// Reads the events again when more came or what narrows them changed, and keeps to the event picked: gone, its
    /// details close; with details open, the first row's is picked, so those that come don't take its place.
    fn refresh(&mut self, controller: &Controller) {
        self.read(controller);
        if self.picked.is_some_and(|picked| !self.read.numbers.contains(&picked)) {
            (self.picked, self.property, self.details) = (None, None, false);
        }
        if self.details && self.picked.is_none() {
            self.picked = self.read.numbers.first().copied();
        }
    }

    fn read(&mut self, controller: &Controller) {
        let events = &controller.logs.events;
        if self.read.newest == events.newest() && self.read.narrowed == self.narrowed {
            return;
        }
        let mut passing = self.narrowed.of(events, 0);
        let whole = self.narrowed.followed.clone().map_or_else(Vec::new, |followed| {
            Narrowed { followed: Some(followed), ..Narrowed::default() }.of(events, 0)
        });
        let first = whole.first().map(|(_, event)| event.at);
        let trail = nerv::Trail::of(&passing, &whole);
        let count = |levels: &[EventLevel]| passing.iter().filter(|(_, event)| levels.contains(&event.level)).count();
        let (errors, warnings) = (count(&[EventLevel::Error, EventLevel::Fatal]), count(&[EventLevel::Warning]));
        if self.narrowed.followed.is_none() {
            passing.reverse();
        }
        let numbers = passing.into_iter().map(|(number, _)| number).collect();
        let (narrowed, newest) = (self.narrowed.clone(), events.newest());
        self.read = Read { narrowed, newest, numbers, errors, warnings, first, trail };
    }

    /// The picked event's row: the first while none is picked, or the one picked no longer passes.
    fn index(&self) -> usize {
        self.picked.and_then(|picked| self.read.numbers.iter().position(|number| *number == picked)).unwrap_or(0)
    }

    fn event<'a>(&self, controller: &'a Controller) -> Option<&'a LogEvent> {
        controller.logs.events.at(*self.read.numbers.get(self.index())?)
    }

    fn step(&mut self, by: isize) {
        let next = keys::wrapped(self.index(), by, self.read.numbers.len());
        self.picked =
            (next > 0 || self.narrowed.followed.is_some()).then(|| self.read.numbers.get(next).copied()).flatten();
        self.property = None;
    }

    /// Narrows by something else: from the first row again.
    fn narrow(&mut self, change: impl FnOnce(&mut Narrowed)) {
        change(&mut self.narrowed);
        (self.picked, self.property) = (None, None);
    }

    /// What `Esc` takes back, the last thing opened first; false when there's nothing left but the screen.
    fn back(&mut self) -> bool {
        if self.property.is_some() {
            self.property = None;
        } else if self.details {
            self.details = false;
        } else if !self.narrowed.text.is_empty() {
            self.narrow(|narrowed| narrowed.text.clear());
        } else if self.narrowed.followed.is_some() {
            self.narrow(|narrowed| narrowed.followed = None);
        } else if self.narrowed.level.is_some() {
            self.narrow(|narrowed| narrowed.level = None);
        } else {
            return false;
        }
        true
    }
}

/// Whether there are events to show, or may be: lazyrunner listens for them, or some came.
pub fn there(controller: &Controller) -> bool {
    controller.logs.port.is_some() || controller.logs.events.newest() > 0
}

/// V: the focused app's events when it sent any, else every app's.
pub fn open(ui: &mut Ui, controller: &mut Controller) {
    if !there(controller) {
        controller.add_log(if controller.project.receive_logs { NO_PORT } else { OFF }, Hue::DarkGray);
        return;
    }
    ui.overlay = Some(Overlay::Events(Box::default()));
    if let Some(app) = controller.apps.get(ui.focus).map(|app| app.key.clone()) {
        on_app(ui, controller, &app);
    }
}

/// Narrowed to app `app`, when it sent any.
pub fn on_app(ui: &mut Ui, controller: &Controller, app: &str) {
    if controller.logs.events.received(app) > 0
        && let Some(view) = view_mut(ui)
    {
        view.narrowed.app = Some(app.to_string());
    }
}

/// The events narrowed as `narrowed` says: a request's from the requests view, an agent's query.
pub fn show(ui: &mut Ui, narrowed: Narrowed) {
    ui.overlay = Some(Overlay::Events(Box::new(View { narrowed, ..View::default() })));
}

/// The app the screen is looking at: the one it's narrowed to, or the picked event's.
pub fn looked_at(ui: &Ui, controller: &Controller) -> Option<String> {
    let Some(Overlay::Events(view)) = &ui.overlay else { return None };
    let picked = || view.picked.and_then(|picked| controller.logs.events.at(picked)).map(|event| event.app.clone());
    view.narrowed.app.clone().or_else(picked)
}

pub fn typing(ui: &Ui) -> bool {
    matches!(&ui.overlay, Some(Overlay::Events(view)) if view.typing)
}

fn view_mut(ui: &mut Ui) -> Option<&mut View> {
    match &mut ui.overlay {
        Some(Overlay::Events(view)) => Some(view),
        _ => None,
    }
}

/// A key on the screen: whether it took it - the rest go to the panel's actions.
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) -> bool {
    let Some(view) = view_mut(ui) else { return false };
    if view.typing {
        type_filter(view, name, key);
        return true;
    }
    view.refresh(controller);
    match name {
        "Escape" if view.back() => {}
        "Escape" | "q" | "V" => ui.overlay = None,
        "j" | "DownArrow" => view.step(1),
        "k" | "UpArrow" => view.step(-1),
        "Ctrl+D" | "PageDown" => view.step(PAGE as isize),
        "Ctrl+U" | "PageUp" => view.step(-(PAGE as isize)),
        "g" | "Home" | "<" => (view.picked, view.property) = (None, None),
        "G" | "End" | ">" => view.step(view.read.numbers.len() as isize),
        "]" | "[" => pick_property(view, controller, name == "]"),
        "Enter" | "Space" if view.property.is_some() => add_property(view, controller, Is::Equal),
        "x" if view.property.is_some() => add_property(view, controller, Is::Not),
        "Enter" | "Space" => view.details = !view.details,
        "/" => view.typing = true,
        "v" => {
            let level = view.narrowed.level;
            view.narrow(|narrowed| narrowed.level = next(&LEVELS, level.as_ref()).copied());
        }
        "a" => {
            let events = &controller.logs.events;
            let sent: Vec<String> =
                controller.apps.iter().map(|app| app.key.clone()).filter(|key| events.received(key) > 0).collect();
            let app = next(&sent, view.narrowed.app.as_ref()).cloned();
            view.narrow(|narrowed| narrowed.app = app);
        }
        "f" => follow(view, controller),
        "r" => open_request(ui, controller),
        "y" => {
            if let Some(event) = view.event(controller).map(as_text) {
                copy::put(ui.clipboard, controller, &event, "the event");
            }
        }
        _ => return false,
    }
    true
}

/// The one after `now` in `all`: the first after none, none after the last.
fn next<'a, T: PartialEq>(all: &'a [T], now: Option<&T>) -> Option<&'a T> {
    match now {
        None => all.first(),
        Some(now) => all.iter().skip_while(|each| *each != now).nth(1),
    }
}

fn type_filter(view: &mut View, name: &str, key: &KeyEvent) {
    match name {
        "Escape" => {
            view.typing = false;
            view.narrow(|narrowed| narrowed.text.clear());
        }
        "Enter" => view.typing = false,
        "Backspace" => view.narrow(|narrowed| {
            narrowed.text.pop();
        }),
        _ => {
            if let Some(letter) = keys::typed(key) {
                view.narrow(|narrowed| narrowed.text.push(letter));
            }
        }
    }
}

/// `f`: only the events of the picked one's request - its app's, and those of the apps it called - or every event
/// again.
fn follow(view: &mut View, controller: &mut Controller) {
    if view.narrowed.followed.is_some() {
        view.narrow(|narrowed| narrowed.followed = None);
        return;
    }
    let Some(followed) = view.event(controller).and_then(Followed::event) else {
        controller.add_log(NO_REQUEST, Hue::DarkGray);
        return;
    };
    let picked = view.read.numbers.get(view.index()).copied();
    view.narrow(|narrowed| *narrowed = Narrowed { followed: Some(followed), ..Narrowed::default() });
    view.picked = picked;
}

/// `r`: the picked event's request in the requests view, its details open.
fn open_request(ui: &mut Ui, controller: &mut Controller) {
    let Some(view) = view_mut(ui) else { return };
    let Some(event) = view.event(controller) else { return };
    let app = event.app.clone();
    let Some(followed) = Followed::event(event) else {
        controller.add_log(NO_REQUEST, Hue::DarkGray);
        return;
    };
    let its = |request: &&Request| {
        let same = |own: &Option<String>, wanted: &Option<String>| wanted.is_some() && own == wanted;
        request.app == app
            && if followed.request_id.is_some() {
                same(&request.request_id, &followed.request_id)
            } else {
                same(&request.trace, &followed.trace)
            }
    };
    let Some(selected) = controller.requests.items.iter().rev().find(its).map(|request| request.seq) else {
        controller.add_log(NOT_LISTED, Hue::DarkGray);
        return;
    };
    let opened = requests::View { follow: false, selected, details: true, ..requests::View::default() };
    ui.overlay = Some(Overlay::Requests(Box::new(opened)));
}

/// `]` `[`: the next or the previous property of the picked event, its details open.
fn pick_property(view: &mut View, controller: &Controller, forward: bool) {
    let count = view.event(controller).map_or(0, |event| event.properties.len());
    view.details = true;
    view.refresh(controller);
    view.property = match view.property {
        _ if count == 0 => None,
        None => Some(if forward { 0 } else { count - 1 }),
        Some(at) => Some(keys::wrapped(at, if forward { 1 } else { -1 }, count)),
    };
}

/// The picked property's value goes on the filter: only it, or without it - before what's typed, whose quote may still
/// be open.
fn add_property(view: &mut View, controller: &Controller, is: Is) {
    let picked = view.property.and_then(|at| {
        let (name, value) = view.event(controller)?.properties.iter().nth(at)?;
        Some(written(name, is, value))
    });
    let Some(picked) = picked else { return };
    view.narrow(|narrowed| {
        narrowed.text = format!("{picked} {}", narrowed.text.trim()).trim_end().to_string();
    });
}

/// An event as `y` copies it: as its column shows it, then its properties, one a line.
fn as_text(event: &LogEvent) -> String {
    let properties = event.properties.iter().map(|(name, value)| format!("{name}: {}", shown(value)));
    event.lines().into_iter().map(|(line, _)| line).chain(properties).collect::<Vec<_>>().join("\n")
}

/// A click on an event picks it, a second one opens its details.
pub fn click(ui: &mut Ui, controller: &mut Controller, target: Option<Target>, double: bool) -> bool {
    let Some(Target::Item(at)) = target else { return false };
    let Some(view) = view_mut(ui) else { return false };
    // As they were drawn: those that came since moved the rows.
    (view.picked, view.property) = (view.read.numbers.get(at).copied(), None);
    view.details |= double;
    view.refresh(controller);
    true
}

/// The first `most` letters of a text, without what would move the terminal's cursor.
fn plain(text: &str, most: usize) -> String {
    text.chars().take(most).map(|letter| if letter.is_control() { ' ' } else { letter }).collect()
}

/// The first `most` letters of a property's value, only what they need read: a whole response body can be in one.
fn start_of(value: &Value, most: usize) -> String {
    match shortened(value, most) {
        Value::String(text) => text,
        other => plain(&other.to_string(), most),
    }
}

/// A value whose texts and lists stop after `most`: no more of them shows.
fn shortened(value: &Value, most: usize) -> Value {
    match value {
        Value::String(text) => Value::String(plain(text, most)),
        Value::Array(items) => items.iter().take(most).map(|item| shortened(item, most)).collect(),
        Value::Object(fields) => {
            fields.iter().take(most).map(|(name, value)| (name.clone(), shortened(value, most))).collect()
        }
        other => other.clone(),
    }
}

pub(super) fn level_color(level: EventLevel) -> C {
    match level {
        EventLevel::Information => C::Cyan,
        level => hue_color(level.hues().0),
    }
}

pub(super) fn app_name(controller: &Controller, key: &str) -> String {
    controller.apps.iter().find(|app| app.key == key).map_or_else(|| key.to_string(), |app| app.name.clone())
}

pub fn rows(ui: &mut Ui, controller: &Controller, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let cursor = ui.cursor().to_string();
    let now = ui.now;
    let Some(view) = view_mut(ui) else { return Vec::new() };
    view.refresh(controller);
    view.drawing.note(view.narrowed.followed.as_ref(), &view.read.trail, now);
    let view = view.clone();
    let mut lines = vec![header(&view, controller, ui.nerd, &cursor)];
    lines.extend(viewbar::keys(if view.property.is_some() { PROPERTY_KEYS } else { KEYS }, cells));
    lines.push(Vec::new());
    let room = rows.saturating_sub(lines.len()).max(1);
    let share = |whole: usize| whole * DETAILS_SHARE.0 / DETAILS_SHARE.1;
    if !view.details {
        lines.extend(list(ui, controller, &view, (cells, room)));
    } else if cells >= BESIDE {
        let wide = share(cells);
        let left = list(ui, controller, &view, (cells - wide - 2, room));
        let right = details(&view, controller, (wide, room));
        lines.extend(requests::beside(left, right, cells - wide - 2, (wide, room)));
    } else {
        let high = share(room);
        let mut top = list(ui, controller, &view, (cells, room.saturating_sub(high + 1).max(1)));
        top.resize(room.saturating_sub(high + 1), Vec::new());
        lines.extend(top);
        lines.push(vec![seg("─".repeat(cells), C::FocusBorder)]);
        lines.extend(details(&view, controller, (cells, high)));
    }
    lines.resize(rows, Vec::new());
    lines.into_iter().map(|line| aim(fit(line, cells), Target::Box)).collect()
}

/// How many events show, the errors and warnings among them, and what narrows them.
fn header(view: &View, controller: &Controller, nerd: bool, cursor: &str) -> Vec<Seg> {
    let read = &view.read;
    let counted = |count: usize, what: &str| format!("{count} {what}{}", if count == 1 { "" } else { "s" });
    let lit = |count: usize, color: C| if count > 0 { color } else { C::DarkGray };
    let mut segs = viewbar::tab(nerd, (Icon::Events, C::Blue), "events", true);
    segs.extend([
        seg(format!("   {} shown · ", read.numbers.len()), C::DarkGray),
        seg(counted(read.errors, "error"), lit(read.errors, C::Red)),
        seg(" · ", C::DarkGray),
        seg(counted(read.warnings, "warning"), lit(read.warnings, C::Yellow)),
    ]);
    let narrowed = &view.narrowed;
    let mut said: Vec<String> = Vec::new();
    said.extend(narrowed.app.as_deref().map(|app| app_name(controller, app)));
    said.extend(narrowed.level.map(|level| format!("{level:?} and up")));
    said.extend(narrowed.followed.as_ref().map(|followed| format!("request {}", plain(followed.name(), NAMED_CELLS))));
    if view.typing || !narrowed.text.is_empty() {
        said.push(format!("/{}{}", plain(&narrowed.text, NAMED_CELLS), if view.typing { cursor } else { "" }));
    }
    if !said.is_empty() {
        segs.push(seg(format!("   [{}]", said.join(" · ")), C::Yellow));
    }
    segs
}

/// The events around the picked one, it on the bar, each a click away.
fn list(ui: &mut Ui, controller: &Controller, view: &View, (cells, room): (usize, usize)) -> Vec<Vec<Seg>> {
    let numbers = &view.read.numbers;
    if numbers.is_empty() {
        let why = if controller.logs.events.newest() == 0 { NONE_YET } else { NONE_PASS };
        return wrap(&[seg(format!(" {why}"), C::DarkGray)], cells, 1, room);
    }
    let trail = &view.read.trail;
    let lanes = nerv::lanes(ui, controller, trail, (cells, room, WHEN_CELLS + BADGE_CELLS + APP_CELLS + 1));
    let heading = lanes.as_ref().map_or_else(Vec::new, |lanes| lanes.heading(ui, WHEN_CELLS, (cells, room)));
    let room = room - heading.len();
    let index = view.index();
    let bar = ui.motion.bar_of(BAR, index, ui.now);
    let start = view.narrowed.followed.as_ref().and(view.read.first);
    let top = index.saturating_sub(room / 2).min(numbers.len().saturating_sub(room));
    let drawn = nerv::drawn(ui, &view.drawing, &numbers[top..numbers.len().min(top + room)]);
    let shown = numbers.iter().enumerate().skip(top).zip(drawn);
    let rows = shown.filter_map(|((at, number), drawn)| {
        let event = controller.logs.events.at(*number)?;
        let way = lanes.as_ref().map(|lanes| lanes.row(ui, at, drawn, at == bar));
        let row = fit(event_row(ui, controller, event, (start, way), cells), cells);
        Some(aim(if at == bar { focus_row(row, cells) } else { row }, Target::Item(at)))
    });
    heading.into_iter().chain(rows).collect()
}

/// `09:41:07.123 ERR Orders     Order 7 failed`; a followed request's by how long after its first they came, with its
/// `way` through the apps in NERV mode.
fn event_row(
    ui: &Ui,
    controller: &Controller,
    event: &LogEvent,
    (start, way): (Option<Timestamp>, Option<Vec<Seg>>),
    cells: usize,
) -> Vec<Seg> {
    let when = match start {
        Some(start) => {
            format!("{:>TIME_CELLS$}", format!("+{} ms", event.at.duration_since(start).as_millis()))
        }
        None => event.at.to_zoned_datetime(TimeZone::system()).strftime(CLOCK).to_string(),
    };
    let more = if event.exception.is_some() || event.message.trim_end().contains('\n') { " …" } else { "" };
    let body = if event.level == EventLevel::Information { C::Gray } else { level_color(event.level) };
    let plated = if way.is_some() { None } else { nerv::badge(ui, event.level) };
    let badge = plated.unwrap_or_else(|| seg(format!("{} ", event.level.badge()), level_color(event.level)));
    let mut row = vec![seg(format!(" {when} "), C::DarkGray)];
    row.extend(way.into_iter().flatten());
    row.extend([
        badge,
        seg(format!("{} ", pad(&app_name(controller, &event.app), APP_CELLS)), C::DarkCyan),
        seg(plain(event.first_line(), cells), body),
        seg(more, C::DarkGray),
    ]);
    row
}

/// The picked event in full: when, its level and app, its message, its properties - the picked one lit and in sight -
/// and its exception.
fn details(view: &View, controller: &Controller, (cells, room): (usize, usize)) -> Vec<Vec<Seg>> {
    let Some(event) = view.event(controller) else { return Vec::new() };
    let color = level_color(event.level);
    let at = event.at.to_zoned_datetime(TimeZone::system()).strftime(CLOCK).to_string();
    let mut lines = vec![vec![
        seg(format!("{:?}", event.level), color),
        seg(format!(" · {} · {at}", app_name(controller, &event.app)), C::DarkGray),
    ]];
    let row = |line: &str, color: C, indent: usize, most: usize| {
        wrap(&[seg(plain(line, cells * most), color)], cells, indent, most)
    };
    let message = event.message.lines().flat_map(|line| row(line, C::White, 0, MESSAGE_ROWS));
    lines.extend(message.take(MESSAGE_ROWS));
    lines.push(Vec::new());
    let names = event.properties.keys().map(|name| name.chars().count()).max().unwrap_or(0).min(NAME_CELLS);
    let mut in_sight = 0;
    for (place, (name, value)) in event.properties.iter().enumerate() {
        let picked = view.property == Some(place);
        if picked {
            in_sight = lines.len() + VALUE_ROWS;
        }
        let name = pad(&plain(name, names), names);
        let name = if picked { on(name, C::FocusText, C::FocusBack) } else { seg(name, C::DarkCyan) };
        let value = seg(format!("  {}", start_of(value, cells * VALUE_ROWS)), if picked { C::White } else { C::Gray });
        lines.extend(wrap(&[name, value], cells, names + 2, VALUE_ROWS));
    }
    if let Some(exception) = &event.exception {
        lines.push(Vec::new());
        // As many as fit below the picked property, and one more: it says that there are more.
        let most = in_sight.max(room) + 1;
        lines.extend(exception.lines().take(most).flat_map(|line| row(line, C::Red, 4, VALUE_ROWS)));
    }
    let top = in_sight.saturating_sub(room).min(lines.len().saturating_sub(room));
    let more = lines.len() > top + room;
    let mut lines: Vec<Vec<Seg>> = lines.into_iter().skip(top).take(room).collect();
    if more && let Some(last) = lines.last_mut() {
        *last = vec![seg(MORE, C::DarkGray)];
    }
    lines
}
