//! One list of every panel action. It drives the single-key shortcuts, the : command palette, the x menu and the
//! ? key reference, so they never drift apart. Keys follow vim and lazygit and are case-sensitive: lowercase acts on
//! the focused column, uppercase on every app. Safe actions also work while a build runs.

use lazyrunner_core::config::Toggle;
use lazyrunner_core::profile::Task;
use lazyrunner_core::run::{Controller, format_duration};

use super::Ui;
use super::keymap::{self, Source};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Run {
    Toggle,
    StartFocused,
    StopFocused,
    RestartFocused,
    BuildFocused,
    StartAll,
    StopAll,
    RestartAll,
    BuildAll,
    KillPortUser,
    Adopt,
    Quit,
    Database,
    NpmCi,
    NpmInstall,
    /// i: npm ci or npm install.
    Install,
    OpenFocused,
    OpenAll,
    /// `Alt+o`: Seq's page, on the picked request or the focused app.
    OpenSeq,
    OpenLog,
    /// O: the focused app's last error in the editor, at its own place (#107).
    OpenInEditor,
    Copy,
    Durations,
    Problems,
    /// `.`: the last action that changed something, again (#103).
    Repeat,
    /// `Alt+.`: one of the last few, again.
    RepeatHistory,
    Tests,
    Requests,
    /// `V`: the structured events the apps sent.
    Events,
    Migrations,
    /// A: outdated and vulnerable packages.
    Audit,
    /// P: the port map.
    Ports,
    /// K: the stack map.
    Stack,
    /// K, then Tab: the code map.
    Code,
    GitTool,
    Menu,
    Search,
    Zoom,
    JumpBack,
    JumpForward,
    Follow,
    Diagnostics,
    /// `, A v`: a read-only snapshot of this run to hand on (#106).
    Snapshot,
    LevelFilter,
    HiddenLines,
    /// v: the focused column raw or parsed (#27).
    ParsedView,
    Mark,
    PrevMark,
    NextMark,
    Marks,
    Sheet,
    Launch,
    /// `Alt+l`: the focused .NET app's log levels (#101).
    LogLevels,
    /// `Alt+g`: what changed for running on the last branch switch (#104).
    BranchChanges,
    /// `Alt+w`: the repo's worktrees, to switch to another (#36).
    Worktrees,
    /// `Alt+j`: the background jobs of the apps that run Hangfire (#120).
    Jobs,
    /// `I`: what lint found, per project and per rule (#125).
    Lint,
    /// In a linked worktree: a copy of the database for it - or its copy in use again (#36).
    WorktreeDatabaseCopy,
    /// In a linked worktree using its copy: main's database again (#36).
    WorktreeDatabaseShared,
    /// `Alt+s` / `Alt+S`: share the focused app through a tunnel - anyone with the link may open it - or stop (#102).
    Share(bool),
    /// `Alt+q`: the shared app's public URL as a QR code.
    ShareQr,
    /// `Alt+x`: the focused app's crashes this session.
    Crashes,
    Timeline,
    Diff,
    /// Alt+b: the build as a map (#82).
    BuildMap,
    /// `Alt+p`: profile the focused app's CPU, or stop the capture under way (#83).
    Profile,
    Widen,
    Narrow,
    EqualWidths,
    Layout,
    Clear,
    Reload,
    Theme,
    Settings,
    /// `,` then `Tab`: every setting and the profile in the settings editor (#115).
    AllSettings,
    /// `,` then `K`: the settings editor's Keys tab, to rebind any action (#88).
    KeyEditor,
    Help,
    Palette,
    Setting {
        toggle: Toggle,
        label: &'static str,
    },
    Checklist,
    Changelog,
    About,
    ReloadProfile,
    /// , then P: the project profile in the editor.
    OpenProfile,
    /// `Alt+3`: MAGI mode on or off - in no list, the palette finds it typed whole.
    Magi,
    /// The divergence meter - in no list, the palette finds it typed whole.
    Divergence,
    /// The network dive on or off - in no list, the palette finds it typed whole.
    Dive,
    /// One of the profile's tasks, by its key.
    Task(String),
}

/// A task's action key: not a key to press, the palette and agents run it.
pub const TASK_KEY: &str = "task:";
/// The palette's group of tasks.
pub const TASKS_GROUP: &str = "Tasks";

#[derive(Clone, Debug)]
pub struct Action {
    /// Its id in `keys.json` and `list_actions` (#88).
    pub id: String,
    pub group: &'static str,
    /// Its first key as bound (empty: unbound), and its others.
    pub key: String,
    pub alt: Vec<String>,
    /// Whose its keys are: lazyrunner's, the preset's or the user's.
    pub bound: Source,
    pub label: String,
    pub hint: String,
    pub run: Run,
    pub safe: bool,
    pub focused: bool,
    /// Shown again under Recent, first in the palette.
    pub recent: bool,
}

pub(super) fn action(group: &'static str, key: &str, label: &str, hint: &str, run: Run) -> Action {
    Action {
        id: keymap::id(&run),
        group,
        key: key.into(),
        alt: Vec::new(),
        bound: Source::Default,
        label: label.into(),
        hint: hint.into(),
        run,
        safe: false,
        focused: false,
        recent: false,
    }
}

impl Action {
    fn safe(mut self) -> Self {
        self.safe = true;
        self
    }
    fn focused(mut self) -> Self {
        self.focused = true;
        self
    }
    fn alt(mut self, keys: &[&'static str]) -> Self {
        self.alt = keys.iter().map(|key| (*key).to_string()).collect();
        self
    }
}

/// What `also` before an action's other keys says in its hint.
const ALSO: &str = "also";

/// Every action shown now (some only when they apply), with its keys as bound (#88); one with other keys says so in
/// its hint.
pub fn actions(ui: &Ui, controller: &Controller) -> Vec<Action> {
    let mut list = defaults(ui, controller);
    ui.keymap.apply(&mut list);
    for action in list.iter_mut().filter(|action| !action.alt.is_empty()) {
        let also = format!("{ALSO} {}", action.alt.join(" "));
        action.hint = if action.hint.is_empty() { also } else { format!("{} · {also}", action.hint) };
    }
    list
}

/// Every action shown now with lazyrunner's own keys.
pub fn defaults(ui: &Ui, controller: &Controller) -> Vec<Action> {
    let installs = controller.apps.iter().any(|app| app.traits().installs);
    let repeat = super::repeat::said(ui, controller)
        .map_or_else(|| "Repeat the last action".to_string(), |said| format!("Repeat: {said}"));
    let mut list = vec![
        action("Run", "Space", "Start / stop the focused app", "whichever it is not", Run::Toggle).safe().focused(),
        action("Run", "u", "Start the focused app", "builds it first if it changed", Run::StartFocused)
            .safe()
            .focused(),
        action("Run", "s", "Stop the focused app", "or cancel its build / npm ci", Run::StopFocused).safe().focused(),
        action("Run", "r", "Restart the focused app", "rebuild if it changed", Run::RestartFocused).focused(),
        action("Run", "b", "Build the focused app", "full build, then it stays stopped", Run::BuildFocused).focused(),
        action("Run", "U", "Start all", "build if needed, start whatever is stopped", Run::StartAll),
        action("Run", "S", "Stop all", "also cancels a running build", Run::StopAll),
        action("Run", "R", "Restart all", "rebuild if anything changed", Run::RestartAll),
        action("Run", ".", &repeat, "the last start, stop, build, test run, request or task", Run::Repeat).safe(),
        action(
            "Run",
            "Alt+.",
            "Repeat one of the last few actions",
            "3. repeats a test run 3 times",
            Run::RepeatHistory,
        )
        .safe(),
        action("Run", "B", "Build all", "full build of every app that builds, leaves them stopped", Run::BuildAll),
    ];
    if controller.conflicts.iter().any(|conflict| conflict.from.is_some()) {
        let hint = "it runs outside lazyrunner (Visual Studio, a terminal): shown here, s lets it go";
        list.push(action("Run", "a", "Adopt the app holding its own port", hint, Run::Adopt).safe());
    }
    if !controller.conflicts.is_empty() {
        list.push(action("Run", "!", "Kill whatever holds a needed port", "", Run::KillPortUser));
    }
    list.push(action("Run", "q", "Quit", "stop everything and exit", Run::Quit).alt(&["Q"]));
    list.push(action("Tools", "d", "Switch database", "connection strings in secrets.json", Run::Database).safe());
    list.extend(super::worktree_db::actions(controller));
    if installs {
        list.push(
            action("Tools", "i", "Install packages: npm ci or npm install", "the focused npm app's", Run::Install)
                .safe(),
        );
        list.push(
            action("Tools", "i c", "npm ci", "a clean install of exactly what package-lock.json says", Run::NpmCi)
                .safe(),
        );
        list.push(
            action("Tools", "i n", "npm install", "adds and updates packages to match package.json", Run::NpmInstall)
                .safe(),
        );
    }
    list.extend([
        action("Tools", "w", "Open the focused app in the browser", "Swagger for an API", Run::OpenFocused)
            .safe()
            .focused(),
        action("Tools", "W", "Open everything in the browser", "every Swagger and npm app", Run::OpenAll).safe(),
        action(
            "Tools",
            super::seq_web::KEY,
            "Open Seq",
            "on the request picked in H, or the focused app's events",
            Run::OpenSeq,
        )
        .safe(),
        action("Tools", "o", "Open the focused app's log file", "its full output", Run::OpenLog).safe().focused(),
        action("Tools", "O", "Open the focused app's last error in your editor", "at its own frame", Run::OpenInEditor)
            .safe()
            .focused(),
        action("Tools", "e", "Start sheet: what the focused app is started with", "", Run::Sheet).safe().focused(),
        action("Tools", "p", "Run the focused app on another launch profile or npm variant", "", Run::Launch)
            .safe()
            .focused(),
        action(
            "Tools",
            "Alt+l",
            "Log levels of the focused app",
            "Debug, EF Core's SQL, HttpClient's calls - restarts it",
            Run::LogLevels,
        )
        .safe()
        .focused(),
        action(
            "Tools",
            "Alt+g",
            "What changed for running on the last branch switch",
            "settings keys, packages, migrations, the profile",
            Run::BranchChanges,
        )
        .safe(),
        action(
            "Tools",
            "Alt+w",
            "Worktrees: the repo's checkouts, and switching to another",
            "branch, changed files, ahead/behind, size",
            Run::Worktrees,
        )
        .safe(),
        action(
            "Tools",
            "Alt+j",
            "Background jobs: Hangfire's recurring, running and failed jobs",
            "trigger, requeue, exceptions, servers",
            Run::Jobs,
        )
        .safe(),
        action(
            "Tools",
            "Alt+s",
            "Share the focused app through a tunnel (again: stop)",
            "devtunnel or ngrok; the tool's own login",
            Run::Share(false),
        )
        .safe()
        .focused(),
        action("Tools", "Alt+S", "Share the focused app with anyone who has the link", "", Run::Share(true))
            .safe()
            .focused(),
        action("Tools", "Alt+q", "Show the shared app's public URL as a QR code", "for a phone", Run::ShareQr)
            .safe()
            .focused(),
        action("Run", "Alt+x", "The focused app's crashes this session", "when, exit codes, last errors", Run::Crashes)
            .safe()
            .focused(),
        action(
            "Tools",
            "y",
            "Copy (yank)",
            "the last error, every error or warning, the search match, the output",
            Run::Copy,
        )
        .safe()
        .focused(),
        action(
            "Tools",
            "D",
            "Durations",
            "build, start and npm ci times over the last runs: what got slower",
            Run::Durations,
        )
        .safe(),
        action(
            "Tools",
            "E",
            "Problems",
            "every app's errors and warnings, grouped: how often, where, since when",
            Run::Problems,
        )
        .safe(),
        action(
            "Tools",
            "V",
            "Events: the structured logs the apps sent",
            "by level, property and request - with \"logs\": \"lazyrunner\" in the profile",
            Run::Events,
        )
        .safe(),
        action(
            "Tools",
            "H",
            "Requests: what the apps served",
            "newest or slowest, per endpoint; filter, copy, open",
            Run::Requests,
        )
        .safe(),
        action(
            "Tools",
            "M",
            "Migrations: what's applied to the database",
            "EF Core, per DbContext; apply or roll back",
            Run::Migrations,
        )
        .safe(),
        action(
            "Tools",
            "A",
            "Audit: outdated and vulnerable packages",
            "npm audit, dotnet list package, the tools of python, go, rust and java - when asked",
            Run::Audit,
        )
        .safe(),
        action(
            "Tools",
            "P",
            "Ports: who holds each app's port",
            "free, its app, something else, reserved by Windows - and the last minute",
            Run::Ports,
        )
        .safe(),
        action(
            "Tools",
            "I",
            "Lint: what ESLint found in each project",
            "errors, warnings, fixable - per project and per rule; r lints one, R all",
            Run::Lint,
        )
        .safe(),
        action(
            "Tools",
            "K",
            "Stack: which app calls which",
            "from the calls they make and dependsOn - calls a second, p95, failures",
            Run::Stack,
        )
        .safe(),
        action(
            "Tools",
            "K Tab",
            "Code map: what depends on what in the code",
            "Each language's projects and their namespaces, folders, modules or packages - references, imports, cycles",
            Run::Code,
        )
        .safe(),
        action(
            "Tools",
            "T",
            "Tests: run the project's test suites",
            "dotnet, jest, vitest, pytest, go, cargo - several at once in the background",
            Run::Tests,
        )
        .safe(),
        action(
            "Tools",
            "L",
            &format!("{}: git without leaving lazyrunner", crate::git_tool::name(&controller.config)),
            if controller.setting(Toggle::GitBeside) {
                "beside it, in Windows Terminal"
            } else {
                "q comes back; the apps keep running"
            },
            Run::GitTool,
        )
        .safe(),
        action("Tools", "x", "Menu for the focused app", "", Run::Menu).safe(),
        action(
            "Tools",
            "F",
            "Follow the agent",
            "the screen shows what it reads over MCP; F again: your keys back",
            Run::Follow,
        )
        .safe(),
        action("View", "/", "Search the focused app's output", "n older match, N newer", Run::Search).safe().focused(),
        action("View", "z", "Zoom the focused column", "", Run::Zoom).safe().focused(),
        action("View", "Ctrl+O", "Jump back", "to where you were before a jump", Run::JumpBack).safe().alt(&["Alt+←"]),
        action("View", "Alt+→", "Jump forward", "after jumping back", Run::JumpForward).safe(),
        action(
            "View",
            "f",
            "Filter the focused column by level",
            "errors, warnings and errors, info and up, all",
            Run::LevelFilter,
        )
        .safe()
        .focused(),
        action(
            "View",
            "Alt+h",
            "Hide lines like this in the focused column",
            "the bottom one, or the search match; lists the hidden",
            Run::HiddenLines,
        )
        .safe()
        .focused(),
        action(
            "View",
            "v",
            "Raw / parsed view of the focused column",
            "a row per log entry by level, stacks folded (Enter unfolds) - kept per app",
            Run::ParsedView,
        )
        .safe()
        .focused(),
        action("View", "m", "Mark a line", "the one at the bottom, or the search match; again unmarks", Run::Mark)
            .safe()
            .focused(),
        action("View", "[", "Older mark", "in the focused column", Run::PrevMark).safe(),
        action("View", "]", "Newer mark", "in the focused column", Run::NextMark).safe(),
        action("View", "'", "Marks and bookmarks, to jump to", "b keeps a mark as a bookmark", Run::Marks).safe(),
        action("View", "~", "Timeline: every app's output in the order it came", "", Run::Timeline).safe(),
        action("View", "Alt+d", "What's new since the last run", "the rest dims; n N step through it", Run::Diff)
            .safe()
            .focused(),
        action(
            "View",
            "Alt+p",
            "Profile the focused app's CPU",
            "10 s with dotnet-trace, then its flame chart; again stops it",
            Run::Profile,
        )
        .safe(),
        action("View", "Alt+b", "The build as a map", "its projects, their times, the critical path", Run::BuildMap)
            .safe(),
        action("View", "+", "Widen the focused column", "taller when the apps are stacked", Run::Widen).safe(),
        action("View", "-", "Narrow the focused column", "shorter when the apps are stacked", Run::Narrow).safe(),
        action("View", "=", "Equal column widths", "", Run::EqualWidths).safe(),
        action(
            "View",
            "|",
            &format!("Layout: {} → next", super::columns::layout(&controller.config)),
            "auto (stacked when narrow) / columns side by side / stacked top to bottom",
            Run::Layout,
        )
        .safe(),
        action("View", "Ctrl+L", "Clear output", "", Run::Clear).safe(),
        action(
            "View",
            "Ctrl+R",
            "Reload window",
            "the settings, themes and keys read again, the terminal set up again; the apps keep running",
            Run::Reload,
        )
        .safe(),
        action(
            "View",
            "t",
            &format!("Theme picker ({})", ui.theme.name),
            &format!("preview live, Enter keeps one - {} themes", ui.themes.len()),
            Run::Theme,
        )
        .safe(),
        action(
            "Help",
            ",",
            "Settings (on/off toggles, r checklist)",
            "auto-restart, auto-start, checklist…",
            Run::Settings,
        )
        .safe(),
        action("Help", "?", "Key reference", "", Run::Help).safe(),
        action("Help", ", A z", "Diagnostics zip to attach", "look inside, clean up", Run::Diagnostics).safe(),
        action("Help", ", A v", "Snapshot of this run, to hand on", "a read-only page", Run::Snapshot).safe(),
        action("Help", ":", "Command palette", "", Run::Palette).safe().alt(&["Ctrl+P"]),
    ]);
    if controller.conflicts.is_empty()
        && let Some(ports) = list.iter_mut().find(|action| action.run == Run::Ports)
    {
        ports.alt.push("!".into()); // with no port in the way, ! shows who holds them
    }
    for task in controller.tasks() {
        let (key, label) = (format!("{TASK_KEY}{}", task.key), format!("Run task: {}", task.name));
        let hint = task_hint(ui, controller, task);
        list.push(action(TASKS_GROUP, &key, &label, &hint, Run::Task(task.key.clone())).safe());
    }
    list
}

/// What a task's row says beside it: how long it has run, else how its last run went, else what it runs.
fn task_hint(ui: &Ui, controller: &Controller, task: &Task) -> String {
    if let Some(started) = controller.task_started(&task.key) {
        return format!("running {}", format_duration(ui.now.saturating_duration_since(started).as_secs_f64()));
    }
    match controller.task_result(&task.key) {
        Some(result) if result.ok => format!("✓ {}", format_duration(result.seconds)),
        Some(result) => {
            let why = result.error.clone().unwrap_or_default();
            format!("✗ {} · {why}", format_duration(result.seconds))
        }
        None => task.run.join(" "),
    }
}

/// An on/off setting in the , menu: its letter there, and its label.
pub(crate) struct MenuToggle {
    pub letter: &'static str,
    pub toggle: Toggle,
    pub label: &'static str,
}

/// The , menu's toggles, by their group ([`setting_group`]).
const MENU_TOGGLES: [MenuToggle; 18] = [
    MenuToggle { letter: "u", toggle: Toggle::AutoStartOnOpen, label: "Auto-start when lazyrunner opens" },
    MenuToggle { letter: "w", toggle: Toggle::StartupChecklist, label: "Startup checklist when lazyrunner opens" },
    MenuToggle { letter: "v", toggle: Toggle::AutoUpdate, label: "Auto-update lazyrunner when it opens" },
    MenuToggle {
        letter: "k",
        toggle: Toggle::RestoreSession,
        label: "Keep the session: reopen with the apps and the screen it had",
    },
    MenuToggle {
        letter: "o",
        toggle: Toggle::CheckMigrationsOnOpen,
        label: "Check the migrations against the database when M opens",
    },
    MenuToggle { letter: "a", toggle: Toggle::AutoRestartOnBranchChange, label: "Auto-restart on branch change" },
    MenuToggle { letter: "s", toggle: Toggle::StopFrontendOnStop, label: "Stop/Restart all include the frontend" },
    MenuToggle { letter: "e", toggle: Toggle::RestartOnCodeChange, label: "Restart the APIs when code changes" },
    MenuToggle { letter: "C", toggle: Toggle::Coverage, label: "Code coverage on full test runs (slower)" },
    MenuToggle { letter: "m", toggle: Toggle::Mouse, label: "Mouse: click and scroll (off: select text)" },
    MenuToggle { letter: "f", toggle: Toggle::ReducedMotion, label: "Reduced motion: no blinking, spinners or fades" },
    MenuToggle {
        letter: "i",
        toggle: Toggle::NerdIcons,
        label: "Nerd Font icons (the terminal's font a Nerd Font Mono)",
    },
    MenuToggle { letter: "l", toggle: Toggle::LinksOnAltClick, label: "Links open on Alt+click (off: on a click)" },
    MenuToggle {
        letter: "g",
        toggle: Toggle::GitBeside,
        label: "L opens the git tool beside lazyrunner (Windows Terminal)",
    },
    MenuToggle { letter: "n", toggle: Toggle::Notifications, label: "Desktop notifications while you're elsewhere" },
    MenuToggle { letter: "F", toggle: Toggle::FollowAgent, label: "Follow an agent when it calls (F: your keys back)" },
    MenuToggle {
        letter: "t",
        toggle: Toggle::OpenTelemetry,
        label: "Request timelines from the .NET apps' OpenTelemetry spans",
    },
    MenuToggle {
        letter: "b",
        toggle: Toggle::BrowserErrors,
        label: "Browser errors in the frontend's column (next start)",
    },
];

/// A setting's group in the , menu.
pub fn setting_group(toggle: Toggle) -> &'static str {
    match toggle {
        Toggle::AutoStartOnOpen
        | Toggle::StartupChecklist
        | Toggle::AutoUpdate
        | Toggle::CheckMigrationsOnOpen
        | Toggle::RestoreSession => "Startup",
        Toggle::AutoRestartOnBranchChange
        | Toggle::StopFrontendOnStop
        | Toggle::RestartOnCodeChange
        | Toggle::SkipUnchangedBuilds
        | Toggle::Coverage => "Running",
        Toggle::Mouse | Toggle::ReducedMotion | Toggle::NerdIcons | Toggle::LinksOnAltClick => "Display",
        Toggle::GitBeside
        | Toggle::Notifications
        | Toggle::FollowAgent
        | Toggle::OpenTelemetry
        | Toggle::BrowserErrors => "Integrations",
    }
}

/// The , menu's toggles that apply here (whether Stop/Restart all include the frontend only with one).
pub(crate) fn menu_toggles(controller: &Controller) -> impl Iterator<Item = &'static MenuToggle> {
    let frontend = controller.apps.iter().any(|app| app.traits().frontend);
    MENU_TOGGLES.iter().filter(move |item| frontend || item.toggle != Toggle::StopFrontendOnStop)
}

/// The on/off settings and the checklist, in the , menu.
pub fn settings(controller: &Controller) -> Vec<Action> {
    let mut list: Vec<Action> = menu_toggles(controller)
        .map(|item| {
            let check = if controller.setting(item.toggle) { "[x] " } else { "[ ] " };
            let run = Run::Setting { toggle: item.toggle, label: item.label };
            action("Settings", item.letter, &format!("{check}{}", item.label), "", run).safe()
        })
        .collect();
    list.extend([
        action("Settings", "r", "Run the startup checklist now (and check for an update)", "", Run::Checklist),
        action("Settings", "c", "What's new: the lazyrunner changelog", "", Run::Changelog).safe(),
        action("Settings", "A", "About lazyrunner: version, contributors, links", "", Run::About).safe(),
    ]);
    let changed = if controller.profile_changed { " (this branch changed it)" } else { "" };
    list.push(action("Settings", "p", &format!("Reload the project profile{changed}"), "", Run::ReloadProfile));
    let file = controller.project.path.file_name().map_or(String::new(), |name| name.to_string_lossy().into_owned());
    list.push(action("Settings", "P", "Open the project profile in your editor", &file, Run::OpenProfile).safe());
    list.push(
        action("Settings", KEY_EDITOR_KEY, "Keys: rebind any action", "presets, conflicts", Run::KeyEditor).safe(),
    );
    list.push(
        action("Settings", ALL_SETTINGS_KEY, "All settings…", "every setting and the profile", Run::AllSettings).safe(),
    );
    list
}

/// The `,` menu's key for the key editor (#88).
pub const KEY_EDITOR_KEY: &str = "K";

/// The key of the `,` menu's last row, All settings…: it grows into the settings editor (#115).
pub const ALL_SETTINGS_KEY: &str = "Tab";

/// The action a key runs.
pub fn find(ui: &Ui, controller: &Controller, name: &str) -> Option<Action> {
    if name.is_empty() {
        return None;
    }
    actions(ui, controller).into_iter().find(|action| action.key == name || action.alt.iter().any(|alt| alt == name))
}

/// The x menu: the actions for the focused app (and npm ci and npm install for an npm app).
pub fn menu(ui: &Ui, controller: &Controller) -> Vec<Action> {
    let all = actions(ui, controller);
    let mut items: Vec<Action> = all.iter().filter(|action| action.focused).cloned().collect();
    let focused_installs = controller.apps.get(ui.focus).is_some_and(|app| app.traits().installs);
    if focused_installs {
        items.extend(all.iter().filter(|action| matches!(action.run, Run::NpmCi | Run::NpmInstall)).cloned());
    }
    items
}

/// What a label holding the typed text as it is (`seed` in "Seed the database") scores beyond its letters.
const WHOLE: u32 = 8;

/// Fuzzy subsequence match: every typed character in order; consecutive and word-start hits score higher, the typed
/// text as a whole most.
pub fn fuzzy_score(query: &str, text: &str) -> u32 {
    fuzzy_match(query, text).map_or(0, |(score, _)| score)
}

/// Where the typed characters matched in `text` (character positions), to light them; none when they don't.
pub fn fuzzy_positions(query: &str, text: &str) -> Vec<usize> {
    fuzzy_match(query, text).map_or_else(Vec::new, |(_, positions)| positions)
}

fn fuzzy_match(query: &str, text: &str) -> Option<(u32, Vec<usize>)> {
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let mut score = 0;
    let mut from = 0;
    let mut positions = Vec::new();
    for c in query.to_lowercase().chars().filter(|c| *c != ' ') {
        let found = text[from.min(text.len())..].iter().position(|t| *t == c).map(|at| at + from)?;
        score += 1;
        if positions.last().is_some_and(|previous| found == previous + 1) {
            score += 3;
        }
        if found == 0 || matches!(text[found - 1], ' ' | '-' | '/' | '(' | '[' | '\\') {
            score += 2;
        }
        positions.push(found);
        from = found + 1;
    }
    let typed: String = query.to_lowercase().chars().filter(|c| *c != ' ').collect();
    if text.iter().collect::<String>().contains(&typed) {
        score += WHOLE;
    }
    Some((score, positions))
}

/// Every action plus the settings (as ", a" and so on), best matches first. What acts on the focused app names it
/// ("Start Orders").
pub fn palette(ui: &Ui, controller: &Controller, query: &str) -> Vec<Action> {
    let mut all: Vec<Action> =
        labelled(ui, controller).into_iter().filter(|action| action.run != Run::Palette).collect();
    let menu = ui.keymap.first(&keymap::id(&Run::Settings), ",");
    all.extend(settings(controller).into_iter().map(|mut setting| {
        setting.key = menu.as_ref().map_or_else(String::new, |menu| format!("{menu} {}", setting.key));
        setting
    }));
    if query.trim().eq_ignore_ascii_case(super::magi::labels::WORD) {
        return vec![magi_action(ui)];
    }
    if query.trim().eq_ignore_ascii_case(super::divergence::WORD) {
        return vec![action("", "", super::divergence::NAME, "", Run::Divergence)];
    }
    if query.trim().eq_ignore_ascii_case(super::dive::WORD) {
        return vec![action("", "", super::dive::NAME, "", Run::Dive)];
    }
    ranked(ui, all, query)
}

/// MAGI as the palette finds it, typed whole: its only result.
fn magi_action(ui: &Ui) -> Action {
    let key = super::magi::keys(ui).into_iter().next().unwrap_or_default();
    Action { key, ..action("", "", super::magi::labels::SYSTEM, "", Run::Magi) }
}

/// Every action as the palette lists it: what acts on the focused app names it ("Start Orders").
pub fn labelled(ui: &Ui, controller: &Controller) -> Vec<Action> {
    focus_named(ui, controller, actions(ui, controller))
}

/// The actions' labels with the focused app's name in them, as the palette lists them.
pub fn focus_named(ui: &Ui, controller: &Controller, list: Vec<Action>) -> Vec<Action> {
    let focused = controller.apps.get(ui.focus).map(|app| app.name.clone());
    list.into_iter()
        .map(|mut action| {
            if let Some(name) = focused.as_deref().filter(|_| action.focused) {
                let owner = if name.ends_with('s') { format!("{name}'") } else { format!("{name}'s") };
                action.label = action
                    .label
                    .replace("the focused app's", &owner)
                    .replace("the focused app", name)
                    .replace("the focused column", name);
            }
            action
        })
        .collect()
}

/// The palette's order: with nothing typed what ran lately first, else the best matches first.
fn ranked(ui: &Ui, all: Vec<Action>, query: &str) -> Vec<Action> {
    if query.trim().is_empty() {
        // What . would do again comes first, then what ran lately.
        let repeat = all.iter().find(|action| action.run == Run::Repeat).filter(|_| ui.again.is_some());
        let lately = ui.recent_commands.iter().filter_map(|key| {
            all.iter().find(|action| (action.key == *key || action.id == *key) && action.run != Run::Repeat)
        });
        let recent: Vec<Action> =
            repeat.into_iter().chain(lately).map(|action| Action { recent: true, ..action.clone() }).collect();
        return recent.into_iter().chain(all).collect();
    }
    let mut scored: Vec<(u32, Action)> = all
        .into_iter()
        .filter_map(|action| {
            let label = fuzzy_score(query, &action.label);
            let score = if label > 0 {
                label + 10
            } else {
                fuzzy_score(query, &format!("{} {} {} {}", action.label, action.group, action.hint, action.key))
            };
            (score > 0).then_some((score, action))
        })
        .collect();
    let lately = |action: &Action| ui.recent_commands.iter().position(|key| *key == action.key).unwrap_or(usize::MAX);
    // stable: ties go to what ran lately, then keep the list's order
    scored.sort_by_key(|(score, action)| (std::cmp::Reverse(*score), lately(action)));
    scored.into_iter().map(|(_, action)| action).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matching_prefers_word_starts_and_runs() {
        assert_eq!(fuzzy_score("xyz", "Stop all"), 0);
        assert!(fuzzy_score("sa", "Stop all") > 0);
        assert!(fuzzy_score("sto", "Stop all") > fuzzy_score("sto", "restore"));
        assert!(fuzzy_score("db", "Switch database") > 0);
    }

    #[test]
    fn the_matched_letters_are_where_the_score_found_them() {
        assert_eq!(fuzzy_positions("rso", "Restart Orders"), [0, 2, 8]);
        assert_eq!(fuzzy_positions("ORD", "Restart Orders"), [8, 9, 10], "ignoring case");
        assert!(fuzzy_positions("xyz", "Restart Orders").is_empty());
    }
}
