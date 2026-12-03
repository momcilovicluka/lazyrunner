//! The key editor (#88): the settings editor's Keys tab - `,` then `K`, or `Tab` from the Project tab. Every action
//! as the palette lists it with its keys as keycaps, `/` filtering them. `Enter` listens for the next key (5 s, `Esc`
//! cancels): a key another action has says `conflicts with …` - `Enter` again swaps the two, `Esc` leaves both; a key
//! the terminal or the OS takes first warns once - `Enter` keeps it (never warned again), `Esc` picks another. `a`
//! adds a key, `Del` unbinds, `r` puts the default back and `R` every one, `u` undoes, `p` shows what the next preset
//! changes before `Enter` applies it. Every change saves `keys.json` at once. `key_editor_draw` draws it.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crossterm::event::KeyEvent;
use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;

use super::actions::{self, Action, fuzzy_score};
use super::key_clash::{self, Clash};
use super::keymap::{Keymap, Preset, Source, reserved};
use super::keys::{typed, wrapped};
use super::motion::Spot;
use super::settings_view::{moving, view, view_mut};
use super::{Ui, key_names};

/// How long it listens for a key.
pub const LISTEN: Duration = Duration::from_secs(5);
/// How slowly the listening keycap pulses (a whole breath).
pub const BREATH: Duration = Duration::from_millis(1600);
/// How long the conflicting row nudges a cell right and back, a saved row flashes green, a refused key shakes.
pub const NUDGE: Duration = Duration::from_millis(260);
pub const SAVED: Duration = Duration::from_millis(600);
pub const REFUSED: Duration = Duration::from_millis(1800);
/// How long a changed keycap rolls over when a preset applies, and how much later each next row's starts.
pub const ROLL: Duration = Duration::from_millis(280);
pub const STAGGER: Duration = Duration::from_millis(45);

/// An action's row: its id, group and label as the palette lists it, its keys as bound and lazyrunner's own, and
/// whose they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub group: &'static str,
    pub label: String,
    pub keys: Vec<String>,
    pub defaults: Vec<String>,
    pub source: Source,
}

/// Listening for the key `id` gets: in its place, or as one more (`a`).
#[derive(Clone, Debug)]
pub struct Listening {
    pub id: String,
    pub adding: bool,
    pub since: Instant,
}

/// A key pressed that needs an answer: another action has it (`Enter` swaps), or the terminal or the OS takes it
/// (`Enter` keeps it).
#[derive(Clone, Debug)]
pub struct Pending {
    pub id: String,
    pub key: String,
    pub adding: bool,
    pub conflict: Option<(String, String)>,
    pub clash: Option<Clash>,
    pub at: Instant,
}

/// A row whose keys a preset changes: before and after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub id: String,
    pub label: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

/// `p`: what the next preset would change, before it applies.
#[derive(Clone, Debug)]
pub struct Preview {
    pub preset: Preset,
    pub changes: Vec<Change>,
    pub kept: usize,
    pub clashes: Vec<Clash>,
    pub row: usize,
}

/// What moves, and since when.
#[derive(Clone, Debug, Default)]
pub struct Moves {
    pub nudged: Option<(String, Instant)>,
    pub saved: Option<(String, Instant)>,
    pub rolled: Option<(Instant, Vec<String>, Vec<Change>)>,
    pub refused: Option<(String, String, Instant)>,
}

/// The Keys tab.
#[derive(Clone, Debug, Default)]
pub struct Editor {
    pub row: usize,
    pub filter: String,
    pub filtering: bool,
    pub listening: Option<Listening>,
    pub pending: Option<Pending>,
    pub preview: Option<Preview>,
    undo: Vec<(Preset, BTreeMap<String, Vec<String>>)>,
    pub motion: Moves,
}

/// The Keys tab, when it's the one open.
pub fn editor(ui: &Ui) -> Option<&Editor> {
    view(ui).and_then(|view| view.keys.as_deref())
}

fn editor_mut(ui: &mut Ui) -> Option<&mut Editor> {
    view_mut(ui).and_then(|view| view.keys.as_deref_mut())
}

/// Opens the Keys tab in the settings editor open.
pub fn open(ui: &mut Ui) {
    if let Some(view) = view_mut(ui) {
        view.keys = Some(Box::default());
    }
}

/// Every action's row, with `keymap`'s keys.
pub fn entries_with(ui: &Ui, controller: &Controller, keymap: &Keymap) -> Vec<Entry> {
    let defaults = actions::defaults(ui, controller);
    let mut bound = defaults.clone();
    keymap.apply(&mut bound);
    let bound = actions::focus_named(ui, controller, bound);
    bound
        .into_iter()
        .zip(defaults)
        .map(|(action, own): (Action, Action)| Entry {
            id: action.id.clone(),
            group: action.group,
            label: action.label.clone(),
            keys: keys_of(&action),
            defaults: keys_of(&own),
            source: action.bound,
        })
        .chain([magi_entry(ui, keymap)])
        .chain(magi_scroll_entries(ui, keymap))
        .collect()
}

/// MAGI's row: `???` until it has been opened (or `keys.json` binds it).
fn magi_entry(ui: &Ui, keymap: &Keymap) -> Entry {
    use super::magi::labels;
    let (keys, source) = keymap.keys(labels::ACTION, &[labels::KEY]);
    let known = ui.magi.seen || source != Source::Default;
    let (group, label) = if known { (labels::MAGI, labels::SYSTEM) } else { (labels::UNKNOWN, labels::UNKNOWN) };
    Entry { id: labels::ACTION.into(), group, label: label.into(), keys, defaults: vec![labels::KEY.into()], source }
}

/// MAGI's keys for its defense screen's arms: none until it has been opened (or `keys.json` binds them).
fn magi_scroll_entries(ui: &Ui, keymap: &Keymap) -> Vec<Entry> {
    use super::magi::labels;
    labels::SCROLL_KEYS
        .iter()
        .map(|(id, default, label)| {
            let (keys, source) = keymap.keys(id, &[default]);
            let entry = Entry {
                id: (*id).into(),
                group: labels::MAGI,
                label: (*label).into(),
                keys,
                defaults: vec![(*default).into()],
                source,
            };
            (entry, source)
        })
        .filter(|(_, source)| ui.magi.seen || *source != Source::Default)
        .map(|(entry, _)| entry)
        .collect()
}

fn keys_of(action: &Action) -> Vec<String> {
    std::iter::once(action.key.clone()).chain(action.alt.iter().cloned()).filter(|key| !key.is_empty()).collect()
}

/// The rows shown: every action, or those the filter matches.
pub fn shown(ui: &Ui, controller: &Controller) -> Vec<Entry> {
    let all = entries_with(ui, controller, &ui.keymap);
    let filter = editor(ui).map(|editor| editor.filter.trim().to_string()).unwrap_or_default();
    if filter.is_empty() {
        return all;
    }
    all.into_iter()
        .filter(|entry| fuzzy_score(&filter, &format!("{} {} {}", entry.label, entry.id, entry.keys.join(" "))) > 0)
        .collect()
}

/// Whether keys are text in the Keys tab: while it listens, asks or filters.
pub fn typing(ui: &Ui) -> bool {
    editor(ui).is_some_and(|editor| editor.listening.is_some() || editor.pending.is_some() || editor.filtering)
}

/// Whether something in the Keys tab moves this frame (drawn every frame while it does).
pub fn animating(ui: &Ui) -> bool {
    let Some(editor) = editor(ui).filter(|_| moving(ui)) else { return false };
    let under = |at: Instant, length: Duration| ui.now.saturating_duration_since(at) < length;
    let motion = &editor.motion;
    editor.listening.is_some()
        || motion.nudged.as_ref().is_some_and(|(_, at)| under(*at, NUDGE))
        || motion.saved.as_ref().is_some_and(|(_, at)| under(*at, SAVED))
        || motion.refused.as_ref().is_some_and(|(_, _, at)| under(*at, NUDGE))
        || motion.rolled.as_ref().is_some_and(|(at, _, changes)| under(*at, roll_length(changes.len())))
}

/// How long a preset's keycaps roll over, row after row.
pub fn roll_length(rows: usize) -> Duration {
    ROLL + STAGGER * u32::try_from(rows).unwrap_or(u32::MAX)
}

/// Listening ends by itself after [`LISTEN`].
pub fn tick(ui: &mut Ui) {
    let now = ui.now;
    if let Some(editor) = editor_mut(ui)
        && editor.listening.as_ref().is_some_and(|listening| now.saturating_duration_since(listening.since) >= LISTEN)
    {
        editor.listening = None;
    }
}

/// Handles a key in the Keys tab; false for one the settings editor has (`Tab`, `Esc`, `?`).
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) -> bool {
    tick(ui);
    let Some(editor) = editor(ui) else { return false };
    if editor.listening.is_some() {
        listen_key(ui, controller, name, key);
        return true;
    }
    if editor.pending.is_some() {
        pending_key(ui, controller, name);
        return true;
    }
    if editor.preview.is_some() {
        preview_key(ui, controller, name);
        return true;
    }
    if editor.filtering {
        filter_key(ui, controller, name, key);
        return true;
    }
    let count = shown(ui, controller).len();
    match name {
        "j" | "DownArrow" => step(ui, controller, |row| wrapped(row, 1, count)),
        "k" | "UpArrow" => step(ui, controller, |row| wrapped(row, -1, count)),
        "g" | "Home" => step(ui, controller, |_| 0),
        "G" | "End" => step(ui, controller, |_| count.saturating_sub(1)),
        "Enter" | "Space" => start_listening(ui, controller, false),
        "a" => start_listening(ui, controller, true),
        "Delete" => unbind(ui, controller),
        "r" => reset(ui, controller, false),
        "R" => reset(ui, controller, true),
        "u" => undo(ui, controller),
        "p" => preview(ui, controller),
        "/" => {
            if let Some(editor) = editor_mut(ui) {
                editor.filtering = true;
            }
        }
        _ => return false,
    }
    true
}

/// The row picked, and its hint in the panel flashes (#88): what's being rebound shows before anything is pressed.
fn step(ui: &mut Ui, controller: &Controller, to: impl Fn(usize) -> usize) {
    let Some(editor) = editor_mut(ui) else { return };
    editor.row = to(editor.row);
    flash_hint(ui, controller);
}

fn flash_hint(ui: &mut Ui, controller: &Controller) {
    if let Some(key) = selected(ui, controller).and_then(|entry| entry.keys.first().cloned()) {
        ui.motion.flash(Spot::Hint(key), ui.now);
    }
}

/// The row picked, if there is one.
pub fn selected(ui: &Ui, controller: &Controller) -> Option<Entry> {
    let row = editor(ui)?.row;
    shown(ui, controller).into_iter().nth(row)
}

fn start_listening(ui: &mut Ui, controller: &Controller, adding: bool) {
    let Some(entry) = selected(ui, controller) else { return };
    let now = ui.now;
    if let Some(editor) = editor_mut(ui) {
        editor.listening = Some(Listening { id: entry.id, adding, since: now });
        editor.motion.refused = None;
    }
}

fn listen_key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) {
    let Some(listening) = editor(ui).and_then(|editor| editor.listening.clone()) else { return };
    if name == "Escape" {
        if let Some(editor) = editor_mut(ui) {
            editor.listening = None;
        }
        return;
    }
    let Some(pressed) = key_names::of_event(key) else { return };
    let now = ui.now;
    if reserved(&pressed) {
        if let Some(editor) = editor_mut(ui) {
            let why = format!("{pressed} moves around the screen - press another");
            editor.motion.refused = Some((listening.id, why, now));
            editor.listening.as_mut().into_iter().for_each(|listening| listening.since = now);
        }
        return;
    }
    let all = entries_with(ui, controller, &ui.keymap);
    let conflict = all
        .iter()
        .find(|entry| entry.id != listening.id && entry.keys.contains(&pressed))
        .map(|entry| (entry.id.clone(), entry.label.clone()));
    let clash =
        key_clash::taken_here(&ui.keymap.place, &pressed).filter(|_| !ui.keymap.acknowledged.contains(&pressed));
    if let Some(clash) = &clash {
        for said in ui.keymap.unsaid(vec![clash.said()]) {
            controller.add_log(format!("⚠ {said}"), Hue::Yellow);
        }
    }
    let Some(editor) = editor_mut(ui) else { return };
    editor.listening = None;
    if conflict.is_none() && clash.is_none() {
        commit(ui, controller, &listening.id, &pressed, listening.adding, None);
        return;
    }
    if let Some((other, _)) = &conflict {
        editor.motion.nudged = Some((other.clone(), now));
    }
    editor.pending =
        Some(Pending { id: listening.id, key: pressed, adding: listening.adding, conflict, clash, at: now });
}

/// `Enter` swaps with the action that had the key, and keeps a key the terminal takes; `Esc` leaves both as they
/// were - or, over a clash alone, listens for another.
fn pending_key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let Some(pending) = editor(ui).and_then(|editor| editor.pending.clone()) else { return };
    match name {
        "Enter" => {
            if let Some(editor) = editor_mut(ui) {
                editor.pending = None;
            }
            if let Some(clash) = &pending.clash {
                ui.keymap.acknowledge(&clash.key);
            }
            let other = pending.conflict.as_ref().map(|(other, _)| other.as_str());
            commit(ui, controller, &pending.id, &pending.key, pending.adding, other);
        }
        "Escape" => {
            let now = ui.now;
            let Some(editor) = editor_mut(ui) else { return };
            editor.pending = None;
            editor.motion.nudged = None;
            if pending.conflict.is_none() {
                editor.listening = Some(Listening { id: pending.id, adding: pending.adding, since: now });
            }
        }
        _ => {}
    }
}

/// Binds `key` to `id` (in place of its keys, or as one more), the action that had it taking `id`'s keys when
/// `swap` names it; saved at once, the row flashing green.
fn commit(ui: &mut Ui, controller: &mut Controller, id: &str, key: &str, adding: bool, swap: Option<&str>) {
    let all = entries_with(ui, controller, &ui.keymap);
    let before = all.iter().find(|entry| entry.id == id).map(|entry| entry.keys.clone()).unwrap_or_default();
    remember(ui);
    let mut keys = if adding { before.clone() } else { Vec::new() };
    if !keys.iter().any(|each| each == key) {
        keys.push(key.to_string());
    }
    ui.keymap.set(id, keys);
    if let Some(other) = swap {
        let mut theirs: Vec<String> = all
            .iter()
            .find(|entry| entry.id == other)
            .map(|entry| entry.keys.iter().filter(|each| *each != key).cloned().collect())
            .unwrap_or_default();
        if !adding {
            for each in before {
                if each != key && !theirs.contains(&each) {
                    theirs.push(each);
                }
            }
        }
        ui.keymap.set(other, theirs);
    }
    let label = all.iter().find(|entry| entry.id == id).map_or(id.to_string(), |entry| entry.label.clone());
    save(ui, controller, &format!("{label}: {key}"), Some(id));
}

fn unbind(ui: &mut Ui, controller: &mut Controller) {
    let Some(entry) = selected(ui, controller) else { return };
    remember(ui);
    ui.keymap.set(&entry.id, Vec::new());
    save(ui, controller, &format!("{}: unbound (the palette still has it)", entry.label), Some(&entry.id));
}

/// `r`: the picked action's default back (the preset's, else lazyrunner's); `R`: every one's.
fn reset(ui: &mut Ui, controller: &mut Controller, all: bool) {
    if all {
        if ui.keymap.mine.is_empty() {
            return;
        }
        remember(ui);
        ui.keymap.reset_all();
        save(ui, controller, "every key back to its default", None);
        return;
    }
    let Some(entry) = selected(ui, controller).filter(|entry| entry.source == Source::Mine) else { return };
    remember(ui);
    ui.keymap.reset(&entry.id);
    save(ui, controller, &format!("{}: its default back", entry.label), Some(&entry.id));
}

fn remember(ui: &mut Ui) {
    let state = (ui.keymap.preset, ui.keymap.mine.clone());
    if let Some(editor) = editor_mut(ui) {
        editor.undo.push(state);
    }
}

/// `u`: the keys as they were before the last change.
fn undo(ui: &mut Ui, controller: &mut Controller) {
    let Some((preset, mine)) = editor_mut(ui).and_then(|editor| editor.undo.pop()) else {
        controller.add_log("Keys: nothing to undo", Hue::DarkGray);
        return;
    };
    ui.keymap.restore(preset, mine);
    save(ui, controller, "the last change undone", None);
}

/// Writes `keys.json`, says what changed, and flashes the row.
fn save(ui: &mut Ui, controller: &mut Controller, what: &str, row: Option<&str>) {
    match ui.keymap.save() {
        Ok(()) => controller.add_log(format!("Keys: {what} (saved)"), Hue::Cyan),
        Err(why) => controller
            .add_log(format!("✗ Keys: {what}, but {} couldn't be saved ({why})", super::keymap::FILE), Hue::Red),
    }
    let now = ui.now;
    if let (Some(editor), Some(row)) = (editor_mut(ui), row) {
        editor.motion.saved = Some((row.to_string(), now));
    }
}

/// `p`: what the next preset changes - the rows, the user's bindings it keeps, a key it sets that's taken here.
fn preview(ui: &mut Ui, controller: &Controller) {
    let next =
        editor(ui).and_then(|editor| editor.preview.as_ref()).map_or(ui.keymap.preset, |shown| shown.preset).next();
    let next = if next == ui.keymap.preset { next.next() } else { next };
    let before = entries_with(ui, controller, &ui.keymap);
    let after = entries_with(ui, controller, &ui.keymap.on_preset(next));
    let changes: Vec<Change> = before
        .into_iter()
        .zip(after)
        .filter(|(was, will)| was.keys != will.keys)
        .map(|(was, will)| Change { id: was.id, label: was.label, before: was.keys, after: will.keys })
        .collect();
    let mut clashes: Vec<Clash> = Vec::new();
    for key in next.bindings().iter().flat_map(|(_, keys)| keys.iter()) {
        if let Some(clash) = key_clash::taken_here(&ui.keymap.place, key).filter(|clash| !clashes.contains(clash)) {
            clashes.push(clash);
        }
    }
    let kept = ui.keymap.mine.len();
    if let Some(editor) = editor_mut(ui) {
        editor.preview = Some(Preview { preset: next, changes, kept, clashes, row: 0 });
    }
}

fn preview_key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let Some(shown) = editor(ui).and_then(|editor| editor.preview.clone()) else { return };
    match name {
        "Enter" => {
            remember(ui);
            ui.keymap.set_preset(shown.preset);
            let now = ui.now;
            if let Some(editor) = editor_mut(ui) {
                editor.preview = None;
                let ids = shown.changes.iter().map(|change| change.id.clone()).collect();
                editor.motion.rolled = Some((now, ids, shown.changes.clone()));
            }
            let what = format!("the {} preset, {} of yours kept", shown.preset.name(), shown.kept);
            save(ui, controller, &what, None);
        }
        "Escape" | "q" => {
            if let Some(editor) = editor_mut(ui) {
                editor.preview = None;
            }
        }
        "p" => preview(ui, controller),
        "j" | "DownArrow" | "k" | "UpArrow" => {
            let by = if matches!(name, "j" | "DownArrow") { 1 } else { -1 };
            if let Some(shown) = editor_mut(ui).and_then(|editor| editor.preview.as_mut()) {
                shown.row = wrapped(shown.row, by, shown.changes.len());
            }
        }
        _ => {}
    }
}

fn filter_key(ui: &mut Ui, controller: &Controller, name: &str, key: &KeyEvent) {
    let Some(editor) = editor_mut(ui) else { return };
    match name {
        "Escape" => (editor.filter, editor.filtering) = (String::new(), false),
        "Enter" => editor.filtering = false,
        "Backspace" => {
            editor.filter.pop();
            editor.row = 0;
        }
        _ => {
            if let Some(c) = typed(key) {
                editor.filter.push(c);
                editor.row = 0;
            }
        }
    }
    let _ = controller;
}

/// A click on a row picks it; twice listens for its key.
pub fn click_row(ui: &mut Ui, controller: &Controller, at: usize, double: bool) {
    if typing(ui) || editor(ui).is_some_and(|editor| editor.preview.is_some()) {
        return;
    }
    step(ui, controller, |_| at);
    if double {
        start_listening(ui, controller, false);
    }
}
