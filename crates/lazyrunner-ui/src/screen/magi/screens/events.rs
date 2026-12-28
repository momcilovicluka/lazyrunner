//! The events (`V`) in NERV mode, as 傍受記録 · INTERCEPT: on the list a warning's level 注意 WRN and an error's 危険
//! ERR, and a followed request's way through the apps in lanes beside its events, one an app in the order they were
//! first heard - `●` an event under its app, `╳` an error, `┊` an app that's heard from again, and a line from an
//! event to the next one's app when that's another. A line says only that: an event doesn't know what called it, so
//! the heading does too. The path is drawn from the first event on as the request is followed, and on to those that
//! come after.

use std::time::{Duration, Instant};

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::event_filter::{self, Followed};
use lazyrunner_core::run::log_events::{EventLevel, LogEvent};
use unicode_width::UnicodeWidthStr;

use super::super::super::events::{app_name, level_color};
use super::super::super::seg::{Seg, pad, seg, styled};
use super::super::super::theme::C;
use super::super::super::{Overlay, Ui, stack};
use super::super::canvas::{Rgb, hue, mix};
use super::super::nerv;
use super::super::poly::ACROSS;
use super::{labels, plate};

const DANGER: &str = "危険";
const CAUTION: &str = "注意";
/// An event's mark, an error's, and one of the apps that share the last lane.
const HEARD: char = '●';
const FAILED: char = '╳';
const SHARED: char = '○';
/// An app that's heard from again, and a line's corner down into the next event's lane: to the right, to the left.
const LIFE: char = '┊';
const CORNERS: (char, char) = ('┐', '┌');
/// What a line means, long and as short as fits beside any lanes.
const MEANS: [&str; 2] =
    ["─┐ the next event shown came from another app - not proof of a call", "─┐ next event, no proven call"];
/// A lane's cells, at least and at most, and those between an app's name and the next lane.
const LANE: (usize, usize) = (4, 12);
const NAME_GAP: usize = 2;
/// The lanes take at most this share of the list, and leave a message this many cells.
const LANES_SHARE: usize = 3;
const MESSAGE_LEAST: usize = 16;
/// The heading's rows: the request in a line, from this many rows of list on, and the lanes' names - no lanes below
/// this many.
const SUMMED_FROM: usize = 10;
const NAMED_FROM: usize = 5;
/// The path's drawing: what a row takes, all the rows in view together at most, and how long a mark glows after.
const ROW: Duration = Duration::from_millis(90);
const PATH: Duration = Duration::from_millis(1200);
const GLOW: Duration = Duration::from_millis(250);
/// The share of a row's time its mark is there before the line leaves it.
const LEAVES: f64 = 0.3;

/// An app of the request: the first and the last of the events shown that are its, and whether one is an error.
#[derive(Clone, Debug)]
struct App {
    key: String,
    span: (usize, usize),
    failed: bool,
}

impl App {
    /// App `key` among the events `shown`; none when none of them is its.
    fn of(key: &str, shown: &[(u64, &LogEvent)]) -> Option<Self> {
        let mut own = shown.iter().enumerate().filter(|(_, (_, event))| event.app == key);
        let (first, (_, event)) = own.next()?;
        let alone = Self { key: key.to_string(), span: (first, first), failed: failed(event.level) };
        Some(own.fold(alone, |app, (at, (_, event))| Self {
            span: (first, at),
            failed: app.failed || failed(event.level),
            ..app
        }))
    }
}

/// A followed request's events as they show, by app: the apps in the order they were first heard, each event's app and
/// level, how many events and apps the request has whether they show or not, how long it took, and its newest event.
#[derive(Clone, Debug, Default)]
pub struct Trail {
    apps: Vec<App>,
    stops: Vec<(usize, EventLevel)>,
    whole: (usize, usize),
    took: i128,
    newest: u64,
}

impl Trail {
    /// The trail of the events `shown` out of the `whole` request's, both by when they happened.
    pub fn of(shown: &[(u64, &LogEvent)], whole: &[(u64, &LogEvent)]) -> Self {
        let heard = event_filter::apps(whole);
        let apps: Vec<App> = heard.iter().filter_map(|key| App::of(key, shown)).collect();
        let place = |event: &LogEvent| apps.iter().position(|app| app.key == event.app);
        let stops = shown.iter().filter_map(|(_, event)| Some((place(event)?, event.level))).collect();
        let ends = whole.first().zip(whole.last());
        Self {
            stops,
            apps,
            whole: (whole.len(), heard.len()),
            took: ends.map_or(0, |((_, first), (_, last))| last.at.duration_since(first.at).as_millis()),
            newest: whole.iter().map(|(number, _)| *number).max().unwrap_or(0),
        }
    }

    /// `one request · 3 of 7 events · 3 apps · 201 ms`.
    fn summed(&self) -> String {
        let counted = |shown: usize, whole: usize, what: &str| {
            let of = if shown == whole { String::new() } else { format!("{shown} of ") };
            format!("{of}{whole} {what}{}", if whole == 1 { "" } else { "s" })
        };
        let (events, apps) = self.whole;
        let (events, apps) = (counted(self.stops.len(), events, "event"), counted(self.apps.len(), apps, "app"));
        format!("one request · {events} · {apps} · {} ms", self.took)
    }
}

fn failed(level: EventLevel) -> bool {
    level >= EventLevel::Error
}

/// The path's drawing: whose, the events it draws (those after a number), since when, and the newest event it knows.
#[derive(Clone, Debug, Default)]
pub struct Drawing {
    followed: Option<Followed>,
    after: u64,
    since: Option<Instant>,
    newest: u64,
}

impl Drawing {
    /// Begins anew for another request, and for the events that came since the last one ended; those that come while
    /// it runs join it.
    pub fn note(&mut self, followed: Option<&Followed>, trail: &Trail, now: Instant) {
        if self.followed.as_ref() != followed {
            let since = followed.is_some().then_some(now);
            *self = Self { followed: followed.cloned(), after: 0, since, newest: trail.newest };
        } else if trail.newest > self.newest {
            if !self.runs(now) {
                (self.after, self.since) = (self.newest, Some(now));
            }
            self.newest = trail.newest;
        }
    }

    fn runs(&self, now: Instant) -> bool {
        self.since.is_some_and(|since| now.saturating_duration_since(since) < PATH + GLOW)
    }
}

/// Whether the path is being drawn this frame.
pub fn moving(ui: &Ui) -> bool {
    let running = matches!(&ui.overlay, Some(Overlay::Events(view)) if view.drawing.runs(ui.now));
    running && stack::moving(ui) && labels(ui).is_some()
}

/// A level's badge on the list: an error's and a warning's with their plate, the rest as far in; none outside NERV
/// mode, and as it is in English alone.
pub fn badge(ui: &Ui, level: EventLevel) -> Option<Seg> {
    let labels = labels(ui)?;
    if labels.english {
        return None;
    }
    let said = match level {
        level if failed(level) => plate(labels, (DANGER, level.badge())),
        EventLevel::Warning => plate(labels, (CAUTION, level.badge())),
        level => format!("{} {}", " ".repeat(DANGER.width()), level.badge()),
    };
    Some(seg(format!("{said} "), level_color(level)))
}

/// What a cell of the lanes is for: its colour as the theme names it (on the selection bar) and as it is beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ink(C, Rgb);

/// A lane as it's drawn: its name, the events between which its app is heard, and whether one is an error.
#[derive(Clone, Debug)]
struct Lane {
    name: String,
    span: (usize, usize),
    failed: bool,
}

/// The lanes beside the events in view: each `wide` cells, the last shared by the apps there's no room for.
pub struct Lanes<'a> {
    trail: &'a Trail,
    lanes: Vec<Lane>,
    wide: usize,
}

/// The lanes for a list `cells` wide and `rows` high whose rows take `fixed` cells beside them and the message: none
/// outside NERV mode, without a request followed or without room.
pub fn lanes<'a>(
    ui: &Ui,
    controller: &Controller,
    trail: &'a Trail,
    (cells, rows, fixed): (usize, usize, usize),
) -> Option<Lanes<'a>> {
    labels(ui).filter(|_| rows >= NAMED_FROM && !trail.stops.is_empty())?;
    let room = (cells / LANES_SHARE).min(cells.saturating_sub(fixed + MESSAGE_LEAST));
    let fit = (room / LANE.0).min(trail.apps.len());
    if fit == 0 || (fit == 1 && trail.apps.len() > 1) {
        return None;
    }
    let named =
        |app: &App| Lane { name: app_name(controller, &app.key).to_uppercase(), span: app.span, failed: app.failed };
    let alone = if fit < trail.apps.len() { fit - 1 } else { fit };
    let lanes: Vec<Lane> = trail.apps[..alone].iter().map(named).chain(shared(&trail.apps[alone..])).collect();
    let name = lanes.iter().map(|lane| lane.name.width() + NAME_GAP).max().unwrap_or(LANE.0);
    let wide = (room / lanes.len()).min(name).clamp(LANE.0, LANE.1);
    Some(Lanes { trail, lanes, wide })
}

/// The lane `apps` share, named by how many they are; none without any.
fn shared(apps: &[App]) -> Option<Lane> {
    let first = apps.iter().map(|app| app.span.0).min()?;
    let last = apps.iter().map(|app| app.span.1).max()?;
    Some(Lane { name: format!("+{}", apps.len()), span: (first, last), failed: apps.iter().any(|app| app.failed) })
}

impl Lanes<'_> {
    /// The lane of the `at`th event.
    fn of(&self, at: usize) -> Option<usize> {
        self.trail.stops.get(at).map(|(app, _)| (*app).min(self.lanes.len() - 1))
    }

    fn failed(&self, at: usize) -> bool {
        self.trail.stops.get(at).is_some_and(|(_, level)| failed(*level))
    }

    /// The rows over the list, `lead` cells before the lanes: the request in a line, and the lanes' names - red for an
    /// app with an error - with what a line means.
    pub fn heading(&self, ui: &Ui, lead: usize, (cells, rows): (usize, usize)) -> Vec<Vec<Seg>> {
        let accent = |bold| nerv::style(ui, hue::accent(), bold);
        let mut names = vec![seg(" ".repeat(lead), C::Gray)];
        names.extend(self.lanes.iter().map(|lane| {
            let ink = if lane.failed { nerv::style(ui, hue::bad(), true) } else { accent(true) };
            styled(format!("{} ", pad(&lane.name, self.wide - 1)), ink)
        }));
        let room = cells.saturating_sub(lead + self.lanes.len() * self.wide);
        let means = MEANS.iter().find(|means| means.width() <= room).filter(|_| self.crosses());
        names.extend(means.map(|means| styled(*means, nerv::style(ui, hue::accent_dim(), false))));
        let summed = (rows >= SUMMED_FROM).then(|| vec![styled(format!(" {}", self.trail.summed()), accent(false))]);
        summed.into_iter().chain([names]).collect()
    }

    /// Whether an event is followed by one in another lane.
    fn crosses(&self) -> bool {
        (1..self.trail.stops.len()).any(|at| self.of(at - 1) != self.of(at))
    }

    /// The lanes' cells beside the `at`th event, `drawn` of the way (0 to 1, and past it while its mark glows), plain
    /// on the selection `bar`.
    pub fn row(&self, ui: &Ui, at: usize, drawn: f64, bar: bool) -> Vec<Seg> {
        let mut cells: Vec<(char, Ink)> = vec![(' ', life()); self.lanes.len() * self.wide];
        if let Some(here) = self.of(at).filter(|_| drawn > 0.0) {
            for (place, lane) in self.lanes.iter().enumerate() {
                if lane.span.0 < at && at < lane.span.1 {
                    cells[place * self.wide] = (LIFE, life());
                }
            }
            self.line(&mut cells, (at, here), drawn);
            cells[here * self.wide] = self.mark(at, here, drawn);
        }
        painted(ui, &cells, bar)
    }

    /// The line from event `at` in lane `here` to the next one's, when that's another, as far as it's drawn: red
    /// between two errors.
    fn line(&self, cells: &mut [(char, Ink)], (at, here): (usize, usize), drawn: f64) {
        let Some(next) = self.of(at + 1).filter(|next| *next != here) else { return };
        let ink = if self.failed(at) && self.failed(at + 1) { error() } else { Ink(C::FocusBorder, hue::accent()) };
        let whole = here.abs_diff(next) * self.wide;
        let far = (((drawn - LEAVES) / (1.0 - LEAVES)).clamp(0.0, 1.0) * whole as f64) as usize;
        for step in 1..=far {
            let (cell, corner) =
                if next > here { (here * self.wide + step, CORNERS.0) } else { (here * self.wide - step, CORNERS.1) };
            cells[cell] = (if step == whole { corner } else { ACROSS }, ink);
        }
    }

    /// The `at`th event's mark: bright as the path gets there, then in its level's colour.
    fn mark(&self, at: usize, here: usize, drawn: f64) -> (char, Ink) {
        let level = self.trail.stops[at].1;
        let Ink(plain, color) = match level {
            level if failed(level) => error(),
            EventLevel::Warning => Ink(C::Yellow, hue::busy()),
            EventLevel::Information => Ink(C::Green, hue::good()),
            _ => Ink(C::DarkGray, hue::good_dim()),
        };
        let glyph = match level {
            level if failed(level) => FAILED,
            _ if self.shares(here) => SHARED,
            _ => HEARD,
        };
        (glyph, Ink(plain, mix(hue::bright(), color, (drawn - 1.0).clamp(0.0, 1.0))))
    }

    /// Whether more than one app is in lane `place`.
    fn shares(&self, place: usize) -> bool {
        place + 1 == self.lanes.len() && self.lanes.len() < self.trail.apps.len()
    }
}

fn error() -> Ink {
    Ink(C::Red, hue::bad())
}

fn life() -> Ink {
    Ink(C::DarkGray, hue::accent_dim())
}

/// Cells in their colours, joined where they meet: the theme's own on the selection bar, which has its own of each.
fn painted(ui: &Ui, cells: &[(char, Ink)], bar: bool) -> Vec<Seg> {
    let runs = cells.chunk_by(|a, b| a.1 == b.1);
    runs.map(|run| {
        let text: String = run.iter().map(|(glyph, _)| glyph).collect();
        let Ink(plain, color) = run[0].1;
        if bar { seg(text, plain) } else { styled(text, nerv::style(ui, color, false)) }
    })
    .collect()
}

/// How far each of the events in view is drawn, by their `numbers`: 0 before the path gets there, 1 once it left,
/// 2 once its mark's glow is over - as all are with nothing moving.
pub fn drawn(ui: &Ui, drawing: &Drawing, numbers: &[u64]) -> Vec<f64> {
    let Some(since) = drawing.since.filter(|_| stack::moving(ui) && drawing.runs(ui.now)) else {
        return vec![2.0; numbers.len()];
    };
    let gone = ui.now.saturating_duration_since(since).as_secs_f64();
    let new = |number: &u64| *number > drawing.after;
    let count = numbers.iter().filter(|number| new(number)).count().max(1);
    let row = ROW.as_secs_f64().min(PATH.as_secs_f64() / count as f64);
    let mut turn = 0.0;
    let far = numbers.iter().map(|number| {
        if !new(number) {
            return 2.0;
        }
        let through = gone - turn * row;
        turn += 1.0;
        match through {
            through if through < 0.0 => 0.0,
            through if through < row => (through / row).max(f64::MIN_POSITIVE),
            through => 1.0 + ((through - row) / GLOW.as_secs_f64()).min(1.0),
        }
    });
    far.collect()
}
