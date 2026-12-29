//! Follow mode (`F`): the screen follows an agent working over MCP - the column, the lines, the requests, the suite,
//! the migrations, the database screen (on the connection string it adds or switches to), the stack or code map, the ports, the audit, the durations, the timeline, the start sheet or the
//! marks it reads come into view, what it read outlined for a few seconds - while your keys rest (all but `F` and
//! `Ctrl+C`; the mouse too). `F` again gives them back and puts the screen back as it was; the places the agent took
//! you stay in the jump list (`Ctrl+O`); `F` once more follows again, on the screen the agent is at. With
//! `followAgent` (`, F`, on by default) an agent's call starts it - not again while that agent works, once you've
//! taken the keys back - and while the terminal is in the background, a notification says an agent is at work.
//! It follows one agent, its leader (1.158.0): the first to call once it's on (or the one whose screen `F` showed).
//! The others' calls run and are logged with who made them, but never move the screen, take keys or open views. With
//! several agents about, `F` hands the lead to the next one that called in the last 10 minutes - and, once each has
//! led, gives the keys back. The panel's chip names the leader; a new one's name rolls in like an odometer. While
//! following, the keys row's `F` pulses, and a key that rests shakes the row and flashes it purple (#124).

use std::collections::{HashSet, VecDeque};
use std::time::{Duration, Instant};

use lazyrunner_core::config::Toggle;
use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use ratatui::style::{Color, Style};
use serde_json::Value;

use super::actions::Run;
use super::jumps::{self, Place};
use super::motion::Spot;
use super::mouse::Target;
use super::requests::{self, Tab};
use super::seg::{Seg, on, seg, styled};
use super::suites::{self, Row};
use super::theme::C;
use super::{Overlay, Ui, columns};

/// The agent's calls the panel keeps in words.
const TICKER: usize = 4;
/// An agent quiet this long is done: `followAgent` follows the next call again.
const QUIET: Duration = Duration::from_secs(120);
const KEYS_BACK: &str = "  your keys back   ";
/// How long the `F` tile takes to go dark and bright again while following.
const PULSE: Duration = Duration::from_millis(1000);
/// How far the `F` tile's brightest goes toward white, and its darkest toward the panel's background.
const GLOW: f64 = 0.35;
const FADE: f64 = 0.85;
/// The panel's background when the theme doesn't say it, and white, for the `F` tile's pulse.
const DARK: (u8, u8, u8) = (0, 0, 0);
const WHITE: (u8, u8, u8) = (255, 255, 255);
/// How long the keys row flashes after a key that rests, and each flash's half.
const REFUSED: Duration = Duration::from_millis(480);
const REFUSED_BLINK: Duration = Duration::from_millis(120);
/// A new leader's name rolls in over this long.
pub const ROLL: Duration = Duration::from_millis(200);
const LETTERS: u32 = 26;

#[derive(Debug, Default)]
pub struct Follow {
    pub on: bool,
    /// The agent followed (its identity): the leader. Empty until one calls.
    pub client: String,
    /// The leader before, and when the lead changed: its chip's name rolls.
    pub led: Option<(String, Instant)>,
    /// The agents that led since `F` started following: `F` hands the lead to one that hasn't.
    visited: Vec<String>,
    /// Its last calls in words, oldest first.
    pub ticker: VecDeque<String>,
    /// The screen when following began: where you were, each column's scroll, the zoom.
    from: Option<(Place, Vec<usize>, bool)>,
    /// The keys were taken back while the agent worked: `followAgent` waits for it to go quiet.
    declined: bool,
    last_call: Option<Instant>,
    /// The agent's last call - its op, arguments and answer: `F` follows again on its screen.
    last: Option<(String, Value, Value)>,
    /// A notification said an agent is at work while the terminal was in the background (again once it's been seen).
    pub notified: bool,
    /// When a key was pressed that rests while following: the keys row flashes.
    pub refused: Option<Instant>,
}

/// F: follow the agent, hand the lead to the next agent that called lately, or take the keys back - the screen back
/// as it was.
pub fn toggle(ui: &mut Ui, controller: &mut Controller) {
    if !ui.follow.on {
        let recent = ui.follow.last_call.is_some_and(|at| ui.now.saturating_duration_since(at) <= QUIET);
        if !recent {
            ui.follow.client.clear();
        }
        ui.follow.visited = Vec::from_iter((!ui.follow.client.is_empty()).then(|| ui.follow.client.clone()));
        start(ui, controller);
        return;
    }
    if let Some(next) = next_leader(ui) {
        lead(ui, &next);
        ui.follow.visited.push(next.clone());
        let name = super::agent_chips::name(controller, &next);
        controller.add_log(format!("Following {name} now - F for the next agent, or your keys back"), Hue::Magenta);
        return;
    }
    ui.follow.visited.clear();
    ui.follow.on = false;
    ui.follow.declined = true;
    if let Some((place, scrolls, zoom)) = ui.follow.from.take() {
        for (state, scroll) in controller.states.iter_mut().zip(scrolls) {
            state.scroll = scroll;
        }
        if place.view.is_none() && !matches!(ui.overlay, Some(Overlay::Checklist(_))) {
            ui.overlay = None; // a view the jump list doesn't keep (the stack map, the durations...)
        }
        jumps::go(ui, controller, &place);
        ui.zoom = zoom;
    }
    controller.add_log("Your keys again - Ctrl+O walks back through where the agent took you.", Hue::DarkGray);
}

fn start(ui: &mut Ui, controller: &mut Controller) {
    super::select::cancel(ui, controller);
    ui.follow.on = true;
    ui.follow.declined = false;
    let scrolls = controller.states.iter().map(|state| state.scroll).collect();
    ui.follow.from = Some((jumps::here(ui, controller), scrolls, ui.zoom));
    controller
        .add_log("Following the agent: the screen shows what it reads - F gives you the keys back.", Hue::Magenta);
    // Where the agent is: its last call's screen.
    if let Some((op, args, result)) = ui.follow.last.clone() {
        let before = jumps::before(ui, controller);
        let said = show(ui, controller, &op, &args, &result);
        jumps::noticed(ui, controller, before);
        if let Some(said) = said {
            remember(ui, said);
        }
    }
}

/// A call in words, in the ticker - once while it's said again (a wait asks over and over).
fn remember(ui: &mut Ui, said: String) {
    if ui.follow.ticker.back() == Some(&said) {
        return;
    }
    ui.follow.ticker.push_back(said);
    while ui.follow.ticker.len() > TICKER {
        ui.follow.ticker.pop_front();
    }
}

/// While the terminal is in the background (it said so), the first call of an agent at work says so in a
/// notification - again once you've been back.
fn notify_away(ui: &mut Ui, controller: &mut Controller, client: &str, what: String) {
    if ui.terminal_focused != Some(false) || ui.follow.notified || !controller.setting(Toggle::FollowAgent) {
        return;
    }
    ui.follow.notified = true;
    let name = super::agent_chips::name(controller, client);
    controller.notifications.push((format!("{name} is working in lazyrunner"), what));
}

/// The next agent to lead: one that called in the last 10 minutes and hasn't led since following began, in name
/// order after the leader.
fn next_leader(ui: &Ui) -> Option<String> {
    let mut recent = super::agent_chips::recent(ui);
    recent.sort();
    let after = recent.iter().position(|identity| *identity > ui.follow.client).unwrap_or(0);
    recent.rotate_left(after);
    recent.into_iter().find(|identity| !ui.follow.visited.contains(identity))
}

/// Whether you follow `identity` now: then even its calls that ask not to be followed (a dashboard's reads) move the
/// screen - you picked it with F.
pub fn leads(ui: &Ui, identity: &str) -> bool {
    ui.follow.on && ui.follow.client == identity
}

/// `identity` leads from now: the chip's name rolls to it.
fn lead(ui: &mut Ui, identity: &str) {
    if ui.follow.client != identity {
        let before = std::mem::replace(&mut ui.follow.client, identity.to_string());
        ui.follow.led = Some((before, ui.now));
    }
}

/// An agent's call, answered: following, the screen goes where its leader looked - another agent's call moves nothing.
pub fn agent_call(ui: &mut Ui, controller: &mut Controller, op: &str, args: &Value, result: &Value, client: &str) {
    let now = ui.now;
    if ui.follow.on && !ui.follow.client.is_empty() && ui.follow.client != client {
        return;
    }
    if ui.follow.last_call.is_none_or(|at| now.saturating_duration_since(at) > QUIET) {
        ui.follow.declined = false;
        ui.follow.notified = false;
    }
    ui.follow.last_call = Some(now);
    if ui.follow.on {
        lead(ui, client);
        if !ui.follow.visited.iter().any(|led| led == client) {
            ui.follow.visited.push(client.to_string());
        }
    } else {
        ui.follow.client = client.to_string();
        ui.follow.visited = vec![client.to_string()];
    }
    ui.follow.last = Some((op.to_string(), args.clone(), result.clone()));
    let what = result["doing"].as_str().map_or_else(|| op.replace('_', " "), str::to_string);
    if !ui.follow.on && !ui.follow.declined && controller.setting(Toggle::FollowAgent) && jumps::can_travel(ui) {
        start(ui, controller); // on this call's screen
        let said = ui.follow.ticker.back().cloned().unwrap_or(what);
        notify_away(ui, controller, client, said);
        return;
    }
    if !ui.follow.on {
        notify_away(ui, controller, client, what);
        return;
    }
    let before = jumps::before(ui, controller);
    let said = show(ui, controller, op, args, result);
    jumps::noticed(ui, controller, before);
    notify_away(ui, controller, client, said.clone().unwrap_or(what));
    if let Some(said) = said {
        remember(ui, said);
    }
}

/// The settings editor (#115), on the setting the agent set: the profile's tab for its pending change.
fn settings_view(ui: &mut Ui, controller: &mut Controller, args: &Value) {
    let wanted = args["setting"].as_str().unwrap_or_default();
    let profile = args["scope"].as_str() == Some("profile");
    match super::settings_change::find(wanted) {
        Some((tab, path)) => {
            let tab = if profile { super::settings_view::Tab::Project } else { tab };
            super::settings_view::open_at(ui, controller, tab, &path);
        }
        None if super::settings_view::view(ui).is_none() => {
            super::settings_view::open(ui, controller, super::settings_view::Tab::Machine, false);
        }
        None => {}
    }
}

/// Opens the view `kind` with its action - unless it's open already (an action that toggles would close it).
fn open_view(ui: &mut Ui, controller: &mut Controller, kind: &str, run: Run) {
    if ui.overlay.as_ref().map(|overlay| overlay.kind()) != Some(kind) {
        ui.overlay = None;
        super::keys::run(ui, controller, &run);
    }
}

/// Brings what the agent read into view; what it did, in words.
fn show(ui: &mut Ui, controller: &mut Controller, op: &str, args: &Value, result: &Value) -> Option<String> {
    let database = matches!(
        op,
        "switch_database"
            | "add_database"
            | "save_point"
            | "rewind"
            | "database_changes"
            | "copy_database"
            | "backup_database"
            | "export_database"
            | "import_database"
            | "drop_database"
            | "pull_database"
            | "database_files"
            | "sync_databases"
            | "query_database"
            | "query_result"
    );
    if !database {
        ui.picker = None; // the database screen would hide the view it goes to
    }
    match op {
        "switch_database" | "add_database" | "save_point" | "rewind" | "copy_database" | "backup_database"
        | "export_database" | "import_database" | "drop_database" | "pull_database" => {
            database_view(ui, controller, args);
            result["doing"].as_str().map(str::to_string)
        }
        "database_changes" => {
            database_view(ui, controller, args);
            Some(format!("read what changed in {}", result["database"].as_str().unwrap_or("the database")))
        }
        "database_files" => {
            database_view(ui, controller, args);
            Some("read the database files".into())
        }
        "sync_databases" => {
            database_view(ui, controller, args);
            if ui.picker.is_some() && ui.overlay.is_none() {
                super::db_sync::open(ui, controller);
            }
            Some(result["doing"].as_str().unwrap_or("compared the servers with secrets.json").to_string())
        }
        "query_database" => {
            database_view(ui, controller, args);
            result["doing"].as_str().map(str::to_string)
        }
        "query_result" => None,
        "set_setting" | "settings" => {
            settings_view(ui, controller, args);
            Some(result["doing"].as_str().map_or("read the settings".to_string(), str::to_string))
        }
        "kill_port_holder" => {
            open_view(ui, controller, "ports", Run::Ports);
            result["doing"].as_str().map(str::to_string)
        }
        "install_packages" | "run_task" | "set_log_level" => {
            close_view(ui);
            if let Some(app) = app_of(controller, &args["app"]) {
                ui.focus = app;
                ui.motion.flash(Spot::Title(app), ui.now);
            }
            result["doing"].as_str().map(str::to_string)
        }
        "logs" => {
            let app = app_of(controller, &result["app"])?;
            // Each line after its number and a space.
            let lines =
                result["text"].as_str()?.lines().map(|line| line.split_once(' ').map_or(line, |(_, text)| text));
            look_at(ui, controller, app, lines.map(str::to_string).collect());
            let grep = args["grep"].as_str().map_or(String::new(), |grep| format!(" matching \"{grep}\""));
            Some(format!("read {}'s output{grep}", controller.apps[app].name))
        }
        "errors" => {
            let app = app_of(controller, &result["app"])?;
            look_at(ui, controller, app, result["text"].as_str()?.lines().map(str::to_string).collect());
            let what = match args["what"].as_str() {
                Some("errors") => "errors",
                Some("warnings") => "warnings",
                Some("both") => "errors and warnings",
                _ => "last error",
            };
            Some(format!("read {}'s {what}", controller.apps[app].name))
        }
        "events" => {
            if super::events::there(controller) {
                super::events::show(ui, crate::agent::events::narrowed(controller, args).ok()?);
            }
            Some(format!("read the events ({} matching)", result["matching"].as_u64().unwrap_or_default()))
        }
        "requests" => {
            requests_view(ui, controller, args, result);
            Some(format!("read the requests ({} matching)", result["matching"].as_u64().unwrap_or_default()))
        }
        "request" => {
            let id = args["id"].as_u64()?;
            open_request(ui, id);
            Some(format!("opened request {id}"))
        }
        "compare" if args["suite"].is_string() => {
            super::compare_suites::watch(ui);
            result["doing"].as_str().map(str::to_string)
        }
        "compare_result" => None,
        "compare" if args["endpoints"] == true => {
            let view = requests::View { tab: Tab::Endpoints, ..Default::default() };
            ui.overlay = Some(Overlay::Requests(Box::new(view)));
            result["doing"].as_str().map(str::to_string)
        }
        "replay" | "compare" | "burst" => {
            open_request(ui, args["id"].as_u64()?);
            result["doing"].as_str().map(str::to_string)
        }
        "burst_done" => result["doing"].as_str().map(str::to_string),
        "replayed" => {
            let id = result["id"].as_u64()?;
            open_request(ui, id);
            Some(format!("sent request {} again: {id}", args["id"]))
        }
        "next_request" => match result["request"]["id"].as_u64() {
            Some(id) => {
                open_request(ui, id);
                Some(format!("got request {id}"))
            }
            None => {
                if !matches!(ui.overlay, Some(Overlay::Requests(_))) {
                    requests_view(ui, controller, args, result);
                }
                Some(format!("waits for the next {}", crate::agent::waits::described(controller, args)))
            }
        },
        "next_error" => {
            let Some(app) = app_of(controller, &result["error"]["app"]) else {
                close_view(ui);
                if let Some(app) = app_of(controller, &args["app"]) {
                    ui.focus = app;
                }
                return Some("waits for the next error".to_string());
            };
            look_at(ui, controller, app, result["error"]["text"].as_str()?.lines().map(str::to_string).collect());
            Some(format!("got {}'s error", controller.apps[app].name))
        }
        "tests" | "run_tests" | "stop_tests" => {
            let suite = args["suite"].as_str();
            let history = if op == "tests" { result["test"].as_str() } else { None };
            tests_view(ui, controller, suite, history.or(args["test"].as_str()));
            let read = match (suite, history) {
                (_, Some(test)) => format!("read {test}'s history"),
                (Some(suite), None) => format!("read {suite}'s results"),
                (None, None) => "read the test suites".to_string(),
            };
            Some(result["doing"].as_str().map_or(read, str::to_string))
        }
        "migrations" | "check_migrations" | "apply_migrations" => {
            super::migrations::follow(ui, controller, args["context"].as_str());
            Some(result["doing"].as_str().map_or("read the migrations".to_string(), str::to_string))
        }
        "start" | "stop" | "restart" | "build" => {
            close_view(ui);
            match app_of(controller, &args["app"]) {
                Some(app) => {
                    ui.focus = app;
                    ui.motion.flash(Spot::Title(app), ui.now);
                }
                None => ui.motion.flash(Spot::Titles, ui.now),
            }
            result["doing"].as_str().map(str::to_string)
        }
        "status" => {
            if !busy_view(ui, controller) {
                close_view(ui);
            }
            Some("looked at the status".to_string())
        }
        "audit" => {
            open_view(ui, controller, "audit", Run::Audit);
            Some("read the audit".to_string())
        }
        "ports" => {
            open_view(ui, controller, "ports", Run::Ports);
            Some("read the port map".to_string())
        }
        "worktrees" => {
            open_view(ui, controller, "worktrees", Run::Worktrees);
            Some("read the worktrees".to_string())
        }
        "lint" | "run_lint" | "stop_lint" => {
            super::lint::follow(ui, controller, op, args);
            Some(result["doing"].as_str().map_or("read the lint results".to_string(), str::to_string))
        }
        "heatmap" => {
            super::heatmap::show(ui);
            Some("read the requests heatmap".to_string())
        }
        "jobs" => {
            open_view(ui, controller, "jobs", Run::Jobs);
            Some("read the background jobs".to_string())
        }
        "branches" => {
            open_view(ui, controller, "worktrees", Run::Worktrees);
            super::branches::show(ui, controller);
            Some("read the branches".to_string())
        }
        "stack" => {
            if ui.overlay.as_ref().map(|overlay| overlay.kind()) != Some("stack") {
                ui.overlay = None;
                super::stack::open(ui, controller);
            }
            Some("read the stack map".to_string())
        }
        "profile_view" => {
            let app = app_of(controller, &args["app"]).map(|app| controller.apps[app].key.clone());
            if let Some(app) = app {
                super::flame::open(ui, controller, &app);
            }
            Some("read a profile".to_string())
        }
        "health" => {
            if ui.overlay.as_ref().map(|overlay| overlay.kind()) != Some("health") {
                ui.overlay = None;
                super::health::open(ui, controller);
            }
            Some("read the stack's health".to_string())
        }
        "dependencies" => {
            let app = app_of(controller, &args["part"]).map(|app| controller.apps[app].key.clone());
            ui.overlay = None;
            super::code::open(ui, controller, app);
            let part = args["part"].as_str().map_or(String::new(), |part| format!(" for {part}"));
            Some(format!("read the code map{part}"))
        }
        "durations" => {
            open_view(ui, controller, "durations", Run::Durations);
            Some("read the durations".to_string())
        }
        "timeline" => {
            open_view(ui, controller, "timeline", Run::Timeline);
            Some(format!("read the timeline ({} lines)", result["shown"].as_u64().unwrap_or_default()))
        }
        "sheet" => {
            let app = app_of(controller, &result["app"])?;
            if ui.focus != app {
                ui.overlay = None;
                ui.focus = app;
            }
            open_view(ui, controller, "sheet", Run::Sheet);
            Some(format!("read {}'s start sheet", controller.apps[app].name))
        }
        "checks" => Some(if result["running"].as_bool() == Some(true) {
            "runs the startup checks".to_string()
        } else {
            "read the startup checks".to_string()
        }),
        "marks" => {
            open_view(ui, controller, "marks", Run::Marks);
            Some(format!("read your marks ({})", result["marks"].as_array().map_or(0, Vec::len)))
        }
        "changelog" => {
            open_view(ui, controller, "changelog", Run::Changelog);
            Some("read the changelog".to_string())
        }
        "build_map" => {
            let key = result["key"].as_str()?.to_string();
            if !matches!(ui.overlay, Some(Overlay::Code(_))) {
                ui.overlay = None;
            }
            super::code::open_build(ui, controller, key);
            Some(format!("read {}'s build", result["app"].as_str().unwrap_or_default()))
        }
        _ => result["doing"].as_str().map(str::to_string),
    }
}

/// The database screen, read again, on the connection string the agent added, switched to or asks about (its `name`,
/// else what it copies `from`) - the row pressed, as a click would.
fn database_view(ui: &mut Ui, controller: &mut Controller, args: &Value) {
    close_view(ui);
    super::keys::run(ui, controller, &Run::Database);
    let key = args["key"].as_str();
    let Some(picker) = ui.picker.as_mut() else { return };
    if let Ok(text) = std::fs::read_to_string(&picker.path) {
        picker.groups = lazyrunner_core::run::secrets::groups(&text); // as the agent left it
    }
    let named = |wanted: &str| {
        picker.groups.iter().enumerate().find_map(|(group, (_, entries))| {
            let found = entries.iter().position(|entry| {
                (entry.label.eq_ignore_ascii_case(wanted) || entry.database.eq_ignore_ascii_case(wanted))
                    && key.is_none_or(|key| entry.key.eq_ignore_ascii_case(key))
            });
            found.map(|at| (group, at))
        })
    };
    let found = ["name", "from", "database"].iter().find_map(|field| args[*field].as_str().and_then(named));
    if let Some((group, at)) = found {
        (picker.group, picker.index, picker.filter) = (group, at, String::new());
        ui.motion.flash(Spot::Clicked(Target::Item(at)), ui.now);
    }
}

fn app_of(controller: &Controller, wanted: &Value) -> Option<usize> {
    let wanted = wanted.as_str()?;
    controller.apps.iter().position(|app| app.key.eq_ignore_ascii_case(wanted) || app.name.eq_ignore_ascii_case(wanted))
}

/// Back to the columns: any view the agent took you to closes (the checklist finishes by itself).
fn close_view(ui: &mut Ui) {
    if !matches!(ui.overlay, Some(Overlay::Checklist(_))) {
        ui.overlay = None;
    }
}

/// The app's column, the newest line read at its bottom, the lines read outlined.
fn look_at(ui: &mut Ui, controller: &mut Controller, app: usize, lines: HashSet<String>) {
    close_view(ui);
    ui.focus = app;
    let shown = columns::shown_lines(&controller.states[app], ui.search.as_ref());
    let state = &controller.states[app];
    let read = |item: &columns::Shown| item.any_line(state, |line| lines.contains(&line.text));
    let scroll = shown.iter().rposition(read).map_or(0, |at| shown.len() - 1 - at);
    controller.states[app].scroll = scroll;
    ui.motion.look(Spot::Looked { app, lines }, ui.now);
}

/// The requests view on one request's details, outlined.
fn open_request(ui: &mut Ui, id: u64) {
    let view = requests::View { follow: false, selected: id, details: true, ..Default::default() };
    ui.overlay = Some(Overlay::Requests(Box::new(view)));
    ui.motion.look(Spot::LookedRequests(HashSet::from([id])), ui.now);
}

/// The requests view with the agent's filters, the requests it got outlined.
fn requests_view(ui: &mut Ui, controller: &Controller, args: &Value, result: &Value) {
    let view = requests::View {
        app: app_of(controller, &args["app"]).map(|app| controller.apps[app].key.clone()),
        errors_only: args["errors_only"].as_bool().unwrap_or(false),
        sort: usize::from(args["sort"].as_str() == Some("slowest")),
        filter: args["path"].as_str().unwrap_or_default().to_string(),
        tab: if args["endpoints"].as_bool().unwrap_or(false) { Tab::Endpoints } else { Tab::Requests },
        ..Default::default()
    };
    ui.overlay = Some(Overlay::Requests(Box::new(view)));
    let rows = result["requests"].as_array().into_iter().flatten();
    ui.motion.look(Spot::LookedRequests(rows.filter_map(|row| row["id"].as_u64()).collect()), ui.now);
}

/// Whether the open view shows something still at work - tests running, migrations checked or applied: a look at
/// the status leaves it open.
fn busy_view(ui: &Ui, controller: &Controller) -> bool {
    match ui.overlay {
        Some(Overlay::Tests { .. }) => controller.tests_active(),
        Some(Overlay::CompareSuites(_)) => ui.suites_compared.running().is_some(),
        Some(Overlay::Migrations { .. }) => controller.migrations_active(),
        Some(Overlay::Lint(_)) => controller.lint_active(),
        _ => false,
    }
}

/// The tests view on the suite asked about (else the first) and on its `test` when one runs on its own - your filter
/// and search set aside when they'd hide the suite.
fn tests_view(ui: &mut Ui, controller: &Controller, suite: Option<&str>, test: Option<&str>) {
    let found = suite.and_then(|wanted| {
        let suites = controller.suites.as_deref()?;
        suites
            .iter()
            .position(|suite| suite.key.eq_ignore_ascii_case(wanted) || suite.name.eq_ignore_ascii_case(wanted))
    });
    let row_of = |rows: Vec<Row>| {
        found.and_then(|at| rows.iter().position(|row| matches!(row, Row::Suite(suite) if *suite == at)))
    };
    let mut row = row_of(suites::shown_rows(controller, ui.tests_only, &ui.tests_query));
    if row.is_none() && found.is_some() {
        (ui.tests_only, ui.tests_query) = (suites::Only::All, String::new());
        row = row_of(suites::list_rows(controller));
    }
    let picking = found.zip(test).and_then(|(at, test)| {
        let suite = controller.suites.as_deref()?.get(at)?;
        suites::test_list(suite).iter().position(|each| each.name == test)
    });
    ui.overlay = Some(Overlay::Tests { index: row.unwrap_or(suites::FIRST_SUITE), scroll: 0, picking });
}

/// `following claude-code · reviewer`: the panel's chip, the leader's name rolling in after the lead changed.
pub fn chip_name(ui: &Ui, controller: &Controller) -> String {
    let to = if ui.follow.client.is_empty() {
        "the agent".to_string()
    } else {
        super::agent_chips::name(controller, &ui.follow.client)
    };
    let moving = ui.motion.enabled && !ui.reduced_motion;
    let Some((before, at)) = ui.follow.led.as_ref().filter(|_| moving) else { return to };
    let share = ui.now.saturating_duration_since(*at).as_secs_f64() / ROLL.as_secs_f64();
    if share >= 1.0 {
        return to;
    }
    let from = if before.is_empty() { "the agent".to_string() } else { super::agent_chips::name(controller, before) };
    rolling(&from, &to, share)
}

/// Whether the leader's name rolls, the `F` tile pulses or the keys row flashes.
pub fn animating(ui: &Ui) -> bool {
    let moving = ui.motion.enabled && !ui.reduced_motion;
    let rolling = ui.follow.led.as_ref().is_some_and(|(_, at)| ui.now.saturating_duration_since(*at) < ROLL);
    (moving && (rolling || ui.follow.on)) || flashing(ui)
}

/// A key that rests while following (#124): the keys row shakes as a key that does nothing shakes the hints, and
/// flashes purple - `F` gives the keys back.
pub fn refused(ui: &mut Ui) {
    ui.shake_at = Some(ui.now);
    ui.follow.refused = Some(ui.now);
}

/// Whether the keys row flashes for a key that rested.
fn flashing(ui: &Ui) -> bool {
    ui.follow.refused.is_some_and(|at| ui.now.saturating_duration_since(at) < REFUSED)
}

/// `to`, `share` of the way from `from`, as an odometer turns: each letter's wheel turns forward through the alphabet
/// to its new letter; anything else turns over halfway.
pub(crate) fn rolling(from: &str, to: &str, share: f64) -> String {
    let (from, to): (Vec<char>, Vec<char>) = (from.chars().collect(), to.chars().collect());
    let width = from.len().max(to.len());
    let shown: String = (0..width)
        .map(|at| {
            let (old, new) = (from.get(at).copied().unwrap_or(' '), to.get(at).copied().unwrap_or(' '));
            match (letter(old), letter(new)) {
                (Some(old), Some(new)) => {
                    let turns = (new + LETTERS - old) % LETTERS;
                    let turned = (f64::from(turns) * share).floor() as u32;
                    char::from_u32(u32::from(b'a') + (old + turned) % LETTERS).unwrap_or(' ')
                }
                _ if share < 0.5 => old,
                _ => new,
            }
        })
        .collect();
    shown.trim_end().to_string()
}

/// A lowercase letter's place in the alphabet.
fn letter(c: char) -> Option<u32> {
    c.is_ascii_lowercase().then(|| u32::from(c) - u32::from(b'a'))
}

/// The panel's keys row while following: F, and the agent's last calls in words, the newest on the right.
pub fn ticker(ui: &Ui, cells: usize) -> Vec<Seg> {
    let said = ui.follow.ticker.iter().map(String::as_str).collect::<Vec<_>>().join(" · ");
    let room = cells.saturating_sub(3 + KEYS_BACK.len());
    let count = said.chars().count();
    let said =
        if count > room { format!("…{}", said.chars().skip(count + 1 - room).collect::<String>()) } else { said };
    flashed(ui, vec![tile(ui), seg(KEYS_BACK, C::DarkGray), seg(said, C::Magenta)])
}

/// The keys row's `F` while following: glowing, then all but gone into the panel and back, its letter the other way
/// round - so the keys are plainly the agent's.
fn tile(ui: &Ui) -> Seg {
    if !super::stack::moving(ui) {
        return on(" F ", C::Black, C::Magenta);
    }
    let share = (1.0 - (std::f64::consts::TAU * super::jobs_motion::phase(ui, PULSE)).cos()) / 2.0;
    let Some(magenta) = ui.theme.rgb(C::Magenta) else {
        return if share < 0.5 { on(" F ", C::Black, C::Magenta) } else { seg(" F ", C::Magenta) };
    };
    let dark = ui.theme.background().or_else(|| ui.theme.rgb(C::Black)).unwrap_or(DARK);
    let letter = ui.theme.rgb(C::Black).unwrap_or(DARK);
    let (glow, faded) = (blend(magenta, WHITE, GLOW), blend(magenta, dark, FADE));
    let rgb = |(r, g, b): (u8, u8, u8)| Color::Rgb(r, g, b);
    styled(" F ", Style::new().fg(rgb(blend(letter, magenta, share))).bg(rgb(blend(glow, faded, share))))
}

/// `from`, `share` of the way to `to`.
pub(crate) fn blend(from: (u8, u8, u8), to: (u8, u8, u8), share: f64) -> (u8, u8, u8) {
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * share.clamp(0.0, 1.0)).round() as u8;
    (mix(from.0, to.0), mix(from.1, to.1), mix(from.2, to.2))
}

/// The keys row in purple while it flashes for a key that rested: blinking, or held with reduced motion.
fn flashed(ui: &Ui, row: Vec<Seg>) -> Vec<Seg> {
    let Some(at) = ui.follow.refused.filter(|_| flashing(ui)) else { return row };
    let blink = ui.now.saturating_duration_since(at).as_millis() / REFUSED_BLINK.as_millis();
    if super::stack::moving(ui) && blink % 2 == 1 {
        return row;
    }
    row.into_iter().map(|part| Seg { fg: C::Black, bg: Some(C::Magenta), style: None, ..part }).collect()
}
