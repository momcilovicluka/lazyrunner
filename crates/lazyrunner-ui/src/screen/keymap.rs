//! Your own keys (#88): `keys.json` in the settings folder maps an action - by the id `list_actions` gives - to the
//! keys that run it, on top of a preset (`"preset": "vim"`); anything not in it keeps its key. The actions list
//! takes the result ([`Keymap::apply`]), so the panel's hints, the key reference, the palette, the `x` menu and the
//! MCP's `list_actions` show the keys that work, and the main screen's keys run through it. A key the user takes
//! from another action's default is that action's no more. What the file says that lazyrunner doesn't know is
//! reported once in the log and kept in the file. The screens' own keys (`H`, `T`, `M`…) have their sections
//! reserved under `"screens"`, kept as they are for now.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::actions::{Action, Run, TASK_KEY};
use super::key_clash::Place;
use super::key_names;
pub use super::keymap_presets::Preset;

/// The file, beside the settings.
pub const FILE: &str = "keys.json";
/// Its entries that aren't actions: the preset, the screens' sections, the clashes kept anyway.
pub const PRESET: &str = "preset";
pub const SCREENS: &str = "screens";
pub const ACKNOWLEDGED: &str = "acknowledged";
/// The screens whose own keys get a section of the file later.
pub const SCREEN_SECTIONS: [&str; 11] = [
    "stack",
    "problems",
    "requests",
    "migrations",
    "audit",
    "tests",
    "ports",
    "durations",
    "timeline",
    "database",
    "settings",
];

/// The keys that move around the main screen (and Ctrl+C, Enter): not bound to an action.
pub const RESERVED: [&str; 34] = [
    "h",
    "j",
    "k",
    "l",
    "Tab",
    "Shift+Tab",
    "←",
    "→",
    "↑",
    "↓",
    "Ctrl+U",
    "Ctrl+D",
    "Ctrl+B",
    "Ctrl+F",
    "PageUp",
    "PageDown",
    "Home",
    "End",
    "<",
    ">",
    "g",
    "G",
    "n",
    "N",
    "Esc",
    "Enter",
    "Ctrl+C",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
];
const RESERVED_DIGITS: [&str; 2] = ["8", "9"];

/// Every action's id, as `list_actions` gives them (a task's is `task:` and its key).
pub const IDS: [&str; 82] = [
    "toggle",
    "start",
    "stop",
    "restart",
    "build",
    "start-all",
    "stop-all",
    "restart-all",
    "build-all",
    "repeat",
    "repeat-history",
    "kill-port-holder",
    "adopt",
    "quit",
    "database",
    "install",
    "npm-ci",
    "npm-install",
    "open",
    "open-all",
    "open-seq",
    "open-log",
    "open-in-editor",
    "start-sheet",
    "launch-profile",
    "log-levels",
    "branch-changes",
    "worktrees",
    "jobs",
    "lint",
    "worktree-database-copy",
    "worktree-database-shared",
    "share",
    "share-public",
    "share-qr",
    "crashes",
    "copy",
    "durations",
    "problems",
    "requests",
    "events",
    "migrations",
    "audit",
    "ports",
    "stack",
    "code-map",
    "tests",
    "git",
    "menu",
    "follow",
    "search",
    "zoom",
    "jump-back",
    "jump-forward",
    "level-filter",
    "hidden-lines",
    "parsed-view",
    "mark",
    "prev-mark",
    "next-mark",
    "marks",
    "timeline",
    "diff",
    "profile-cpu",
    "build-map",
    "widen",
    "narrow",
    "equal-widths",
    "layout",
    "clear",
    "reload",
    "theme",
    "settings",
    "help",
    "diagnostics",
    "snapshot",
    "palette",
    "magi",
    "magi-page-up",
    "magi-page-down",
    "magi-top",
    "magi-bottom",
];

/// An action's id, which `keys.json` and `list_actions` name it by.
pub fn id(run: &Run) -> String {
    let id = match run {
        Run::Toggle => "toggle",
        Run::StartFocused => "start",
        Run::StopFocused => "stop",
        Run::RestartFocused => "restart",
        Run::BuildFocused => "build",
        Run::StartAll => "start-all",
        Run::StopAll => "stop-all",
        Run::RestartAll => "restart-all",
        Run::BuildAll => "build-all",
        Run::KillPortUser => "kill-port-holder",
        Run::Adopt => "adopt",
        Run::Quit => "quit",
        Run::Database => "database",
        Run::NpmCi => "npm-ci",
        Run::NpmInstall => "npm-install",
        Run::Install => "install",
        Run::OpenFocused => "open",
        Run::OpenAll => "open-all",
        Run::OpenSeq => "open-seq",
        Run::OpenLog => "open-log",
        Run::OpenInEditor => "open-in-editor",
        Run::Copy => "copy",
        Run::Durations => "durations",
        Run::Problems => "problems",
        Run::Repeat => "repeat",
        Run::RepeatHistory => "repeat-history",
        Run::Tests => "tests",
        Run::Requests => "requests",
        Run::Events => "events",
        Run::Migrations => "migrations",
        Run::Audit => "audit",
        Run::Ports => "ports",
        Run::Stack => "stack",
        Run::Code => "code-map",
        Run::GitTool => "git",
        Run::Menu => "menu",
        Run::Search => "search",
        Run::Zoom => "zoom",
        Run::JumpBack => "jump-back",
        Run::JumpForward => "jump-forward",
        Run::Follow => "follow",
        Run::Diagnostics => "diagnostics",
        Run::Snapshot => "snapshot",
        Run::LevelFilter => "level-filter",
        Run::HiddenLines => "hidden-lines",
        Run::ParsedView => "parsed-view",
        Run::Mark => "mark",
        Run::PrevMark => "prev-mark",
        Run::NextMark => "next-mark",
        Run::Marks => "marks",
        Run::Sheet => "start-sheet",
        Run::Launch => "launch-profile",
        Run::LogLevels => "log-levels",
        Run::BranchChanges => "branch-changes",
        Run::Worktrees => "worktrees",
        Run::Jobs => "jobs",
        Run::Lint => "lint",
        Run::WorktreeDatabaseCopy => "worktree-database-copy",
        Run::WorktreeDatabaseShared => "worktree-database-shared",
        Run::Share(false) => "share",
        Run::Share(true) => "share-public",
        Run::ShareQr => "share-qr",
        Run::Crashes => "crashes",
        Run::Timeline => "timeline",
        Run::Diff => "diff",
        Run::BuildMap => "build-map",
        Run::Profile => "profile-cpu",
        Run::Widen => "widen",
        Run::Narrow => "narrow",
        Run::EqualWidths => "equal-widths",
        Run::Layout => "layout",
        Run::Clear => "clear",
        Run::Reload => "reload",
        Run::Theme => "theme",
        Run::Settings => "settings",
        Run::AllSettings => "all-settings",
        Run::KeyEditor => "key-editor",
        Run::Help => "help",
        Run::Palette => "palette",
        Run::Setting { toggle, .. } => return format!("setting:{}", toggle.key()),
        Run::Checklist => "checklist",
        Run::Changelog => "changelog",
        Run::About => "about",
        Run::Magi => "magi",
        Run::Divergence => "divergence",
        Run::Dive => "dive",
        Run::ReloadProfile => "reload-profile",
        Run::OpenProfile => "open-profile",
        Run::Task(key) => return format!("{TASK_KEY}{key}"),
    };
    id.to_string()
}

/// Whether `key` moves around (or quits, or is Enter) and so isn't bound to an action.
pub fn reserved(key: &str) -> bool {
    RESERVED.contains(&key) || RESERVED_DIGITS.contains(&key)
}

/// Whose a binding is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// lazyrunner's own key.
    #[default]
    Default,
    /// The preset's.
    Preset,
    /// The user's (`●`).
    Mine,
}

/// The keymap: the preset, the user's bindings, the clashes kept anyway, what the file has that's kept as it is,
/// and the place it runs in (for the clashes).
#[derive(Clone, Debug, Default)]
pub struct Keymap {
    pub path: Option<PathBuf>,
    pub preset: Preset,
    pub mine: BTreeMap<String, Vec<String>>,
    pub acknowledged: BTreeSet<String>,
    pub place: Place,
    kept: Map<String, Value>,
    resolved: HashMap<String, (Vec<String>, Source)>,
    claimed: HashMap<String, String>,
    /// What was reported in the log already (once each).
    said: HashSet<String>,
    /// The file as this keymap last read or wrote it: a save writes what changed since, into the file as it is then.
    saved: Map<String, Value>,
}

impl Keymap {
    /// The keymap in `path` (none there: lazyrunner's own keys), and what in it should be reported.
    pub fn load(path: Option<PathBuf>, place: Place) -> (Self, Vec<String>) {
        let mut keymap = Self { path: path.clone(), place, ..Self::default() };
        let mut problems = Vec::new();
        let text = path.as_deref().filter(|path| path.exists()).map(lazyrunner_core::json::read_text);
        match text {
            None => {}
            Some(Err(why)) => problems.push(format!("{FILE} can't be read ({why}) - lazyrunner's own keys for now")),
            Some(Ok(text)) => match serde_json::from_str::<Value>(&text) {
                Ok(Value::Object(file)) => {
                    keymap.saved = file.clone();
                    keymap.read(file, &mut problems);
                }
                Ok(_) => problems.push(format!("{FILE} isn't a JSON object - lazyrunner's own keys for now")),
                Err(why) => problems.push(format!("{FILE} isn't JSON ({why}) - lazyrunner's own keys for now")),
            },
        }
        keymap.resolve(&mut problems);
        (keymap, problems)
    }

    fn read(&mut self, file: Map<String, Value>, problems: &mut Vec<String>) {
        for (name, value) in file {
            match name.as_str() {
                PRESET => match value.as_str().and_then(Preset::parse) {
                    Some(preset) => self.preset = preset,
                    None => {
                        let names: Vec<&str> = Preset::ALL.iter().map(|preset| preset.name()).collect();
                        problems.push(format!("{FILE}: no preset {value} ({}) - the default's keys", names.join(", ")));
                    }
                },
                ACKNOWLEDGED => {
                    let keys =
                        value.as_array().map(|list| list.iter().filter_map(Value::as_str).filter_map(key_names::parse));
                    self.acknowledged.extend(keys.into_iter().flatten());
                }
                SCREENS => {
                    let sections: Vec<String> =
                        value.as_object().map_or_else(Vec::new, |map| map.keys().cloned().collect());
                    let unknown: Vec<&String> =
                        sections.iter().filter(|name| !SCREEN_SECTIONS.contains(&name.as_str())).collect();
                    if !sections.is_empty() {
                        problems.push(format!(
                            "{FILE}: the screens' own keys ({}) aren't rebound yet - kept in the file",
                            sections.join(", ")
                        ));
                    }
                    if !unknown.is_empty() {
                        let names: Vec<&str> = unknown.iter().map(|name| name.as_str()).collect();
                        problems.push(format!("{FILE}: no screen {} (kept in the file)", names.join(", ")));
                    }
                    self.kept.insert(name, value);
                }
                _ => self.read_binding(name, value, problems),
            }
        }
    }

    fn read_binding(&mut self, id: String, value: Value, problems: &mut Vec<String>) {
        if !IDS.contains(&id.as_str()) && !id.starts_with(TASK_KEY) {
            problems.push(format!("{FILE}: no action '{id}' - list_actions names them (kept in the file)"));
            self.kept.insert(id, value);
            return;
        }
        let written: Vec<&str> = match &value {
            Value::String(key) => vec![key.as_str()],
            Value::Array(list) if list.iter().all(Value::is_string) => list.iter().filter_map(Value::as_str).collect(),
            _ => {
                problems.push(format!("{FILE}: {id} is {value} - a key or a list of keys (kept in the file)"));
                self.kept.insert(id, value);
                return;
            }
        };
        let mut keys = Vec::new();
        let mut bad = false;
        for key in written {
            match key_names::parse(key) {
                Some(name) if reserved(&name) => {
                    problems.push(format!("{FILE}: {name} for {id} moves around the screen - not bound"));
                }
                Some(name) if !keys.contains(&name) => keys.push(name),
                Some(_) => {}
                None => {
                    problems.push(format!("{FILE}: '{key}' for {id} isn't a key (kept in the file)"));
                    bad = true;
                }
            }
        }
        if bad {
            self.kept.insert(id.clone(), value);
        }
        self.mine.insert(id, keys);
    }

    /// Works out every binding from the preset and the user's: the user's key wins over the preset's holder; of two
    /// of the user's with the same key the first by id keeps it (reported).
    fn resolve(&mut self, problems: &mut Vec<String>) {
        let mut resolved: HashMap<String, (Vec<String>, Source)> = HashMap::new();
        for (id, keys) in self.preset.bindings() {
            resolved.insert((*id).to_string(), (keys.iter().map(|key| (*key).to_string()).collect(), Source::Preset));
        }
        let mine_keys: HashSet<&String> = self.mine.values().flatten().collect();
        for (keys, _) in resolved.values_mut() {
            keys.retain(|key| !mine_keys.contains(key));
        }
        let mut claimed: HashMap<String, String> = HashMap::new();
        for (id, keys) in &self.mine {
            let mut kept = Vec::new();
            for key in keys {
                match claimed.get(key) {
                    Some(first) => problems.push(format!("{FILE}: {key} for both {first} and {id} - {first} keeps it")),
                    None => {
                        claimed.insert(key.clone(), id.clone());
                        kept.push(key.clone());
                    }
                }
            }
            resolved.insert(id.clone(), (kept, Source::Mine));
        }
        for (id, (keys, _)) in &resolved {
            for key in keys {
                claimed.entry(key.clone()).or_insert_with(|| id.clone());
            }
        }
        (self.resolved, self.claimed) = (resolved, claimed);
    }

    fn refresh(&mut self) {
        self.resolve(&mut Vec::new());
    }

    /// What of `problems` wasn't reported yet (each once a session).
    pub fn unsaid(&mut self, problems: Vec<String>) -> Vec<String> {
        problems.into_iter().filter(|problem| self.said.insert(problem.clone())).collect()
    }

    /// Takes over what the last keymap reported, so a reload doesn't report it again.
    pub fn remember_said(&mut self, before: &Self) {
        self.said.extend(before.said.iter().cloned());
    }

    /// An action's keys and whose they are, given its own (`defaults`).
    pub fn keys(&self, id: &str, defaults: &[&str]) -> (Vec<String>, Source) {
        if let Some((keys, source)) = self.resolved.get(id) {
            return (keys.clone(), *source);
        }
        let kept = defaults.iter().filter(|key| !self.claimed.contains_key(**key)).map(|key| (*key).to_string());
        (kept.collect(), Source::Default)
    }

    /// An action's first key, given its own.
    pub fn first(&self, id: &str, default: &str) -> Option<String> {
        self.keys(id, &[default]).0.into_iter().next()
    }

    /// Whether a preset or the user binds `key` to an action (it runs that before what moves around).
    pub fn claims(&self, key: &str) -> bool {
        self.claimed.contains_key(key)
    }

    /// The actions with their keys as bound: each gets its keys (the first its key, the rest `alt`), and a key
    /// pressed after another (`i c`, `K Tab`, `, A z`) follows the first key's action - gone when it's unbound.
    pub fn apply(&self, list: &mut [Action]) {
        let owners: HashMap<String, String> = list
            .iter()
            .flat_map(|action| {
                let id = action.id.clone();
                std::iter::once(action.key.clone())
                    .chain(action.alt.iter().cloned())
                    .filter(|key| !key.contains(' '))
                    .map(move |key| (key, id.clone()))
            })
            .collect();
        let firsts: HashMap<String, Option<String>> = owners
            .iter()
            .map(|(key, owner)| (key.clone(), self.keys(owner, &[key.as_str()]).0.into_iter().next()))
            .collect();
        for action in list.iter_mut() {
            let defaults: Vec<String> = std::iter::once(action.key.clone()).chain(action.alt.iter().cloned()).collect();
            let named: Vec<&str> = defaults.iter().map(String::as_str).collect();
            let (keys, source) = self.keys(&action.id, &named);
            let keys: Vec<String> = keys
                .into_iter()
                .filter_map(|key| match key.split_once(' ') {
                    Some((head, rest)) if source == Source::Default => match firsts.get(head) {
                        Some(Some(first)) => Some(format!("{first} {rest}")),
                        Some(None) => None,
                        None => Some(key),
                    },
                    _ => Some(key),
                })
                .collect();
            let mut keys = keys.into_iter();
            action.key = keys.next().unwrap_or_default();
            action.alt = keys.collect();
            action.bound = source;
        }
    }

    /// The user binds `id` to `keys` (none: unbound).
    pub fn set(&mut self, id: &str, keys: Vec<String>) {
        self.kept.remove(id);
        self.mine.insert(id.to_string(), keys);
        self.refresh();
    }

    /// `id` back to the preset's or lazyrunner's key.
    pub fn reset(&mut self, id: &str) {
        self.kept.remove(id);
        self.mine.remove(id);
        self.refresh();
    }

    pub fn reset_all(&mut self) {
        let mine = std::mem::take(&mut self.mine);
        self.kept.retain(|name, _| !mine.contains_key(name));
        self.refresh();
    }

    pub fn set_preset(&mut self, preset: Preset) {
        self.preset = preset;
        self.refresh();
    }

    /// The preset and the user's bindings as they were (`u` in the editor).
    pub fn restore(&mut self, preset: Preset, mine: BTreeMap<String, Vec<String>>) {
        (self.preset, self.mine) = (preset, mine);
        self.refresh();
    }

    /// This keymap on another preset, the user's bindings kept (the editor's preview).
    pub fn on_preset(&self, preset: Preset) -> Self {
        let mut other = self.clone();
        other.set_preset(preset);
        other
    }

    /// A clash kept anyway: not warned about again.
    pub fn acknowledge(&mut self, key: &str) {
        self.acknowledged.insert(key.to_string());
    }

    /// The file as it's written: the preset, the user's bindings, the clashes kept, and what was kept as it was.
    pub fn to_json(&self) -> Value {
        let mut out = Map::new();
        if self.preset != Preset::Default {
            out.insert(PRESET.into(), json!(self.preset.name()));
        }
        for (id, keys) in self.mine.iter().filter(|(id, _)| !self.kept.contains_key(*id)) {
            let value = if keys.len() == 1 { json!(keys[0]) } else { json!(keys) };
            out.insert(id.clone(), value);
        }
        for (name, value) in &self.kept {
            out.insert(name.clone(), value.clone());
        }
        if !self.acknowledged.is_empty() {
            out.insert(ACKNOWLEDGED.into(), json!(self.acknowledged));
        }
        Value::Object(out)
    }

    /// Writes the file (the editor's every change): what changed here since it was read, into the file as it is
    /// then, under its lock - what another lazyrunner changed in it meanwhile stays.
    pub fn save(&mut self) -> Result<(), String> {
        let Some(path) = self.path.clone() else { return Ok(()) };
        let Value::Object(ours) = self.to_json() else { return Ok(()) };
        let saved = lazyrunner_core::config::update(&path, |file| {
            let mut now = file.as_object().cloned().unwrap_or_default();
            for name in self.saved.keys().chain(ours.keys()) {
                match ours.get(name) {
                    _ if self.saved.get(name) == ours.get(name) => {}
                    Some(value) => {
                        now.insert(name.clone(), value.clone());
                    }
                    None => {
                        now.shift_remove(name);
                    }
                }
            }
            *file = Value::Object(now);
        });
        saved.map_err(|why| why.to_string())?;
        self.saved = ours;
        Ok(())
    }
}

/// Where `keys.json` is: beside the settings file.
pub fn path_beside(config_file: &Path) -> Option<PathBuf> {
    config_file.parent().map(|dir| dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded(file: Value) -> (Keymap, Vec<String>) {
        let temp = lazyrunner_core::testing::TempDir::new("keymap-load");
        let path = temp.join(FILE);
        std::fs::write(&path, file.to_string()).unwrap();
        Keymap::load(Some(path), Place::default())
    }

    #[test]
    fn no_file_keeps_every_default() {
        let (keymap, problems) = Keymap::load(None, Place::default());
        assert!(problems.is_empty());
        assert_eq!(keymap.keys("zoom", &["z"]), (vec!["z".to_string()], Source::Default));
    }

    #[test]
    fn the_users_keys_go_on_top_of_the_preset_and_take_the_defaults_key() {
        let (keymap, problems) =
            loaded(json!({ "preset": "vim", "restart-all": "ctrl+r", "zoom": ["z", "Alt+z"], "timeline": "~" }));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(keymap.preset, Preset::Vim);
        assert_eq!(keymap.keys("restart-all", &["R"]), (vec!["Ctrl+R".to_string()], Source::Mine));
        assert_eq!(keymap.keys("reload", &["Ctrl+R"]).0, Vec::<String>::new(), "the user took reload's key");
        assert_eq!(keymap.keys("zoom", &["z"]).0, ["z", "Alt+z"], "more than one key");
        assert_eq!(keymap.keys("palette", &[":", "Ctrl+P"]), (vec![":".to_string()], Source::Preset));
        assert_eq!(keymap.keys("timeline", &["~"]).0, ["~"], "the user's over the preset's Alt+t");
        assert!(keymap.claims("Ctrl+R") && !keymap.claims("R"));
    }

    #[test]
    fn what_it_doesnt_know_is_reported_and_kept_in_the_file() {
        let (keymap, problems) = loaded(json!({
            "preset": "emacs",
            "fly": "f",
            "zoom": "Hyper+z",
            "help": "j",
            "screens": { "requests": { "filter": "F" } },
        }));
        let said = problems.join("\n");
        for expected in [
            "no preset \"emacs\"",
            "no action 'fly'",
            "'Hyper+z' for zoom isn't a key",
            "j for help moves",
            "(requests)",
        ] {
            assert!(said.contains(expected), "{expected}: {said}");
        }
        let file = keymap.to_json();
        assert_eq!(file["fly"], "f", "kept");
        assert_eq!(file["zoom"], "Hyper+z", "kept as written");
        assert_eq!(file["screens"]["requests"]["filter"], "F");
        let mut again = keymap.clone();
        assert_eq!(again.unsaid(problems.clone()).len(), problems.len());
        assert!(again.unsaid(problems).is_empty(), "reported once");
    }

    #[test]
    fn two_of_the_users_with_one_key_the_first_keeps_it() {
        let (keymap, problems) = loaded(json!({ "zoom": "x", "menu": "x" }));
        assert_eq!(problems, ["keys.json: x for both menu and zoom - menu keeps it"]);
        assert_eq!(keymap.keys("menu", &["x"]).0, ["x"]);
        assert!(keymap.keys("zoom", &["z"]).0.is_empty());
    }

    #[test]
    fn set_reset_and_save_round_trip() {
        let temp = lazyrunner_core::testing::TempDir::new("keymap-save");
        let path = temp.join(FILE);
        let (mut keymap, _) = Keymap::load(Some(path.clone()), Place::default());
        keymap.set_preset(Preset::Minimal);
        keymap.set("zoom", vec!["Alt+z".into()]);
        keymap.set("theme", Vec::new());
        keymap.acknowledge("Ctrl+P");
        keymap.save().unwrap();
        let (read, problems) = Keymap::load(Some(path), Place::default());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            read.to_json(),
            json!({ "preset": "minimal", "zoom": "Alt+z", "theme": [], "acknowledged": ["Ctrl+P"] })
        );
        let mut read = read;
        read.reset("zoom");
        assert_eq!(read.keys("zoom", &["z"]).0, ["z"]);
        read.reset_all();
        assert!(read.mine.is_empty() && read.preset == Preset::Minimal, "the preset stays");
    }

    #[test]
    fn a_save_keeps_what_another_lazyrunner_changed_meanwhile() {
        let temp = lazyrunner_core::testing::TempDir::new("keymap-two");
        let path = temp.join(FILE);
        let (mut here, _) = Keymap::load(Some(path.clone()), Place::default());
        let (mut there, _) = Keymap::load(Some(path.clone()), Place::default());
        there.set("theme", vec!["Alt+t".into()]);
        there.save().unwrap();
        here.set("zoom", vec!["Alt+z".into()]);
        here.save().unwrap();
        let (read, _) = Keymap::load(Some(path), Place::default());
        assert_eq!(read.to_json(), json!({ "theme": "Alt+t", "zoom": "Alt+z" }));
    }
}
