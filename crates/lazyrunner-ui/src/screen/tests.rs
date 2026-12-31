//! Snapshot tests of every screen (insta: `cargo insta review` after a deliberate change), and the keys that
//! change what the screen shows. The sample project, without starting anything: the apps' states are set by hand.

#![allow(
    clippy::missing_const_for_thread_local,
    reason = "clippy 1.99 flags `thread_local!` blocks whose statics are already `const { .. }` or can't be"
)]

use std::cell::RefCell;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use lazyrunner_core::changelog::Line;
use lazyrunner_core::config::Toggle;
use lazyrunner_core::output::Hue;
use lazyrunner_core::paths::Paths;
use lazyrunner_core::profile::{AppKind, ProfileDirs, import};
use lazyrunner_core::run::app::Status as AppStatus;
use lazyrunner_core::run::checks::Status;
use lazyrunner_core::run::controller::Setup;
use lazyrunner_core::run::history::Kind;
use lazyrunner_core::run::{Controller, Event};
use lazyrunner_core::testing::{TempDir, sample_profile, sample_repo};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::checklist::{Checklist, Item};
use super::mouse::{self, Target};
use super::{Exit, Overlay, Picker, Ui, draw, keys, text};

const SIZE: (u16, u16) = (110, 32);

struct Screen {
    temp: TempDir,
    events: mpsc::UnboundedReceiver<Event>,
    controller: Controller,
    ui: Ui,
}

thread_local! {
    /// What `y` copied in this test (each test runs on its own thread).
    static COPIED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// What the tests' opener and launcher were asked to open.
    static OPENED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The tests' clipboard: records instead of touching the real one.
fn record(text: &str) -> Result<(), String> {
    COPIED.with(|copied| copied.borrow_mut().push(text.to_string()));
    Ok(())
}

fn copied() -> Vec<String> {
    COPIED.with(|copied| copied.borrow().clone())
}

const NEWLINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

fn opened(target: &str) -> bool {
    OPENED.with(|opened| opened.borrow_mut().push(target.to_string()));
    true
}

fn revealed(file: &std::path::Path) -> bool {
    OPENED.with(|opened| opened.borrow_mut().push(format!("reveal {}", file.display())));
    true
}

fn launched(program: &std::path::Path, args: &[String]) -> bool {
    let program = program.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    OPENED.with(|opened| opened.borrow_mut().push(format!("{program} {}", args.join(" "))));
    true
}

/// The sample project's controller on its own (other modules' tests).
pub(crate) fn controller(label: &str) -> (TempDir, Controller) {
    let screen = screen(label, json!({}));
    (screen.temp, screen.controller)
}

fn screen(label: &str, config: Value) -> Screen {
    seeded(label, config, |_| {})
}

/// `screen` with what `seed` puts into the project's state folder first, as an earlier lazyrunner left it.
fn seeded(label: &str, config: Value, seed: impl FnOnce(&std::path::Path)) -> Screen {
    profiled(TempDir::new(label), config, sample_profile(), seed)
}

/// `screen` on `profile` instead of the sample's own.
fn of_profile(label: &str, config: Value, profile: &Value) -> Screen {
    let temp = TempDir::new(label);
    let file = temp.join("profile.json");
    lazyrunner_core::config::write(&file, profile).unwrap();
    profiled(temp, config, file, |_| {})
}

fn profiled(temp: TempDir, config: Value, profile: std::path::PathBuf, seed: impl FnOnce(&std::path::Path)) -> Screen {
    let repo = sample_repo(&temp.join("repo"));
    let paths = Paths {
        config_file: temp.join("config.json"),
        state_dir: temp.join("state"),
        profiles: ProfileDirs {
            user: temp.join("profiles"),
            bundled: temp.join("bundled"),
            only: Some(profile.clone()),
        },
    };
    // Side by side unless a test says otherwise: SIZE is narrow enough that auto would stack the apps. Plain icons
    // too: the snapshots shouldn't need a Nerd Font.
    let mut config = config;
    if config.get("layout").is_none() {
        config["layout"] = json!("columns");
    }
    if config.get("nerdIcons").is_none() {
        config["nerdIcons"] = json!(false);
    }
    if config.get("followAgent").is_none() {
        config["followAgent"] = json!(false);
    }
    lazyrunner_core::config::write(&paths.config_file, &config).unwrap();
    let project = import(&profile, &paths.profiles).unwrap();
    seed(&paths.project_state(&project.id).unwrap());
    let (events, rx) = mpsc::unbounded_channel();
    let mut controller = Controller::new(Setup { project, root: repo, paths, events, guard: None }).unwrap();
    // What would differ between machines: the folder, the branch, the database, the log's times.
    controller.root = PathBuf::from("/work/sample");
    controller.branch = "main".into();
    controller.db_label = Some("ShopLocal @ localhost".into());
    controller.log.clear();
    controller.pull_requests = |_| lazyrunner_core::run::pulls::Pulls::Missing; // never the real gh
    controller.read_runtime = false;
    let started = Instant::now();
    controller.session_started = started; // the session counts from the frozen clock, however long setting up took
    let (mut ui, _) = Ui::new(&controller, None, started);
    ui.keymap.place = super::key_clash::Place::default(); // the snapshots don't depend on the terminal they run in
    ui.opener = opened;
    ui.machine_memory = || 16_384.0;
    ui.launcher = launched;
    ui.revealer = revealed;
    ui.clipboard = record;
    ui.now = started + Duration::from_secs(10);
    // The frames are taken at one frozen instant: a box would never have opened. The motion tests turn it on.
    ui.motion.enabled = false;
    Screen { temp, events: rx, controller, ui }
}

impl Screen {
    fn render(&mut self, width: u16, height: u16) -> String {
        for entry in &mut self.controller.log {
            entry.time = "12:00:00".into();
        }
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, &mut self.ui, &self.controller)).unwrap();
        // The version in titles, and the day it was released, change with every release; the snapshots shouldn't.
        use lazyrunner_core::changelog::{self, VERSION};
        let released = changelog::entries(changelog::CHANGELOG, None, None)
            .into_iter()
            .find(|entry| entry.version == VERSION)
            .map_or(String::new(), |entry| format!("released {}", entry.date));
        let frame = text(terminal.backend().buffer()).replace(&format!("v{VERSION}"), "v<version>");
        if released.is_empty() { frame } else { frame.replace(&released, "released <date>   ") }
    }

    fn frame(&mut self) -> String {
        self.render(SIZE.0, SIZE.1)
    }

    /// The frame's cells, colours and all, and its size.
    fn cells(&mut self) -> (ratatui::buffer::Buffer, ratatui::layout::Rect) {
        let mut terminal = Terminal::new(TestBackend::new(SIZE.0, SIZE.1)).unwrap();
        terminal.draw(|frame| draw(frame, &mut self.ui, &self.controller)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let area = buffer.area;
        (buffer, area)
    }

    fn press(&mut self, spec: &str) {
        for key in crate::keys::parse(spec).unwrap() {
            keys::press(&mut self.ui, &mut self.controller, key);
        }
    }

    /// A key event as the terminal sends it; false: the loop drops it.
    fn event(&mut self, c: char, kind: KeyEventKind) -> bool {
        let key = KeyEvent::new_with_kind(KeyCode::Char(c), KeyModifiers::NONE, kind);
        let dropped = super::held::dropped(&mut self.ui, &key);
        if !dropped {
            keys::press(&mut self.ui, &mut self.controller, key);
        }
        !dropped
    }

    fn last_log(&self) -> String {
        self.controller.log.back().map(|entry| entry.text.clone()).unwrap_or_default()
    }

    /// Orders up with some output, Billing still starting, the rest stopped.
    /// Where a target is on the screen (a frame is drawn first, as the mouse sees the last one).
    fn spot(&mut self, target: Target) -> (u16, u16) {
        self.frame();
        let hit =
            self.ui.hits.iter().find(|hit| hit.target == target).unwrap_or_else(|| panic!("no {target:?} on screen"));
        (hit.x, hit.y)
    }

    fn click(&mut self, target: Target) {
        let (x, y) = self.spot(target);
        self.click_at(x, y);
    }

    fn click_at(&mut self, x: u16, y: u16) {
        let now = self.ui.now;
        mouse::click_at(&mut self.ui, &mut self.controller, x, y, now);
    }

    /// A click with Alt held: what opens a link by default (Ctrl+click too).
    fn alt_click_at(&mut self, x: u16, y: u16) {
        self.modified_click_at(x, y, crossterm::event::KeyModifiers::ALT);
    }

    fn modified_click_at(&mut self, x: u16, y: u16, modifiers: crossterm::event::KeyModifiers) {
        use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
        let kind = MouseEventKind::Down(MouseButton::Left);
        mouse::handle(&mut self.ui, &mut self.controller, MouseEvent { kind, column: x, row: y, modifiers });
    }

    fn running(&mut self) {
        let at = self.ui.now - Duration::from_secs(5);
        let orders: &[&str] = &[
            "info: Microsoft.Hosting.Lifetime[14]",
            "      Now listening on: http://localhost:47201",
            "warn: an error happened once",
            "info: Application started.",
        ];
        let billing: &[&str] = &["Building...", "error: Billing.cs(3,1): something is off"];
        for (index, lines) in [(0, orders), (1, billing)] {
            let state = &mut self.controller.states[index];
            state.status = AppStatus::Running;
            state.generation = 1;
            state.started_at = Some(at);
            for line in lines {
                state.output.push(line, at);
            }
        }
        self.controller.states[0].up_generation = Some(1);
        self.controller.states[0].up_after = Some(3.2);
        self.controller.add_log("Starting Orders + Billing", Hue::Cyan);
        self.controller.add_log("✓ Orders is up (3.2 s)", Hue::Green);
    }
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

// ---------------------------------------------------------------- snapshots

#[tokio::test]
async fn columns_stopped() {
    let mut screen = screen("snap-stopped", json!({}));
    screen.controller.add_log(
        "Ready - press U to start everything (auto-start when lazyrunner opens is off: , then u turns it on).",
        Hue::Cyan,
    );
    insta::assert_snapshot!(screen.frame());
}

#[tokio::test]
async fn columns_running() {
    let mut screen = screen("snap-running", json!({}));
    screen.running();
    insta::assert_snapshot!(screen.frame());
}

#[tokio::test]
async fn focus_moves_and_zoom_fills_the_body() {
    let mut screen = screen("snap-zoom", json!({}));
    screen.running();
    screen.press("l z");
    assert_eq!(screen.ui.focus, 1);
    insta::assert_snapshot!(screen.frame());
}

#[tokio::test]
async fn wider_columns_are_saved() {
    let mut screen = screen("snap-widths", json!({}));
    screen.press("+ + +");
    assert_eq!(screen.controller.config["columnWidths"]["orders"], json!(48.0));
    insta::assert_snapshot!(screen.frame());
    screen.press("=");
    assert_eq!(screen.last_log(), "Column widths reset to equal (saved)");
    assert_eq!(screen.controller.config["columnWidths"], json!({}));
}

#[tokio::test]
async fn an_app_with_nothing_to_show_yet_is_a_slim_strip_that_glides_wide_once_it_starts() {
    let mut screen = screen("slim-columns", json!({}));
    let wide = |screen: &Screen, index: usize| -> u16 {
        screen.ui.hits.iter().filter(|hit| hit.target == Target::Title(index) && hit.y == 0).map(|hit| hit.width).sum()
    };
    screen.frame();
    assert!(wide(&screen, 2) > 15, "nothing started yet: every column whole, there's no one to give the room to");
    screen.running();
    let frame = screen.frame();
    assert_eq!(wide(&screen, 2), super::slim::CELLS as u16, "Shop, never started, is a strip: {frame}");
    assert!(wide(&screen, 0) > 30 && wide(&screen, 1) > 30, "the started ones take the room: {frame}");
    assert!(frame.contains(" :47301 ") && frame.contains("│○ stopped│"), "its state and port: {frame}");
    screen.press("+ + +");
    screen.frame();
    assert!(wide(&screen, 0) > wide(&screen, 1), "a wider column is still wider");
    assert_eq!(wide(&screen, 2), super::slim::CELLS as u16);
    screen.click(Target::Title(2));
    assert_eq!(screen.ui.focus, 2, "a click on the strip focuses its app");

    screen.ui.motion.enabled = true;
    screen.frame();
    screen.controller.states[2].started_wall = Some(std::time::SystemTime::now());
    screen.controller.states[2].status = AppStatus::Running;
    let start = screen.ui.now;
    screen.frame();
    screen.ui.now = start + super::motion::GLIDE / 2;
    screen.frame();
    let halfway = wide(&screen, 2);
    screen.ui.now = start + super::motion::GLIDE;
    screen.frame();
    let whole = wide(&screen, 2);
    assert!(
        (super::slim::CELLS as u16) < halfway && halfway < whole,
        "started, it glides out to a whole column: {halfway} then {whole}"
    );
}

#[tokio::test]
async fn key_reference() {
    let mut screen = screen("snap-help", json!({}));
    screen.press("?");
    insta::assert_snapshot!(screen.frame());
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none());
}

#[tokio::test]
async fn command_palette_filters_and_runs() {
    let mut screen = screen("snap-palette", json!({}));
    screen.press(": r e s t");
    insta::assert_snapshot!(screen.frame());
    screen.press("Esc : z o o m Enter");
    assert!(screen.ui.zoom);
    assert!(screen.ui.overlay.is_none());
}

#[tokio::test]
async fn focused_app_menu() {
    let mut screen = screen("snap-menu", json!({}));
    screen.press("x");
    insta::assert_snapshot!(screen.frame());
}

/// Whether the row holding `text` is on the selection bar where `text` starts (its cell on the focus background).
fn on_the_bar(screen: &mut Screen, text: &str) -> bool {
    use super::theme::C;
    let (buffer, area) = screen.cells();
    let focus = screen.ui.theme.style(C::FocusText, Some(C::FocusBack)).bg;
    (0..area.height).any(|y| {
        let row: Vec<&str> = (0..area.width).map(|x| buffer[(x, y)].symbol()).collect();
        (0..row.len()).any(|x| row[x..].concat().starts_with(text) && buffer[(x as u16, y)].bg == focus.unwrap())
    })
}

#[tokio::test]
async fn the_menus_selection_bar_slides_a_row_at_a_time_then_settles() {
    let mut screen = screen("menu-bar", json!({}));
    screen.ui.motion.enabled = true;
    screen.press("x");
    screen.frame();
    screen.ui.now += Duration::from_millis(200);
    assert!(on_the_bar(&mut screen, "Start / stop the focused app"), "it opens on the first item");
    screen.press("j j");
    assert!(on_the_bar(&mut screen, "Start / stop the focused app"), "the bar sets off from where it was");
    screen.ui.now += super::motion::BAR_STEP;
    assert!(on_the_bar(&mut screen, "Start the focused app"), "a row on");
    assert!(!on_the_bar(&mut screen, "Start / stop the focused app"));
    screen.ui.now += super::motion::BAR_STEP;
    assert!(on_the_bar(&mut screen, "Stop the focused app"), "and onto the chosen one");
    assert!(!screen.ui.motion.active(screen.ui.now), "where it settles");

    let mut still = self::screen("menu-bar-still", json!({ "reducedMotion": true }));
    still.ui.motion.enabled = true;
    still.press("x");
    still.frame();
    still.press("j j");
    assert!(on_the_bar(&mut still, "Stop the focused app"), "with reduced motion it's there at once");
}

#[tokio::test]
async fn the_selected_request_keeps_its_red_status_on_the_bar() {
    use super::theme::C;
    let mut screen = screen("requests-selected-colours", json!({}));
    with_requests(&mut screen);
    screen.press("H");
    for _ in 0..4 {
        if on_the_bar(&mut screen, "/api/invoices/7") {
            break;
        }
        screen.press("j");
    }
    assert!(on_the_bar(&mut screen, "/api/invoices/7"), "the failed request chosen: {}", screen.frame());
    let red = screen.ui.theme.style(C::Red, Some(C::FocusBack));
    let (buffer, area) = screen.cells();
    let status = (0..area.height).find_map(|y| {
        let symbols: Vec<&str> = (0..area.width).map(|x| buffer[(x, y)].symbol()).collect();
        let at = (0..symbols.len()).find(|&at| symbols[at..].concat().starts_with("500"))?;
        symbols.concat().contains("/api/invoices/7").then(|| &buffer[(at as u16, y)])
    });
    let status = status.expect("its status on screen");
    assert_eq!((Some(status.fg), Some(status.bg)), (red.fg, red.bg), "a red 500 on the focus colours");
}

#[tokio::test]
async fn settings_toggle_and_say_so() {
    let mut screen = screen("snap-settings", json!({}));
    screen.press(",");
    insta::assert_snapshot!(screen.frame());
    let tall = screen.render(110, 45);
    assert!(tall.contains("STARTUP") && tall.contains("DISPLAY") && tall.contains("MORE"), "grouped with room: {tall}");
    screen.press("a");
    assert_eq!(screen.last_log(), "Auto-restart on branch change: on (saved)");
    assert!(screen.controller.setting(Toggle::AutoRestartOnBranchChange));
    assert!(matches!(screen.ui.overlay, Some(Overlay::Settings { .. })), "settings stay open");
    screen.press("f");
    assert_eq!(screen.last_log(), "Reduced motion: no blinking, spinners or fades: on (saved)");
    assert!(screen.controller.setting(Toggle::ReducedMotion));
    assert!(screen.controller.setting(Toggle::Notifications), "on by default");
    screen.press("n");
    assert_eq!(screen.last_log(), "Desktop notifications while you're elsewhere: off (saved)");
    assert!(!screen.controller.setting(Toggle::Notifications));
    assert_eq!(super::actions::setting_group(Toggle::Notifications), "Integrations");
}

#[tokio::test]
async fn reduced_motion_keeps_a_search_cursor_and_starting_status_static() {
    let mut screen = screen("reduced-motion", json!({ "reducedMotion": true }));
    screen.running();
    screen.press("/ e");
    let first = screen.frame();
    screen.ui.now += Duration::from_millis(600);
    let second = screen.frame();
    assert!(first.contains("/e▏"), "{}", first);
    assert!(second.contains("/e▏"), "{}", second);
    assert!(first.contains(":47202  ●"), "{}", first);
    assert!(second.contains(":47202  ●"), "{}", second);
    assert!(!first.contains(":47202  ○"), "{}", first);
    assert!(!second.contains(":47202  ○"), "{}", second);
}

#[tokio::test]
async fn search_finds_and_steps_through_matches() {
    let mut screen = screen("snap-search", json!({}));
    screen.running();
    screen.press("/ e r r o r");
    insta::assert_snapshot!("search_typing", screen.frame());
    screen.press("Enter");
    let search = screen.ui.search.clone().unwrap();
    assert_eq!((search.position, search.total), (1, 1));
    insta::assert_snapshot!("search_match", screen.frame());
    screen.press("Esc");
    assert!(screen.ui.search.is_none());
}

#[tokio::test]
async fn tilde_shows_every_apps_output_in_the_order_it_came_and_enter_jumps_to_a_line() {
    let mut screen = screen("timeline", json!({}));
    let at = screen.ui.now - Duration::from_secs(60);
    screen.controller.states[0].add_line("orders first", Hue::Gray, at);
    screen.controller.states[1].add_line("billing second", Hue::Gray, at + Duration::from_secs(1));
    screen.controller.states[0].add_line("orders third", Hue::Gray, at + Duration::from_secs(10));
    screen.press("~");
    let frame = screen.frame();
    let place = |text: &str| frame.find(text).unwrap_or_else(|| panic!("{text} in {frame}"));
    assert!(place("orders first") < place("billing second"), "{frame}");
    assert!(place("billing second") < place("· 9.0 s ·") && place("· 9.0 s ·") < place("orders third"), "{frame}");
    screen.press("k Enter");
    assert!(screen.ui.overlay.is_none(), "Enter closes it");
    assert_eq!(screen.ui.focus, 1, "and jumps to the picked line's column: Billing");
}

#[tokio::test]
async fn the_timeline_narrows_to_words_an_app_and_a_level() {
    let mut screen = screen("timeline-filter", json!({}));
    let at = screen.ui.now - Duration::from_secs(60);
    screen.controller.states[0].add_line("GET /orders took 12 ms", Hue::Gray, at);
    screen.controller.states[1].add_line("charging card 42", Hue::Gray, at);
    screen.controller.states[1].add_line("payment declined", Hue::Red, at);
    screen.controller.states[0].add_line("GET /orders took 900 ms", Hue::Yellow, at);
    let shown = |screen: &mut Screen| {
        let frame = screen.frame();
        ["took 12 ms", "charging card", "payment declined", "took 900 ms"].map(|text| frame.contains(text))
    };
    screen.press("~ / a p p : b i l l");
    assert_eq!(shown(&mut screen), [false, true, true, false], "app: keeps Billing's lines");
    screen.press("Space c a r d Enter");
    assert_eq!(shown(&mut screen), [false, true, false, false], "and words narrow it further");
    assert!(screen.frame().contains("1 of 4 lines · /app:bill card"), "{}", screen.frame());
    screen.press("Esc");
    assert_eq!(shown(&mut screen), [true; 4], "Esc shows every line again");
    screen.press("/ l e v e l : w Enter");
    assert_eq!(shown(&mut screen), [false, false, true, true], "level: keeps warnings and up");
    screen.press("Esc f");
    assert_eq!(shown(&mut screen), [false, false, true, false], "f: errors only, as in the columns");
    assert!(screen.frame().contains("errors only"), "{}", screen.frame());
    screen.press("Esc Esc");
    assert!(screen.ui.overlay.is_none(), "the second Esc closes it");
}

#[tokio::test]
async fn the_timeline_brackets_a_requests_lines_with_its_method_path_and_status() {
    use lazyrunner_core::run::requests::Finished;
    let mut screen = screen("timeline-requests", json!({}));
    let at = screen.ui.now - Duration::from_secs(60);
    screen.controller.states[1].add_line("Request starting HTTP/1.1", Hue::Gray, at);
    let first = screen.controller.states[1].output.total();
    screen.controller.states[0].add_line("orders heartbeat", Hue::Gray, at + Duration::from_millis(10));
    screen.controller.states[1].add_line("invoice 7 saved", Hue::Gray, at + Duration::from_millis(20));
    screen.controller.states[1].add_line("billing idle", Hue::Gray, at + Duration::from_millis(30));
    let (method, path) = ("POST".to_string(), "/api/invoices".to_string());
    let request = Finished {
        method,
        path,
        status: 201,
        ms: Some(34.0),
        exact: Some(vec![first, first + 1]),
        ..Finished::default()
    };
    screen.controller.requests.add("billing", request, jiff::ZonedDateTime::now());
    screen.press("~");
    let frame = screen.frame();
    let row =
        |text: &str| frame.lines().position(|line| line.contains(text)).unwrap_or_else(|| panic!("{text}: {frame}"));
    let line = |text: &str| frame.lines().nth(row(text)).unwrap_or_default().trim_start().to_string();
    assert!(line("POST /api/invoices").starts_with("╭─ POST /api/invoices · 201 · 34 ms ─"), "{frame}");
    assert_eq!(row("POST /api/invoices") + 1, row("Request starting"), "the rule is just above its first line");
    assert!(line("Request starting").starts_with('│'), "{frame}");
    assert!(line("orders heartbeat").starts_with('┆'), "another app's line while it runs: {frame}");
    assert!(line("invoice 7 saved").starts_with('╰'), "its last line closes it: {frame}");
    assert!(!line("billing idle").starts_with(['│', '╰', '┆']), "{frame}");
}

#[tokio::test]
async fn search_filters_to_its_matches_and_takes_regex_and_case() {
    let mut screen = screen("search-filter", json!({}));
    let at = screen.ui.now - Duration::from_secs(5);
    for line in [
        "start",
        "Timeout calling payments",
        "after one",
        "filler two",
        "filler three",
        "before two",
        "timeout again",
        "end",
    ] {
        screen.controller.states[0].add_line(line, Hue::Gray, at);
    }
    screen.press("z / t i m e o u t");
    assert!(screen.frame().contains("2 matches"), "{}", screen.frame());
    screen.press("Alt+c");
    assert!(screen.frame().contains("1 match "), "case counts: {}", screen.frame());
    screen.press("Alt+c Tab Enter");
    let frame = screen.frame();
    assert!(frame.contains("after one") && frame.contains("before two") && !frame.contains("filler two"), "{frame}");
    assert!(frame.contains("⌕ /timeout and a line either side · 2 lines hidden - Esc shows all"), "{frame}");
    let search = screen.ui.search.clone().unwrap();
    assert_eq!((search.position, search.total), (1, 2));
    screen.press("n");
    assert_eq!(screen.ui.search.as_ref().map(|search| search.position), Some(2), "n steps to the older one");

    screen.press("/");
    let again = screen.ui.search.clone().unwrap();
    assert!(again.typing && again.filter && again.query == "timeout", "/ brings the search back");
    screen.press("Esc / t i m e . * a g Alt+r");
    assert!(screen.frame().contains("1 match "), "a regex: {}", screen.frame());
    screen.press("(");
    assert!(screen.frame().contains("not a regex"), "{}", screen.frame());
    screen.press("Esc");
    assert!(screen.ui.search.is_none());
}

#[tokio::test]
async fn database_picker() {
    let mut screen = screen("snap-picker", json!({}));
    let path = screen.temp.join("secrets.json");
    let secrets = "{\n  //\"DefaultConnection\": \"Server=dev-sql;Database=Shop;User Id=x;Password=p\",\n  \"DefaultConnection\": \"Server=localhost;Database=ShopLocal;Trusted_Connection=True\"\n}\n";
    std::fs::write(&path, secrets).unwrap();
    let groups = lazyrunner_core::run::secrets::groups(secrets);
    let mut picker =
        Picker { path, groups, group: 0, index: 0, top: 0, filter: String::new(), filtering: false, new_name: None };
    picker.index = picker.active_index();
    screen.ui.picker = Some(picker);
    insta::assert_snapshot!(screen.frame());
    screen.press("Enter");
    assert_eq!(screen.last_log(), "Already using ShopLocal @ localhost.");
    assert!(screen.ui.picker.is_none());
}

#[tokio::test]
async fn database_save_points() {
    use lazyrunner_core::run::controller::Counts;
    use lazyrunner_core::run::controller::save_points::db_key;
    use lazyrunner_core::run::save_points::{Kind as PointKind, SavePoint, Table};

    let mut screen = screen("snap-save-points", json!({}));
    let path = screen.temp.join("secrets.json");
    let secrets = "{
  \"DefaultConnection\": \"Server=localhost;Database=Shop;Trusted_Connection=True\"
}
";
    std::fs::write(&path, secrets).unwrap();
    let groups = lazyrunner_core::run::secrets::groups(secrets);
    let picker =
        Picker { path, groups, group: 0, index: 0, top: 0, filter: String::new(), filtering: false, new_name: None };
    screen.ui.picker = Some(picker);
    let table = |name: &str, rows: u64, checksum: Option<i64>| Table {
        schema: "dbo".into(),
        name: name.into(),
        rows,
        checksum,
    };
    let local = |hour: i8, minute: i8| {
        let at = jiff::civil::Date::new(2026, 11, 23).unwrap().at(hour, minute, 0, 0);
        lazyrunner_core::time::rfc3339(&at.to_zoned_datetime(jiff::tz::TimeZone::system()).unwrap())
    };
    let then = vec![table("AuditLog", 88_020, None), table("Drafts", 47, Some(1)), table("Approvals", 412, Some(5))];
    let point = |id: &str, label: &str, created: String, kind| SavePoint {
        id: id.into(),
        label: label.into(),
        kind,
        database: "Shop".into(),
        server: "localhost".into(),
        created,
        snapshot: (kind == PointKind::Snapshot).then(|| id.to_string()),
        backup: None,
        pinned: false,
        tables: then.clone(),
        gone: false,
    };
    screen.controller.save_points = vec![
        point("Shop_lr_20261123091500", "after import", local(9, 15), PointKind::Backup),
        point("Shop_lr_20261123104200", "before approval", local(10, 42), PointKind::Snapshot),
    ];
    let now = vec![table("AuditLog", 88_032, None), table("Drafts", 45, Some(1)), table("Approvals", 412, Some(6))];
    let counts = Counts { tables: now, at: Some(screen.ui.now), error: None, reading: None };
    screen.controller.db_counts.insert(db_key("localhost", "Shop"), counts);
    insta::assert_snapshot!(screen.frame());

    screen.press("R");
    let pinned: Vec<&str> =
        screen.controller.save_points.iter().filter(|point| point.pinned).map(|point| point.label.as_str()).collect();
    assert_eq!(pinned, ["before approval"], "the newest is picked");
    assert!(screen.frame().contains("⟲ before approval"), "the status bar says it's pinned: {}", screen.frame());
    screen.press("Tab j");
    assert!(screen.ui.save_view.on_rail && screen.ui.save_view.picked == 1);
    assert!(screen.frame().contains("j k pick a save point"), "{}", screen.frame());
    screen.press("F2 ! Enter");
    assert!(screen.controller.save_points.iter().any(|point| point.label == "after import!"));
    screen.press("Esc");
    assert!(!screen.ui.save_view.on_rail && screen.ui.picker.is_some(), "Esc leaves the rail first");
}

/// SQL and SqlPackage that answer nothing: the database screen's keys, without a server.
struct Silent;

impl lazyrunner_core::run::sql::Sql for Silent {
    fn run(&self, _: &str, _: Option<&str>, _: &str, _: &mut dyn FnMut(&str)) -> Result<(), String> {
        Ok(())
    }

    fn ready(&self) -> Result<(), String> {
        Ok(())
    }
}

impl lazyrunner_core::run::sqlpackage::Package for Silent {
    fn run(
        &self,
        _: lazyrunner_core::run::sqlpackage::Action,
        _: &str,
        _: &str,
        _: &std::path::Path,
        _: &mut dyn FnMut(&str),
    ) -> Result<(), String> {
        Ok(())
    }

    fn ready(&self) -> Result<(), String> {
        Err(lazyrunner_core::run::sqlpackage::MISSING.into())
    }
}

#[tokio::test]
async fn database_files() {
    use lazyrunner_core::run::controller::database_files::Sizes;
    use lazyrunner_core::run::database_files::{Chore, Progress};

    let mut screen = screen("snap-database-files", json!({}));
    let path = screen.temp.join("secrets.json");
    let secrets = "{
  \"DefaultConnection\": \"Server=localhost;Database=Shop;Trusted_Connection=True\",
  //\"DefaultConnection\": \"Server=localhost;Database=Shop_copy;Trusted_Connection=True\",
}
";
    std::fs::write(&path, secrets).unwrap();
    screen.controller.use_sql(std::sync::Arc::new(Silent), std::sync::Arc::new(Silent), path.clone());
    let groups = lazyrunner_core::run::secrets::groups(secrets);
    let picker =
        Picker { path, groups, group: 0, index: 0, top: 0, filter: String::new(), filtering: false, new_name: None };
    screen.ui.picker = Some(picker);
    let gb = 1024 * 1024 * 1024;
    let databases = vec![("Shop".to_string(), Some(gb * 12 / 5)), ("Shop_copy".to_string(), Some(gb * 6 / 5))];
    let sizes = Sizes { databases, at: Some(screen.ui.now), error: None, reading: None };
    screen.controller.db_sizes.insert("localhost".into(), sizes);
    let folder = screen.controller.files_folder();
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Shop_qa_20261120.bacpac"), vec![0u8; 4096]).unwrap();
    screen.controller.refresh_files();
    let progress = Progress { share: Some(0.64), bytes: Some(gb * 3 / 2), ..Progress::default() };
    let started = screen.ui.now - Duration::from_secs(36);
    screen.controller.pretend_chore(Chore::Backup, ("localhost", "Shop"), started, progress);
    insta::assert_snapshot!(screen.frame());

    let restoring = Progress { share: Some(0.4), bytes: Some(gb), restoring: true, ..Progress::default() };
    let copy = Chore::Copy { to: "Shop_copy2".into() };
    screen.controller.db_work = None;
    screen.controller.pretend_chore(copy, ("localhost", "Shop"), started, restoring);
    let frame = screen.frame();
    let row =
        |text: &str| frame.lines().position(|line| line.contains(text)).unwrap_or_else(|| panic!("{text}: {frame}"));
    assert_eq!(
        row("Shop_copy2 @ localhost"),
        row("● Shop @ localhost") + 1,
        "the ghost row is under its source: {frame}"
    );
    assert!(frame.contains("restoring · 40% · 1.0 GB of 2.4 GB"), "{frame}");
    screen.controller.db_work = None;

    screen.press("c");
    assert!(screen.frame().contains("+ copy Shop @ localhost as: Shop_copy2"), "a free name: {}", screen.frame());
    screen.press("Esc Delete");
    assert!(screen.last_log().contains("is the one in use"), "{}", screen.last_log());
    screen.press("Tab");
    assert!(screen.ui.files_view.on_files, "no save points: Tab goes to the files");
    assert!(screen.frame().contains("j k pick a file"), "{}", screen.frame());
    screen.press("i");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Confirm(_))), "SqlPackage missing: it offers to install it");
    screen.press("n Delete");
    assert!(screen.frame().contains("Delete Shop_qa_20261120.bacpac (4.0 KB)?"), "{}", screen.frame());
    screen.press("y");
    assert!(screen.controller.db_files.is_empty() && screen.last_log() == "Deleted Shop_qa_20261120.bacpac");
}

#[tokio::test]
async fn startup_checklist() {
    let mut screen = screen("snap-checklist", json!({}));
    let item = |name: &str, status, detail: &str| Item { name: name.into(), status, detail: detail.into() };
    let items = vec![
        item("lazyrunner", Status::Ok, &format!("v{}", lazyrunner_core::changelog::VERSION)),
        item("git", Status::Ok, "2.50"),
        item(".NET SDK", Status::Warn, "9.0 - the apps want 10.0"),
        item("Ports", Status::Running, ""),
        item("Profile", Status::Pending, ""),
    ];
    let news = vec![
        Line { text: "0.2.0".into(), hue: Hue::Cyan },
        Line { text: "  • A faster lazyrunner".into(), hue: Hue::Gray },
    ];
    screen.ui.overlay = Some(Overlay::Checklist(Box::new(Checklist::fixed(items, news, "checking…"))));
    insta::assert_snapshot!(screen.frame());
    screen.press("Space");
    let Some(Overlay::Checklist(list)) = &screen.ui.overlay else { panic!("the checklist is open") };
    assert!(list.skip, "any key continues");
}

#[tokio::test]
async fn the_doctor_shows_every_group_open_its_header_and_the_picked_checks_details() {
    let mut screen = screen("snap-doctor", json!({}));
    let item = |name: &str, status, detail: &str| Item { name: name.into(), status, detail: detail.into() };
    let reserved = "47201 reserved by Windows (47200-47299) - net stop winnat, then net start winnat, in an elevated \
                    terminal frees it";
    let items = vec![
        item("git", Status::Ok, "2.50"),
        item(".NET SDK", Status::Ok, "10.0.100"),
        item("Ports", Status::Fail, reserved),
        item("Profile", Status::Ok, "Shop from this repo's lazyrunner.json"),
    ];
    let mut list = Checklist::fixed(items, Vec::new(), "");
    list.rows[0].took = Some(Duration::from_millis(120));
    list.rows[1].took = Some(Duration::from_millis(400));
    list.rows[3].took = Some(Duration::from_millis(30));
    let now = screen.ui.now;
    list.update(now, &mut screen.controller);
    screen.ui.overlay = Some(Overlay::Checklist(Box::new(list)));
    let frame = screen.frame();
    assert!(frame.contains("DOCTOR") && frame.contains("4 / 4 checks"), "{frame}");
    assert!(
        frame.contains("ENVIRONMENT") && frame.contains("PROJECT") && frame.contains("10.0.100"),
        "all open: {frame}"
    );
    assert!(frame.contains(" FIX "), "the reserved port's fix: {frame}");
    insta::assert_snapshot!(frame);
    let picked = |screen: &Screen| match &screen.ui.overlay {
        Some(Overlay::Checklist(list)) => list.items[list.selected].name.clone(),
        _ => String::new(),
    };
    assert_eq!(picked(&screen), "git", "the first row");
    screen.press("j j");
    assert_eq!(picked(&screen), "Profile", "down as drawn: the profile comes before the ports");
    screen.press("n");
    assert_eq!(picked(&screen), "Ports", "n: the next problem");
    assert!(screen.frame().contains("WHAT IT BLOCKS"), "its details: {}", screen.frame());
    screen.press("f");
    assert_eq!(copied(), [super::checklist::WINNAT], "f on the reserved port copies what frees it");
    assert!(screen.frame().contains("copied `net stop winnat"), "{}", screen.frame());
    let Some(Overlay::Checklist(list)) = &screen.ui.overlay else { panic!("the checklist is open") };
    assert!(!list.skip, "the doctor's keys don't close it");
}

#[tokio::test]
async fn in_the_doctor_a_click_picks_a_check_one_on_its_fix_tag_runs_the_fix_and_one_outside_continues() {
    let mut screen = screen("doctor-mouse", json!({}));
    let item = |name: &str, status, detail: &str| Item { name: name.into(), status, detail: detail.into() };
    let items = vec![
        item("git", Status::Ok, "2.50"),
        item("Ports", Status::Fail, "47201 reserved by Windows (47200-47299)"),
        item("Profile", Status::Ok, "Shop"),
    ];
    let mut list = Checklist::fixed(items, Vec::new(), "");
    list.update(screen.ui.now, &mut screen.controller);
    screen.ui.overlay = Some(Overlay::Checklist(Box::new(list)));
    let picked = |screen: &Screen| match &screen.ui.overlay {
        Some(Overlay::Checklist(list)) => (list.items[list.selected].name.clone(), list.skip),
        _ => (String::new(), true),
    };
    screen.click(Target::Item(2));
    assert_eq!(picked(&screen), ("Profile".into(), false), "a click picks a check");
    screen.click(Target::Fix(1));
    assert_eq!(copied(), [super::checklist::WINNAT], "a click on its FIX tag runs the fix");
    assert_eq!(picked(&screen), ("Ports".into(), false), "and picks it");
    screen.click_at(0, 0);
    assert!(picked(&screen).1, "a click outside continues");
}

#[tokio::test]
async fn c_copies_the_checklist_as_a_markdown_report_with_its_secrets_masked() {
    let mut screen = screen("doctor-report", json!({}));
    let item = |name: &str, status, detail: &str| Item { name: name.into(), status, detail: detail.into() };
    let items = vec![
        item("git", Status::Ok, "2.50"),
        item("Web packages", Status::Fail, "web/node_modules is missing - press i (npm ci)"),
        item("Database", Status::Warn, "Local · Password=hunter2 · nothing answers on port 1433"),
    ];
    let mut list = Checklist::fixed(items, Vec::new(), "");
    list.rows[0].took = Some(Duration::from_millis(120));
    list.update(screen.ui.now, &mut screen.controller);
    screen.ui.overlay = Some(Overlay::Checklist(Box::new(list)));
    screen.press("c");
    let report = copied().pop().expect("a report on the clipboard");
    assert!(report.contains("| Environment | git | ok | 2.50 | 0.1 s |"), "{report}");
    assert!(report.contains("| Packages | Web packages | failed |"), "{report}");
    assert!(report.contains("Password=***") && !report.contains("hunter2"), "secrets masked: {report}");
    assert!(report.contains("- Web packages: `npm ci` in the app's folder"), "{report}");
    assert!(report.contains("| Orders | 47201 |"), "the apps' ports and where they are: {report}");
    assert!(screen.last_log().starts_with("Copied the startup checklist"), "{}", screen.last_log());
    let Some(Overlay::Checklist(list)) = &screen.ui.overlay else { panic!("it stays open") };
    assert!(list.flashed.is_some() && !list.skip);
}

#[tokio::test]
async fn cut_off_labels_scroll_sideways_several_at_once() {
    let mut screen = screen("labels-scroll", json!({}));
    let long = "v1.40.0 is out, but not installed: the release has no Windows build yet, try again in a minute";
    let item = |name: &str, detail: String| Item { name: name.into(), status: Status::Warn, detail };
    let items = vec![item("Update", format!("1 {long}")), item("Ports", format!("2 {long}"))];
    screen.ui.overlay = Some(Overlay::Checklist(Box::new(Checklist::fixed(items, Vec::new(), "done"))));
    let first = screen.render(80, 30);
    assert!(first.contains("1 v1.40.0 is out") && first.contains("2 v1.40.0 is out"), "{first}");
    assert!(!first.contains("in a minute"), "cut off at first: {first}");
    screen.ui.now += Duration::from_secs(8);
    let later = screen.render(80, 30);
    assert_eq!(later.matches("try again in a minute").count(), 2, "both scroll to their ends: {later}");
}

#[tokio::test]
async fn changelog_view() {
    let mut screen = screen("snap-changelog", json!({}));
    let lines = (1..=40).map(|n| Line { text: format!("  • change {n}"), hue: Hue::Gray }).collect();
    screen.ui.overlay = Some(Overlay::Changelog { lines, top: 0, seen: None });
    screen.press("j j");
    insta::assert_snapshot!(screen.frame());
    screen.press("q");
    assert!(screen.ui.overlay.is_none());
}

#[tokio::test]
async fn a_long_changelog_line_wraps_beside_the_rail_and_none_is_cut_off() {
    let mut screen = screen("changelog-wraps", json!({}));
    let words = "the database picker is a screen of its own with each server's answer ".repeat(4);
    let lines = vec![Line { text: format!("  • {words}"), hue: Hue::Gray }];
    screen.ui.overlay = Some(Overlay::Changelog { lines, top: 0, seen: None });
    for width in [60, 100, 140] {
        let frame = screen.render(width, 30);
        let changes = frame.lines().filter(|line| line.contains("│ │"));
        assert!(changes.clone().count() > 0 && changes.into_iter().all(|line| !line.contains('…')), "{width}: {frame}");
        assert!(frame.contains("answer"), "{frame}");
    }
}

// ---------------------------------------------------------------- D (durations)

#[tokio::test]
async fn durations_view() {
    let mut screen = screen("snap-durations", json!({}));
    screen.press("D");
    assert!(screen.ui.overlay.is_none(), "nothing recorded yet");
    assert!(screen.controller.log.back().is_some_and(|entry| entry.text.starts_with("No durations yet")));
    let durations = &mut screen.controller.durations;
    for (seconds, ok) in [(40.0, true), (38.0, true), (36.0, true), (52.0, false), (41.0, true), (55.0, true)] {
        durations.add(Kind::Build, "orders", "Orders", seconds, ok);
    }
    for (seconds, ok) in [(10.0, true), (10.0, true), (10.0, true), (125.0, true)] {
        durations.add(Kind::Build, "api", "Api", seconds, ok); // over 10x slower: the whole percentage shows
    }
    for seconds in [9.0, 8.0, 10.0, 9.0] {
        durations.add(Kind::Start, "orders", "Orders", seconds, true);
    }
    for (seconds, ok) in [(10.0, true), (10.0, true), (10.0, true), (2.0, false)] {
        durations.add(Kind::Start, "shop", "Shop", seconds, ok); // failed fast: not "faster"
    }
    durations.add(Kind::NpmCi, "shop", "A shop frontend with a very long name indeed", 61.0, true);
    screen.press("D");
    // The runs' times are the clock's: masked.
    let times = regex::Regex::new(r"\d\d [A-Z][a-z]{2} \d\d:\d\d").unwrap();
    let masked = |frame: String| times.replace_all(&frame, "dd Mon hh:mm").into_owned();
    insta::assert_snapshot!(masked(screen.frame()));
    screen.press("j");
    let frame = masked(screen.frame());
    assert!(frame.contains("ORDERS · Builds") && frame.contains("RUNS"), "j picks the next item: {frame}");
    insta::assert_snapshot!("durations_view_80_columns", masked(screen.render(80, 24)));
    screen.press("D");
    assert!(screen.ui.overlay.is_none());
}

#[tokio::test]
async fn what_is_under_way_counts_up_against_its_usual() {
    let mut screen = screen("durations-running", json!({}));
    for seconds in [9.0, 8.0, 10.0, 9.0] {
        screen.controller.durations.add(Kind::Start, "orders", "Orders", seconds, true);
    }
    let started = screen.ui.now - Duration::from_secs(12);
    let state = &mut screen.controller.states[0];
    (state.status, state.generation, state.started_at) = (AppStatus::Running, 1, Some(started));
    assert!(screen.controller.anything_under_way());
    assert_eq!(screen.controller.under_way(Kind::Start, "orders"), Some(started));
    assert_eq!(screen.controller.under_way(Kind::Build, "orders"), None, "only what runs");
    screen.press("D");
    for _ in 0..6 {
        if screen.frame().contains("ORDERS · Starts") {
            break;
        }
        screen.press("j");
    }
    let frame = screen.frame();
    assert!(frame.contains("◉ running 12s · usual 9s"), "{frame}");
    screen.controller.states[0].up_generation = Some(1);
    assert!(!screen.controller.anything_under_way() && !screen.frame().contains("◉ running"), "gone once it's up");
}

#[tokio::test]
async fn durations_groups_fold_with_space_enter_or_a_click_on_their_title_and_stay_folded() {
    let mut screen = screen("durations-folds", json!({}));
    let durations = &mut screen.controller.durations;
    for seconds in [20.0, 21.0, 19.0, 40.0] {
        durations.add(Kind::Build, "orders", "Orders", seconds, true);
        durations.add(Kind::Build, "api", "Api", seconds / 2.0, true);
    }
    for seconds in [9.0, 8.0, 10.0, 9.0] {
        durations.add(Kind::Start, "orders", "Orders", seconds, true);
    }
    screen.press("D");
    let frame = screen.render(140, 30);
    assert!(frame.contains("▾ Builds (2)") && frame.contains("▾ Starts (1)"), "open, with a triangle: {frame}");
    assert!(frame.contains("API · Builds"), "the first item is picked, not a title: {frame}");

    screen.press("Space");
    screen.ui.now += Duration::from_secs(1);
    let frame = screen.render(140, 30);
    assert!(frame.contains("▸ Builds (2) ") && frame.contains("folded · ▲ 2 slower"), "{frame}");
    assert!(frame.contains("BUILDS · 2 items") && frame.contains("1 group folded"), "its title picked: {frame}");
    let table_has =
        |name: &str| frame.lines().any(|line| line.split('│').next().is_some_and(|table| table.contains(name)));
    assert!(!table_has(" Api "), "its rows are gone from the table: {frame}");
    insta::assert_snapshot!(screen.render(140, 30));

    screen.press("Enter");
    screen.ui.now += Duration::from_secs(1);
    assert!(screen.render(140, 30).contains("▾ Builds (2)"), "Enter on the title unfolds it");

    screen.click(Target::Item(3));
    screen.ui.now += Duration::from_secs(1);
    let frame = screen.render(140, 30);
    assert!(
        frame.contains("▸ Starts (1)") && frame.contains("STARTS · 1 item"),
        "a click on a title folds it: {frame}"
    );
    screen.press("D D");
    assert!(screen.render(140, 30).contains("▸ Starts (1)"), "still folded when the view opens again");
    screen.press("Enter");
    screen.press("Enter");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Durations { .. })), "Enter on a title never opens a map");
}

#[tokio::test]
async fn a_small_terminal_asks_for_room() {
    let mut screen = screen("snap-small", json!({}));
    insta::assert_snapshot!(screen.render(50, 10));
}

#[tokio::test]
async fn the_smallest_screen_still_fits() {
    let mut screen = screen("snap-minimum", json!({}));
    screen.running();
    insta::assert_snapshot!(screen.render(60, 15));
}

// ---------------------------------------------------------------- keys

#[tokio::test]
async fn gg_jumps_to_the_oldest_line_and_g_alone_does_nothing() {
    let mut screen = screen("keys-gg", json!({}));
    screen.running();
    screen.press("g");
    assert_eq!(screen.controller.states[0].scroll, 0);
    screen.press("g");
    assert_eq!(screen.controller.states[0].scroll, 3, "scrolled to the top");
    screen.press("G");
    assert_eq!(screen.controller.states[0].scroll, 0);
}

// ---------------------------------------------------------------- t (the theme picker)

fn saved_theme(screen: &Screen) -> Option<String> {
    screen.controller.config["theme"].as_str().map(str::to_string).filter(|id| id != "default")
}

#[tokio::test]
async fn the_theme_picker_previews_without_saving_and_enter_keeps_one() {
    let mut screen = screen("themes-keep", json!({}));
    screen.press("t");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Themes { .. })));
    assert_eq!(screen.ui.theme.id, "default", "it opens on the theme in use");
    screen.press("Down Down");
    let previewed = screen.ui.theme.id.clone();
    assert_ne!(previewed, "default", "moving applies the next theme at once");
    assert_eq!(saved_theme(&screen), None, "a preview isn't saved");
    insta::assert_snapshot!(screen.frame());
    screen.press("Enter");
    assert!(screen.ui.overlay.is_none());
    assert_eq!(saved_theme(&screen).as_deref(), Some(previewed.as_str()));
    assert!(screen.last_log().starts_with(&format!("Theme: {}", screen.ui.theme.name)), "{}", screen.last_log());
    assert!(screen.last_log().ends_with("(saved)"));
}

#[tokio::test]
async fn tab_keeps_a_theme_for_this_project_alone_and_enter_gives_it_back() {
    let mut screen = screen("themes-own", json!({ "theme": "nord" }));
    let settings = lazyrunner_core::config::ConfigFile::new(screen.temp.join("config.json"));
    screen.press("t d r a c Tab");
    assert!(screen.ui.overlay.is_none());
    assert_eq!(screen.ui.theme.id, "dracula");
    assert_eq!(saved_theme(&screen).as_deref(), Some("dracula"), "this project uses its own");
    assert_eq!(screen.controller.own_setting("theme"), Some(json!("dracula")));
    assert_eq!(settings.load(Some("another-project"))["theme"], "nord", "every other project keeps theirs");
    let name = screen.controller.project.name.clone();
    assert!(screen.last_log().contains(&format!("(saved for {name} in config.json")), "{}", screen.last_log());

    screen.press("t");
    let Some(Overlay::Themes { own, .. }) = &screen.ui.overlay else { panic!("the picker is open") };
    assert_eq!(own.as_deref(), Some("dracula"));
    assert!(screen.frame().contains("◆ project's own · Tab undoes"), "{}", screen.frame());
    screen.press("g r u v Enter");
    assert_eq!(screen.ui.theme.id, "gruvbox");
    assert_eq!(screen.controller.own_setting("theme"), None, "Enter keeps it for every project, this one too");
    assert_eq!(settings.load(Some("another-project"))["theme"], "gruvbox");
}

#[tokio::test]
async fn tab_on_the_projects_own_theme_undoes_it() {
    let mut screen = screen("themes-own-undo", json!({ "theme": "nord" }));
    screen.press("t d r a c Tab");
    assert!(screen.last_log().contains("in config.json, Tab on it again undoes it"), "{}", screen.last_log());
    screen.press("t Tab");
    assert!(screen.ui.overlay.is_none());
    assert_eq!(screen.controller.own_setting("theme"), None, "Tab on its own theme takes it out");
    assert_eq!(screen.ui.theme.id, "nord", "back to every project's");
    assert!(screen.last_log().contains("own theme undone in config.json"), "{}", screen.last_log());
}

#[tokio::test]
async fn themes_with_the_same_name_show_their_ids() {
    let mut screen = screen("themes-twins", json!({}));
    let mine = screen.temp.join("my-themes");
    std::fs::create_dir_all(&mine).unwrap();
    std::fs::write(mine.join("onedark.json"), r#"{ "name": "One Dark", "extends": "one-dark" }"#).unwrap();
    screen.ui.user_themes = Some(mine);
    screen.press("t o n e d");
    let frame = screen.frame();
    assert!(frame.contains("One Dark · one-dark") && frame.contains("One Dark · onedark"), "{frame}");
    screen.press("Esc t n o r d");
    let frame = screen.frame();
    assert!(frame.contains("Nord ") && !frame.contains("Nord ·"), "a name of its own stays as it is: {frame}");
}

#[tokio::test]
async fn the_picker_groups_dark_and_light_themes_and_a_light_one_waits_to_light_the_terminal() {
    let mut screen = screen("themes-groups", json!({}));
    screen.press("t");
    let found = super::theme_picker::matches(&screen.ui.themes, "");
    assert_eq!(screen.ui.themes[found[0]].id, "default");
    let light: Vec<bool> = found.iter().map(|&at| screen.ui.themes[at].light).collect();
    let first_light = light.iter().position(|&light| light).expect("there are light themes");
    assert!(first_light > 1 && light[first_light..].iter().all(|&light| light), "dark, then light: {light:?}");
    assert!(screen.frame().contains(" Dark ─"), "{}", screen.frame());

    screen.press("Up");
    assert!(screen.ui.theme.light, "up from Default wraps to the light end");
    assert!(screen.frame().contains(" Light ─"), "{}", screen.frame());
    assert!(super::theme_picker::holds_terminal(&screen.ui, false), "the terminal keeps its dark background a moment");
    assert!(!super::theme_picker::holds_terminal(&screen.ui, true), "light already: nothing to wait for");
    screen.ui.now += Duration::from_millis(400);
    assert!(!super::theme_picker::holds_terminal(&screen.ui, false), "then it follows");
}

#[tokio::test]
async fn your_own_themes_are_listed_apart_dark_then_light() {
    let mut screen = screen("themes-custom", json!({}));
    let mine = screen.temp.join("my-themes");
    std::fs::create_dir_all(&mine).unwrap();
    std::fs::write(mine.join("paper.json"), r#"{ "name": "Paper", "extends": "github-light" }"#).unwrap();
    std::fs::write(mine.join("midnight.json"), r#"{ "name": "Midnight", "extends": "nord" }"#).unwrap();
    screen.ui.user_themes = Some(mine);
    screen.press("t");
    let themes = &screen.ui.themes;
    let ids: Vec<&str> = super::theme_picker::matches(themes, "").iter().map(|&at| themes[at].id.as_str()).collect();
    assert_eq!(ids[ids.len() - 2..], ["midnight", "paper"], "{ids:?}");
    assert!(themes.iter().filter(|theme| theme.custom).count() == 2);

    screen.press("Up");
    assert_eq!(screen.ui.theme.id, "paper");
    let frame = screen.frame();
    assert!(frame.contains(" Custom dark ─") && frame.contains(" Custom light ─"), "{frame}");
}

#[tokio::test]
async fn keeping_a_theme_ripples_out_from_where_it_was_picked() {
    use super::theme_picker::{RIPPLE, Ripple, paint_ripple};
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use ratatui::style::{Color, Modifier};
    let mut screen = screen("themes-ripple", json!({}));
    screen.ui.motion.enabled = true;
    screen.press("t Down Down");
    assert!(screen.ui.theme_ripple.is_none(), "a preview doesn't ripple");
    screen.frame();
    let picked =
        screen.ui.hits.iter().find(|hit| hit.target == Target::Item(2)).map(|hit| (hit.x + hit.width / 2, hit.y));
    screen.press("Enter");
    let ripple = screen.ui.theme_ripple.expect("keeping one does");
    assert!(picked.is_some() && ripple.from == picked, "from the picked theme's row: {:?}", ripple.from);

    screen.ui.theme_ripple = Some(Ripple { started: ripple.started, from: Some((0, 0)) });
    let area = Rect::new(0, 0, 60, 10);
    let mut buf = Buffer::empty(area);
    screen.ui.now = ripple.started + RIPPLE / 4;
    paint_ripple(&mut buf, area, &mut screen.ui);
    assert!(buf[(59, 9)].modifier.contains(Modifier::DIM), "the wave isn't there yet");
    assert!(!buf[(0, 0)].modifier.contains(Modifier::DIM), "where it started, the new theme");
    assert!(buf.content.iter().any(|cell| cell.bg != Color::Reset), "its ring in the theme's colours");
    assert!(buf.content.iter().any(|cell| ["✦", "✧", "⋆", "·"].contains(&cell.symbol())), "sparkles on it");
    screen.ui.now = ripple.started + RIPPLE;
    paint_ripple(&mut buf, area, &mut screen.ui);
    assert!(screen.ui.theme_ripple.is_none(), "it ends by itself");

    let mut still = self::screen("themes-ripple-still", json!({ "reducedMotion": true }));
    still.ui.motion.enabled = true;
    still.frame();
    still.press("t Down Down Enter");
    assert!(still.ui.theme_ripple.is_none(), "none with reduced motion");
}

#[tokio::test]
async fn esc_puts_back_the_theme_the_picker_opened_with() {
    let mut screen = screen("themes-undo", json!({ "theme": "nord" }));
    screen.press("t Down Down Esc");
    assert_eq!(screen.ui.theme.id, "nord");
    assert_eq!(saved_theme(&screen).as_deref(), Some("nord"));
    assert!(screen.ui.overlay.is_none());
}

#[tokio::test]
async fn typing_filters_the_themes_and_previews_the_first_match() {
    let mut screen = screen("themes-filter", json!({}));
    screen.press("t d r a c");
    assert_eq!(screen.ui.theme.id, "dracula");
    screen.press("Enter");
    assert_eq!(saved_theme(&screen).as_deref(), Some("dracula"));
}

#[tokio::test]
async fn with_nothing_matching_enter_keeps_the_theme_it_opened_with() {
    let mut screen = screen("themes-none", json!({}));
    screen.press("t Down z z z z z");
    assert!(screen.frame().contains("no matching theme"));
    screen.press("Enter");
    assert_eq!(screen.ui.theme.id, "default");
    assert_eq!(saved_theme(&screen), None);
}

#[tokio::test]
async fn ctrl_c_quits_from_anywhere() {
    let mut screen = screen("keys-quit", json!({}));
    screen.press(",");
    keys::press(&mut screen.ui, &mut screen.controller, KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert_eq!(screen.ui.exit, Some(Exit::Quit));
}

#[tokio::test]
async fn opening_the_focused_api_opens_its_swagger() {
    let mut screen = screen("keys-open", json!({}));
    screen.press("w");
    assert_eq!(screen.last_log(), "Opened http://localhost:47201/swagger");
}

#[test]
fn key_names_match_the_action_list() {
    assert_eq!(keys::key_name(&key(KeyCode::Char(' '))), "Space");
    assert_eq!(keys::key_name(&KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL)), "Ctrl+L");
    assert_eq!(keys::key_name(&KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT)), "Shift+Tab");
    assert_eq!(keys::key_name(&key(KeyCode::Up)), "UpArrow");
}

#[tokio::test]
async fn a_start_that_builds_says_it_checks_the_sources_first() {
    let mut screen = screen("keys-busy", json!({}));
    screen.press("U");
    assert_eq!(screen.ui.busy, Some("Checking for source changes…"));
    assert!(screen.ui.deferred.is_some(), "the start waits for the frame that says so");
    assert!(screen.frame().contains("Checking for source changes…"));
    screen.ui.deferred = None; // not building the sample here
}

#[tokio::test]
async fn the_palette_selection_wraps_around_its_commands() {
    let mut screen = screen("keys-palette-end", json!({}));
    screen.press(": z o o m Up");
    let index = |screen: &Screen| match screen.ui.overlay {
        Some(Overlay::Palette { index, .. }) => index,
        _ => panic!("the palette is open"),
    };
    let count = super::actions::palette(&screen.ui, &screen.controller, "zoom").len();
    assert!(count > 1, "zoom finds more than one command");
    assert_eq!(index(&screen), count - 1, "up from the first: the last");
    screen.press("Down");
    assert_eq!(index(&screen), 0, "down from the last: the first");
}

#[tokio::test]
async fn altgr_characters_can_be_typed() {
    let mut screen = screen("keys-altgr", json!({}));
    screen.press("/");
    let altgr = KeyEvent::new(KeyCode::Char('@'), KeyModifiers::CONTROL | KeyModifiers::ALT);
    keys::press(&mut screen.ui, &mut screen.controller, altgr);
    assert_eq!(screen.ui.search.as_ref().unwrap().query, "@");
}

#[tokio::test]
async fn a_match_lands_in_the_middle_even_when_lines_wrap() {
    let mut screen = screen("keys-search-wrap", json!({}));
    let at = screen.ui.now - Duration::from_secs(5);
    let state = &mut screen.controller.states[0];
    state.output.push("needle", at);
    for n in 0..30 {
        state.output.push(&format!("{n:02} {}", "long line ".repeat(8)), at);
    }
    screen.frame(); // the columns' widths and the body's height
    screen.press("/ n e e d l e Enter");
    let frame = screen.frame();
    assert!(frame.lines().any(|line| line.starts_with("needle")), "the match is on screen:\n{frame}");
}

// ---------------------------------------------------------------- y (copy)

impl Screen {
    /// Lines in the first column (Orders), as an app printed them.
    fn output(&mut self, lines: &[&str]) {
        let at = self.ui.now - Duration::from_secs(5);
        for line in lines {
            self.controller.states[0].output.push(line, at);
        }
    }
}

const ERROR_ENTRY: [&str; 6] = [
    "info: Microsoft.Hosting.Lifetime[0]",
    "fail: Shop.Orders.OrdersController[0]",
    "      An unhandled exception has occurred while executing the request.",
    "      System.NullReferenceException: Object reference not set to an instance of an object.",
    "         at Shop.Orders.OrdersController.Get() in C:\\src\\Orders\\OrdersController.cs:line 12",
    "info: Microsoft.AspNetCore.Hosting.Diagnostics[2]",
];

#[tokio::test]
async fn y_copies_the_last_error_with_its_stack_trace() {
    let mut screen = screen("copy-error", json!({}));
    screen.output(&ERROR_ENTRY);
    screen.press("y y");
    assert_eq!(copied(), [ERROR_ENTRY[1..5].join(NEWLINE)]);
    assert_eq!(screen.last_log(), "Copied the last error from Orders (4 lines) to the clipboard");
}

#[tokio::test]
async fn y_asks_what_and_copies_every_error_and_warning_once() {
    let mut screen = screen("copy-all", json!({}));
    screen.output(&[
        "warn: Shop.Cache[0]",
        "      the cache is cold",
        "fail: Shop.Orders[0]",
        "      boom",
        "info: Shop.Orders[0]",
        "fail: Shop.Orders[0]",
        "      boom",
        "src/app.ts(3,1): error TS2322: Type 'string' is not assignable to type 'number'.",
    ]);
    screen.press("y");
    insta::assert_snapshot!(screen.frame());
    screen.press("e");
    let errors = [
        "fail: Shop.Orders[0]",
        "      boom",
        "",
        "src/app.ts(3,1): error TS2322: Type 'string' is not assignable to type 'number'.",
    ];
    assert_eq!(copied(), [errors.join(NEWLINE)], "the repeated one once, at its last place");
    assert_eq!(screen.last_log(), "Copied every error from Orders (2 entries, 3 lines) to the clipboard");
    screen.press("y w");
    assert_eq!(copied()[1], ["warn: Shop.Cache[0]", "      the cache is cold"].join(NEWLINE));
    screen.press("y a");
    assert!(copied()[2].starts_with("warn: Shop.Cache[0]") && copied()[2].ends_with("type 'number'."), "in order");
    screen.press("y o");
    assert_eq!(screen.last_log(), "Copied all of its output from Orders (8 lines) to the clipboard");
}

#[tokio::test]
async fn y_copies_the_search_match_with_its_indented_lines() {
    let mut screen = screen("copy-search", json!({}));
    screen.output(&ERROR_ENTRY);
    screen.press("/ N u l l R e f Enter y s");
    assert_eq!(copied(), [ERROR_ENTRY[3..5].join(NEWLINE)], "the match and the stack frame below it");
    assert_eq!(screen.last_log(), "Copied the search match from Orders (2 lines) to the clipboard");
}

#[tokio::test]
async fn y_copies_a_failed_builds_errors_with_their_full_paths() {
    let mut screen = screen("copy-build", json!({}));
    screen.output(&[
        "──── ⚙ 10:00:00 · dotnet build Orders.csproj ────",
        "OrdersController.cs(3,1): error CS1002: ; expected",
    ]);
    let at = screen.ui.now;
    screen.controller.states[0].output.push_hued("✗ build failed after 3s", Some(Hue::Red), at);
    let full = "C:\\src\\Orders\\OrdersController.cs(3,1): error CS1002: ; expected [C:\\src\\Orders\\Orders.csproj]";
    screen.controller.failed_build_errors.insert("orders".into(), vec![full.into()]);
    screen.press("y y");
    assert_eq!(copied(), [full]);
    assert_eq!(screen.last_log(), "Copied the last error from Orders (1 line) to the clipboard");
}

#[tokio::test]
async fn y_says_when_there_is_nothing_to_copy_or_the_clipboard_refuses() {
    let mut screen = screen("copy-nothing", json!({}));
    screen.output(&["info: Now listening on: http://localhost:47201"]);
    screen.press("y y");
    assert!(copied().is_empty());
    assert_eq!(screen.last_log(), "Nothing to copy: no error in Orders's output (/ finds a line to copy).");
    screen.press("y s");
    assert_eq!(screen.last_log(), "Nothing to copy: no search match in Orders (/ finds one).");
    screen.output(&ERROR_ENTRY);
    screen.ui.clipboard = |_| Err("the clipboard is busy".into());
    screen.press("y y");
    assert_eq!(screen.last_log(), "Couldn't copy to the clipboard: the clipboard is busy");
}

#[tokio::test]
async fn y_in_the_database_picker_copies_the_line_as_it_is_in_secrets_json() {
    let mut screen = screen("copy-picker", json!({}));
    let path = screen.temp.join("secrets.json");
    let secrets = "{\n  //\"DefaultConnection\": \"Server=dev-sql;Database=Shop;User Id=x;Password=p\",\n  \"DefaultConnection\": \"Server=localhost;Database=ShopLocal;Trusted_Connection=True\"\n}\n";
    std::fs::write(&path, secrets).unwrap();
    let groups = lazyrunner_core::run::secrets::groups(secrets);
    let picker = Picker {
        path: path.clone(),
        groups,
        group: 0,
        index: 0,
        top: 0,
        filter: String::new(),
        filtering: false,
        new_name: None,
    };
    screen.ui.picker = Some(picker);
    screen.press("y");
    assert_eq!(copied(), ["//\"DefaultConnection\": \"Server=dev-sql;Database=Shop;User Id=x;Password=p\","]);
    assert_eq!(
        screen.last_log(),
        "Copied the Shop @ dev-sql row from secrets.json (password included) to the clipboard"
    );
    assert!(screen.ui.picker.is_some(), "the picker stays open");
    std::fs::write(&path, "{\n}\n").unwrap();
    screen.press("y");
    assert_eq!(copied().len(), 1, "nothing copied from a file that changed");
    assert_eq!(screen.last_log(), "secrets.json changed since the picker opened - press d again to copy that row.");
}

// ---------------------------------------------------------------- installing packages

#[tokio::test]
async fn i_asks_npm_ci_or_npm_install_and_the_menu_and_palette_have_both() {
    let mut screen = screen("snap-install", json!({}));
    screen.press("l l i");
    insta::assert_snapshot!(screen.frame());
    screen.press("j");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Install { index: 1 })));
    screen.press("Esc x");
    let menu = screen.render(140, 50);
    assert!(menu.contains("npm ci") && menu.contains("npm install"), "{menu}");
    screen.press("Esc :");
    for key in "install".chars() {
        screen.press(&key.to_string());
    }
    let palette = screen.frame();
    assert!(palette.contains(" i   n ") && palette.contains(" i   c "), "the keys as keycaps: {palette}");
}

// ---------------------------------------------------------------- Nerd Font icons

#[tokio::test]
async fn nerd_icons_are_on_by_default_and_swap_the_symbols_and_the_apps_icons() {
    assert!(Toggle::NerdIcons.default_on());
    let mut screen = screen("nerd", json!({}));
    let plain = screen.frame();
    assert!(plain.contains("⎇ main") && plain.contains("■ Billing") && plain.contains("◆ Orders"), "{plain}");
    screen.press(", i Esc");
    assert!(screen.controller.setting(Toggle::NerdIcons));
    let nerd = screen.frame();
    assert!(nerd.contains("\u{e725} main"), "the branch: {nerd}");
    assert!(nerd.contains("\u{e77f} Billing"), ".NET");
    assert!(nerd.contains("\u{e77f} Orders"), "its own icon ◆ is the plain one");
    assert!(nerd.contains("\u{e718} Shop"), "Node.js: no framework in its package.json");
}

#[tokio::test]
async fn nerd_icons_mark_the_states_the_chips_and_the_boxes() {
    let mut screen = screen("nerd-chrome", json!({ "nerdIcons": true }));
    let frame = screen.frame();
    assert!(frame.contains("\u{f04d} stopped"), "an app stopped, and all of them: {frame}");
    screen.press(":");
    assert!(screen.frame().contains("\u{f120} Commands"), "{}", screen.frame());
    screen.press("Esc ,");
    assert!(screen.frame().contains("\u{f013} Settings (saved)"), "{}", screen.frame());
    screen.press("Esc t");
    let themes = screen.frame();
    assert!(themes.contains("\u{f1fc} Themes") && themes.contains("\u{f186} Dark"), "{themes}");
    screen.press("Esc , i Esc");
    let plain = screen.frame();
    assert!(plain.contains("○ stopped") && !plain.contains('\u{f04d}'), "{plain}");
}

#[tokio::test]
async fn an_apps_nerd_icon_from_its_profile_wins_over_its_kinds() {
    let mut screen = screen("nerd-own", json!({ "nerdIcons": true }));
    let mut apps = screen.controller.apps.clone();
    apps[0].nerd_icon = Some("\u{f0ac}".into());
    screen.controller.apps = apps;
    let name = screen.controller.apps[0].name.clone();
    assert!(screen.frame().contains(&format!("\u{f0ac} {name}")));
}

// ---------------------------------------------------------------- reload window

#[tokio::test]
async fn ctrl_r_reads_the_settings_again_and_plays_its_show() {
    let mut screen = screen("reload", json!({}));
    let file = screen.temp.join("config.json");
    std::fs::write(&file, r#"{ "layout": "columns", "theme": "catppuccin-mocha" }"#).unwrap(); // a hand edit
    screen.press("Ctrl+R");
    assert_eq!(screen.ui.theme.id, "catppuccin-mocha", "the edited theme");
    assert!(screen.ui.reset_terminal, "the loop sets the terminal up again");
    assert!(screen.ui.is_animating(&screen.controller));
    screen.ui.now += Duration::from_millis(400); // the stage: the logo, the bar
    let stage = screen.frame();
    assert!(
        stage.contains("▀▀▀ ▀ ▀ ▀▀▀") && stage.contains("\u{f021} reloading"),
        "Nerd Font icons by default: {stage}"
    );
    screen.ui.now += Duration::from_secs(2);
    let after = screen.frame();
    assert!(screen.ui.reload.is_none() && after.contains("Orders"), "the show is over: {after}");
    assert!(screen.last_log().starts_with("↻ Window reloaded"));
}

#[tokio::test]
async fn with_reduced_motion_ctrl_r_reloads_without_a_show() {
    let mut screen = screen("reload-still", json!({ "reducedMotion": true }));
    screen.press("Ctrl+R");
    assert!(screen.ui.reload.is_none());
    assert!(screen.last_log().starts_with("↻ Window reloaded"));
}

// ---------------------------------------------------------------- the migrations view

#[tokio::test]
async fn the_migrations_view_shows_what_is_applied_and_asks_before_it_moves() {
    use lazyrunner_core::run::migrations::{Context, Migration, Status as Ef};
    let mut screen = screen("snap-migrations", json!({}));
    let migration = |id: &str, applied| Migration { id: id.into(), name: id[15..].into(), applied: Some(applied) };
    let mut shop =
        Context::new("orders", "ShopDbContext", "/work/sample/Data.csproj".into(), "/nowhere/Orders.csproj".into());
    shop.items = vec![
        migration("20260101000000_Init", true),
        migration("20260201000000_Orders", true),
        migration("20260301000000_Invoices", false),
    ];
    shop.status = Ef::Ok;
    // Checked today: an earlier day's check would show the day too.
    let today = jiff::ZonedDateTime::now().date().at(9, 41, 7, 0);
    (shop.checked_at, shop.db) = (today.to_zoned_datetime(jiff::tz::TimeZone::system()).ok(), "ShopLocal".into());
    screen.controller.contexts = Some(vec![shop]);
    let setup = lazyrunner_core::profile::Migrations { project: None, contexts: vec!["ShopDbContext".into()] };
    screen.controller.apps[0].migrations = Some(setup);
    screen.ui.overlay = Some(Overlay::Migrations { index: 0, picking: None });
    insta::assert_snapshot!(screen.frame());
    screen.press("l k k m");
    let frame = screen.frame();
    assert!(frame.contains("Revert 1 migration of ShopDbContext on ShopLocal @ localhost, back to Init?"), "{frame}");
    assert!(frame.contains("Their Down() runs"));
    screen.press("n");
    screen.frame();
    assert!(matches!(screen.ui.overlay, Some(Overlay::Migrations { picking: Some(0), .. })), "back to the view");
    screen.press("u y");
    screen.frame();
    assert!(matches!(screen.ui.overlay, Some(Overlay::Migrations { .. })));
    assert_eq!(screen.last_log(), "✗ Migrations: Orders has no build yet - b builds it, then r here");
}

/// The sample's Orders with a ShopDbContext of these migrations (`20260101000000_Init` and so on), checked on
/// ShopLocal, in the migrations view.
fn with_shop(screen: &mut Screen, items: &[(&str, bool)]) {
    use lazyrunner_core::run::migrations::{Context, Migration, Status as Ef};
    let mut shop =
        Context::new("orders", "ShopDbContext", "/work/sample/Data.csproj".into(), "/nowhere/Orders.csproj".into());
    let migration =
        |(id, applied): &(&str, bool)| Migration { id: id.to_string(), name: id[15..].into(), applied: Some(*applied) };
    shop.items = items.iter().map(migration).collect();
    (shop.status, shop.checked_at, shop.db) = (Ef::Ok, Some(jiff::ZonedDateTime::now()), "ShopLocal".into());
    screen.controller.contexts = Some(vec![shop]);
    let setup = lazyrunner_core::profile::Migrations { project: None, contexts: vec!["ShopDbContext".into()] };
    screen.controller.apps[0].migrations = Some(setup);
    screen.ui.overlay = Some(Overlay::Migrations { index: 0, picking: None });
}

/// The line of `frame` that holds `text`.
fn line_with(frame: &str, text: &str) -> String {
    frame.lines().find(|line| line.contains(text)).unwrap_or_else(|| panic!("{text} in {frame}")).to_string()
}

#[tokio::test]
async fn choosing_a_target_lights_the_path_to_it_and_marks_what_reverting_may_lose() {
    let mut screen = screen("migrations-ghost", json!({ "reducedMotion": true }));
    let items =
        [("20260101000000_Init", true), ("20260201000000_AddRefunds", true), ("20260301000000_Invoices", false)];
    with_shop(&mut screen, &items);
    assert!(line_with(&screen.frame(), "AddRefunds").contains("AddRefunds  ◂ database is here · ShopLocal"));
    screen.press("l");
    assert!(line_with(&screen.frame(), "Invoices").contains("Invoices  ◂ applies 1"), "{}", screen.frame());
    screen.press("k k");
    let frame = screen.frame();
    assert!(line_with(&frame, "AddRefunds").contains("⚠ AddRefunds"), "{frame}");
    assert!(line_with(&frame, "Init").contains("Init  ◂ reverts 1 - may lose data"), "{frame}");
    screen.press("m");
    assert!(screen.frame().contains("Likely to lose data: AddRefunds"), "{}", screen.frame());
}

#[tokio::test]
async fn a_run_moves_the_bead_a_node_a_hop_and_says_where_it_failed() {
    use lazyrunner_core::run::migrations::{Run, Status as Ef};
    let mut screen = screen("migrations-run", json!({}));
    let items = [
        ("20260101000000_Init", true),
        ("20260201000000_Orders", true),
        ("20260301000000_Invoices", false),
        ("20260401000000_Refunds", false),
    ];
    with_shop(&mut screen, &items);
    let now = screen.ui.now;
    let mut run = Run {
        from: Some("20260201000000_Orders".into()),
        back: false,
        planned: vec!["20260301000000_Invoices".into(), "20260401000000_Refunds".into()],
        began: vec![now - Duration::from_secs(3), now - Duration::from_secs(2)],
        ended: None,
    };
    let set = |screen: &mut Screen, run: &Run, status| {
        if let Some(shop) = screen.controller.contexts.as_mut().and_then(|all| all.first_mut()) {
            (shop.run, shop.status) = (Some(run.clone()), status);
        }
    };
    set(&mut screen, &run, Ef::Migrating);
    let frame = screen.frame();
    let invoices = line_with(&frame, "Invoices");
    assert!(invoices.contains('●') && invoices.contains("Invoices  ◂ applying Refunds…"), "{frame}");
    assert!(line_with(&frame, "  Refunds").contains('○'), "not there yet: {frame}");
    assert!(frame.contains("▰▱ 1/2"), "the list's bar: {frame}");
    run.ended = Some((now - Duration::from_secs(1), Some("Invalid column name 'Total'.".into())));
    set(&mut screen, &run, Ef::Ok);
    let frame = screen.frame();
    let refunds = line_with(&frame, "  Refunds");
    assert!(refunds.contains("✗ Invalid column name 'Total'.") && refunds.contains('⠅'), "cracked: {frame}");
}

#[tokio::test]
async fn an_unreadable_history_is_drawn_dashed_and_pending_ones_show_beside_the_database() {
    let mut screen = screen("migrations-unknown", json!({}));
    with_shop(&mut screen, &[("20260101000000_Init", true), ("20260301000000_Invoices", false)]);
    screen.ui.overlay = None;
    assert!(
        line_with(&screen.frame(), "ShopLocal @ localhost").contains("ShopLocal @ localhost ○ 1"),
        "{}",
        screen.frame()
    );
    if let Some(shop) = screen.controller.contexts.as_mut().and_then(|all| all.first_mut()) {
        shop.items.iter_mut().for_each(|migration| migration.applied = None);
    }
    screen.ui.overlay = Some(Overlay::Migrations { index: 0, picking: None });
    let frame = screen.frame();
    assert!(line_with(&frame, "  Init").contains("⠅ ◌"), "{frame}");
    assert!(!frame.contains("database is here") && !frame.contains("○ 1"), "no bead, nothing known pending: {frame}");
}

// ---------------------------------------------------------------- the requests view

#[tokio::test]
async fn y_copies_a_request_as_curl_powershell_and_more_and_p_sends_a_get_again() {
    let mut screen = screen("requests-copy-as", json!({}));
    with_requests(&mut screen);
    screen.press("H / o r d e r s Enter j y");
    assert!(screen.frame().contains("Copy POST /api/orders as"), "{}", screen.frame());
    screen.press("c");
    assert_eq!(copied().last().map(String::as_str), Some("curl -X POST 'http://localhost:47201/api/orders'"));
    assert!(!screen.frame().contains("Copy POST"), "the box closes");
    screen.press("y p");
    assert_eq!(
        copied().last().map(String::as_str),
        Some("Invoke-WebRequest -Uri 'http://localhost:47201/api/orders' -Method POST")
    );
    screen.press(".");
    assert!(screen.last_log().contains("a POST changes data"), "{}", screen.last_log());
    screen.press("k .");
    assert!(screen.last_log().contains("Orders isn't running"), "{}", screen.last_log());
    screen.press("y Esc");
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Requests(view)) if view.copying.is_none()));
}

#[test]
fn a_request_becomes_a_command_for_each_shell() {
    use super::requests::{CopyAs, command};
    let url = "http://localhost:47201/api/orders?q=it's";
    assert_eq!(command(CopyAs::Curl, "GET", url, ""), "curl 'http://localhost:47201/api/orders?q=it'\\''s'");
    assert_eq!(command(CopyAs::CurlExe, "HEAD", url, ""), "curl.exe -I \"http://localhost:47201/api/orders?q=it's\"");
    assert_eq!(
        command(CopyAs::PowerShell, "GET", url, ""),
        "Invoke-WebRequest -Uri 'http://localhost:47201/api/orders?q=it''s'"
    );
    assert_eq!(
        command(CopyAs::Curl, "POST", "http://h/x", "application/json"),
        "curl -X POST 'http://h/x' -H 'Content-Type: application/json' --data-raw ''"
    );
    assert_eq!(
        command(CopyAs::Http, "PUT", "http://h/x", "text/plain"),
        "PUT http://h/x\nContent-Type: text/plain\n\n"
    );
    assert_eq!(command(CopyAs::Fetch, "GET", "http://h/x", ""), "await fetch('http://h/x');");
    assert_eq!(
        command(CopyAs::Fetch, "POST", "http://h/x", "application/json"),
        "await fetch('http://h/x', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '' });"
    );
    assert_eq!(command(CopyAs::Url, "GET", "http://h/x", ""), "http://h/x");
}

/// Requests the sample's .NET apps served, by hand.
fn with_requests(screen: &mut Screen) {
    use lazyrunner_core::run::requests::Finished;
    let at = jiff::civil::date(2026, 10, 22).at(9, 41, 7, 0).to_zoned_datetime(jiff::tz::TimeZone::system()).unwrap();
    for (app, method, path, status, ms) in [
        ("orders", "GET", "/api/orders/42", 200, 12.4),
        ("orders", "POST", "/api/orders", 201, 48.0),
        ("billing", "GET", "/api/invoices/7", 500, 1530.0),
        ("orders", "GET", "/api/orders/43", 200, 9.6),
    ] {
        let (method, path) = (method.to_string(), path.to_string());
        let (length, content) = ("512".into(), "application/json".into());
        let request = Finished { method, path, status, ms: Some(ms), length, content, ..Finished::default() };
        screen.controller.requests.add(app, request, at.clone());
    }
}

/// The failed request with what it logged meanwhile: a query, the exception; another request ran beside it.
fn with_logged_request(screen: &mut Screen) {
    use lazyrunner_core::run::requests::Finished;
    let at = jiff::civil::date(2026, 10, 22).at(9, 41, 7, 0).to_zoned_datetime(jiff::tz::TimeZone::system()).unwrap();
    let now = screen.ui.now;
    let app = screen.controller.states.iter_mut().find(|state| state.key == "billing").expect("the Billing app");
    let from = app.output.total() + 1;
    for (line, hue) in [
        ("info: Microsoft.EntityFrameworkCore.Database.Command[20101]", Hue::Gray),
        ("      Executed DbCommand (1,204ms) [Parameters=[@p0='7'], CommandType='Text']", Hue::Gray),
        ("fail: Microsoft.AspNetCore.Diagnostics.DeveloperExceptionPageMiddleware[1]", Hue::Red),
        ("      System.InvalidOperationException: Invoice 7 has no currency.", Hue::Red),
    ] {
        app.output.push_hued(line, Some(hue), now);
    }
    let db = lazyrunner_core::run::requests::db_summary(
        app.output.numbered(from, app.output.total()).map(|line| line.text.as_str()),
    );
    let request = Finished {
        method: "POST".into(),
        path: "/api/invoices/7/send".into(),
        status: 500,
        ms: Some(1530.0),
        proto: "HTTP/2".into(),
        sent_content: "application/json".into(),
        sent_length: "86".into(),
        logs: Some((from, app.output.total())),
        mixed: true,
        db,
        ..Finished::default()
    };
    screen.controller.requests.add("billing", request, at);
}

#[tokio::test]
async fn a_request_that_runs_one_query_over_and_over_is_marked_n_plus_one() {
    use lazyrunner_core::run::requests::{Finished, db_summary};
    let mut screen = screen("requests-n-plus-one", json!({}));
    with_requests(&mut screen);
    let now = screen.ui.now;
    let app = screen.controller.states.iter_mut().find(|state| state.key == "orders").expect("Orders");
    let from = app.output.total() + 1;
    for id in 1..=12 {
        app.output.push("info: Microsoft.EntityFrameworkCore.Database.Command[20101]", now);
        app.output
            .push(&format!("      Executed DbCommand (2ms) [Parameters=[@__id_0='{id}'], CommandType='Text']"), now);
        app.output.push("      SELECT [l].[Id] FROM [Lines] AS [l] WHERE [l].[OrderId] = @__id_0", now);
    }
    let db = db_summary(app.output.numbered(from, app.output.total()).map(|line| line.text.as_str()));
    let request = Finished {
        method: "GET".into(),
        path: "/api/orders/7/lines".into(),
        status: 200,
        ms: Some(90.0),
        logs: Some((from, app.output.total())),
        db,
        ..Finished::default()
    };
    screen.controller.requests.add("orders", request, jiff::ZonedDateTime::now());
    screen.press("H");
    assert!(screen.render(160, 30).contains("/api/orders/7/lines  N+1"), "{}", screen.render(160, 30));
    screen.press("Enter");
    let frame = screen.render(160, 30);
    assert!(frame.contains("N+1? The same query ran 12 times (24 ms)"), "{frame}");
    let rows = agent(&mut screen, "request", json!({ "id": 5 }), None);
    assert_eq!(rows["result"]["database"]["repeated"]["count"], 12, "{rows}");
    let listed = agent(&mut screen, "requests", json!({ "limit": 1 }), None);
    assert_eq!(listed["result"]["requests"][0]["n_plus_one"], 12, "{listed}");
}

#[tokio::test]
async fn the_requests_view_lists_the_newest_first_and_sums_up_endpoints() {
    let mut screen = screen("snap-requests", json!({}));
    with_requests(&mut screen);
    screen.press("H");
    insta::assert_snapshot!(screen.frame());
    screen.press("Tab");
    let frame = screen.frame();
    let line = frame.lines().find(|line| line.contains("/api/orders/{id}")).expect("the endpoint");
    assert!(line.contains("      2      0"), "two requests, no errors: {line}");
}

#[tokio::test]
async fn a_requests_details_show_what_it_logged_its_queries_and_what_it_sent() {
    let mut screen = screen("requests-details", json!({}));
    with_requests(&mut screen);
    with_logged_request(&mut screen);
    screen.press("H");
    assert!(!screen.render(160, 30).contains("Log  4 lines"), "the details stay closed until asked for");
    screen.press("Enter");
    let frame = screen.render(160, 44);
    assert!(frame.contains("500 Internal Server Error · 1530 ms"), "{frame}");
    assert!(frame.contains("Billing · 09:41:07 · HTTP/2"), "{frame}");
    assert!(frame.contains("sent      application/json · 86 bytes"), "{frame}");
    assert!(frame.contains("Log  4 lines · 2 errors"), "{frame}");
    assert!(frame.contains("DB 1 commands · 1204 ms · 79% of its time"), "{frame}");
    assert!(frame.contains("Possibly mixed"), "{frame}");
    assert!(frame.contains("  System.InvalidOperationException: Invoice 7"), "{frame}");
    let timeline = [
        "Timeline  1204 ms in the database · 0 ms in calls · 326 ms in the app",
        "in the app",
        "1204 ms",
        "✗ at 1530 ms",
    ];
    for said in timeline {
        assert!(frame.contains(said), "#38's timeline - {said}: {frame}");
    }
    let request = agent(&mut screen, "request", json!({ "id": 5, "baseline": 3 }), None);
    assert_eq!(request["result"]["waterfall"]["spans"][0]["kind"], "db", "{request}");
    assert_eq!(request["result"]["waterfall"]["in_the_app_ms"], 326.0, "{request}");
    assert_eq!(request["result"]["compare"]["rows"][0]["differs"], false, "both 500s: {request}");
    screen.press("m j");
    let frame = screen.render(160, 44);
    assert!(frame.contains("★09:41:07") && frame.contains("★ Against #5"), "m marks a baseline: {frame}");
    assert!(frame.contains("rows differ · -1520 ms · DB commands 1 → 0"), "{frame}");
    screen.press("k m j");
    assert!(!screen.render(160, 44).contains("★ Against"), "m again unmarks it");
    screen.press("k j");
    assert!(screen.render(160, 30).contains("Its log lines aren't known"), "a request without a start line");
    screen.press("Esc");
    assert!(!screen.render(160, 30).contains("Its log lines aren't known"), "Esc closes the details");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))), "and only the details");
}

/// #97: in a request's details `]` `[` pick a bar - its log line lit - and `Enter` jumps to it; `u` edits the URL
/// before it's sent again; a request still running shows at the top with its timeline so far.
#[tokio::test]
async fn a_requests_bars_lead_to_their_lines_and_a_running_one_shows_as_it_runs() {
    let mut screen = screen("request-bars", json!({}));
    with_requests(&mut screen);
    with_logged_request(&mut screen);
    screen.press("H Enter");
    screen.render(160, 44);
    screen.press("]");
    let view = |screen: &Screen| match &screen.ui.overlay {
        Some(Overlay::Requests(view)) => (view.bar, view.url_edit.clone()),
        _ => (None, None),
    };
    assert_eq!(view(&screen).0, Some(0), "] picks the first bar");
    screen.render(160, 44);
    screen.press("u");
    assert!(screen.render(160, 44).contains("↻ POST /api/invoices/7/send"), "{}", screen.render(160, 44));
    screen.press("? x Esc");
    assert_eq!(view(&screen), (Some(0), None), "Esc cancels the edit, the bar stays picked");
    screen.press("Enter");
    let billing = screen.controller.apps.iter().position(|app| app.key == "billing").unwrap();
    assert!(screen.ui.overlay.is_none() && screen.ui.focus == billing, "Enter: the bar's line in its column");

    let app = screen.controller.apps[billing].clone();
    let now = screen.ui.now;
    let state = &mut screen.controller.states[billing];
    state.receive(&app, "info: Microsoft.AspNetCore.Hosting.Diagnostics[1]", now);
    state.receive(&app, "      Request starting HTTP/1.1 GET http://localhost:47202/api/slow - - -", now);
    screen.press("H");
    let frame = screen.render(160, 44);
    assert!(frame.contains("⋯ Billing GET /api/slow running"), "the running request: {frame}");
}

#[tokio::test]
async fn an_endpoints_details_show_its_times_statuses_and_slowest_and_failing_requests() {
    let mut screen = screen("endpoint-details", json!({}));
    with_requests(&mut screen);
    screen.press("H Tab j j Space");
    let frame = screen.render(160, 30);
    assert!(frame.contains("Orders · 2 requests · 0 errors (0%)"), "{frame}");
    assert!(frame.contains("statuses  200 ×2"), "{frame}");
    assert!(frame.contains("     12 ms  09:41:07  /api/orders/42"), "the slowest first: {frame}");
    screen.press("g");
    assert!(screen.render(160, 30).contains("Latest failing"), "{}", screen.render(160, 30));
}

#[tokio::test]
async fn l_on_an_endpoint_lists_its_requests_and_h_goes_back_to_its_row() {
    let mut screen = screen("endpoint-requests", json!({}));
    with_requests(&mut screen);
    screen.press("H Tab j j");
    assert!(screen.frame().contains("l its requests"), "{}", screen.frame());
    screen.press("l");
    let frame = screen.frame();
    assert!(frame.contains("[GET /api/orders/{id} · Orders]"), "{frame}");
    assert!(frame.contains("2 shown") && frame.contains("h endpoints"), "{frame}");
    assert!(frame.contains("/api/orders/42") && !frame.contains("/api/invoices/7"), "{frame}");
    screen.press("h");
    let Some(Overlay::Requests(view)) = &screen.ui.overlay else { panic!("still the requests view") };
    assert_eq!((view.tab, view.index, view.endpoint.is_none()), (super::requests::Tab::Endpoints, 2, true));
    screen.press("l Enter Esc");
    assert!(
        matches!(&screen.ui.overlay, Some(Overlay::Requests(view)) if view.endpoint.is_some()),
        "Esc closes the details first"
    );
    screen.press("Esc");
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Requests(view)) if view.endpoint.is_none()), "then goes back");
    let orders = agent(&mut screen, "requests", json!({ "endpoint": "/API/orders/{id}", "method": "get" }), None);
    assert_eq!(orders["result"]["matching"], 2, "{orders}");
}

#[tokio::test]
async fn in_the_requests_view_filters_copy_and_open_narrow_and_act_on_the_selection() {
    let mut screen = screen("requests-keys", json!({}));
    with_requests(&mut screen);
    screen.press("H e");
    assert!(screen.frame().contains("1 shown"), "errors only");
    screen.press("e / 4 2 Enter");
    assert!(screen.frame().contains("[/42]"), "{}", screen.frame());
    screen.press("y y");
    assert_eq!(copied(), ["GET http://localhost:47201/api/orders/42 -> 200 in 12 ms (Orders, 2026-10-22 09:41:07)"]);
    screen.press("w");
    assert_eq!(OPENED.with(|opened| opened.borrow().clone()), ["http://localhost:47201/api/orders/42"]);
    screen.press("/ Esc s");
    assert!(screen.frame().contains("sort (slowest)"));
    screen.click(Target::Item(1));
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Requests(view)) if view.index == 1 && !view.follow));
    screen.press("c");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Confirm(_))), "c asks first: {}", screen.frame());
    assert!(screen.frame().contains("requests kept?"), "{}", screen.frame());
    screen.press("n");
    screen.frame();
    assert!(!screen.controller.requests.items.is_empty(), "n keeps them");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))), "back on the requests");
    screen.press("c y");
    assert!(screen.frame().contains("No requests yet"));
}

// ---------------------------------------------------------------- the tests view

/// The sample's suites by hand: one failed, one passed, one not run yet.
#[tokio::test]
async fn following_a_test_run_picks_its_test_and_a_look_at_the_status_keeps_it_in_view() {
    use lazyrunner_core::run::suites::Status as SuiteStatus;
    let mut screen = screen("follow-tests", json!({}));
    with_suites(&mut screen);
    screen.ui.follow.on = true;
    let call = |screen: &mut Screen, op: &str, args: Value| {
        let result = json!({ "doing": "run" });
        super::follow::agent_call(&mut screen.ui, &mut screen.controller, op, &args, &result, "claude-code");
    };
    let adds = "Orders.Tests.CartTests.Adds";
    call(&mut screen, "run_tests", json!({ "suite": "dotnet:orders", "test": adds }));
    let Some(Overlay::Tests { index, picking, .. }) = screen.ui.overlay else { panic!("the tests view") };
    let orders = &screen.controller.suites.as_deref().unwrap()[0];
    let picked = picking.and_then(|at| super::suites::test_list(orders).get(at).map(|test| test.name.clone()));
    assert_eq!((index, picked.as_deref()), (2, Some(adds)), "on Orders.Tests, its test picked");

    screen.controller.suites.as_mut().unwrap()[0].status = SuiteStatus::Running;
    call(&mut screen, "status", json!({}));
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { .. })), "a look at the status while it runs");
    screen.controller.suites.as_mut().unwrap()[0].status = SuiteStatus::Passed;
    call(&mut screen, "status", json!({}));
    assert!(screen.ui.overlay.is_none(), "once it's done, the status is the columns");

    screen.ui.tests_only = super::suites::Only::Failed;
    call(&mut screen, "run_tests", json!({ "suite": "Billing.Tests" }));
    let Some(Overlay::Tests { index, .. }) = screen.ui.overlay else { panic!("the tests view") };
    assert_eq!((index, screen.ui.tests_only), (4, super::suites::Only::All), "a filter hiding it set aside");
}

/// Orders.Tests' history: a run before commits were kept, one on a1b2c3d, then ten on d4e5f6a with two files changed,
/// where Totals fails each time and Adds once.
fn with_test_history(screen: &mut Screen) {
    use lazyrunner_core::run::impact::Baseline;
    use lazyrunner_core::run::suites::{Outcome, TestResult};
    let result = |name: &str, outcome, message: &str| TestResult {
        name: format!("Orders.Tests.CartTests.{name}"),
        outcome,
        ms: 41.0,
        message: message.into(),
        stack: String::new(),
    };
    let base = |head: &str, dirty: usize| Baseline {
        head: format!("{head}{}", "0".repeat(33)),
        dirty: (0..dirty).map(|file| (format!("src/Orders.Core/{file}.cs"), 1)).collect(),
    };
    let history = &mut screen.controller.test_history;
    let old = [result("Totals(2, 3)", Outcome::Passed, ""), result("Removed", Outcome::Failed, "Boom\nat Removed()")];
    history.record("dotnet:orders", Some("old"), &old);
    let clean = [result("Totals(2, 3)", Outcome::Passed, ""), result("Removed", Outcome::Passed, "")];
    history.record_on("dotnet:orders", Some("a"), Some(&base("a1b2c3d", 0)), &clean);
    for run in 0..crate::agent::history::RUNS_SHOWN {
        let adds = if run == 3 { Outcome::Failed } else { Outcome::Passed };
        let results = [result("Totals(2, 3)", Outcome::Failed, "Expected 5 but was 6"), result("Adds", adds, "")];
        history.record_on("dotnet:orders", Some("b"), Some(&base("d4e5f6a", 2)), &results);
    }
}

#[tokio::test]
async fn an_agent_asks_for_one_tests_history_by_its_name_or_a_part_only_it_has() {
    let mut screen = screen("test-history-agent", json!({}));
    with_suites(&mut screen);
    with_test_history(&mut screen);
    let ask = |screen: &mut Screen, test: &str| {
        agent(screen, "tests", json!({ "suite": "Orders.Tests", "test": test }), None)
    };

    let totals = ask(&mut screen, "Orders.Tests.CartTests.Totals(2, 3)")["result"].clone();
    assert_eq!((totals["state"].clone(), totals["flaky"].clone()), (json!("known failure"), Value::Null), "{totals}");
    let runs = totals["runs"].as_array().expect("its runs");
    assert_eq!((runs.len(), totals["runs_kept"].clone()), (crate::agent::history::RUNS_SHOWN, json!(12)));
    let newest = &runs[0];
    assert_eq!(newest["outcome"], "failed", "the newest first: {totals}");
    assert_eq!((newest["ms"].clone(), newest["message"].clone()), (json!(41), json!("Expected 5 but was 6")));
    assert_eq!(newest["code"], "d4e5f6a + 2 uncommitted files");
    let changes = totals["changes"].as_array().expect("where it turned");
    assert_eq!(changes.len(), 1, "{totals}");
    let turned = changes[0].as_str().unwrap();
    assert!(turned.starts_with("passed on a1b2c3d, failed since d4e5f6a + 2 uncommitted files (20"), "{turned}");
    assert!(totals.get("note").is_none(), "every run shown has its code: {totals}");

    let adds = ask(&mut screen, "cARTtests.adds")["result"].clone();
    assert_eq!(adds["test"], "Orders.Tests.CartTests.Adds", "a part only it has, any case");
    assert_eq!(
        (adds["state"].clone(), adds["flaky"].clone()),
        (json!("passing"), json!("failed 1 of its last 10 runs"))
    );
    let changes = adds["changes"].as_array().unwrap();
    assert!(changes.len() == 2 && changes.iter().all(|change| change.as_str().unwrap().ends_with(" - the same code")));

    let removed = ask(&mut screen, "Removed")["result"].clone();
    assert_eq!(removed["state"], "fixed", "only in the history, passing after a failure: {removed}");
    let runs = removed["runs"].as_array().unwrap();
    assert_eq!((runs[1]["code"].clone(), runs[1]["message"].clone()), (Value::Null, json!("Boom")), "{removed}");
    assert!(removed["note"].as_str().is_some_and(|note| note.starts_with("code is null")), "{removed}");
    assert!(removed["changes"][0].as_str().unwrap().starts_with("failed on unrecorded code, passed since a1b2c3d"));

    let several = ask(&mut screen, "CartTests");
    assert_eq!((several["ok"].clone(), several["code"].clone()), (json!(false), json!("bad_args")));
    assert!(several["error"].as_str().unwrap().starts_with("4 tests match 'CartTests' - name one: "), "{several}");
    let none = ask(&mut screen, "Checkout");
    assert_eq!(none["code"], "not_found", "{none}");
}

#[tokio::test]
async fn a_class_to_run_needs_its_suite_and_comes_instead_of_a_test() {
    let mut screen = screen("run-class", json!({}));
    with_suites(&mut screen);
    let class = "Orders.Tests.CartTests";
    let alone = agent(&mut screen, "run_tests", json!({ "class": class }), None);
    assert_eq!(
        (alone["code"].clone(), alone["error"].clone()),
        (json!("bad_args"), json!("a class needs its \"suite\" too"))
    );
    let both = json!({ "suite": "dotnet:orders", "class": class, "test": format!("{class}.Adds") });
    let both = agent(&mut screen, "run_tests", both, None);
    assert_eq!(
        (both["code"].clone(), both["error"].clone()),
        (json!("bad_args"), json!("\"test\" or \"class\", not both"))
    );
    let empty = agent(&mut screen, "run_tests", json!({ "suite": "dotnet:orders", "class": ".*" }), None);
    assert_eq!(empty["code"], "bad_args", "not every test: {empty}");
    assert!(!screen.controller.tests_active(), "nothing ran");
}

#[tokio::test]
async fn following_an_agent_reading_a_tests_history_picks_that_test() {
    let mut screen = screen("test-history-follow", json!({}));
    with_suites(&mut screen);
    with_test_history(&mut screen);
    screen.ui.follow.on = true;
    agent(&mut screen, "tests", json!({ "suite": "dotnet:orders", "test": "totals(2" }), None);
    let Some(Overlay::Tests { index, picking, .. }) = screen.ui.overlay else { panic!("the tests view") };
    let orders = &screen.controller.suites.as_deref().unwrap()[0];
    let picked = picking.and_then(|at| super::suites::test_list(orders).get(at).map(|test| test.name.clone()));
    assert_eq!((index, picked.as_deref()), (2, Some("Orders.Tests.CartTests.Totals(2, 3)")));
    let said = screen.ui.follow.ticker.back().cloned().unwrap_or_default();
    assert_eq!(said, "read Orders.Tests.CartTests.Totals(2, 3)'s history");
}

fn with_suites(screen: &mut Screen) {
    use lazyrunner_core::run::suites::{Outcome, Runner, Status as SuiteStatus, Suite, TestResult};
    let test = |name: &str, outcome, ms, message: &str, stack: &str| TestResult {
        name: name.into(),
        outcome,
        ms,
        message: message.into(),
        stack: stack.into(),
    };
    let at = jiff::civil::date(2026, 10, 22).at(9, 41, 7, 0).to_zoned_datetime(jiff::tz::TimeZone::system()).unwrap();
    let dotnet = |name: &str| Runner::Dotnet { project: format!("/work/sample/tests/{name}/{name}.csproj").into() };
    let mut orders = Suite::new("dotnet:orders", "Orders.Tests", dotnet("Orders.Tests"));
    orders.set_tests(vec![
        test("Orders.Tests.CartTests.Adds", Outcome::Passed, 12.0, "", ""),
        test(
            "Orders.Tests.CartTests.Totals(2, 3)",
            Outcome::Failed,
            41.0,
            "Expected 5 but was 6",
            "at Xunit.Assert.Equal()\nat Orders.Tests.CartTests.Totals() in C:\\work\\Orders.Tests\\CartTests.cs:line 42",
        ),
        test("Orders.Tests.CartTests.Later", Outcome::Skipped, 0.0, "", ""),
    ]);
    (orders.status, orders.last_run, orders.seconds) = (SuiteStatus::Failed, Some(at.clone()), 6.4);
    let mut billing = Suite::new("dotnet:billing", "Billing.Tests", dotnet("Billing.Tests"));
    billing.set_tests(vec![test("Billing.Tests.Invoices.Sums", Outcome::Passed, 230.0, "", "")]);
    (billing.status, billing.last_run, billing.seconds) = (SuiteStatus::Passed, Some(at), 2.1);
    let mut shop = Suite::new("npm:shop", "Shop", Runner::Npm { dir: "/work/sample/web/shop".into(), vitest: true });
    (orders.app, billing.app, shop.app) = (Some("orders".into()), Some("billing".into()), Some("shop".into()));
    let workspace = "/work/sample/web/shop".into();
    let mut ui = Suite::new("nx:ui", "shared-ui", Runner::Nx { workspace, project: "ui".into() });
    (ui.app, ui.untested) = (Some("shop".into()), true);
    // The list: 0 Backend, 1 Orders, 2 Orders.Tests, 3 Billing, 4 Billing.Tests, 5 Frontend, 6 Shop, 7 Shop's tests,
    // 8 the one project without test files.
    screen.controller.suites = Some(vec![orders, billing, shop, ui]);
}

#[tokio::test]
async fn chips_say_whats_new_since_a_view_was_open_and_open_it_on_the_first_new_thing() {
    use lazyrunner_core::run::suites::Status as SuiteStatus;
    let mut screen = screen("seen", json!({}));
    with_suites(&mut screen);
    screen.frame();
    with_requests(&mut screen);
    let frame = screen.frame();
    assert!(frame.contains(" H ") && frame.contains("1 new error"), "{frame}");
    let suites = screen.controller.suites.as_mut().expect("the sample's suites");
    let billing = suites.iter_mut().find(|suite| suite.key == "dotnet:billing").expect("Billing.Tests");
    (billing.status, billing.last_run) = (SuiteStatus::Failed, Some(jiff::ZonedDateTime::now()));
    assert!(screen.frame().contains("1 suite done · 1 red"), "{}", screen.frame());

    screen.press("H");
    let failed =
        screen.controller.requests.items.iter().find(|request| request.status == 500).map(|request| request.seq);
    assert!(
        matches!(&screen.ui.overlay, Some(Overlay::Requests(view)) if Some(view.selected) == failed && !view.follow)
    );
    screen.frame();
    screen.press("Esc");
    assert!(!screen.frame().contains("new error"), "having it open cleared the chip");

    screen.click(Target::News(super::jumps::View::Tests));
    let all = screen.controller.suites.as_deref().unwrap_or_default();
    let at = all.iter().position(|suite| suite.key == "dotnet:billing");
    let row = super::suites::list_rows(&screen.controller)
        .iter()
        .position(|row| matches!(row, super::suites::Row::Suite(suite) if Some(*suite) == at));
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { index, .. }) if Some(index) == row), "on Billing.Tests");
    screen.frame();
    assert!(!screen.frame().contains("suite done"), "{}", screen.frame());
}

#[tokio::test]
async fn the_tests_view_lists_the_suites_and_shows_the_failures() {
    let mut screen = screen("snap-tests", json!({}));
    with_suites(&mut screen);
    screen.press("T");
    insta::assert_snapshot!(screen.frame());
}

#[tokio::test]
async fn another_suites_details_wipe_in_downwards() {
    let mut screen = screen("tests-wipe", json!({}));
    with_suites(&mut screen);
    screen.ui.motion.enabled = true;
    screen.press("T");
    screen.frame();
    screen.ui.now += Duration::from_millis(200);
    let filled = |frame: &str| {
        frame.lines().filter(|line| line.split("│ ").nth(1).is_some_and(|right| !right.trim().is_empty())).count()
    };
    let open = filled(&screen.frame());
    assert!(!super::suites::wiping(&screen.ui), "the first suite's details don't wipe in: the view opens");
    screen.press("j");
    screen.ui.now += Duration::from_millis(20);
    let wiping = filled(&screen.frame());
    assert!(super::suites::wiping(&screen.ui) && wiping < open, "{wiping} of {open}");
    screen.ui.now += Duration::from_millis(200);
    screen.frame();
    assert!(!super::suites::wiping(&screen.ui));
}

#[tokio::test]
async fn the_tests_view_tells_new_failures_from_known_ones_and_shows_each_tests_last_runs() {
    use lazyrunner_core::run::suites::{Outcome, TestResult};
    let mut screen = screen("snap-test-history", json!({}));
    with_suites(&mut screen);
    let result = |name: &str, outcome| TestResult {
        name: name.into(),
        outcome,
        ms: 1.0,
        message: String::new(),
        stack: String::new(),
    };
    let (totals, adds) = ("Orders.Tests.CartTests.Totals(2, 3)", "Orders.Tests.CartTests.Adds");
    for (code, totals_did, adds_did) in [
        ("a", Outcome::Passed, Outcome::Passed),
        ("a", Outcome::Passed, Outcome::Failed),
        ("a", Outcome::Passed, Outcome::Passed),
        ("b", Outcome::Failed, Outcome::Passed),
    ] {
        let results = [result(totals, totals_did), result(adds, adds_did)];
        screen.controller.test_history.record("dotnet:orders", Some(code), &results);
    }
    screen.press("T");
    let frame = screen.frame();
    assert!(frame.contains("✓1 ×1 ≈1  1 new"), "the list's counts and badge: {frame}");
    assert!(frame.contains(" NEW  ✗ Orders.Tests.CartTests.Totals(2, 3)"), "the badge, new failures first: {frame}");
    assert!(frame.contains("↻ 1 flaky") && frame.contains("Flaky (1):"), "Adds failed once on the same code: {frame}");
    insta::assert_snapshot!(frame);
    screen.press("v");
    let frame = screen.frame();
    assert!(frame.contains("Orders.Tests") && !frame.contains("Billing.Tests"), "failed only: {frame}");
    screen.press("v");
    assert!(screen.frame().contains("Orders.Tests"), "flaky only: {}", screen.frame());
    screen.press("v");
    assert!(screen.frame().contains("Billing.Tests"), "the affected ones, the others dimmed: {}", screen.frame());
    screen.press("v");
    assert!(screen.frame().contains(" all  failed  flaky  affected"), "all again: {}", screen.frame());
}

#[tokio::test]
async fn v_marks_the_suites_a_change_affects_and_the_details_say_why() {
    use lazyrunner_core::run::impact::{Impact, Why};
    let mut screen = screen("snap-tests-affected", json!({}));
    with_suites(&mut screen);
    screen.press("T");
    let why = Why {
        chain: vec!["Orders.Tests".into(), "Orders.Api".into(), "Orders.Core".into()],
        files: vec!["src/Orders.Core/Pricing.cs".into(), "src/Orders.Core/Tax.cs".into()],
    };
    let never = "it hasn't run whole since lazyrunner keeps what a run ran on";
    screen.controller.set_impacts(std::collections::HashMap::from([
        ("dotnet:orders".to_string(), Impact::Affected(vec![why])),
        ("dotnet:billing".to_string(), Impact::Unchanged),
        ("npm:shop".to_string(), Impact::Unknown(never.into())),
    ]));
    screen.press("v v v");
    let frame = screen.frame();
    assert!(frame.contains(" affected 2 of 3"), "{frame}");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { index: 2, .. })), "on the first affected suite");
    assert!(frame.contains("AFFECTED BECAUSE") && !frame.contains("Orders.Api ←"), "the first hop only: {frame}");
    screen.ui.now += Duration::from_secs(1);
    let frame = screen.frame();
    assert!(frame.contains("Orders.Tests ← Orders.Api ← Orders.Core  +1 more"), "every hop: {frame}");
    assert!(frame.contains("← src/Orders.Core/Pricing.cs"), "{frame}");
    insta::assert_snapshot!(frame);
    screen.press("j j");
    assert!(screen.frame().contains("Nothing it depends on changed since its last run."), "{}", screen.frame());
    screen.press("k k");
    let orders = ("dotnet:orders".to_string(), Impact::Unknown(never.into()));
    screen.controller.set_impacts(std::collections::HashMap::from([orders]));
    assert!(screen.frame().contains("? can't tell: it hasn't run whole"), "{}", screen.frame());

    let unchanged = ["dotnet:orders", "dotnet:billing", "npm:shop"].map(|key| (key.to_string(), Impact::Unchanged));
    screen.controller.set_impacts(unchanged.into_iter().collect());
    assert!(screen.frame().contains(" nothing changed since the last"), "{}", screen.frame());
}

#[tokio::test]
async fn a_suites_runs_show_as_cells_a_trend_and_a_grid_and_brackets_pick_one() {
    use lazyrunner_core::run::history::Kind;
    use lazyrunner_core::run::suites::{Outcome, TestResult};
    let mut screen = screen("suite-runs", json!({}));
    with_suites(&mut screen);
    let result = |name: &str, outcome| TestResult {
        name: name.into(),
        outcome,
        ms: 1.0,
        message: String::new(),
        stack: String::new(),
    };
    let totals = "Orders.Tests.CartTests.Totals(2, 3)";
    for (outcome, seconds) in
        [(Outcome::Passed, 6.0), (Outcome::Passed, 6.2), (Outcome::Passed, 6.1), (Outcome::Failed, 9.0)]
    {
        screen.controller.test_history.record("dotnet:orders", Some("a"), &[result(totals, outcome)]);
        screen.controller.durations.add(
            Kind::Test,
            "dotnet:orders",
            "Orders.Tests",
            seconds,
            outcome == Outcome::Passed,
        );
    }
    screen.press("T");
    let frame = screen.frame();
    assert!(frame.contains("runs   ················████") && frame.contains("[ picks a run"), "{frame}");
    assert!(frame.contains("time   ") && frame.contains("last 9s"), "the trend of their times: {frame}");
    screen.press("[");
    assert!(screen.frame().contains("the newest run"), "{}", screen.frame());
    screen.press("[ [");
    let frame = screen.frame();
    assert!(frame.contains("2 runs back") && frame.contains("✓1 ✗0 · on the newest run's code"), "{frame}");
    screen.press("] ] ]");
    assert!(screen.frame().contains("[ picks a run"), "back to none picked: {}", screen.frame());
    screen.press("k");
    let frame = screen.frame();
    assert!(
        frame.contains("Last runs, the newest on the right") && frame.contains("Orders.Tests"),
        "the app's grid: {frame}"
    );
    screen.press("j j j Alt+f");
    assert_eq!(screen.last_log(), "No flaky tests to run again.", "Billing.Tests has none");
}

#[tokio::test]
async fn the_tests_view_has_each_suites_line_the_projects_runs_and_a_filter_by_name() {
    use lazyrunner_core::run::history::Kind;
    use lazyrunner_core::run::suites::{Outcome, TestResult};
    let mut screen = screen("suite-lines", json!({}));
    with_suites(&mut screen);
    let totals = TestResult {
        name: "Orders.Tests.CartTests.Totals(2, 3)".into(),
        outcome: Outcome::Failed,
        ms: 41.0,
        message: String::new(),
        stack: String::new(),
    };
    screen.controller.test_history.record("dotnet:orders", Some("a"), &[totals]);
    for seconds in [6.0, 6.2, 6.1, 9.0] {
        screen.controller.durations.add(Kind::Test, "dotnet:orders", "Orders.Tests", seconds, true);
    }
    screen.controller.test_runs.push(451, 0, 0, 6.8);
    screen.controller.test_runs.push(438, 13, 0, 8.2);
    screen.press("T");
    let frame = screen.frame();
    assert!(frame.contains("FAILURES 1   NEW 1"), "{frame}");
    assert!(frame.contains("usual 6s (dotted) · last 9s"), "the two-row line of its times: {frame}");
    assert!(frame.contains("RUN HISTORY") && frame.contains("✗13") && frame.contains("all green"), "{frame}");
    screen.press("/ b i l");
    let frame = screen.frame();
    assert!(frame.contains("/bil") && frame.contains("Billing.Tests") && !frame.contains("✗ Orders.Tests"), "{frame}");
    screen.press("Enter Esc");
    assert!(screen.frame().contains("✗ Orders.Tests"), "Esc dropped the filter: {}", screen.frame());
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { .. })), "and kept the view open");
}

#[tokio::test]
async fn in_the_tests_view_keys_choose_copy_and_say_what_they_cant_do() {
    let mut screen = screen("tests-keys", json!({}));
    with_suites(&mut screen);
    screen.press("T y");
    assert!(copied()[0].starts_with("Failed: Orders.Tests.CartTests.Totals(2, 3) (41 ms)"), "{:?}", copied());
    assert_eq!(screen.last_log(), "Copied 1 failed test from Orders.Tests to the clipboard");
    screen.press("j f");
    assert_eq!(screen.last_log(), "No failed tests to run again.", "Billing (the app) passed");
    screen.press("j o");
    assert_eq!(screen.last_log(), "No test log yet - r runs the suite.");
    screen.press("j j j");
    assert!(screen.frame().contains("Not run yet - r runs this suite"), "Shop's tests are selected");
    screen.press("< y");
    assert_eq!(screen.last_log(), "Copied 1 failed test from Backend · dotnet test to the clipboard");
    assert!(screen.frame().contains("2 suites · r runs them all"), "the backend is selected");
    screen.press("o");
    assert_eq!(screen.last_log(), "o opens a suite's log - choose one.");
    screen.press("s");
    assert_eq!(screen.last_log(), "No tests are running.");
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none());
    screen.press("T ,");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Settings { .. })), "keys it doesn't use do what they always do");
    screen.press(",");
    screen.frame();
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { .. })), "closing the settings goes back to the tests");
    screen.press("> 2");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { index: 3, .. })), "2: the second app, Billing");
    assert!(screen.frame().contains(" 2 Billing"), "numbered");
    screen.press("Esc H ?");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Help)), "from the requests view too");
    screen.press("x");
    screen.frame();
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))), "and back to it");
}

#[tokio::test]
async fn l_picks_a_test_of_the_suite_and_shows_its_message_and_stack() {
    let mut screen = screen("snap-tests-pick", json!({}));
    with_suites(&mut screen);
    screen.press("T l j");
    insta::assert_snapshot!(screen.frame());
    screen.press("y");
    assert!(copied()[0].starts_with("Skipped: Orders.Tests.CartTests.Later"), "{:?}", copied());
    screen.press("h j l");
    assert_eq!(screen.last_log(), "Choose a suite to pick one of its tests.", "Billing, the app");
    screen.press("j l");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { index: 4, picking: Some(0), .. })));
    screen.press("Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { picking: None, .. })), "back to the suites");
    screen.press("j j j l");
    assert_eq!(screen.last_log(), "No results for this suite yet - r runs it.", "Shop hasn't run");
    screen.press("k k k k k l");
    screen.click(Target::Test(2));
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { index: 2, picking: Some(2), .. })));
    screen.ui.now += Duration::from_secs(1);
    screen.click(Target::Item(4));
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { index: 4, picking: None, .. })), "a suite: leaves it");
}

/// A code map by hand: the orders and shop apps; Orders.Api (the orders app's) uses Orders.Core, which uses
/// Shared.Kernel - against a layer rule - and Shared.Kernel itself (implied); Orders.Tests tests Orders.Core;
/// Orders.Core has two namespaces, one using the other, Pricing's file Rate.cs; the shop uses ui (a link only Nx knows
/// of), lazily data, and ui and data import each other, data Shared.Kernel too (so the apps share it); ui has a
/// folder with an NgModule and a component in it.
fn with_code(screen: &mut Screen) {
    use lazyrunner_core::run::code::{Break, CodeMap, Kind, Link, Part, STACK, Source, Stack};
    let part = |id: &str, name: &str, kind: Kind, stack: Stack, inside: Option<&str>, app: Option<&str>| Part {
        id: id.into(),
        name: name.into(),
        kind,
        stack,
        path: PathBuf::from(format!("/work/sample/{}", id.split_once(':').map_or(id, |(_, path)| path))),
        inside: inside.map(str::to_string),
        app: app.map(str::to_string),
        framework: (stack == Stack::Dotnet && inside != Some(STACK)).then(|| "net8.0".to_string()),
        files: 12,
        packages: if stack == Stack::Dotnet { 3 } else { 0 },
        modules: if stack == Stack::Node { 4 } else { 0 },
        tags: Vec::new(),
    };
    let core = "dotnet:src/Orders.Core/Orders.Core.csproj";
    let (ui, home) = ("node:web/shop/libs/ui", "node:web/shop/libs/ui#src/home");
    let mut parts = vec![
        part("dotnet:src/Orders.Api/Orders.Api.csproj", "Orders.Api", Kind::App, Stack::Dotnet, None, Some("orders")),
        part(core, "Orders.Core", Kind::Library, Stack::Dotnet, None, None),
        part(
            "dotnet:src/Shared.Kernel/Shared.Kernel.csproj",
            "Shared.Kernel",
            Kind::Library,
            Stack::Dotnet,
            None,
            None,
        ),
        part("dotnet:tests/Orders.Tests/Orders.Tests.csproj", "Orders.Tests", Kind::Tests, Stack::Dotnet, None, None),
        part("node:web/shop/apps/shop", "shop", Kind::App, Stack::Node, None, Some("shop")),
        part(ui, "ui", Kind::Library, Stack::Node, None, Some("shop")),
        part("node:web/shop/libs/data", "data", Kind::Library, Stack::Node, None, Some("shop")),
        part(
            &format!("{core}#Orders.Core.Pricing"),
            "Orders.Core.Pricing",
            Kind::Namespace,
            Stack::Dotnet,
            Some(core),
            None,
        ),
        part(&format!("{core}#Orders.Core.Tax"), "Orders.Core.Tax", Kind::Namespace, Stack::Dotnet, Some(core), None),
        part("app:orders", "Orders", Kind::App, Stack::Dotnet, Some(STACK), Some("orders")),
        part("app:shop", "Shop", Kind::App, Stack::Node, Some(STACK), Some("shop")),
        part(home, "src/home", Kind::Folder, Stack::Node, Some(ui), Some("shop")),
        part(&format!("{home}#HomeModule"), "HomeModule", Kind::Module, Stack::Node, Some(home), Some("shop")),
        part(&format!("{home}#HomeComponent"), "HomeComponent", Kind::Component, Stack::Node, Some(home), Some("shop")),
    ];
    parts[5].tags = vec!["scope:shop".into(), "type:ui".into()];
    parts[10].packages = 3;
    let link = |from, to, lazy| Link { from, to, lazy, implicit: false };
    let links = vec![
        link(0, 1, false),
        link(1, 2, false),
        link(3, 1, false),
        Link { from: 4, to: 5, lazy: false, implicit: true },
        link(4, 6, true),
        link(5, 6, false),
        link(6, 5, false),
        link(7, 8, false),
        link(7, 2, false),
        link(12, 13, false),
        link(0, 2, false),
        link(6, 2, false),
    ];
    let why = "layers: Orders.Core must not reference Shared.Kernel".to_string();
    let breaks = vec![Break { from: 1, to: 2, why }];
    let files = vec![Source { path: PathBuf::from("/work/sample/src/Orders.Core/Pricing/Rate.cs"), part: 7 }];
    screen.controller.set_code_map(CodeMap { parts, links, breaks, files, ..CodeMap::default() });
}

#[tokio::test]
async fn the_code_map_shows_what_depends_on_what_goes_inside_a_project_and_finds_its_cycles() {
    let mut screen = screen("snap-code", json!({}));
    with_code(&mut screen);
    screen.press("K Tab");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Code(_))), "Tab: the code map");
    let frame = screen.frame();
    assert!(frame.contains("2 apps") && frame.contains("Orders") && frame.contains("Shop"), "the apps: {frame}");
    assert!(frame.contains("1 shared") && frame.contains("shares 1 projects with Shop"), "what they share: {frame}");
    insta::assert_snapshot!("code_apps", frame);
    screen.press("Enter");
    let frame = screen.frame();
    assert!(frame.contains("Orders: 3 .NET · 0 TypeScript projects · 1 rule break"), "its projects: {frame}");
    assert!(!frame.contains("Orders.Tests"), "only what the app's code is: {frame}");
    screen.press("Backspace");
    assert!(screen.frame().contains("2 apps"), "back out: {}", screen.frame());

    screen.press("a");
    let frame = screen.frame();
    assert!(frame.contains("4 .NET · 3 TypeScript projects · 1 cycle · 1 rule break"), "{frame}");
    let why = "Orders.Api to Shared.Kernel through Orders.Core, shop to ui through data";
    assert!(frame.contains("2 implied edges hidden"), "{why}: {frame}");
    assert!(
        frame.contains("Orders.Api   app · depends on 2 (2 in all) · used by 0 (0 in all)"),
        "an app first: {frame}"
    );
    assert!(frame.contains("→ uses Orders.Core, Shared.Kernel"), "by name: {frame}");
    insta::assert_snapshot!(frame);
    screen.press("r");
    assert!(!screen.frame().contains("implied edges hidden"), "r shows them: {}", screen.frame());
    screen.press("r t");
    assert!(screen.frame().contains("tests hidden") && !screen.frame().contains("Orders.Tests"), "{}", screen.frame());
    screen.press("t z");
    assert!(screen.frame().contains("· compact"), "{}", screen.frame());
    screen.press("z");
    let frame = screen.frame();
    assert!(frame.contains("· overview") && frame.contains("■ Shared.Kernel"), "names alone: {frame}");
    screen.press("Z Z");
    assert!(!screen.frame().contains("overview") && !screen.frame().contains("compact"), "{}", screen.frame());

    screen.press("/ c o r e");
    let frame = screen.frame();
    assert!(frame.contains("▸ ■ Orders.Core") && frame.contains("Orders.Core.Pricing"), "the matches: {frame}");
    screen.press("Enter");
    let frame = screen.frame();
    assert!(frame.contains("the graph of Orders.Core (3 linked)"), "all it uses and all that use it: {frame}");
    assert!(!frame.contains("▲ shop"), "nothing else: {frame}");
    assert!(frame.contains("Orders.Core   library · depends on 1 (1 in all) · used by 2 (2 in all)"), "{frame}");
    assert!(frame.contains("a change here affects 2 projects, 1 test project"), "{frame}");
    assert!(frame.contains("✗ Orders.Core → Shared.Kernel: layers: Orders.Core must not"), "the rule: {frame}");
    screen.press("Enter");
    let frame = screen.frame();
    assert!(
        frame.contains("Orders.Core · 2 namespaces") && frame.contains("Shared.Kernel"),
        "inside, what it uses outside: {frame}"
    );
    let wide = screen.render(170, 44);
    assert!(wide.contains("library · a project"), "outside the project, where it is: {wide}");
    screen.press("Backspace f");
    assert!(screen.frame().contains("focus 1"), "{}", screen.frame());
    screen.press("f c");
    let frame = screen.frame();
    assert!(
        frame.lines().any(|line| line.trim_start().starts_with("ui") || line.contains(" ui   library")),
        "the cycle: {frame}"
    );
    screen.press("/ u i Enter");
    let frame = screen.frame();
    assert!(frame.contains("tags scope:shop, type:ui") && frame.contains("linked by Nx alone to shop"), "{frame}");
    screen.press("Enter");
    assert!(screen.frame().contains("ui · 1 folders"), "{}", screen.frame());
    screen.press("Enter");
    let frame = screen.frame();
    assert!(frame.contains("src/home · 2 modules and components") && frame.contains("HomeComponent"), "{frame}");
    screen.press("Backspace Backspace");
    assert!(screen.frame().contains("4 .NET · 3 TypeScript projects"), "{}", screen.frame());
    screen.press("/ r a t e . c s Enter");
    let frame = screen.frame();
    assert!(frame.contains("Orders.Core · 2 namespaces · the graph of Orders.Core.Pricing"), "a file's: {frame}");
    screen.press("g");
    assert!(!screen.frame().contains("the graph of"), "g again: the level: {}", screen.frame());
    screen.press("g Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Code(_))), "Esc leaves the graph first");
    screen.press("Backspace");

    let small = screen.render(60, 33); // the keys take four rows at this width
    assert!(small.contains("╭────────────────────╮"), "too big for the room: a minimap: {small}");

    let answer = agent(&mut screen, "dependencies", json!({ "part": "Orders.Core", "direction": "used_by" }), None);
    let users = answer["result"]["usedBy"].as_array().cloned().unwrap_or_default();
    let names: Vec<&str> = users.iter().filter_map(|user| user["name"].as_str()).collect();
    assert!(names.contains(&"Orders.Api") && names.contains(&"Orders.Tests"), "{answer}");
    assert_eq!(answer["result"]["parts"], json!(["Orders.Core.Pricing", "Orders.Core.Tax"]), "{answer}");
    assert_eq!(answer["result"]["breaks"][0]["to"], "Shared.Kernel", "{answer}");
    let ui = agent(&mut screen, "dependencies", json!({ "part": "ui" }), None);
    assert_eq!(ui["result"]["linkedByNxAlone"], json!(["shop"]), "{ui}");
    let file = agent(&mut screen, "dependencies", json!({ "part": "Rate.cs" }), None);
    assert_eq!(file["result"]["name"], "Orders.Core.Pricing", "a file: its namespace: {file}");
    let all = agent(&mut screen, "dependencies", json!({}), None);
    assert_eq!(all["result"]["cycles"], json!([["ui", "data"]]), "{all}");
    assert_eq!(all["result"]["apps"][0]["projects"], json!(["Orders.Api", "Orders.Core", "Shared.Kernel"]), "{all}");
    assert_eq!(all["result"]["apps"][0]["shares"], json!({ "Shop": 1 }), "{all}");

    screen.press("Esc K");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Code(_))), "K reopens the tab used last");
    screen.press("Tab");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Health { .. })), "Tab: Map, Code, Health");
    screen.press("Tab c");
    let app = match &screen.ui.overlay {
        Some(Overlay::Code(view)) => view.app.clone(),
        _ => None,
    };
    assert!(app.is_some_and(|app| app == "orders"), "the Map's c: its app's projects");
}

#[tokio::test]
async fn the_code_map_zooms_in_draws_its_edges_in_and_dims_what_focus_hides_before_hiding_it() {
    let mut screen = screen("snap-code-motion", json!({}));
    with_code(&mut screen);
    screen.ui.motion.enabled = true;
    screen.press("K Tab");
    screen.frame();
    screen.ui.now += Duration::from_secs(2);
    let now = screen.ui.now;
    if let Some(Overlay::Code(view)) = &mut screen.ui.overlay {
        view.changed = now;
    }
    assert!(screen.frame().contains("│■ Orders│"), "zooming in, the boxes small: {}", screen.frame());
    screen.ui.now += Duration::from_millis(900);
    assert!(screen.frame().contains("│  ■ Orders"), "grown: {}", screen.frame());
    screen.press("a");
    assert!(!screen.frame().contains("─▶"), "the edges not drawn yet: {}", screen.frame());
    screen.ui.now += Duration::from_millis(900);
    assert!(screen.frame().contains("─▶"), "drawn in: {}", screen.frame());
    screen.press("/ c o r e Enter f");
    assert!(screen.frame().contains("▲ data"), "what focus hides, dimmed first: {}", screen.frame());
    screen.ui.now += Duration::from_millis(900);
    assert!(!screen.frame().contains("▲ data"), "then hidden: {}", screen.frame());
}

#[tokio::test]
async fn k_maps_which_app_calls_which_with_the_last_minutes_figures() {
    use lazyrunner_core::run::calls::Call;
    let mut screen = screen("snap-stack", json!({}));
    let now = Instant::now();
    let call = |path: &str, ms: Option<f64>, status: Option<u16>| Call {
        from: "orders".into(),
        method: "GET".into(),
        url: format!("http://localhost:47202{path}"),
        at: now,
        ms,
        status,
    };
    let calls = vec![
        call("/api/invoices", Some(12.0), Some(200)),
        call("/api/invoices", Some(48.0), Some(200)),
        call("/api/tax", None, None),
    ];
    screen.controller.calls.add(calls, now);
    let shop = screen.controller.apps.iter().position(|app| app.key == "shop").expect("the sample's shop");
    screen.controller.apps[shop].depends_on = vec!["orders".into()];
    screen.press("K");
    let frame = screen.frame();
    assert!(frame.contains("STACK") && frame.contains("1 failing"), "{frame}");
    assert!(frame.contains("Orders → Billing") && frame.contains("p95 48 ms") && frame.contains("1 failed"), "{frame}");
    assert!(frame.contains("Shop → Orders") && frame.contains("dependsOn · no call seen yet"), "{frame}");
    assert!(frame.contains("───3/min───▶"), "the edge's label: {frame}");
    insta::assert_snapshot!(frame);
    let wide = screen.render(170, 44);
    assert!(wide.contains("not running") && wide.contains("no requests (1 min)"), "roomy: {wide}");
    assert!(wide.contains("│  ◆ Orders"), "room around its lines: {wide}");
    insta::assert_snapshot!("k_roomy", wide);
    screen.controller.build_queue.push("billing".into());
    assert!(screen.frame().contains("◌ waiting to build"), "its build, not 'stopped': {}", screen.frame());
    screen.controller.build_queue.clear();

    let answer = agent(&mut screen, "stack", json!({}), None);
    let edges = answer["result"]["edges"].as_array().cloned().unwrap_or_default();
    let called = edges.iter().find(|edge| edge["from"] == "orders" && edge["to"] == "billing").cloned();
    let called = called.unwrap_or_else(|| panic!("orders calls billing: {answer}"));
    assert_eq!((called["callsLastMinute"].as_u64(), called["failedLastMinute"].as_u64()), (Some(3), Some(1)));
    assert_eq!(called["p95Ms"], 48.0, "{called}");
    assert!(edges.iter().any(|edge| edge["from"] == "shop" && edge["declaredIn"] == "dependsOn" && edge["seen"] == 0));
    let failed = &answer["result"]["failedCalls"][0];
    assert_eq!(
        (failed["url"].as_str(), failed["noAnswer"].as_bool()),
        (Some("http://localhost:47202/api/tax"), Some(true))
    );

    screen.press("l");
    let billing = screen.controller.apps.iter().position(|app| app.key == "billing");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Stack { index, .. }) if Some(index) == billing), "what it calls");
    screen.press("Enter");
    assert!(screen.ui.overlay.is_none() && Some(screen.ui.focus) == billing, "on its column");
}

#[tokio::test]
async fn a_failure_says_its_likely_cause_and_y_copies_it() {
    use lazyrunner_core::run::cause::{Cause, Lead};
    use lazyrunner_core::run::controller::LikelyCause;
    let mut screen = screen("snap-tests-likely-cause", json!({}));
    with_suites(&mut screen);
    let chain = Lead::Chain(vec!["Orders.Tests".into(), "Orders.Core".into()]);
    let causes = vec![
        Cause { file: "src/Orders.Core/Tax.cs".into(), lead: Lead::Stack },
        Cause { file: "src/Orders.Core/Pricing.cs".into(), lead: chain },
        Cause { file: "src/Billing/Invoice.cs".into(), lead: Lead::Changed },
    ];
    let found = LikelyCause { passed_at: Some("2026-11-02 09:41:07".into()), causes };
    let totals = "Orders.Tests.CartTests.Totals(2, 3)".to_string();
    screen.controller.set_likely_causes("dotnet:orders", std::collections::HashMap::from([(totals, found)]));
    screen.press("T");
    let frame = screen.frame();
    assert!(frame.contains("LIKELY CAUSE · changed since it last passed (11-02 09:41)"), "{frame}");
    assert!(frame.contains("src/Orders.Core/Tax.cs  in its stack"), "the stack's file first: {frame}");
    assert!(frame.contains("src/Orders.Core/Pricing.cs  Orders.Tests ← Orders.Core"), "{frame}");
    insta::assert_snapshot!(frame);
    screen.press("y");
    let copied = copied().join("\n");
    assert!(copied.contains("Likely cause (changed since it last passed at 2026-11-02 09:41:07):"), "{copied}");
    assert!(copied.contains("src/Orders.Core/Tax.cs (in its stack)"), "{copied}");
    screen.press("l");
    assert!(screen.frame().contains("LIKELY CAUSE"), "the picked failure says it too: {}", screen.frame());
}

#[tokio::test]
async fn a_test_name_too_long_for_the_picker_scrolls_instead_of_being_cut() {
    let mut screen = screen("tests-pick-scroll", json!({}));
    with_suites(&mut screen);
    let long = "Orders.Tests.CartTests.Totals_when_the_cart_has_a_discount_a_coupon_and_free_shipping(2, 3)";
    let suites = screen.controller.suites.as_mut().expect("the sample's suites");
    for test in suites[0].tests.iter_mut().filter(|test| test.name.starts_with("Orders.Tests.CartTests.Totals")) {
        test.name = long.into();
    }
    screen.press("T l");
    let row = |frame: &str| frame.lines().find(|line| line.contains("41 ms")).unwrap_or_default().to_string();
    let first = row(&screen.frame());
    assert!(
        first.contains("✗ Orders.Tests.CartTests.Totals_when") && !first.contains('…'),
        "its start, whole: {first}"
    );
    let mut seen_end = false;
    for _ in 0..60 {
        screen.ui.now += Duration::from_millis(500);
        seen_end |= row(&screen.frame()).contains("free_shipping(2, 3)");
    }
    assert!(seen_end, "it scrolls to its end");
}

#[tokio::test]
async fn in_the_tests_view_a_click_picks_a_suite_and_a_link_in_a_stack_opens() {
    let mut screen = screen("tests-mouse", json!({ "editor": "myeditor {file}:{line}" }));
    with_suites(&mut screen);
    screen.press("T");
    screen.click(Target::Item(4));
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { index: 4, .. })));
    screen.ui.now += Duration::from_secs(1);
    screen.click(Target::Item(2));
    screen.frame();
    let link = screen.ui.hits.iter().find(|hit| matches!(hit.target, Target::Link { .. })).map(|hit| (hit.x, hit.y));
    let (x, y) = link.expect("the stack frame's place in the file is a link");
    screen.ui.now += Duration::from_secs(1);
    screen.alt_click_at(x, y);
    assert!(screen.ui.overlay.is_some(), "the view stays open");
    assert!(screen.last_log().contains("CartTests.cs isn't in"), "{}", screen.last_log());
}

#[tokio::test]
async fn the_pointer_on_an_app_or_a_side_says_a_double_click_runs_it_and_a_click_folds_it() {
    let mut screen = screen("tests-groups", json!({}));
    with_suites(&mut screen);
    screen.press("T");
    let (x, y) = screen.spot(Target::Item(6));
    let moved = |screen: &mut Screen| {
        let event = crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Moved,
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        };
        mouse::handle(&mut screen.ui, &mut screen.controller, event)
    };
    assert!(moved(&mut screen), "onto the Shop app: a redraw");
    assert!(!moved(&mut screen), "still there: none");
    let frame = screen.frame();
    let row = frame.lines().find(|line| line.contains("▶ double click runs it")).expect("the hint");
    assert!(row.contains("Shop"), "{row}");
    screen.click(Target::Item(6));
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { index: 6, .. })));
    let frame = screen.frame();
    let folded = frame.lines().any(|line| line.contains("▸ 3 Shop") && line.contains("1 suite · "));
    assert!(folded, "a click folds it, saying what it hides: {frame}");
    screen.click(Target::Item(6));
    assert!(screen.last_log().starts_with("1 suite can't run: "), "no node_modules here: {}", screen.last_log());
    assert!(screen.frame().contains("▾ 3 Shop"), "a double click opens it again, and runs it");
    assert!(screen.frame().contains("needs packages"), "the Shop app and its suite say so");
    screen.press("j j");
    assert!(screen.frame().contains("1 project without test files"));
    screen.press("r");
    assert_eq!(screen.last_log(), "Nothing to run here: these projects have no test files.");
}

#[tokio::test]
async fn the_status_line_sums_up_the_tests_and_a_click_on_it_opens_them() {
    let mut screen = screen("tests-badge", json!({}));
    assert!(!screen.frame().contains("⚗"), "no results, no summary");
    with_suites(&mut screen);
    let frame = screen.frame();
    let status = frame.lines().find(|line| line.contains(" lazyrunner ")).expect("the status line");
    assert!(status.contains("⚗ ✓2 ✗1"), "{status}");
    screen.click(Target::Tests);
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { .. })));
}

#[tokio::test]
async fn the_tests_view_looks_for_suites_in_the_background_and_says_when_there_are_none() {
    let mut screen = screen("tests-none", json!({}));
    screen.press("T");
    assert!(screen.frame().contains("Looking for tests…"));
    let found = async {
        loop {
            if let Some(event @ Event::Suites(_)) = screen.events.recv().await {
                return event;
            }
        }
    };
    let event = tokio::time::timeout(Duration::from_secs(30), found).await.expect("the suites, found");
    screen.controller.handle(event);
    assert!(screen.frame().contains("No test suites in this project."));
    assert!(screen.last_log().starts_with("No tests found: .NET projects referencing Microsoft.NET.Test.Sdk"));
}

// ---------------------------------------------------------------- the layout

#[tokio::test]
async fn a_narrow_terminal_stacks_the_apps_top_to_bottom() {
    let mut screen = screen("snap-stacked", json!({ "layout": "auto" }));
    screen.running();
    insta::assert_snapshot!(screen.frame());
    assert!(screen.render(130, 32).contains("┬"), "wide enough: side by side");
}

#[tokio::test]
async fn stacked_apps_take_the_focused_ones_share_and_keep_it_on_screen() {
    let mut screen = screen("stacked-focus", json!({ "layout": "stacked", "columnWidths": { "orders": 66 } }));
    screen.running();
    screen.frame();
    let rows = |screen: &Screen, index: usize| {
        let mut ys: Vec<u16> =
            screen.ui.hits.iter().filter(|hit| hit.target == Target::Output(index)).map(|hit| hit.y).collect();
        ys.dedup();
        ys
    };
    assert!(rows(&screen, 0).len() >= rows(&screen, 1).len(), "Orders, focused, keeps the spare rows");
    let shop = 2;
    assert!(rows(&screen, shop).is_empty(), "an app with nothing to show yet is its title row alone");
    assert!(screen.ui.hits.iter().any(|hit| hit.target == Target::Title(shop)));
    screen.render(110, 18);
    let last = screen.controller.apps.len() - 1;
    screen.press("Tab ".repeat(last).trim());
    let frame = screen.render(110, 18);
    let title = |screen: &Screen, index: usize| screen.ui.hits.iter().any(|hit| hit.target == Target::Title(index));
    assert!(title(&screen, last), "the focused app is on screen\n{frame}");
    assert!(!title(&screen, 0), "the first gave way to it");
}

#[tokio::test]
async fn in_stacked_apps_a_click_focuses_the_app_and_the_wheel_scrolls_it() {
    let mut screen = screen("stacked-mouse", json!({ "layout": "stacked" }));
    for n in 0..40 {
        screen.controller.states[2].output.push(&format!("line {n}"), screen.ui.now);
    }
    screen.click(Target::Output(2));
    assert_eq!(screen.ui.focus, 2);
    let (x, y) = screen.spot(Target::Output(2));
    mouse::wheel_at(&mut screen.ui, &mut screen.controller, x, y, true);
    assert_eq!(screen.controller.states[2].scroll, 3);
}

#[tokio::test]
async fn the_layout_key_goes_auto_columns_stacked_and_saves_it() {
    let mut screen = screen("layout-key", json!({ "layout": "auto" }));
    screen.press("|");
    assert_eq!(screen.controller.config["layout"], "columns");
    assert_eq!(screen.last_log(), "Layout: columns side by side (saved)");
    screen.press("|");
    assert_eq!(screen.controller.config["layout"], "stacked");
    assert!(!screen.frame().contains("┬"), "top to bottom at any width");
    screen.press("|");
    assert_eq!(screen.controller.config["layout"], "auto");
    assert_eq!(screen.last_log(), "Layout: auto - stacked when narrower than 120 cells (saved)");
    let saved = std::fs::read_to_string(screen.temp.join("config.json")).unwrap();
    assert!(saved.contains("\"layout\": \"auto\""), "{saved}");
}

// ---------------------------------------------------------------- the mouse

#[tokio::test]
async fn a_click_on_a_title_focuses_its_column_and_a_double_click_zooms_it() {
    let mut screen = screen("mouse-title", json!({}));
    screen.running();
    screen.click(Target::Title(2));
    assert_eq!((screen.ui.focus, screen.ui.zoom), (2, false));
    screen.click(Target::Title(2));
    assert!(screen.ui.zoom, "a double click zooms");
    screen.click(Target::Output(2));
    assert_eq!(screen.ui.focus, 2, "a third click is a single one again");
    assert!(screen.ui.zoom);
}

#[tokio::test]
async fn the_wheel_scrolls_the_column_under_the_pointer() {
    let mut screen = screen("mouse-wheel", json!({}));
    for n in 0..40 {
        screen.controller.states[1].output.push(&format!("billing line {n}"), screen.ui.now);
    }
    let (x, y) = screen.spot(Target::Output(1));
    mouse::wheel_at(&mut screen.ui, &mut screen.controller, x, y, true);
    assert_eq!(screen.controller.states[1].scroll, 3, "the column under the pointer");
    assert_eq!(screen.controller.states[0].scroll, 0);
    assert_eq!(screen.ui.focus, 0, "the focus stays");
    mouse::wheel_at(&mut screen.ui, &mut screen.controller, x, y, false);
    assert_eq!(screen.controller.states[1].scroll, 0);
}

#[tokio::test]
async fn in_a_menu_a_click_picks_an_item_a_double_click_runs_it_and_a_click_outside_closes_it() {
    let mut screen = screen("mouse-menu", json!({}));
    screen.press(",");
    screen.click(Target::Item(1));
    screen.click(Target::Item(0));
    assert!(matches!(screen.ui.overlay, Some(Overlay::Settings { index: 0 })), "picked, not run");
    assert!(screen.controller.setting(Toggle::AutoStartOnOpen), "still on");
    screen.click(Target::Item(0));
    assert!(!screen.controller.setting(Toggle::AutoStartOnOpen), "a double click runs it: auto-start toggled");
    screen.press("Esc ,");
    let (_, y) = screen.spot(Target::Item(0));
    screen.click_at(0, y); // the margin beside the box
    assert!(screen.ui.overlay.is_none(), "closed");
}

#[tokio::test]
async fn a_long_column_has_a_scrollbar_bright_while_scrolled_back() {
    let mut screen = screen("snap-scrollbar", json!({}));
    screen.running();
    for n in 0..120 {
        screen.controller.states[0].output.push(&format!("orders line {n}"), screen.ui.now - Duration::from_secs(5));
    }
    screen.controller.states[0].scroll = 60;
    insta::assert_snapshot!(screen.frame());
}

#[tokio::test]
async fn clicks_while_a_new_database_name_is_typed_add_nothing() {
    let mut screen = screen("mouse-picker-name", json!({}));
    let path = screen.temp.join("secrets.json");
    let secrets = "{
  \"DefaultConnection\": \"Server=localhost;Database=ShopLocal;Trusted_Connection=True\"
}
";
    std::fs::write(&path, secrets).unwrap();
    let groups = lazyrunner_core::run::secrets::groups(secrets);
    let picker = Picker {
        path: path.clone(),
        groups,
        group: 0,
        index: 0,
        top: 0,
        filter: String::new(),
        filtering: false,
        new_name: Some("ShopCopy".into()),
    };
    screen.ui.picker = Some(picker);
    screen.click(Target::Item(0));
    screen.click(Target::Item(0)); // a double click: not an Enter that adds the name
    assert_eq!(std::fs::read_to_string(&path).unwrap(), secrets, "secrets.json untouched");
    assert!(screen.ui.picker.as_ref().is_some_and(|picker| picker.new_name.is_some()), "still typing");
    screen.click_at(0, 0); // outside
    assert!(screen.ui.picker.is_none(), "closed");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), secrets);
}

#[tokio::test]
async fn the_click_that_closes_a_box_and_the_next_one_are_not_a_double_click() {
    let mut screen = screen("mouse-close-then-click", json!({}));
    let (x, y) = screen.spot(Target::Title(1));
    screen.press(",");
    screen.click_at(x, y); // outside the box: closes it
    assert!(screen.ui.overlay.is_none());
    screen.click_at(x, y);
    assert_eq!(screen.ui.focus, 1, "a single click focuses");
    assert!(!screen.ui.zoom, "not a double click on the title");
}

#[tokio::test]
async fn with_reduced_motion_nothing_animates_and_new_lines_dont_flash() {
    for (reduced, animating) in [(false, true), (true, false)] {
        let mut screen = screen("reduced-motion-frames", json!({ "reducedMotion": reduced }));
        screen.running(); // Billing is starting: its dot pulses
        let now = screen.ui.now;
        screen.controller.states[0].output.push("a brand new line", now);
        screen.frame();
        assert_eq!(screen.ui.is_animating(&screen.controller), animating, "reduced motion: {reduced}");
    }
}

#[tokio::test]
async fn a_new_line_wakes_the_screen_only_when_its_colour_steps() {
    let mut screen = screen("fade-steps", json!({}));
    screen.render(240, 40); // wide: nothing has to scroll sideways
    screen.ui.now += Duration::from_secs(5); // what opening it moved has stopped
    let born = screen.ui.now;
    screen.controller.states[0].output.push("a brand new line", born);
    screen.render(240, 40);
    assert_eq!(screen.ui.next_change(&screen.controller), Some(born + super::columns::FRESH), "white until then");
    screen.ui.now = born + super::columns::FRESH;
    assert_eq!(screen.ui.next_change(&screen.controller), Some(born + super::columns::SETTLING), "then brighter");
    screen.ui.now = born + super::columns::SETTLING;
    assert_eq!(screen.ui.next_change(&screen.controller), None, "settled: nothing to draw until something happens");
}

#[tokio::test]
async fn a_spinner_is_drawn_every_frame_so_its_steps_land_evenly() {
    let mut screen = screen("spinner-frames", json!({}));
    screen.running(); // Billing is starting: its spinner turns
    screen.ui.now += Duration::from_secs(5); // its first lines have settled
    let now = screen.ui.now;
    assert_eq!(screen.ui.next_change(&screen.controller), Some(now));
}

#[tokio::test]
async fn the_copy_box_counts_again_only_when_the_output_changes() {
    let mut screen = screen("copy-counts", json!({}));
    let at = screen.ui.now;
    screen.controller.states[0].output.push("one", at);
    screen.press("y");
    assert!(screen.render(120, 30).contains("1 line"));
    screen.controller.states[0].output.push("two", at);
    assert!(screen.render(120, 30).contains("2 lines"), "a new line counts");
    screen.controller.states[0].output.clear();
    assert!(screen.render(120, 30).contains("none"), "cleared");
}

#[tokio::test]
async fn the_tab_title_says_whats_going_on_first_then_the_project() {
    let mut screen = screen("tab-title", json!({}));
    let title = |screen: &Screen, doctor| {
        super::status::tab_title(&screen.controller, &super::status::summary(&screen.controller), doctor)
    };
    let project = format!(" · {}", screen.controller.project.name);
    assert_eq!(title(&screen, Some((7, 12))), format!("doctor 7/12{project}"), "the doctor counts its checks");
    assert_eq!(title(&screen, None), format!("○ stopped{project}"));
    screen.controller.states[0].status = AppStatus::Exited(Some(1));
    let orders = screen.controller.apps[0].name.clone();
    assert_eq!(title(&screen, Some((12, 12))), format!("✗ {orders} exited{project}"), "which app, not \"failed\"");
}

// ---------------------------------------------------------------- links

#[tokio::test]
async fn a_click_on_a_link_opens_the_url_or_the_file_at_its_line() {
    let mut screen = screen("links", json!({ "editor": "myeditor --goto {file}:{line}" }));
    let repo = screen.temp.join("repo");
    std::fs::create_dir_all(repo.join("services/Orders")).unwrap();
    std::fs::write(repo.join("services/Orders/Checkout.cs"), "").unwrap();
    screen.controller.root = repo;
    let at = screen.ui.now - Duration::from_secs(5);
    screen.controller.states[0].output.push("Checkout.cs(12,5): error CS1002: ; expected", at);
    screen.controller.states[1].output.push("  Local:   http://localhost:47202/", at);
    screen.frame();
    let spot = |screen: &Screen, column: usize| {
        let hit = screen.ui.hits.iter().find(|hit| matches!(hit.target, Target::Link { column: c, .. } if c == column));
        hit.map(|hit| (hit.x, hit.y)).expect("a link on screen")
    };
    let (x, y) = spot(&screen, 1);
    screen.click_at(x, y);
    assert!(OPENED.with(|opened| opened.borrow().is_empty()), "a plain click opens nothing by default");
    assert_eq!(screen.last_log(), "Alt+click opens a link (, then l: a click does)");
    let said = screen.controller.log.len();
    screen.ui.now += Duration::from_secs(1);
    screen.click_at(x, y);
    assert_eq!(screen.controller.log.len(), said, "it says so once");
    screen.ui.now += Duration::from_secs(1);
    screen.alt_click_at(x, y);
    let (x, y) = spot(&screen, 0);
    screen.ui.now += Duration::from_secs(1); // not a double click
    screen.modified_click_at(x, y, crossterm::event::KeyModifiers::CONTROL); // Ctrl+click too
    let opened = OPENED.with(|opened| opened.borrow().clone());
    assert_eq!(opened[0], "http://localhost:47202/");
    assert!(opened[1].starts_with("myeditor --goto ") && opened[1].ends_with("Checkout.cs:12"), "{opened:?}");
    assert!(screen.last_log().starts_with("Opening Checkout.cs:12 in myeditor"), "{}", screen.last_log());
}

#[tokio::test]
async fn a_file_link_is_found_in_its_apps_own_folder_first() {
    let mut screen = screen("links-app-folder", json!({ "editor": "myeditor --goto {file}:{line}" }));
    let repo = screen.temp.join("repo");
    let wanted = repo.join("web/shop/libs/shared/sections/attachments.component.ts");
    std::fs::create_dir_all(wanted.parent().unwrap()).unwrap();
    std::fs::write(&wanted, "").unwrap();
    screen.controller.root = repo;
    let shop = screen.controller.apps.iter().position(|app| app.key == "shop").expect("the sample's Shop");
    let at = screen.ui.now - Duration::from_secs(5);
    screen.controller.states[shop].output.push("  libs/shared/sections/attachments.component.ts:30:16", at);
    screen.frame();
    let hit = screen.ui.hits.iter().find(|hit| matches!(hit.target, Target::Link { column, .. } if column == shop));
    let (x, y) = hit.map(|hit| (hit.x, hit.y)).expect("the path is a link");
    screen.alt_click_at(x, y);
    let opened = OPENED.with(|opened| opened.borrow().clone());
    assert!(opened.last().is_some_and(|it| it.ends_with("attachments.component.ts:30")), "{opened:?}");
    assert!(screen.last_log().starts_with("Opening attachments.component.ts:30 in myeditor"), "{}", screen.last_log());
}

#[tokio::test]
async fn with_links_on_alt_click_off_a_plain_click_opens_a_link() {
    let mut screen = screen("links-plain", json!({ "linksOnAltClick": false }));
    let at = screen.ui.now - Duration::from_secs(5);
    screen.controller.states[1].output.push("  Local:   http://localhost:47202/", at);
    screen.frame();
    let hit = screen.ui.hits.iter().find(|hit| matches!(hit.target, Target::Link { .. })).map(|hit| (hit.x, hit.y));
    let (x, y) = hit.expect("a link on screen");
    screen.click_at(x, y);
    assert_eq!(OPENED.with(|opened| opened.borrow().clone()), ["http://localhost:47202/"]);
}

// ---------------------------------------------------------------- problems (#98)

/// An error entry - its header and an indented message, red - with `id` in both, then a plain line.
fn fail(screen: &mut Screen, app: usize, id: u32) {
    let at = screen.ui.now;
    let output = &mut screen.controller.states[app].output;
    output.push_hued(&format!("fail: Api.Orders[{id}]"), Some(Hue::Red), at);
    output.push_hued(&format!("      Order {id} was not found"), Some(Hue::Red), at);
    output.push("info: carrying on", at);
}

#[tokio::test]
async fn e_groups_errors_alike_but_for_their_ids_across_the_apps_and_enter_jumps_to_one() {
    let mut screen = screen("problems", json!({}));
    for (app, id) in [(0, 7), (0, 8), (1, 9)] {
        fail(&mut screen, app, id);
    }
    let at = screen.ui.now;
    screen.controller.states[1].output.push_hued("warn: a slow query", Some(Hue::Yellow), at);
    screen.press("E");
    insta::assert_snapshot!("problems_view", screen.frame());
    let frame = screen.render(160, 30);
    let (first, second) = (screen.controller.apps[0].name.clone(), screen.controller.apps[1].name.clone());
    assert!(frame.contains("2 problems · 1 error · 1 warning"), "{frame}");
    let row = frame.lines().find(|line| line.contains("fail: Api.Orders[9]")).expect("one row, its newest text");
    assert!(row.contains(&format!("{first} ×2 · {second} ×1")) && row.contains("    3"), "{row}");
    assert!(frame.contains("OCCURRENCE 3 OF 3"), "the newest's lines in the details: {frame}");
    screen.press("n");
    assert!(screen.render(160, 30).contains("OCCURRENCE 2 OF 3"), "n: the one before");
    screen.press("Enter");
    assert!(screen.ui.overlay.is_none() && screen.ui.focus == 0, "Enter: its line, in its column");
    screen.press("E / s l o w Enter");
    let frame = screen.render(160, 30);
    assert!(frame.contains("warn: a slow query") && !frame.contains("fail: Api"), "the filter: {frame}");
}

#[tokio::test]
async fn a_new_problem_while_e_is_closed_gets_a_chip_and_opening_it_clears_the_chip() {
    let mut screen = screen("problems-chip", json!({}));
    fail(&mut screen, 0, 1);
    assert!(!screen.render(160, 30).contains("new problem"), "what was there at the first look is seen");
    screen.controller.states[1].output.push_hued("warn: disk almost full", Some(Hue::Yellow), screen.ui.now);
    let frame = screen.render(160, 30);
    assert!(frame.contains("1 new problem"), "{frame}");
    screen.press("E");
    let Some(Overlay::Problems(view)) = &screen.ui.overlay else { panic!("E opens it") };
    assert_eq!(view.index, 1, "on the new one");
    screen.render(160, 30);
    screen.press("Esc");
    assert!(!screen.render(160, 30).contains("new problem"));
}

// ---------------------------------------------------------------- faults on the calls between apps (#105)

#[tokio::test]
async fn f_on_the_map_sets_a_fault_on_an_apps_calls_its_edge_says_it_and_f_takes_them_away() {
    let mut screen = screen("faults", json!({}));
    let npm = screen.controller.apps.iter().position(|app| matches!(app.kind, AppKind::Npm { .. })).unwrap();
    screen.ui.overlay = Some(Overlay::Stack { index: npm, opened: screen.ui.now });
    screen.press("f");
    let frame = screen.render(160, 40);
    assert!(frame.contains("Faults on") && frame.contains("◀ fail ▶") && frame.contains("none yet"), "{frame}");
    screen.press("Down Down Backspace Backspace Backspace 5 0 3 Enter");
    let fault = screen.controller.faults().first().cloned().expect("set");
    assert_eq!(fault.caller, screen.controller.apps[npm].key);
    assert_eq!(fault.kind, lazyrunner_core::run::faults::Kind::Fail(503));
    assert!(screen.render(160, 40).contains("503"), "listed under the app's calls");
    screen.press("Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Stack { .. })), "back to the map");
    let map = screen.render(160, 40);
    let edge = map.lines().find(|line| line.contains("↯ 503")).unwrap_or_default();
    assert!(edge.contains("503") && edge.contains('┄'), "its edge, dashed, says it: {map}");
    screen.press("F");
    assert!(screen.controller.faults().is_empty());
}

// ---------------------------------------------------------------- share through a tunnel (#102)

#[tokio::test]
async fn alt_s_shares_the_focused_app_and_says_it_has_to_run_first() {
    let mut screen = screen("share", json!({ "tunnelTool": "no-such-tool" }));
    screen.press("Alt+s");
    assert!(screen.last_log().ends_with("has to run, on a port, to be shared."), "{}", screen.last_log());
    screen.running();
    screen.press("Alt+S");
    assert!(screen.last_log().starts_with("Sharing needs devtunnel or ngrok"), "{}", screen.last_log());
}

// ---------------------------------------------------------------- endpoints from the spec (#100)

#[tokio::test]
async fn the_spec_tab_lists_an_apps_documented_endpoints_and_fills_one_in_to_send() {
    let mut screen = screen("spec", json!({}));
    with_requests(&mut screen);
    let document = json!({ "paths": { "/api/orders/{id}": {
        "get": { "tags": ["Orders"], "summary": "One order",
                 "parameters": [{ "name": "id", "in": "path", "required": true, "schema": { "type": "integer" } }] },
        "delete": { "tags": ["Orders"], "summary": "Cancel it",
                    "parameters": [{ "name": "id", "in": "path", "required": true, "schema": { "type": "integer" } }] }
    } } });
    let operations = lazyrunner_core::run::openapi::parse(&document);
    let ready = super::spec::Loaded::Ready { from: "/swagger/v1/swagger.json".into(), operations };
    screen.ui.specs.insert("orders".into(), ready);
    screen.press("H Tab Tab");
    insta::assert_snapshot!("spec_tab", screen.frame());
    let frame = screen.render(160, 30);
    let called =
        frame.lines().find(|line| line.contains("GET") && line.contains("/api/orders/{id}")).unwrap_or_default();
    assert!(called.contains("2× · p95"), "called twice this session: {frame}");
    assert!(frame.contains("not called") && frame.contains("in the log, not in the document"), "{frame}");
    screen.press("j Enter Enter");
    assert!(screen.last_log().starts_with("id needs a value"), "a path parameter is needed: {}", screen.last_log());
    screen.press("4 2 d A");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))), "letters are text, not the screens' keys");
    assert!(screen.render(160, 30).contains("42dA"), "typed into the field");
    screen.press("Backspace Backspace");
    screen.press("Enter");
    assert!(screen.last_log().starts_with("Sending DELETE /api/orders/{id} to"), "{}", screen.last_log());
    assert!(!screen.ui.replays.is_empty(), "it's on its way; how it went comes to the log");
    let Some(Overlay::Requests(view)) = &screen.ui.overlay else { panic!("still in H") };
    assert_eq!(view.tab, super::requests::Tab::Spec, "its answer shows under the list");
    assert!(screen.render(160, 30).contains("sending DELETE /api/orders/42"), "{}", screen.render(160, 30));
    screen.press("Enter");
    assert!(screen.render(160, 30).contains("42"), "the value sent last is remembered");
}

// ---------------------------------------------------------------- branch changes (#104)

#[tokio::test]
async fn what_a_branch_switch_changed_shows_on_the_status_line_and_alt_g_lists_it_with_its_fixes() {
    use lazyrunner_core::run::branch_changes::{Change, Fix};
    let mut screen = screen("branch-changes", json!({}));
    let change = |text: &str, fix| {
        let what = lazyrunner_core::run::branch_changes::What::Settings;
        Change { app: None, what, text: text.into(), short: text.into(), fix, keys: Vec::new() }
    };
    let changes = vec![
        change("Orders appsettings.Development.json (1 key: Db)", None),
        change("1 migration added - M shows them", Some(Fix::Migrations)),
    ];
    screen.controller.branch_changes = Some(("main".into(), "feature/x".into(), changes));
    assert!(screen.frame().contains("· 2 changed"), "{}", screen.frame());
    screen.press("Alt+g");
    let frame = screen.frame();
    assert!(
        frame.contains("main → feature/x") && frame.contains("(1 key: Db)") && frame.contains("Enter: M"),
        "{frame}"
    );
    let status = agent(&mut screen, "status", json!({}), None);
    assert_eq!(status["result"]["branch_changes"]["changes"][1], "1 migration added - M shows them", "{status}");
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none());
}

// ---------------------------------------------------------------- log levels (#101)

#[tokio::test]
async fn alt_l_sets_a_dotnet_apps_log_level_and_its_title_says_so_while_an_npm_app_has_none() {
    let mut screen = screen("log-levels", json!({}));
    let npm = screen.controller.apps.iter().position(|app| !matches!(app.kind, AppKind::Dotnet { .. })).unwrap();
    screen.ui.focus = npm;
    screen.press("Alt+l");
    assert!(screen.ui.overlay.is_none() && screen.last_log().starts_with("Log levels are for .NET apps"));
    screen.ui.focus = 0;
    screen.press("Alt+l");
    insta::assert_snapshot!("log_levels_box", screen.frame());
    let frame = screen.frame();
    assert!(frame.contains("Microsoft.EntityFrameworkCore.Database.Command") && frame.contains("its own"), "{frame}");
    screen.press("h Enter");
    assert_eq!(screen.controller.log_levels(&screen.controller.apps[0].key)[0].level, "Debug");
    assert!(screen.last_log().ends_with("Default at Debug from its next start"), "{}", screen.last_log());
    screen.press("Esc");
    let title = screen.frame().lines().next().unwrap_or_default().to_string();
    assert!(title.contains(&format!("{} · Debug", screen.controller.apps[0].name)), "{title}");
}

#[tokio::test]
async fn set_log_level_raises_a_category_live_its_title_says_so_and_it_goes_back() {
    const EF: &str = "Microsoft.EntityFrameworkCore.Database.Command";
    let mut screen = screen("live-log-level", json!({}));
    let path = screen.temp.join("secrets.json");
    let secrets = "{\n  \"Logging\": { \"LogLevel\": { \"Default\": \"Warning\" } }\n}\n";
    std::fs::write(&path, secrets).unwrap();
    screen.controller.use_sql(std::sync::Arc::new(Silent), std::sync::Arc::new(Silent), path.clone());
    screen.running();
    let set = agent(&mut screen, "set_log_level", json!({ "app": "orders", "category": EF, "level": "debug" }), None);
    assert_eq!(set["result"]["doing"], format!("Orders logs {EF} at Debug for 10 min"), "{set}");
    assert!(set["result"]["note"].as_str().unwrap_or_default().starts_with("Billing reads the same"), "{set}");
    assert_eq!(screen.last_log(), format!("▸ claude-code · sample: Orders logs {EF} at Debug for 10 min"));
    assert!(std::fs::read_to_string(&path).unwrap().contains(&format!("\"Logging:LogLevel:{EF}\": \"Debug\"")));
    screen.ui.now = Instant::now(); // the controller's clock
    let frame = screen.render(240, 30);
    assert!(line_with(&frame, "Orders").contains(" ± log Debug 10m "), "{frame}");
    let status = agent(&mut screen, "status", json!({}), None);
    assert_eq!(status["result"]["live_log_levels"], json!([format!("Orders: {EF} at Debug, 10 min left")]));

    screen.press("Alt+l j t");
    assert_eq!(screen.last_log(), format!("Orders logs {EF} at Information for 10 min"), "the box's t, again");
    screen.ui.now = Instant::now();
    let frame = screen.render(240, 30);
    assert!(line_with(&frame, EF).contains("live Information 10m"), "{frame}");
    screen.press("Esc");

    let reset = agent(&mut screen, "set_log_level", json!({ "app": "Orders", "level": "reset" }), None);
    assert_eq!(reset["result"]["doing"], "takes Orders back to its own log levels", "{reset}");
    assert_eq!(screen.last_log(), format!("Orders' log levels are back: {EF} (put back now)"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), secrets);
    assert!(!screen.render(240, 30).contains("± log"));
    assert!(agent(&mut screen, "status", json!({}), None)["result"].get("live_log_levels").is_none());

    for (args, code, said) in [
        (json!({ "app": "orders", "level": "reset" }), "not_found", "Orders has no live log level"),
        (json!({ "app": "shop", "category": "Default", "level": "Debug" }), "refused", "Shop isn't a .NET app"),
        (json!({ "app": "orders", "category": "a b", "level": "Debug" }), "bad_args", "'a b' isn't a log category"),
        (json!({ "app": "orders", "category": "Default", "level": "loud" }), "bad_args", "\"level\" is one of"),
        (
            json!({ "app": "orders", "category": "Default", "level": "Debug", "minutes": 500 }),
            "bad_args",
            "\"minutes\"",
        ),
        (json!({ "app": "orders", "level": "Debug" }), "bad_args", "which \"category\"?"),
    ] {
        let refused = agent(&mut screen, "set_log_level", args, None);
        assert_eq!(refused["code"], code, "{refused}");
        assert!(refused["error"].as_str().unwrap().starts_with(said), "{refused}");
    }
}

// ---------------------------------------------------------------- restart after a crash (#99)

#[tokio::test]
async fn a_crash_of_an_app_that_restarts_on_crash_counts_down_in_its_title_and_get_status_says_so() {
    let mut screen = screen("crash-restart", json!({}));
    screen.running();
    screen.controller.apps[0].restart_on_crash = true;
    let (key, generation) = (screen.controller.apps[0].key.clone(), screen.controller.states[0].generation);
    let tag = lazyrunner_core::run::Tag::App { key: key.clone(), generation };
    screen.controller.handle(Event::Exited { tag, code: Some(1) });
    assert!(screen.controller.log.iter().any(|entry| entry.text.contains("starts again in 1s (1 of 3 crashes)")));
    screen.ui.now = Instant::now(); // the controller's clock: the wait is still under way
    let frame = screen.render(240, 30);
    assert!(frame.lines().any(|line| line.contains(" ↻ 1 · 1s ")), "the wait in its title: {frame}");
    screen.press("Alt+x");
    let frame = screen.render(240, 30);
    assert!(frame.contains("crashes") && frame.contains("exit 1") && frame.contains("restarting in"), "{frame}");
    screen.press("Esc");
    let status = agent(&mut screen, "status", json!({}), None);
    let restart = status["result"]["apps"][0]["restart"].as_str().unwrap_or_default().to_string();
    assert!(restart.starts_with("restarting in ") && restart.ends_with("(1 of 3)"), "{status}");
    screen.press("s");
    assert!(screen.controller.recovery(&key).is_none(), "s stops the wait");
}

// ---------------------------------------------------------------- repeat (#103)

#[tokio::test]
async fn dot_repeats_the_last_action_on_the_app_it_acted_on_and_the_hints_and_palette_say_what() {
    let mut screen = screen("repeat", json!({}));
    screen.press(".");
    assert!(screen.ui.shake_at.is_some(), "nothing to repeat: the hints shake");
    assert!(screen.last_log().starts_with("Nothing to repeat yet"), "{}", screen.last_log());
    screen.ui.focus = 1;
    let name = screen.controller.apps[1].name.clone();
    screen.press("s");
    screen.press("/ e r r o r Enter Esc");
    let frame = screen.frame();
    assert!(frame.contains(&format!(" .  stop {name}")), "a search isn't repeated; the hint says what is: {frame}");
    screen.ui.focus = 0;
    screen.press(".");
    assert_eq!(screen.ui.focus, 1, "on the app it acted on then");
    assert!(screen.controller.log.iter().any(|entry| entry.text == format!(". stop {name}")));
    screen.press(":");
    let palette = screen.frame();
    let first = palette.lines().find(|line| line.contains("Repeat") || line.contains("Recent")).unwrap_or_default();
    assert!(palette.contains(&format!("Repeat: stop {name}")), "{palette}");
    assert!(first.contains("Recent"), "listed first, under Recent: {palette}");
}

// ---------------------------------------------------------------- the session (#85)

fn resume(screen: &mut Screen, running: &[&str], view: Value) {
    let running = running.iter().map(|key| key.to_string()).collect();
    let (at, branch) = (lazyrunner_core::time::now_rfc3339(), screen.controller.branch.clone());
    screen.controller.resume = Some(lazyrunner_core::run::session::Snapshot { at, branch, running, view });
}

#[tokio::test]
async fn closing_keeps_the_session_and_one_still_to_resume_stays_as_it_was() {
    let mut screen = screen("session-keep", json!({}));
    screen.controller.save_session(json!({ "focus": "billing" }));
    screen.controller.load_session();
    let kept = screen.controller.resume.clone().expect("kept for the next start");
    assert_eq!(kept.view["focus"], "billing");
    assert!(kept.running.is_empty(), "nothing ran");
    screen.controller.save_session(json!({ "focus": "orders" }));
    screen.controller.load_session();
    assert_eq!(screen.controller.resume.as_ref().unwrap().view["focus"], "billing", "not resumed yet: kept as it was");
    let off = self::screen("session-off", json!({ "restoreSession": false }));
    let mut off = off;
    off.controller.save_session(json!({}));
    off.controller.load_session();
    assert!(off.controller.resume.is_none(), "restoreSession off: nothing kept, nothing offered");
}

#[tokio::test]
async fn a_resumed_session_brings_back_the_focus_the_search_and_the_requests_view_with_its_filter() {
    let mut before = screen("session-before", json!({}));
    with_requests(&mut before);
    (before.ui.focus, before.ui.zoom) = (1, true);
    let key = before.controller.apps[1].key.clone();
    let search = super::Search { key: key.clone(), query: "timeout".into(), filter: true, ..super::Search::default() };
    before.ui.search = Some(search);
    before.press("H");
    if let Some(Overlay::Requests(view)) = &mut before.ui.overlay {
        (view.filter, view.errors_only) = ("orders".into(), true);
    }
    before.controller.states[1].scroll = 2;
    let view = super::session::snapshot(&before.ui, &before.controller);
    assert_eq!(view["screen"], "H", "{view}");
    assert_eq!(view["scrolls"][&key], 2, "where its column was scrolled, for a handover: {view}");

    let mut after = screen("session-after", json!({}));
    resume(&mut after, &[], view);
    super::session::restore(&mut after.ui, &mut after.controller, false);
    assert!(after.controller.resume.is_none(), "taken: the next close keeps this session");
    assert_eq!((after.ui.focus, after.ui.zoom), (1, true));
    let search = after.ui.search.as_ref().expect("the search");
    assert_eq!((search.key.as_str(), search.query.as_str(), search.filter), (key.as_str(), "timeout", true));
    let Some(Overlay::Requests(view)) = &after.ui.overlay else { panic!("the requests view again") };
    assert_eq!((view.filter.as_str(), view.errors_only), ("orders", true));
}

#[tokio::test]
async fn an_app_the_profile_no_longer_has_is_left_out_of_the_session_with_a_line() {
    let mut screen = screen("session-gone", json!({}));
    resume(&mut screen, &["orders", "payments"], Value::Null);
    assert_eq!(screen.controller.resumed_apps(), ["orders"]);
    assert!(screen.controller.log.iter().any(|entry| entry.text.contains("Left payments out of the session")));
}

#[tokio::test]
async fn resumed_columns_fade_in_one_after_another_as_their_apps_run() {
    let mut screen = screen("session-fade", json!({}));
    screen.ui.restoring = vec!["orders".into(), "billing".into()];
    screen.running();
    screen.render(160, 30);
    let (orders, billing) = (screen.ui.fades["orders"], screen.ui.fades["billing"]);
    assert!(billing > orders, "one after another");
    assert!(screen.ui.restoring.is_empty() && screen.ui.is_animating(&screen.controller));
    let frame = screen.render(160, 30);
    assert!(frame.contains("Application started."), "{frame}");
    screen.ui.now += Duration::from_secs(2);
    screen.render(160, 30);
    assert!(screen.ui.fades.is_empty(), "done");
}

// ---------------------------------------------------------------- about

/// A fixed list of contributors in the state folder, newer than the one built in - which the repo's workflow keeps
/// changing.
fn with_contributors(screen: &Screen) {
    let dir = &screen.controller.paths().state_dir;
    std::fs::create_dir_all(dir).unwrap();
    let list = json!({ "updated": "2999-01-01", "people": [
        { "login": "momcilovicluka", "name": "Luka Momčilović", "role": "creator · maintainer" },
        { "login": "ognjen004028", "name": "Ognjen Maričić", "prs": 1, "bugs": 2, "ideas": 7, "issues": 9 },
    ] });
    std::fs::write(dir.join("contributors.json"), list.to_string()).unwrap();
}

fn overlay(screen: &Screen) -> Option<&'static str> {
    screen.ui.overlay.as_ref().map(Overlay::kind)
}

#[tokio::test]
async fn the_about_box_shows_the_version_and_who_makes_it_and_opens_its_links() {
    let mut screen = screen("about", json!({}));
    with_contributors(&screen);
    screen.press(", A");
    assert_eq!(overlay(&screen), Some("about"));
    let frame = screen.frame();
    for text in [
        "v<version> · released",
        "Luka Momčilović",
        "Luka Momčilović    creator · maintainer · @momcilovicluka",
        "Ognjen Maričić     1 PR · 2 bug reports · 7 ideas · @ognjen004028",
        "Contributors",
        "Report a bug",
        "made with ♥",
    ] {
        assert!(frame.contains(text), "{text}: {frame}");
    }
    screen.press("b");
    let opened = OPENED.with(|opened| opened.borrow().clone());
    let report = "https://github.com/momcilovicluka/lazyrunner/issues/new?template=bug_report.yml&version=";
    assert!(opened.last().is_some_and(|url| url.starts_with(report)), "{opened:?}");
    assert_eq!(overlay(&screen), Some("about"), "a page leaves the box open");
    assert!(matches!(screen.ui.overlay, Some(Overlay::About { index: 4 })), "the letter's link is highlighted");
    screen.press("Home Down Enter");
    assert_eq!(overlay(&screen), Some("changelog"), "What's new");
}

#[tokio::test]
async fn shift_p_in_the_settings_opens_the_project_profile_in_the_editor() {
    let mut screen = screen("open-profile", json!({ "editor": "auto" }));
    let profile = screen.controller.project.path.clone();
    screen.press(",");
    let tall = screen.render(SIZE.0, SIZE.1 + 10);
    assert!(tall.contains("Open the project profile in your editor"), "{tall}");
    screen.press("P");
    let opened = OPENED.with(|opened| opened.borrow().clone());
    let wanted = profile.display().to_string();
    assert!(opened.last().is_some_and(|it| it.contains(&wanted)), "{opened:?} should open {wanted}");
    assert!(screen.controller.log.back().unwrap().text.starts_with("Opening "), "{:?}", screen.controller.log.back());
}

#[tokio::test]
async fn the_palette_finds_the_about_box_and_a_double_click_opens_a_link() {
    let mut screen = screen("about-palette", json!({}));
    screen.press(": a b o u t Enter");
    assert_eq!(overlay(&screen), Some("about"));
    screen.click(Target::Item(3));
    screen.click(Target::Item(3));
    let opened = OPENED.with(|opened| opened.borrow().clone());
    assert!(opened.last().is_some_and(|url| url.ends_with("/blob/main/LICENSE")), "{opened:?}");
    screen.press("Esc");
    assert_eq!(overlay(&screen), None);
}

#[tokio::test]
async fn the_about_box_on_a_tall_screen_has_its_logo() {
    let mut screen = screen("about-tall", json!({ "reducedMotion": true }));
    with_contributors(&screen);
    screen.press(", A");
    insta::assert_snapshot!(screen.render(SIZE.0, 44));
}

// ---------------------------------------------------------------- the agent channel

fn agent(screen: &mut Screen, op: &str, args: Value, repo: Option<&std::path::Path>) -> Value {
    let repo = repo.map(|repo| repo.display().to_string());
    let request = json!({ "v": crate::agent::PROTOCOL, "op": op, "args": args, "client": "claude-code", "repo": repo });
    crate::agent::handle(&mut screen.ui, &mut screen.controller, &request)
}

/// SQL that answers an agent's query with one row, as the batch writes it: each line its kind, then UTF-16 hex.
struct OneRow;

impl lazyrunner_core::run::sql::Sql for OneRow {
    fn run(&self, _: &str, _: Option<&str>, _: &str, _: &mut dyn FnMut(&str)) -> Result<(), String> {
        Ok(())
    }

    fn read(&self, _: &str, _: Option<&str>, _: &str, _: u32, line: &mut dyn FnMut(&str)) -> Result<(), String> {
        let hex = |text: &str| {
            text.encode_utf16().flat_map(u16::to_le_bytes).map(|byte| format!("{byte:02X}")).collect::<String>()
        };
        line(&format!("N{}", hex(r#"[{"name":"Customer"}]"#)));
        line(&format!("R{}", hex(r#"{"c1":"Ana"}"#)));
        line("E");
        Ok(())
    }

    fn ready(&self) -> Result<(), String> {
        Ok(())
    }
}

#[tokio::test]
async fn query_database_reads_the_database_in_use_and_the_log_says_what_it_reads() {
    let mut screen = screen("agent-query", json!({}));
    let path = screen.temp.join("secrets.json");
    let secrets = "{\n  \"DefaultConnection\": \"Server=localhost;Database=Shop;User Id=reader;Password=s3cret\"\n}\n";
    std::fs::write(&path, secrets).unwrap();
    screen.controller.use_sql(std::sync::Arc::new(OneRow), std::sync::Arc::new(Silent), path);
    let sql = "SELECT TOP 5 Customer\n  FROM Orders ORDER BY Id DESC";
    let started = agent(&mut screen, "query_database", json!({ "sql": sql, "max_rows": 5 }), None);
    assert_eq!(started["result"]["database"], "Shop @ localhost", "{started}");
    assert_eq!(
        screen.last_log(),
        "▸ claude-code · sample: queries Shop (read-only): SELECT TOP 5 Customer FROM Orders ORDER BY Id DESC"
    );
    let id = started["result"]["id"].clone();
    let answer = (0..200)
        .map(|_| {
            std::thread::sleep(Duration::from_millis(10));
            agent(&mut screen, "query_result", json!({ "id": id }), None)
        })
        .find(|answer| answer["result"]["running"] != true)
        .unwrap();
    assert_eq!((answer["result"]["rows"].clone(), answer["result"]["count"].clone()), (json!([["Ana"]]), json!(1)));
    assert!(!answer.to_string().contains("s3cret") && !answer.to_string().contains("reader"), "{answer}");

    let refused = agent(&mut screen, "query_database", json!({ "sql": "UPDATE Orders SET Total = 0" }), None);
    assert_eq!(refused["code"], "refused", "{refused}");
    let unknown = agent(&mut screen, "query_database", json!({ "sql": "SELECT 1", "database": "Billing" }), None);
    assert!(unknown["error"].as_str().unwrap().starts_with("no database 'Billing'"), "{unknown}");
    let too_many = agent(&mut screen, "query_database", json!({ "sql": "SELECT 1", "max_rows": 5000 }), None);
    assert_eq!(too_many["error"], "\"max_rows\" is 1 to 1000");
    assert!(!screen.controller.log.iter().any(|entry| entry.text.contains("UPDATE")), "a refused query isn't logged");
}

#[tokio::test]
async fn follow_mode_shows_what_the_agent_reads_while_your_keys_rest() {
    let mut screen = screen("follow", json!({}));
    let at = screen.ui.now - Duration::from_secs(5);
    let shop = &mut screen.controller.states[2];
    (1..=60).for_each(|n| shop.add_line(&format!("line {n}"), Hue::Gray, at));
    shop.add_line("payment timed out", Hue::Red, at);
    (61..=90).for_each(|n| shop.add_line(&format!("line {n}"), Hue::Gray, at));
    screen.frame();
    screen.press("F");
    assert!(screen.ui.follow.on);
    agent(&mut screen, "logs", json!({ "app": "Shop", "grep": "timed out" }), None);
    assert_eq!((screen.ui.focus, screen.controller.states[2].scroll), (2, 30), "Shop, the line read at the bottom");
    assert!(screen.ui.motion.looked(2, screen.ui.now).is_some_and(|lines| lines.contains("payment timed out")));
    let frame = screen.frame();
    assert!(frame.contains("following claude-code"), "{frame}");
    assert!(frame.contains("read Shop's output matching \"timed out\""), "{frame}");

    screen.press("1 q");
    assert!(screen.ui.focus == 2 && screen.ui.exit.is_none(), "your keys rest");
    agent(&mut screen, "requests", json!({ "errors_only": true }), None);
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Requests(view)) if view.errors_only), "its filters");

    screen.press("F");
    assert!(!screen.ui.follow.on && screen.ui.overlay.is_none());
    assert_eq!((screen.ui.focus, screen.controller.states[2].scroll), (0, 0), "the screen back as it was");
    screen.press("Ctrl+o");
    assert_eq!(screen.ui.focus, 2, "the jump list has where the agent took you");
}

#[tokio::test]
async fn a_key_that_rests_while_following_shakes_and_flashes_the_keys_row_and_its_f_pulses() {
    let mut screen = screen("follow-refused", json!({}));
    screen.ui.motion.enabled = true;
    screen.press("F");
    let keys_row = |screen: &mut Screen| crate::screen::panel::rows(&mut screen.ui, &screen.controller, 80)[2].clone();
    let tile = |screen: &mut Screen| keys_row(screen).into_iter().find(|part| part.text.contains('F')).unwrap();
    let first = tile(&mut screen);
    screen.ui.now += Duration::from_millis(500);
    assert_ne!(format!("{first:?}"), format!("{:?}", tile(&mut screen)), "F pulses while following");
    assert!(crate::screen::follow::animating(&screen.ui), "drawn every frame meanwhile");
    assert_eq!(
        crate::screen::follow::blend((200, 100, 220), (0, 0, 0), 0.85),
        (30, 15, 33),
        "nearly gone at its dimmest"
    );

    screen.press("r");
    assert!(screen.ui.shake_at.is_some(), "the keys row shakes");
    let row = keys_row(&mut screen);
    assert!(row[0].text == " ", "shifted a cell");
    assert!(
        row.iter().skip(1).all(|part| part.bg == Some(crate::screen::theme::C::Magenta)),
        "and flashes purple: {row:?}"
    );
    screen.ui.now += Duration::from_millis(600);
    assert!(
        keys_row(&mut screen)
            .iter()
            .all(|part| part.bg != Some(crate::screen::theme::C::Magenta) || part.text.contains('F')),
        "over"
    );

    screen.press("F");
    assert!(!screen.ui.follow.on);
    screen.ui.now += Duration::from_millis(600);
    assert!(!crate::screen::follow::animating(&screen.ui), "the keys yours again: nothing pulses");
}

#[tokio::test]
async fn follow_agent_follows_an_agents_call_until_you_take_the_keys_back_while_it_works() {
    let mut screen = screen("follow-auto", json!({ "followAgent": true }));
    agent(&mut screen, "status", json!({}), None);
    assert!(screen.ui.follow.on);
    screen.press("F");
    agent(&mut screen, "status", json!({}), None);
    assert!(!screen.ui.follow.on, "not again while it works");
    screen.ui.now += Duration::from_secs(180);
    agent(&mut screen, "status", json!({}), None);
    assert!(screen.ui.follow.on, "its next task, a quiet while later");
}

#[tokio::test]
async fn a_client_that_only_watches_is_never_followed() {
    let mut screen = screen("follow-watcher", json!({ "followAgent": true }));
    for op in ["status", "timeline"] {
        let request =
            json!({ "v": crate::agent::PROTOCOL, "op": op, "args": {}, "client": "dashboard", "follow": false });
        let answer = crate::agent::handle(&mut screen.ui, &mut screen.controller, &request);
        assert_eq!(answer["ok"], true, "{answer}");
    }
    assert!(!screen.ui.follow.on && screen.ui.overlay.is_none(), "neither your keys nor the screen taken");
    assert!(screen.ui.follow.ticker.is_empty(), "nor its calls in the panel");
}

#[tokio::test]
async fn a_client_that_only_watches_is_followed_once_you_pick_it_with_f() {
    let mut screen = screen("follow-watcher-picked", json!({ "followAgent": true }));
    let watch = |screen: &mut Screen| {
        let request = json!({ "v": crate::agent::PROTOCOL, "op": "timeline", "args": {}, "client": "dashboard", "follow": false });
        crate::agent::handle(&mut screen.ui, &mut screen.controller, &request)
    };
    assert_eq!(watch(&mut screen)["ok"], true);
    assert!(!screen.ui.follow.on, "it doesn't start following by itself");
    screen.press("F");
    if !screen.ui.follow.client.starts_with("dashboard") {
        screen.press("F");
    }
    assert!(screen.ui.follow.on && screen.ui.follow.client.starts_with("dashboard"), "{}", screen.ui.follow.client);
    assert_eq!(watch(&mut screen)["ok"], true);
    assert!(!screen.ui.follow.ticker.is_empty(), "picked, its calls move the screen");
}

#[tokio::test]
async fn an_agent_lists_every_action_runs_one_by_its_key_and_presses_keys() {
    let mut screen = screen("agent-drive", json!({}));
    let listed = agent(&mut screen, "actions", json!({}), None);
    let actions = listed["result"]["actions"].as_array().cloned().unwrap_or_default();
    let action = |key: &str| actions.iter().find(|action| action["key"] == key).cloned().unwrap_or_default();
    assert_eq!(action("D")["label"], "Durations", "{listed}");
    assert_eq!(action("q")["needs_confirm"], true);
    let settings = listed["result"]["settings"].as_array().cloned().unwrap_or_default();
    assert!(settings.iter().any(|setting| setting["setting"] == "followAgent" && setting["on"] == false));

    let zoom = agent(&mut screen, "run_action", json!({ "key": "z", "app": "Billing" }), None);
    assert_eq!(zoom["ok"], true, "{zoom}");
    assert!(screen.ui.zoom && screen.ui.focus == 1);
    assert!(screen.last_log().contains("Zoom Billing"), "{}", screen.last_log());
    let quit = agent(&mut screen, "run_action", json!({ "key": "q" }), None);
    assert!(quit["code"] == "needs_confirm" && screen.ui.exit.is_none(), "{quit}");

    let pressed = agent(&mut screen, "press_keys", json!({ "keys": "z :" }), None);
    assert_eq!(pressed["ok"], true, "{pressed}");
    assert!(!screen.ui.zoom && matches!(screen.ui.overlay, Some(Overlay::Palette { .. })));
    assert_eq!(agent(&mut screen, "press_keys", json!({ "keys": "Esc" }), None)["ok"], true, "its own palette");
    screen.press(":");
    let typing = agent(&mut screen, "press_keys", json!({ "keys": "Esc" }), None);
    assert_eq!(typing["code"], "user_typing", "the user's palette: {typing}");
    screen.press("Esc");
    assert_eq!(agent(&mut screen, "press_keys", json!({ "keys": "q" }), None)["code"], "needs_confirm");

    let set = agent(&mut screen, "set_setting", json!({ "setting": "followAgent", "on": true }), None);
    assert_eq!(set["ok"], true, "{set}");
    assert!(screen.controller.setting(Toggle::FollowAgent));
    let install = agent(&mut screen, "install_packages", json!({ "app": "Orders" }), None);
    assert_eq!(install["ok"], false, "Orders is .NET: {install}");
    let kill = agent(&mut screen, "kill_port_holder", json!({}), None);
    assert_eq!(kill["code"], "nothing_to_do");
}

#[tokio::test]
async fn an_agent_reads_the_requests_their_endpoints_and_one_request_in_full() {
    let mut screen = screen("agent-requests", json!({}));
    let empty = agent(&mut screen, "requests", json!({}), None);
    assert!(empty["result"]["hint"].as_str().unwrap().contains("No requests yet"), "{empty}");
    with_requests(&mut screen);
    with_logged_request(&mut screen);
    let ids = |answer: &Value, field: &str| -> Vec<u64> {
        answer["result"]["requests"].as_array().unwrap().iter().map(|row| row[field].as_u64().unwrap()).collect()
    };

    let newest = agent(&mut screen, "requests", json!({ "limit": 2 }), None);
    assert_eq!(ids(&newest, "id"), [5, 4]);
    assert_eq!((newest["result"]["matching"].as_u64(), newest["result"]["next"].as_u64()), (Some(5), Some(5)));
    let failed = agent(&mut screen, "requests", json!({ "errors_only": true, "sort": "slowest" }), None);
    assert_eq!(ids(&failed, "status"), [500, 500]);
    let orders = agent(&mut screen, "requests", json!({ "app": "Orders", "path": "/API/ORDERS/4", "since": 1 }), None);
    assert_eq!(ids(&orders, "id"), [4], "{orders}");
    let summed = agent(&mut screen, "requests", json!({ "endpoints": true }), None);
    let endpoints = summed["result"]["endpoints"].as_array().unwrap();
    let first = &endpoints[0];
    assert_eq!((first["total_ms"].as_f64(), first["errors"].as_u64()), (Some(1530.0), Some(1)), "the most time first");
    let orders = endpoints.iter().find(|row| row["endpoint"] == "/api/orders/{id}").unwrap();
    assert_eq!((orders["count"].as_u64(), orders["p50_ms"].as_f64()), (Some(2), Some(12.4)), "{summed}");
    assert_eq!(agent(&mut screen, "requests", json!({ "sort": "oldest" }), None)["code"], "bad_args");

    let answer = agent(&mut screen, "request", json!({ "id": 5 }), None);
    let one = &answer["result"];
    assert_eq!((one["status"].as_u64(), one["protocol"].as_str()), (Some(500), Some("HTTP/2")), "{answer}");
    assert_eq!(one["sent"]["content_type"], "application/json");
    assert_eq!((one["log"]["known"].as_bool(), one["log"]["count"].as_u64()), (Some(true), Some(4)));
    assert_eq!(one["log"]["possibly_mixed"], true);
    let fourth = one["log"]["text"].as_str().and_then(|text| text.lines().nth(3)).and_then(|line| line.split_once(' '));
    let currency = "      System.InvalidOperationException: Invoice 7 has no currency.";
    assert_eq!(fourth.map(|(_, text)| text), Some(currency), "each line after its number");
    assert_eq!((one["database"]["commands"].as_u64(), one["database"]["total_ms"].as_f64()), (Some(1), Some(1204.0)));
    let unlogged = agent(&mut screen, "request", json!({ "id": 1 }), None);
    assert_eq!(unlogged["result"]["log"]["known"], false);
    assert_eq!(unlogged["result"]["endpoint_stats"]["count"], 2, "GET /api/orders/{{id}} twice");
    assert_eq!(agent(&mut screen, "request", json!({ "id": 99 }), None)["code"], "not_found");
}

#[tokio::test]
async fn an_agent_sends_a_request_again_to_its_running_app_asking_first_when_it_writes() {
    use lazyrunner_core::run::requests::Finished;
    let mut screen = screen("agent-replay", json!({}));
    with_requests(&mut screen);
    let stopped = agent(&mut screen, "replay", json!({ "id": 1 }), None);
    assert!(stopped["error"].as_str().unwrap().starts_with("Orders isn't running"), "{stopped}");
    let orders = screen.controller.apps.iter().position(|app| app.key == "orders").unwrap();
    screen.controller.states[orders].status = AppStatus::Running;
    let get = agent(&mut screen, "replay", json!({ "id": 1, "headers": ["Authorization"] }), None);
    assert_eq!(get["result"]["url"], "http://localhost:47201/api/orders/42", "{get}");
    assert_eq!((get["result"]["method"].as_str(), get["result"]["since"].as_u64()), (Some("GET"), Some(4)));
    assert_eq!(screen.last_log(), "▸ claude-code · sample: send GET /api/orders/42 again (headers Authorization)");
    let post = agent(&mut screen, "replay", json!({ "id": 2, "body_bytes": 9 }), None);
    assert_eq!(post["code"], "needs_confirm", "a POST repeats what it changed: {post}");
    assert!(post["error"].as_str().unwrap().starts_with("sending POST /api/orders again"), "{post}");
    let confirmed = agent(&mut screen, "replay", json!({ "id": 2, "confirm": true, "body_bytes": 9 }), None);
    assert_eq!(confirmed["result"]["method"], "POST", "{confirmed}");
    assert_eq!(screen.last_log(), "▸ claude-code · sample: send POST /api/orders again (a 9-byte body)");

    screen.press("F");
    let waiting = agent(&mut screen, "replayed", json!({ "id": 1, "since": 4 }), None);
    assert_eq!(waiting["result"]["id"], Value::Null, "not logged yet: {waiting}");
    let again = Finished {
        method: "GET".into(),
        path: "/api/orders/42".into(),
        status: 404,
        ms: Some(3.0),
        ..Finished::default()
    };
    screen.controller.requests.add("orders", again, jiff::ZonedDateTime::now());
    let logged = agent(&mut screen, "replayed", json!({ "id": 1, "since": 4 }), None);
    let found = &logged["result"];
    assert_eq!((found["id"].as_u64(), found["status"].as_u64()), (Some(5), Some(404)), "{logged}");
    assert_eq!(found["compare"]["differs"][0], json!({ "what": "status", "this": "404", "baseline": "200" }));
    let Some(Overlay::Requests(view)) = &screen.ui.overlay else { panic!("following, the new request shows") };
    assert_eq!((view.selected, view.details), (5, true));
}

#[tokio::test]
async fn an_agent_waits_for_the_next_request_its_filters_let_through_and_only_one_after_it_began() {
    use lazyrunner_core::run::requests::Finished;
    let mut screen = screen("agent-next-request", json!({}));
    with_requests(&mut screen);
    screen.press("F");
    let wanted = json!({ "path": "/api/orders", "errors_only": true });
    let start = agent(&mut screen, "next_request", wanted.clone(), None);
    assert_eq!(start["result"]["next"], 4, "{start}");
    assert_eq!(
        screen.last_log(),
        "▸ claude-code · sample: waits for your next failing request to /api/orders - reproduce it now"
    );
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Requests(view)) if view.errors_only), "following, the requests");
    let mut since = wanted.clone();
    since["since"] = json!(4);
    let nothing = agent(&mut screen, "next_request", since.clone(), None);
    assert_eq!(nothing["result"]["request"], Value::Null, "the ones before it began don't count: {nothing}");
    agent(&mut screen, "next_request", since.clone(), None);
    let ticker: Vec<&String> = screen.ui.follow.ticker.iter().collect();
    assert_eq!(ticker.last().map(|said| said.as_str()), Some("waits for the next failing request to /api/orders"));
    assert_eq!(ticker.iter().filter(|said| said.starts_with("waits")).count(), 1, "said once: {ticker:?}");

    for (app, method, path, status) in [
        ("billing", "GET", "/api/invoices/7", 500),
        ("orders", "POST", "/api/orders", 500),
        ("orders", "GET", "/api/orders/44", 404),
        ("orders", "GET", "/api/orders/45", 200),
    ] {
        let request =
            Finished { method: method.into(), path: path.into(), status, ms: Some(5.0), ..Finished::default() };
        screen.controller.requests.add(app, request, jiff::ZonedDateTime::now());
    }
    let came = agent(&mut screen, "next_request", since.clone(), None);
    let request = &came["result"]["request"];
    assert_eq!((request["id"].as_u64(), request["method"].as_str()), (Some(6), Some("POST")), "{came}");
    assert_eq!((came["result"]["more"].as_u64(), came["result"]["next"].as_u64()), (Some(1), Some(8)));
    let Some(Overlay::Requests(view)) = &screen.ui.overlay else { panic!("following, the request that came shows") };
    assert_eq!((view.selected, view.details), (6, true));

    let get = agent(&mut screen, "next_request", json!({ "since": 4, "method": "get", "app": "Orders" }), None);
    assert_eq!(get["result"]["request"]["id"], 7, "{get}");
    let billing = agent(&mut screen, "next_request", json!({ "since": 4, "app": "billing" }), None);
    assert_eq!((billing["result"]["request"]["id"].as_u64(), billing["result"]["more"].as_u64()), (Some(5), Some(0)));
    let endpoint = agent(&mut screen, "next_request", json!({ "since": 4, "endpoint": "/api/orders/{id}" }), None);
    assert_eq!((endpoint["result"]["request"]["id"].as_u64(), endpoint["result"]["more"].as_u64()), (Some(7), Some(1)));
    let none = agent(&mut screen, "next_request", json!({ "since": 8 }), None);
    assert_eq!(none["result"]["request"], Value::Null);
    assert_eq!(agent(&mut screen, "next_request", json!({ "app": "nope" }), None)["code"], "bad_args");
}

#[tokio::test]
async fn an_agent_waits_for_the_next_error_in_any_app_or_one() {
    let mut screen = screen("agent-next-error", json!({}));
    let now = screen.ui.now;
    let billing = screen.controller.states.iter().position(|state| state.key == "billing").unwrap();
    screen.controller.states[0].output.push("fail: Orders.Api.Old[0]", now);
    let start = agent(&mut screen, "next_error", json!({}), None);
    let since = start["result"]["next"].clone();
    assert_eq!(since["orders"], screen.controller.states[0].output.total(), "{start}");
    assert_eq!(screen.last_log(), "▸ claude-code · sample: waits for the next error in any app - reproduce it now");
    let asked = json!({ "since": since });
    assert_eq!(agent(&mut screen, "next_error", asked.clone(), None)["result"]["error"], Value::Null, "not one before");

    let later = now + Duration::from_secs(1);
    for line in
        ["info: Request starting", "fail: Orders.Api.Checkout[0]", "      System.InvalidOperationException: empty"]
    {
        screen.controller.states[0].output.push(line, later);
    }
    screen.controller.states[billing].output.push("fail: Billing.Api.Invoices[0]", later + Duration::from_secs(1));
    let came = agent(&mut screen, "next_error", asked.clone(), None);
    let error = &came["result"]["error"];
    assert_eq!(error["app"], "orders", "the first to come: {came}");
    assert_eq!(error["text"], "fail: Orders.Api.Checkout[0]\n      System.InvalidOperationException: empty");
    assert_eq!(error["line"], since["orders"].as_u64().unwrap() + 2);
    assert_eq!(came["result"]["more"], 1);

    let one = agent(&mut screen, "next_error", json!({ "app": "Billing", "since": since }), None);
    assert_eq!(one["result"]["error"]["app"], "billing", "{one}");
    assert_eq!(one["result"]["more"], 0);
    let start = agent(&mut screen, "next_error", json!({ "app": "Billing" }), None);
    assert_eq!(start["result"]["next"].as_object().map(|next| next.len()), Some(1), "{start}");
    assert_eq!(screen.last_log(), "▸ claude-code · sample: waits for the next error in Billing - reproduce it now");
}

#[tokio::test]
async fn a_pages_error_counts_as_an_error_for_the_agent_and_has_a_globe_in_its_column() {
    let mut screen = screen("browser-errors", json!({ "nerdIcons": false }));
    let shop = screen.controller.states.iter().position(|state| state.key == "shop").unwrap();
    let start = agent(&mut screen, "next_error", json!({ "app": "shop" }), None);
    let since = start["result"]["next"].clone();
    let report = r#"lazyrunner-browser {"level":"error","message":"Uncaught TypeError: Cannot read properties of undefined (reading 'id')","stack":"TypeError: Cannot read properties of undefined (reading 'id')\n    at Cart (http://localhost:4200/main.js:3:9)","page":"http://localhost:4200/cart","count":1}"#;
    let generation = screen.controller.states[shop].generation;
    for line in ["Compiled successfully.", report] {
        let tag = lazyrunner_core::run::Tag::App { key: "shop".into(), generation };
        screen.controller.handle(Event::Output { tag, line: line.into() });
    }
    let lines = [
        "browser ✗ Uncaught TypeError: Cannot read properties of undefined (reading 'id')",
        "    at Cart (http://localhost:4200/main.js:3:9)",
        "    page /cart",
    ];
    let error = agent(&mut screen, "errors", json!({ "app": "shop" }), None);
    assert_eq!(error["result"]["text"], lines.join("\n"), "{error}");
    let came = agent(&mut screen, "next_error", json!({ "app": "shop", "since": since }), None);
    assert_eq!(came["result"]["error"]["text"], lines.join("\n"), "{came}");
    let logged = agent(&mut screen, "logs", json!({ "app": "shop", "errors_only": true }), None);
    assert_eq!(logged["result"]["count"], 3, "{logged}");
    let parsed = agent(&mut screen, "logs", json!({ "app": "shop", "errors_only": true, "parsed": true }), None);
    let said = parsed["result"]["text"].as_str().unwrap_or_default();
    assert!(
        said.ends_with(
            "ERR browser Uncaught TypeError: Cannot read properties of undefined (reading 'id') (+1 frames)"
        ),
        "{said}"
    );
    screen.ui.focus = shop;
    let frame = screen.frame();
    assert!(frame.contains("@ browser ✗ Uncaught TypeError") && frame.contains("  (reading 'id')"), "{frame}");
}

#[tokio::test]
async fn an_agent_reads_the_status_and_numbered_logs_and_the_last_error() {
    let mut screen = screen("agent", json!({}));
    let (at, base) = (screen.ui.now, screen.controller.states[0].output.total());
    let lines = [
        "info: Now listening on: http://localhost:47201",
        "fail: Orders.Api.Checkout[0]",
        "      System.InvalidOperationException: the basket is empty",
        r"         at Orders.Api.Checkout.Pay() in C:\src\Checkout.cs:line 42",
        "info: Request finished",
    ];
    for line in lines {
        screen.controller.states[0].output.push(line, at);
    }
    let status = agent(&mut screen, "status", json!({}), None);
    assert_eq!(status["ok"], true, "{status}");
    assert_eq!(status["result"]["apps"][0]["key"], "orders");
    assert_eq!(status["result"]["ui"]["view"], "columns");
    assert_eq!(status["result"]["busy"]["build"], Value::Null);

    let found = agent(&mut screen, "logs", json!({ "app": "Orders", "since": base + 1, "grep": "EXCEPTION" }), None);
    assert_eq!(found["result"]["text"], format!("{} {}", base + 3, lines[2]));
    assert_eq!(found["result"]["next"], base + 5);
    let newest = agent(&mut screen, "logs", json!({ "app": "orders", "limit": 2 }), None);
    let expected = format!("{} {}\n{} {}", base + 4, lines[3], base + 5, lines[4]);
    assert_eq!(newest["result"]["text"], expected, "the newest, oldest first");
    assert_eq!(newest["result"]["truncated"], true, "older lines after since didn't fit");
    let after_a_restart = agent(&mut screen, "logs", json!({ "app": "orders", "since": base + 500 }), None);
    assert_eq!(after_a_restart["result"]["reset"], true);
    assert_eq!(after_a_restart["result"]["count"], base + 5);
    let error = agent(&mut screen, "errors", json!({ "app": "orders" }), None);
    let text = error["result"]["text"].as_str().unwrap();
    assert!(text.starts_with("fail: Orders.Api.Checkout[0]") && text.contains("Checkout.cs:line 42"), "{text}");

    let refused = |answer: &Value| answer["code"].as_str().unwrap_or_default().to_string();
    assert_eq!(refused(&agent(&mut screen, "logs", json!({ "app": "nope" }), None)), "bad_args");
    assert_eq!(refused(&agent(&mut screen, "dance", json!({}), None)), "unknown_op");
    let old = crate::agent::handle(&mut screen.ui, &mut screen.controller, &json!({ "op": "status" }));
    assert_eq!(refused(&old), "protocol_mismatch");
}

#[tokio::test]
async fn an_agents_actions_say_so_in_the_log_and_another_folders_are_refused() {
    let mut screen = screen("agent-act", json!({}));
    let repo = screen.temp.join("repo");
    screen.controller.root = repo.clone();
    let stopped = agent(&mut screen, "stop", json!({ "app": "all" }), Some(&repo.join("services")));
    assert_eq!(stopped["result"]["accepted"], true, "{stopped}");
    assert_eq!(stopped["result"]["ui"]["view"], "columns");
    assert!(screen.controller.log.iter().any(|entry| entry.text == "▸ claude-code · repo: stop every app"));

    let outside = screen.temp.path().to_path_buf();
    let typo = agent(&mut screen, "stop", json!({ "app": ["orders"] }), Some(&repo));
    assert_eq!(typo["code"], "bad_args", "not every app: {typo}");
    let elsewhere = agent(&mut screen, "stop", json!({}), Some(&outside));
    assert_eq!(elsewhere["code"], "wrong_repo", "{elsewhere}");
    let reading_elsewhere = agent(&mut screen, "status", json!({}), Some(&outside));
    assert_eq!(reading_elsewhere["ok"], true, "questions are answered from anywhere");
}

#[tokio::test]
async fn an_agent_in_a_worktree_inside_the_repo_is_refused_not_served_the_repo() {
    let mut screen = screen("agent-worktree", json!({}));
    let repo = screen.temp.join("repo");
    let worktree = repo.join(".claude/worktrees/fix");
    lazyrunner_core::testing::write(worktree.join(".git"), "gitdir: ../../../.git/worktrees/fix");
    std::fs::create_dir_all(worktree.join("services")).unwrap();
    screen.controller.root = repo.clone();
    let refused = agent(&mut screen, "build", json!({ "app": "all" }), Some(&worktree.join("services")));
    assert_eq!(refused["code"], "wrong_repo", "{refused}");
    let why = refused["error"].as_str().or(refused["message"].as_str()).unwrap_or_default();
    assert!(why.contains("worktrees") && why.contains("checkout of its own"), "{refused}");
    let reading = agent(&mut screen, "status", json!({}), Some(&worktree));
    assert_eq!(reading["ok"], true, "questions are still answered");
    std::fs::create_dir_all(repo.join("services")).unwrap();
    let own = agent(&mut screen, "stop", json!({ "app": "all" }), Some(&repo.join("services")));
    assert_eq!(own["result"]["accepted"], true, "the repo's own folders: {own}");
}

// ---------------------------------------------------------------- motion

#[tokio::test]
async fn a_bar_glides_half_the_way_every_100_ms_and_the_clock_flows_between_ticks() {
    let mut screen = screen("glide", json!({}));
    assert_eq!(screen.ui.glide("bar", 0.0), 0.0);
    screen.ui.now += Duration::from_millis(100);
    assert!((screen.ui.glide("bar", 1.0) - 0.5).abs() < 1e-9);
    screen.ui.now += Duration::from_millis(100);
    assert!((screen.ui.glide("bar", 1.0) - 0.75).abs() < 1e-9);
    let (tick, seconds) = (screen.ui.tick(), screen.ui.seconds());
    screen.ui.now += Duration::from_millis(30);
    assert_eq!(screen.ui.tick(), tick, "the same 100 ms step");
    assert!(screen.ui.seconds() > seconds, "but what flows has moved on");
}

// ---------------------------------------------------------------- answering input

#[tokio::test]
async fn a_box_opens_from_its_middle_without_holding_up_its_keys() {
    let mut screen = screen("reveal", json!({}));
    screen.ui.motion.enabled = true;
    screen.frame();
    screen.press(",");
    let box_rows = |frame: &str| frame.lines().filter(|line| line.contains('●') || line.contains('○')).count();
    let opening = screen.frame();
    screen.press("Down");
    assert_eq!(screen.ui.overlay.as_ref().map(Overlay::kind), Some("settings"), "keys act while it opens");
    screen.ui.now += Duration::from_millis(40);
    let partly = screen.frame();
    screen.ui.now += Duration::from_millis(200);
    let open = screen.frame();
    assert!(box_rows(&opening) < box_rows(&partly) && box_rows(&partly) < box_rows(&open), "{partly}");
}

#[tokio::test]
async fn a_box_wipes_closed_over_what_is_back_and_one_another_box_replaced_does_not() {
    let mut screen = screen("box-close", json!({}));
    screen.ui.motion.enabled = true;
    screen.frame();
    screen.press(",");
    screen.frame();
    screen.ui.now += Duration::from_millis(200);
    let box_rows = |frame: &str| frame.lines().filter(|line| line.contains('●') || line.contains('○')).count();
    let open = box_rows(&screen.frame());
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none(), "closed at once: keys act on the columns");
    let closing = screen.frame();
    assert!(closing.contains("─ Settings"), "it wipes closed from its last frame: {closing}");
    screen.ui.now += Duration::from_millis(30);
    let wiping = box_rows(&screen.frame());
    assert!(wiping < open, "{wiping} rows of {open}");
    screen.ui.now += Duration::from_millis(100);
    assert!(!screen.frame().contains("─ Settings"), "and is gone");
    screen.press("x");
    screen.frame();
    screen.ui.now += Duration::from_millis(200);
    screen.frame();
    screen.press("y");
    assert_eq!(screen.ui.overlay.as_ref().map(Overlay::kind), Some("copy"));
    screen.frame();
    assert!(screen.ui.motion.box_closing(screen.ui.now).is_none(), "the menu's action opened a box: no close");
    screen.press("Esc");
    screen.press("x");
    screen.frame();
    screen.ui.now += Duration::from_millis(200);
    screen.frame();
    screen.press("Enter");
    screen.frame();
    let phase = screen.ui.motion.box_closing(screen.ui.now).map(|(_, phase)| phase);
    assert_eq!(phase, Some(super::motion::Closing::Pressed), "Enter chose something: it shows pressed first");
}

#[tokio::test]
async fn a_box_is_drawn_over_its_context_dimmed_and_the_context_isnt_clickable() {
    let mut screen = screen("box-context", json!({}));
    screen.press(",");
    let frame = screen.frame();
    assert!(frame.contains("─ Settings") && frame.contains("Orders"), "the columns behind the box: {frame}");
    let behind =
        |screen: &Screen| screen.ui.hits.iter().any(|hit| matches!(hit.target, Target::Title(_) | Target::Output(_)));
    assert!(!behind(&screen), "what's behind the box can't be clicked");
    screen.ui.behind = Some(Overlay::Migrations { index: 0, picking: None });
    let lines = vec!["Revert 1 migration of Shop?".to_string()];
    let risk = super::migrations::Risk::LosesData;
    screen.ui.overlay = Some(Overlay::Confirm(Box::new(super::migrations::Confirm {
        lines,
        jobs: Vec::new(),
        risk,
        save_point: None,
    })));
    let confirm = screen.frame();
    assert!(
        confirm.contains("MIGRATIONS") && confirm.contains("Revert 1 migration"),
        "over the view it asks about: {confirm}"
    );
    assert!(!behind(&screen));
    let rows = super::migrations::confirm_rows(&screen.ui, 100, 20);
    let top = rows.iter().find(|row| row.iter().any(|part| part.text.contains('┌'))).unwrap();
    assert_eq!(
        top.iter().find(|part| part.text.contains('┌')).map(|part| part.fg),
        Some(super::theme::C::Red),
        "it loses data"
    );
    let keys = rows.iter().flatten().filter(|part| part.text == " y " || part.text == " n ");
    assert_eq!(keys.map(|part| part.bg.is_some()).collect::<Vec<_>>(), [true, true], "y and n as keycaps");
}

#[tokio::test]
async fn zooming_glides_the_focused_column_to_the_whole_width_and_back() {
    let mut screen = screen("zoom-glide", json!({}));
    screen.ui.motion.enabled = true;
    let borders = |frame: &str| frame.lines().next().unwrap_or_default().matches(['┬', '┳']).count();
    assert_eq!(borders(&screen.frame()), 4);
    screen.press("z");
    screen.frame();
    screen.ui.now += Duration::from_millis(40);
    assert_eq!(borders(&screen.frame()), 4, "the others narrow, still there");
    screen.ui.now += Duration::from_millis(200);
    assert_eq!(borders(&screen.frame()), 0, "then only the focused one");
    screen.press("z");
    screen.frame();
    screen.ui.now += Duration::from_millis(40);
    assert_eq!(borders(&screen.frame()), 4, "unzooming, they come back growing");
    screen.ui.now += Duration::from_millis(200);
    screen.frame();
    assert!(!screen.ui.motion.active(screen.ui.now), "settled");
}

#[tokio::test]
async fn an_action_key_lights_its_hint_and_the_apps_title_and_a_setting_flashes_where_it_shows() {
    let mut screen = screen("flash", json!({}));
    screen.ui.motion.enabled = true;
    screen.frame();
    screen.press("s");
    use super::motion::Spot;
    let now = screen.ui.now;
    assert!(screen.ui.motion.lit(&Spot::Hint("s".into()), now).is_some());
    assert!(screen.ui.motion.title_lit(screen.ui.focus, now));
    screen.press("S");
    assert!(screen.ui.motion.title_lit(3, now), "every title");
    screen.press(", f");
    assert!(screen.ui.motion.lit(&Spot::Setting(Toggle::ReducedMotion), now).is_some());
    screen.press("Esc l");
    screen.frame();
    assert!(screen.ui.motion.title_lit(1, screen.ui.now), "the column that got the focus pulses");
}

#[tokio::test]
async fn a_key_ends_the_checklist_and_is_run_and_a_key_ends_the_reload_show() {
    let mut screen = screen("no-waiting", json!({}));
    let startup = Checklist::start(&screen.controller, false, &[], false);
    screen.ui.overlay = Some(Overlay::Checklist(Box::new(startup)));
    assert_eq!(screen.ui.overlay.as_ref().map(Overlay::kind), Some("checklist"));
    screen.press("T");
    assert!(screen.ui.replay.is_some(), "at startup the loop runs T once the checklist is gone");
    screen.press("Esc");
    assert!(screen.ui.replay.take().is_some(), "T still waits; Esc only skips");
    screen.ui.overlay = None; // what the loop does once the skipped checklist is done
    screen.press("Ctrl+R");
    assert!(screen.ui.reload.is_some() || screen.controller.setting(Toggle::ReducedMotion));
    screen.press("j");
    assert!(screen.ui.reload.is_none(), "the show ends at the first key, which still scrolls");
}

#[tokio::test]
async fn r_in_the_checklist_retries_what_failed_and_only_its_close_keys_close_it() {
    let mut screen = screen("checklist-retry-key", json!({}));
    let failed = Item { name: "git".into(), status: Status::Fail, detail: "not found on PATH".into() };
    let mut list = Checklist::fixed(vec![failed], Vec::new(), "checking…");
    list.manual = true;
    list.update(screen.ui.now, &mut screen.controller);
    screen.ui.overlay = Some(Overlay::Checklist(Box::new(list)));
    assert!(screen.frame().contains("Esc closes · r retries git"), "{}", screen.frame());
    screen.press("r");
    let Some(Overlay::Checklist(list)) = &screen.ui.overlay else { panic!("r keeps the checklist open") };
    assert_eq!(list.items[0].status, Status::Pending, "git is checked again");
    assert!(screen.ui.replay.is_none(), "and r isn't run as a key afterwards");
    screen.press("T");
    let Some(Overlay::Checklist(list)) = &screen.ui.overlay else { panic!("another key leaves it open") };
    assert!(!list.skip && screen.ui.replay.is_none(), "and isn't run");
    screen.press("q");
    let Some(Overlay::Checklist(list)) = &screen.ui.overlay else { panic!("closed by the loop") };
    assert!(list.skip, "q closes it");
}

#[tokio::test]
async fn the_doctor_opened_by_hand_moves_with_j_and_down_at_once_and_once_it_settles() {
    let mut screen = screen("doctor-keys-at-once", json!({}));
    screen.press(", r");
    let picked = |screen: &Screen| match &screen.ui.overlay {
        Some(Overlay::Checklist(list)) => (list.selected, list.skip),
        _ => panic!("the doctor stays open"),
    };
    let first = picked(&screen).0;
    screen.press("j");
    let (moved, skip) = picked(&screen);
    assert!(!skip && moved != first, "j right away moves the pick, it doesn't close the doctor");
    screen.press("Down k Up");
    assert!(!picked(&screen).1, "nor Down, k or Up");
    for _ in 0..400 {
        let Some(Overlay::Checklist(list)) = &mut screen.ui.overlay else { break };
        if list.is_holding() {
            break;
        }
        list.update(screen.ui.now, &mut screen.controller);
        std::thread::sleep(Duration::from_millis(25));
    }
    let (before, _) = picked(&screen);
    screen.press("Down");
    let (after, skip) = picked(&screen);
    assert!(!skip && after != before, "settled, Down still moves it");
    screen.press("Esc");
    assert!(picked(&screen).1, "Esc closes it");
}

#[tokio::test]
async fn s_cancels_a_build_from_inside_the_settings_menu_which_stays_open() {
    use lazyrunner_core::run::Tag;
    use lazyrunner_core::run::child::{Child, Spec};
    use lazyrunner_core::run::controller::ToolJob;
    let mut screen = screen("menu-cancel-build", json!({}));
    let (program, flag, wait) =
        if cfg!(windows) { ("cmd", "/C", "ping -n 30 127.0.0.1 > nul") } else { ("sh", "-c", "sleep 30") };
    let spec = Spec {
        program: program.into(),
        args: vec![flag.into(), wait.into()],
        dir: std::env::temp_dir(),
        env: Vec::new(),
    };
    let key = screen.controller.apps[0].key.clone();
    let (events, _keep) = tokio::sync::mpsc::unbounded_channel();
    let child = Child::spawn(&spec, Tag::Build { key: key.clone(), job: 1 }, events, None).unwrap();
    screen.controller.building = Some(ToolJob {
        key,
        id: 1,
        child,
        started: screen.ui.now,
        lines: Vec::new(),
        done: 0,
        total: 0,
        warnings: 0,
        start_after: false,
        what: "dotnet build",
    });
    screen.press(", r");
    assert!(screen.last_log().starts_with("Building - press S to cancel it first"), "{}", screen.last_log());
    screen.press("S");
    assert!(screen.controller.building.is_none(), "S cancels the build");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Settings { .. })), "and the menu stays open");
    screen.press("r");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Checklist(_))), "so r runs the checklist right away");
}

#[tokio::test]
async fn u_in_the_about_box_checks_for_an_update_right_there() {
    let mut screen = screen("about-update", json!({ "autoUpdate": false }));
    screen.press(", A u");
    assert!(matches!(screen.ui.overlay, Some(Overlay::About { .. })), "the box stays open");
    let deadline = Instant::now() + Duration::from_secs(10);
    while screen.ui.update_check.as_ref().is_some_and(|check| check.status.is_none()) && Instant::now() < deadline {
        assert_eq!(super::about::poll_update(&mut screen.ui, &mut screen.controller), None, "nothing installed");
        std::thread::sleep(Duration::from_millis(20));
    }
    let frame = screen.frame();
    assert!(frame.contains("↳ - v<version> · auto-update off"), "{frame}");
    assert!(screen.last_log().starts_with("lazyrunner: v"), "{}", screen.last_log());

    screen.press("Esc , A");
    assert!(screen.ui.update_check.is_none(), "reopened, the box starts without the old outcome");
}

#[tokio::test]
async fn the_menus_wrap_around_at_their_ends() {
    let mut screen = screen("menus-wrap", json!({}));
    let settings = |screen: &Screen| match &screen.ui.overlay {
        Some(Overlay::Settings { index }) => *index,
        _ => panic!("the settings menu is open"),
    };
    screen.press(", k");
    let count = super::overlays::menu_items(&screen.ui, &screen.controller).len();
    assert_eq!(settings(&screen), count - 1, "up from the first item: the last");
    screen.press("j");
    assert_eq!(settings(&screen), 0, "down from the last: the first");

    screen.press("Esc t Up");
    let Some(Overlay::Themes { index, .. }) = &screen.ui.overlay else { panic!("the theme picker is open") };
    assert_eq!(*index, screen.ui.themes.len() + 1, "the theme picker too, past its Dark and Light headings");
    screen.press("Down");
    let Some(Overlay::Themes { index, .. }) = &screen.ui.overlay else { panic!("the theme picker is open") };
    assert_eq!(*index, 0);

    screen.press("Esc , A k");
    let Some(Overlay::About { index }) = screen.ui.overlay else { panic!("the About box is open") };
    assert!(index > 0, "and the About box's links");
    screen.press("j");
    assert!(matches!(screen.ui.overlay, Some(Overlay::About { index: 0 })));
}

#[tokio::test]
async fn a_selected_row_keeps_its_key_and_label_and_scrolls_only_its_hint() {
    let mut screen = screen("rows-tail", json!({}));
    let parts = [" f  💡  ", "Suggest a feature  ", "the feature form, for your idea"];
    let row = screen.ui.scrolling_parts(&parts, 44);
    assert!(row.starts_with(" f  💡  Suggest a feature  the feature"), "{row:?}");
    screen.ui.now += Duration::from_secs(3);
    let later = screen.ui.scrolling_parts(&parts, 44);
    assert!(later.starts_with(" f  💡  Suggest a feature  ") && later.trim_end().ends_with("your idea"), "{later:?}");
    let tight = screen.ui.scrolling_parts(&parts, 24);
    assert!(tight.starts_with(" f  💡  Sugg"), "too narrow for the label: all after the key scrolls: {tight:?}");
    assert_eq!(screen.ui.scrolling_parts(&[" f  ", "Short  ", "fits"], 40).trim_end(), " f  Short  fits");
}

#[tokio::test]
async fn a_long_row_widens_its_box_and_a_selected_one_still_too_long_scrolls() {
    let mut screen = screen("menus-long", json!({}));
    let label = "L opens the git tool beside lazyrunner (Windows Terminal)";
    screen.press(",");
    assert!(screen.frame().contains(label), "the box makes room for it: {}", screen.frame());
    let at =
        super::overlays::menu_items(&screen.ui, &screen.controller).iter().position(|item| item.key == "g").unwrap();
    if let Some(Overlay::Settings { index }) = &mut screen.ui.overlay {
        *index = at;
    }
    let narrow = screen.render(64, 32);
    assert!(narrow.contains("L opens the git tool") && !narrow.contains("(Windows Terminal)"), "{narrow}");
    assert!(screen.ui.is_animating(&screen.controller), "it scrolls, so frames keep coming");
    screen.ui.now += Duration::from_secs(3);
    let later = screen.render(64, 32);
    assert!(later.contains("(Windows Terminal)"), "then it shows its end: {later}");
    screen.press("k");
    screen.frame();
    assert!(screen.ui.marquees.borrow().is_empty(), "a row that fits doesn't scroll");
}

#[tokio::test]
async fn f_filters_the_focused_column_by_level_and_says_what_it_hides() {
    use lazyrunner_core::output::LevelFilter;
    let mut screen = screen("level-filter", json!({}));
    let at = screen.ui.now - Duration::from_secs(5);
    let key = screen.controller.states[0].key.clone();
    for (line, hue) in [
        ("info: Orders.Api[0]", Hue::Cyan),
        ("      Listing orders", Hue::Gray),
        ("fail: Orders.Api[1]", Hue::Red),
        ("      System.TimeoutException: payment provider", Hue::Red),
        ("warn: Orders.Api[2]", Hue::Yellow),
        ("dbug: Orders.Cache[3]", Hue::DarkGray),
    ] {
        screen.controller.states[0].add_line(line, hue, at);
    }
    screen.press("z f");
    assert_eq!(screen.controller.states[0].filter, LevelFilter::Errors);
    let frame = screen.frame();
    assert!(frame.contains("System.TimeoutException") && !frame.contains("Listing orders"), "{frame}");
    assert!(frame.contains("errors only · 4 lines hidden - f shows all"), "{frame}");
    assert_eq!(screen.controller.config["apps"][&key]["filter"], "errors", "kept for next time");
    assert!(screen.last_log().contains("errors only (f: warnings and errors)"), "{}", screen.last_log());

    screen.press("f");
    let frame = screen.frame();
    assert!(frame.contains("warn: Orders.Api[2]") && !frame.contains("Listing orders"), "{frame}");
    screen.press("f");
    let frame = screen.frame();
    assert!(frame.contains("Listing orders") && !frame.contains("Orders.Cache"), "info and up: {frame}");

    screen.controller.states[0].scroll = 1;
    screen.controller.states[0].add_line("      Listing more orders", Hue::Gray, at);
    assert_eq!(screen.controller.states[0].scroll, 2, "a line it shows: the scrolled-back view stays put");
    screen.controller.set_level_filter(&key, LevelFilter::Errors);
    screen.controller.states[0].scroll = 1;
    screen.controller.states[0].add_line("      Listing yet more", Hue::Gray, at);
    assert_eq!(screen.controller.states[0].scroll, 1, "a line it hides doesn't move it");

    screen.press("f f f");
    assert_eq!(screen.controller.states[0].filter, LevelFilter::All);
    assert!(screen.frame().contains("Orders.Cache") && !screen.frame().contains("hidden - f shows all"));
    assert!(screen.controller.config["apps"][&key].get("filter").is_none(), "all lines: nothing saved");
}

/// Orders' column with two runs: the first logged an Orders error, the second a Billing error, a warning and a new
/// line; the rest both logged. The second run's first line.
fn two_runs(screen: &mut Screen) -> u64 {
    use lazyrunner_core::run::app::AppState;
    use lazyrunner_core::run::diff::Digest;
    let at = screen.ui.now - Duration::from_secs(5);
    let add = |state: &mut AppState, lines: &[(&str, Hue)]| {
        for (text, hue) in lines {
            state.add_line(text, *hue, at);
        }
    };
    let state = &mut screen.controller.states[0];
    state.reset_for_start();
    add(
        state,
        &[
            ("info: Now listening on: http://localhost:5001", Hue::Cyan),
            ("fail: Orders.Api[0]", Hue::Red),
            ("      Invoice 7 has no currency.", Hue::Red),
            ("info: Application started.", Hue::Cyan),
        ],
    );
    state.previous = Some(Digest::of(&state.output, state.run_from));
    state.reset_for_start();
    add(
        state,
        &[
            ("info: Now listening on: http://localhost:5002", Hue::Cyan),
            ("warn: The cache is cold", Hue::Yellow),
            ("fail: Billing.Api[0]", Hue::Red),
            ("      Payment 9 was declined.", Hue::Red),
            ("info: Application started.", Hue::Cyan),
            ("info: Seeded the orders", Hue::Cyan),
        ],
    );
    state.run_from
}

#[tokio::test]
async fn alt_d_dims_what_the_last_run_printed_too_and_counts_and_steps_through_whats_new() {
    let mut screen = screen("diff", json!({}));
    let from = two_runs(&mut screen);
    screen.press("z Alt+d");
    let frame = screen.frame();
    assert!(frame.contains("Δ +1 new error · +1 new warning · 1 fixed · 1 new line"), "{frame}");
    assert!(frame.contains("▲fail: Billing.Api[0]") && frame.contains("│      Payment 9"), "{frame}");
    assert!(frame.contains("●info: Seeded the orders") && frame.contains(" info: Application started."), "{frame}");
    let at = |screen: &Screen| super::diff::view(&screen.ui, &screen.controller.states[0]).and_then(|view| view.at);
    screen.press("n");
    assert_eq!(at(&screen), Some(from + 2), "n: the newest new error or warning above the bottom, Billing's");
    screen.press("n");
    assert_eq!(at(&screen), Some(from + 1), "then the warning");
    screen.press("n");
    assert_eq!(at(&screen), Some(from + 2), "round again");
    screen.press("Enter");
    assert!(screen.frame().contains("  ✓ fail: Orders.Api[0]"), "Enter lists what was fixed: {}", screen.frame());
    screen.press("Enter");
    assert!(!screen.frame().contains("✓ fail: Orders.Api[0]"), "and hides it again: {}", screen.frame());
    screen.press("Alt+d");
    assert!(!screen.frame().contains('Δ'), "{}", screen.frame());
}

#[tokio::test]
async fn a_run_with_new_errors_keeps_out_of_the_panel_and_its_number_shows_them() {
    let mut screen = screen("diff-chip", json!({}));
    let from = two_runs(&mut screen);
    let key = screen.controller.states[0].key.clone();
    assert!(!screen.frame().contains("Orders +1 new error"), "its column and E say it, not the panel");
    screen.press("l 1");
    assert_eq!(screen.ui.focus, 0);
    let view = super::diff::view(&screen.ui, &screen.controller.states[0]).expect("diff mode on");
    assert_eq!(view.at, Some(from + 1), "on the first new error or warning");
    screen.press("Alt+d");
    screen.press("1");
    assert!(!super::diff::is_on(&screen.ui, &key), "1 only focuses Orders again");
}

#[tokio::test]
async fn without_an_earlier_run_alt_d_says_so_and_quitting_keeps_the_run_for_the_next_one() {
    let mut screen = screen("diff-first", json!({}));
    let at = screen.ui.now - Duration::from_secs(5);
    let state = &mut screen.controller.states[0];
    state.reset_for_start();
    state.add_line("info: Application started.", Hue::Cyan, at);
    let key = state.key.clone();
    screen.press("z Alt+d");
    assert!(screen.frame().contains("Δ nothing to compare with yet"), "{}", screen.frame());
    screen.controller.shutdown();
    let kept = lazyrunner_core::run::diff::load(screen.controller.state_folder());
    let started = lazyrunner_core::output::shape("info: Application started.");
    assert!(kept.get(&key).is_some_and(|run| run.shapes.contains(&started)), "{kept:?}");
}

#[tokio::test]
async fn m_marks_lines_brackets_jump_between_them_and_the_marks_box_lists_them() {
    let mut screen = screen("marks", json!({}));
    let at = screen.ui.now - Duration::from_secs(5);
    for n in 1..=60 {
        screen.controller.states[0].add_line(&format!("line {n}"), Hue::Gray, at);
    }
    screen.press("z m");
    assert_eq!(screen.controller.states[0].marks, [60], "following: the newest line");
    assert!(screen.last_log().starts_with("Marked Orders: line 60"), "{}", screen.last_log());
    screen.controller.states[0].scroll = 30;
    screen.press("m");
    assert_eq!(screen.controller.states[0].marks, [30, 60], "scrolled back: the line at the bottom");
    assert!(screen.frame().contains("▌line 30"), "{}", screen.frame());
    screen.press("]");
    assert!(screen.frame().contains("▌line 60"), "] to the newer mark: {}", screen.frame());
    screen.press("[");
    assert!(screen.frame().contains("▌line 30"), "[ back to the older one: {}", screen.frame());

    screen.press("'");
    let frame = screen.frame();
    assert!(frame.contains("Marks") && frame.contains("line 30") && frame.contains("line 60"), "{frame}");
    screen.press("d");
    assert_eq!(screen.controller.states[0].marks, [60], "d unmarks");
    screen.press("Esc");
    screen.controller.states[0].scroll = 30;
    screen.press("m m");
    assert_eq!(screen.controller.states[0].marks, [60], "m again unmarks");
    screen.controller.states[0].reset_for_start();
    assert!(screen.controller.states[0].marks.is_empty(), "a new run, its output over again");
    screen.press("'");
    let empty = screen.frame();
    assert!(empty.contains("No marks yet.") && empty.contains("m marks the line"), "{empty}");
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none());
}

#[tokio::test]
async fn a_mark_takes_a_note_and_y_copies_the_marks_as_a_timeline() {
    let mut screen = screen("mark-notes", json!({}));
    let at = screen.ui.now - Duration::from_secs(5);
    screen.controller.states[1].add_line("Retrying the payment", Hue::Gray, at + Duration::from_secs(1));
    screen.controller.states[0].add_line("Request timed out", Hue::Gray, at);
    screen.press("2 m 1 m '");
    screen.press("a q u i t Backspace Backspace Backspace Backspace t i m e o u t Space f i r s t");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Marks { .. })), "q types while a note is written");
    assert!(screen.frame().contains("note: timeout first"), "{}", screen.frame());
    screen.press("Enter");
    let notes: Vec<&String> = screen.controller.states[0].notes.values().collect();
    assert_eq!(notes, ["timeout first"], "the oldest mark first: Orders'");
    assert!(screen.frame().contains("timeout first · Request timed out"), "{}", screen.frame());

    screen.press("y");
    let timeline = copied().pop().unwrap_or_default();
    let lines: Vec<&str> = timeline.lines().collect();
    assert_eq!(lines.len(), 2, "{timeline}");
    assert!(lines[0].ends_with("  Orders  timeout first - Request timed out"), "{timeline}");
    assert!(lines[1].ends_with("  Billing  Retrying the payment"), "{timeline}");
    assert!(screen.last_log().starts_with("Copied 2 marks as a timeline"), "{}", screen.last_log());

    screen.press("a Esc d");
    assert!(screen.controller.states[0].marks.is_empty() && screen.controller.states[0].notes.is_empty());
}

#[tokio::test]
async fn ctrl_o_jumps_back_to_where_you_were_and_alt_right_forward_again() {
    let mut screen = screen("jumps", json!({}));
    let at = screen.ui.now - Duration::from_secs(5);
    for n in 1..=200 {
        screen.controller.states[0].add_line(&format!("line {n}"), Hue::Gray, at);
    }
    screen.frame();
    screen.press("k k");
    assert_eq!(screen.ui.jumps.count(), None, "a line or two isn't a jump");
    screen.press("g g");
    let oldest = screen.controller.states[0].scroll;
    assert!(oldest > 2 && screen.ui.jumps.count() == Some((1, 1)), "gg is: {:?}", screen.ui.jumps.count());
    assert!(screen.frame().contains("↶ 1/1"), "{}", screen.frame());

    screen.press("Ctrl+o");
    assert_eq!(screen.controller.states[0].scroll, 2, "back where gg left");
    screen.press("Alt+Right");
    assert_eq!(screen.controller.states[0].scroll, oldest, "and forward again");

    screen.press("H");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))));
    screen.press("Alt+Left");
    assert!(screen.ui.overlay.is_none() && screen.controller.states[0].scroll == oldest, "the view was a jump");
    screen.press("Alt+Right");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))), "forward opens it again");

    screen.press("Esc G Ctrl+o");
    screen.controller.states[0].output = lazyrunner_core::output::Output::new(10);
    screen.press("Ctrl+o");
    assert!(screen.last_log().starts_with("Nowhere to jump back to"), "{}", screen.last_log());
    assert!(screen.controller.log.iter().any(|entry| entry.text.starts_with("Skipped a place")), "the gone one");
}

/// What `, A z g` writes: each file's name and text, and the line the log says about it.
fn diagnostics(screen: &mut Screen) -> (Vec<(String, String)>, Hue, String) {
    use std::io::Read as _;
    screen.press(", A z g");
    let said = screen.ui.replays.pop().expect("writing in the background").recv_timeout(Duration::from_secs(60));
    let (hue, line) = said.expect("it finishes");
    assert_eq!(hue, Hue::Green, "{line}");
    let path = crate::screen::bundle::written(&line).expect("where it is");
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).expect("the zip")).expect("a zip");
    let files = (0..zip.len())
        .map(|index| {
            let mut file = zip.by_index(index).expect("a file");
            let mut text = String::new();
            file.read_to_string(&mut text).expect("text");
            (file.name().expect("a name").into_owned(), text)
        })
        .collect();
    (files, hue, line)
}

#[tokio::test]
async fn the_diagnostics_zip_holds_nothing_of_the_project() {
    let config = json!({
        "githubToken": "gh-s3cret",
        "editor": r"C:\Tools\Acme\edit.exe",
        "databaseSwitched": { "AcmeProd @ sql.acme.example": "2026-11-24" },
    });
    let mut screen = screen("diagnostics-private", config);
    screen.controller.branch = "feature/acme-merger".into();
    screen.controller.db_label = Some("AcmeProd @ sql.acme.example".into());
    screen.controller.root = PathBuf::from(r"D:\Acme\Rocket");
    let at = screen.ui.now - Duration::from_secs(5);
    screen.controller.states[0].add_line("Merging Acme with Umbrella for 4M", Hue::Gray, at);
    let app = screen.controller.apps[0].name.clone();
    for (line, hue) in [
        ("▸ claude-code · Rocket: queries AcmeProd (read-only): SELECT Email FROM Users", Hue::Magenta),
        ("    MergerPlan.cs(10,26): error CS0234: 'Umbrella' does not exist", Hue::Red),
        (r"✗ Couldn't read D:\Acme\Rocket\plan.json: Password=hunter2;", Hue::Red),
        ("✗ Acme.Billing.UnitTests - 1 failed, see https://acme.example/builds/7", Hue::Red),
        ("Switched to feature/acme-merger, on AcmeProd, told jo@acme.example", Hue::Cyan),
        ("Switching to lazyrunner v1.209.0 - the apps keep running", Hue::Cyan),
    ] {
        screen.controller.add_log(line, hue);
    }
    screen.controller.add_log(format!("● {app} is listening on :5000 - up in 7s"), Hue::Green);
    let (files, ..) = diagnostics(&mut screen);
    for (name, text) in &files {
        let lower = text.to_lowercase();
        for secret in ["acme", "rocket", "umbrella", "merger", "hunter2", "s3cret", "select", "orders", "billing"] {
            assert!(!lower.contains(secret), "{name} says {secret}: {text}");
        }
    }
    let log = &files.iter().find(|(name, _)| name == "lazyrunner.log").expect("the log").1;
    assert!(log.contains("Switching to lazyrunner v1.209.0 - the apps keep running"), "what matters is left: {log}");
    assert!(log.contains("● <app 1> is listening on :5000 - up in 7s"), "{log}");
    assert!(log.contains("▸ claude-code: queries …"), "{log}");
}

#[tokio::test]
async fn the_diagnostics_zip_says_what_lazyrunner_was_doing() {
    let mut screen = screen("diagnostics", json!({ "autoUpdate": true }));
    screen.controller.states[0].status = lazyrunner_core::run::app::Status::Running;
    screen.ui.switch_to = Some("9.9.9".into());
    screen.press("T");
    let (files, hue, line) = diagnostics(&mut screen);
    let path = crate::screen::bundle::written(&line).expect("where it is").to_string();
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["about.txt", "settings.json", "profile.json", "lazyrunner.log"]);
    let read = |name: &str| &files.iter().find(|(each, _)| each == name).expect("in it").1;
    let about = read("about.txt");
    let version = format!("lazyrunner {}", lazyrunner_core::changelog::VERSION);
    for said in [
        version.as_str(),
        "auto-update: on",
        "update: v9.9.9 installed, switching to it - waits for a quiet moment",
        "screen: tests",
        "app 1 (dotnet): running",
        "Left out:",
        "git: ",
    ] {
        assert!(about.contains(said), "{said}: {about}");
    }
    assert!(read("settings.json").contains("\"autoUpdate\": true"), "{}", read("settings.json"));
    assert!(read("profile.json").contains("\"type\": \"dotnet\""), "{}", read("profile.json"));

    screen.controller.add_log(line.clone(), hue);
    screen.frame();
    let hit = screen.ui.hits.iter().find(|hit| matches!(hit.target, Target::Reveal(_))).expect("the path, a link");
    let (x, y) = (hit.x, hit.y);
    screen.click_at(x, y);
    assert!(OPENED.with(|opened| opened.borrow().is_empty()), "a plain click opens nothing by default");
    screen.alt_click_at(x, y);
    assert_eq!(OPENED.with(|opened| opened.borrow().clone()), [format!("reveal {path}")]);
    assert!(screen.last_log().starts_with("Showing lazyrunner-diagnostics-"), "{}", screen.last_log());
}

#[tokio::test]
async fn a_held_key_acts_once_but_moving_and_typing_repeat() {
    use KeyEventKind::{Press, Release};
    let mut screen = screen("held", json!({}));
    let reduced = screen.controller.setting(Toggle::ReducedMotion);
    assert!(screen.event(',', Press) && !screen.event(',', Release));
    assert!(screen.event('f', Press));
    assert!(!screen.event('f', Press) && !screen.event('f', Press), "its repeats");
    assert_ne!(screen.controller.setting(Toggle::ReducedMotion), reduced, "toggled once");
    screen.event('f', Release);
    assert!(screen.event('f', Press), "pressed again");
    assert_eq!(screen.controller.setting(Toggle::ReducedMotion), reduced);
    screen.event('f', Release);

    screen.press("Esc");
    assert!(screen.event('j', Press) && screen.event('j', Press), "scrolling repeats");
    assert!(screen.event('l', Press) && screen.event('l', Press), "so does moving between columns");
    screen.press("/");
    assert!(screen.event('e', Press) && screen.event('e', Press) && screen.event('e', Press), "typing");
    assert_eq!(screen.ui.search.as_ref().map(|search| search.query.as_str()), Some("eee"));
}

#[tokio::test]
async fn a_spinner_of_your_own_spins_where_lazyrunners_would() {
    let mut screen = screen("spinner", json!({ "spinner": { "frames": ["◐", "◓", "◑", "◒"], "rate": 50 } }));
    super::spinner::refresh(&mut screen.ui, &mut screen.controller);
    assert!(screen.ui.spinner.custom);
    assert_eq!(super::columns::spinner(&screen.ui), ["◐", "◓", "◑", "◒"][(10_000 / 50) % 4]);

    screen.controller.states[0].status = lazyrunner_core::run::app::Status::Running;
    screen.press("z");
    let frame = screen.frame();
    assert!(frame.contains("◐ starting") || frame.contains("◐ compiling"), "starting spins it too: {frame}");

    screen.controller.config["spinner"] = json!({ "frames": [] });
    super::spinner::refresh(&mut screen.ui, &mut screen.controller);
    assert!(screen.last_log().contains("using lazyrunner's own"), "{}", screen.last_log());
    assert!(!screen.ui.spinner.custom);
    let logged = screen.controller.log.len();
    super::spinner::refresh(&mut screen.ui, &mut screen.controller);
    assert_eq!(screen.controller.log.len(), logged, "said once");
}

#[tokio::test]
async fn the_rail_maps_where_the_errors_are_and_a_click_jumps_there() {
    let mut screen = screen("rail", json!({}));
    let at = screen.ui.now - Duration::from_secs(5);
    let state = &mut screen.controller.states[0];
    state.output = lazyrunner_core::output::Output::new(1000);
    for n in 0..400 {
        let (text, hue) = if n == 10 { ("fail: boom".to_string(), Hue::Red) } else { (format!("line {n}"), Hue::Gray) };
        state.add_line(&text, hue, at);
    }
    let frame = screen.frame();
    assert!(!frame.contains("fail: boom") && frame.contains("█"), "{frame}");
    let top = screen
        .ui
        .hits
        .iter()
        .filter(|hit| matches!(hit.target, Target::Rail { column: 0, .. }))
        .min_by_key(|hit| hit.y)
        .map(|hit| (hit.x, hit.y, hit.target))
        .expect("a rail");
    screen.ui.hover = Some(top.2);
    let hovered = screen.frame();
    assert!(hovered.contains(" fail: boom "), "the pointer on it previews the error: {hovered}");
    screen.ui.hover = None;
    screen.click_at(top.0, top.1);
    assert!(screen.controller.states[0].scroll > 300, "{}", screen.controller.states[0].scroll);
    assert!(screen.frame().contains("fail: boom"), "{}", screen.frame());
    assert!(screen.frame().contains('⡇'), "ordinary rows are dotted by how fast they came: {}", screen.frame());

    let bottom = screen
        .ui
        .hits
        .iter()
        .filter(|hit| matches!(hit.target, Target::Rail { column: 0, .. }))
        .max_by_key(|hit| hit.y)
        .map(|hit| (hit.x, hit.y))
        .expect("a rail");
    let drag = crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Drag(crossterm::event::MouseButton::Left),
        column: bottom.0,
        row: bottom.1,
        modifiers: KeyModifiers::NONE,
    };
    assert!(mouse::wanted(&drag) && mouse::handle(&mut screen.ui, &mut screen.controller, drag));
    assert!(
        screen.controller.states[0].scroll < 20,
        "dragged down to the newest: {}",
        screen.controller.states[0].scroll
    );
}

#[tokio::test]
async fn the_audit_view_opens_on_the_worst_app_lists_its_packages_and_copies_the_fix() {
    use lazyrunner_core::run::audit::{Advisory, Fix, Package, Severity};
    let mut screen = screen("audit", json!({}));
    let package = |name: &str, current: &str, latest: &str, severity: Option<Severity>| Package {
        name: name.into(),
        current: current.into(),
        wanted: Some(current.into()),
        latest: Some(latest.into()),
        direct: true,
        severity,
        advisories: Vec::new(),
        fix: None,
        ..Package::default()
    };
    let mut json_lib = package("Example.Json", "12.0.1", "13.0.4", Some(Severity::High));
    json_lib.advisories = vec![Advisory {
        id: "GHSA-aaaa-bbbb-cccc".into(),
        url: "https://github.com/advisories/GHSA-aaaa-bbbb-cccc".into(),
        title: String::new(),
        severity: Severity::High,
        range: String::new(),
    }];
    json_lib.fix = Some(Fix { package: "Example.Json".into(), version: "13.0.4".into(), major: true });
    let old = package("Example.Old", "1.0.0", "1.2.0", None);
    let (first, second) = (screen.controller.apps[0].key.clone(), screen.controller.apps[1].key.clone());
    screen.controller.handle(Event::Audit { key: first, result: Ok(vec![old.clone()].into()) });
    screen.controller.handle(Event::Audit { key: second, result: Ok(vec![json_lib, old].into()) });
    assert!(!screen.frame().contains("! 1 high"), "no badge in its title: A says it: {}", screen.frame());
    screen.press("A");
    let Some(Overlay::Audit { app, .. }) = &screen.ui.overlay else { panic!("the audit view is open") };
    assert_eq!(*app, 1, "it opens on the app with the worst finding");
    screen.press("l");
    let frame = screen.frame();
    assert!(frame.contains("AUDIT") && frame.contains("1 high") && frame.contains("Example.Json"), "{frame}");
    assert!(frame.contains("▕HIGH▏") && frame.contains("↑ outdated only"), "severities in capitals: {frame}");
    assert!(frame.contains("GHSA-aaaa-bbbb-cccc · direct dependency of Billing"), "{frame}");
    insta::assert_snapshot!(frame);
    screen.press("e");
    let frame = screen.frame();
    assert!(frame.contains("└ GHSA-aaaa-bbbb-cccc · fixed in 13.0.4"), "e: each finding's advisory under it: {frame}");
    screen.press("e");
    assert!(!screen.frame().contains("└ GHSA"), "e again hides them");
    let wide = screen.render(150, 40);
    assert!(wide.contains("check what changed") && wide.contains("first"), "beside the table it wraps: {wide}");
    assert!(wide.contains("y copies it"), "the folder's row wraps too: {wide}");
    screen.press("y");
    let copied = copied();
    assert!(copied.last().is_some_and(|text| text.contains("package Example.Json --version 13.0.4")), "{copied:?}");
    screen.press("i");
    assert!(screen.frame().contains("y installs · n doesn't"), "i asks first: {}", screen.frame());
    screen.press("n");
    assert!(!screen.frame().contains("y installs"), "n doesn't install");
    let key = screen.controller.apps[1].key.clone();
    screen
        .controller
        .handle(Event::Audit { key, result: Ok(vec![package("Example.Old", "1.0.0", "1.2.0", None)].into()) });
    let frame = screen.frame();
    assert!(frame.contains("Example.Json") && frame.contains("resolved ✓"), "what it fixed stays as a row: {frame}");
    screen.press("/");
    for c in "json".chars() {
        keys::press(&mut screen.ui, &mut screen.controller, KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    screen.press("Enter");
    let frame = screen.frame();
    assert!(frame.contains("/ json") && frame.contains("no package named"), "/ filters by name: {frame}");
    screen.press("Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Audit { packages: false, .. })), "Esc goes back to the apps");
    screen.press("Esc");
    assert!(screen.frame().contains("Example.Old"), "then Esc drops the filter: {}", screen.frame());
    screen.press("v");
    assert!(!screen.frame().contains("Example.Old"), "v: only the vulnerable");
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none(), "then Esc closes it");
}

#[tokio::test]
async fn the_start_sheet_shows_what_an_app_is_started_with_and_copies_it() {
    let mut screen = screen("sheet", json!({}));
    screen.press("x e");
    let frame = screen.frame();
    assert!(frame.contains("Start sheet · Orders"), "{frame}");
    assert!(frame.contains("Command line") && frame.contains("--launch-profile"), "{frame}");
    assert!(frame.contains("Launch profile") && frame.contains("Profile"), "{frame}");
    screen.press("y");
    let copied = copied();
    assert!(copied.last().is_some_and(|text| text.starts_with("Command line")), "{copied:?}");
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none());
}

#[tokio::test]
async fn a_held_app_says_what_it_waits_for_and_its_line_on_the_map_fills() {
    let mut screen = screen("waits", json!({}));
    let at = |screen: &Screen, key: &str| screen.controller.apps.iter().position(|app| app.key == key).unwrap();
    let (shop, orders) = (at(&screen, "shop"), at(&screen, "orders"));
    screen.controller.apps[shop].wait_for = vec!["orders".into()];
    let state = &mut screen.controller.states[orders];
    (state.status, state.generation, state.started_at) = (AppStatus::Running, 1, Some(screen.ui.now));
    screen.controller.pretend_held("shop", &["orders"]);
    screen.ui.focus = shop;
    let frame = screen.frame();
    assert!(frame.contains(" waiting for Orders") && frame.contains("start now"), "its column: {frame}");
    let status = agent(&mut screen, "status", json!({}), None);
    let apps = status["result"]["apps"].as_array().cloned().unwrap_or_default();
    let waiting = apps.iter().find(|app| app["key"] == "shop").map(|app| app["waiting_for"].clone());
    assert_eq!(waiting, Some(json!(["orders"])), "{status}");
    assert_eq!(status["result"]["busy"]["getting_ready"], json!(["shop"]), "a wait for ready goes on");
    screen.press("K");
    let map = screen.render(170, 44);
    assert!(map.contains("◌ waiting for Orders") && map.contains("┄"), "dashed while it waits: {map}");
    let edges = agent(&mut screen, "stack", json!({}), None)["result"]["edges"].clone();
    assert!(edges.as_array().unwrap().iter().any(|edge| edge["declaredIn"] == "waitFor"), "{edges}");

    screen.ui.motion.enabled = true;
    assert!(super::stack::animating(&screen.ui, &screen.controller), "the line fills");
    let state = &mut screen.controller.states[orders];
    state.up_generation = Some(1);
    let full = |screen: &mut Screen| {
        let (buffer, _) = screen.cells();
        buffer
            .content
            .iter()
            .filter(|cell| cell.symbol() == "─" && cell.fg == ratatui::style::Color::LightGreen)
            .count()
    };
    let before = full(&mut screen);
    screen.ui.now += Duration::from_millis(600);
    assert!(full(&mut screen) > before, "full, in green, once what it waits for is up");
    screen.press("Esc x e");
}

#[tokio::test]
async fn the_start_sheet_of_the_built_in_services_lists_their_ports() {
    use lazyrunner_core::profile::{AppKind, services};
    let mut screen = composed("sheet-services");
    let AppKind::Command(command) = &mut screen.controller.apps[0].kind else { panic!("a compose app") };
    command.compose.as_mut().unwrap().built_in = services::listed(&json!(["seq", "redis:6400"]));
    screen.press("x e");
    let frame = screen.frame();
    assert!(frame.contains(":5341 events · :5380 UI") && frame.contains(":6400 Redis"), "{frame}");
}

#[tokio::test]
async fn the_start_sheet_overrides_a_variable_on_this_machine_over_the_profiles() {
    let mut screen = screen("sheet-overrides", json!({}));
    let type_in = |screen: &mut Screen, text: &str| {
        for c in text.chars() {
            keys::press(&mut screen.ui, &mut screen.controller, KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        }
    };
    screen.controller.apps[0].env = vec![("ASPNETCORE_ENVIRONMENT".into(), "Development".into())];
    screen.press("x e");
    let frame = screen.frame();
    assert!(frame.contains("ASPNETCORE_ENVIRONMENT") && frame.contains("profile"), "the profile's: {frame}");
    screen.press("a");
    type_in(&mut screen, "ASPNETCORE_ENVIRONMENT=Staging");
    screen.press("Enter");
    let key = screen.controller.apps[0].key.clone();
    let kept: Vec<(String, String)> =
        screen.controller.env_overrides(&key).iter().map(|found| (found.name.clone(), found.value.clone())).collect();
    assert_eq!(kept, [("ASPNETCORE_ENVIRONMENT".to_string(), "Staging".to_string())]);
    let frame = screen.frame();
    assert!(frame.contains("Staging") && frame.contains("override") && frame.contains("└ Development"), "{frame}");
    assert!(frame.contains("=…") && !frame.contains("=Staging"), "on the command line, its value left out: {frame}");
    screen.press("v V");
    let copied = copied();
    let change = "ASPNETCORE_ENVIRONMENT: Development (profile) → Staging";
    assert!(copied.last().is_some_and(|text| text.contains(change)), "{copied:?}");
    screen.press("d");
    assert!(screen.controller.env_overrides(&key).is_empty(), "d drops the picked override");
    screen.press("a");
    type_in(&mut screen, "API_TOKEN=abc123");
    screen.press("Enter");
    assert!(screen.last_log().contains("looks like a secret"), "{}", screen.last_log());
    assert!(!screen.frame().contains("abc123"), "masked: {}", screen.frame());
    screen.press("a");
    type_in(&mut screen, "no equals");
    screen.press("Enter");
    assert!(screen.frame().contains("a name without spaces"), "it says what's wrong: {}", screen.frame());
    screen.press("Esc Esc");
    assert!(screen.ui.overlay.is_none());
}

#[tokio::test]
async fn the_rail_sends_an_ember_to_a_new_error_shimmers_back_to_live_and_pulses_a_search_jump() {
    let mut screen = screen("rail-motion", json!({}));
    let at = screen.ui.now - Duration::from_secs(5);
    let state = &mut screen.controller.states[0];
    state.output = lazyrunner_core::output::Output::new(1000);
    for n in 0..400 {
        state.add_line(&format!("line {n}"), Hue::Gray, at);
    }
    state.scroll = 200;
    screen.frame();
    let now = screen.ui.now;
    let state = &mut screen.controller.states[0];
    state.add_line("fail: late", Hue::Red, now);
    state.errors += 1;
    assert!(screen.frame().contains('◉'), "an ember sets off: {}", screen.frame());
    assert!(super::rail_motion::animating(&screen.ui));
    screen.ui.now += Duration::from_millis(900);
    assert!(!screen.frame().contains('◉') && !super::rail_motion::animating(&screen.ui), "then it's done");

    screen.press("G");
    screen.frame();
    assert!(super::rail_motion::animating(&screen.ui), "back to live shimmers");
    screen.ui.now += Duration::from_millis(600);
    screen.frame();
    assert!(!super::rail_motion::animating(&screen.ui));

    let key = screen.controller.states[0].key.clone();
    screen.ui.search = Some(super::Search { query: "line 1".into(), key, index: Some(100), ..Default::default() });
    screen.frame();
    assert!(super::rail_motion::animating(&screen.ui), "a jump pulses its row");
    screen.ui.now += Duration::from_millis(450);
    screen.frame();
    assert!(!super::rail_motion::animating(&screen.ui));
}

#[tokio::test]
async fn the_rails_top_end_dims_while_the_oldest_lines_drop() {
    let mut screen = screen("rail-trimmed", json!({}));
    let at = screen.ui.now - Duration::from_secs(5);
    let state = &mut screen.controller.states[0];
    state.output = lazyrunner_core::output::Output::new(60);
    for n in 0..60 {
        state.add_line(&format!("line {n}"), Hue::Gray, at);
    }
    screen.frame();
    assert!(!super::rail_motion::animating(&screen.ui), "a full buffer seen for the first time isn't news");
    screen.controller.states[0].add_line("line 60", Hue::Gray, at);
    screen.frame();
    assert!(super::rail_motion::animating(&screen.ui), "the oldest line dropped: the top dims");
    screen.ui.now += Duration::from_millis(700);
    screen.frame();
    assert!(!super::rail_motion::animating(&screen.ui), "then it's as it was");
}

#[tokio::test]
async fn g_shimmers_from_where_the_bracket_was_while_the_view_glides_home() {
    let mut screen = screen("rail-shimmer", json!({}));
    screen.ui.motion.enabled = true;
    let at = screen.ui.now - Duration::from_secs(5);
    let state = &mut screen.controller.states[0];
    state.output = lazyrunner_core::output::Output::new(1000);
    for n in 0..400 {
        state.add_line(&format!("line {n}"), Hue::Gray, at);
    }
    state.scroll = 300;
    screen.frame();
    screen.ui.now += Duration::from_secs(1);
    screen.frame();
    let rows = screen.ui.hits.iter().filter(|hit| matches!(hit.target, Target::Rail { column: 0, .. })).count();
    screen.press("G");
    screen.frame();
    let key = screen.controller.states[0].key.clone();
    let from = super::rail_motion::shimmer_from(&screen.ui, &key).expect("G starts it at once, mid-glide");
    assert!(from + 4 < rows / 2, "from where the bracket was, well above the bottom: {from} of {rows}");
}

#[tokio::test]
async fn with_reduced_motion_nothing_moves_on_the_rail() {
    let mut screen = screen("rail-still", json!({ "reducedMotion": true }));
    let at = screen.ui.now - Duration::from_secs(5);
    let state = &mut screen.controller.states[0];
    state.output = lazyrunner_core::output::Output::new(1000);
    for n in 0..400 {
        state.add_line(&format!("line {n}"), Hue::Gray, at);
    }
    state.scroll = 200;
    screen.frame();
    let state = &mut screen.controller.states[0];
    state.add_line("fail: late", Hue::Red, at);
    state.errors += 1;
    assert!(!screen.frame().contains('◉') && !super::rail_motion::animating(&screen.ui));
}

#[tokio::test]
async fn x_then_p_runs_an_app_on_another_launch_profile_and_its_title_says_so() {
    let mut screen = screen("launch-picker", json!({}));
    let repo = screen.temp.join("repo");
    screen.controller.root = repo.clone();
    let lazyrunner_core::profile::AppKind::Dotnet { project, launch_profile: own, .. } =
        screen.controller.apps[0].kind.clone()
    else {
        panic!("Orders is a .NET app")
    };
    let folder = repo.join(std::path::Path::new(&project).parent().unwrap()).join("Properties");
    let mut profiles = serde_json::Map::new();
    profiles.insert(own.clone(), json!({ "commandName": "Project", "applicationUrl": "http://localhost:47201" }));
    profiles.insert("Orders-Https".into(), json!({ "applicationUrl": "https://localhost:47211" }));
    std::fs::write(folder.join("launchSettings.json"), json!({ "profiles": profiles }).to_string()).unwrap();
    screen.press("x p");
    let frame = screen.frame();
    assert!(
        frame.contains("Orders runs on") && frame.contains("(its own)") && frame.contains("Orders-Https"),
        "{frame}"
    );
    screen.press("j Enter");
    let key = screen.controller.apps[0].key.clone();
    assert_eq!(screen.controller.launch_choice(&key), Some("Orders-Https"));
    screen.press("z");
    assert!(screen.frame().contains("Orders · Orders-Https"), "the title says so: {}", screen.frame());
}

#[tokio::test]
async fn a_in_the_tests_view_watches_the_selected_suites_and_says_so() {
    let mut screen = screen("test-watch", json!({}));
    screen.controller.suites = Some(vec![lazyrunner_core::run::suites::Suite::new(
        "npm:cart",
        "cart",
        lazyrunner_core::run::suites::Runner::Npm { dir: screen.temp.join("cart"), vitest: false },
    )]);
    screen.press("T w");
    assert!(screen.controller.test_watch.suites.contains("npm:cart"), "{}", screen.last_log());
    let frame = screen.frame();
    assert!(frame.contains("WATCH 1") && frame.contains("◉"), "{frame}");
    let saved = screen.temp.join("cart").join("cart.test.js");
    screen.controller.handle(Event::TestFileChanged(saved));
    screen.ui.now = Instant::now();
    assert!(screen.frame().contains("WATCH 1 · ▰▰▰▰▰▰▰▰"), "a save fills the capsule: {}", screen.frame());
    screen.ui.now += Duration::from_millis(200);
    assert!(screen.frame().contains("WATCH 1 · ▰▰▰▰▱▱▱▱"), "it drains over the quiet: {}", screen.frame());
    screen.press("W");
    assert!(screen.controller.test_watch.suites.is_empty(), "W on all of them watched unwatches");
    screen.press("a");
    assert!(screen.controller.test_watch.suites.contains("npm:cart"), "a still watches the selected ones");
}

#[tokio::test]
async fn an_empty_column_says_what_fills_it() {
    let mut screen = screen("empty-hints", json!({}));
    let frame = screen.frame();
    assert!(
        frame.contains(" u  starts it") && frame.contains(" b  builds it") && frame.contains(" U  starts all"),
        "the keys as keycaps: {frame}"
    );
    screen.press("3");
    let npm = screen.frame();
    assert!(npm.contains("u  starts it") && !npm.contains("builds it"), "Shop's: npm builds as it starts: {npm}");
    assert_eq!(npm.matches("u  starts it").count(), 1, "the keys act on the focused app only");

    screen.press("1");
    let at = screen.ui.now - Duration::from_secs(5);
    screen.controller.states[0].add_line("Now listening on: http://localhost:47201", Hue::Gray, at);
    assert!(!screen.frame().contains("u  starts it"), "a column with output shows it");
    screen.press("f");
    let errors = screen.frame();
    assert!(errors.contains("No errors") && errors.contains("f shows all"), "{errors}");
}

#[tokio::test]
async fn r_in_the_checklist_never_reaches_the_app_behind_it() {
    let mut screen = screen("checklist-r-again", json!({}));
    let failed = Item { name: "git".into(), status: Status::Fail, detail: "not found on PATH".into() };
    let mut list = Checklist::fixed(vec![failed], Vec::new(), "checking…");
    list.manual = true;
    list.update(screen.ui.now, &mut screen.controller);
    screen.ui.overlay = Some(Overlay::Checklist(Box::new(list)));
    screen.press("r r r");
    let Some(Overlay::Checklist(list)) = &screen.ui.overlay else { panic!("the checklist stays open") };
    assert!(list.is_checking() && !list.skip, "r again while it retries: nothing");
    assert!(screen.ui.replay.is_none(), "no r goes on to the columns (it would restart the focused app)");

    let fine = Item { name: "git".into(), status: Status::Ok, detail: "2.50".into() };
    let mut list = Checklist::fixed(vec![fine], Vec::new(), "checking…");
    list.manual = true;
    list.update(screen.ui.now, &mut screen.controller);
    screen.ui.overlay = Some(Overlay::Checklist(Box::new(list)));
    screen.press("r");
    let Some(Overlay::Checklist(list)) = &screen.ui.overlay else { panic!("the checklist is still there") };
    assert!(list.skip, "nothing to retry: r closes it");
    assert!(screen.ui.replay.is_none(), "and isn't run on the columns");
}

#[tokio::test]
async fn alt_j_and_k_move_in_the_palette_and_the_theme_picker_while_plain_j_and_k_type() {
    let mut screen = screen("palette-alt-jk", json!({}));
    let palette = |screen: &Screen| match &screen.ui.overlay {
        Some(Overlay::Palette { index, query }) => (*index, query.clone()),
        _ => panic!("the palette is open"),
    };
    screen.press(": z o o m Alt+j");
    assert_eq!(palette(&screen), (1, "zoom".to_string()), "Alt+j moves down, and isn't typed");
    screen.press("Alt+k Alt+k");
    let count = super::actions::palette(&screen.ui, &screen.controller, "zoom").len();
    assert_eq!(palette(&screen).0, count - 1, "Alt+k moves up, wrapping around");
    screen.press("Ctrl+j");
    assert_eq!(palette(&screen).0, 0, "Ctrl+J too, where the terminal sends it");
    screen.press("j");
    assert_eq!(palette(&screen).1, "zoomj", "a plain j types");

    screen.press("Esc t Alt+j");
    let Some(Overlay::Themes { index, query, .. }) = &screen.ui.overlay else { panic!("the theme picker is open") };
    assert_eq!((*index, query.as_str()), (1, ""), "the theme picker moves the same way");
}

#[tokio::test]
async fn the_checklist_drains_its_bottom_edge_until_it_moves_on() {
    let mut screen = screen("checklist-bar", json!({}));
    let warned = Item { name: "Ports".into(), status: Status::Warn, detail: "47211 is in use".into() };
    let mut list = Checklist::fixed(vec![warned], Vec::new(), "checking…");
    list.update(screen.ui.now, &mut screen.controller);
    screen.ui.overlay = Some(Overlay::Checklist(Box::new(list)));
    let edge = |screen: &mut Screen| {
        let rows = super::overlays::checklist(&mut screen.ui, 120, 40);
        let bottom = rows.into_iter().rev().find(|row| row.iter().any(|seg| seg.text.contains('└'))).unwrap();
        bottom
            .iter()
            .filter(|seg| seg.text.contains('─'))
            .map(|seg| (seg.fg, seg.text.chars().count()))
            .collect::<Vec<_>>()
    };
    assert_eq!(edge(&mut screen).len(), 1, "full at first");
    screen.ui.now += Duration::from_secs(4);
    let drained = edge(&mut screen);
    assert_eq!(
        drained.iter().map(|(fg, _)| *fg).collect::<Vec<_>>(),
        [super::theme::C::Cyan, super::theme::C::DarkGray],
        "{drained:?}"
    );
    assert!(drained[0].1.abs_diff(drained[1].1) <= 2, "half gone at half time: {drained:?}");
}

#[tokio::test]
async fn copied_lines_light_up_in_their_column() {
    let mut screen = screen("copy-flash", json!({}));
    screen.ui.motion.enabled = true;
    let at = screen.ui.now;
    screen.controller.states[0].output.push("fail: Orders.Api[0]", at);
    screen.controller.states[0].output.push("      boom", at);
    screen.press("y y");
    let copied = screen.ui.motion.copied(0, screen.ui.now).cloned().unwrap_or_default();
    assert!(copied.contains("fail: Orders.Api[0]") && copied.contains("      boom"), "{copied:?}");
    screen.ui.now += Duration::from_millis(500);
    assert!(screen.ui.motion.copied(0, screen.ui.now).is_none(), "only for a moment");
}

#[tokio::test]
async fn a_saved_change_counts_down_to_the_rebuild_on_the_running_apis() {
    let mut screen = screen("countdown", json!({ "restartOnCodeChange": true }));
    screen.controller.states[0].status = AppStatus::Running;
    screen.controller.handle(Event::FileChanged(PathBuf::from("services/Orders/Checkout.cs")));
    let left = screen.controller.rebuild_in(Instant::now()).map(|(left, settle)| (left <= settle, settle.as_secs()));
    assert_eq!(left, Some((true, 2)));
    screen.ui.now = Instant::now();
    screen.press("z"); // Orders alone, wide enough for its whole title
    let frame = screen.frame();
    let orders = frame.lines().next().unwrap_or_default();
    assert!(orders.contains("change noticed") && orders.contains("rebuilding in"), "{frame}");
    assert!(screen.ui.is_animating(&screen.controller), "it counts down");
}

#[tokio::test]
async fn the_about_boxs_issue_links_open_the_repositorys_forms() {
    let mut screen = screen("about-forms", json!({}));
    screen.press(", A b f");
    let opened = OPENED.with(|opened| opened.borrow().clone());
    let os = if cfg!(windows) { "Windows" } else { "" };
    let bug = format!("issues/new?template=bug_report.yml&version={}&os={os}", lazyrunner_core::changelog::VERSION);
    assert!(opened.iter().any(|url| url.ends_with(&bug)), "{opened:?}");
    assert!(opened.iter().any(|url| url.ends_with("issues/new?template=feature_request.yml")), "{opened:?}");
}

#[tokio::test]
async fn a_settings_letter_also_highlights_the_setting_it_toggles() {
    let mut screen = screen("settings-letter", json!({}));
    screen.press(", f");
    let items = super::overlays::menu_items(&screen.ui, &screen.controller);
    let wanted = items.iter().position(|item| item.key == "f");
    let Some(Overlay::Settings { index }) = &screen.ui.overlay else { panic!("the settings stay open") };
    assert_eq!(Some(*index), wanted);
    assert!(screen.controller.setting(Toggle::ReducedMotion));
}

// ---------------------------------------------------------------- the command palette and the hints

#[tokio::test]
async fn the_palette_groups_its_keycaps_until_something_is_typed() {
    let mut screen = screen("palette-groups", json!({}));
    screen.press(":");
    let grouped = screen.frame();
    assert!(grouped.contains(" ▸ Run ─") && grouped.contains("Start Orders"), "{grouped}");
    assert!(grouped.contains("  u  "), "the key as a keycap: {grouped}");
    screen.press("z o o");
    let found = screen.frame();
    assert!(!found.contains(" ▸ Run ─") && found.contains("Zoom Orders"), "ranked, no headers: {found}");
}

#[tokio::test]
async fn the_palette_lists_what_you_ran_lately_first_and_remembers_it() {
    let mut screen = screen("palette-recent", json!({}));
    screen.press(": z o o m Enter");
    screen.press(": t h e m e Enter Esc :");
    let found = super::actions::palette(&screen.ui, &screen.controller, "");
    let first: Vec<(&str, bool)> = found.iter().take(2).map(|action| (action.key.as_str(), action.recent)).collect();
    assert_eq!(first, [("t", true), ("z", true)], "newest first");
    assert!(found.iter().skip(2).any(|action| action.key == "z" && !action.recent), "and still in its own group");
    let frame = screen.frame();
    assert!(frame.contains(" Recent ─"), "{frame}");
    assert_eq!(super::palette::recent(&screen.controller), ["t", "z"], "kept in the project's state");
}

#[tokio::test]
async fn enter_runs_at_once_while_the_palette_wipes_away() {
    let mut screen = screen("palette-enter", json!({}));
    screen.ui.motion.enabled = true;
    screen.frame();
    screen.press(": z o o m Enter");
    assert!(screen.ui.zoom && screen.ui.overlay.is_none(), "zoomed already");
    assert!(screen.ui.motion.palette_closing(screen.ui.now).is_some());
    let closing = screen.frame();
    assert!(closing.contains("─ Commands ─"), "the palette shows its pressed keycap for a frame: {closing}");
    screen.ui.now += Duration::from_millis(100);
    assert!(!screen.frame().contains("─ Commands ─"), "and is gone");
}

#[tokio::test]
async fn the_hints_follow_the_focused_apps_state() {
    let mut screen = screen("hints", json!({}));
    let hints = |screen: &mut Screen| {
        screen.frame().lines().find(|line| line.contains(":  commands")).unwrap_or_default().to_string()
    };
    let stopped = hints(&mut screen);
    assert!(
        stopped.contains(" u  start ") && stopped.contains(" b  build ") && stopped.contains(" U  start all "),
        "{stopped}"
    );
    screen.running();
    let running = hints(&mut screen);
    assert!(
        running.contains(" r  restart ") && running.contains(" S  stop all ") && !running.contains(" u  start "),
        "{running}"
    );
    assert!(!screen.frame().contains("[x] auto-update"), "the settings live in the , menu");
}

#[tokio::test]
async fn an_empty_requests_view_names_the_api_that_logs_somewhere_else() {
    let mut screen = screen("requests-silent", json!({}));
    screen.running();
    let at = screen.ui.now;
    screen.controller.states[0].output.clear();
    screen.controller.states[0].output.push("assignedTime: 11", at);
    screen.press("H");
    let frame = screen.frame();
    assert!(frame.contains("Orders prints no ASP.NET log to the console"), "{frame}");
    assert!(frame.contains("\"args\": [\"--Seq:ApiKey=\"]"), "{frame}");
}

#[tokio::test]
async fn the_port_map_shows_who_holds_each_port_and_stops_what_took_one() {
    use lazyrunner_core::run::net::{Listening, Owner};
    let mut screen = screen("ports", json!({}));
    screen.controller.reserved = || vec![(49700, 49799)];
    let wanted: Vec<u16> = screen.controller.apps.iter().filter_map(|app| screen.controller.port(&app.key)).collect();
    assert!(wanted.len() >= 2, "{wanted:?}");
    let taken = wanted[1];
    let mut listening = Listening::default();
    listening.ports.insert(taken, Owner { pid: 4120, name: "node.exe".into() });
    listening.commands.insert(4120, "node vite --port 5173".into());
    screen.controller.handle(Event::Listening(listening));
    let frame = screen.frame();
    assert!(frame.contains(&format!("! {taken} taken")), "the header says so while P is closed: {frame}");
    screen.press("P");
    let Some(Overlay::Ports { index, .. }) = &screen.ui.overlay else { panic!("the port map is open") };
    assert_eq!(*index, 0, "the conflicts come first, and it opens on them");
    let frame = screen.render(150, 40);
    assert!(frame.contains("PORTS") && frame.contains("1 conflict") && frame.contains("0 reserved"), "{frame}");
    assert!(frame.contains("occupancy") && frame.contains("a cell per port"), "the strip: {frame}");
    assert!(frame.lines().nth(2).is_some_and(|keys| keys.contains("j k move")), "the keys under the header: {frame}");
    assert!(frame.contains("node.exe (PID 4120) · node vite"), "who holds it: {frame}");
    assert!(frame.contains("× held by other") && frame.contains("! stop it · since"), "{frame}");
    assert!(frame.contains(&format!("▲ {taken} conflict since")), "the status line: {frame}");
    assert!(frame.contains("holder") && frame.contains("the last minute") && frame.contains("action"), "{frame}");
    assert!(frame.find("× held by other") < frame.find("● free"), "the conflict is listed first: {frame}");
    assert!(frame.contains("RESERVED BY WINDOWS") && frame.contains("49700-49799"), "{frame}");
    assert!(!frame.contains(&format!("! {taken} taken")), "no chip while the map is open: {frame}");
    screen.press("!");
    let frame = screen.render(150, 40);
    assert!(frame.contains("stops node.exe (PID 4120), which holds"), "! asks first: {frame}");
    assert!(frame.contains("y stops it · n doesn't"), "{frame}");
    screen.press("n");
    assert!(!screen.render(150, 40).contains("stops node.exe"), "n doesn't stop it");
    let (key, now) = (screen.controller.apps[1].key.clone(), screen.ui.now);
    if let Some(Overlay::Ports { stopping, .. }) = &mut screen.ui.overlay {
        *stopping = Some((key, now));
    }
    let frame = screen.render(150, 40);
    assert!(frame.contains("stopping it") && frame.contains("waiting for it to free up"), "{frame}");
    screen.press("y");
    assert!(copied().last().is_some_and(|text| text.starts_with(&taken.to_string())), "the row: {:?}", copied());
    screen.press("/ n o d e Enter");
    let frame = screen.render(150, 40);
    assert!(frame.contains("/ node") && frame.contains(&format!("▌ {taken}")), "the filter: {frame}");
    assert!(!frame.contains("● free"), "only what holds node: {frame}");
    screen.press("Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Ports { .. })), "Esc drops the filter first");
    screen.press("Esc");
    screen.render(150, 40);
    screen.ui.motion.enabled = true;
    screen.ui.now = Instant::now().checked_sub(Duration::from_secs(1)).unwrap();
    screen.press("P");
    screen.render(150, 40); // it opens a second earlier: its reveal is over
    screen.controller.handle(Event::Listening(Listening::default()));
    let freed = Instant::now();
    screen.ui.now = freed;
    let wiping = screen.render(150, 40);
    assert!(wiping.contains("× held by other"), "a freed port wipes out what held it: {wiping}");
    screen.ui.now = freed + Duration::from_millis(500);
    let frame = screen.render(150, 40);
    assert!(frame.contains("● freed") && frame.contains("no conflicts"), "then it's freed: {frame}");
    screen.ui.motion.enabled = false;
    screen.press("k !");
    assert!(screen.controller.log.back().is_some_and(|entry| entry.text.contains("Nothing else holds port")));
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none());
    screen.press("!");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Ports { .. })), "with no port in the way, ! opens the map");
}

#[tokio::test]
async fn the_audit_view_cuts_a_long_name_before_its_new_chip_and_asks_before_installing_many_fixes() {
    use lazyrunner_core::run::audit::{Fix, Package, Severity};
    let mut screen = screen("audit-many", json!({}));
    let package = |name: &str, severity: Severity| Package {
        name: name.into(),
        current: "1.0.0".into(),
        wanted: Some("1.0.0".into()),
        latest: Some("1.1.0".into()),
        direct: true,
        severity: Some(severity),
        advisories: Vec::new(),
        fix: Some(Fix { package: name.into(), version: "1.1.0".into(), major: false }),
        ..Package::default()
    };
    let key = screen.controller.apps[1].key.clone();
    let short = package("Short", Severity::High);
    screen.controller.handle(Event::Audit { key: key.clone(), result: Ok(vec![short.clone()].into()) });
    screen.frame();
    let long = package("Example.A.Very.Long.Package.Name.That.Will.Not.Fit", Severity::Moderate);
    screen.controller.handle(Event::Audit { key, result: Ok(vec![short, long].into()) });
    let frame = screen.frame();
    assert!(frame.contains(" A ") && frame.contains("1 new finding"), "the panel says a scan found more: {frame}");
    screen.press("A");
    screen.press("l");
    let frame = screen.frame();
    let row = frame.lines().find(|line| line.contains("Example.A.Very")).unwrap_or_default();
    assert!(row.contains("\u{2026} 1.0.0"), "a long name is cut, a gap before its version: {row}");
    assert!(row.contains("\u{258f}  new "), "its new chip follows its severity, off the name: {row}");
    screen.press("Alt+m");
    let frame = screen.frame();
    assert!(frame.contains("c critical (0) · h high and up (1) · m moderate and up (2) · a all (2)"), "{frame}");
    screen.press("c");
    assert!(screen.controller.log.back().is_some_and(|entry| entry.text.contains("no critical fix to install")));
    screen.press("Alt+m n");
    assert!(!screen.frame().contains("moderate and up"), "n installs none");
    screen.press("+");
    assert!(screen.controller.audit_parallelism() == 3 && screen.frame().contains("3 at once (+ -)"));
    screen.press("- - - - -");
    assert_eq!(screen.controller.audit_parallelism(), 1, "one at a time at least");
    assert!(screen.controller.audit_installing().is_none());
}

#[tokio::test]
async fn a_title_fills_green_as_its_app_comes_up_and_drains_as_it_stops() {
    use super::phases::{Phase, chip, note};
    use super::theme::C;
    let mut screen = screen("phases", json!({}));
    screen.ui.motion.enabled = true;
    note(&mut screen.ui, "orders", Phase::Starting);
    note(&mut screen.ui, "orders", Phase::Up);
    screen.ui.now += Duration::from_millis(200);
    let half = chip(&screen.ui, "orders", " Orders ".into(), C::Black, C::Green);
    assert_eq!(half.len(), 2, "half filled: {half:?}");
    assert_eq!((half[0].bg, half[1].bg), (Some(C::Green), Some(C::Yellow)), "green from the left, yellow left");
    screen.ui.now += Duration::from_millis(400);
    assert_eq!(chip(&screen.ui, "orders", " Orders ".into(), C::Black, C::Green).len(), 1, "then it's as it is");
    note(&mut screen.ui, "orders", Phase::Stopped);
    let draining = chip(&screen.ui, "orders", " Orders ".into(), C::White, C::DarkGray);
    assert_eq!(draining[0].bg, Some(C::Green), "the colour it had drains from the right");
    screen.ui.motion.enabled = false;
    assert_eq!(chip(&screen.ui, "orders", " Orders ".into(), C::White, C::DarkGray).len(), 1, "not with motion off");
}

#[tokio::test]
async fn a_task_is_in_the_palette_runs_from_it_and_shows_in_the_header_and_to_agents() {
    use lazyrunner_core::profile::Task;
    let mut screen = screen("tasks", json!({}));
    let (shell, flag, wait) =
        if cfg!(windows) { ("cmd", "/C", "ping -n 30 127.0.0.1 >nul") } else { ("sh", "-c", "sleep 30") };
    let run = vec![shell.to_string(), flag.to_string(), wait.to_string()];
    let folder = std::env::temp_dir().display().to_string();
    let task = Task { key: "seed".into(), name: "Seed the database".into(), run, cwd: folder, env: Vec::new() };
    screen.controller.project.tasks.push(task);
    screen.press(": s e e d");
    let frame = screen.frame();
    assert!(frame.contains("Run task: Seed the database"), "in the palette: {frame}");
    screen.press("Enter");
    assert!(screen.controller.task_started("seed").is_some(), "Enter runs it");
    assert!(screen.frame().contains("▸ Seed the database"), "the header says it runs: {}", screen.frame());
    let status = agent(&mut screen, "status", json!({}), None);
    assert_eq!(status["result"]["tasks"][0]["running"], true, "{status}");
    let again = agent(&mut screen, "run_task", json!({ "task": "Seed the database" }), None);
    assert!(again.to_string().contains("already running"), "{again}");
    let missing = agent(&mut screen, "run_task", json!({ "task": "nope" }), None);
    assert!(missing.to_string().contains("no task 'nope' (there are: seed)"), "{missing}");
}

/// A screen whose first app is a compose app running db (postgres, up) and cache (starting).
fn composed(label: &str) -> Screen {
    use lazyrunner_core::profile::{AppKind, Command, Compose, Ready};
    use lazyrunner_core::run::Event;
    use lazyrunner_core::run::app::Status;
    use lazyrunner_core::run::compose::{Service, State};
    let mut screen = screen(label, json!({ "layout": "stacked" }));
    let compose = Compose { services: vec!["db".into(), "cache".into()], ..Compose::default() };
    let command = Command {
        run: vec!["docker".into()],
        cwd: String::new(),
        port: None,
        build: Vec::new(),
        install: Vec::new(),
        ready: Ready::Services,
        watch: Vec::new(),
        errors: Vec::new(),
        warnings: Vec::new(),
        frames: None,
        requests: Vec::new(),
        calls: Default::default(),
        database: Default::default(),
        audit: None,
        preset: None,
        path: Vec::new(),
        tools: Vec::new(),
        compose: Some(compose),
        setup: Vec::new(),
        install_from: Vec::new(),
        tests: None,
        migrations: None,
    };
    screen.controller.apps[0].kind = AppKind::Command(Box::new(command));
    let state = &mut screen.controller.states[0];
    (state.status, state.generation) = (Status::Running, 1);
    let service = |name: &str, state, image: &str| Service {
        name: name.into(),
        state,
        detail: "running".into(),
        ports: vec![5432],
        image: image.into(),
        ..Service::default()
    };
    let services = Ok(vec![service("cache", State::Starting, "redis:7"), service("db", State::Up, "postgres:16")]);
    let key = screen.controller.apps[0].key.clone();
    screen.controller.handle(Event::ComposeServices { key, generation: 1, services });
    screen
}

#[tokio::test]
async fn a_compose_apps_title_shows_its_services_and_agents_see_them() {
    let mut screen = composed("compose");
    let frame = screen.frame();
    assert!(frame.contains("◌ cache ● db") || frame.contains(" ◌●"), "the title shows them: {frame}");
    let status = agent(&mut screen, "status", json!({}), None);
    let app = &status["result"]["apps"][0];
    assert_eq!((app["kind"].as_str(), app["services"][1]["name"].as_str()), (Some("compose"), Some("db")), "{status}");
    assert_eq!(app["services"][1]["ports"][0], 5432, "{status}");
}

#[tokio::test]
async fn a_compose_apps_lines_get_a_gutter_per_service_and_its_database_is_the_stack_maps() {
    use lazyrunner_core::run::{Event, Tag};
    let mut screen = composed("compose-gutter");
    let key = screen.controller.apps[0].key.clone();
    for line in ["db-1     | listening on 5432", "db-1     | ready to accept connections", "cache-1  | booting"] {
        let tag = Tag::App { key: key.clone(), generation: 1 };
        screen.controller.handle(Event::Output { tag, line: line.into() });
    }
    let frame = screen.frame();
    assert!(frame.contains("▎db listening on 5432") && frame.contains("▎ready to accept"), "{frame}");
    assert!(frame.contains("▎cache booting") && !frame.contains("db-1     |"), "the prefix is gone: {frame}");
    screen.press("K");
    let map = screen.frame();
    let name = screen.controller.apps[0].name.clone();
    assert!(map.contains(&format!("● db · {name}")), "the database runs in it: {map}");
}

#[tokio::test]
async fn a_failed_task_stays_in_the_header_until_its_clicked_away() {
    use lazyrunner_core::profile::Task;
    let mut screen = screen("task-chips", json!({}));
    screen.controller.root = screen.temp.path().to_path_buf();
    let (shell, flag, fail) = if cfg!(windows) {
        ("cmd", "/C", "echo error: no database& exit /b 3")
    } else {
        ("sh", "-c", "echo error: no database; exit 3")
    };
    let run = vec![shell.to_string(), flag.to_string(), fail.to_string()];
    let task = Task { key: "broken".into(), name: "Broken".into(), run, cwd: String::new(), env: Vec::new() };
    screen.controller.project.tasks.push(task);
    screen.controller.run_task("broken");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while screen.controller.task_started("broken").is_some() {
        let event = tokio::time::timeout_at(deadline, screen.events.recv()).await.expect("done in time").unwrap();
        screen.controller.handle(event);
    }
    assert!(screen.frame().contains("✗ Broken: error: no database"), "{}", screen.frame());
    screen.click(Target::TaskResult(0));
    assert!(!screen.frame().contains("✗ Broken: error"), "clicked away: {}", screen.frame());
}

/// A screen whose first app is a Python command app, in a real folder (the sheet looks in it).
fn python_app(label: &str) -> Screen {
    use lazyrunner_core::profile::{AppKind, Command, Ready};
    let mut screen = screen(label, json!({ "layout": "stacked" }));
    screen.controller.root = screen.temp.path().to_path_buf();
    lazyrunner_core::testing::write(screen.temp.join("pricing/requirements.txt"), "flask\n");
    let command = Command {
        run: vec!["uvicorn".into(), "main:app".into()],
        cwd: "pricing".into(),
        port: None,
        build: Vec::new(),
        install: Vec::new(),
        setup: Vec::new(),
        install_from: Vec::new(),
        ready: Ready::Started,
        watch: Vec::new(),
        errors: Vec::new(),
        warnings: Vec::new(),
        frames: None,
        requests: Vec::new(),
        calls: Default::default(),
        database: Default::default(),
        audit: None,
        preset: None,
        path: Vec::new(),
        tools: Vec::new(),
        compose: None,
        migrations: None,
        tests: None,
    };
    screen.controller.apps[0].kind = AppKind::Command(Box::new(command));
    screen.controller.apps[0].icon = None; // its own icon would win
    screen
}

#[tokio::test]
async fn a_command_apps_language_is_a_chip_without_nerd_font_icons_and_its_preset_is_suggested() {
    let mut screen = python_app("language-chip");
    let name = screen.controller.apps[0].name.clone();
    assert!(screen.frame().contains(&format!("■ py {name}")), "{}", screen.frame());
    screen.press("x e");
    let sheet = screen.frame();
    assert!(sheet.contains("python - suggested: \"type\": \"python\" in the profile sets it"), "{sheet}");
}

#[tokio::test]
async fn an_agent_and_a_bug_report_are_told_a_command_apps_language() {
    let mut screen = python_app("language-told");
    let status = agent(&mut screen, "status", json!({}), None);
    let apps = &status["result"]["apps"];
    assert_eq!((apps[0]["kind"].as_str(), apps[0]["language"].as_str()), (Some("command"), Some("python")), "{status}");
    assert!(apps[1]["language"].is_null(), "a .NET app's kind says it");
    let report = crate::screen::bundle::about(&screen.ui, &screen.controller, (160, 45));
    let name = &screen.controller.apps[0].name;
    assert!(report.contains(&format!("{name} (command, python): ")), "{report}");
}

#[tokio::test]
async fn an_app_without_a_port_thats_up_is_running_not_a_watch_build() {
    use lazyrunner_core::run::app::Status;
    let mut screen = python_app("worker-up");
    let worker = screen.controller.apps[0].kind.clone();
    let docs = screen.controller.apps.iter().position(|app| app.key == "docs").unwrap(); // a watch build: no port
    screen.controller.apps[docs].kind = worker;
    let state = &mut screen.controller.states[docs];
    (state.status, state.generation, state.up_generation, state.up_after) = (Status::Running, 1, Some(1), Some(2.0));
    let frame = screen.frame();
    assert!(frame.contains("● running") && !frame.contains("built, watching"), "{frame}");
}

#[tokio::test]
async fn an_agent_reads_the_durations_the_timeline_a_start_sheet_the_checks_the_marks_and_the_changelog() {
    use lazyrunner_core::run::history::Kind;
    let mut screen = screen("agent-views", json!({}));
    for seconds in [20.0, 22.0, 30.0] {
        screen.controller.durations.add(Kind::Build, "orders", "Orders", seconds, true);
    }
    let durations = agent(&mut screen, "durations", json!({ "kind": "build" }), None);
    let item = &durations["result"]["kinds"][0]["items"][0];
    assert_eq!(
        (item["key"].as_str(), item["runs"][0]["seconds"].as_f64()),
        (Some("orders"), Some(30.0)),
        "{durations}"
    );
    assert_eq!(item["usual_seconds"], 22.0, "the median of its good runs");

    let at = screen.ui.now - Duration::from_secs(4);
    screen.controller.states[0].add_line("orders started", Hue::Gray, at - Duration::from_secs(2));
    screen.controller.states[1].add_line("billing failed: no database", Hue::Red, at);
    let timeline = agent(&mut screen, "timeline", json!({}), None);
    let text = timeline["result"]["text"].as_str().unwrap_or_default().to_string();
    let (orders, billing) = (text.find("orders | orders started"), text.find("billing | billing failed"));
    assert!(orders.is_some() && billing.is_some() && orders < billing, "in the order it came: {text}");
    let errors = agent(&mut screen, "timeline", json!({ "errors_only": true }), None);
    assert_eq!(errors["result"]["shown"], 1, "{errors}");

    let sheet = agent(&mut screen, "sheet", json!({ "app": "Orders" }), None);
    let sheet = sheet["result"]["text"].as_str().unwrap_or_default().to_string();
    assert!(sheet.contains("Command line") && sheet.contains("--launch-profile"), "{sheet}");

    let none = agent(&mut screen, "checks", json!({}), None);
    assert!(none["result"]["hint"].as_str().is_some_and(|hint| hint.contains("rerun")), "{none}");
    let item = crate::screen::checklist::Item {
        name: "git".into(),
        status: lazyrunner_core::run::checks::Status::Ok,
        detail: "2.47.1".into(),
    };
    screen.ui.last_checks = Some((screen.ui.now, vec![item]));
    let checks = agent(&mut screen, "checks", json!({}), None);
    assert_eq!(
        (checks["result"]["checks"][0]["status"].as_str(), checks["result"]["running"].as_bool()),
        (Some("ok"), Some(false))
    );

    let number = screen.controller.states[1].output.total();
    screen.controller.states[1].marks.push(number);
    let marks = agent(&mut screen, "marks", json!({}), None);
    assert_eq!(marks["result"]["marks"][0]["text"], "billing failed: no database", "{marks}");

    let changelog = agent(&mut screen, "changelog", json!({ "count": 1 }), None);
    assert_eq!(changelog["result"]["running"], lazyrunner_core::changelog::VERSION);
    assert_eq!(changelog["result"]["entries"].as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn following_each_screen_the_agent_reads_opens_and_f_follows_again_on_the_agents_screen() {
    let mut screen = screen("follow-screens", json!({ "followAgent": true }));
    screen.controller.durations.add(lazyrunner_core::run::history::Kind::Build, "orders", "Orders", 21.0, true);
    let kind = |screen: &Screen| screen.ui.overlay.as_ref().map(|overlay| overlay.kind());
    for (op, args, view) in [
        ("stack", json!({}), "stack"),
        ("ports", json!({}), "ports"),
        ("audit", json!({}), "audit"),
        ("durations", json!({}), "durations"),
        ("timeline", json!({}), "timeline"),
        ("marks", json!({}), "marks"),
        ("changelog", json!({}), "changelog"),
        ("sheet", json!({ "app": "Billing" }), "sheet"),
    ] {
        let answer = agent(&mut screen, op, args, None);
        assert_eq!(answer["ok"], true, "{op}: {answer}");
        assert_eq!(kind(&screen), Some(view), "{op} opens its screen");
    }
    assert_eq!(screen.ui.focus, 1, "the sheet of the app it read");
    agent(&mut screen, "durations", json!({}), None);
    agent(&mut screen, "durations", json!({}), None);
    assert_eq!(kind(&screen), Some("durations"), "read twice: still open");
    agent(&mut screen, "status", json!({}), None);
    assert_eq!(kind(&screen), None, "the status: the columns");

    agent(&mut screen, "stack", json!({}), None);
    screen.press("F");
    assert!(!screen.ui.follow.on && kind(&screen).is_none(), "the keys back, the screen as it was");
    screen.press("F");
    assert!(screen.ui.follow.on && kind(&screen) == Some("stack"), "following again, on the agent's screen");
}

#[tokio::test]
async fn an_agent_at_work_while_the_terminal_is_in_the_background_says_so_once() {
    let mut screen = screen("follow-away", json!({ "followAgent": true }));
    let said = |screen: &Screen| {
        screen.controller.notifications.iter().filter(|(title, _)| title.contains("is working in lazyrunner")).count()
    };
    agent(&mut screen, "status", json!({}), None);
    assert_eq!(said(&screen), 0, "you're there (or the terminal can't say)");
    screen.ui.terminal_focused = Some(false);
    agent(&mut screen, "stack", json!({}), None);
    agent(&mut screen, "ports", json!({}), None);
    assert_eq!(said(&screen), 1, "once while you're away");
    let (title, what) = screen.controller.notifications.last().cloned().unwrap_or_default();
    assert!(title.starts_with("claude-code") && what == "read the stack map", "{title}: {what}");
    screen.ui.follow.notified = false; // you came back (FocusGained)
    agent(&mut screen, "durations", json!({}), None);
    assert_eq!(said(&screen), 2, "away again: said again");
}

/// #90: a view's keys wrap onto rows of their own instead of scrolling sideways - all of them there at a glance.
#[tokio::test]
async fn a_views_keys_wrap_and_stay_put_instead_of_scrolling() {
    let mut screen = screen("keys-wrap", json!({}));
    screen.press("K");
    let first = screen.render(60, 30);
    for key in ["h j k l choose an app", "Enter its column", "c its code", "Tab the code map", "Esc back"] {
        assert!(first.contains(key), "{key}: {first}");
    }
    screen.ui.now += Duration::from_secs(3);
    let later = screen.render(60, 30);
    let keys = |frame: &str| frame.lines().take(4).map(str::to_string).collect::<Vec<_>>();
    assert_eq!(keys(&first), keys(&later), "nothing scrolls");
}

/// #82: the build as a layer over the code map's projects - each one's state and time, the critical path - from Alt+b,
/// b on the Code tab, and an agent's get_build.
#[tokio::test]
async fn the_build_shows_over_the_code_maps_projects_with_its_critical_path() {
    use lazyrunner_core::run::build_map::{BuildRun, ProjectRun};
    let mut screen = screen("build-map", json!({ "layout": "stacked" }));
    with_code(&mut screen);
    screen.press("Alt+b");
    assert!(screen.last_log().contains("No build to show yet"), "{}", screen.last_log());
    let project = |name: &str, folder: &str, references: Vec<usize>, done_at: Option<f64>| ProjectRun {
        name: name.into(),
        path: PathBuf::from(format!("/work/sample/{folder}/{name}/{name}.csproj")),
        references,
        done_at,
        ..ProjectRun::default()
    };
    let run = BuildRun {
        key: "orders".into(),
        app: "Orders".into(),
        at: "2026-11-10T09:41:07+01:00".into(),
        projects: vec![
            project("Orders.Api", "src", vec![1], None),
            project("Orders.Core", "src", vec![2], None),
            project("Shared.Kernel", "src", Vec::new(), Some(4.0)),
        ],
        ..BuildRun::default()
    };
    screen.controller.build_runs.insert("orders".into(), run);
    screen.press("Alt+b");
    let frame = screen.frame();
    assert!(matches!(screen.ui.overlay, Some(Overlay::Code(_))), "the code map: {frame}");
    assert!(frame.contains("building Orders 1/3"), "the build in the header: {frame}");
    assert!(frame.contains("✓ 4.0s") && frame.contains("building") && frame.contains("queued"), "{frame}");
    let view = |screen: &Screen| match &screen.ui.overlay {
        Some(Overlay::Code(view)) => (**view).clone(),
        _ => panic!("the code map"),
    };
    let picked = |screen: &Screen| view(screen).picked.unwrap_or_default();
    assert!(frame.contains("following what builds (w stops)"), "a running build is followed: {frame}");
    assert!(picked(&screen).contains("Orders.Core"), "on what builds now: {}", picked(&screen));
    screen.controller.build_runs.get_mut("orders").unwrap().built("Orders.Core", 9.0);
    screen.frame();
    assert!(picked(&screen).contains("Orders.Api"), "on to the next: {}", picked(&screen));
    screen.press("w");
    assert!(screen.frame().contains("w follows it"), "w stops it: {}", screen.frame());
    screen.press("a w");
    assert!(screen.frame().contains("shop"), "all the projects: {}", screen.frame());
    screen.press("B");
    let frame = screen.frame();
    let outside = ["Orders.Tests", "shop"];
    assert!(frame.contains("only the build's projects (B)"), "{frame}");
    assert!(outside.iter().all(|name| !frame.contains(name)), "what the build doesn't build: {frame}");
    assert!(view(&screen).following, "B keeps following");
    let built = screen.controller.build_runs.get_mut("orders").unwrap();
    built.built("Orders.Api", 11.0);
    built.finish(12.0, true);
    let frame = screen.frame();
    assert!(!view(&screen).following && picked(&screen).contains("Orders.Api"), "back where w was pressed");
    screen.press("B");
    assert!(screen.frame().contains("shop"), "B again: everything");

    assert!(frame.contains("Orders built in 12s · critical path 11s of 12s"), "{frame}");
    assert!(frame.contains("✓ 5.0s"), "Orders.Core's own time, from Shared.Kernel's end: {frame}");

    let answer = agent(&mut screen, "build_map", json!({ "app": "Orders" }), None);
    assert_eq!(answer["result"]["critical_path"], json!(["Shared.Kernel", "Orders.Core", "Orders.Api"]), "{answer}");
    assert_eq!(answer["result"]["projects"][1]["own_seconds"], 5.0, "{answer}");
    screen.press("b");
    assert!(!screen.frame().contains("critical path"), "b hides it: {}", screen.frame());
    screen.press("Esc");
    screen.controller.durations.add(lazyrunner_core::run::history::Kind::Build, "orders", "Orders", 12.0, true);
    screen.press("D Enter");
    let code = |screen: &Screen| match &screen.ui.overlay {
        Some(Overlay::Code(view)) => view.build.clone(),
        _ => None,
    };
    assert_eq!(code(&screen).as_deref(), Some("orders"), "Enter on a build in D: its map");
}

/// A capture of Orders (#83): Main calling Quote.Total for `total` ms and Rules.Tax for `tax`, on the CPU.
fn capture(at: &str, total: u32, tax: u32) -> lazyrunner_core::run::profile::Profile {
    let end = total + tax;
    let text = format!(
        r#"{{ "shared": {{ "frames": [ {{ "name": "Thread (1)" }}, {{ "name": "Orders!Orders.Api.Program.Main()" }},
        {{ "name": "Orders!Shop.Pricing.Quote.Total(int32)" }}, {{ "name": "Orders!Shop.Pricing.Rules.Tax()" }},
        {{ "name": "CPU_TIME" }} ] }}, "profiles": [ {{ "type": "evented", "events": [
        {{ "type": "O", "frame": 0, "at": 0 }}, {{ "type": "O", "frame": 1, "at": 0 }}, {{ "type": "O", "frame": 2, "at": 0 }},
        {{ "type": "O", "frame": 4, "at": 0 }}, {{ "type": "C", "frame": 4, "at": {total} }}, {{ "type": "C", "frame": 2, "at": {total} }},
        {{ "type": "O", "frame": 3, "at": {total} }}, {{ "type": "O", "frame": 4, "at": {total} }}, {{ "type": "C", "frame": 4, "at": {end} }},
        {{ "type": "C", "frame": 3, "at": {end} }}, {{ "type": "C", "frame": 1, "at": {end} }} ] }} ] }}"#
    );
    lazyrunner_core::run::profile::from_speedscope(&text, "orders", at, 10).unwrap()
}

/// #83: a capture opens as a flame chart in K - frames as wide as their time, the namespaces' split, the top frames -
/// h j k l, Enter and Backspace move and zoom, [ ] step through the captures and c compares; Esc goes back; Alt+p on
/// an app that isn't running opens its captures; an agent reads it with get_profile.
#[tokio::test]
async fn a_capture_opens_as_a_flame_chart_with_its_top_frames_and_compares_with_the_one_before() {
    let mut screen = screen("flame", json!({}));
    let kept = vec![capture("2026-11-12T12:00:00+01:00", 600, 200), capture("2026-11-12T12:05:00+01:00", 900, 100)];
    screen.controller.profiles.insert("orders".into(), kept);
    screen.controller.last_profiled = Some(("orders".into(), screen.ui.now));
    screen.frame();
    assert!(matches!(screen.ui.overlay, Some(Overlay::Flame(_))), "a capture just done opens on its own");
    let frame = screen.render(150, 40);
    insta::assert_snapshot!("flame_chart", frame);
    for said in [
        "› Profile Orders",
        "capture 2 of 2",
        "1000 ms on the CPU",
        "Quote.Total",
        "Shop.Pricing 100%",
        "TOP FRAMES BY SELF TIME",
    ] {
        assert!(frame.contains(said), "{said}: {frame}");
    }
    screen.press("k k");
    let picked = |screen: &Screen| match &screen.ui.overlay {
        Some(Overlay::Flame(view)) => (view.picked, view.zoom, view.capture, view.compare),
        _ => panic!("the chart"),
    };
    let (main_total, ..) = picked(&screen);
    screen.press("k Enter");
    let (quote, zoom, ..) = picked(&screen);
    assert_eq!(zoom, quote, "Enter zooms into the picked frame (from {main_total})");
    assert!(
        screen.render(150, 40).contains("Quote.Total  Shop.Pricing  900 ms in all (90%)"),
        "{}",
        screen.render(150, 40)
    );
    screen.press("Backspace [ c");
    let (_, _, capture, compare) = picked(&screen);
    assert_eq!((capture, compare), (0, false), "[ goes to the capture before; c there has none before it");
    screen.press("] c");
    assert!(screen.render(150, 40).contains("▲ +300 ms"), "compared: {}", screen.render(150, 40));
    let profile = agent(&mut screen, "profile_view", json!({ "app": "orders" }), None);
    assert_eq!(profile["result"]["top_frames"][0]["short"], "Quote.Total", "{profile}");
    assert_eq!(profile["result"]["top_frames"][0]["change_ms"], 300.0, "{profile}");
    screen.press("Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Health { .. })), "Esc: back to the Stack screen");
    screen.press("Esc Alt+p");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Flame(_))), "Alt+p on a stopped app: its captures");
    screen.press("+");
    assert_eq!(screen.controller.profile_seconds(), 15, "+ makes a capture longer, saved");
    screen.press("K");
    assert!(screen.ui.overlay.is_none(), "K closes it, as the Stack screen's own key");
    screen.press("Alt+p");

    (screen.ui.motion.enabled, screen.ui.reduced_motion) = (true, false);
    screen.press("Esc Alt+p");
    screen.ui.now += std::time::Duration::from_millis(130);
    let blooming = screen.render(150, 40);
    assert!(blooming.contains("all 1000 ms") && !blooming.contains("Program.Main"), "it blooms upward: {blooming}");
    screen.ui.now += std::time::Duration::from_secs(1);
    assert!(screen.render(150, 40).contains("Quote.Total"), "then the whole chart");
    (screen.ui.motion.enabled, screen.ui.reduced_motion) = (false, true);

    screen.press("Esc");
    with_requests(&mut screen);
    screen.press("H f");
    assert!(
        matches!(screen.ui.overlay, Some(Overlay::Flame(_))),
        "f in H: its app's profile (Orders is stopped: its last)"
    );
}

/// #35: K's Health tab - a card per app against its targets, an alert and its acknowledgement, the slowest endpoints
/// leading into H - the panel's chip while it's elsewhere, an agent's get_health and get_status, and K reopening on it.
#[tokio::test]
async fn the_health_tab_holds_each_app_to_its_targets_and_says_its_alerts() {
    use lazyrunner_core::run::health::Metric;
    use lazyrunner_core::run::requests::Finished;
    let mut screen = screen("health", json!({}));
    screen.running();
    let state = &mut screen.controller.states[0];
    (state.memory_mb, state.cpu) = (Some(3000.0), Some(12.0));
    for at in 0..30 {
        state.memory_history.push_back(1800.0 + at as f32 * 40.0);
        state.cpu_history.push_back(10.0 + (at % 5) as f32);
    }
    for (at, path) in
        ["/api/orders/42", "/api/orders/43", "/api/invoices/7", "/api/orders"].iter().cycle().take(16).enumerate()
    {
        let request = Finished {
            method: "GET".into(),
            path: path.to_string(),
            status: 200,
            ms: Some(40.0 + at as f64 * 35.0),
            ..Finished::default()
        };
        screen.controller.requests.add("orders", request, jiff::ZonedDateTime::now());
    }
    let now = screen.ui.now;
    screen.controller.health.step("orders", Metric::Memory, Some((3000.0, 2048.0)), now - Duration::from_secs(90));
    screen.controller.health.step("orders", Metric::Memory, Some((3000.0, 2048.0)), now - Duration::from_secs(30));
    assert_eq!(screen.controller.health.alerts().count(), 1);
    let frame = screen.frame();
    assert!(!frame.contains("K 1 alert"), "no chip: its column and the Health tab say it: {frame}");

    screen.press("K Tab Tab");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Health { .. })), "Map, Code, then Health");
    let frame = screen.render(130, 40);
    insta::assert_snapshot!("health_tab", frame);
    assert!(frame.contains("memory 3000 MB for 1m30s (a)"), "the alert on its card: {frame}");
    assert!(frame.contains("SLOWEST ENDPOINTS") && frame.contains("/api/orders/{id}"), "{frame}");
    assert!(!frame.contains("K 1 alert"), "no chip on the tab itself");
    for said in
        ["✗ 1 failing", "memory ▕", "of 16.0 GB", "● up", "Orders · targets", "memory           2048 MB   3000 MB ✗"]
    {
        assert!(frame.contains(said), "{said}: {frame}");
    }
    let wide = screen.render(170, 44);
    let names: Vec<String> = screen.controller.apps.iter().map(|app| app.name.clone()).collect();
    let row = wide.lines().find(|line| line.contains("◆ Orders")).unwrap_or_default();
    assert!(names[..3].iter().all(|name| row.contains(name.as_str())), "three cards in a row: {wide}");
    assert!(names.iter().all(|name| wide.contains(&format!(" {name} "))), "no app is cut off: {wide}");
    screen.press("v");
    assert!(screen.render(130, 40).contains("memory · last 60 s · ┄ 2048 MB"), "v: the cards chart memory");
    screen.controller.health.note("Orders memory 3000 MB, over its 2048 MB target for 1m00s", false);
    let frame = screen.render(130, 66);
    assert!(frame.contains("RECENT ALERTS") && frame.contains("! Orders memory 3000 MB"), "the log: {frame}");

    screen.ui.hover = Some(Target::Chart { app: 0, cell: 35 });
    let frame = screen.render(130, 40);
    assert!(
        frame.contains("memory 2960 MB ▲ of 2048 MB · 0 s ago")
            || frame.contains("memory 2960 MB of 2048 MB · 0 s ago"),
        "hover: that moment: {frame}"
    );
    screen.ui.hover = None;
    screen.press(", Backspace Backspace Backspace Backspace 5 0 0 Enter");
    assert_eq!(screen.controller.apps[0].health.p95_ms, 500, "{}", screen.last_log());
    assert_eq!(screen.controller.config["healthTargets"]["orders"]["p95Ms"], 500.0, "kept on this machine");
    assert!(screen.render(130, 40).contains("Orders · targets · editing"));
    screen.press("Esc s");
    assert!(screen.render(130, 40).contains("sorted: worst first (s)"), "{}", screen.render(130, 40));
    screen.press("s s s s");
    screen.press("a");
    assert!(screen.controller.health.alerts().all(|alert| alert.acknowledged));
    assert!(screen.frame().contains("acknowledged"), "{}", screen.frame());

    let health = agent(&mut screen, "health", json!({}), None);
    assert_eq!(health["result"]["alerts"][0]["metric"], "memory", "{health}");
    assert_eq!(health["result"]["apps"][0]["memory"]["over"], true, "{health}");
    let status = agent(&mut screen, "status", json!({}), None);
    assert_eq!(status["result"]["alerts"][0]["acknowledged"], true, "{status}");

    screen.press("G Enter");
    let endpoints = match &screen.ui.overlay {
        Some(Overlay::Requests(view)) => (matches!(view.tab, super::requests::Tab::Endpoints), view.app.clone()),
        _ => (false, None),
    };
    assert_eq!(endpoints, (true, Some("orders".to_string())), "Enter on an endpoint: its row in H");
    screen.press("Esc K");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Health { .. })), "K reopens the tab used last");
}

/// A .NET app's last minute of runtime counters: its heap growing, its thread pool's queue rising while its threads
/// climb from `starving_from` on, a few exceptions a second.
fn runtime_seconds(starving_from: usize) -> Vec<lazyrunner_core::run::runtime::Counters> {
    (0..60usize)
        .map(|at| {
            let rising = at.saturating_sub(starving_from) as f64;
            lazyrunner_core::run::runtime::Counters {
                gc_percent: 3.0,
                gen0: 4.0,
                gen1: 1.0,
                gen2: f64::from(u8::from(at % 20 == 0)),
                heap_mb: 120.0 + at as f64,
                allocated: 8_000_000.0,
                threads: 8.0 + rising,
                queue: rising * 6.0,
                completed: 30.0,
                exceptions: 4.0,
                contentions: 0.0,
                working_set_mb: 310.0,
                interval: 1.0,
            }
        })
        .collect()
}

/// #119: a .NET app's runtime on its Health card - heap and GC, the thread pool and exceptions - or why it can't be
/// read; the runtime charts; a starving thread pool's alert, Enter on it showing the pool's chart and offering p; the
/// column's info line; the targets `,` edits; an agent's get_status, get_health and its motion.
#[tokio::test]
async fn the_health_tab_reads_a_dotnet_apps_runtime_and_says_when_its_thread_pool_starves() {
    use lazyrunner_core::run::health::Metric;
    use lazyrunner_core::run::runtime::Reach;
    let mut screen = screen("runtime", json!({}));
    screen.running();
    screen.controller.states[1].up_generation = Some(1);
    screen.controller.pretend_runtime("orders", Reach::Reading(4100), &runtime_seconds(usize::MAX));
    screen.controller.pretend_runtime("billing", Reach::Refused(4242), &[]);
    screen.press("K Tab Tab");
    let frame = screen.render(130, 44);
    insta::assert_snapshot!("health_runtime_cards", frame);
    for said in
        ["heap ▕", "179 MB  gc 3%", "tp ", "8t 0q", "ex 4/s", "pid 4242 refuses", "another user's or an admin's"]
    {
        assert!(frame.contains(said), "{said}: {frame}");
    }
    assert!(frame.contains("thread pool") && frame.contains("time in gc"), "Orders' runtime targets: {frame}");
    screen.press("v v v v v");
    let frame = screen.render(130, 44);
    assert!(frame.contains("gc · last 60 s · ┄ 20%"), "v: the cards chart time in GC: {frame}");
    screen.press("v");
    assert!(screen.render(130, 44).contains("heap · last 60 s"), "then the heap");
    screen.ui.hover = Some(Target::Chart { app: 0, cell: 35 });
    assert!(screen.render(130, 44).contains("heap 178 MB · 1 s ago"), "{}", screen.render(130, 44));
    screen.ui.hover = None;

    screen.controller.pretend_runtime("orders", Reach::Reading(4100), &runtime_seconds(50));
    let now = screen.ui.now;
    let starving = screen.controller.runtime_of("orders").is_some_and(|runtime| runtime.starving(0.0));
    assert!(starving, "the queue rose five seconds while the threads climbed");
    screen.controller.health.step("orders", Metric::Starvation, Some((54.0, 0.0)), now);
    screen.press("g Enter");
    assert!(screen.last_log().contains("Orders's thread pool starves - p profiles its CPU"), "{}", screen.last_log());
    let frame = screen.render(130, 44);
    insta::assert_snapshot!("health_thread_pool_starving", frame);
    assert!(frame.contains("thread pool starves · p profile it"), "Enter: the pool's chart: {frame}");
    assert!(frame.contains("0 queued 54 queued ✗"), "over its target only now: {frame}");

    screen.press(",");
    let frame = screen.render(130, 44);
    assert!(frame.contains("exceptionsPerSecond") && frame.contains("heapGrowthPercent"), "{frame}");
    screen.press("k Backspace Backspace 5 Enter");
    assert_eq!(screen.controller.apps[0].health.exceptions_per_second, 5, "{}", screen.last_log());
    screen.press("Esc l l ,");
    assert!(!screen.render(130, 44).contains("gcPercent"), "Shop isn't .NET: no runtime targets");
    screen.press("Esc Esc Esc");

    let columns = screen.render(160, 30);
    assert!(columns.contains("⚙ gc 3% · tp 54q"), "the column's info line, first while it starves: {columns}");
    let status = agent(&mut screen, "status", json!({}), None);
    let orders = &status["result"]["apps"][0]["runtime"];
    assert_eq!((orders["gc_percent"].clone(), orders["queue"].clone()), (json!(3.0), json!(54.0)), "{status}");
    assert_eq!(orders["gen0_per_min"], 240.0, "{status}");
    assert!(status["result"]["apps"][1]["runtime"]["unavailable"].as_str().unwrap().contains("refuses"), "{status}");
    assert!(status["result"]["apps"][2].get("runtime").is_none(), "Shop isn't .NET: {status}");
    let health = agent(&mut screen, "health", json!({}), None);
    assert_eq!(health["result"]["apps"][0]["threadPool"]["value"], "54 queued", "{health}");
    assert_eq!(health["result"]["apps"][0]["threadPool"]["over"], true, "{health}");
    assert_eq!(health["result"]["apps"][0]["exceptions"]["target"], "5.0/s", "{health}");

    screen.press("K");
    assert!(!super::health::animating(&screen.ui, &screen.controller), "reduced motion: nothing moves");
    (screen.ui.motion.enabled, screen.ui.reduced_motion) = (true, false);
    screen.render(130, 44);
    assert!(super::health::animating(&screen.ui, &screen.controller), "beads piling up, the border throbbing");
    (screen.ui.motion.enabled, screen.ui.reduced_motion) = (false, true);
}

/// A few queued work items are over no target, whatever it is: the panel and an agent judge a queue as its alerts do.
#[tokio::test]
async fn a_passing_thread_pool_queue_is_not_over_its_target() {
    use lazyrunner_core::run::runtime::Reach;
    let mut screen = screen("queue", json!({}));
    screen.running();
    screen.press("K Tab Tab");
    let queued: Vec<_> = runtime_seconds(usize::MAX)
        .into_iter()
        .map(|second| lazyrunner_core::run::runtime::Counters { queue: 3.0, ..second })
        .collect();
    screen.controller.pretend_runtime("orders", Reach::Reading(4100), &queued);
    for target in [0, 2] {
        screen.controller.apps[0].health.thread_pool_queue = target;
        let frame = screen.render(130, 44);
        assert!(frame.contains(&format!("{target} queued  3 queued ✓")), "a passing queue is no problem: {frame}");
        assert!(frame.contains("✗ 0 failing"), "{frame}");
        let health = agent(&mut screen, "health", json!({}), None);
        let pool = &health["result"]["apps"][0]["threadPool"];
        assert_eq!((&pool["value"], &pool["over"]), (&json!("3 queued"), &json!(false)), "nor to an agent: {health}");
    }
}

/// Every screen starts with the bar of screens: another screen's key, or a click on its name, goes there - on the app
/// the open one is looking at - and the Map's boxes say what waits on each app in the others.
#[tokio::test]
async fn the_bar_of_screens_goes_from_one_to_another_on_the_app_looked_at() {
    use super::screens::Screen as Shown;
    let mut screen = screen("screens", json!({ "layout": "stacked" }));
    with_shop(&mut screen, &[("20260101000000_Init", true), ("20260301000000_Invoices", false)]);
    let orders = screen.controller.apps.iter().position(|app| app.key == "orders").unwrap();
    screen.ui.focus = screen.controller.apps.len() - 1;
    screen.ui.overlay = Some(Overlay::Stack { index: orders, opened: screen.ui.now });
    let frame = screen.render(150, 40);
    let bar = frame.lines().next().unwrap_or_default().to_string();
    for name in ["STACK", "H Requests", "M Migrations", "A Audit", "T Tests", "P Ports", "D Durations", "~ Timeline"] {
        assert!(bar.contains(name), "{name}: {bar}");
    }
    assert!(frame.contains("1 to apply (M)"), "the Map's box says what waits on it: {frame}");

    screen.press("H");
    let requests_of = |screen: &Screen| match &screen.ui.overlay {
        Some(Overlay::Requests(view)) => view.app.clone(),
        _ => None,
    };
    assert_eq!(requests_of(&screen).as_deref(), Some("orders"), "the picked app's requests");
    assert_eq!(screen.ui.focus, orders, "its column focused too");
    assert!(screen.frame().lines().next().is_some_and(|bar| bar.contains("REQUESTS")), "{}", screen.frame());
    screen.press("M");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Migrations { index: 0, .. })), "its context");
    screen.frame();
    screen.click(Target::Screen(Shown::Durations));
    assert!(matches!(screen.ui.overlay, Some(Overlay::Migrations { .. })), "no durations yet: it stays");
    screen.controller.durations.add(lazyrunner_core::run::history::Kind::Build, "orders", "Orders", 12.0, true);
    screen.click(Target::Screen(Shown::Durations));
    assert!(matches!(screen.ui.overlay, Some(Overlay::Durations { .. })), "a click on the bar");
    screen.press("T");
    let bar = screen.render(150, 40).lines().next().unwrap_or_default().to_string();
    assert!(bar.contains("A Audit"), "no screen keeps another's key: {bar}");
    screen.press("A");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Audit { .. })), "A goes to the audit from the tests too");
    screen.press("T");
    screen.press("~ D");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Durations { .. })), "from the timeline too");
    screen.press("D");
    assert!(screen.ui.overlay.is_none(), "a screen's own key still closes it");
}

#[tokio::test]
async fn esc_drops_a_filter_before_it_closes_the_problems_and_the_requests() {
    let mut screen = screen("esc-filters", json!({}));
    with_requests(&mut screen);
    screen.press("H / o r d Enter");
    screen.press("Esc");
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Requests(view)) if view.filter.is_empty()), "the filter goes");
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none(), "then it closes");
    fail(&mut screen, 0, 1);
    screen.press("E / e r r Enter");
    screen.press("Esc");
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Problems(view)) if view.filter.is_empty()), "the filter goes");
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none(), "then it closes");
}

// ---------------------------------------------------------------- the 1.96 polish

#[tokio::test]
async fn m_mutes_a_problem_for_the_session_u_shows_it_again_and_a_groups_them_by_app() {
    let mut screen = screen("problems-mute", json!({}));
    fail(&mut screen, 0, 1);
    let at = screen.ui.now;
    screen.controller.states[1].output.push_hued("warn: a slow query", Some(Hue::Yellow), at);
    screen.press("E m");
    let frame = screen.render(160, 30);
    assert!(frame.contains("1 muted (u shows them)") && !frame.contains("▌✗"), "the error is off the list: {frame}");
    screen.press("u");
    assert!(screen.render(160, 30).contains("▌~"), "u shows the muted one, dim");
    screen.press("a");
    let frame = screen.render(160, 30);
    let name = screen.controller.apps[1].name.to_uppercase();
    assert!(frame.contains("grouped by app") && frame.contains(&name), "{frame}");
}

#[tokio::test]
async fn a_fault_preset_sets_a_ready_made_fault_and_ctrl_s_keeps_them() {
    let mut screen = screen("fault-preset", json!({}));
    let npm = screen.controller.apps.iter().position(|app| matches!(app.kind, AppKind::Npm { .. })).unwrap();
    screen.ui.overlay = Some(Overlay::Stack { index: npm, opened: screen.ui.now });
    screen.press("f Up Right Right");
    assert!(screen.render(160, 40).contains("1 in 5 calls fails with 503"), "the preset says what it does");
    screen.press("Enter");
    let fault = screen.controller.faults().first().cloned().expect("set");
    assert_eq!(fault.said(), "503 · 20%");
    screen.press("Ctrl+S");
    assert!(screen.controller.faults_kept() && screen.render(160, 40).contains("kept beyond this session"));
}

#[tokio::test]
async fn the_log_levels_box_counts_each_categorys_lines_a_minute_and_shows_the_loud_ones() {
    let mut screen = screen("log-rates", json!({}));
    let at = screen.ui.now;
    for _ in 0..40 {
        screen.controller.states[0].output.push("info: Microsoft.AspNetCore.Hosting.Diagnostics[1]", at);
    }
    screen.ui.focus = 0;
    screen.press("Alt+l");
    let frame = screen.render(200, 40);
    assert!(frame.contains("LOUD CATEGORIES") && frame.contains("40/min"), "{frame}");
}

#[tokio::test]
async fn d_shows_a_changed_settings_files_keys_never_their_values() {
    use lazyrunner_core::run::branch_changes::{Change, What};
    let mut screen = screen("branch-keys", json!({}));
    let keys = vec![('+', "ConnectionStrings:Db".to_string()), ('~', "Logging:LogLevel:Default".to_string())];
    let text = "Orders appsettings.Development.json (2 keys)".to_string();
    let change = Change { app: None, what: What::Settings, short: text.clone(), text, fix: None, keys };
    screen.controller.branch_changes = Some(("main".into(), "feature/x".into(), vec![change]));
    screen.press("Alt+g d");
    let frame = screen.frame();
    assert!(
        frame.contains("+ ConnectionStrings:Db")
            && frame.contains("~ Logging:LogLevel:Default")
            && frame.contains("•••"),
        "{frame}"
    );
}

#[tokio::test]
async fn alt_dot_lists_the_last_repeatable_actions_and_a_count_repeats_a_test_run() {
    let mut screen = screen("repeat-history", json!({}));
    screen.press("Alt+.");
    assert!(screen.last_log().starts_with("Nothing to repeat yet"), "{}", screen.last_log());
    screen.ui.again = Some(super::repeat::Again::Tests { keys: Vec::new(), failed_only: false });
    super::repeat::tick(&mut screen.ui, &mut screen.controller);
    assert_eq!(screen.ui.again_history.len(), 1, "a new repeatable action goes into the history");
    screen.press("Alt+.");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Repeats { .. })));
    screen.press("Esc 3 .");
    assert!(screen.ui.repeat_left.as_ref().is_some_and(|(_, left, _)| *left == 2), "two more runs to come");
}

#[tokio::test]
async fn an_agent_adds_a_database_copy_and_following_it_the_database_screen_opens_on_it() {
    let mut screen = screen("agent-add-db", json!({}));
    let path = screen.temp.join("secrets.json");
    let secrets = "{\n  \"DefaultConnection\": \"Server=localhost;Database=ShopLocal;Trusted_Connection=True\"\n}\n";
    std::fs::write(&path, secrets).unwrap();
    let groups = lazyrunner_core::run::secrets::groups(secrets);
    let picker = Picker {
        path: path.clone(),
        groups,
        group: 0,
        index: 0,
        top: 0,
        filter: String::new(),
        filtering: false,
        new_name: None,
    };
    screen.ui.picker = Some(picker);
    let add =
        |screen: &mut Screen, args: &Value| crate::agent::drive::add_database_at(&mut screen.controller, &path, args);
    let refused = add(&mut screen, &json!({ "name": "ShopCopy", "switch": true }));
    assert!(matches!(refused, Err(("needs_confirm", _))), "switching to it needs confirm: {refused:?}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), secrets, "nothing added before it's confirmed");
    let args = json!({ "name": "ShopCopy" });
    let did = add(&mut screen, &args).unwrap();
    assert_eq!(did, "add the database ShopCopy (a copy of ShopLocal @ localhost), not in use yet");
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("//\"DefaultConnection\": \"Server=localhost;Database=ShopCopy;")
    );
    screen.ui.follow.on = true;
    let result = json!({ "doing": did });
    super::follow::agent_call(&mut screen.ui, &mut screen.controller, "add_database", &args, &result, "claude-code");
    let picker = screen.ui.picker.as_ref().expect("the database screen");
    assert_eq!(picker.entries()[picker.index].database, "ShopCopy", "on the row it added");
    assert!(matches!(add(&mut screen, &args), Err(("nothing_to_do", _))), "it's there already");
}

// ---------------------------------------------------------------- the startup doctor closing

#[tokio::test]
async fn the_doctors_outline_shrinks_away_but_not_into_a_reopen_it_would_stay_under() {
    let mut screen = screen("doctor-ghost", json!({}));
    screen.ui.overlay = None;
    screen.ui.last_checks = Some((screen.ui.now, Vec::new()));
    assert!(super::ghost::animating(&screen.ui), "it shrinks as the doctor closes");
    screen.ui.exit = Some(super::Exit::Reopen { root: PathBuf::new(), start: false });
    super::reload::farewell(&mut screen.ui);
    assert!(!super::ghost::animating(&screen.ui), "not in the frame left on screen for the next lazyrunner");
}

// ---------------------------------------------------------------- the audit's rest of the solution

#[tokio::test]
async fn the_audit_lists_the_rest_of_the_solution_after_the_apps_and_where_each_package_is() {
    use lazyrunner_core::run::audit::{Fix, Package, REST, Severity};
    let mut screen = screen("audit-rest", json!({}));
    let repo = TempDir::new("audit-rest-repo");
    lazyrunner_core::testing::write(repo.join("Shop.sln"), "");
    screen.controller.root = repo.path().to_path_buf();
    let rest = screen.controller.audit_apps().len() - 1;
    assert_eq!(screen.controller.audit_apps()[rest].key, REST, "a repo with a solution: after the apps");
    let package = Package {
        name: "Example.Mapper".into(),
        current: "16.1.1".into(),
        wanted: Some("16.1.1".into()),
        latest: Some("16.3.0".into()),
        direct: true,
        severity: Some(Severity::High),
        advisories: Vec::new(),
        fix: Some(Fix { package: "Example.Mapper".into(), version: "16.3.0".into(), major: false }),
        via: Vec::new(),
        projects: vec![
            "services/Tracking/Tracking.csproj".into(),
            "services/Tracking.Domain/Tracking.Domain.csproj".into(),
        ],
        ..Package::default()
    };
    screen.controller.handle(Event::Audit { key: REST.into(), result: Ok(vec![package].into()) });
    super::audit::open(&mut screen.ui, &screen.controller);
    let Some(Overlay::Audit { app, .. }) = &screen.ui.overlay else { panic!("the audit view") };
    assert_eq!(*app, rest, "it opens on the worst finding");
    screen.press("l");
    let frame = screen.render(200, 40);
    assert!(frame.contains("Rest of the solution"), "{frame}");
    assert!(frame.contains("direct in Tracking.csproj, Tracking."), "{frame}");
    assert!(frame.contains("dotnet add services/Tracking/Tracking."), "the fix, per project: {frame}");
}

// ---------------------------------------------------------------- O: open in the editor (#107)

/// What the editor was last asked to open.
fn last_opened() -> Option<String> {
    OPENED.with(|opened| opened.borrow().last().cloned())
}

#[tokio::test]
async fn o_opens_the_last_errors_own_frame_and_asks_which_when_the_stack_has_more() {
    let mut screen = screen("editor-column", json!({ "editor": "myeditor --goto {file}:{line}" }));
    let repo = TempDir::new("editor-column-repo");
    let (pricing, cart) = (repo.join("Orders/Pricing.cs"), repo.join("Orders/Cart.cs"));
    lazyrunner_core::testing::write(&pricing, "");
    lazyrunner_core::testing::write(&cart, "");
    screen.controller.root = repo.path().to_path_buf();
    let frame = |file: &std::path::Path, line: u32| {
        format!("         at Orders.Pricing.Quote() in {}:line {line}", file.display())
    };
    let error = |frames: &[String]| {
        let mut lines =
            vec!["fail: Orders.Pricing[0]".to_string(), "      System.InvalidOperationException: no price".into()];
        lines.extend(frames.iter().cloned());
        lines
    };
    let one = error(&[frame(&pricing, 12)]);
    screen.output(&one.iter().map(String::as_str).collect::<Vec<_>>());
    screen.press("O");
    assert_eq!(last_opened(), Some(format!("myeditor --goto {}:12", pricing.display())), "one place: straight away");

    let two = error(&[frame(&pricing, 12), frame(&cart, 30)]);
    screen.output(&two.iter().map(String::as_str).collect::<Vec<_>>());
    screen.press("O");
    let Some(Overlay::Places { places, index, .. }) = &screen.ui.overlay else { panic!("it asks which") };
    assert_eq!((places.len(), *index), (2, 0), "the first own place picked");
    let frame_shown = screen.render(160, 40);
    assert!(frame_shown.contains("Pricing.cs:12") && frame_shown.contains("Cart.cs:30"), "{frame_shown}");
    screen.press("j Enter");
    assert_eq!(last_opened(), Some(format!("myeditor --goto {}:30", cart.display())));
    assert!(screen.ui.overlay.is_none(), "it closes");
}

#[tokio::test]
async fn o_in_the_tests_view_opens_a_failures_frame_or_a_passing_tests_method() {
    let mut screen = screen("editor-tests", json!({ "editor": "myeditor --goto {file}:{line}" }));
    let repo = TempDir::new("editor-tests-repo");
    let cart: std::path::PathBuf = repo.join("tests/Orders.Tests/CartTests.cs").components().collect();
    lazyrunner_core::testing::write(
        &cart,
        "namespace Orders.Tests;\npublic class CartTests\n{\n    public void Adds() { }\n}\n",
    );
    screen.controller.root = repo.path().to_path_buf();
    with_suites(&mut screen);
    let stack = format!("at Orders.Tests.CartTests.Totals() in {}:line 9", cart.display());
    screen.controller.suites.as_mut().unwrap()[0].tests[1].stack = stack;
    screen.ui.overlay = Some(Overlay::Tests { index: 2, scroll: 0, picking: None });
    screen.press("O");
    assert_eq!(last_opened(), Some(format!("myeditor --goto {}:9", cart.display())), "the suite's failed test");
    super::editor::test(&mut screen.ui, &mut screen.controller, "dotnet:orders", "Orders.Tests.CartTests.Adds");
    assert_eq!(last_opened(), Some(format!("myeditor --goto {}:4", cart.display())), "a passing one: its method");
}

#[tokio::test]
async fn an_agent_opens_a_file_in_the_editor_only_after_a_yes() {
    let mut screen = screen("editor-agent", json!({ "editor": "myeditor --goto {file}:{line}" }));
    let repo = TempDir::new("editor-agent-repo");
    let file: std::path::PathBuf = repo.join("src/Orders/Pricing.cs").components().collect();
    lazyrunner_core::testing::write(&file, "");
    screen.controller.root = repo.path().to_path_buf();
    let asked = agent(&mut screen, "open_in_editor", json!({ "file": "Pricing.cs", "line": 7 }), None);
    assert_eq!(asked["code"], "needs_confirm", "{asked}");
    let gone = agent(&mut screen, "open_in_editor", json!({ "file": "Gone.cs", "confirm": true }), None);
    assert_eq!(gone["code"], "not_found", "{gone}");
    let done = agent(&mut screen, "open_in_editor", json!({ "file": "Pricing.cs", "line": 7, "confirm": true }), None);
    assert_eq!(done["ok"], true, "{done}");
    assert_eq!(last_opened(), Some(format!("myeditor --goto {}:7", file.display())));
}

#[tokio::test]
async fn the_place_opened_lights_up_and_its_arrow_rises_before_the_chooser_closes() {
    let mut screen = screen("editor-motion", json!({ "editor": "myeditor --goto {file}:{line}" }));
    let repo = TempDir::new("editor-motion-repo");
    let (pricing, cart) = (repo.join("Pricing.cs"), repo.join("Cart.cs"));
    lazyrunner_core::testing::write(&pricing, "");
    lazyrunner_core::testing::write(&cart, "");
    screen.controller.root = repo.path().to_path_buf();
    let places = [(&pricing, 12), (&cart, 30)].map(|(file, line)| super::editor::Place {
        file: file.clone(),
        line: Some(line),
        column: None,
        own: true,
        text: String::new(),
    });
    super::editor::open(&mut screen.ui, &mut screen.controller, places.to_vec(), "a stack");
    (screen.ui.motion.enabled, screen.ui.reduced_motion) = (true, false);
    screen.render(160, 40);
    screen.ui.now += std::time::Duration::from_secs(1);
    screen.render(160, 40);
    screen.press("Enter");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Places { opening: Some(_), .. })), "it stays a moment");
    assert!(screen.ui.is_animating(&screen.controller));
    let shown = screen.render(160, 40);
    assert!(shown.contains('↗'), "the arrow rises from it: {shown}");
    screen.ui.now += std::time::Duration::from_millis(500);
    super::editor::settle(&mut screen.ui);
    assert!(screen.ui.overlay.is_none(), "then it closes");
}

// ---------------------------------------------------------------- a snapshot of the run (#106)

#[tokio::test]
async fn a_snapshot_is_a_masked_read_only_page_holding_what_get_view_answers_for_it() {
    let mut screen = screen("snapshot", json!({}));
    screen.output(&["fail: Orders.Db[0]", "      Login failed: Server=db;User Id=sa;Password=hunter2;"]);
    super::snapshot::take(&mut screen.ui, &mut screen.controller);
    let folder = screen.controller.state_folder().join("snapshots");
    let file = std::fs::read_dir(&folder).expect("its folder").flatten().next().expect("written").path();
    let page = std::fs::read_to_string(&file).expect("readable");
    assert!(page.contains(r#"<script type="application/json" id="snapshot">"#), "its JSON in it");
    assert!(page.contains("Login failed") && !page.contains("hunter2"), "the last error, masked");
    assert!(copied().last().is_some_and(|text| text.ends_with(".html")), "its path copied: {:?}", copied());
    assert!(super::snapshot::chip(&screen.ui).is_some(), "the panel says so");
    let answer = agent(&mut screen, "snapshot", json!({}), None);
    assert_eq!(answer["result"]["apps"][0]["key"], "orders", "{answer}");
    assert!(!answer.to_string().contains("hunter2"), "masked for an agent too");
}

// ---------------------------------------------------------------- code coverage (#33)

/// Coverage on; Billing.Tests references coverlet and has two full runs (80.1%, then 78.0%: Invoice.cs lost 20 points,
/// Totals.cs gained 6), Shop two (61.0%, then 62.2%), and Orders.Tests has no coverlet. Its files are under `root`.
fn with_coverage(screen: &mut Screen, root: &std::path::Path) {
    use lazyrunner_core::run::coverage::{Coverage, FileCoverage};
    with_suites(screen);
    screen.controller.set_toggle(Toggle::Coverage, true);
    screen.controller.suites.as_mut().expect("the sample's suites")[1].coverage.coverlet = true;
    let file = |path: &str, percent, first_uncovered| FileCoverage {
        path: root.join(path).components().collect::<PathBuf>().display().to_string(),
        percent,
        first_uncovered,
    };
    let (invoice, totals) = ("src/Billing/Invoice.cs", "src/Billing/Totals.cs");
    let history = &mut screen.controller.coverage;
    history.record(
        "dotnet:billing",
        Coverage { percent: 80.1, files: vec![file(invoice, 90.0, None), file(totals, 60.0, Some(7))] },
    );
    history.record(
        "dotnet:billing",
        Coverage { percent: 78.0, files: vec![file(invoice, 70.0, Some(12)), file(totals, 66.0, Some(9))] },
    );
    history.record("npm:shop", Coverage { percent: 61.0, files: vec![file("web/shop/src/cart.ts", 50.0, None)] });
    history.record("npm:shop", Coverage { percent: 62.2, files: vec![file("web/shop/src/cart.ts", 55.0, None)] });
}

#[tokio::test]
async fn the_tests_view_shows_each_suites_coverage_its_change_and_the_files_that_changed_most() {
    let mut screen = screen("snap-tests-coverage", json!({}));
    with_coverage(&mut screen, std::path::Path::new("/work/sample"));
    screen.press("T");
    screen.ui.overlay = Some(Overlay::Tests { index: 4, scroll: 0, picking: None });
    let frame = screen.render(150, 32);
    assert!(frame.contains("78.0% (−2.1) ███"), "Billing.Tests, its bar beside it: {frame}");
    assert!(frame.contains("62.2% (+1.2)"), "Shop: {frame}");
    assert!(frame.contains("! no coverlet"), "Orders.Tests can't collect it: {frame}");
    assert!(frame.contains("COVERAGE 78.0% (−2.1)  ██████▍   was 80.1%"), "{frame}");
    let (invoice, totals) =
        (frame.find("−20.0  70.0%  src/Billing/Invoice.cs:12"), frame.find("src/Billing/Totals.cs:9"));
    assert!(invoice.is_some() && invoice < totals, "the drop first, at its first line not covered: {frame}");
    insta::assert_snapshot!(frame);
    let narrow = screen.frame();
    let billing = narrow.lines().find(|line| line.contains("▸ ✓ Billing.Tests")).unwrap_or_default();
    assert!(billing.contains("78.0% (−2.1) ████▊"), "a shorter bar at 110 columns, not none: {narrow}");

    screen.ui.overlay = Some(Overlay::Tests { index: 2, scroll: 0, picking: None });
    assert!(screen.render(150, 32).contains("! no coverage - coverlet not referenced"), "said where it applies");
    let suites = screen.controller.suites.as_mut().expect("the sample's suites");
    (suites[1].status, suites[1].coverage.collecting) = (lazyrunner_core::run::suites::Status::Running, true);
    let running = screen.render(150, 32);
    assert!(running.lines().any(|line| line.contains("Billing.Tests") && line.contains(" coverage ")), "{running}");

    screen.controller.set_toggle(Toggle::Coverage, false);
    let off = screen.render(150, 32);
    assert!(!off.contains("78.0%") && !off.contains("no coverlet") && !off.contains(" coverage "), "off: {off}");
}

#[tokio::test]
async fn a_finished_runs_coverage_eases_to_its_new_value_then_a_glint_sweeps_its_change() {
    use super::theme::C;
    let mut screen = screen("coverage-ease", json!({}));
    with_coverage(&mut screen, std::path::Path::new("/work/sample"));
    screen.press("T");
    let now = screen.ui.now;
    screen.controller.suites.as_mut().expect("the sample's suites")[1].coverage.read_at = Some(now);
    let row = |screen: &Screen| {
        let billing = &screen.controller.suites.as_deref().expect("the sample's suites")[1];
        super::coverage::row(&screen.ui, &screen.controller, billing, false, 40)
    };
    let lit = |segs: &[super::seg::Seg]| segs.iter().filter(|seg| seg.bg == Some(C::Red) && seg.fg == C::Black).count();
    let text = |segs: &[super::seg::Seg]| segs.iter().map(|seg| seg.text.as_str()).collect::<String>();
    assert!(text(&row(&screen)).starts_with(" 80.1% (±0.0) ██████▍"), "from the old value, bar and all");
    assert!(screen.ui.is_animating(&screen.controller));
    screen.ui.now = now + Duration::from_millis(200);
    let easing = text(&row(&screen));
    assert!(!easing.starts_with(" 80.1%") && !easing.starts_with(" 78.0%"), "on its way: {easing}");
    let mut swept = Vec::new();
    for millis in (300..800).step_by(50) {
        screen.ui.now = now + Duration::from_millis(millis);
        let segs = row(&screen);
        assert!(text(&segs).starts_with(" 78.0% (−2.1)"), "there by then");
        swept.push(lit(&segs));
    }
    assert!(swept.iter().any(|lit| *lit > 0), "the loss glints red as it sweeps across: {swept:?}");
    assert_eq!(swept.last(), Some(&0), "once");
    screen.ui.now = now + Duration::from_secs(1);
    assert_eq!(lit(&row(&screen)), 0);
    assert!(!super::coverage::animating(&screen.ui, &screen.controller), "done moving");
    screen.ui.now = now + Duration::from_millis(400);
    screen.controller.set_toggle(Toggle::ReducedMotion, true);
    screen.frame();
    let still = row(&screen);
    assert!(text(&still).starts_with(" 78.0% (−2.1)") && lit(&still) == 0, "at once, no glint");
}

#[tokio::test]
async fn a_suite_that_lost_more_than_a_point_gets_a_chip_that_opens_the_tests_view_on_it() {
    let mut screen = screen("coverage-drop", json!({}));
    with_coverage(&mut screen, std::path::Path::new("/work/sample"));
    screen.frame();
    assert!(!screen.frame().contains("coverage −2.1"), "nothing new since lazyrunner knew it");
    let billing = &mut screen.controller.suites.as_mut().expect("the sample's suites")[1];
    (billing.last_run, billing.coverage.read_at) = (Some(jiff::ZonedDateTime::now()), Some(screen.ui.now));
    screen.ui.motion.enabled = true;
    let frame = screen.frame();
    assert!(frame.contains(" T  coverage −2.1"), "{frame}");
    let popping = super::motion::Spot::Hint(format!("new {}", super::coverage::CHIP_KEY));
    assert!(screen.ui.motion.lit(&popping, screen.ui.now).is_some(), "it pops in as the other chips do");
    screen.click(Target::CoverageDrop);
    assert!(matches!(screen.ui.overlay, Some(Overlay::Tests { index: 4, .. })), "on Billing.Tests");
    screen.frame();
    assert!(!screen.frame().contains("coverage −2.1"), "having it open cleared the chip");
}

#[tokio::test]
async fn o_on_a_suite_without_failures_opens_the_file_that_lost_coverage_at_its_first_uncovered_line() {
    let mut screen = screen("editor-coverage", json!({ "editor": "myeditor --goto {file}:{line}" }));
    let repo = TempDir::new("editor-coverage-repo");
    let invoice: PathBuf = repo.join("src/Billing/Invoice.cs").components().collect();
    lazyrunner_core::testing::write(&invoice, "");
    lazyrunner_core::testing::write(repo.join("src/Billing/Totals.cs"), "");
    screen.controller.root = repo.path().to_path_buf();
    with_coverage(&mut screen, repo.path());
    screen.ui.overlay = Some(Overlay::Tests { index: 4, scroll: 0, picking: None });
    screen.press("O");
    let Some(Overlay::Places { places, index, .. }) = &screen.ui.overlay else { panic!("it asks which file") };
    assert_eq!((places.len(), *index), (2, 0), "the drop picked");
    screen.press("Enter");
    assert_eq!(last_opened(), Some(format!("myeditor --goto {}:12", invoice.display())));
}

#[tokio::test]
async fn an_agent_gets_each_suites_coverage_its_change_and_the_files_that_changed_most() {
    let mut screen = screen("coverage-agent", json!({}));
    with_coverage(&mut screen, std::path::Path::new("/work/sample"));
    let answer = agent(&mut screen, "tests", json!({}), None);
    let suites = &answer["result"]["suites"];
    let billing = &suites[1]["coverage"];
    assert_eq!((billing["percent"].clone(), billing["change"].clone()), (json!(78.0), json!(-2.1)), "{answer}");
    let invoice = &billing["most_changed_files"][0];
    assert_eq!(invoice["file"], "src/Billing/Invoice.cs", "{answer}");
    assert_eq!((invoice["change"].clone(), invoice["first_uncovered_line"].clone()), (json!(-20.0), json!(12)));
    assert!(suites[0]["coverage"]["missing"].is_string(), "Orders.Tests has no coverlet: {answer}");
    screen.controller.set_toggle(Toggle::Coverage, false);
    let off = agent(&mut screen, "tests", json!({}), None);
    assert!(off["result"]["suites"][1].get("coverage").is_none(), "off: as before");
}

#[tokio::test]
async fn every_doctor_check_has_an_icon_of_its_own() {
    let mut screen = screen("doctor-icons", json!({}));
    screen.controller.set_toggle(Toggle::Coverage, true);
    let checks = lazyrunner_core::run::checks::checks(&screen.controller);
    let names: Vec<&str> = checks.iter().map(|check| check.name.as_str()).collect();
    for name in ["dotnet-trace", "sqlcmd", "SqlPackage", "Database", "Coverage"] {
        assert!(names.contains(&name), "{name} is checked: {names:?}");
    }
    let bare: Vec<&str> = checks
        .iter()
        .filter(|check| check.language.is_none() && super::icons::check(&check.name).is_none())
        .map(|check| check.name.as_str())
        .collect();
    assert!(bare.is_empty(), "no icon: {bare:?}");
}

#[tokio::test]
async fn the_doctor_checks_what_coverage_needs_only_with_the_setting_on_and_f_adds_it() {
    use super::checklist::Fix;
    use lazyrunner_core::run::coverage_needs::CHECK;
    let mut screen = screen("doctor-coverage", json!({}));
    let names = |screen: &Screen| -> Vec<String> {
        lazyrunner_core::run::checks::checks(&screen.controller).into_iter().map(|check| check.name).collect()
    };
    assert!(!names(&screen).iter().any(|name| name == CHECK), "coverage off: nothing to check");
    screen.controller.set_toggle(Toggle::Coverage, true);
    assert!(names(&screen).iter().any(|name| name == CHECK));

    let detail = "Orders.Tests: no coverlet.collector - `dotnet add tests/Orders.Tests/Orders.Tests.csproj package \
                  coverlet.collector` - f adds it";
    let items = vec![Item { name: CHECK.into(), status: Status::Warn, detail: detail.into() }];
    let mut list = Checklist::fixed(items, Vec::new(), "");
    assert_eq!(list.fix_of(0), Some(Fix::Coverage));
    assert!(!Fix::Coverage.safe(), "it changes the projects: f, not a");
    let now = screen.ui.now;
    list.update(now, &mut screen.controller);
    screen.ui.overlay = Some(Overlay::Checklist(Box::new(list)));
    let frame = screen.render(110, 40);
    assert!(frame.contains("PACKAGES") && frame.contains("! Coverage") && frame.contains(" FIX "), "{frame}");
    assert!(frame.contains("f     adds them"), "{frame}");
    assert!(frame.contains("those suites' code coverage"), "what it blocks: {frame}");
    let wide = screen.render(220, 40);
    assert!(wide.contains("coverlet.collector` - f adds it"), "the whole of what fixes it: {wide}");
    let ok = vec![Item { name: CHECK.into(), status: Status::Ok, detail: "all 3 suites can collect it".into() }];
    assert_eq!(Checklist::fixed(ok, Vec::new(), "").fix_of(0), None, "both present: nothing to fix");
}

// ---------------------------------------------------------------- the parsed view (v, #27)

/// An Orders run as ASP.NET's console logger prints it: its host's entries, two EF Core commands, a worker polling
/// again and again, a warning, an exception with its stack, a debug entry.
fn orders_log(screen: &mut Screen) {
    let at = screen.ui.now - Duration::from_secs(5);
    let lines = [
        ("Using launch settings from Properties/launchSettings.json...", Hue::Gray),
        ("info: Microsoft.Hosting.Lifetime[14]", Hue::Cyan),
        ("      Now listening on: http://localhost:5001", Hue::Green),
        ("info: Microsoft.EntityFrameworkCore.Database.Command[20101]", Hue::Cyan),
        (
            "      Executed DbCommand (12ms) [Parameters=[@__id_0='5'], CommandType='Text', CommandTimeout='30']",
            Hue::Gray,
        ),
        ("      SELECT [o].[Id], [o].[Total]", Hue::Gray),
        ("      FROM [Orders] AS [o]", Hue::Gray),
        ("info: Microsoft.EntityFrameworkCore.Database.Command[20101]", Hue::Cyan),
        ("      Executed DbCommand (48ms) [Parameters=[], CommandType='Text', CommandTimeout='30']", Hue::Gray),
        ("      SELECT [l].[Id] FROM [Lines] AS [l]", Hue::Gray),
        ("info: Orders.Worker[1]", Hue::Cyan),
        ("      Polled the queue: 0 messages", Hue::Gray),
        ("info: Orders.Worker[1]", Hue::Cyan),
        ("      Polled the queue: 2 messages", Hue::Gray),
        ("info: Orders.Worker[1]", Hue::Cyan),
        ("      Polled the queue: 1 messages", Hue::Gray),
        ("warn: Orders.Api.Checkout[3]", Hue::Yellow),
        ("      Card declined for order 42", Hue::DarkYellow),
        ("      retrying once", Hue::DarkYellow),
        ("fail: Microsoft.AspNetCore.Diagnostics.DeveloperExceptionPageMiddleware[1]", Hue::Red),
        ("      An unhandled exception has occurred while executing the request.", Hue::Red),
        ("      System.InvalidOperationException: the basket is empty", Hue::Red),
        ("         at Microsoft.AspNetCore.Routing.EndpointMiddleware.Invoke(HttpContext context)", Hue::Red),
        (r"         at Orders.Api.Checkout.Pay() in C:\src\Orders\Checkout.cs:line 42", Hue::Red),
        (r"         at Orders.Api.Checkout.Post() in C:\src\Orders\Checkout.cs:line 17", Hue::Red),
        (
            "         at Microsoft.AspNetCore.Diagnostics.DeveloperExceptionPageMiddlewareImpl.Invoke(HttpContext c)",
            Hue::Red,
        ),
        ("dbug: Orders.Cache[7]", Hue::DarkGray),
        ("      Cache warm", Hue::DarkGray),
    ];
    for (line, hue) in lines {
        screen.controller.states[0].add_line(line, hue, at);
    }
}

/// The wall clock's times in a frame: they change from run to run.
fn clock_masked(frame: String) -> String {
    let times = regex::Regex::new(r"\d\d:\d\d:\d\d").unwrap();
    times.replace_all(&frame, "hh:mm:ss").into_owned()
}

#[tokio::test]
async fn v_shows_a_column_as_log_entries_and_enter_unfolds_a_stack() {
    let mut screen = screen("parsed-view", json!({}));
    orders_log(&mut screen);
    screen.press("z");
    let raw = screen.frame();
    screen.press("v");
    let frame = clock_masked(screen.frame());
    insta::assert_snapshot!("parsed_view", frame);
    assert!(frame.contains("parsed · 28 lines → 8 entries"), "the title says what v did: {frame}");
    assert!(frame.contains("▐ERR▌") && frame.contains("▐WRN▌") && frame.contains("▐DBG▌"), "{frame}");
    assert!(frame.contains("EFCore.Command") && frame.contains("SQL 12 ms"), "{frame}");
    assert!(frame.contains("Polled the queue: 1 messages ×3"), "the newest of the repeats, counted: {frame}");
    assert!(frame.contains(r"at Orders.Api.Checkout.Pay() in C:\src\Orders\Checkout.cs:line 42"), "{frame}");
    assert!(frame.contains("▸ +3 frames") && !frame.contains("Checkout.Post()"), "the rest folded: {frame}");
    assert!(frame.contains("Microsoft.AspNetCore.Diagnostics.DeveloperExceptionPageMiddleware"), "notice: {frame}");
    assert_eq!(screen.controller.config["columnViews"]["orders"], "parsed", "kept for the app");

    screen.press("Enter");
    let frame = clock_masked(screen.frame());
    insta::assert_snapshot!("parsed_view_unfolded", frame);
    assert!(frame.contains("╭▐ERR▌") && frame.contains("Checkout.Post()") && frame.contains("╰"), "{frame}");
    screen.press("Enter");
    assert!(screen.frame().contains("▸ +3 frames"), "Enter folds it again");

    screen.press("v");
    assert_eq!(screen.controller.states[0].view, lazyrunner_core::output::ColumnView::Raw);
    assert_eq!(screen.controller.config["columnViews"]["orders"], "raw");
    assert!(screen.frame().contains("raw · 8 entries → 28 lines"));
    screen.ui.now += Duration::from_secs(3);
    assert_eq!(screen.frame(), raw, "back to exactly what the app printed");
}

#[tokio::test]
async fn each_column_keeps_its_view_and_a_setting_picks_the_one_new_columns_start_with() {
    use lazyrunner_core::output::ColumnView;
    let mut screen = screen("parsed-kept", json!({ "columnView": "parsed" }));
    let views = |screen: &Screen| screen.controller.states.iter().map(|state| state.view).collect::<Vec<_>>();
    assert!(views(&screen).iter().all(|view| *view == ColumnView::Parsed), "the default for every column");
    screen.press("v");
    assert_eq!(views(&screen)[0], ColumnView::Raw);
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(screen.temp.join("config.json")).unwrap()).unwrap();
    let project = screen.controller.project.id.clone();
    assert_eq!(saved["projects"][&project]["columnViews"]["orders"], "raw", "in the project's section");
    screen.controller.states[0].view = ColumnView::Parsed;
    screen.controller.reload_settings();
    assert_eq!(views(&screen)[0], ColumnView::Raw, "read back");
    assert_eq!(views(&screen)[1], ColumnView::Parsed);
}

#[tokio::test]
async fn search_marks_copy_and_the_level_filter_go_by_entries_in_the_parsed_view() {
    let mut screen = screen("parsed-search", json!({}));
    orders_log(&mut screen);
    screen.press("z v / b a s k e t Enter");
    let state = &screen.controller.states[0];
    let index = screen.ui.search.as_ref().and_then(|search| search.index).expect("a match");
    let entry = state.output.entries().of(state.output.number_at(index)).unwrap().clone();
    assert_eq!(entry.level, lazyrunner_core::output::Level::Error, "the match is the exception's entry");
    assert!(screen.frame().contains("match 1 of 1"), "an entry matches once: {}", screen.frame());
    screen.press("m");
    let marked = screen.controller.states[0].marks.clone();
    assert_eq!(marked.len(), 1);
    assert!(entry.holds(marked[0]));
    screen.press("y s");
    let copied = copied();
    let text = copied.last().expect("copied");
    assert!(text.contains("the basket is empty") && text.contains("Checkout.cs:line 42"), "{text}");
    screen.press("Esc");

    let shown = super::columns::shown_lines(&screen.controller.states[0], None);
    assert_eq!(shown.len(), 8, "the rail and scrolling count entries");
    screen.press("f");
    let shown = super::columns::shown_lines(&screen.controller.states[0], None);
    assert_eq!(shown.len(), 1, "errors only: the exception's entry");
}

#[tokio::test]
async fn v_keeps_the_entry_at_the_bottom_where_it_was() {
    let mut screen = screen("parsed-keep", json!({}));
    orders_log(&mut screen);
    screen.press("z");
    screen.controller.states[0].scroll = 9; // the warning's last line at the bottom
    screen.press("v");
    let state = &screen.controller.states[0];
    let shown = super::columns::shown_lines(state, None);
    let bottom = shown[shown.len() - 1 - state.scroll].entry.unwrap();
    assert_eq!(bottom.category.as_deref(), Some("Orders.Api.Checkout"), "its entry");
    screen.press("v");
    let state = &screen.controller.states[0];
    let shown = super::columns::shown_lines(state, None);
    assert_eq!(shown[shown.len() - 1 - state.scroll].line.text, "      retrying once", "its last line");
}

#[tokio::test]
async fn v_opens_the_column_from_its_middle_and_reduced_motion_switches_at_once() {
    let mut screen = screen("parsed-motion", json!({}));
    orders_log(&mut screen);
    screen.ui.motion.enabled = true;
    screen.press("v");
    assert!(screen.ui.motion.lit(&super::motion::Spot::Switched(0), screen.ui.now).is_some());
    let mut calm = super::tests::screen("parsed-calm", json!({ "reducedMotion": true }));
    orders_log(&mut calm);
    calm.ui.motion.enabled = true;
    calm.frame();
    calm.press("v Enter");
    assert!(calm.ui.motion.lit(&super::motion::Spot::Switched(0), calm.ui.now).is_none(), "no reveal");
    let first = calm.controller.states[0].output.entries().iter().find(|entry| entry.frames > 0).unwrap().first;
    assert!(calm.ui.motion.lit(&super::motion::Spot::Unfolded { app: 0, line: first }, calm.ui.now).is_none());
    assert!(calm.ui.unfolded.contains(&("orders".to_string(), first)), "unfolded at once");
}

#[tokio::test]
async fn get_logs_with_parsed_answers_entries() {
    let mut screen = screen("parsed-logs", json!({}));
    orders_log(&mut screen);
    let base = screen.controller.states[0].output.total() - 28;
    let answer = agent(&mut screen, "logs", json!({ "app": "orders", "parsed": true }), None);
    let text = answer["result"]["text"].as_str().unwrap().to_string();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(answer["result"]["count"], 8, "{text}");
    let sql = "SQL 12 ms · SELECT [o].[Id], [o].[Total] FROM [Orders] AS [o]";
    assert_eq!(lines[2], format!("{} INF Microsoft.EntityFrameworkCore.Database.Command {sql}", base + 4));
    assert_eq!(lines[4], format!("{} INF Orders.Worker Polled the queue: 1 messages ×3", base + 11));
    assert!(lines[6].starts_with(&format!("{} ERR ", base + 20)) && lines[6].ends_with("(+4 frames)"), "{text}");
    let errors = agent(&mut screen, "logs", json!({ "app": "orders", "parsed": true, "errors_only": true }), None);
    assert_eq!(errors["result"]["count"], 1);
    let found = agent(&mut screen, "logs", json!({ "app": "orders", "parsed": true, "grep": "checkout.cs" }), None);
    assert_eq!(found["result"]["count"], 1, "grep looks in every line of an entry");
    let since = agent(&mut screen, "logs", json!({ "app": "orders", "parsed": true, "since": base + 26 }), None);
    assert_eq!(since["result"]["text"], format!("{} DBG Orders.Cache Cache warm", base + 27));
}

// ---------------------------------------------------------------- what moves (1.104.0)

#[tokio::test]
async fn a_running_suite_shows_a_bar_of_its_tests_done_against_its_last_run() {
    use lazyrunner_core::run::suites::Status as SuiteStatus;
    let mut screen = screen("suite-bar", json!({}));
    with_suites(&mut screen);
    let started = screen.ui.now - Duration::from_secs(4);
    let orders = &mut screen.controller.suites.as_mut().unwrap()[0];
    (orders.status, orders.done, orders.started) = (SuiteStatus::Running, 2, Some(started));
    screen.press("T");
    let frame = screen.frame();
    assert!(frame.contains("running ▕") && frame.contains("▏ 2/3 done · 4s"), "against its last run's 3: {frame}");
    assert!(frame.contains("testing 1 ▕"), "the header and the panel's badge have its bar too: {frame}");
    screen.controller.suites.as_mut().unwrap()[0].rerun = vec!["Orders.Tests.CartTests.Totals(2, 3)".into()];
    assert!(screen.frame().contains("2/2 done"), "running its failed tests: as many as it asked for");
    let orders = &mut screen.controller.suites.as_mut().unwrap()[0];
    (orders.rerun, orders.tests) = (Vec::new(), Vec::new());
    let frame = screen.frame();
    assert!(frame.contains("running · 2 done") && !frame.contains("testing 1 ▕"), "never ran: no bar: {frame}");
}

#[tokio::test]
async fn the_tests_counts_roll_to_new_values_tinted_and_keep_the_screen_drawing_while_they_do() {
    use lazyrunner_core::run::suites::{Outcome, TestResult};
    let mut screen = screen("tests-roll", json!({}));
    with_suites(&mut screen);
    screen.ui.motion.enabled = true;
    screen.press("T");
    screen.frame();
    screen.ui.now += Duration::from_secs(1); // the view has opened
    assert!(screen.frame().contains("✓ 2   ✗ 1"), "{}", screen.frame());
    let passing = |at: usize| TestResult {
        name: format!("Billing.Tests.Invoices.Sums{at}"),
        outcome: Outcome::Passed,
        ms: 1.0,
        message: String::new(),
        stack: String::new(),
    };
    screen.controller.suites.as_mut().unwrap()[1].set_tests((0..11).map(passing).collect());
    screen.frame();
    screen.ui.now += Duration::from_millis(100);
    let frame = screen.frame();
    assert!(frame.contains("✓ 7   ✗ 1"), "half the way in a tick: {frame}");
    assert_eq!(screen.ui.next_change(&screen.controller), Some(screen.ui.now), "it rolls on");
    screen.ui.now += Duration::from_secs(2);
    assert!(screen.frame().contains("✓ 12   ✗ 1"), "{}", screen.frame());
    screen.ui.now += Duration::from_secs(1);
    screen.frame();
    assert!(!screen.ui.rolling("tests:"), "there and no longer tinted");
}

#[tokio::test]
async fn an_error_lights_the_title_once_and_a_burst_lights_it_again_instead_of_strobing() {
    use super::motion::Spot;
    use super::theme::C;
    let mut screen = screen("error-flash", json!({}));
    screen.running();
    screen.ui.motion.enabled = true;
    screen.frame();
    let now = screen.ui.now;
    screen.controller.states[0].flash_until = Some(now + Duration::from_millis(1500));
    screen.frame();
    assert_eq!(screen.ui.motion.lit(&Spot::Errored(0), now), Some(1.0));
    assert_eq!(super::columns::tone(&screen.ui, &screen.controller, 0), C::Green, "the chip drains to its state");
    screen.ui.now = now + Duration::from_millis(800);
    screen.frame();
    assert!(screen.ui.motion.lit(&Spot::Errored(0), screen.ui.now).is_some_and(|lit| lit < 0.5), "draining");
    screen.controller.states[0].flash_until = Some(screen.ui.now + Duration::from_millis(1500));
    screen.frame();
    assert_eq!(screen.ui.motion.lit(&Spot::Errored(0), screen.ui.now), Some(1.0), "another error: lit again");
    screen.ui.now += super::motion::ERRORED;
    screen.frame();
    assert_eq!(screen.ui.motion.lit(&Spot::Errored(0), screen.ui.now), None, "one flash, over");

    let mut calm = super::tests::screen("error-flash-calm", json!({ "reducedMotion": true }));
    calm.running();
    calm.ui.motion.enabled = true;
    calm.controller.states[0].flash_until = Some(calm.ui.now + Duration::from_millis(1500));
    calm.frame();
    assert_eq!(super::columns::tone(&calm.ui, &calm.controller, 0), C::Red, "reduced motion: solid red");
    assert_eq!(calm.ui.motion.lit(&Spot::Errored(0), calm.ui.now), None);
}

#[tokio::test]
async fn a_starting_app_fills_its_title_yellow_with_an_eighth_block_edge() {
    let mut screen = screen("starting-fill", json!({}));
    screen.ui.motion.enabled = true;
    screen.frame();
    screen.controller.states[0].status = AppStatus::Running;
    screen.controller.states[0].started_at = Some(screen.ui.now);
    screen.frame();
    screen.ui.now += Duration::from_millis(190);
    let (buffer, area) = screen.cells();
    let edge = (0..area.width).find(|&x| super::seg::EIGHTHS[..7].contains(&buffer[(x, 0)].symbol()));
    assert!(edge.is_some(), "the fill's edge moves an eighth of a cell at a time");
    screen.ui.now += Duration::from_millis(400);
    screen.frame();
    assert!(!super::phases::animating(&screen.ui), "filled");
}

#[tokio::test]
async fn an_empty_column_has_its_apps_icon_and_says_how_it_exited_in_red() {
    let mut screen = screen("empty-exited", json!({}));
    screen.controller.states[1].status = AppStatus::Exited(Some(1));
    // Started earlier this session: a whole column, not a slim one.
    screen.controller.states[0].started_wall = Some(std::time::SystemTime::now());
    let frame = screen.frame();
    assert!(frame.contains("✗ exited · code 1"), "{frame}");
    assert!(frame.contains("◆") && frame.contains("■"), "each app's icon over its hint: {frame}");
    let narrow = screen.render(62, 24);
    assert!(narrow.contains("u starts it"), "a narrow column's keys are a cell each, so they fit: {narrow}");
}

#[tokio::test]
async fn a_flipped_setting_flashes_only_its_switch_green_on_and_grey_off() {
    use super::theme::C;
    let mut screen = screen("settings-flash", json!({}));
    screen.ui.motion.enabled = true;
    screen.press(", a");
    let lit = |screen: &mut Screen, mark: &str| -> Vec<Option<C>> {
        let rows = super::overlays::menu(&mut screen.ui, &screen.controller, 110, 40);
        let flashed = rows.into_iter().flatten().filter(|part| part.bg.is_some_and(|bg| bg != C::FocusBack));
        flashed.filter(|part| part.text.trim() == mark).map(|part| part.bg).collect()
    };
    assert_eq!(lit(&mut screen, "●"), [Some(C::Green)], "only the switch, not the row");
    screen.ui.now += Duration::from_secs(1);
    screen.press("a");
    assert_eq!(lit(&mut screen, "○"), [Some(C::DarkGray)], "turned off: grey");
}

#[tokio::test]
async fn folding_an_entry_wipes_its_lines_up_into_the_fold() {
    let mut screen = screen("parsed-fold", json!({}));
    orders_log(&mut screen);
    screen.ui.motion.enabled = true;
    screen.press("z v Enter");
    screen.ui.now += Duration::from_secs(1);
    assert!(screen.frame().contains("Checkout.Post()"), "unfolded");
    screen.press("Enter");
    assert!(screen.frame().contains("Checkout.Post()"), "folding: its lines still show as they wipe up");
    screen.ui.now += super::motion::REVEAL;
    let frame = screen.frame();
    assert!(frame.contains("▸ +3 frames") && !frame.contains("Checkout.Post()"), "folded: {frame}");
}

#[tokio::test]
async fn a_branch_change_being_fixed_sweeps_its_row_and_the_header_gauges_how_many_are() {
    use lazyrunner_core::run::branch_changes::{Change, Fix, What};
    let mut screen = screen("branch-sweep", json!({}));
    let change = |text: &str| Change {
        app: None,
        what: What::Profile,
        text: text.into(),
        short: text.into(),
        fix: Some(Fix::ReloadProfile),
        keys: Vec::new(),
    };
    screen.controller.branch_changes = Some(("main".into(), "feature/x".into(), vec![change("a"), change("b")]));
    screen.ui.motion.enabled = true;
    screen.press("Alt+g");
    screen.frame();
    screen.ui.now += Duration::from_secs(1); // the box has opened
    screen.frame();
    screen.ui.branch_fixes.insert("a".into());
    let frame = screen.frame();
    assert!(frame.contains("✓ 1 of 2 fixed ▰▱"), "{frame}");
    assert!(screen.ui.motion.sweep("branch:a", screen.ui.now).is_some(), "fixed: it sweeps");
    assert!(screen.ui.motion.sweep("branch:b", screen.ui.now).is_none());
}

#[tokio::test]
async fn the_tests_view_spins_while_it_looks_for_suites() {
    let mut screen = screen("tests-looking", json!({}));
    screen.press("T");
    screen.controller.suites = None;
    assert!(screen.frame().contains("Looking for tests…"), "{}", screen.frame());
    assert!(super::suites::spinning(&screen.ui, &screen.controller), "its spinner steps the screen");
}

/// SqlPackage that is there and does nothing: a pull's keys, without a server.
struct ReadyPackage;

impl lazyrunner_core::run::sqlpackage::Package for ReadyPackage {
    fn run(
        &self,
        _: lazyrunner_core::run::sqlpackage::Action,
        _: &str,
        _: &str,
        _: &std::path::Path,
        _: &mut dyn FnMut(&str),
    ) -> Result<(), String> {
        Ok(())
    }

    fn ready(&self) -> Result<(), String> {
        Ok(())
    }
}

mod access_requests_ui;
mod adopt_ui;
mod agents_ui;
mod audit_languages_ui;
mod branches_ui;
mod build_map_ui;
mod burst_ui;
mod code_languages_ui;
mod compare_all_ui;
mod compare_suites_ui;
mod compare_ui;
mod diagnostics_ui;
mod endpoints_ui;
mod event_requests_ui;
mod events_ui;
mod folds_ui;
mod heatmap_ui;
mod hidden_lines_ui;
mod hidden_ui;
mod jobs_ui;
mod key_reference_ui;
mod keymap_ui;
mod keys_ui;
mod language_calls_ui;
mod last_run_ui;
mod lint_ui;
mod magi_audit_ui;
mod magi_burst_ui;
mod magi_clock_ui;
mod magi_code_ui;
mod magi_compare_ui;
mod magi_cut_ui;
mod magi_database_ui;
mod magi_defense_ui;
mod magi_drift_ui;
mod magi_events_ui;
mod magi_feeds_ui;
mod magi_heatmap_ui;
mod magi_jobs_ui;
mod magi_lint_ui;
mod magi_nerv_ui;
mod magi_part2_ui;
mod magi_phase_ui;
mod magi_runtime_ui;
mod magi_screens_ui;
mod magi_spread_ui;
mod magi_ui;
mod migrations_languages_ui;
mod missing_db;
mod ports_ui;
mod select_ui;
mod seq_web_ui;
mod settings_reach_ui;
mod settings_ui;
mod sources_ui;
mod suites_languages_ui;
mod theme_keep_ui;
mod update_switch_ui;
mod worktree_db_ui;
mod worktree_new_ui;
mod worktrees_ui;

/// The database screen on Shop @ localhost, with the source `qa` (a SQL login) and the tests' credential store.
fn pulling_screen(label: &str) -> (Screen, std::sync::Arc<lazyrunner_core::run::credentials::Memory>) {
    use lazyrunner_core::profile::sources::{Auth, DatabaseSource, Pulling, Reach};

    let mut screen = screen(label, json!({}));
    let path = screen.temp.join("secrets.json");
    let secrets = "{\n  \"DefaultConnection\": \"Server=localhost;Database=Shop;Trusted_Connection=True\",\n}\n";
    std::fs::write(&path, secrets).unwrap();
    screen.controller.use_sql(std::sync::Arc::new(Silent), std::sync::Arc::new(ReadyPackage), path.clone());
    let store = std::sync::Arc::new(lazyrunner_core::run::credentials::Memory::default());
    screen.controller.use_credentials(store.clone());
    let reach = Reach::Server {
        server: "qa-sql.example.com,1433".into(),
        database: Some("Shop".into()),
        auth: Auth::Sql,
        user: Some("reader".into()),
    };
    screen.controller.project.pulling = Pulling {
        sources: vec![DatabaseSource::new("qa", reach)],
        after_pull: vec!["scripts/local-urls.sql".into(), "scripts/test-logins.sql".into()],
        keep_pulled: Some(2),
        migrate: true,
    };
    let groups = lazyrunner_core::run::secrets::groups(secrets);
    let picker =
        Picker { path, groups, group: 0, index: 0, top: 0, filter: String::new(), filtering: false, new_name: None };
    screen.ui.picker = Some(picker);
    (screen, store)
}

#[tokio::test]
async fn the_pull_graph_is_a_row_of_boxes_until_it_fans_out_to_the_apps_then_grows_to_them() {
    use lazyrunner_core::run::database_files::Progress;
    use lazyrunner_core::run::pull::{State, Step};

    let (mut screen, _) = pulling_screen("pull-graph-grows");
    let started = screen.ui.now - Duration::from_secs(60);
    let states = [State::Done, State::Running, State::Waiting, State::Waiting, State::Waiting, State::Waiting];
    screen.controller.pretend_pull(("qa", "Shop_qa_20261123"), started, &states, Progress::default());
    let rows = |screen: &Screen| super::pull_graph::height(&screen.ui, &screen.controller, 110, 100);
    assert_eq!(rows(&screen), super::pull_graph::LEAST, "a row of boxes, its header and the picked step's line");
    let frame = screen.frame();
    let lines: Vec<&str> = frame.lines().collect();
    let bottom = lines.iter().position(|line| line.contains("╰")).unwrap();
    assert!(lines[bottom + 1].trim().is_empty() && lines[bottom + 2].contains("● export"), "no blank rows: {frame}");

    let reached = [State::Done, State::Done, State::Done, State::Done, State::Done, State::Running];
    screen.controller.pretend_pull(("qa", "Shop_qa_20261123"), started, &reached, Progress::default());
    let whole = rows(&screen);
    assert!(whole > super::pull_graph::LEAST, "the switch reached: it fans out to the apps");
    let frame = screen.frame();
    assert!(frame.contains("restart"), "the apps' boxes: {frame}");

    screen.ui.motion.enabled = true;
    let now = screen.ui.now;
    if let Some(pull) = screen.controller.pull.as_mut() {
        pull.steps[Step::Switch.index()].started = Some(now);
    }
    assert_eq!(rows(&screen), super::pull_graph::LEAST, "it grows from the row of boxes");
    screen.ui.now = now + Duration::from_millis(100);
    let growing = rows(&screen);
    assert!(super::pull_graph::LEAST < growing && growing < whole, "{growing} on its way to {whole}");
    assert!(super::pull_graph::animating(&screen.ui, &screen.controller), "every frame while it grows");
    screen.ui.now = now + Duration::from_secs(1);
    assert_eq!(rows(&screen), whole);
}

#[tokio::test]
async fn database_pull() {
    use lazyrunner_core::run::database_files::Progress;
    use lazyrunner_core::run::pull::{State, Step};

    let (mut screen, _) = pulling_screen("snap-database-pull");
    let started = screen.ui.now - Duration::from_secs(252);
    let mb = 1024 * 1024;
    let progress = Progress {
        share: Some(112.0 / 214.0),
        tables: Some((112, 214)),
        table: Some("dbo.OrderLines".into()),
        bytes: Some(612 * mb),
        ..Progress::default()
    };
    let states = [State::Done, State::Running, State::Waiting, State::Waiting, State::Waiting, State::Waiting];
    screen.controller.pretend_pull(("qa", "Shop_qa_20261123"), started, &states, progress);
    if let Some(pull) = screen.controller.pull.as_mut() {
        pull.steps[0].detail = "qa · 38 ms · as reader".into();
        pull.steps[0].ended = Some(started + Duration::from_secs(2));
        pull.steps[1].output = vec!["Processing Table '[dbo].[OrderLines]'.".into()];
    }
    let frame = screen.frame();
    assert!(frame.contains("PULL qa → localhost · Shop_qa_20261123") && frame.contains("● export"), "{frame}");
    assert!(frame.contains("112 / 214 tables · dbo.OrderLines · 612 MB so far"), "{frame}");
    insta::assert_snapshot!("database_pull_running", frame);

    screen.press("Tab");
    assert!(screen.ui.pull_view.focused, "nothing else to pick: Tab gives the steps the keys");
    screen.press("l Enter");
    assert!(screen.frame().contains("OUTPUT · import · SqlPackage"), "{}", screen.frame());
    screen.press("Esc h h");
    assert!(screen.frame().contains("✓ check · sqlcmd   qa · 38 ms · as reader"), "{}", screen.frame());

    if let Some(pull) = screen.controller.pull.as_mut() {
        pull.steps[1].state = State::Done;
        pull.steps[1].ended = Some(started + Duration::from_secs(200));
        pull.steps[1].detail = "612 MB".into();
        pull.steps[2] = lazyrunner_core::run::controller::pull::StepRun {
            state: State::Running,
            started: pull.steps[1].ended,
            ..Default::default()
        };
    }
    let why = "Could not import package. The target database is full.\nMore detail";
    screen.controller.pretend_pull_over(Some((Step::Import, why)), screen.ui.now);
    let frame = screen.frame();
    assert!(frame.contains("✗ import failed: Could not import package. The target database is full."), "{frame}");
    assert!(!frame.contains("More detail"), "its first line: {frame}");
    insta::assert_snapshot!("database_pull_failed", frame);

    let done = [State::Done; 6];
    screen.press("Esc");
    screen.controller.pretend_pull(("qa", "Shop_qa_20261123"), started, &done, Progress::default());
    screen.controller.pretend_pull_over(None, screen.ui.now);
    let frame = screen.frame();
    assert!(frame.contains("✓ export") && frame.contains("│ 20s"), "each box keeps its duration: {frame}");
    insta::assert_snapshot!("database_pull_done", frame);
    screen.ui.now += Duration::from_secs(5);
    let frame = screen.frame();
    assert!(frame.contains("✓ pulled qa in 4m12s · Shop_qa_20261123 is active"), "folded into its row: {frame}");
}

#[tokio::test]
async fn a_sources_password_is_typed_masked_kept_and_never_shown() {
    let (mut screen, store) = pulling_screen("snap-pull-password");
    screen.controller.project.pulling.after_pull.clear();
    screen.press("p");
    assert!(super::pull_view::asking_password(&screen.ui), "nothing kept: it asks");
    screen.press("s 3 c r e t y");
    let frame = screen.frame();
    assert!(frame.contains("••••••") && !frame.contains("s3cret"), "masked: {frame}");
    assert!(frame.contains("qa-sql.example.com,1433 · Shop · as reader"), "{frame}");
    assert!(copied().is_empty(), "y is a character here, never a copy");
    insta::assert_snapshot!("database_pull_password", frame);

    screen.press("Enter");
    let login = "reader@qa-sql.example.com,1433";
    let target = lazyrunner_core::run::credentials::shared_target(&screen.controller.project.id, login);
    use lazyrunner_core::run::credentials::Store;
    assert_eq!(store.get(&target).unwrap().unwrap().expose(), "s3crety");
    assert!(screen.frame().contains("✓ saved in the tests' store"), "{}", screen.frame());
    let said: Vec<String> = screen.controller.log.iter().map(|entry| entry.text.clone()).collect();
    assert!(!said.iter().any(|line| line.contains("s3crety")), "{said:?}");
    assert!(screen.controller.pull.is_some(), "and it pulls");
    screen.ui.now += Duration::from_secs(2);
    screen.frame();
    assert!(screen.ui.overlay.is_none(), "it folds away");

    screen.controller.pull = None;
    screen.press(", Delete");
    assert!(!screen.controller.password_kept("qa") && screen.last_log().starts_with("Forgot qa's password"));
}

#[tokio::test]
async fn o_opens_the_folder_of_the_backups_and_exports_and_shows_a_picked_file_in_it() {
    let (mut screen, _) = pulling_screen("database-files-o");
    let folder = screen.controller.files_folder();
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Shop_qa_20261120.bacpac"), "x").unwrap();
    screen.controller.refresh_files();
    screen.press("o");
    assert_eq!(OPENED.with(|opened| opened.borrow().clone()), [folder.display().to_string()]);
    screen.press("Tab o");
    let path = folder.join("Shop_qa_20261120.bacpac").display().to_string();
    assert_eq!(OPENED.with(|opened| opened.borrow().last().cloned()), Some(format!("reveal {path}")));
    assert!(screen.frame().contains("o show it in its folder"), "{}", screen.frame());
}

#[tokio::test]
async fn an_agents_pull_is_refused_without_a_kept_password_and_never_sees_one() {
    let (mut screen, _) = pulling_screen("agent-pull");
    screen.controller.project.pulling.after_pull.clear();
    let refused = agent(&mut screen, "pull_database", json!({ "source": "qa" }), None).to_string();
    assert!(refused.contains("ask the user to pull once from lazyrunner"), "{refused}");
    assert!(screen.controller.pull.is_none());
    let secret = lazyrunner_core::run::credentials::Password::new("s3cret-Pa55");
    screen.controller.keep_password("qa", &secret).unwrap();
    let asked = agent(&mut screen, "pull_database", json!({ "source": "qa" }), None).to_string();
    assert!(asked.contains("needs_confirm") && asked.contains("restarting the running APIs"), "{asked}");
    let pulling = agent(&mut screen, "pull_database", json!({ "source": "qa", "confirm": true }), None);
    assert_eq!(pulling["ok"], json!(true), "{pulling}");
    let files = agent(&mut screen, "database_files", json!({}), None).to_string();
    assert!(files.contains("\"source\":\"qa\"") && files.contains("\"step\":\"export\""), "{files}");
    let status = agent(&mut screen, "status", json!({}), None).to_string();
    for answer in [&pulling.to_string(), &files, &status] {
        assert!(!answer.contains("s3cret-Pa55") && !answer.contains("Password="), "{answer}");
    }
}

// ---------------------------------------------------------------- bookmarks (#84)

/// Orders' lines around a payment that timed out, five seconds ago, and one of Billing's a second later.
fn payment_lines(screen: &mut Screen) {
    let at = screen.ui.now - Duration::from_secs(5);
    let lines = [
        "info: Checkout started",
        "warn: Payment timed out after 30000 ms",
        "      at Shop.Billing.Charge()",
        "info: Retrying",
    ];
    for line in lines {
        screen.controller.states[0].add_line(line, Hue::Gray, at);
    }
    screen.controller.states[1].add_line(
        "Billing ready on http://localhost:47202",
        Hue::Gray,
        at + Duration::from_secs(1),
    );
}

/// A line as app `key`'s current run prints it.
fn printed(screen: &mut Screen, key: &str, line: &str) {
    let index = screen.controller.apps.iter().position(|app| app.key == key).unwrap();
    let generation = screen.controller.states[index].generation;
    let tag = lazyrunner_core::run::Tag::App { key: key.into(), generation };
    screen.controller.handle(Event::Output { tag, line: line.into() });
}

#[tokio::test]
async fn b_keeps_a_mark_as_a_named_bookmark_listed_above_this_runs_marks() {
    let mut screen = screen("bookmark-keep", json!({}));
    payment_lines(&mut screen);
    screen.controller.states[0].scroll = 2;
    screen.press("m");
    screen.controller.states[0].scroll = 0;
    screen.press("2 m 1 '");
    screen.press("a f i r s t Space s i g n Enter b");
    assert!(keys::prompt(&screen.ui), "the name is typed");
    insta::assert_snapshot!("bookmark_naming", screen.frame());
    screen.press("P a y m e n t Space t i m e o u t q Backspace Enter");
    let kept = screen.controller.bookmarks().to_vec();
    assert_eq!(kept.len(), 1);
    assert_eq!((kept[0].name.as_str(), kept[0].note.as_str()), ("Payment timeout", "first sign"));
    assert_eq!(kept[0].line, "warn: Payment timed out after 30000 ms");
    assert_eq!(kept[0].before, ["info: Checkout started"]);
    assert_eq!(kept[0].after, ["      at Shop.Billing.Charge()", "info: Retrying"]);
    assert!(screen.controller.states[0].notes.is_empty(), "the note went with it");
    assert_eq!(screen.controller.bookmark_line(&kept[0].id), Some((0, 2)), "still marked, now a bookmark");
    assert!(screen.last_log().starts_with("▸ Kept as a bookmark: Payment timeout"), "{}", screen.last_log());
    insta::assert_snapshot!("bookmarks_above_marks", screen.frame());

    screen.press("y");
    let timeline = copied().pop().unwrap_or_default();
    let lines: Vec<&str> = timeline.lines().collect();
    assert!(
        lines[0].ends_with("  Orders  [Payment timeout] first sign - warn: Payment timed out after 30000 ms"),
        "{timeline}"
    );
    assert!(lines[1].ends_with("  Billing  Billing ready on http://localhost:47202"), "{timeline}");
    assert!(screen.last_log().starts_with("Copied 1 bookmark and 1 mark as a timeline"), "{}", screen.last_log());
    screen.press("e");
    let path = copied().pop().unwrap_or_default();
    assert!(path.ends_with("bookmarks.md"), "{path}");
    assert!(std::fs::read_to_string(&path).unwrap().contains("## Payment timeout"));

    screen.press("Esc");
    let frame = screen.frame();
    assert!(frame.contains("▌ 1"), "the panel's chip: one bookmark has its line: {frame}");
    screen.click(Target::Marks);
    assert!(matches!(screen.ui.overlay, Some(Overlay::Marks { .. })), "a click on the chip opens the list");
    screen.press("Esc");
    screen.controller.states[0].scroll = 2;
    screen.press("m");
    assert!(screen.controller.states[0].marks.contains(&2), "m doesn't unmark a bookmark's line");
    assert!(screen.last_log().starts_with("That line is a bookmark's"), "{}", screen.last_log());
}

/// The bookmarks an earlier lazyrunner kept: a payment timeout a week ago, a line not found for 40 days.
fn earlier_bookmarks(state: &std::path::Path) {
    let ago = |days: i64| (jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24 * days)).to_string();
    let bookmarks = json!([
        {
            "id": "a1", "name": "Payment timeout", "note": "comes before every failed checkout", "app": "orders",
            "line": "warn: Payment 4f2a9c1e timed out on http://localhost:47202 after 30000 ms",
            "before": ["info: Checkout started"], "after": ["      at Shop.Billing.Charge()"],
            "kept": ago(7), "branch": "main",
        },
        {
            "id": "b2", "name": "Old tax table", "app": "billing", "line": "info: Using the legacy tax table",
            "kept": ago(40), "branch": "feature/tax",
        },
    ]);
    lazyrunner_core::config::write(&state.join("bookmarks.json"), &bookmarks).unwrap();
}

#[tokio::test]
async fn a_bookmark_from_an_earlier_run_shows_its_kept_lines_until_it_finds_its_line_again() {
    let mut screen = seeded("bookmark-earlier", json!({}), earlier_bookmarks);
    screen.press("'");
    let frame = screen.frame();
    assert!(frame.contains("from an earlier run") && frame.contains("not found for 40 days"), "{frame}");
    insta::assert_snapshot!("bookmarks_from_an_earlier_run", frame);
    screen.press("Enter");
    insta::assert_snapshot!("bookmark_kept_lines", screen.frame());
    screen.press("Esc");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Marks { kept: false, .. })), "back to the list");
    screen.press("Esc");

    printed(&mut screen, "orders", "info: Application started.");
    printed(&mut screen, "orders", "warn: Payment 77bd0e12 timed out on http://localhost:51990 after 30001 ms");
    let number = screen.controller.states[0].output.total();
    assert_eq!(screen.controller.bookmark_line("a1"), Some((0, number)), "the same shape: found");
    assert!(screen.controller.states[0].marks.contains(&number), "marked again");
    let said = screen.controller.log.back().map(|entry| entry.text.clone()).unwrap_or_default();
    assert!(said.contains("\"Payment timeout\" found its line again in Orders"), "{said}");
    let frame = screen.frame();
    assert!(frame.contains("▌warn: Payment") && frame.contains("▌30001 ms") && frame.contains("▌ 1"), "{frame}");
    screen.press("]");
    assert_eq!(screen.last_log(), "Bookmark: Payment timeout - comes before every failed checkout");

    let logs = agent(&mut screen, "logs", json!({ "app": "orders" }), None);
    let text = logs["result"]["text"].as_str().unwrap_or_default().to_string();
    assert!(text.contains(&format!("{number} [bookmark: Payment timeout] warn: Payment 77bd0e12")), "{text}");
    assert!(!text.contains("[bookmark: Payment timeout] info"), "only its own line: {text}");
    let parsed = agent(&mut screen, "logs", json!({ "app": "orders", "parsed": true }), None);
    assert!(
        parsed["result"]["text"].as_str().is_some_and(|text| text.contains("[bookmark: Payment timeout]")),
        "{parsed}"
    );
    let marks = agent(&mut screen, "marks", json!({}), None);
    assert_eq!(marks["result"]["bookmarks"][0]["line"], json!(number), "{marks}");
    assert_eq!(marks["result"]["bookmarks"][1]["line"], Value::Null, "{marks}");

    screen.press("' j d");
    assert_eq!(screen.controller.bookmarks().len(), 1, "d deleted the old one");
    let kept = lazyrunner_core::run::bookmarks::load(screen.controller.state_folder());
    assert_eq!(kept.iter().map(|bookmark| bookmark.name.as_str()).collect::<Vec<_>>(), ["Payment timeout"]);
    screen.press("Enter");
    assert!(screen.ui.overlay.is_none(), "Enter on one that has its line jumps there");
}

#[tokio::test]
async fn keeping_dissolves_the_edge_into_the_accent_and_the_name_slides_up_or_steps_with_reduced_motion() {
    use super::bookmarks::{ACCENT, edge};
    use super::theme::C;
    let mut screen = screen("bookmark-motion", json!({}));
    screen.ui.motion.enabled = true;
    payment_lines(&mut screen);
    screen.press("m '");
    screen.frame();
    screen.ui.now += Duration::from_millis(500);
    screen.press("b");
    assert!(!screen.frame().contains("name: "), "it starts below the box's bottom edge");
    screen.ui.now += Duration::from_millis(150);
    assert!(screen.frame().contains("name: "), "and has slid up");
    screen.press("S l o w Enter");
    let line = screen.controller.states[0].output.total();
    let step = super::motion::KEPT_STEP;
    screen.ui.now += step / 2;
    let mut seen = Vec::new();
    for _ in 0..4 {
        seen.push(edge(&screen.ui, 0, line));
        screen.ui.now += step;
    }
    assert_eq!(seen, [C::Magenta, C::Blue, ACCENT, ACCENT], "magenta to the accent in three steps");

    let mut still = self::screen("bookmark-still", json!({ "reducedMotion": true }));
    payment_lines(&mut still);
    still.ui.motion.enabled = true;
    still.press("m '");
    still.frame();
    still.press("b");
    assert!(still.frame().contains("name: "), "with reduced motion it's there at once");
    still.press("Enter");
    let line = still.controller.states[0].output.total();
    assert_eq!(edge(&still.ui, 0, line), ACCENT, "and the edge steps straight to the accent");
    assert_eq!(still.controller.bookmarks()[0].name, "info: Retrying", "no name typed: after its line");
}

#[tokio::test]
async fn a_bookmark_finding_its_line_sends_the_ember_and_flashes_it_once() {
    let mut screen = seeded("bookmark-found", json!({}), earlier_bookmarks);
    screen.ui.motion.enabled = true;
    let at = screen.ui.now - Duration::from_secs(5);
    for n in 1..=100 {
        screen.controller.states[0].add_line(&format!("line {n}"), Hue::Gray, at);
    }
    screen.controller.states[0].scroll = 50;
    screen.frame();
    printed(&mut screen, "orders", "warn: Payment 0badf00d timed out on http://localhost:5000 after 29000 ms");
    let (number, found) = screen.controller.states[0].found_at.unwrap();
    screen.ui.now = found;
    assert_eq!(super::columns::found_flash(&screen.ui, &screen.controller.states[0]), Some(number), "lit");
    screen.frame();
    assert!(super::rail_motion::animating(&screen.ui), "the ember is on its way to its row");
    screen.ui.now += super::columns::FOUND_FLASH;
    assert_eq!(super::columns::found_flash(&screen.ui, &screen.controller.states[0]), None, "once");
    screen.ui.reduced_motion = true;
    screen.ui.now = found;
    assert_eq!(super::columns::found_flash(&screen.ui, &screen.controller.states[0]), None, "not with reduced motion");
}
