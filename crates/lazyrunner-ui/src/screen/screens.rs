//! The screens and the bar over each: every full screen - the stack, the requests, the migrations, the audit, lint, the
//! tests, the ports, the durations, the timeline - starts with a row naming them all with their keys, the open one
//! lit. A screen's key, or a click on its name, goes there from any other, on the app the open one is looking at: the
//! Map's picked box, the requests' app, the migrations' context, the audited app, the picked suite or port.

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::event_filter::Narrowed;

use super::actions::Run;
use super::icons::Icon;
use super::mouse::Target;
use super::seg::{Seg, seg, width};
use super::suites::Row;
use super::theme::C;
use super::{Overlay, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Stack,
    Problems,
    Requests,
    Events,
    Migrations,
    Audit,
    Lint,
    Tests,
    Ports,
    Durations,
    Timeline,
    Database,
}

impl Screen {
    pub const ALL: [Self; 12] = [
        Self::Stack,
        Self::Problems,
        Self::Requests,
        Self::Events,
        Self::Migrations,
        Self::Audit,
        Self::Lint,
        Self::Tests,
        Self::Ports,
        Self::Durations,
        Self::Timeline,
        Self::Database,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Stack => "K",
            Self::Requests => "H",
            Self::Events => "V",
            Self::Migrations => "M",
            Self::Audit => "A",
            Self::Lint => "I",
            Self::Tests => "T",
            Self::Ports => "P",
            Self::Durations => "D",
            Self::Problems => "E",
            Self::Timeline => "~",
            Self::Database => "d",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Stack => "Stack",
            Self::Requests => "Requests",
            Self::Events => "Events",
            Self::Migrations => "Migrations",
            Self::Audit => "Audit",
            Self::Lint => "Lint",
            Self::Tests => "Tests",
            Self::Ports => "Ports",
            Self::Durations => "Durations",
            Self::Problems => "Problems",
            Self::Timeline => "Timeline",
            Self::Database => "Database",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Stack => Icon::Stack,
            Self::Requests => Icon::Requests,
            Self::Events => Icon::Events,
            Self::Migrations => Icon::Migrations,
            Self::Audit => Icon::Shield,
            Self::Lint => Icon::Lint,
            Self::Tests => Icon::Tests,
            Self::Ports => Icon::Plug,
            Self::Durations => Icon::Hourglass,
            Self::Problems => Icon::Warnings,
            Self::Timeline => Icon::Timeline,
            Self::Database => Icon::Database,
        }
    }

    fn run(self) -> Run {
        match self {
            Self::Stack => Run::Stack,
            Self::Requests => Run::Requests,
            Self::Events => Run::Events,
            Self::Migrations => Run::Migrations,
            Self::Audit => Run::Audit,
            Self::Lint => Run::Lint,
            Self::Tests => Run::Tests,
            Self::Ports => Run::Ports,
            Self::Durations => Run::Durations,
            Self::Problems => Run::Problems,
            Self::Timeline => Run::Timeline,
            Self::Database => Run::Database,
        }
    }

    /// The screen with this key (its own, as a session keeps it).
    pub fn by_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|screen| screen.key() == key)
    }

    /// Its key as bound (#88): none when it's unbound.
    pub fn bound(self, ui: &Ui) -> Option<String> {
        ui.keymap.first(&super::keymap::id(&self.run()), self.key())
    }

    /// The screen a key as bound goes to.
    pub fn by_bound(ui: &Ui, key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|screen| screen.bound(ui).as_deref() == Some(key))
    }

    /// The screen open, if one is: the Code tab is the stack's.
    pub fn of(overlay: Option<&Overlay>) -> Option<Self> {
        Some(match overlay? {
            Overlay::Stack { .. } | Overlay::Code(_) | Overlay::Health { .. } | Overlay::Flame(_) => Self::Stack,
            Overlay::Requests(_) | Overlay::Compare(_) | Overlay::CompareAll(_) | Overlay::Burst(_) => Self::Requests,
            Overlay::Events(_) => Self::Events,
            Overlay::Migrations { .. } => Self::Migrations,
            Overlay::Audit { .. } => Self::Audit,
            Overlay::Lint(_) => Self::Lint,
            Overlay::Tests { .. } | Overlay::CompareSuites(_) => Self::Tests,
            Overlay::Ports { .. } => Self::Ports,
            Overlay::Durations { .. } => Self::Durations,
            Overlay::Problems(_) => Self::Problems,
            Overlay::Timeline(_) => Self::Timeline,
            _ => return None,
        })
    }
}

/// Whether `overlay` is a screen that comes back as it was when lazyrunner reopens, with nothing asked or going on in
/// it: a comparison, a burst or a profile wouldn't.
pub fn comes_back(overlay: &Overlay) -> bool {
    match overlay {
        Overlay::Compare(_)
        | Overlay::CompareAll(_)
        | Overlay::CompareSuites(_)
        | Overlay::Burst(_)
        | Overlay::Flame(_)
        | Overlay::Audit { confirm: true, .. }
        | Overlay::Audit { batch: true, .. }
        | Overlay::Ports { confirm: true, .. } => false,
        other => Screen::of(Some(other)).is_some(),
    }
}

/// The bar over `open`: each screen with its key - just the keys when the names don't fit - the open one lit, each a
/// click away; the events only where the profile has the apps send them.
pub fn bar(ui: &Ui, controller: &Controller, open: Screen, cells: usize) -> Vec<Seg> {
    let row = |names: bool| {
        let mut segs = Vec::new();
        let events = controller.logs.port.is_some() || open == Screen::Events;
        for screen in Screen::ALL.into_iter().filter(|screen| events || *screen != Screen::Events) {
            let target = Target::Screen(screen);
            let leaving = ui
                .screen_change
                .filter(|(_, to, at)| *to == open && moving(ui, *at, SLIDE))
                .is_some_and(|(from, ..)| from == screen);
            if leaving {
                segs.push(
                    super::seg::on(format!("  {} {}", key_of(ui, screen), screen.name()), C::Black, C::DarkGray)
                        .at(target),
                );
                continue;
            }
            if screen == open {
                let name = super::magi::screens::title(ui, screen).unwrap_or_else(|| screen.name().to_string());
                segs.push(super::viewbar::chip(ui.nerd, screen.icon(), &name).at(target));
                continue;
            }
            segs.push(seg(format!("  {}", key_of(ui, screen)), C::Cyan).at(target));
            if names {
                segs.push(seg(format!(" {}", screen.name()), C::DarkGray).at(target));
            }
        }
        segs
    };
    let named = row(true);
    if width(&named) <= cells { named } else { super::columns::fit(row(false), cells) }
}

/// A screen's key in the bar: `·` when it's unbound.
fn key_of(ui: &Ui, screen: Screen) -> String {
    screen.bound(ui).unwrap_or_else(|| "·".into())
}

/// How long a new screen slides in, and how far (a share of the width).
const SLIDE: std::time::Duration = std::time::Duration::from_millis(220);
const SLIDE_SHARE: f64 = 0.25;
/// How far the slide springs past its place.
const SPRING: f64 = 1.70158;
/// How long a key that did nothing shakes the hints.
pub const SHAKE: std::time::Duration = std::time::Duration::from_millis(160);

/// Whether a motion that began `at` is still under way, `length` long (never with reduced motion).
fn moving(ui: &Ui, at: std::time::Instant, length: std::time::Duration) -> bool {
    super::stack::moving(ui) && ui.now.saturating_duration_since(at) < length
}

/// The place of a screen in the bar.
fn place(screen: Screen) -> usize {
    Screen::ALL.iter().position(|each| *each == screen).unwrap_or(0)
}

/// A screen just switched to slides in from the side of its place in the bar, easing out.
/// Ease-out with a slight overshoot: past 1 a little before it settles at 1.
fn overshoot(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + (SPRING + 1.0) * t.powi(3) + SPRING * t.powi(2)
}

pub fn slide(ui: &Ui, body: Vec<Vec<Seg>>, cells: usize) -> Vec<Vec<Seg>> {
    let Some((from, to, at)) = ui.screen_change.filter(|(.., at)| moving(ui, *at, SLIDE)) else { return body };
    let t = ui.now.saturating_duration_since(at).as_secs_f64() / SLIDE.as_secs_f64();
    if super::magi::screens::labels(ui).is_some() {
        return super::magi::screens::feed(ui, body, t, cells);
    }
    slid(body, cells, t, place(to) > place(from))
}

/// `body` `t` of the way (0 to 1) through sliding in from the right (`forward`) or the left, `cells` wide: a screen's
/// slide, and a box's tab's.
pub fn slid(body: Vec<Vec<Seg>>, cells: usize, t: f64, forward: bool) -> Vec<Vec<Seg>> {
    let direction = if forward { 1.0 } else { -1.0 };
    // Springy: it overshoots its place a little and settles back.
    let shift = ((1.0 - overshoot(t)) * cells as f64 * SLIDE_SHARE * direction).round() as isize;
    if shift == 0 {
        return body;
    }
    let offset = shift.unsigned_abs();
    body.into_iter()
        .map(|line| {
            if shift > 0 {
                let mut shifted = vec![seg(" ".repeat(offset), C::Gray)];
                shifted.extend(line);
                super::columns::fit(shifted, cells)
            } else {
                let mut kept = Vec::new();
                let mut skipped = 0;
                for part in line {
                    let wide = unicode_width::UnicodeWidthStr::width(part.text.as_str());
                    if skipped + wide <= offset {
                        skipped += wide;
                        continue;
                    }
                    kept.push(part);
                }
                super::columns::fit(kept, cells)
            }
        })
        .collect()
}

/// Whether a screen switched to from another is sliding in.
pub fn sliding(ui: &Ui) -> bool {
    ui.screen_change.is_some_and(|(.., at)| moving(ui, at, SLIDE))
}

/// Whether a screen is sliding in or the hints shake.
pub fn animating(ui: &Ui) -> bool {
    sliding(ui) || ui.shake_at.is_some_and(|at| moving(ui, at, SHAKE))
}

/// The hints shifted a cell back and forth while a key that did nothing shakes them.
pub fn shaken(ui: &Ui, line: Vec<Seg>) -> Vec<Seg> {
    let Some(at) = ui.shake_at.filter(|at| moving(ui, *at, SHAKE)) else { return line };
    let step = (ui.now.saturating_duration_since(at).as_millis() / 40) % 2;
    if step == 0 {
        let mut shifted = vec![seg(" ", C::Gray)];
        shifted.extend(line);
        shifted
    } else {
        line
    }
}

/// The screen open: the database picker's, else the overlay's.
pub fn current(ui: &Ui) -> Option<Screen> {
    if ui.picker.is_some() { Some(Screen::Database) } else { Screen::of(ui.overlay.as_ref()) }
}

/// Whether the open screen takes typed text now: its keys are letters then.
fn typing(ui: &Ui) -> bool {
    if super::list_filter::typing(ui) {
        return true;
    }
    if let Some(picker) = &ui.picker {
        return picker.filtering
            || picker.new_name.is_some()
            || super::save_points::typing(ui)
            || super::database_files::typing(ui);
    }
    match &ui.overlay {
        Some(Overlay::Requests(view)) => view.typing || view.url_edit.is_some() || view.form.is_some(),
        Some(Overlay::Events(view)) => view.typing,
        Some(Overlay::Burst(view)) => matches!(view.stage, super::burst::Stage::Form(_)),
        Some(Overlay::Timeline(view)) => view.typing,
        Some(Overlay::Tests { .. }) => ui.tests_typing,
        Some(Overlay::Code(_)) => super::code::typing(ui),
        Some(Overlay::Flame(_)) => super::flame::typing(ui),
        Some(Overlay::Health { .. }) => ui.health_edit.is_some(),
        Some(Overlay::Problems(_)) => super::problems::typing(ui),
        _ => false,
    }
}

/// Another screen's key on a screen goes there; false for any other key.
pub fn switch_key(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    let Some(open) = current(ui) else { return false };
    // A card or a y/n box over the database screen has the keys, as the migrations' y/n box has them.
    if matches!(ui.overlay, Some(Overlay::Pull(_) | Overlay::Confirm(_))) {
        return false;
    }
    let Some(next) = Screen::by_bound(ui, name) else { return false };
    if next == open || typing(ui) || super::keys::prompt(ui) {
        return false;
    }
    go(ui, controller, next);
    true
}

/// Goes to `next`, on the app the open screen is looking at (its column focused, too); stays when `next` has nothing
/// to show (it says why). From a request's details the events are that request's.
pub fn go(ui: &mut Ui, controller: &mut Controller, next: Screen) {
    if current(ui) == Some(next) {
        return;
    }
    let app = looked_at(ui, controller);
    if let Some(at) = app {
        ui.focus = at;
    }
    let followed = (next == Screen::Events).then(|| super::requests::followed(ui, controller)).flatten();
    let open = ui.overlay.take();
    (ui.behind, ui.picker) = (None, None);
    super::keys::run(ui, controller, &next.run());
    if ui.overlay.is_none() && ui.picker.is_none() {
        ui.overlay = open;
        return;
    }
    if let Some(followed) = followed {
        super::events::show(ui, Narrowed { followed: Some(followed), ..Narrowed::default() });
    } else if let Some(at) = app {
        on_app(ui, controller, next, at);
    }
}

/// Opens `next` on app `at` when there is one, as its key would from a screen looking at that app.
pub fn open_on(ui: &mut Ui, controller: &mut Controller, next: Screen, at: Option<usize>) {
    if let Some(at) = at {
        ui.focus = at;
    }
    super::keys::run(ui, controller, &next.run());
    if let Some(at) = at {
        on_app(ui, controller, next, at);
    }
}

/// The app the open screen is looking at, by its place in the apps.
pub(super) fn looked_at(ui: &Ui, controller: &Controller) -> Option<usize> {
    let place = |key: &str| controller.apps.iter().position(|app| app.key == key);
    let key = match &ui.overlay {
        Some(Overlay::Stack { index, .. } | Overlay::Health { index, .. }) => {
            return (*index < controller.apps.len()).then_some(*index);
        }
        Some(Overlay::Audit { app, .. }) => return Some(*app),
        Some(Overlay::Code(view)) => {
            let picked = view.picked.as_deref().and_then(|id| {
                let map = controller.code_map()?;
                map.parts[map.find(id)?].app.clone()
            });
            view.app.clone().or(picked)
        }
        Some(Overlay::Requests(view)) => view.app.clone().or_else(|| {
            let selected = controller.requests.items.iter().find(|request| request.seq == view.selected);
            selected.filter(|_| !view.follow).map(|request| request.app.clone())
        }),
        Some(Overlay::Migrations { index, .. }) => {
            controller.contexts.as_deref().unwrap_or_default().get(*index).map(|context| context.app.clone())
        }
        Some(Overlay::Tests { index, .. }) => match super::suites::list_rows(controller).get(*index) {
            Some(Row::Suite(at)) => controller.suites.as_deref().unwrap_or_default().get(*at)?.app.clone(),
            _ => None,
        },
        Some(Overlay::Ports { .. }) => super::ports::picked_app(ui, controller),
        Some(Overlay::Lint(_)) => super::lint::looked_at(ui, controller),
        Some(Overlay::Events(_)) => super::events::looked_at(ui, controller),
        Some(Overlay::Flame(view)) => Some(view.app.clone()),
        Some(Overlay::Compare(view)) => Some(view.request.app.clone()),
        Some(Overlay::CompareAll(_)) => super::compare_all::picked_app(ui),
        Some(Overlay::Burst(view)) => Some(view.request.app.clone()),
        _ => None,
    };
    key.as_deref().and_then(place)
}

/// The screen just opened, on app `at`: its requests alone, its first context, its audit, its first
/// project that lints, its first suite, its port.
fn on_app(ui: &mut Ui, controller: &mut Controller, next: Screen, at: usize) {
    let Some(key) = controller.apps.get(at).map(|app| app.key.clone()) else { return };
    match (next, &mut ui.overlay) {
        (Screen::Requests, Some(Overlay::Requests(view))) => view.app = Some(key),
        (Screen::Migrations, Some(Overlay::Migrations { index, .. })) => {
            let contexts = controller.contexts.as_deref().unwrap_or_default();
            if let Some(found) = contexts.iter().position(|context| context.app == key) {
                *index = found;
            }
        }
        (Screen::Audit, Some(Overlay::Audit { app, .. })) => *app = at,
        (Screen::Lint, _) => super::lint::on_app(ui, controller, &key),
        (Screen::Events, _) => super::events::on_app(ui, controller, &key),
        (Screen::Tests, Some(Overlay::Tests { index, .. })) => {
            let suites = controller.suites.as_deref().unwrap_or_default();
            let mine = |row: &Row| matches!(row, Row::Suite(suite) if suites[*suite].app.as_deref() == Some(&key));
            if let Some(row) = super::suites::list_rows(controller).iter().position(mine) {
                *index = row;
            }
        }
        (Screen::Ports, _) => {
            if let Some(port) = controller.port(&key) {
                super::ports::open(ui, controller, Some(port));
            }
        }
        _ => {}
    }
}
