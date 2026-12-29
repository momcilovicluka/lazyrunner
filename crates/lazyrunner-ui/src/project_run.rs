//! The event loop for a running project: keys, the controller's events and its tick, control requests (tests,
//! `lazyrunner stop`), and frames at most 60 times a second, only when something changed or is animating. Outside
//! the frame it keeps the terminal tab's title and progress, the theme's terminal colours and the desktop
//! notifications up to date.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use crossterm::event::{Event, EventStream};
use futures_util::{Stream, StreamExt};
use lazyrunner_core::changelog;
use lazyrunner_core::config::Toggle;
use lazyrunner_core::ipc;
use lazyrunner_core::output::Hue;
use lazyrunner_core::paths::Paths;
use lazyrunner_core::profile::{self, ProfileDirs, Project};
use lazyrunner_core::run::child::Guard;
use lazyrunner_core::run::controller::{MOST_FRAME_RATE, Passed, Setup, read_handover};
use lazyrunner_core::run::headless::{self, RELEASE_REQUEST, SPAWN_REQUEST};
use lazyrunner_core::run::instances::Lifetime;
use lazyrunner_core::run::worktrees::same_path;
use lazyrunner_core::run::{Command, Controller, Origin};
use lazyrunner_core::update;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio::time::sleep_until;

use crate::git_tool::{self, GitTool};
use crate::keys;
use crate::presence::Presence;
use crate::screen::checklist::{Checklist, StillChecking};
use crate::screen::{self, Exit, Overlay, Ui, status};
use crate::takeover;
use crate::terminal::{MouseCapture, Surface, TimerResolution};
use crate::theme::{ColorMode, downsample};

/// While something moves, a frame at least this many times a second, so what flows (the logo's light, rainbows, a bar's
/// glint and glide, spinners, the reload show) moves on every frame the display shows; a faster display gets more.
const LEAST_AUTO_FRAME_RATE: u32 = 60;
const MIN_GAP: Duration = Duration::from_millis(2);
const TICK: Duration = Duration::from_millis(250);
/// An installed update opens over a full-screen view once no key was pressed for this long.
const QUIET: Duration = Duration::from_secs(3);
/// The control request that opens the settings editor on a field (`lazyrunner settings`, #115), and its field.
pub const SETTINGS_ACTION: &str = "settings";
pub const FIELD: &str = "field";
/// What the log says when lazyrunner opens in a folder with no profile (#115).
const NO_PROFILE: &str =
    "No profile here yet - the settings editor shows what profile init found: keep the apps you want, then Ctrl+S";
const FRAME_DUMP_EVERY: Duration = Duration::from_millis(100);
const ANSWER_GRACE: Duration = Duration::from_millis(100);
/// How often the console's title is compared with the one lazyrunner wrote, which something else may have changed.
const TITLE_COMPARED_EVERY: Duration = Duration::from_millis(500);
/// What's new in the log (when the checklist is off): this many bullets.
const WHATS_NEW_LOG_LINES: usize = 5;

pub struct ProjectOptions {
    /// Control channels to listen on besides the checkout's own (which `lazyrunner stop`, `do` and `mcp` find in
    /// the registry): the tests' own.
    pub ipc: Vec<String>,
    pub frame_dump: Option<PathBuf>,
    pub colors: ColorMode,
    pub headless: bool,
    /// Start everything right away (autoStartOnOpen, `lazyrunner start`).
    pub start_now: bool,
    /// `--fresh`: the session kept when lazyrunner last closed isn't resumed (#85).
    pub fresh: bool,
    /// Said in the log at the start (why lazyrunner reopened on this project, say).
    pub notes: Vec<String>,
    /// `lazyrunner settings [field]` (#115): the settings editor opens on this field once lazyrunner is up (empty: on
    /// its first page).
    pub setting: Option<String>,
    /// The handover file of the lazyrunner this one takes the running apps over from.
    pub handover: Option<PathBuf>,
    /// Every handle value it passed on (on the command line too): closed if the file can't be read, so the apps
    /// stop instead of running on with nobody reading their output.
    pub handover_handles: Vec<u64>,
    /// How long it lives (#36): interactive, or headless for an agent - detached, or for the agent's session.
    pub lifetime: Lifetime,
    /// The control channel of the headless lazyrunner of this checkout, which this one takes over as it opens (#36).
    pub pull: Option<String>,
}

/// How a run ended: how to go on, and the running apps handed over to the next lazyrunner, if they were.
pub struct Finished {
    pub exit: Exit,
    pub handover: Option<Passed>,
    /// What the next lazyrunner says first in its log (it may be another process: a new version).
    pub notes: Vec<String>,
}

pub struct ProjectRun {
    pub project: Project,
    pub root: PathBuf,
    pub paths: Paths,
    pub guard: Option<Arc<Guard>>,
}

/// Runs the project until it quits (or asks to be opened again, on another project or with its profile reloaded).
pub async fn run_project(surface: &mut dyn Surface, run: ProjectRun, options: ProjectOptions) -> Result<Finished> {
    let _timer = TimerResolution::high();
    let (events, mut event_rx) = mpsc::unbounded_channel();
    let ProjectRun { project, root, paths, guard } = run;
    let user_themes = paths.config_file.parent().map(|dir| dir.join("themes"));
    let state_dir = paths.state_dir.clone();
    let profiles = paths.profiles.clone();
    let mut controller = Controller::new(Setup { project, root, paths, events, guard })?;
    controller.set_lifetime(options.lifetime);
    if !options.fresh {
        controller.load_session();
    }
    let pulled = match &options.pull {
        Some(channel) => Some(takeover::fetch(channel).await.map_err(|why| {
            controller.shutdown();
            anyhow!("lazyrunner: couldn't take over the headless lazyrunner here ({why}) - it runs on")
        })?),
        None => None,
    };
    let (mut presence, mut control_rx) = Presence::open(&mut controller, state_dir.clone(), &options.ipc);
    let mut terminal_events = terminal_input(options.headless);

    let started = Instant::now();
    let (mut ui, warnings) = Ui::new(&controller, user_themes, started);
    if !options.headless && (options.handover.is_some() || !options.notes.is_empty()) {
        screen::reload::open_from_middle(&mut ui); // reopened: the screen the last lazyrunner left opens up
    }
    for warning in warnings {
        controller.add_log(warning, Hue::Yellow);
    }
    let mut outside = Outside::new(!options.headless);
    let mut mouse = MouseCapture::new(!options.headless);
    let _focus_reports = crate::terminal::FocusReports::new(!options.headless);
    mouse.set(controller.setting(Toggle::Mouse));
    for note in &options.notes {
        controller.add_log(note.clone(), Hue::Yellow);
    }
    let whats_new = changelog::whats_new(&state_dir);
    let mut quiet: Option<std::sync::mpsc::Receiver<update::Outcome>>;
    let mut still_checking: Option<StillChecking> = None;
    if let Some(file) = &options.handover {
        // Taking over from the previous lazyrunner: its apps keep running; no checklist, no auto-start.
        log_whats_new(&mut controller, &whats_new);
        take_over(&mut controller, file, &options.handover_handles);
        screen::session::restore(&mut ui, &mut controller, true);
        quiet = None;
    } else if let Some(handover) = pulled {
        log_whats_new(&mut controller, &whats_new);
        takeover::adopt(&mut controller, handover);
        screen::session::restore(&mut ui, &mut controller, true);
        quiet = None;
    } else if controller.is_headless() {
        quiet = None;
        begin(&mut ui, &mut controller, options.start_now, false);
    } else if let Some(field) = options.setting.clone() {
        // `lazyrunner settings`: no checklist in the way of the editor.
        log_whats_new(&mut controller, &whats_new);
        quiet = quiet_update(&controller);
        begin(&mut ui, &mut controller, options.start_now, false);
        ui.open_field = Some(field);
        screen::settings_view::open_wanted(&mut ui, &mut controller);
    } else if !controller.project.path.exists() {
        // No profile yet (#115): the settings editor offers profile init.
        log_whats_new(&mut controller, &whats_new);
        quiet = None;
        controller.add_log(NO_PROFILE, Hue::Yellow);
        screen::settings_view::open(&mut ui, &mut controller, screen::settings_view::Tab::Project, false);
    } else if controller.setting(Toggle::StartupChecklist) {
        let checklist = Checklist::start(&controller, false, &whats_new, options.start_now);
        ui.overlay = Some(Overlay::Checklist(Box::new(checklist)));
        quiet = None;
    } else {
        log_whats_new(&mut controller, &whats_new);
        quiet = quiet_update(&controller);
        begin(&mut ui, &mut controller, options.start_now, false);
    }

    let mut dumps: Vec<oneshot::Sender<Value>> = Vec::new();
    let mut watchers = crate::agent::watch::Watchers::default();
    let mut next_frame = Some(started);
    // When the last frame was drawn: output, ticks and the like redraw at most once a frame.
    let mut last_frame = started;
    let mut last_dump: Option<Instant> = None;
    let mut tick = tokio::time::interval(TICK);
    let far = started + Duration::from_secs(365 * 24 * 3600);
    // The git tool running in this terminal (L): lazyrunner neither draws nor reads keys until it quits.
    let mut git_tool: Option<(String, tokio::task::JoinHandle<io::Result<std::process::ExitStatus>>)> = None;
    // When L last opened it in a pane beside lazyrunner.
    let mut opened_beside: Option<Instant> = None;
    let mut handed: Option<Passed> = None;

    loop {
        let mut dirty = false;
        // A key or a resize is drawn right away; everything else waits for the next frame slot.
        let mut urgent = false;
        tokio::select! {
            biased;
            event = terminal_events.next() => match event {
                Some(Ok(Event::Key(key))) if !screen::held::dropped(&mut ui, &key) => {
                    ui.now = Instant::now();
                    screen::keys::press(&mut ui, &mut controller, key);
                    if ui.replay.is_some() {
                        // A key ended the checklist: it closes now, and the key does what it does.
                        update_checklist(&mut ui, &mut controller, &mut still_checking);
                        let replay = ui.replay.take();
                        if let Some(key) = replay.filter(|_| !matches!(ui.overlay, Some(Overlay::Checklist(_)))) {
                            screen::keys::press(&mut ui, &mut controller, key);
                        }
                    }
                    dirty = true;
                    urgent = true;
                }
                Some(Ok(Event::FocusGained)) => {
                    ui.terminal_focused = Some(true);
                    ui.follow.notified = false; // you've seen it: a later call while you're away says so again
                }
                Some(Ok(Event::FocusLost)) => ui.terminal_focused = Some(false),
                Some(Ok(Event::Resize(..))) => {
                    dirty = true;
                    urgent = true;
                }
                // Other buttons are dropped here; a move redraws only when the pointer gets onto something else.
                Some(Ok(Event::Mouse(event))) if screen::mouse::wanted(&event) => {
                    ui.now = Instant::now();
                    if !matches!(event.kind, crossterm::event::MouseEventKind::Moved) {
                        ui.user_key_at = Some(ui.now); // a click or the wheel: someone is using it
                    }
                    if screen::mouse::handle(&mut ui, &mut controller, event) {
                        dirty = true;
                        // A click shows at once; the wheel's notches wait for the next frame slot.
                        urgent = matches!(event.kind, crossterm::event::MouseEventKind::Down(_));
                    }
                }
                Some(Ok(_)) => {}
                Some(Err(error)) => {
                    controller.shutdown();
                    return Err(error.into());
                }
                None => ui.exit = Some(Exit::Quit),
            },
            Some(request) = control_rx.recv() => {
                ui.now = Instant::now();
                if request.body.get(takeover::HAND_OVER).is_some() {
                    handed = takeover::hand_over(request, &mut controller, &mut event_rx, &mut control_rx).await;
                    if handed.is_some() {
                        ui.exit = Some(Exit::Quit);
                    }
                } else if control(request, &mut ui, &mut controller, &profiles, (&mut dumps, &mut watchers)) {
                    tokio::time::sleep(ANSWER_GRACE).await;
                }
                presence.follow(&mut controller);
                dirty = true;
            }
            done = async {
                match git_tool.as_mut() {
                    Some((_, handle)) => handle.await,
                    None => std::future::pending().await,
                }
            }, if git_tool.is_some() => {
                let name = git_tool.take().map(|(name, _)| name).unwrap_or_default();
                ui.away = None;
                if let Err(error) = surface.take_back() {
                    controller.shutdown();
                    return Err(error);
                }
                terminal_events = terminal_input(options.headless);
                outside = Outside::new(!options.headless); // its title and progress are written again
                match done {
                    Ok(Ok(status)) if status.success() => controller.add_log(format!("Back from {name}"), Hue::DarkGray),
                    Ok(Ok(status)) => controller.add_log(format!("{name} ended ({status})"), Hue::Yellow),
                    Ok(Err(error)) => controller.add_log(format!("✗ {name} didn't start - {error}"), Hue::Red),
                    Err(error) => controller.add_log(format!("✗ {name}: {error}"), Hue::Red),
                }
                dirty = true;
                urgent = true;
            }
            _ = sleep_until(next_frame.unwrap_or(far).into()), if next_frame.is_some() && git_tool.is_none() => {
                let now = Instant::now();
                ui.now = now;
                last_frame = now;
                update_checklist(&mut ui, &mut controller, &mut still_checking);
                screen::spinner::refresh(&mut ui, &mut controller);
                screen::select::step(&mut ui, &mut controller);
                let dump_due = options.frame_dump.is_some() && last_dump.is_none_or(|at| now - at >= FRAME_DUMP_EVERY);
                let text = surface.render(&mut |frame| {
                    screen::draw(frame, &mut ui, &controller);
                    if options.colors == ColorMode::Ansi256 {
                        downsample(frame.buffer_mut());
                    }
                }, dump_due || !dumps.is_empty());
                let text = match text {
                    Ok(text) => text,
                    Err(error) => {
                        controller.shutdown();
                        return Err(error);
                    }
                };
                if let Some(text) = text {
                    for reply in dumps.drain(..) {
                        let _ = reply.send(json!({ "ok": true, "frame": text }));
                    }
                    if dump_due && let Some(path) = &options.frame_dump {
                        let _ = std::fs::write(path, &text);
                        last_dump = Some(now);
                    }
                }
                outside.update(&ui, &controller);
                if ui.deferred.is_some() {
                    // The frame saying "Checking for source changes…" is out: now the action that waited for it.
                    screen::keys::run_deferred(&mut ui, &mut controller);
                    next_frame = Some(Instant::now() + MIN_GAP);
                    continue;
                }
                next_frame = if let Some(change) = ui.next_change(&controller) {
                    Some(change.max(next_frame.unwrap_or(now) + frame(&controller)).max(Instant::now() + MIN_GAP))
                } else if options.frame_dump.is_some() && !dump_due {
                    Some(now + FRAME_DUMP_EVERY)
                } else {
                    None
                };
            }
            _ = tick.tick() => {
                ui.now = Instant::now();
                screen::suite_impact::keep_fresh(&ui, &mut controller);
                controller.tick();
                update_checklist(&mut ui, &mut controller, &mut still_checking);
                poll_quiet_update(&mut quiet, &mut ui, &mut controller);
                screen::requests::poll_replays(&mut ui, &mut controller);
                screen::copy::shared_urls(&mut ui, &mut controller);
                screen::repeat::tick(&mut ui, &mut controller);
                screen::magi::nerv::tick(&mut ui, &mut controller);
                screen::branch_changes::tick(&mut ui, &controller);
                screen::slot_chip::tick(&mut ui, &controller);
                screen::worktree_new::tick(&mut ui, &mut controller);
                screen::worktrees::tick(&ui, &mut controller);
                screen::branches::tick(&mut ui, &mut controller);
                screen::jobs::tick(&mut ui, &mut controller);
                screen::worktree_db::tick(&mut ui, &mut controller);
                if let Some(version) = screen::about::poll_update(&mut ui, &mut controller) {
                    after_update(&mut ui, &mut controller, &version, true, false);
                }
                poll_still_checking(&mut still_checking, &mut ui, &mut controller);
                for panic in crate::panics::take() {
                    controller.add_log(format!("✗ Internal error in {panic} - lazyrunner carries on"), Hue::Red);
                }
                notice_update(&mut ui, &mut controller, update::installed());
                switch_when_idle(&mut ui, &mut controller);
                if controller.headless_ended().is_some() {
                    ui.exit = Some(Exit::Quit);
                }
                dirty = true;
            }
            Some(event) = event_rx.recv() => {
                controller.handle(event);
                for _ in 0..10_000 {
                    match event_rx.try_recv() {
                        Ok(event) => controller.handle(event),
                        Err(_) => break,
                    }
                }
                dirty = true;
            }
        }
        notify(&mut controller, options.headless, ui.terminal_focused);
        watchers.emit(Instant::now(), &mut controller);
        if std::mem::take(&mut ui.git_tool_wanted) && git_tool.is_none() {
            match open_git_tool(&mut controller, &mut opened_beside) {
                Some(tool) => {
                    terminal_events = Box::pin(futures_util::stream::pending()); // its keys are its own
                    mouse.set(false);
                    if let Err(error) = surface.hand_over() {
                        controller.shutdown();
                        return Err(error);
                    }
                    let root = controller.root.clone();
                    ui.away = Some(tool.name.clone());
                    git_tool = Some((tool.name.clone(), tokio::task::spawn_blocking(move || tool.run(&root))));
                }
                None => dirty = true,
            }
        }
        if let Some(root) = ui.switch_root.take() {
            let start = controller.states.iter().any(|state| state.is_running());
            switch_root(&mut ui, &mut controller, &profiles, root, (start, "its profile differs"));
            presence.follow(&mut controller);
            dirty = true;
        }
        if let Some((root, channel)) = ui.take_over.take() {
            take_over_in_place(&mut ui, &mut controller, &profiles, (root, &channel)).await;
            presence.follow(&mut controller);
            dirty = true;
        }
        if std::mem::take(&mut ui.reset_terminal) && git_tool.is_none() {
            if let Err(error) = surface.reset() {
                controller.add_log(format!("✗ Couldn't set the terminal up again: {error}"), Hue::Red);
            }
            mouse.again(controller.setting(Toggle::Mouse));
            outside.again();
            dirty = true;
        }
        mouse.set(controller.setting(Toggle::Mouse) && git_tool.is_none());
        if let Some(Exit::Reopen { root, .. }) = &ui.exit
            && hands_over_to(&controller, &profiles, root)
            && let Some(why) = controller.handover_blocked()
        {
            controller.add_log(format!("{why} - , then p again once it's done (the apps keep running)"), Hue::Yellow);
            ui.exit = None;
        }
        if let Some(mut exit) = ui.exit.clone().filter(|_| git_tool.is_none()) {
            controller.save_session(screen::session::snapshot(&ui, &controller));
            let mut handover = handed.take();
            let mut notes = Vec::new();
            if let Exit::Reopen { root, .. } = &exit
                && hands_over_to(&controller, &profiles, root)
            {
                // What already happened first (an exit on its way), then let go, then the output read until then.
                drain(&mut event_rx, &mut controller);
                let passed = controller.release_running().and_then(|releasing| {
                    drain(&mut event_rx, &mut controller);
                    controller.write_handover(releasing)
                });
                match passed {
                    Ok(passed) => handover = Some(passed),
                    Err(why) => {
                        // The apps stop with this lazyrunner: the next one starts them again, and says why.
                        let note = format!("✗ Couldn't hand the running apps over ({why}) - starting them again");
                        controller.add_log(note.clone(), Hue::Yellow);
                        notes.push(note);
                        if let Exit::Reopen { start, .. } = &mut exit {
                            *start = true;
                        }
                    }
                }
            }
            if exit == Exit::Quit && handover.is_none() {
                controller.add_log("Quitting - stopping everything", Hue::DarkGray);
            }
            controller.shutdown();
            if matches!(exit, Exit::Reopen { .. }) && !options.headless {
                // The logo stays on screen while the next lazyrunner starts (it keeps the alternate screen).
                ui.now = Instant::now();
                screen::reload::farewell(&mut ui);
                let _ = surface.render(&mut |frame| screen::draw(frame, &mut ui, &controller), false);
            }
            watchers.emit(Instant::now(), &mut controller);
            if watchers.bye() {
                tokio::time::sleep(ANSWER_GRACE).await; // the last lines get out before the channel closes
            }
            return Ok(Finished { exit, handover, notes });
        }
        if dirty {
            let soonest = Instant::now() + MIN_GAP;
            let slot = if urgent { soonest } else { (last_frame + frame(&controller)).max(soonest) };
            next_frame = Some(next_frame.map_or(slot, |planned| planned.min(slot)));
        }
    }
}

/// How long a frame lasts: `"frameRate"`, or with `"auto"` the fastest display's refresh rate, 60 at least.
fn frame(controller: &Controller) -> Duration {
    static DISPLAY: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let rate = controller.frame_rate().unwrap_or_else(|| {
        *DISPLAY.get_or_init(|| {
            crate::terminal::display_refresh_rate()
                .unwrap_or(LEAST_AUTO_FRAME_RATE)
                .clamp(LEAST_AUTO_FRAME_RATE, MOST_FRAME_RATE)
        })
    });
    Duration::from_secs_f64(1.0 / f64::from(rate))
}

/// The terminal's keys, mouse and resizes (none headless). A new one after the git tool: dropping the old one stops
/// its reading, so the tool gets every key.
fn terminal_input(headless: bool) -> Pin<Box<dyn Stream<Item = io::Result<Event>> + Send>> {
    if headless { Box::pin(futures_util::stream::pending()) } else { Box::pin(EventStream::new()) }
}

/// L: the git tool found, or why not (in the log). Beside lazyrunner (Windows Terminal, "gitBeside") it opens there
/// and `None` comes back too; here, the caller hands it the terminal. Beside, it opens once: not again while the
/// pane it opened (`opened_beside`) is starting, or while it runs in the project's folder.
fn open_git_tool(controller: &mut Controller, opened_beside: &mut Option<Instant>) -> Option<GitTool> {
    let tool = match GitTool::from_config(&controller.config) {
        Ok(tool) => tool,
        Err(why) => {
            controller.add_log(format!("✗ {why}"), Hue::Red);
            return None;
        }
    };
    let beside = git_tool::place(&controller.config, git_tool::in_windows_terminal()) == git_tool::Place::Beside;
    if !beside {
        if controller.setting(Toggle::GitBeside) {
            controller.add_log(format!("{} opens here: beside needs Windows Terminal", tool.name), Hue::DarkGray);
        }
        controller.add_log(format!("{} - q comes back to lazyrunner; the apps keep running", tool.name), Hue::Cyan);
        return Some(tool);
    }
    if opened_beside.is_some_and(|at| at.elapsed() < git_tool::BESIDE_STARTING) {
        return None; // L pressed again while its pane opens: that pane is the one
    }
    if tool.is_open_in(&controller.root) {
        controller.add_log(
            format!("{} is already running in this project (beside lazyrunner, or in another window)", tool.name),
            Hue::DarkGray,
        );
        return None;
    }
    match tool.open_beside(&controller.root, &controller.config) {
        Ok(()) => {
            *opened_beside = Some(Instant::now());
            controller.add_log(format!("Opened {} beside lazyrunner", tool.name), Hue::Cyan);
        }
        Err(why) => controller.add_log(format!("✗ {why}"), Hue::Red),
    }
    None
}

/// After the checklist (or without it): start everything, or say how.
/// The start once the checklist is done: the session's apps (all when it had none), unless the checklist
/// `started` them already; then the session's screen.
fn begin(ui: &mut Ui, controller: &mut Controller, start_now: bool, started: bool) {
    if start_now && !started && controller.start_resumed().is_empty() {
        controller.start(None, false);
    } else if !start_now && !started {
        controller.add_log(
            "Ready - press U to start everything (auto-start when lazyrunner opens is off: , then u turns it on).",
            Hue::Cyan,
        );
    }
    screen::session::restore(ui, controller, false);
}

fn update_checklist(ui: &mut Ui, controller: &mut Controller, still_checking: &mut Option<StillChecking>) {
    let Some(Overlay::Checklist(checklist)) = &mut ui.overlay else { return };
    if !checklist.update(ui.now, controller) {
        return;
    }
    let Some(Overlay::Checklist(checklist)) = ui.overlay.take() else { return };
    ui.last_checks = Some((ui.now, checklist.items.clone()));
    let (manual, start_after, updated_to) = (checklist.manual, checklist.start_after, checklist.updated_to.clone());
    let resumed = checklist.session.done;
    if let Some(still) = checklist.still_checking() {
        *still_checking = Some(still); // a checklist opened by hand (, r) never has one: keeps the startup's
    }
    if let Some(version) = updated_to {
        after_update(ui, controller, &version, manual, start_after);
    } else if !manual {
        begin(ui, controller, start_after, resumed);
    }
    screen::settings_view::open_wanted(ui, controller);
}

/// After an update lazyrunner reopens on the new binary. At startup nothing runs yet, so it reopens right away (and
/// starts the apps if it was going to). Later (, then r) running apps would be stopped, so that waits for , then p.
fn after_update(ui: &mut Ui, controller: &mut Controller, version: &str, manual: bool, start: bool) {
    ui.update_noticed = Some(version.to_string());
    let busy = controller.building.is_some()
        || controller.npm_ci.is_some()
        || controller.states.iter().any(|state| state.is_running());
    if busy && cfg!(windows) {
        // The new version takes the running apps over: no restart, so it switches as soon as nothing is in the way.
        ui.switch_to = Some(version.to_string());
        return;
    }
    if manual && busy {
        controller.add_log(
            format!(
                "lazyrunner v{version} is installed - , then p reopens lazyrunner on it (the running apps restart)"
            ),
            Hue::Cyan,
        );
        return;
    }
    let root = controller.root.clone();
    screen::keys::reopen(ui, controller, root, start && !manual, &format!("lazyrunner v{version} installed"));
}

/// What keeps lazyrunner from switching to an installed update.
enum InTheWay {
    /// Gone in a moment by itself: a key just pressed, an action about to run.
    AMoment,
    /// Until this ends or is closed.
    This(String),
}

/// What is in the way of switching to an update: work the next lazyrunner couldn't take over, or what's open on the
/// screen. A full-screen view isn't once no key was pressed for a moment: it comes back with the session - and may
/// stay open for hours.
fn in_the_way(ui: &Ui, controller: &Controller) -> Option<InTheWay> {
    let this = |what: &str| Some(InTheWay::This(what.to_string()));
    if let Some(why) = controller.handover_blocked() {
        return Some(InTheWay::This(why));
    }
    if controller.lint_active() {
        return this("lint is running");
    }
    if !controller.auditing().is_empty() || controller.audit_installing().is_some() {
        return this("the audit is running");
    }
    if let Some(tool) = &ui.away {
        return Some(InTheWay::This(format!("{tool} is open")));
    }
    let since = |at: Instant| ui.now.saturating_duration_since(at);
    if ui.busy.is_some() || ui.deferred.is_some() || ui.pending_g.is_some_and(|at| since(at) < screen::keys::CHORD) {
        return Some(InTheWay::AMoment);
    }
    if screen::keys::prompt(ui) {
        return this("you're typing");
    }
    if ui.picker.is_some() {
        return this("the database screen is open");
    }
    let overlay = ui.overlay.as_ref().or(ui.behind.as_ref())?; // behind: back with the next frame
    if !screen::screens::comes_back(overlay) {
        return Some(InTheWay::This(format!("the {} box is open", overlay.kind().replace('_', " "))));
    }
    ui.user_key_at.is_some_and(|at| since(at) < QUIET).then_some(InTheWay::AMoment)
}

/// An installed update waiting for a quiet moment: then lazyrunner switches to it, and the new version takes the
/// running apps over. What it waits for is said in the log, once.
pub(crate) fn switch_when_idle(ui: &mut Ui, controller: &mut Controller) {
    let Some(version) = ui.switch_to.clone() else { return };
    match in_the_way(ui, controller) {
        Some(InTheWay::AMoment) => return,
        Some(InTheWay::This(why)) => {
            if ui.switch_waits.as_ref() != Some(&why) {
                controller.add_log(
                    format!(
                        "lazyrunner v{version} is installed - it opens by itself once nothing is in the way ({why})"
                    ),
                    Hue::Cyan,
                );
                ui.switch_waits = Some(why);
            }
            return;
        }
        None => {}
    }
    (ui.switch_to, ui.switch_waits) = (None, None);
    controller.add_log(format!("Switching to lazyrunner v{version} - the apps keep running"), Hue::Cyan);
    let root = controller.root.clone();
    screen::keys::reopen(ui, controller, root, false, &format!("lazyrunner v{version} installed"));
}

/// Where an installed update stands, for the diagnostics: what lazyrunner still waits for before it switches.
pub(crate) fn update_state(ui: &Ui, controller: &Controller) -> String {
    let Some(version) = ui.switch_to.clone().or_else(update::installed) else { return "none installed".into() };
    let waits = match in_the_way(ui, controller) {
        Some(InTheWay::This(why)) => format!("waits: {why}"),
        Some(InTheWay::AMoment) => "waits for a quiet moment".into(),
        None => "nothing in the way".into(),
    };
    let planned = if ui.switch_to.is_some() { "switching to it" } else { "not switching to it" };
    format!("v{version} installed, {planned} - {waits}")
}

/// An update this process `installed` that nothing saw to - the checklist was closed before its download was done,
/// say - is switched to as any other.
pub(crate) fn notice_update(ui: &mut Ui, controller: &mut Controller, installed: Option<String>) {
    let Some(version) = installed.filter(|version| ui.update_noticed.as_ref() != Some(version)) else { return };
    if ui.exit.is_some() || matches!(ui.overlay, Some(Overlay::Checklist(_))) {
        return; // the checklist sees to its own
    }
    let hands_over = cfg!(windows) && controller.states.iter().any(|state| state.is_running());
    if hands_over || in_the_way(ui, controller).is_none() {
        after_update(ui, controller, &version, true, false);
    }
}

/// Whether reopening on `root` hands the running apps over instead of stopping them: on Windows, for this same
/// project and checkout (a reloaded profile, a new version), when its profile there is one this lazyrunner may run without
/// asking (trusted) and something is running.
fn hands_over_to(controller: &Controller, profiles: &ProfileDirs, root: &Path) -> bool {
    if !cfg!(windows) || !controller.states.iter().any(|state| state.is_running()) {
        return false;
    }
    let Ok(Some(found)) = profile::find_project_profile(root, profiles) else { return false };
    let Ok(next) = profile::resolve(&found, profiles) else { return false };
    next.id == controller.project.id
        && profile::trust::is_trusted(&next, &controller.paths().trust_store())
        && same_path(root, &controller.root)
}

/// Handles the events waiting (without waiting for more).
fn drain(event_rx: &mut mpsc::UnboundedReceiver<lazyrunner_core::run::Event>, controller: &mut Controller) {
    while let Ok(event) = event_rx.try_recv() {
        controller.handle(event);
    }
}

/// Takes over the apps the previous lazyrunner handed over (and starts again the ones whose command changed). If
/// its file can't be read, the handles it passed on are closed: those apps stop, and U starts them again.
fn take_over(controller: &mut Controller, file: &Path, handles: &[u64]) {
    match read_handover(file) {
        Ok(handover) => {
            // SAFETY: this process was started for this handover and inherited exactly these handles; nothing else
            // in it owns them.
            let restart = unsafe { controller.take_over(handover) };
            if !restart.is_empty() {
                controller.start(Some(&restart), false);
            }
        }
        Err(why) => {
            // SAFETY: the handle values the previous lazyrunner passed on to this one, owned by nothing else here.
            unsafe { lazyrunner_core::run::child::close_inherited(handles) };
            controller.add_log(
                format!("✗ Couldn't take over the running apps ({why}) - they stopped; U starts them again"),
                Hue::Red,
            );
        }
    }
}

/// The checklist is off: the same update check, in the background, while the apps start.
fn quiet_update(controller: &Controller) -> Option<std::sync::mpsc::Receiver<update::Outcome>> {
    if !controller.setting(Toggle::AutoUpdate) {
        return None;
    }
    let (config, state_dir) = (controller.config.clone(), controller.paths().state_dir.clone());
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut quiet = |_: &str| {};
        let _ = sender.send(update::update(&config, &state_dir, false, &mut update::Progress::new(&mut quiet)));
    });
    Some(receiver)
}

/// The update check the startup didn't wait for: its outcome in the log; a version it installed is switched to
/// once nothing is in the way (the new version takes the running apps over).
fn poll_still_checking(still_checking: &mut Option<StillChecking>, ui: &mut Ui, controller: &mut Controller) {
    let Some(checking) = still_checking else { return };
    let Some(updated_to) = checking.poll(controller) else { return };
    *still_checking = None;
    match updated_to {
        // Not mid-typing or in a menu: it switches once nothing is in the way.
        Some(version) if cfg!(windows) => {
            ui.update_noticed = Some(version.clone());
            ui.switch_to = Some(version);
        }
        Some(version) => after_update(ui, controller, &version, true, false),
        None => {}
    }
}

/// Its outcome in the log; what it installed reopens lazyrunner, or waits for , then p while apps run.
fn poll_quiet_update(
    quiet: &mut Option<std::sync::mpsc::Receiver<update::Outcome>>,
    ui: &mut Ui,
    controller: &mut Controller,
) {
    let Some(receiver) = quiet else { return };
    let outcome = match receiver.try_recv() {
        Ok(outcome) => Some(outcome),
        Err(std::sync::mpsc::TryRecvError::Empty) => return,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
    };
    *quiet = None;
    if let Some(outcome) = &outcome
        && outcome.status == update::Status::Warn
    {
        controller.add_log(format!("! lazyrunner: {}", outcome.detail), Hue::Yellow);
    }
    if let Some(version) = outcome.and_then(|outcome| outcome.updated_to) {
        after_update(ui, controller, &version, true, false);
    }
}

/// What's new after an update, when the checklist (which shows it otherwise) is off.
fn log_whats_new(controller: &mut Controller, entries: &[changelog::Entry]) {
    if entries.is_empty() {
        return;
    }
    controller.add_log(
        format!("lazyrunner updated to v{} - what's new (, then c shows the changelog):", changelog::VERSION),
        Hue::Cyan,
    );
    let lines = changelog::format(entries);
    for line in lines.iter().filter(|line| line.text.trim_start().starts_with('•')).take(WHATS_NEW_LOG_LINES) {
        controller.add_log(line.text.clone(), Hue::Gray);
    }
}

/// Whether a notification shows: on, with a terminal, and while you're elsewhere - a terminal that doesn't say
/// whether it has the focus counts as elsewhere.
fn notifies(headless: bool, on: bool, focused: Option<bool>) -> bool {
    !headless && on && focused != Some(true)
}

/// Desktop notifications for what happened while you were elsewhere ("notifications": false turns them off).
fn notify(controller: &mut Controller, headless: bool, focused: Option<bool>) {
    if controller.notifications.is_empty() {
        return;
    }
    let notifications = std::mem::take(&mut controller.notifications);
    if !notifies(headless, controller.setting(Toggle::Notifications), focused) {
        return;
    }
    for (title, message) in notifications {
        status::notify(&title, &message);
    }
}

/// The terminal outside the frame: the tab's title and progress, and the theme's terminal colours. Dropping it
/// puts both back.
struct Outside {
    enabled: bool,
    title: Option<status::Title>,
    tab: String,
    /// The title written last, and when the console's was last compared with it.
    wrote: String,
    compared: Option<Instant>,
    theme: Option<String>,
    colored: bool,
    /// The terminal shows a light theme's background.
    light: bool,
}

impl Outside {
    fn new(enabled: bool) -> Self {
        let title = enabled.then(status::Title::save);
        Self {
            enabled,
            title,
            tab: String::new(),
            wrote: String::new(),
            compared: None,
            theme: None,
            colored: false,
            light: false,
        }
    }

    fn write(sequence: &str) {
        if !sequence.is_empty() {
            let mut stdout = io::stdout();
            let _ = stdout.write_all(sequence.as_bytes()).and_then(|()| stdout.flush());
        }
    }

    /// Writes the tab and the terminal's colours again on the next update (Ctrl+R).
    fn again(&mut self) {
        self.tab.clear();
        self.theme = None;
    }

    fn update(&mut self, ui: &Ui, controller: &Controller) {
        if !self.enabled {
            return;
        }
        let doctor = match &ui.overlay {
            Some(Overlay::Checklist(list)) => Some((list.tally(None).done, list.items.len())),
            _ => None,
        };
        let summary = status::summary(controller);
        let title = status::tab_title(controller, &summary, doctor);
        // A tool sharing the console (an npm script calls itself "npm") can retitle it: put ours back.
        if self.compared.is_none_or(|at| at.elapsed() >= TITLE_COMPARED_EVERY) {
            self.compared = Some(Instant::now());
            if status::console_title().is_some_and(|now| now != self.wrote) {
                self.tab.clear();
            }
        }
        let tab = status::tab_sequence(controller, &summary, &title);
        if tab != self.tab {
            Self::write(&tab);
            self.tab = tab;
            self.wrote = title;
        }
        if self.theme.as_deref() != Some(ui.theme.id.as_str()) && !screen::theme_picker::holds_terminal(ui, self.light)
        {
            let colors = ui.theme.terminal.as_ref();
            Self::write(&status::terminal_colors(colors, self.colored));
            self.colored = colors.is_some();
            self.light = ui.theme.light;
            self.theme = Some(ui.theme.id.clone());
        }
    }
}

impl Drop for Outside {
    fn drop(&mut self) {
        if self.enabled {
            let colors = if self.colored { status::terminal_colors(None, true) } else { String::new() };
            Self::write(&format!("{}{colors}", status::TAB_RESET));
        }
        if let Some(title) = &self.title {
            title.restore();
        }
    }
}

/// Whether `root` is this project with the same profile (another worktree of it), so it can switch in place.
fn same_project(controller: &Controller, dirs: &ProfileDirs, root: &Path) -> bool {
    let Ok(Some(found)) = profile::find_project_profile(root, dirs) else { return false };
    let Ok(other) = profile::resolve(&found, dirs) else { return false };
    let own = &controller.project;
    other.id == own.id && other.hash == own.hash && other.source == own.source
}

/// Switches lazyrunner to `root` - `{"action": "start", "root": ..}`, or `Enter` on a worktree (#36): another
/// worktree of this project with the same profile in place (the apps stop here, and start there when `start`),
/// else lazyrunner reopens on it, saying `why`. True when it reopens.
fn switch_root(
    ui: &mut Ui,
    controller: &mut Controller,
    profiles: &ProfileDirs,
    root: PathBuf,
    (start, why): (bool, &str),
) -> bool {
    if !same_project(controller, profiles, &root) {
        screen::keys::reopen(ui, controller, root, start, why);
        return true;
    }
    controller.add_log(format!("Switching to {}", root.display()), Hue::Cyan);
    controller.shutdown();
    controller.set_root(&root);
    screen::worktrees::switched(ui, controller);
    if start {
        controller.start(None, false);
    }
    false
}

/// `Enter` on a headless lazyrunner's worktree while nothing runs here (#36): this one switches to that worktree
/// in place and takes its running apps over; that one quits. Another profile there can't switch in place: the log says
/// to open lazyrunner in it instead.
async fn take_over_in_place(
    ui: &mut Ui,
    controller: &mut Controller,
    profiles: &ProfileDirs,
    (root, channel): (PathBuf, &str),
) {
    if !same_project(controller, profiles, &root) {
        let said = format!("{}'s profile differs - open lazyrunner in it to take it over", root.display());
        controller.add_log(said, Hue::Yellow);
        return;
    }
    controller.add_log(format!("Taking over the headless lazyrunner of {}", root.display()), Hue::Cyan);
    match takeover::fetch(channel).await {
        Ok(handover) => {
            controller.shutdown();
            controller.set_root(&root);
            screen::worktrees::switched(ui, controller);
            takeover::adopt(controller, handover);
        }
        Err(why) => controller.add_log(format!("✗ Couldn't take it over ({why}) - it runs on"), Hue::Red),
    }
}

/// `{"spawn_headless": "<root>"}` (#36): an interactive lazyrunner starts a headless one for an agent - outside the
/// agent's session, so it lives on its own.
fn spawn_headless(controller: &mut Controller, root: &Path) -> Value {
    if controller.is_headless() {
        return json!({ "ok": false, "error": "a headless lazyrunner doesn't start others" });
    }
    let spawned = std::env::current_exe().and_then(|exe| headless::spawn(&exe, root));
    match spawned {
        Ok((lifetime, _)) => {
            let said = format!("Started a headless lazyrunner for an agent in {}", root.display());
            controller.add_log(said, Hue::DarkGray);
            json!({ "ok": true, "lifetime": lifetime.name() })
        }
        Err(error) => json!({ "ok": false, "error": format!("couldn't start one - {error}") }),
    }
}

/// `{"release": true}` (`lazyrunner release`, #36): a headless lazyrunner stops its apps and quits; an interactive
/// one isn't closed from outside. True when it quits.
fn release(ui: &mut Ui, controller: &Controller, reply: oneshot::Sender<Value>) -> bool {
    if !controller.is_headless() {
        let pid = std::process::id();
        let why =
            format!("the lazyrunner in {} runs in a terminal - close it there (PID {pid})", controller.root.display());
        let _ = reply.send(json!({ "ok": false, "code": "interactive", "pid": pid, "error": why }));
        return false;
    }
    let _ = reply.send(json!({ "ok": true }));
    ui.exit = Some(Exit::Quit);
    true
}

/// `{"keys": "U"}`, `{"click": [x, y]}`, `{"wheel": [x, y, 1 | -1]}`, `{"dump": true}` (answered after the next
/// frame), `{"state": true}`, `{"agent": {...}}` (crate::agent: what `lazyrunner mcp` asks), `{"command": <Command>}`
/// (lazyrunner_core::run::Command, e.g. `{"command": {"restart": "orders"}}`), `{"action": "start" | "stop"
/// | "restart" | "quit", "root"?: "<dir>"}`, `{"quit": true}`. True when the answer needs a moment to get out before
/// lazyrunner exits.
fn control(
    request: ipc::Request,
    ui: &mut Ui,
    controller: &mut Controller,
    profiles: &ProfileDirs,
    (dumps, watchers): (&mut Vec<oneshot::Sender<Value>>, &mut crate::agent::watch::Watchers),
) -> bool {
    let body = &request.body;
    if let Some(tool) = &ui.away
        && ["keys", "click", "wheel", "dump"].iter().any(|key| body.get(*key).is_some())
    {
        let error = format!("{tool} has the terminal - try again once it quits");
        let _ = request.reply.send(json!({ "ok": false, "error": error }));
        return false;
    }
    if let Some(agent) = body.get("agent") {
        let mut answer = crate::agent::handle(ui, controller, agent);
        if answer["ok"] == true && agent["op"] == crate::agent::WATCH {
            watchers.add(request.stream, &answer["result"], controller);
            answer[ipc::STREAMING] = json!(true);
        }
        let _ = request.reply.send(answer);
        return false;
    }
    if let Some(spec) = body.get("keys").and_then(Value::as_str) {
        let answer = match keys::parse(spec) {
            Ok(keys) => {
                for key in keys {
                    screen::keys::press(ui, controller, key);
                    if ui.exit.is_some() {
                        break;
                    }
                }
                json!({ "ok": true, "quit": ui.exit.is_some() })
            }
            Err(error) => json!({ "ok": false, "error": error }),
        };
        let _ = request.reply.send(answer);
        return ui.exit.is_some();
    }
    if body.get("dump").is_some() {
        dumps.push(request.reply);
        return false;
    }
    if let Some(at) = body.get("click").or_else(|| body.get("wheel")) {
        let cell = |index: usize| at.get(index).and_then(Value::as_u64).and_then(|value| u16::try_from(value).ok());
        let answer = match (cell(0), cell(1)) {
            (Some(x), Some(y)) if body.get("click").is_some() => {
                screen::mouse::click_at(ui, controller, x, y, Instant::now());
                json!({ "ok": true, "target": format!("{:?}", screen::mouse::target_at(ui, x, y)) })
            }
            (Some(x), Some(y)) => {
                let back = at.get(2).and_then(Value::as_i64).unwrap_or(1) > 0;
                screen::mouse::wheel_at(ui, controller, x, y, back);
                json!({ "ok": true })
            }
            _ => json!({ "ok": false, "error": "wants [x, y] (a wheel also 1 back or -1)" }),
        };
        let _ = request.reply.send(answer);
        return false;
    }
    if let Some(command) = body.get("command") {
        let answer = match serde_json::from_value::<Command>(command.clone()) {
            Ok(command) => match controller.execute(command, Origin::CommandLine) {
                Ok(()) => json!({ "ok": true }),
                Err(why) => json!({ "ok": false, "error": why }),
            },
            Err(error) => json!({ "ok": false, "error": format!("not a command lazyrunner knows - {error}") }),
        };
        let _ = request.reply.send(answer);
        return false;
    }
    if body.get("state").is_some() {
        let mut state = controller.state_json();
        state["focus"] = json!(ui.focus);
        state["zoom"] = json!(ui.zoom);
        state["overlay"] = json!(ui.overlay.as_ref().map(Overlay::kind));
        state["picker"] = json!(ui.picker.is_some());
        state["away"] = json!(ui.away);
        state["theme"] = json!(ui.theme.id);
        let _ = request.reply.send(json!({ "ok": true, "state": state }));
        return false;
    }
    if let Some(root) = body.get(SPAWN_REQUEST).and_then(Value::as_str) {
        let answer = spawn_headless(controller, Path::new(root));
        let _ = request.reply.send(answer);
        return false;
    }
    if body.get(RELEASE_REQUEST).is_some() {
        return release(ui, controller, request.reply);
    }
    let action = body.get("action").and_then(Value::as_str).or_else(|| body.get("quit").map(|_| "quit"));
    let root = body.get("root").and_then(Value::as_str).map(PathBuf::from);
    let elsewhere =
        root.filter(|root| matches!(action, Some("start" | "restart")) && !same_path(root, &controller.root));
    if let Some(root) = elsewhere {
        let _ = request.reply.send(json!({ "ok": true }));
        return switch_root(ui, controller, profiles, root, (true, "another project"));
    }
    if action == Some("quit") {
        let _ = request.reply.send(json!({ "ok": true }));
        ui.exit = Some(Exit::Quit);
        return true;
    }
    if action == Some(SETTINGS_ACTION) {
        // `lazyrunner settings [field]` from another terminal (#115).
        ui.open_field = Some(body.get(FIELD).and_then(Value::as_str).unwrap_or_default().to_string());
        screen::settings_view::open_wanted(ui, controller);
        let _ = request.reply.send(json!({ "ok": true }));
        return false;
    }
    let command = match action {
        Some("start") => Some(Command::StartAll),
        Some("stop") => Some(Command::StopAll),
        Some("restart") => Some(Command::RestartAll),
        _ => None,
    };
    let answer = match command.map(|command| controller.execute(command, Origin::CommandLine)) {
        Some(Ok(())) => json!({ "ok": true }),
        Some(Err(why)) => json!({ "ok": false, "error": why }),
        None => json!({ "ok": false, "error": "unknown request" }),
    };
    let _ = request.reply.send(answer);
    false
}

#[cfg(test)]
mod notify_tests {
    use super::*;

    #[test]
    fn a_notification_shows_while_youre_elsewhere() {
        assert!(notifies(false, true, Some(false)) && notifies(false, true, None), "elsewhere, or it can't tell");
        assert!(!notifies(false, true, Some(true)), "you're looking at it");
        assert!(!notifies(true, true, None) && !notifies(false, false, None));
    }
}
