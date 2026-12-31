//! `Alt+o`: Seq's page in the browser, on what's looked at - the request picked in `H`, the focused app from its
//! column, else its events page. Only once Seq answers: until then the log says how far it is, and without one what
//! would give one.

use lazyrunner_core::output::Hue;
use lazyrunner_core::profile::{App, services};
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::controller::seq_web::{Seq, SeqPage};
use lazyrunner_core::run::log_reach::{self, Reach};
use lazyrunner_core::run::requests::Request;
use lazyrunner_core::run::seq_web;

use super::actions::Run;
use super::{Overlay, Ui};

pub const KEY: &str = "Alt+o";
const NO_SEQ: &str = "No Seq here: \"services\": [\"seq\"] in the profile runs one in a container, [\"seq:installed\"] uses \
                      the one installed on this computer, and one in a compose app of your own (datalust/seq) opens too";

/// What Seq is opened on.
enum About {
    Request(Box<Request>),
    App(Box<App>),
    Everything,
}

/// `Alt+o`, and "Open Seq" in the palette.
pub fn open(ui: &Ui, controller: &mut Controller) {
    let Some(seq) = controller.seq() else { return controller.add_log(NO_SEQ, Hue::Yellow) };
    match seq.port.filter(|_| seq.state == Seq::Ready) {
        Some(port) => open_on(ui, controller, port, about(ui, controller)),
        None => controller.add_log(not_ready(controller, &seq), Hue::Yellow),
    }
}

/// Seq's events page, when app `index` is Seq and it answers: false otherwise.
pub fn open_box(ui: &Ui, controller: &mut Controller, index: usize) -> bool {
    let Some(port) = ready_box(controller, index) else { return false };
    open_on(ui, controller, port, About::Everything);
    true
}

/// The port of the page app `index`'s box opens: it is Seq, and it answers.
pub fn ready_box(controller: &Controller, index: usize) -> Option<u16> {
    let seq = controller.seq().filter(|seq| seq.app == index && seq.state == Seq::Ready)?;
    seq.port.filter(|_| controller.is_only_seq(index))
}

/// The key as a screen's hints have it, while there's a Seq to open.
pub fn hint(ui: &Ui, controller: &Controller) -> String {
    let key = controller.seq().and_then(|_| ui.keymap.first(&super::keymap::id(&Run::OpenSeq), KEY));
    key.map(|key| format!(" · {key} in Seq")).unwrap_or_default()
}

/// Why its page isn't opened yet, and what to do about it.
fn not_ready(controller: &Controller, seq: &SeqPage) -> String {
    let name = &controller.apps[seq.app].name;
    match seq.state {
        Seq::Stopped => format!("Seq isn't running: start {name}, then open it"),
        Seq::Down => format!("✗ Seq isn't answering - {name}'s column says why"),
        Seq::NoPage => format!(
            "Seq runs, but {name} doesn't publish its page (port {} in its container) on this computer",
            seq_web::CONTAINER_PORT
        ),
        Seq::Starting | Seq::Ready => "Seq is still starting - try again in a moment".into(),
    }
}

/// What the screen is on: a request picked in `H` (under the palette too), the focused app from the columns.
fn about(ui: &Ui, controller: &Controller) -> About {
    match ui.overlay.as_ref().or(ui.behind.as_ref()) {
        Some(Overlay::Requests(view)) => super::requests::picked(view, controller)
            .map_or(About::Everything, |request| About::Request(Box::new(request.clone()))),
        Some(_) => About::Everything,
        None if ui.picker.is_some() => About::Everything,
        None => controller.apps.get(ui.focus).map_or(About::Everything, |app| About::App(Box::new(app.clone()))),
    }
}

fn open_on(ui: &Ui, controller: &mut Controller, port: u16, about: About) {
    let filter = match &about {
        About::Request(request) => Some(seq_web::of_request(request)),
        About::App(app) => seq_web::of_app(&controller.root, app),
        About::Everything => None,
    };
    let app = match about {
        About::Request(request) => controller.app(&request.app).cloned(),
        About::App(app) => Some(*app).filter(|app| !controller.is_compose(&app.key) && !services::is_installed(app)),
        About::Everything => None,
    };
    let filtered = seq_web::events_page(port, filter.as_deref());
    let Some(page) = filtered.clone().or_else(|| seq_web::events_page(port, None)) else { return };
    if !(ui.opener)(&page) {
        return controller.add_log(format!("✗ Couldn't open Seq ({})", seq_web::address(port)), Hue::Red);
    }
    let on = match filter {
        Some(_) if filtered.is_none() => " - all its events: the filter would be too long for an address".into(),
        Some(filter) => format!(" on {filter}"),
        None => app.as_ref().map_or(String::new(), |app| {
            format!(" - all its events: {}'s aren't told apart, as only a .NET app's name is known there", app.name)
        }),
    };
    controller.add_log(format!("Opening Seq ({}){on}", seq_web::address(port)), Hue::DarkGray);
    if let Some(app) = app {
        say_what_it_lacks(controller, &app);
    }
}

/// An app whose events lazyrunner takes in sends none to Seq: an empty page would look like an app that logs nothing.
fn say_what_it_lacks(controller: &mut Controller, app: &App) {
    let taken = controller.logs.port.is_some() && log_reach::reach(&controller.root, app) == Some(Reach::Sends);
    if taken {
        let said = format!(
            "{}'s structured logs come to lazyrunner (V shows them), not to Seq: \"logs\" in the profile says so",
            app.name
        );
        controller.add_log(said, Hue::Yellow);
    }
}
