//! What an agent does beyond starting, stopping, building and the tests: any action the palette has (`run_action`),
//! keys as the key reference names them (`press_keys`) for what no tool covers, and the database, packages,
//! migrations, ports and settings by name. What can't be undone or takes something away from the user - quitting, a
//! port's holder killed, a migration reverted, the database switched, the output cleared, lazyrunner reopened, the git
//! tool over the screen - needs `"confirm": true`, after asking the user.

use std::time::Duration;

use lazyrunner_core::config::Toggle;
use lazyrunner_core::profile::AppKind;
use lazyrunner_core::run::app::Status as AppStatus;
use lazyrunner_core::run::migration_tools::program;
use lazyrunner_core::run::migrations::{Context, Status};
use lazyrunner_core::run::secrets::{self, Entry};
use lazyrunner_core::run::worktree_db::Record;
use lazyrunner_core::run::{Command, Controller, Origin};
use serde_json::{Value, json};

use super::{CLIENT_CHARS, Refusal, app_index, clean, no_migrations};
use crate::screen::actions::{self, Action, Run};
use crate::screen::{Ui, keys};

/// The user pressed a key this lately in a prompt: they're typing in it, so press_keys waits.
const TYPING: Duration = Duration::from_secs(10);
/// Keys that quit, kill, clear or take the screen over where nothing else takes them.
const RISKY_KEYS: [&str; 7] = ["q", "Q", "Ctrl+C", "L", "!", "Ctrl+L", "Ctrl+R"];
/// The action only agents and scripts run, no key: the apps going - restarted when any runs, else all started.
pub const RUN: &str = "run";
const RUN_LABEL: &str = "Run the apps";
const RUN_GROUP: &str = "Run";

fn needs_confirm(run: &Run) -> bool {
    matches!(run, Run::Quit | Run::KillPortUser | Run::Clear | Run::Reload | Run::ReloadProfile | Run::GitTool)
}

/// The migrations a move by an app's own tool names at most, where an agent has to ask first.
const NAMED: usize = 6;
/// What `apply_migrations` answers while another checkout's lazyrunner shares the database (#36).
pub const SHARED_DATABASE: &str = "shared_database";

pub(super) fn confirmed(args: &Value) -> bool {
    args["confirm"].as_bool() == Some(true)
}

pub(super) fn confirm_first(what: &str) -> Refusal {
    let why = format!(
        "{what} can't be undone or takes something from the user - ask them, then call again with \"confirm\": true          (or the token this answer gives)"
    );
    (super::NEEDS_CONFIRM, why)
}

fn execute(controller: &mut Controller, command: Command) -> Result<(), Refusal> {
    controller.execute(command, Origin::Agent).map_err(|why| ("refused", why))
}

/// The palette's actions (not the recent ones it shows twice, nor the settings: set_setting sets those).
fn palette(ui: &Ui, controller: &Controller) -> Vec<Action> {
    actions::palette(ui, controller, "")
        .into_iter()
        .filter(|action| !action.recent && !matches!(action.run, Run::Setting { .. }))
        .collect()
}

/// Everything lazyrunner can do: every action as the palette lists it, and every setting with its state.
pub fn actions(ui: &Ui, controller: &Controller) -> Value {
    let list: Vec<Value> = palette(ui, controller)
        .iter()
        .map(|action| {
            json!({
                "id": action.id,
                "key": action.key,
                "keys": std::iter::once(&action.key).chain(&action.alt).filter(|key| !key.is_empty()).collect::<Vec<_>>(),
                "label": action.label,
                "hint": action.hint,
                "group": action.group,
                "while_building": action.safe,
                "focused_app": action.focused,
                "needs_confirm": needs_confirm(&action.run),
            })
        })
        .chain(std::iter::once(run_listed()))
        .chain(super::jobs::listed(controller))
        .collect();
    let settings: Vec<Value> = Toggle::ALL
        .iter()
        .map(|toggle| json!({ "setting": toggle.key(), "on": controller.setting(*toggle) }))
        .collect();
    json!({
        "actions": list,
        "settings": settings,
        "hint": "run_action runs an action by its key or id (\"app\" focuses that app first); keys are the user's own \
                 (keys.json); one that opens a box or a \
                 view leaves it on the user's screen - press_keys Esc closes it; set_setting sets a setting; \
                 press_keys for what no tool covers",
    })
}

/// [`RUN`] as `list_actions` lists it.
fn run_listed() -> Value {
    json!({
        "id": RUN,
        "key": "",
        "keys": [],
        "label": RUN_LABEL,
        "hint": "every app: restarted when any runs, else started",
        "group": RUN_GROUP,
        "while_building": false,
        "focused_app": false,
        "needs_confirm": false,
    })
}

/// What [`RUN`] does now: restart the apps when any of them runs, else start them all.
fn run_command(controller: &Controller) -> Command {
    let running = controller.states.iter().any(|state| matches!(state.status, AppStatus::Running));
    if running { Command::RestartAll } else { Command::StartAll }
}

fn run_apps(controller: &mut Controller) -> Result<String, Refusal> {
    if controller.building.is_some() {
        return Err(("busy", format!("an app is building - wait for build_done, then {RUN_LABEL}")));
    }
    let command = run_command(controller);
    let what = if command == Command::RestartAll { "restart every app" } else { "start every app" };
    execute(controller, command)?;
    Ok(format!("{what} ({RUN})"))
}

/// Runs a palette action by its key, on `app` when it acts on one, as the user's key would.
pub fn run_action(ui: &mut Ui, controller: &mut Controller, args: &Value) -> Result<String, Refusal> {
    let Some(key) = args["key"].as_str() else {
        return Err(("bad_args", "which action? (\"key\", from list_actions)".into()));
    };
    if key == RUN {
        return run_apps(controller);
    }
    if let Some(done) = super::jobs::act(controller, key, args) {
        return done;
    }
    let focus = if args["app"].is_null() { ui.focus } else { app_index(controller, args)? };
    let before = std::mem::replace(&mut ui.focus, focus);
    let found = palette(ui, controller).into_iter().find(|action| action.key == key || action.id == key);
    let Some(action) = found else {
        ui.focus = before;
        return Err(("bad_args", format!("no action '{}' (list_actions has them)", clean(key, CLIENT_CHARS))));
    };
    if needs_confirm(&action.run) && !confirmed(args) {
        ui.focus = before;
        return Err(confirm_first(&action.label));
    }
    if controller.building.is_some() && !action.safe {
        ui.focus = before;
        return Err(("busy", format!("an app is building - wait for build_done, then {}", action.label)));
    }
    if let Some(done) = crate::screen::worktree_db::act(controller, &action.run) {
        return done.map(|said| format!("{} ({key}): {said}", action.label)).map_err(|why| ("refused", why));
    }
    keys::run(ui, controller, &action.run);
    Ok(format!("{} ({key})", action.label))
}

/// The user is typing in a prompt.
fn typing(ui: &Ui) -> bool {
    keys::prompt(ui) && ui.user_key_at.is_some_and(|at| ui.now.saturating_duration_since(at) < TYPING)
}

/// What `y` would send or delete now: requests that change data, files - once the user said so.
fn sends(ui: &Ui) -> Option<String> {
    crate::screen::burst::asking(ui)
        .or_else(|| crate::screen::compare::asking(ui))
        .or_else(|| crate::screen::diagnostics::asking(ui))
}

/// Presses keys as the user would - in follow mode too - for what no tool covers.
pub fn press_keys(ui: &mut Ui, controller: &mut Controller, args: &Value) -> Result<String, Refusal> {
    let Some(spec) = args["keys"].as_str() else {
        return Err(("bad_args", "which keys? (\"keys\": \"g g\", \"Ctrl+o\", \"Esc\"…)".into()));
    };
    let pressed = crate::keys::parse(spec).map_err(|why| ("bad_args", why))?;
    if typing(ui) {
        return Err(("user_typing", "the user is typing in a prompt - try again in a moment".into()));
    }
    if crate::screen::pull_view::asking_password(ui) {
        return Err(("refused", "lazyrunner is asking the user for a password - only they type it".into()));
    }
    let risky = pressed.iter().any(|key| {
        let name = keys::key_name(key);
        let bound = crate::screen::key_names::of_event(key).and_then(|bound| actions::find(ui, controller, &bound));
        RISKY_KEYS.contains(&name.as_str()) || bound.is_some_and(|action| needs_confirm(&action.run))
    });
    if risky && !confirmed(args) {
        return Err(confirm_first(&format!(
            "{} (they quit, kill, clear or take the screen over)",
            RISKY_KEYS.join(" ")
        )));
    }
    let (following, user_key_at) = (std::mem::replace(&mut ui.follow.on, false), ui.user_key_at);
    let mut unasked = None;
    for key in pressed {
        unasked = sends(ui).filter(|_| keys::key_name(&key) == "y" && !confirmed(args));
        if unasked.is_some() {
            break;
        }
        keys::press(ui, controller, key);
    }
    ui.follow.on |= following;
    ui.user_key_at = user_key_at;
    if let Some(what) = unasked {
        let why = format!(
            "lazyrunner asks the user first: {what} Ask them, then press y alone with \"confirm\": true - or Esc"
        );
        return Err(("refused", why));
    }
    Ok(format!("pressed {}", clean(spec, CLIENT_CHARS)))
}

/// Runs one of the profile's tasks, by its key or name, in the background.
pub fn run_task(controller: &mut Controller, args: &Value) -> Result<String, Refusal> {
    let Some(wanted) = args["task"].as_str() else {
        return Err(("bad_args", "which task? (\"task\": its key or name, from get_status's tasks)".into()));
    };
    let named = |name: &str| name.eq_ignore_ascii_case(wanted);
    let Some(task) = controller.tasks().iter().find(|task| named(&task.key) || named(&task.name)).cloned() else {
        let known: Vec<&str> = controller.tasks().iter().map(|task| task.key.as_str()).collect();
        let wanted = clean(wanted, CLIENT_CHARS);
        return Err(("not_found", format!("no task '{wanted}' (there are: {})", known.join(", "))));
    };
    if controller.task_started(&task.key).is_some() {
        return Err(("busy", format!("{} is already running - wait for task_done", task.name)));
    }
    controller.run_task(&task.key);
    Ok(format!("started {} - wait for task_done", task.name))
}

/// npm ci (`clean`, the default) or npm install for an npm app; a command app's install.
pub fn install_packages(controller: &mut Controller, args: &Value) -> Result<String, Refusal> {
    let app = &controller.apps[app_index(controller, args)?];
    let (key, name) = (app.key.clone(), app.name.clone());
    if let Some(command) = app.command() {
        if command.install.is_empty() {
            return Err(("bad_args", format!("{name} has no install in its profile")));
        }
        let what = command.install.join(" ");
        execute(controller, Command::NpmCi(key))?;
        return Ok(format!("{what} for {name}"));
    }
    if !matches!(app.kind, AppKind::Npm { .. }) {
        return Err(("bad_args", format!("{name} isn't an npm app or a command app with an install")));
    }
    let fresh = args["clean"].as_bool().unwrap_or(true);
    execute(controller, if fresh { Command::NpmCi(key) } else { Command::NpmInstall(key) })?;
    Ok(format!("{} for {name}", if fresh { "npm ci" } else { "npm install" }))
}

/// Opens a file of the repo in the user's editor at a line and column, as `O` does (#107) - after a yes.
pub fn open_in_editor(ui: &Ui, controller: &mut Controller, args: &Value) -> Result<String, Refusal> {
    let Some(file) = args["file"].as_str() else { return Err(("bad_args", "which \"file\" to open?".into())) };
    let found =
        lazyrunner_core::links::resolve(&controller.root, file).filter(|path| path.starts_with(&controller.root));
    let Some(path) = found else { return Err(("not_found", "there's no such file in the repo".into())) };
    if !confirmed(args) {
        return Err(confirm_first("opening a file in the user's editor"));
    }
    let number = |name: &str| args[name].as_u64().and_then(|value| u32::try_from(value).ok());
    let (line, column) = (number("line"), number("column"));
    crate::screen::links::open_file(ui, controller, &path, line, column);
    let shown = path.strip_prefix(&controller.root).unwrap_or(&path).display().to_string().replace('\\', "/");
    Ok(format!("open {shown}{} in the editor", line.map_or_else(String::new, |line| format!(":{line}"))))
}

/// Kills what holds a port an app needs, then starts, as `!` does.
pub fn kill_port_holder(controller: &mut Controller, args: &Value) -> Result<String, Refusal> {
    if controller.conflicts.is_empty() {
        return Err(("nothing_to_do", "no port an app needs is taken".into()));
    }
    if !confirmed(args) {
        return Err(confirm_first("killing whatever holds the apps' ports"));
    }
    execute(controller, Command::KillPortUser)?;
    Ok("kill what holds the apps' ports, then start".into())
}

/// The APIs' secrets.json.
fn secrets_file(controller: &Controller) -> Result<std::path::PathBuf, Refusal> {
    secrets::secrets_path(&controller.root, &controller.apps)
        .ok_or_else(|| ("not_found", "no secrets.json: no API has a UserSecretsId".into()))
}

/// The SQL connection strings in a secrets.json.
fn connections_at(path: &std::path::Path) -> Result<Vec<Entry>, Refusal> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| ("not_found", format!("secrets.json couldn't be read: {error}")))?;
    Ok(secrets::connections(&text))
}

/// The connection strings as an answer lists them: `ShopLocal @ localhost (DefaultConnection), ...`.
fn choices(entries: &[Entry]) -> String {
    entries.iter().map(|entry| format!("{} ({})", entry.label, entry.key)).collect::<Vec<_>>().join(", ")
}

/// The one connection string `wanted` names - its database or label - of `key` when given.
fn find_entry(entries: &[Entry], wanted: &str, key: Option<&str>) -> Result<Entry, Refusal> {
    let found: Vec<&Entry> = entries
        .iter()
        .filter(|entry| entry.label.eq_ignore_ascii_case(wanted) || entry.database.eq_ignore_ascii_case(wanted))
        .filter(|entry| key.is_none_or(|key| entry.key.eq_ignore_ascii_case(key)))
        .collect();
    match found.as_slice() {
        [entry] => Ok((*entry).clone()),
        [] => {
            let wanted = clean(wanted, CLIENT_CHARS);
            Err(("bad_args", format!("no database '{wanted}' - the ones there: {}", choices(entries))))
        }
        _ => Err(("bad_args", format!("several are called that - add \"key\": {}", choices(entries)))),
    }
}

/// Makes a SQL connection string in the APIs' secrets.json the active one, as `d` does; the APIs restart on it.
pub fn switch_database(controller: &mut Controller, args: &Value) -> Result<String, Refusal> {
    let entries = connections_at(&secrets_file(controller)?)?;
    let copy = controller.database_copy();
    let Some(wanted) = args["name"].as_str() else {
        let copy = copy.map_or_else(String::new, |record| format!(", {} (this worktree's copy)", record.copy));
        return Err(("bad_args", format!("which database? (\"name\"): {}{copy}", choices(&entries))));
    };
    if let Some(record) = copy.as_ref().filter(|record| record.copy.eq_ignore_ascii_case(wanted)) {
        return switch_to_copy(controller, record, args);
    }
    let entry = find_entry(&entries, wanted, args["key"].as_str())?;
    let on_copy = copy.as_ref().is_some_and(|record| record.covers(&entry.key));
    if entry.active && !on_copy {
        return Ok(format!("keep {} (already in use)", entry.label));
    }
    if !confirmed(args) {
        return Err(confirm_first(&format!("switching the database to {} (the APIs restart on it)", entry.label)));
    }
    if on_copy {
        controller.use_shared_database().map_err(|why| ("refused", why))?;
    }
    if !entry.active {
        controller.switch_database(&entry);
    }
    Ok(format!("switch the database to {}", entry.label))
}

/// `switch_database` to the worktree's own copy (#36): kept when it's in use, else in use again after `confirm`.
fn switch_to_copy(controller: &mut Controller, record: &Record, args: &Value) -> Result<String, Refusal> {
    if record.active {
        return Ok(format!("keep {} (already in use)", record.copy));
    }
    if !confirmed(args) {
        return Err(confirm_first(&format!("switching the database to {} (the APIs restart on it)", record.copy)));
    }
    controller.use_database_copy().map_err(|why| ("refused", why))
}

/// Adds a SQL connection string as `n` on the database screen does: a copy of one there (`from`; the one in use when
/// left out) with another database (`name`), inactive, right under it. `switch` makes it the active one too - the APIs
/// restart on it - after `confirm`.
pub fn add_database(controller: &mut Controller, args: &Value) -> Result<String, Refusal> {
    let path = secrets_file(controller)?;
    add_database_at(controller, &path, args)
}

/// `add_database` on the secrets.json at `path`.
pub(crate) fn add_database_at(
    controller: &mut Controller,
    path: &std::path::Path,
    args: &Value,
) -> Result<String, Refusal> {
    let entries = connections_at(path)?;
    let Some(name) = args["name"].as_str().map(str::trim).filter(|name| !name.is_empty()) else {
        let why = format!("the new database's name? (\"name\"), copying \"from\" one of: {}", choices(&entries));
        return Err(("bad_args", why));
    };
    let key = args["key"].as_str();
    let source = match args["from"].as_str() {
        Some(from) => find_entry(&entries, from, key)?,
        None => {
            let active: Vec<&Entry> = entries
                .iter()
                .filter(|entry| entry.active && key.is_none_or(|key| entry.key.eq_ignore_ascii_case(key)))
                .collect();
            match active.as_slice() {
                [entry] => (*entry).clone(),
                [] => return Err(("bad_args", format!("which one to copy? (\"from\"): {}", choices(&entries)))),
                _ => return Err(("bad_args", format!("several are in use - add \"from\": {}", choices(&entries)))),
            }
        }
    };
    let name = clean(name, CLIENT_CHARS);
    if entries.iter().any(|entry| entry.key == source.key && entry.database.eq_ignore_ascii_case(&name)) {
        let why = format!("{name} is there already ({}) - switch_database switches to it", source.key);
        return Err(("nothing_to_do", why));
    }
    let switch = args["switch"].as_bool().unwrap_or(false);
    let copy = format!("{name} (a copy of {})", source.label);
    if switch && !confirmed(args) {
        return Err(confirm_first(&format!("adding {copy} and switching to it (the APIs restart on it)")));
    }
    secrets::add(path, &source, &name).map_err(|error| ("bad_args", error.to_string()))?;
    if !switch {
        return Ok(format!("add the database {copy}, not in use yet"));
    }
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let added = secrets::connections(&text).into_iter().find(|entry| entry.line == source.line + 1);
    let Some(added) = added.filter(|entry| entry.key == source.key) else {
        return Err(("not_found", format!("added {copy}, but couldn't find it again to switch to it")));
    };
    controller.switch_database(&added);
    Ok(format!("add the database {copy} and switch to it"))
}

/// What a command app's move would do, for the yes an agent has to get for each one, as a person gives it in the box:
/// lazyrunner doesn't know what the database is that the app's own settings name.
fn tool_move(controller: &Controller, context: &Context, target: Option<&str>) -> String {
    let at = target.and_then(|id| context.items.iter().position(|item| item.id == id));
    let (back, moved) = match at.and_then(|at| context.moves(at)) {
        Some((back, moved)) => (back, moved.into_iter().map(|at| context.items[at].name.clone()).collect()),
        None => (false, context.pending().iter().map(|item| item.name.clone()).collect::<Vec<String>>()),
    };
    let more = if moved.len() > NAMED { ", …" } else { "" };
    let names = format!("{} ({}{more})", moved.len(), moved[..moved.len().min(NAMED)].join(", "));
    let (db, program) = (controller.database_of(context), context.tool.as_ref().map_or("", |tool| program(tool.tool)));
    if back {
        return format!("reverting {names} on {db} with {program}, which can drop tables and their data,");
    }
    format!("applying {names} to {db} with {program}")
}

/// Applies a DbContext's pending migrations, or moves it to one (`to`): forward applies up to it, back reverts the
/// newer ones through their Down() - after `confirm`.
pub fn apply_migrations(controller: &mut Controller, args: &Value) -> Result<String, Refusal> {
    let Some(wanted) = args["context"].as_str() else {
        return Err(("bad_args", "which DbContext? (\"context\", from get_migrations)".into()));
    };
    if !controller.find_migrations() {
        return Err(("not_found", no_migrations(controller)));
    }
    let Some(context) = controller
        .contexts
        .iter()
        .flatten()
        .find(|context| context.key().eq_ignore_ascii_case(wanted) || context.name.eq_ignore_ascii_case(wanted))
    else {
        let wanted = clean(wanted, CLIENT_CHARS);
        return Err(("bad_args", format!("no migration context '{wanted}' (get_migrations names them)")));
    };
    if context.is_busy() || context.status != Status::Ok || !context.known() {
        let why = format!("{} isn't checked yet - check_migrations it, then wait for migrations_checked", context.name);
        return Err(("not_checked", why));
    }
    let (target, what, back) = match args["to"].as_str() {
        None => {
            let pending = context.pending().len();
            if pending == 0 {
                return Err(("nothing_to_do", format!("{} has nothing pending", context.name)));
            }
            let plural = if pending == 1 { "" } else { "s" };
            (None, format!("applied {pending} pending migration{plural}"), false)
        }
        Some(to) => {
            let found = context
                .items
                .iter()
                .position(|migration| migration.id.eq_ignore_ascii_case(to) || migration.name.eq_ignore_ascii_case(to));
            let Some(at) = found else {
                return Err(("bad_args", format!("{} has no migration '{}'", context.name, clean(to, CLIENT_CHARS))));
            };
            let name = &context.items[at].name;
            let Some((back, _)) = context.moves(at) else {
                return Err(("nothing_to_do", format!("{} is already at {name}", context.name)));
            };
            let what = if back { format!("reverted to {name}") } else { format!("applied up to {name}") };
            (Some(context.items[at].id.clone()), what, back)
        }
    };
    if context.tool.is_some() && !confirmed(args) {
        return Err(confirm_first(&tool_move(controller, context, target.as_deref())));
    }
    if back && !confirmed(args) {
        return Err(confirm_first("reverting migrations runs their Down(), which can drop tables and their data -"));
    }
    if let Some(note) = controller.shared_database_note().filter(|_| context.tool.is_none() && !confirmed(args)) {
        return Err((SHARED_DATABASE, format!("{note} Ask the user, then call again with \"confirm\": true")));
    }
    let (key, name) = (context.key(), context.name.clone());
    controller.migrate(&key, target, what.clone());
    Ok(format!("{name}: {what} - wait for migrations_checked"))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[tokio::test]
    async fn run_starts_the_apps_or_restarts_them_when_any_runs_and_is_listed_with_the_actions() {
        let (_temp, mut controller) = super::super::testing::controller("run-action");
        assert_eq!(run_command(&controller), Command::StartAll);
        controller.states[1].status = AppStatus::Running;
        assert_eq!(run_command(&controller), Command::RestartAll);
        let (ui, _) = Ui::new(&controller, None, Instant::now());
        let listed = actions(&ui, &controller);
        let run = listed["actions"].as_array().unwrap().iter().find(|action| action["id"] == RUN).cloned();
        assert_eq!(run.map(|run| run["needs_confirm"].clone()), Some(json!(false)), "{listed}");
    }
}
