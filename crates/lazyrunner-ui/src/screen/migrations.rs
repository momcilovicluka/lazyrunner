//! M: EF Core migrations, and Alembic's and Django's (#95). On the left each DbContext of the apps with `"migrations"`,
//! and each command app that has some; on the right the selected one's
//! migrations on a rail, oldest at the top ([`super::migrations_rail`]). `u` applies what's pending, `m` moves the context
//! to the chosen migration (forward, or back through their Down()), each after a yes in a box that names the
//! database.

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::format_duration;
use lazyrunner_core::run::migration_tools;
use lazyrunner_core::run::migrations::{Context, Migration, Status};

use super::columns::{fit, spinner};
use super::icons::{self, Icon};
use super::list_filter;
use super::migrations_rail::{self, Look};
use super::mouse::Target;
use super::overlays::boxed_in;
use super::screens::Screen;
use super::seg::{self, Seg, aim, focus_row, keycaps, pad, seg, take_cells};
use super::theme::C;
use super::{Overlay, Ui};

/// The contexts' list: a third of the screen, within these.
const LIST_WIDTH: (usize, usize) = (30, 48);
/// Ctrl+d / Ctrl+u move this far.
const PAGE: usize = 10;
/// Migrations a confirmation names at most.
const NAMED: usize = 6;
/// The lines of dotnet ef's output shown while it works or after it failed.
const TAIL: usize = 30;
/// The y/n box's widest text.
const CONFIRM_INNER: usize = 90;
/// What the log says of a move back, and how the y/n box knows one.
const REVERTED: &str = "reverted to";
/// What a yes to going back does, and what of it any such line says.
const DOWN_RUNS: &str = "Their Down() runs - that can drop tables, columns and the data in them.";
const CAN_DROP: &str = "that can drop tables, columns and the data in them.";

/// What the y/n box does on a yes: these contexts move (key, target migration, what the log says), or a save point
/// is rewound to or dropped (#110); how much it risks.
pub struct Confirm {
    pub lines: Vec<String>,
    pub jobs: Vec<(String, Option<String>, String)>,
    pub risk: Risk,
    pub save_point: Option<SavePointYes>,
}

/// What a yes does to a save point, by its id - or to a database or a file (#110).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavePointYes {
    Rewind(String),
    Forget(String),
    Switch {
        server: String,
        database: String,
    },
    DropDatabase {
        server: String,
        database: String,
    },
    DeleteFile(String),
    InstallSqlPackage,
    /// `keepPulled`'s offer: the older pulled copies (#110).
    DropPulled(Vec<lazyrunner_core::run::pull::Pulled>),
    /// `Del` on a source: taken out of the list (#114); then its password, when no other source shares it.
    RemoveSource(String),
    /// `Del` on a connection string whose server doesn't answer or whose database is gone: only connection strings
    /// leave secrets.json - this one, or with `a` all of `all` (every one to that server).
    ForgetConnections {
        server: String,
        database: String,
        all: Vec<String>,
    },
    ForgetPassword(Box<lazyrunner_core::profile::sources::DatabaseSource>),
    /// `c` on the requests: every request kept is cleared.
    ClearRequests,
    /// `Del` on a worktree (#36): `git worktree remove`; `force` only after git refused and a second yes.
    RemoveWorktree {
        path: std::path::PathBuf,
        force: bool,
    },
    /// `U` with too little memory for the stack (#36): every app started anyway.
    LowMemory(super::low_memory::Asked),
    /// `Del` or `Enter` on a worktree an agent called lately (#36): the removal or switch asked for, anyway.
    AgentWorking(super::worktrees::Anyway),
    /// A removed worktree's database copy, left on its server (#36): dropped too - `y` only, never `Enter`.
    DropWorktreeCopy(std::path::PathBuf),
    /// `Enter` on a branch in the worktree list (#36): `git switch` here.
    SwitchBranch(lazyrunner_core::run::branches::Switch),
    /// `Enter` on a branch another worktree has checked out: lazyrunner switched to that worktree instead.
    GoToWorktree(std::path::PathBuf),
    /// `t` on a recurring job or `r` on a failed one (#120): the app's Hangfire dashboard asked to do it.
    Jobs(lazyrunner_core::run::jobs_dashboard::Kind, String),
    /// `f`, `s` or `p` in the lint view (#125): these projects linted with `--fix`, or their suppressions written.
    Lint(Vec<String>, lazyrunner_core::run::lint_baseline::How),
}

/// What a migration's yes begins with while another checkout's lazyrunner shares the database (#36).
const SHARED: &str = "Shared:";

/// While another checkout's lazyrunner uses the same database, a migration's yes names it, in amber.
fn shared(controller: &Controller, mut confirm: Confirm) -> Confirm {
    let of_ef_core = |key: &str| controller.context(key).is_some_and(|context| context.tool.is_none());
    let picked = confirm.jobs.iter().any(|(key, ..)| of_ef_core(key)); // the note is of the database picked
    if let Some(note) = controller.shared_database_note().filter(|_| picked) {
        confirm.lines.insert(1, format!("{SHARED} {note}"));
        if confirm.risk == Risk::Apply {
            confirm.risk = Risk::Revert;
        }
    }
    confirm
}

/// Whether a yes on `confirm` is never the default: `Enter` doesn't give it.
fn enter_says_no(confirm: &Confirm) -> bool {
    matches!(confirm.save_point, Some(SavePointYes::DropWorktreeCopy(_)))
}

/// What a yes risks: nothing much (applying), a revert through Down(), or a step that drops or deletes data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Risk {
    Apply,
    Revert,
    LosesData,
}

impl Risk {
    /// The box's border: as calm or as loud as what a yes does.
    fn border(self) -> C {
        match self {
            Self::Apply => C::Cyan,
            Self::Revert => C::Yellow,
            Self::LosesData => C::Red,
        }
    }
}

/// Whether one of `migrations`' steps drops or deletes data.
fn loses_data<'a>(context: &Context, mut migrations: impl Iterator<Item = &'a Migration>) -> bool {
    migrations.any(|migration| context.steps(&migration.id).iter().any(|step| step.destructive))
}

/// M.
pub fn open(ui: &mut Ui, controller: &mut Controller) {
    if controller.open_migrations() {
        let index = opening(contexts(controller));
        ui.overlay = Some(Overlay::Migrations { index, picking: None });
    }
}

/// Follow mode: the view on the context an agent's call is about - `wanted`, by its key or name, with the filter
/// dropped when it hides it; without one, where it already is, or where `M` opens it.
pub fn follow(ui: &mut Ui, controller: &Controller, wanted: Option<&str>) {
    let all = contexts(controller);
    let named = wanted.and_then(|wanted| {
        all.iter()
            .position(|context| context.key().eq_ignore_ascii_case(wanted) || context.name.eq_ignore_ascii_case(wanted))
    });
    let (index, picking) = match (named, &ui.overlay) {
        (Some(at), Some(Overlay::Migrations { index, picking })) if *index == at => (at, *picking),
        (Some(at), _) => (at, None),
        (None, Some(Overlay::Migrations { index, picking })) => (*index, *picking),
        (None, _) => (opening(all), None),
    };
    if named.is_some() && !shown(ui, controller).contains(&index) {
        ui.list_filter = list_filter::ListFilter::default();
    }
    ui.overlay = Some(Overlay::Migrations { index, picking });
}

/// The context the view opens on: the one with the newest pending migration, else the one with the newest migration
/// (their ids start with when they were made), else the first.
fn opening(contexts: &[Context]) -> usize {
    let pending = contexts.iter().any(|context| !context.pending().is_empty());
    let newest = |context: &Context| {
        let counted = context.items.iter().filter(|migration| !pending || migration.applied == Some(false));
        counted.map(|migration| migration.id.clone()).max()
    };
    let found = contexts.iter().enumerate().filter_map(|(at, context)| Some((newest(context)?, at)));
    found.max_by(|one, other| one.0.cmp(&other.0).then(other.1.cmp(&one.1))).map_or(0, |(_, at)| at)
}

fn contexts(controller: &Controller) -> &[Context] {
    controller.contexts.as_deref().unwrap_or_default()
}

/// A context's words for the filter: its name, its app's key and name.
fn words(controller: &Controller, context: &Context) -> String {
    let app = controller.app(&context.app).map_or("", |app| app.name.as_str());
    format!("{} {} {app}", context.name, context.app)
}

/// The contexts the filter lets through, by their place.
fn shown(ui: &Ui, controller: &Controller) -> Vec<usize> {
    let all = contexts(controller);
    (0..all.len()).filter(|&at| list_filter::passes(ui, Screen::Migrations, &words(controller, &all[at]))).collect()
}

/// `y`: the selected context as its row says it - its name, its app, how it stands.
fn copy_row(ui: &Ui, controller: &mut Controller, context: &Context) {
    let app = controller.app(&context.app).map_or(context.app.clone(), |app| app.name.clone());
    let stands = match (context.status, context.known()) {
        (Status::Ok, true) if context.pending().is_empty() => "up to date".to_string(),
        (Status::Ok, true) => format!("{} pending", context.pending().len()),
        _ => "not checked".to_string(),
    };
    let text = format!("{} · {app} · {stands}", context.name);
    super::copy::put(ui.clipboard, controller, &text, &format!("{}'s row", context.name));
}

/// j k choose, l / Enter its migrations, h back, r check the selected context, R find and check them all, u apply
/// pending, U apply pending everywhere, m migrate to the chosen migration, Esc / q / M back; false for a key it
/// doesn't use.
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str) -> bool {
    let all = contexts(controller).to_vec();
    let picking_one = matches!(ui.overlay, Some(Overlay::Migrations { picking: Some(_), .. }));
    if (!picking_one || list_filter::typing(ui)) && list_filter::key(ui, Screen::Migrations, name) {
        let shown = shown(ui, controller);
        if let Some(Overlay::Migrations { index, .. }) = &mut ui.overlay {
            *index = list_filter::kept(&shown, *index);
        }
        return true;
    }
    let shown = shown(ui, controller);
    let filtered = !list_filter::text(ui, Screen::Migrations).is_empty();
    let Some(Overlay::Migrations { index, picking }) = &mut ui.overlay else { return false };
    *index = (*index).min(all.len().saturating_sub(1));
    let selected = all.get(*index).cloned();
    let count = selected.as_ref().map_or(0, |context| context.items.len());
    let moved = super::keys::wrapped;
    let step = match name {
        "j" | "DownArrow" => Some(1),
        "k" | "UpArrow" => Some(-1),
        "Ctrl+D" | "PageDown" => Some(PAGE as isize),
        "Ctrl+U" | "PageUp" => Some(-(PAGE as isize)),
        "<" | "Home" => Some(isize::MIN / 2),
        ">" | "End" | "G" => Some(isize::MAX / 2),
        _ => None,
    };
    if let Some(by) = step {
        match picking {
            Some(at) => *at = moved(*at, by, count),
            None if filtered => *index = list_filter::step(&shown, *index, by),
            None => *index = moved(*index, by, all.len()),
        }
        return true;
    }
    match name {
        "Escape" if picking.is_some() => *picking = None,
        "Escape" | "q" | "M" => ui.overlay = None,
        "l" | "RightArrow" | "Enter" | "Tab" if picking.is_none() => {
            if count > 0 {
                *picking = Some(count - 1);
            } else {
                controller.add_log("No migrations to choose from yet - r checks again.", Hue::DarkGray);
            }
        }
        "h" | "LeftArrow" | "Tab" => *picking = None,
        "r" => {
            if let Some(context) = &selected {
                controller.list_migrations(Some(&context.key()));
            }
        }
        "R" => {
            *picking = None;
            controller.reload_migrations();
        }
        "+" => controller.set_migration_parallelism(controller.migration_parallelism() + 1),
        "-" => controller.set_migration_parallelism(controller.migration_parallelism().saturating_sub(1)),
        "u" => {
            let keys: Vec<String> = selected.iter().map(Context::key).collect();
            apply_pending(ui, controller, &keys);
        }
        "U" => {
            let keys: Vec<String> = all.iter().map(Context::key).collect();
            apply_pending(ui, controller, &keys);
        }
        "y" => {
            if let Some(context) = &selected {
                copy_row(ui, controller, context);
            }
        }
        "m" => match (selected, *picking) {
            (Some(context), Some(at)) => migrate_to(ui, controller, &context, at),
            _ => controller.add_log("Choose a migration first (l), then m.", Hue::DarkGray),
        },
        _ => return false,
    }
    true
}

/// Why a context can't be moved now, if it can't.
fn not_ready(context: &Context) -> Option<String> {
    if context.is_busy() {
        return Some(format!("{} is busy - wait a moment.", context.name));
    }
    if context.status != Status::Ok {
        return Some(format!("{} hasn't been checked - r checks it.", context.name));
    }
    (!context.known()).then(|| format!("{}'s migration history couldn't be read from the database.", context.name))
}

/// The y/n box, over the view (it comes back after it).
fn ask(ui: &mut Ui, controller: &Controller, confirm: Confirm) {
    ui.asked_to_move = confirm
        .jobs
        .iter()
        .filter_map(|(key, target, _)| {
            let context = controller.context(key).filter(|context| context.tool.is_some())?;
            Some((key.clone(), context.planned(target.as_deref())))
        })
        .collect();
    ui.behind = ui.overlay.take();
    ui.overlay = Some(Overlay::Confirm(Box::new(confirm)));
}

/// Where the pending migrations of these contexts go: the database picked, a command app's own, or - with both - each
/// to its own, which their lines then name.
fn databases(controller: &Controller, keys: &[String]) -> Option<String> {
    let mut named =
        keys.iter().filter_map(|key| controller.context(key)).map(|context| controller.database_of(context));
    let first = named.next()?;
    named.all(|other| other == first).then_some(first)
}

/// u / U: applies the pending migrations of these contexts, after a yes.
pub(super) fn apply_pending(ui: &mut Ui, controller: &mut Controller, keys: &[String]) {
    let database = databases(controller, keys);
    let to = database.clone().unwrap_or_else(|| "their databases".into());
    let mut lines = vec![format!("Apply the pending migrations to {to}?"), String::new()];
    let mut jobs = Vec::new();
    let mut why = None;
    let mut risk = Risk::Apply;
    for context in keys.iter().filter_map(|key| controller.context(key)) {
        if let Some(reason) = not_ready(context) {
            why.get_or_insert(reason);
            continue;
        }
        let pending = context.pending();
        if pending.is_empty() {
            continue;
        }
        if loses_data(context, pending.iter().copied()) {
            risk = Risk::LosesData;
        }
        let names: Vec<&str> = pending.iter().take(3).map(|migration| migration.name.as_str()).collect();
        let more = if pending.len() > 3 { ", …" } else { "" };
        let on = if database.is_none() { format!(" on {}", controller.database_of(context)) } else { String::new() };
        lines.push(format!("{}: {} pending{on} - {}{more}", context.name, pending.len(), names.join(", ")));
        let plural = if pending.len() == 1 { "" } else { "s" };
        jobs.push((context.key(), None, format!("applied {} pending migration{plural}", pending.len())));
    }
    if jobs.is_empty() {
        let nothing = "Nothing pending to apply.".to_string();
        let text = if keys.len() == 1 { why.unwrap_or(nothing) } else { nothing };
        controller.add_log(text, Hue::DarkGray);
        return;
    }
    ask(ui, controller, shared(controller, Confirm { lines, jobs, risk, save_point: None }));
}

/// m: moves a context to the chosen migration (`at`, oldest first) - forward applies up to it, back reverts the
/// newer ones through their Down() - after a yes.
fn migrate_to(ui: &mut Ui, controller: &mut Controller, context: &Context, at: usize) {
    if let Some(reason) = not_ready(context) {
        controller.add_log(reason, Hue::DarkGray);
        return;
    }
    let Some(migration) = context.items.get(at) else { return };
    let Some((back, moved)) = context.moves(at) else {
        controller.add_log(format!("{} is already at {}.", context.name, migration.name), Hue::DarkGray);
        return;
    };
    let db = controller.database_of(context);
    let forward = !back;
    let moving: Vec<&Migration> = moved.into_iter().map(|at| &context.items[at]).collect();
    let count = moving.len();
    let plural = if count == 1 { "" } else { "s" };
    let (name, to) = (&context.name, &migration.name);
    let mut lines = if forward {
        vec![format!("Apply {count} migration{plural} of {name} to {db}, up to {to}?")]
    } else {
        vec![
            format!("Revert {count} migration{plural} of {name} on {db}, back to {to}?"),
            context.tool.as_ref().map_or(DOWN_RUNS, |tool| migration_tools::going_back(tool.tool)).to_string(),
        ]
    };
    let risky: Vec<&str> = moving
        .iter()
        .filter(|migration| !forward && migrations_rail::loses_when_reverted(context, migration))
        .map(|migration| migration.name.as_str())
        .collect();
    if !risky.is_empty() {
        lines.push(format!("Likely to lose data: {}", risky.join(", ")));
    }
    lines.push(String::new());
    lines.extend(moving.iter().take(NAMED).map(|migration| migration.name.clone()));
    if count > NAMED {
        lines.push("…".into());
    }
    let what = if forward { format!("applied up to {to}") } else { format!("{REVERTED} {to}") };
    let risk = match forward {
        _ if !risky.is_empty() || loses_data(context, moving.iter().copied()) => Risk::LosesData,
        true => Risk::Apply,
        false => Risk::Revert,
    };
    let jobs = vec![(context.key(), Some(migration.id.clone()), what)];
    ask(ui, controller, shared(controller, Confirm { lines, jobs, risk, save_point: None }));
}

/// Whether a yes to moving a tool's context is still to what the box said: a check that ended while the box was open
/// may have found the database elsewhere, where the same target can mean going back.
fn still_as_asked(ui: &Ui, controller: &mut Controller, key: &str, target: Option<&str>) -> bool {
    let Some((_, asked)) = ui.asked_to_move.iter().find(|(asked, _)| asked == key) else { return true };
    let Some(context) = controller.context(key) else { return false };
    if context.planned(target) == *asked {
        return true;
    }
    let text = format!("{} has moved since you were asked, so nothing was run - look at it again", context.name);
    controller.add_log(text, Hue::Yellow);
    false
}

/// The y/n box: y / Enter does it, n / Esc doesn't.
pub fn confirm_key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let never_default = matches!(&ui.overlay, Some(Overlay::Confirm(confirm)) if enter_says_no(confirm));
    match name {
        "Enter" if never_default => ui.overlay = None,
        "y" | "Enter" => {
            if let Some(Overlay::Confirm(confirm)) = ui.overlay.take() {
                if let Some(yes) = confirm.save_point {
                    super::database_files::yes(ui, controller, yes);
                    return;
                }
                if confirm.jobs.iter().all(|(_, target, _)| target.is_none()) {
                    let keys = confirm.jobs.iter().map(|(key, ..)| key.clone()).collect();
                    ui.again = Some(super::repeat::Again::Migrations(keys));
                }
                for (key, target, what) in confirm.jobs {
                    if still_as_asked(ui, controller, &key, target.as_deref()) {
                        controller.migrate(&key, target, what);
                    }
                }
            }
        }
        "a" => {
            let Some(Overlay::Confirm(confirm)) = &ui.overlay else { return };
            let Some(SavePointYes::ForgetConnections { server, all, .. }) = &confirm.save_point else { return };
            if all.len() > 1 {
                let (server, all) = (server.clone(), all.clone());
                ui.overlay = None;
                super::database_files::forget(ui, controller, &server, &all);
            }
        }
        "n" | "Escape" | "q" => ui.overlay = None,
        _ => {}
    }
}

/// A click on a context selects it, on a migration chooses it; a double click on a migration is m.
pub fn click(ui: &mut Ui, controller: &mut Controller, target: Option<Target>, double: bool) -> bool {
    let Some(Overlay::Migrations { index, picking }) = &mut ui.overlay else { return false };
    match target {
        Some(Target::Item(at)) => (*index, *picking) = (at, None),
        Some(Target::Migration(at)) => {
            *picking = Some(at);
            if double {
                key(ui, controller, "m");
            }
        }
        _ => return false,
    }
    true
}

/// The wheel: over the contexts it chooses one, else it moves through the migrations (`back`: up).
pub fn wheel(ui: &mut Ui, controller: &mut Controller, target: Option<Target>, back: bool) {
    let Some(Overlay::Migrations { picking, .. }) = &mut ui.overlay else { return };
    if matches!(target, Some(Target::Item(_))) {
        *picking = None;
    } else if picking.is_none() {
        *picking = Some(0);
    }
    key(ui, controller, if back { "k" } else { "j" });
}

// ---------------------------------------------------------------- the view

pub fn rows(ui: &mut Ui, controller: &Controller, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    let all = contexts(controller);
    let spin = if ui.reduced_motion { "●".to_string() } else { spinner(ui).to_string() };
    let (now, nerd) = (ui.now, ui.nerd);
    let shaft = super::magi::screens::migrations::shaft(ui);
    let (since, still) = (ui.started, ui.reduced_motion);
    let Some(Overlay::Migrations { index, picking }) = &mut ui.overlay else { return Vec::new() };
    *index = (*index).min(all.len().saturating_sub(1));
    let (selected, picking) = (*index, *picking);
    let tool = all.get(selected).and_then(|context| context.tool.as_ref());
    let named = tool.map(|tool| tool.database.clone()).or_else(|| controller.db_label.clone());
    let look = Look { now, since, still, db: named.clone().unwrap_or_default(), nerd, spin: spin.clone(), shaft };
    // A context that reaches up to date (not just checked again) has a green band sweep across its row once.
    for context in all.iter().filter(|context| !matches!(context.status, Status::Loading | Status::Queued)) {
        ui.motion.reach(&swept_id(context), up_to_date(context), now);
    }
    let list_width = (width / 3).clamp(LIST_WIDTH.0, LIST_WIDTH.1).min(width.saturating_sub(20));
    let detail_width = width.saturating_sub(list_width + 2);
    let hint = if picking.is_some() {
        " j k choose · m migrate to it (forward or back) · u apply pending · y copy its row · h back · Esc back"
    } else {
        list_filter::hint(ui, Screen::Migrations).unwrap_or(
            " j k choose · l its migrations · r check it · R find and check all · u apply pending · U everywhere · + - \
             at once · / filter · y copy its row · Esc back",
        )
    };
    let mut keys = super::viewbar::keys(hint, width);
    keys.extend(list_filter::line(ui, Screen::Migrations));
    let height = rows.saturating_sub(2 + keys.len());
    let jobs = &controller.migration_jobs;
    let working = match jobs.first() {
        Some(job) => {
            let count = if jobs.len() > 1 { format!(" ×{}", jobs.len()) } else { String::new() };
            let took = format_duration(now.saturating_duration_since(job.started).as_secs_f64());
            format!("   {spin} {}{count} · {took}", job.doing())
        }
        None if !controller.migration_queue().is_empty() && controller.building.is_some() => {
            "   waiting for the build".into()
        }
        None => String::new(),
    };
    let db = named.unwrap_or_else(|| "n/a".into());
    let header = vec![
        seg("   database ", C::DarkGray),
        seg(db, C::Yellow),
        seg(working, C::Yellow),
        seg(format!("   {} at once (+ -)", controller.migration_parallelism()), C::DarkGray),
    ];
    let note = match tool {
        Some(tool) => format!(
            " {} runs in the app's folder with its env - the app's {} which database, not d",
            migration_tools::program(tool.tool),
            migration_tools::says_database(tool.tool)
        ),
        None => {
            " dotnet ef uses each app's last build (b rebuilds it) and its Development settings - the database d picks"
                .into()
        }
    };
    let mut out = vec![fit(header, width)];
    out.extend(keys);
    out.push(fit(vec![seg(note, C::DarkGray)], width));
    let several_apps = all.iter().any(|context| all.first().is_some_and(|first| first.app != context.app));
    let passing = shown(ui, controller);
    let list: Vec<Vec<Seg>> = all
        .iter()
        .enumerate()
        .filter(|(at, _)| passing.contains(at))
        .map(|(at, context)| {
            let (icon, summary, color) = summary(context, &look);
            let label = if several_apps {
                let app = controller.app(&context.app).map_or(context.app.as_str(), |app| app.name.as_str());
                format!("{} · {app}", context.name)
            } else {
                context.name.clone()
            };
            let room = list_width.saturating_sub(summary.chars().count() + 7).max(4);
            let name = pad(&cut(&label, room), room);
            let marker = if at == selected { " ▸" } else { "  " };
            let row =
                vec![seg(format!("{marker} {icon} "), color), seg(format!("{name} "), C::Gray), seg(summary, color)];
            let row = match (at == selected, picking) {
                (false, _) => row,
                (true, None) => focus_row(row, list_width),
                // While a migration is picked the list's row stays lit, dimmer.
                (true, Some(_)) => focus_row(row, list_width)
                    .into_iter()
                    .map(|part| match part.bg {
                        Some(C::FocusBack) => Seg { bg: Some(C::DarkGray), ..part },
                        _ => part,
                    })
                    .collect(),
            };
            let row = match ui.motion.sweep(&swept_id(context), now) {
                Some(through) => seg::sweep(row, through, list_width, C::Black, C::Green),
                None => row,
            };
            aim(row, Target::Item(at))
        })
        .collect();
    let detail = all
        .get(selected)
        .map_or_else(Vec::new, |context| details(controller, context, picking, detail_width, height, &look));
    for row in 0..height {
        let mut line = fit(list.get(row).cloned().unwrap_or_default(), list_width);
        line.push(seg("│ ", C::FocusBorder));
        line.extend(fit(detail.get(row).cloned().unwrap_or_default(), detail_width));
        out.push(line);
    }
    out.into_iter().map(|row| aim(row, Target::Box)).collect()
}

/// What a context's row is known by to its sweep.
fn swept_id(context: &Context) -> String {
    format!("migrations:{}:{}", context.app, context.name)
}

/// Whether a context has every migration applied.
fn up_to_date(context: &Context) -> bool {
    context.status == Status::Ok && context.known() && context.pending().is_empty()
}

fn cut(text: &str, cells: usize) -> String {
    if text.chars().count() > cells { format!("{}…", take_cells(text, cells.saturating_sub(1))) } else { text.into() }
}

/// What the list says about a context: its icon, its state, its colour.
fn summary(context: &Context, look: &Look) -> (String, String, C) {
    let (spin, nerd) = (look.spin.as_str(), look.nerd);
    let mark = |icon| icons::icon(nerd, icon).to_string();
    match context.status {
        Status::Idle => ("·".into(), "not checked".into(), C::DarkGray),
        Status::Queued => (mark(Icon::Queued), "queued".into(), C::DarkGray),
        Status::Loading => (spin.to_string(), "checking…".into(), C::Yellow),
        Status::Migrating => match migrations_rail::progress(context, look) {
            Some((travelled, total)) => (spin.to_string(), migrations_rail::bar(travelled, total), C::Yellow),
            None => (spin.to_string(), "migrating…".into(), C::Yellow),
        },
        Status::Error => (mark(Icon::Warn), "failed".into(), C::Red),
        Status::Ok if !context.known() => ("?".into(), "history unreadable".into(), C::Yellow),
        Status::Ok => match context.pending().len() {
            0 => (mark(Icon::Ok), "up to date".into(), C::Green),
            pending => (mark(Icon::Queued), format!("{pending} pending"), C::Yellow),
        },
    }
}

/// The selected context: its state, then its migrations, newest first (the chosen one highlighted).
fn details(
    controller: &Controller,
    context: &Context,
    picking: Option<usize>,
    width: usize,
    height: usize,
    look: &Look,
) -> Vec<Vec<Seg>> {
    let spin = &look.spin;
    let app = controller.app(&context.app).map_or(context.app.as_str(), |app| app.name.as_str());
    let project = context.project.file_name().map_or(String::new(), |name| name.to_string_lossy().into_owned());
    let mut lines = vec![vec![seg(context.name.clone(), C::White), seg(format!("   {app} · {project}"), C::DarkGray)]];
    let output = |lines: &mut Vec<Vec<Seg>>| {
        let shown = context.output.iter().skip(context.output.len().saturating_sub(TAIL));
        lines.extend(shown.map(|line| vec![seg(format!("  {line}"), C::DarkGray)]));
    };
    if context.is_busy() && context.items.is_empty() {
        let doing = match context.status {
            Status::Queued => "◌ queued".to_string(),
            Status::Migrating => format!("{spin} migrating…"),
            _ => format!("{spin} checking…"),
        };
        lines.push(vec![seg(doing, C::Yellow)]);
        output(&mut lines);
        return lines;
    }
    if !context.error.is_empty() {
        lines.push(vec![seg(format!("! {}", context.error), C::Red)]);
        if context.status == Status::Error {
            output(&mut lines);
            return lines;
        }
        lines.push(Vec::new());
    }
    if context.items.is_empty() {
        lines.push(vec![seg("No migrations.", C::DarkGray)]);
        return lines;
    }
    let applied = context.items.iter().filter(|migration| migration.applied == Some(true)).count();
    let pending = context.pending().len();
    let checked = context.checked().map_or(String::new(), |at| format!(" · checked {at} on {}", context.db));
    let color = if pending > 0 { C::Yellow } else { C::Green };
    lines.push(vec![seg(format!("{applied} applied · {pending} pending{checked}"), color)]);
    if !context.known() {
        let text = "The database's migration history couldn't be read - applied / pending is unknown.";
        lines.push(vec![seg(text, C::Yellow)]);
    }
    lines.extend(steps(context, picking, width));
    lines.push(Vec::new());
    let room = height.saturating_sub(lines.len()).max(1);
    lines.extend(migrations_rail::rail(context, picking, look, width, room));
    lines
}

/// The most steps of a migration listed.
const MOST_STEPS: usize = 6;

/// What the picked migration does - else the next pending one - from its file: its steps, a drop or delete red.
fn steps(context: &Context, picking: Option<usize>, width: usize) -> Vec<Vec<Seg>> {
    let pending = context.items.iter().position(|migration| migration.applied == Some(false));
    let Some(migration) = picking.or(pending).and_then(|at| context.items.get(at)) else { return Vec::new() };
    let steps = context.steps(&migration.id);
    if steps.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![Vec::new(), vec![seg(format!("What {} does", migration.name), C::DarkCyan)]];
    for step in steps.iter().take(MOST_STEPS) {
        let (mark, color) = if step.destructive { ("✗ ", C::Red) } else { ("· ", C::Gray) };
        lines.push(super::columns::fit(vec![seg(format!("{mark}{}", step.what), color)], width));
    }
    if steps.len() > MOST_STEPS {
        lines.push(vec![seg(format!("… {} more", steps.len() - MOST_STEPS), C::DarkGray)]);
    }
    if steps.iter().any(|step| step.destructive) {
        lines.push(vec![seg("it drops or deletes data: reverting it won't bring that back", C::Red)]);
    }
    lines
}

/// The y/n box, its border as loud as what a yes risks, its keys as keycaps.
pub fn confirm_rows(ui: &Ui, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(Overlay::Confirm(confirm)) = &ui.overlay else { return Vec::new() };
    let border = confirm.risk.border();
    let mut lines: Vec<Vec<Seg>> = confirm
        .lines
        .iter()
        .map(|line| {
            let warns = line.ends_with(CAN_DROP) || line.starts_with(SHARED);
            vec![seg(line.clone(), if warns { C::Yellow } else { C::White })]
        })
        .collect();
    let forward = !confirm.jobs.iter().any(|(_, _, what)| what.starts_with(REVERTED));
    let telegraph = match &confirm.save_point {
        Some(SavePointYes::Rewind(_)) => super::magi::screens::migrations::telegraph(ui, false),
        None if !confirm.jobs.is_empty() => super::magi::screens::migrations::telegraph(ui, forward),
        _ => None,
    };
    if let Some(telegraph) = telegraph {
        lines.extend([Vec::new(), telegraph]);
    }
    if let Some(SavePointYes::LowMemory(asked)) = &confirm.save_point {
        lines.push(Vec::new());
        lines.extend(super::low_memory::bar(ui, asked, CONFIRM_INNER.min(width.saturating_sub(8)).saturating_sub(2)));
    }
    let mut keys = keycaps("y", C::Black, border);
    let (yes, no) =
        if enter_says_no(confirm) { (" yes   ", " / Enter / Esc no") } else { (" / Enter yes   ", " / Esc no") };
    keys.push(seg(yes, C::DarkGray));
    keys.extend(keycaps("n", C::White, C::DarkGray));
    keys.push(seg(no, C::DarkGray));
    lines.extend([Vec::new(), keys]);
    boxed_in(border, &icons::titled(ui.nerd, Icon::Help, "Confirm"), lines, "", width, rows, CONFIRM_INNER)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn the_view_opens_on_the_newest_pending_migration_else_the_newest_one() {
        let context = |name: &str, items: &[(&str, bool)]| {
            let mut context = Context::new("api", name, PathBuf::new(), PathBuf::new());
            context.items = items
                .iter()
                .map(|(id, applied)| Migration { id: (*id).into(), name: (*id).into(), applied: Some(*applied) })
                .collect();
            context
        };
        let mut contexts = vec![
            context("Orders", &[("20250101000000_Init", true)]),
            context("Billing", &[("20250301000000_Init", true), ("20250401000000_Fees", false)]),
            context("Audit", &[("20250201000000_Init", false)]),
            context("Users", &[("20250901000000_Init", true)]),
        ];
        assert_eq!(opening(&contexts), 1, "the newest pending, not the newest one nor the first pending");
        for context in &mut contexts {
            context.items.iter_mut().for_each(|migration| migration.applied = Some(true));
        }
        assert_eq!(opening(&contexts), 3, "nothing pending: the newest");
        assert_eq!(opening(&[]), 0);
    }
}
