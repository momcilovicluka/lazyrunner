//! All settings (#115): every setting and the profile, edited in lazyrunner - `,` then `Tab` (or `Enter` on its last
//! row, All settings…), which grows out of the menu into the whole screen. Two tabs: lazyrunner (this machine's
//! settings, every project's and this one's) and Project (the profile), a tree of sections on the left and the
//! section's fields on the right, each edited as its type wants and checked as it's typed. Machine settings save at
//! once; the profile's changes wait in a bar until `Ctrl+S`. This file holds what the editor is showing and doing;
//! `settings_rows` builds its rows, `settings_draw` draws them, `settings_keys` and `settings_change` act.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant, SystemTime};

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::controller::settings::Scope;
use lazyrunner_core::settings::checks::Problem;
use lazyrunner_core::settings::draft::Draft;
use lazyrunner_core::settings::fields::{self, Needs};
use lazyrunner_core::settings::{Path, path_text};
use serde_json::Value;

use super::{Overlay, Ui};

/// How long the editor grows out of the `,` menu, a section's fields slide in, a switch's knob glides, a picker
/// unfolds, a field shakes, `●` pops or fades, `m` glides, a jump pulses and a save's bar wipes.
pub const GROW: Duration = Duration::from_millis(260);
pub const SLIDE: Duration = Duration::from_millis(200);
pub const GLIDE: Duration = Duration::from_millis(160);
pub const UNFOLD: Duration = Duration::from_millis(180);
pub const SHAKE: Duration = Duration::from_millis(320);
pub const POP: Duration = Duration::from_millis(220);
pub const FADE: Duration = Duration::from_millis(420);
pub const MOVE: Duration = Duration::from_millis(300);
pub const PULSE: Duration = Duration::from_millis(500);
pub const ROLL_DOWN: Duration = Duration::from_millis(360);
pub const WIPE: Duration = Duration::from_millis(420);
/// The figures the editor rolls (its numbers, the pending bar's count).
pub const ROLLING: &str = "settings:";
/// How often the profile's file is looked at for a change from outside.
const FILE_LOOK: Duration = Duration::from_millis(500);

/// The editor's tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    /// This machine's settings.
    Machine,
    /// The profile.
    Project,
}

impl Tab {
    pub fn name(self) -> &'static str {
        match self {
            Self::Machine => "lazyrunner",
            Self::Project => "Project",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Machine => Self::Project,
            Self::Project => Self::Machine,
        }
    }

    fn place(self) -> usize {
        match self {
            Self::Machine => 0,
            Self::Project => 1,
        }
    }

    /// The tab's fields, from the schemas.
    pub fn fields(self) -> &'static [fields::Field] {
        match self {
            Self::Machine => fields::config(),
            Self::Project => fields::profile(),
        }
    }

    /// The tab's sections, in order.
    pub fn sections(self) -> Vec<String> {
        fields::sections(self.fields())
    }
}

/// Text being typed into a field: where, what so far, the repo's picks for it (and the one lit), and why what's typed
/// isn't a value yet.
#[derive(Clone, Debug)]
pub struct Edit {
    pub tab: Tab,
    pub path: Path,
    pub text: String,
    pub picks: Vec<String>,
    pub pick: Option<usize>,
    pub problem: Option<String>,
}

/// A picker open under its field: the choices, the one lit, and when it opened (it unfolds).
#[derive(Clone, Debug)]
pub struct Picker {
    pub path: Path,
    pub choices: Vec<String>,
    pub index: usize,
    pub opened: Instant,
}

/// `/`: every field of both tabs searched by name and meaning, as the palette searches.
#[derive(Clone, Debug, Default)]
pub struct Search {
    pub query: String,
    pub index: usize,
}

/// Where a click lands in the editor (#115): a tab, a section, a field's row (its switch, its picker's choice, a pick
/// for what's typed), the pending bar's diff, save and drop, a search result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Tab(Tab),
    /// The Keys tab (#88), and a row of it.
    Keys,
    KeyRow(usize),
    Section(usize),
    Row(usize),
    Switch(usize),
    Choice(usize),
    Pick(usize),
    Diff,
    Save,
    Drop,
    Found(usize),
}

/// What the editor asks before it goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    /// `Esc` with the profile's changes pending: drop them?
    Drop,
    /// `Ctrl+S` on a new profile: for the team (the repo) or only you (your profiles folder)?
    SaveNew,
}

/// No profile yet (#115): the apps `profile init` found, each kept or left out.
#[derive(Clone, Debug, Default)]
pub struct Init {
    pub found: Vec<Value>,
    pub kept: Vec<bool>,
    pub notes: Vec<String>,
}

/// A change `u` takes back: a machine setting's value before it, or a step of the profile's draft.
#[derive(Clone, Debug)]
pub enum Undo {
    Machine {
        key: String,
        scope: Scope,
        before: Option<Value>,
    },
    Draft,
    /// Changes made as one (`m`'s two sides), taken back together.
    Many(Vec<Undo>),
}

/// What moves, and since when: a row's id names it.
#[derive(Clone, Debug, Default)]
pub struct Moves {
    pub opened: Option<Instant>,
    pub from_menu: bool,
    pub section: Option<Instant>,
    pub back: Option<Instant>,
    pub flipped: HashMap<String, (Instant, bool)>,
    pub popped: HashMap<String, Instant>,
    pub faded: HashMap<String, Instant>,
    pub shaken: Option<(String, Instant)>,
    pub folding: Option<(String, String, Instant)>,
    pub folded: Option<(String, String, Instant)>,
    pub moved: Option<(String, Instant, bool)>,
    pub picked: Option<(String, Instant)>,
    pub jumped: Option<(String, Instant)>,
    pub saved: Option<(Instant, usize)>,
}

/// The editor.
#[derive(Clone, Debug)]
pub struct View {
    pub tab: Tab,
    section: [usize; 2],
    pub in_tree: bool,
    pub row: usize,
    pub open: HashSet<String>,
    pub edit: Option<Edit>,
    pub picker: Option<Picker>,
    pub search: Option<Search>,
    pub diff: bool,
    pub asking: Option<Asking>,
    pub init: Option<Init>,
    pub undo: Vec<Undo>,
    /// What the last change needs before it counts (the bar offers it).
    pub needs: Needs,
    /// The profile's problems as last checked, and the text they're about.
    pub problems: Vec<Problem>,
    pub checked: String,
    file_seen: Option<(SystemTime, Instant)>,
    pub motion: Moves,
    /// The Keys tab (#88), while it's the one open.
    pub keys: Option<Box<super::key_editor::Editor>>,
}

impl View {
    fn new(tab: Tab, now: Instant, from_menu: bool) -> Self {
        Self {
            tab,
            section: [0, 0],
            in_tree: true,
            row: 0,
            open: HashSet::new(),
            edit: None,
            picker: None,
            search: None,
            diff: false,
            asking: None,
            init: None,
            undo: Vec::new(),
            needs: Needs::Nothing,
            problems: Vec::new(),
            checked: String::new(),
            file_seen: None,
            motion: Moves { opened: Some(now), from_menu, ..Moves::default() },
            keys: None,
        }
    }

    /// The section shown on the tab open.
    pub fn section(&self) -> usize {
        self.section[self.tab.place()]
    }

    pub fn set_section(&mut self, section: usize, now: Instant) {
        if self.section[self.tab.place()] != section {
            self.motion.section = Some(now);
            self.row = 0;
        }
        self.section[self.tab.place()] = section;
    }

    /// The name of the section shown.
    pub fn section_name(&self) -> String {
        self.tab.sections().get(self.section()).cloned().unwrap_or_default()
    }

    /// A row's id: its tab and path.
    pub fn id(tab: Tab, path: &[lazyrunner_core::settings::Step]) -> String {
        format!("{}:{}", tab.name(), path_text(path))
    }
}

/// The editor open, if it is.
pub fn view(ui: &Ui) -> Option<&View> {
    match &ui.overlay {
        Some(Overlay::AllSettings(view)) => Some(view),
        _ => None,
    }
}

pub fn view_mut(ui: &mut Ui) -> Option<&mut View> {
    match &mut ui.overlay {
        Some(Overlay::AllSettings(view)) => Some(view),
        _ => None,
    }
}

/// Opens the editor on `tab` (from the `,` menu it grows out of it); the profile is read for a draft when there's
/// none pending, and checked.
pub fn open(ui: &mut Ui, controller: &mut Controller, tab: Tab, from_menu: bool) {
    let mut view = View::new(tab, ui.now, from_menu && !ui.reduced_motion);
    if !controller.project.path.exists() {
        super::settings_init::start(ui, controller, &mut view);
    } else if ui.profile_draft.is_none() {
        match Draft::read(controller.project.path.clone()) {
            Ok(draft) => ui.profile_draft = Some(draft),
            Err(why) => controller.add_log(format!("✗ The profile can't be read for editing: {why}"), Hue::Red),
        }
    }
    ui.overlay = Some(Overlay::AllSettings(Box::new(view)));
    recheck(ui, controller);
}

/// Opens the editor at the field `path` names (a link from a message, `get_view`'s follow): its tab, its section,
/// its parents open, its row lit.
pub fn open_at(ui: &mut Ui, controller: &mut Controller, tab: Tab, path: &Path) {
    if view(ui).is_none_or(|view| view.tab != tab) {
        open(ui, controller, tab, false);
    }
    super::settings_change::jump(ui, controller, tab, path);
}

/// Opens the editor on the field asked for (`ui.open_field`): a setting's key or a profile field's path, as `profile
/// check` names it; an empty one opens the editor on its first page.
pub fn open_wanted(ui: &mut Ui, controller: &mut Controller) {
    let Some(field) = ui.open_field.take() else { return };
    ui.overlay = None;
    match super::settings_change::find(&field) {
        Some((tab, path)) => open_at(ui, controller, tab, &path),
        None => {
            open(ui, controller, Tab::Machine, false);
            if !field.trim().is_empty() {
                controller.add_log(format!("No field '{field}' - the settings editor shows them all"), Hue::Yellow);
            }
        }
    }
}

/// Checks the profile as edited again, as `profile check` would (only when it changed since).
pub fn recheck(ui: &mut Ui, controller: &Controller) {
    let Some(text) = ui.profile_draft.as_ref().and_then(|draft| super::settings_init::checked_text(ui, draft)) else {
        return;
    };
    let Some(view) = view_mut(ui) else { return };
    if view.checked != text {
        let problems = controller.check_profile(&text);
        view.problems = match &view.init {
            Some(init) => problems.into_iter().map(|problem| super::settings_init::found_path(init, problem)).collect(),
            None => problems,
        };
        view.checked = text;
    }
}

/// The profile's file changed on disk while the editor is open (a pull, an editor): its draft takes it in under the
/// changes made here, the fields changed in both places named.
pub fn look_at_file(ui: &mut Ui, controller: &Controller) {
    let now = ui.now;
    let path = controller.project.path.clone();
    let Some(view) = view_mut(ui) else { return };
    if view.file_seen.is_some_and(|(_, at)| now.saturating_duration_since(at) < FILE_LOOK) {
        return;
    }
    let modified = std::fs::metadata(&path).and_then(|meta| meta.modified()).ok();
    let before = view.file_seen.map(|(seen, _)| seen);
    view.file_seen = modified.map(|modified| (modified, now));
    let (Some(modified), Some(before)) = (modified, before) else { return };
    if modified == before {
        return;
    }
    let Some(draft) = ui.profile_draft.as_mut() else { return };
    let Ok(text) = lazyrunner_core::json::read_text(&path) else { return };
    if text == draft.text {
        return;
    }
    draft.reread(text);
    recheck(ui, controller);
}

/// Whether text is being typed in the editor: its keys are letters then.
pub fn typing(ui: &Ui) -> bool {
    view(ui).is_some_and(|view| view.edit.is_some() || view.search.is_some()) || super::key_editor::typing(ui)
}

/// Whether motion runs (none with reduced motion).
pub fn moving(ui: &Ui) -> bool {
    ui.motion.enabled && !ui.reduced_motion
}

/// How far a motion that began `at` and lasts `length` is (1 once done, or without motion).
pub fn progress(ui: &Ui, at: Instant, length: Duration) -> f64 {
    if !moving(ui) {
        return 1.0;
    }
    (ui.now.saturating_duration_since(at).as_secs_f64() / length.as_secs_f64()).clamp(0.0, 1.0)
}

/// Whether something in the editor moves this frame (drawn every frame while it does).
pub fn animating(ui: &Ui) -> bool {
    let Some(view) = view(ui).filter(|_| moving(ui)) else { return false };
    let under = |at: Instant, length: Duration| ui.now.saturating_duration_since(at) < length;
    let motion = &view.motion;
    motion.opened.is_some_and(|at| under(at, GROW))
        || motion.section.is_some_and(|at| under(at, SLIDE))
        || motion.back.is_some_and(|at| under(at, SLIDE))
        || motion.flipped.values().any(|(at, _)| under(*at, GLIDE))
        || motion.popped.values().any(|at| under(*at, POP))
        || motion.faded.values().any(|at| under(*at, FADE))
        || motion.shaken.as_ref().is_some_and(|(_, at)| under(*at, SHAKE))
        || motion.folding.as_ref().is_some_and(|(_, _, at)| under(*at, UNFOLD))
        || motion.folded.as_ref().is_some_and(|(_, _, at)| under(*at, UNFOLD))
        || ui.rolling(ROLLING)
        || motion.moved.as_ref().is_some_and(|(_, at, _)| under(*at, MOVE))
        || motion.picked.as_ref().is_some_and(|(_, at)| under(*at, PULSE))
        || motion.jumped.as_ref().is_some_and(|(_, at)| under(*at, PULSE))
        || motion.saved.is_some_and(|(at, _)| under(at, ROLL_DOWN + WIPE))
        || view.picker.as_ref().is_some_and(|picker| under(picker.opened, UNFOLD))
        || view.edit.is_some()
        || view.search.is_some()
}
