//! `n` in the worktree list (#36): a new worktree's form, sliding up from the box's bottom as the bookmark's name does:
//! its branch (a local or remote one, a new name, or `#123`: a pull request's, through `gh`; `Tab` completes from
//! the repo's branches), its folder (beside the main checkout, called after the branch, until another is typed), and
//! whether the changes of the checkout lazyrunner runs come along (on when there are some). A branch another worktree
//! has is offered two ways: `g` goes to that worktree, `b` makes `<branch>-2` from it. Below `diskFloorGb` it's
//! refused. Then the steps run as the startup checklist's rows - a spinner and the time while one runs, a tick or a
//! cross once it's done - and lazyrunner switches to it; a failed step says why on its row and `Esc` closes. `Del` on
//! a worktree asks first, and asks again before `--force` once git refuses. None of it moves with reduced motion.
//! While the apps use a database, a row says whether the new worktree shares it or gets a copy of its own (shares, until
//! `Space` says copy): the copy is made once the worktree is ([`super::worktree_db`]).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crossterm::event::KeyEvent;
use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::checks::Status;
use lazyrunner_core::run::database_files::size;
use lazyrunner_core::run::worktree_steps::{self, Creation, GH_NEEDED, Wanted, folder_problem};
use lazyrunner_core::run::worktrees::{self, Entry, below_floor, default_folder, pull_number};

use super::icons::{self, Icon};
use super::migrations::{Confirm, Risk, SavePointYes};
use super::motion::ease;
use super::overlays::{icon, status_color};
use super::seg::{Seg, ellipsis, on, pad, seg};
use super::theme::C;
use super::{Overlay, Ui};

/// The form slides up this long.
const SLIDE: Duration = Duration::from_millis(150);
/// The form's accent, and its labels' cells.
const ACCENT: C = C::Cyan;
const LABEL_CELLS: usize = 8;
/// A step's name's cells on its row, and its time's.
const STEP_CELLS: usize = 26;
const TOOK_CELLS: usize = 8;
/// The branches `Tab` lists under the field at most.
const NAMED_BRANCHES: usize = 4;
const EDITING_FOOTER: &str = "Tab completes · ↑ ↓ fields · Space toggles · Enter makes it · Esc back";
const OFFER_FOOTER: &str = "g goes to that worktree · b makes a branch of its own from it · Esc back";
const RUNNING_FOOTER: &str = "it carries on in the background · Esc hides it";
const FAILED_FOOTER: &str = "Esc closes";

/// The form's fields, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Branch,
    Folder,
    Bring,
    Database,
}

/// A branch another worktree has: its name, that worktree's folder and name (none: the one lazyrunner runs), and the
/// branch `b` makes from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub branch: String,
    pub there: Option<(PathBuf, String)>,
    pub free: String,
}

/// The form: what's typed, whether the folder was typed (else it follows the branch), the changes toggle (none: as
/// there are changes), whether it gets a copy of the database, the field typed in, `Tab`'s completion (what was typed,
/// the next match), the same-branch offer, why it can't go ahead, when it opened, and the creation it started.
#[derive(Clone, Debug)]
pub struct Form {
    pub branch: String,
    pub folder: String,
    folder_typed: bool,
    pub bring: Option<bool>,
    pub copy_database: bool,
    pub field: Field,
    completion: Option<(String, usize)>,
    pub offer: Option<Offer>,
    pub error: Option<String>,
    pub opened: Instant,
    pub creating: Option<u64>,
}

impl Form {
    fn new(now: Instant) -> Self {
        Self {
            branch: String::new(),
            folder: String::new(),
            folder_typed: false,
            bring: None,
            copy_database: false,
            field: Field::Branch,
            completion: None,
            offer: None,
            error: None,
            opened: now,
            creating: None,
        }
    }

    /// Whether its keys are its own: while it's filled in or offers a branch's two ways.
    pub fn typing(&self) -> bool {
        self.creating.is_none()
    }
}

/// Whether the new worktree's form has the keys.
pub fn typing(ui: &Ui) -> bool {
    form(ui).is_some_and(Form::typing)
}

fn form(ui: &Ui) -> Option<&Form> {
    match &ui.overlay {
        Some(Overlay::Worktrees { form: Some(form), .. }) => Some(form),
        _ => None,
    }
}

fn form_mut(ui: &mut Ui) -> Option<&mut Form> {
    match &mut ui.overlay {
        Some(Overlay::Worktrees { form: Some(form), .. }) => Some(form),
        _ => None,
    }
}

/// `n`: the form opens.
pub fn open(ui: &mut Ui) {
    let now = ui.now;
    if let Some(Overlay::Worktrees { form, .. }) = &mut ui.overlay {
        *form = Some(Box::new(Form::new(now)));
    }
}

/// `n` on a branch (the Branches tab): the form with that branch - itself, not a new one - and its folder as typing it
/// would make it.
pub fn open_for(ui: &mut Ui, controller: &Controller, branch: &str) {
    open(ui);
    let folder = default_folder(&main_checkout(controller), branch);
    if let Some(form) = form_mut(ui) {
        (form.branch, form.folder) = (branch.to_string(), folder);
    }
}

/// The tracked files the checkout lazyrunner runs changed, once read.
fn changed(controller: &Controller) -> Option<usize> {
    controller.worktrees.entry(&controller.root)?.details?.dirty
}

/// Whether the changes come along: as toggled, else when there are some.
fn bringing(form: &Form, controller: &Controller) -> bool {
    form.bring.unwrap_or_else(|| changed(controller).is_some_and(|count| count > 0))
}

/// The main checkout: the first worktree git lists, else the one lazyrunner runs.
fn main_checkout(controller: &Controller) -> PathBuf {
    controller.worktrees.main().map_or_else(|| controller.root.clone(), |main| main.path.clone())
}

/// The local branch the typed branch checks out.
fn local_branch<'a>(controller: &Controller, typed: &'a str) -> &'a str {
    match &controller.worktrees.branches {
        Some(branches) => branches.local_name(typed),
        None => typed,
    }
}

/// The worktree that has the typed branch checked out.
pub fn checked_out<'a>(controller: &'a Controller, typed: &str) -> Option<&'a Entry> {
    let typed = typed.trim();
    if typed.is_empty() || pull_number(typed).is_some() {
        return None;
    }
    controller.worktrees.checked_out(local_branch(controller, typed))
}

/// The branch the form's typed one is checked out in, while the form is filled in: its row says so.
pub fn conflict(ui: &Ui, controller: &Controller) -> Option<String> {
    let form = form(ui).filter(|form| form.creating.is_none())?;
    checked_out(controller, &form.branch).map(|entry| entry.worktree.name())
}

/// The form's keys; true when it had one.
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) -> bool {
    let Some(form) = form(ui) else { return false };
    if form.creating.is_some() {
        if name == "Escape" {
            close(ui);
        }
        return true;
    }
    if form.offer.is_some() {
        offer_key(ui, controller, name);
        return true;
    }
    edit_key(ui, controller, name, key);
    true
}

fn close(ui: &mut Ui) {
    if let Some(Overlay::Worktrees { form, .. }) = &mut ui.overlay {
        *form = None;
    }
}

fn edit_key(ui: &mut Ui, controller: &mut Controller, name: &str, key: &KeyEvent) {
    match name {
        "Escape" => return close(ui),
        "Enter" => return submit(ui, controller),
        _ => {}
    }
    let main = main_checkout(controller);
    let branches = controller.worktrees.branches.clone().unwrap_or_default();
    let changes = changed(controller).is_some_and(|count| count > 0);
    let database = has_database(controller);
    let Some(form) = form_mut(ui) else { return };
    match (name, form.field) {
        ("Tab", Field::Branch) if !branches.completing(&completion_base(form)).is_empty() => {
            complete(form, &branches.completing(&completion_base(form)));
        }
        ("Tab" | "DownArrow", _) => form.field = step(form.field, true, database),
        ("Shift+Tab" | "UpArrow", _) => form.field = step(form.field, false, database),
        ("Space", Field::Bring) => form.bring = Some(!form.bring.unwrap_or(changes)),
        ("Space", Field::Database) => form.copy_database = !form.copy_database,
        ("Backspace", Field::Branch) => {
            form.branch.pop();
        }
        ("Backspace", Field::Folder) => {
            form.folder.pop();
            form.folder_typed = true;
        }
        (_, Field::Branch) => form.branch.extend(super::keys::typed(key)),
        (_, Field::Folder) => {
            if let Some(c) = super::keys::typed(key) {
                form.folder.push(c);
                form.folder_typed = true;
            }
        }
        _ => {}
    }
    if name != "Tab" {
        form.completion = None;
    }
    if !form.folder_typed {
        form.folder = default_folder(&main, &form.branch);
    }
    form.error = None;
}

/// What `Tab` completes from: what was typed before it began.
fn completion_base(form: &Form) -> String {
    form.completion.as_ref().map_or_else(|| form.branch.clone(), |(typed, _)| typed.clone())
}

/// `Tab`: the next branch that starts with what was typed, round and round.
fn complete(form: &mut Form, matches: &[String]) {
    if matches.is_empty() {
        return;
    }
    let (typed, next) = form.completion.take().unwrap_or_else(|| (form.branch.clone(), 0));
    form.branch = matches[next % matches.len()].clone();
    form.completion = Some((typed, next + 1));
}

/// The field `Tab` (`forward`) or `Shift+Tab` goes to, round and round; the database's only while there's one.
fn step(field: Field, forward: bool, database: bool) -> Field {
    let last = if database { Field::Database } else { Field::Bring };
    match (field, forward) {
        (Field::Branch, true) | (Field::Bring, false) => Field::Folder,
        (Field::Folder, true) | (Field::Database, false) => Field::Bring,
        (Field::Bring, true) if database => Field::Database,
        (Field::Folder, false) | (Field::Bring | Field::Database, true) => Field::Branch,
        (Field::Branch, false) => last,
    }
}

/// Whether the apps use a database a new worktree could share or copy.
fn has_database(controller: &Controller) -> bool {
    !controller.used_databases().is_empty()
}

/// `Enter`: what's typed is checked - a branch, `gh` for a pull request's, a branch no other worktree has (else the
/// offer), a free folder, room on the volume - and the worktree is made.
fn submit(ui: &mut Ui, controller: &mut Controller) {
    let Some(form) = form(ui).cloned() else { return };
    let branch = form.branch.trim().to_string();
    let folder = form.folder.trim().to_string();
    let wanted = match pull_number(&branch) {
        Some(number) => Wanted::Pull(number),
        None => Wanted::Typed(branch.clone()),
    };
    let problem = match &wanted {
        _ if branch.is_empty() => Some("Type a branch: a local or remote one, a new name, or #123".to_string()),
        Wanted::Pull(_) if !worktree_steps::has_gh() => Some(GH_NEEDED.to_string()),
        _ if folder.is_empty() => Some("Type the folder it goes in".to_string()),
        _ => None,
    };
    if let Some(problem) = problem {
        return said(ui, problem);
    }
    if let Some(entry) = checked_out(controller, &branch) {
        let local = local_branch(controller, &branch).to_string();
        let free = controller.worktrees.branches.clone().unwrap_or_default().free(&local);
        let there = (!worktrees::same_path(&entry.worktree.path, &controller.root))
            .then(|| (entry.worktree.path.clone(), entry.worktree.name()));
        if let Some(form) = form_mut(ui) {
            form.offer = Some(Offer { branch: local, there, free });
        }
        return;
    }
    start(ui, controller, wanted, &folder);
}

/// The worktree made, once there's a free folder and room on the volume for it.
fn start(ui: &mut Ui, controller: &mut Controller, wanted: Wanted, folder: &str) {
    let floor = controller.disk_floor();
    let problem = match folder_problem(Path::new(folder)) {
        Some(problem) => Some(problem),
        None if below_floor(controller.worktrees.free, floor) => Some(format!(
            "Only {} free on this volume - below diskFloorGb ({}): no new worktree",
            size(controller.worktrees.free.unwrap_or_default()),
            size(floor)
        )),
        None => None,
    };
    if let Some(problem) = problem {
        return said(ui, problem);
    }
    let Some(form) = form(ui) else { return };
    let bring = bringing(form, controller);
    let job = controller.create_worktree(wanted, PathBuf::from(folder), bring);
    if let Some(form) = form_mut(ui) {
        (form.creating, form.offer, form.error) = (Some(job), None, None);
    }
}

fn said(ui: &mut Ui, problem: String) {
    if let Some(form) = form_mut(ui) {
        (form.error, form.offer) = (Some(problem), None);
    }
}

/// The same-branch offer's keys: `g` goes to that worktree, `b` makes a branch of its own from it.
fn offer_key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let main = main_checkout(controller);
    let Some(form) = form(ui).cloned() else { return };
    let Some(offer) = form.offer.clone() else { return };
    match name {
        "g" => {
            if let Some((path, _)) = offer.there {
                ui.switch_root = Some(path);
                ui.overlay = None;
            }
        }
        "b" => {
            let folder = if form.folder_typed { form.folder.clone() } else { default_folder(&main, &offer.free) };
            if let Some(form) = form_mut(ui) {
                (form.branch, form.folder) = (offer.free.clone(), folder.clone());
            }
            start(ui, controller, Wanted::From { name: offer.free, start: offer.branch }, &folder);
        }
        "Escape" => {
            if let Some(form) = form_mut(ui) {
                form.offer = None;
            }
        }
        _ => {}
    }
}

/// `Del` on a worktree: a y/n box - not on the one lazyrunner runs, the main checkout, a locked one, or one whose
/// folder is gone.
pub fn ask_remove(ui: &mut Ui, controller: &mut Controller, entry: &Entry) {
    let worktree = &entry.worktree;
    let name = worktree.name();
    let main = controller.worktrees.main().is_some_and(|main| worktrees::same_path(&main.path, &worktree.path));
    let refused = match () {
        _ if worktrees::same_path(&worktree.path, &controller.root) => {
            Some(format!("lazyrunner runs {name} - switch to another worktree to remove it"))
        }
        _ if main => Some(format!("{name} is the main checkout - it isn't removed from here")),
        _ if worktree.locked => Some(format!("{name} is locked - git worktree unlock it first")),
        _ if worktree.prunable => Some(format!("{name}'s folder is gone - git worktree prune forgets it")),
        _ => None,
    };
    if let Some(refused) = refused {
        return controller.add_log(refused, Hue::Yellow);
    }
    let branch = worktree.branch.as_deref().map_or_else(String::new, |branch| format!(", on {branch}"));
    let mut lines = vec![
        format!("Remove the worktree {name}?"),
        format!("It's {}{branch}.", worktree.path.display()),
        "git worktree remove deletes its folder - build output and packages too; its branch stays.".into(),
    ];
    if let Some(count) = entry.details.and_then(|details| details.dirty).filter(|count| *count > 0) {
        lines.push(format!("It has {count} changed files: git refuses, then --force is asked for."));
    }
    let yes = SavePointYes::RemoveWorktree { path: worktree.path.clone(), force: false };
    confirm(ui, Confirm { lines, jobs: Vec::new(), risk: Risk::Revert, save_point: Some(yes) });
}

fn confirm(ui: &mut Ui, confirm: Confirm) {
    if ui.overlay.is_some() {
        ui.behind = ui.overlay.take();
    }
    ui.overlay = Some(Overlay::Confirm(Box::new(confirm)));
}

/// Each tick: a removal git refused asks for `--force` with git's reason (a second yes); a worktree made is switched to.
pub fn tick(ui: &mut Ui, controller: &mut Controller) {
    if let Some((path, why)) = controller.worktree_refusal.take() {
        let name = path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into());
        let lines = vec![
            format!("git won't remove {name}:"),
            why,
            "--force removes it with its changes and untracked files - they can't be brought back.".into(),
        ];
        let yes = SavePointYes::RemoveWorktree { path, force: true };
        confirm(ui, Confirm { lines, jobs: Vec::new(), risk: Risk::LosesData, save_point: Some(yes) });
    }
    let Some(creation) = controller.new_worktree.as_mut().filter(|creation| creation.made() && !creation.switched)
    else {
        return;
    };
    creation.switched = true;
    let (job, folder) = (creation.job, creation.folder.clone());
    ui.switch_root = Some(folder.clone());
    if form(ui).is_some_and(|form| form.creating == Some(job) && form.copy_database) {
        copy_for_new(controller, &folder);
    }
    if matches!(ui.overlay, Some(Overlay::Worktrees { .. })) {
        ui.overlay = None;
    }
}

/// The new worktree made with "copy" picked: its own copy of the database, made in the background.
fn copy_for_new(controller: &mut Controller, folder: &Path) {
    if let Err(why) = controller.copy_database_for(folder) {
        controller.add_log(format!("No copy of the database for the new worktree: {why}"), Hue::Yellow);
    }
}

/// Whether it moves: the form sliding up, a step's spinner and time.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    let Some(form) = form(ui).filter(|_| ui.motion.enabled && !ui.reduced_motion) else { return false };
    ui.now.saturating_duration_since(form.opened) < SLIDE
        || creation(form, controller).is_some_and(|c| c.ended.is_none())
}

fn creation<'a>(form: &Form, controller: &'a Controller) -> Option<&'a Creation> {
    controller.new_worktree.as_ref().filter(|creation| Some(creation.job) == form.creating)
}

/// The form's footer.
pub fn footer(ui: &Ui, controller: &Controller) -> Option<&'static str> {
    let form = form(ui)?;
    Some(match creation(form, controller) {
        Some(creation) if creation.ended.is_some() && !creation.made() => FAILED_FOOTER,
        Some(_) => RUNNING_FOOTER,
        None if form.offer.is_some() => OFFER_FOOTER,
        None => EDITING_FOOTER,
    })
}

/// The form under the list, `inner` wide: its fields, the offer, or the steps' rows. It slides up from the box's
/// bottom edge.
pub fn rows(ui: &Ui, controller: &Controller, inner: usize) -> Vec<Vec<Seg>> {
    let Some(form) = form(ui) else { return Vec::new() };
    let mut panel = vec![vec![seg(format!(" {}", "┄".repeat(inner.saturating_sub(2))), C::DarkGray)]];
    panel.extend(match (creation(form, controller), &form.offer) {
        (Some(creation), _) => steps(ui, creation, inner),
        (None, Some(offer)) => offer_rows(ui, offer),
        (None, None) => fields(ui, controller, form, inner),
    });
    let moving = ui.motion.enabled && !ui.reduced_motion;
    let through = ui.now.saturating_duration_since(form.opened).as_secs_f64() / SLIDE.as_secs_f64();
    let count = panel.len();
    let shown = if moving { ((ease(through) * count as f64).ceil() as usize).min(count) } else { count };
    let mut rows: Vec<Vec<Seg>> = (shown..count).map(|_| Vec::new()).collect();
    rows.extend(panel.into_iter().take(shown));
    rows
}

/// A field's row: its label, and its text - lit while it's typed in.
fn field_row(ui: &Ui, (label, text): (&str, &str), focused: bool, inner: usize) -> Vec<Seg> {
    let label = pad(label, LABEL_CELLS);
    if focused {
        let typed = format!(" {label}{text}{}", ui.cursor());
        return vec![seg("  ", C::Gray), on(pad(&typed, inner.saturating_sub(3)), C::Black, ACCENT)];
    }
    vec![seg(format!("   {label}"), C::DarkGray), seg(text.to_string(), C::White)]
}

/// The fields, then a line: why it can't go ahead, where the branch is checked out, what `Tab` completes to, or
/// whether it's a pull request's.
fn fields(ui: &Ui, controller: &Controller, form: &Form, inner: usize) -> Vec<Vec<Seg>> {
    let mut rows = vec![
        vec![on(format!(" {} new worktree ", icons::icon(ui.nerd, Icon::Worktree)), C::Black, ACCENT)],
        field_row(ui, ("branch", &form.branch), form.field == Field::Branch, inner),
        field_row(ui, ("folder", &form.folder), form.field == Field::Folder, inner),
    ];
    let bring = bringing(form, controller);
    let count = match changed(controller) {
        Some(count) => format!(" · {count} modified {}", if count == 1 { "file" } else { "files" }),
        None => " · …".into(),
    };
    let toggle = format!("{} bring my local changes{count}", if bring { "[x]" } else { "[ ]" });
    rows.push(field_row(ui, ("", &toggle), form.field == Field::Bring, inner));
    if has_database(controller) {
        rows.push(field_row(ui, ("", &database_choice(form)), form.field == Field::Database, inner));
    }
    rows.push(hint(controller, form, inner));
    rows
}

/// The database row's choice: main's shared, or a copy of its own.
fn database_choice(form: &Form) -> String {
    let (share, copy) = if form.copy_database { ("( )", "(•)") } else { ("(•)", "( )") };
    format!("database: {share} share main's   {copy} copy")
}

fn hint(controller: &Controller, form: &Form, inner: usize) -> Vec<Seg> {
    let room = inner.saturating_sub(3);
    if let Some(error) = &form.error {
        return vec![seg(format!("   ✗ {}", ellipsis(error, room)), C::Red)];
    }
    let branch = form.branch.trim();
    if let Some(entry) = checked_out(controller, branch) {
        let said = format!(
            "   ! {} is checked out in {} - Enter offers the ways round it",
            local_branch(controller, branch),
            entry.worktree.name()
        );
        return vec![seg(ellipsis(&said, inner), C::Yellow)];
    }
    if let Some(number) = pull_number(branch) {
        return vec![seg(
            format!("   pull request #{number}: its branch is found through gh and fetched"),
            C::DarkGray,
        )];
    }
    let branches = controller.worktrees.branches.clone().unwrap_or_default();
    let matches = branches.completing(&completion_base(form));
    if branch.is_empty() || matches.is_empty() {
        let new = if branch.is_empty() { String::new() } else { format!(" - {branch} is new, from HEAD") };
        return vec![seg(format!("   a branch, origin/<branch>, a new name or #123{new}"), C::DarkGray)];
    }
    let more = matches.len().saturating_sub(NAMED_BRANCHES);
    let more = if more > 0 { format!(" +{more}") } else { String::new() };
    let named: Vec<&str> = matches.iter().take(NAMED_BRANCHES).map(String::as_str).collect();
    vec![seg(ellipsis(&format!("   Tab: {}{more}", named.join(" · ")), inner), C::DarkGray)]
}

/// The same-branch offer: where the branch is checked out, and the two ways round it.
fn offer_rows(ui: &Ui, offer: &Offer) -> Vec<Vec<Seg>> {
    let icon = icons::icon(ui.nerd, Icon::Branch);
    let where_ = offer.there.as_ref().map_or_else(
        || "the worktree lazyrunner runs".to_string(),
        |(path, name)| format!("{name} ({})", path.display()),
    );
    let mut go = super::seg::keycaps("g", C::Black, ACCENT);
    go.push(seg(" go to that worktree    ", C::Gray));
    if offer.there.is_none() {
        go = vec![seg("   (it's this one)    ", C::DarkGray)];
    } else {
        go.insert(0, seg("   ", C::Gray));
    }
    go.extend(super::seg::keycaps("b", C::Black, ACCENT));
    go.push(seg(format!(" new branch {} from it", offer.free), C::Gray));
    vec![
        vec![seg(format!(" {icon} {} is checked out in {where_}", offer.branch), C::Yellow)],
        vec![seg("   git checks a branch out in one worktree only", C::DarkGray)],
        go,
    ]
}

/// The steps as the startup checklist's rows: a mark - a spinner while it runs - its name, what it did or why it
/// failed, and how long it took.
fn steps(ui: &Ui, creation: &Creation, inner: usize) -> Vec<Vec<Seg>> {
    let spin = (!ui.reduced_motion).then(|| super::columns::spinner(ui));
    let head = format!(" {} NEW WORKTREE ", icons::icon(ui.nerd, Icon::Worktree));
    let mut rows = vec![vec![on(head, C::Black, ACCENT), seg(format!(" {}", creation.folder.display()), C::White)]];
    for row in &creation.rows {
        let took = row.took.or_else(|| {
            row.started.filter(|_| row.status == Status::Running).map(|at| ui.now.saturating_duration_since(at))
        });
        let took = took.map_or_else(String::new, |took| format!("{:.1} s", took.as_secs_f64()));
        let mark = format!(" {} ", icon(row.status, spin, ui.nerd));
        let name_color = if row.status == Status::Skip { C::DarkGray } else { C::White };
        let detail_color = match row.status {
            Status::Ok => C::Gray,
            Status::Skip | Status::Pending => C::DarkGray,
            other => status_color(other),
        };
        let room = inner.saturating_sub(STEP_CELLS + TOOK_CELLS + 4);
        rows.push(vec![
            seg(" ", C::Gray),
            seg(mark, status_color(row.status)),
            seg(pad(&ellipsis(&row.what, STEP_CELLS), STEP_CELLS), name_color),
            seg(pad(&ellipsis(&row.detail, room), room), detail_color),
            seg(format!("{took:>TOOK_CELLS$}"), C::DarkGray),
        ]);
    }
    if creation.ended == Some(true) && creation.failed() {
        let kept = format!("   the worktree stays in {} - Del removes it", creation.folder.display());
        rows.push(vec![seg(ellipsis(&kept, inner), C::Yellow)]);
    }
    rows
}
