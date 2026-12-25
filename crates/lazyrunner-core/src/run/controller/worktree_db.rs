//! A worktree's database in the controller (#36, 1.159.0, [`crate::run::worktree_db`]). Which databases this
//! checkout's apps use is worked out from the active connection strings (a copy's name for those it covers) and put
//! in the registry with a hash of the checkout's migrations; the other lazyrunners of the project on one of them
//! share it. A copy for a worktree runs as the database screen's copy does - a `COPY_ONLY` backup restored as a new
//! database with its files moved - after a check that the server's data volume has room for it above
//! `diskFloorGb`; the worktree's own state keeps it. Its apps then get it through `ConnectionStrings__X` variables,
//! after the slot's and before the start sheet's overrides, as they get the profile's `worktreeEnv`.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::UnboundedSender;

use super::Controller;
use super::database_jobs;
use super::save_points::MASTER;
use crate::output::Hue;
use crate::profile::AppKind;
use crate::run::database_files::{self as files, Chore, Done, News};
use crate::run::instances::InstanceDatabase;
use crate::run::sql::{self, Sql};
use crate::run::tools::ServerCommand;
use crate::run::worktree_db::{self as db, Record, UsedDatabase};
use crate::run::{Event, migrations, secrets, sqlpackage, tools, worktrees};

/// What the main checkout can't have: a copy of the database the others share.
const MAIN_HAS_NO_COPY: &str = "the main checkout's database is the one the worktrees share - nothing to copy for it";
/// What the sharing calls the main checkout.
pub const MAIN: &str = "main";
/// A copy's progress said in the log at each of these shares.
const QUARTERS: f64 = 4.0;

/// This checkout's databases as the registry has them, and the copies the worktree list shows.
#[derive(Default)]
pub struct WorktreeDb {
    /// The databases this checkout's apps use, and a hash of its migrations.
    pub ids: Vec<InstanceDatabase>,
    pub fingerprint: Option<String>,
    fingerprint_due: bool,
    copying: Option<Copying>,
    dropping: Option<(u64, PathBuf)>,
    /// The worktrees' copies by their path ([`worktrees::normal`]), read now and then while the list shows.
    records: HashMap<String, Record>,
    records_at: Option<Instant>,
    /// A removed worktree's copy, left on its server: the list offers to drop it.
    pub left: Option<(PathBuf, Record)>,
    said_quarter: u8,
}

/// A copy for a worktree under way: its job, the worktree's checkout, and what its record will say.
#[derive(Clone, Debug)]
struct Copying {
    job: u64,
    root: PathBuf,
    record: Record,
}

/// Another checkout of the project on a database this one uses: where, what the sharing calls it (`main`, or its
/// folder's name), the database, and whether their migrations differ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sharer {
    pub root: PathBuf,
    pub name: String,
    pub database: String,
    pub migrations_differ: bool,
}

fn say(events: &UnboundedSender<Event>, job: u64, news: News) {
    let _ = events.send(Event::DatabaseFiles { job, news });
}

fn folder_name(root: &Path) -> String {
    root.file_name().map_or_else(|| root.display().to_string(), |name| name.to_string_lossy().into_owned())
}

/// Whether two hashes of migrations say they differ: both known, and not the same.
fn differ(mine: Option<&str>, theirs: Option<&str>) -> bool {
    matches!((mine, theirs), (Some(mine), Some(theirs)) if mine != theirs)
}

/// Whether the server keeps room for a copy of `database` above `floor` (a server on this machine; elsewhere its
/// disk can't be seen from here).
fn room_on_server(
    sql: &dyn Sql,
    connection: &str,
    database: &str,
    (known, floor, local): (Option<u64>, u64, bool),
) -> Result<(), String> {
    if !local {
        return Ok(());
    }
    let (data, _) = database_jobs::data_folders(sql, connection)?;
    let measured = || {
        let rows = sql::query(sql, connection, Some(MASTER), files::SIZES_SQL, 2).ok()?;
        let sizes = files::read_sizes(&rows);
        sizes.into_iter().find(|(name, _)| name.eq_ignore_ascii_case(database)).and_then(|(_, bytes)| bytes)
    };
    db::room(worktrees::free_space(Path::new(&data)), known.or_else(measured), floor)
}

impl Controller {
    /// The own state folder of the worktree in `root`: this checkout's, or a linked one's; none for the main one.
    fn copy_dir(&self, root: &Path) -> Option<PathBuf> {
        if worktrees::same_path(root, &self.root) {
            return self.in_linked_worktree().then(|| self.own_dir.clone());
        }
        (!self.is_main_checkout(root)).then(|| worktrees::linked_state_folder(&self.state_dir, root))
    }

    /// Whether `root` is the project's main checkout.
    pub(super) fn is_main_checkout(&self, root: &Path) -> bool {
        match self.worktrees.main() {
            Some(main) => worktrees::same_path(&main.path, root),
            None => tools::git_dir(root).is_some_and(|dir| !worktrees::linked(&dir)),
        }
    }

    /// What the sharing calls the checkout in `root`: `main`, or its folder's name.
    pub fn worktree_name(&self, root: &Path) -> String {
        if self.is_main_checkout(root) { MAIN.to_string() } else { folder_name(root) }
    }

    /// This worktree's copy, whether its apps use it now or not.
    pub fn database_copy(&self) -> Option<Record> {
        self.copy_dir(&self.root).and_then(|dir| Record::load(&dir))
    }

    /// The copy the worktree in `root` has, as last read for the list.
    pub fn copy_at(&self, root: &Path) -> Option<&Record> {
        self.worktree_db.records.get(&worktrees::normal(root))
    }

    /// Reads the worktrees' copies again when the last read is `every` old.
    pub fn read_copies(&mut self, every: Duration) {
        let now = (self.now)();
        if self.worktree_db.records_at.is_some_and(|at| now.saturating_duration_since(at) < every) {
            return;
        }
        self.worktree_db.records_at = Some(now);
        let roots: Vec<PathBuf> =
            self.worktrees.entries.iter().flatten().map(|entry| entry.worktree.path.clone()).collect();
        self.worktree_db.records = roots
            .iter()
            .filter_map(|root| Some((worktrees::normal(root), Record::load(&self.copy_dir(root)?)?)))
            .collect();
    }

    /// The databases this checkout's apps use: the active connection strings', the copy's name for those it covers.
    pub fn used_databases(&self) -> Vec<UsedDatabase> {
        let text = self.secrets_text().unwrap_or_default();
        let record = self.database_copy();
        secrets::connections(&text)
            .into_iter()
            .filter(|entry| entry.active)
            .map(|entry| {
                let copied = record.as_ref().filter(|record| record.covers(&entry.key));
                let database = copied.map_or(entry.database, |record| record.copy.clone());
                UsedDatabase { key: entry.key, server: entry.server, database, copy: copied.is_some() }
            })
            .collect()
    }

    /// The databases the apps use read again, as the registry tells them apart, and the migrations' hash when it's
    /// due; the registry told when they changed.
    pub(super) fn refresh_databases(&mut self) {
        let mut ids: Vec<InstanceDatabase> = Vec::new();
        for used in self.used_databases() {
            let id = db::identity(&used.server, &used.database);
            if !ids.iter().any(|kept| kept.same(&id)) {
                ids.push(id);
            }
        }
        self.worktree_db.ids = ids;
        if std::mem::take(&mut self.worktree_db.fingerprint_due) {
            self.worktree_db.fingerprint = db::fingerprint(&self.migration_ids());
        }
        self.publish_databases();
    }

    /// The branch, the database or the checkout changed: the migrations' hash is worked out again on the next read.
    pub(super) fn migrations_hash_due(&mut self) {
        self.worktree_db.fingerprint_due = true;
    }

    /// The migrations this checkout has as files, in the projects that have them.
    fn migration_ids(&self) -> Vec<String> {
        let projects: Vec<PathBuf> = match &self.contexts {
            Some(contexts) => {
                let of_ef_core = contexts.iter().filter(|context| context.tool.is_none());
                of_ef_core.map(|context| context.project.clone()).collect()
            }
            None => self
                .apps
                .iter()
                .flat_map(|app| match (&app.kind, &app.migrations) {
                    (AppKind::Dotnet { .. }, Some(_)) => {
                        self.ef_projects(&app.key).map(|(project, _)| project).into_iter().collect()
                    }
                    (AppKind::Dotnet { project, .. }, None) => {
                        migrations::discover(&self.root.join(project)).into_iter().map(|(project, _)| project).collect()
                    }
                    _ => Vec::new(),
                })
                .collect(),
        };
        projects.iter().flat_map(|project| migrations::migration_ids(project)).collect()
    }

    /// The other lazyrunners of the project on a database this checkout's apps use.
    pub fn sharing(&self) -> Vec<Sharer> {
        self.sharing_of(&self.root)
    }

    /// The checkouts of the project open on a database the one in `root` uses (this one's, or another lazyrunner's
    /// as the registry has them): none when no lazyrunner runs it.
    pub fn sharing_of(&self, root: &Path) -> Vec<Sharer> {
        let mut users: Vec<(PathBuf, &[InstanceDatabase], Option<&str>)> =
            vec![(self.root.clone(), &self.worktree_db.ids, self.worktree_db.fingerprint.as_deref())];
        let others = self.other_instances().iter().filter(|other| other.project == self.project.id);
        users.extend(
            others.map(|other| (PathBuf::from(&other.root), &other.databases[..], other.migrations.as_deref())),
        );
        let Some((_, mine, hash)) = users.iter().find(|(at, ..)| worktrees::same_path(at, root)).cloned() else {
            return Vec::new();
        };
        users
            .iter()
            .filter(|(at, ..)| !worktrees::same_path(at, root))
            .filter_map(|(at, theirs, other_hash)| {
                let database = db::shared(mine, theirs)?;
                Some(Sharer {
                    root: at.clone(),
                    name: self.worktree_name(at),
                    database: database.name.clone(),
                    migrations_differ: differ(hash, *other_hash),
                })
            })
            .collect()
    }

    /// What the checklist and a migration's yes say while another checkout shares this one's database: `Shop with
    /// main - migrations and test data here change main's database too`.
    pub fn shared_database_note(&self) -> Option<String> {
        let sharer = self.sharing().into_iter().next()?;
        let differ = if sharer.migrations_differ { " Their migrations differ from these." } else { "" };
        Some(format!(
            "{} with {name} - migrations and test data here change {name}'s database too.{differ}",
            sharer.database,
            name = sharer.name
        ))
    }

    /// `c` in the worktree list, the palette, an agent: a copy of the database in use for the worktree in `root`,
    /// made in the background as the database screen's copy is; its apps get it once it's made.
    pub fn copy_database_for(&mut self, root: &Path) -> Result<String, String> {
        let name = folder_name(root);
        let dir = self.copy_dir(root).ok_or(MAIN_HAS_NO_COPY)?;
        if !worktrees::same_path(root, &self.root)
            && let Some(there) = self.instance_at(root)
        {
            return Err(format!("{name} has a lazyrunner of its own (PID {}) - copy its database there", there.pid));
        }
        if let Some(kept) = Record::load(&dir) {
            return Err(match kept.active {
                true => format!("{name} has its own copy already: {} @ {}", kept.copy, kept.server),
                false => format!("{name} has a copy already ({}) - use it again rather than make another", kept.copy),
            });
        }
        let text = self.secrets_text().ok_or("no secrets.json with a connection string to copy")?;
        let groups = secrets::groups(&text);
        let in_use = groups.into_iter().next().and_then(|(_, entries)| entries.into_iter().find(|entry| entry.active));
        let entry = in_use.ok_or("no connection string in use to copy")?;
        let connection = self.connection(&entry.server, &entry.database)?;
        if !db::copies_on(&connection) {
            return Err(format!(
                "{} @ {} isn't on SQL Server - only SQL Server databases are copied for a worktree",
                entry.database, entry.server
            ));
        }
        self.ready_for_sql()?;
        let copy = files::free_name(&db::copy_name(&entry.database, &name), &self.names_on(&entry.server));
        let copy = files::valid_name(&copy)?;
        let keys = secrets::connections(&text)
            .into_iter()
            .filter(|each| each.active && each.server == entry.server && each.database == entry.database)
            .map(|each| each.key)
            .collect();
        let record = Record {
            server: entry.server.clone(),
            source: entry.database.clone(),
            copy: copy.clone(),
            keys,
            active: true,
            made: String::new(),
        };
        self.start_copy(root, record, connection);
        Ok(format!("copy {} @ {} for the worktree {name} as {copy}", entry.database, entry.server))
    }

    /// The copy's job, in the background: room checked on the server, then the backup and the restore.
    fn start_copy(&mut self, root: &Path, record: Record, connection: String) {
        let (server, source, copy) = (record.server.clone(), record.source.clone(), record.copy.clone());
        let temp = files::copy_name(&source, &jiff::ZonedDateTime::now());
        let (job, total) = (self.new_db_job(), self.size_of(&server, &source));
        let check = (total, self.disk_floor(), super::database_files::is_local(&server));
        let (sql, events, from, into) = (Arc::clone(&self.sql), self.events.clone(), source.clone(), copy.clone());
        std::thread::spawn(move || {
            let report = |progress| say(&events, job, News::Progress(progress));
            let result = room_on_server(sql.as_ref(), &connection, &from, check)
                .and_then(|()| database_jobs::copy(sql.as_ref(), &connection, &from, &into, &temp, total, &report));
            say(&events, job, News::Done(result));
        });
        self.start_chore(job, Chore::Copy { to: copy.clone() }, &server, &source);
        self.worktree_db.copying = Some(Copying { job, root: root.to_path_buf(), record });
        self.worktree_db.said_quarter = 0;
        let name = folder_name(root);
        let said = format!("Copying {source} @ {server} for {name} as {copy} (a backup, then a restore)…");
        self.add_log(said, Hue::Cyan);
    }

    /// The worktree a copy is being made for, and how far it is, 0 to 1: its backup the first half, its restore the
    /// second.
    pub fn copying(&self) -> Option<(&Path, f64)> {
        let copying = self.worktree_db.copying.as_ref()?;
        let work = self.db_work.as_ref().filter(|work| work.job == copying.job)?;
        let share = work.progress.share.unwrap_or(0.0).clamp(0.0, 1.0);
        let done = if work.progress.restoring { 0.5 + share / 2.0 } else { share / 2.0 };
        Some((copying.root.as_path(), done))
    }

    /// A copy's progress: said in the log at each quarter.
    pub(super) fn worktree_copy_progressed(&mut self) {
        let Some((root, done)) = self.copying() else { return };
        let quarter = (done * QUARTERS).floor() as u8;
        if quarter <= self.worktree_db.said_quarter || f64::from(quarter) >= QUARTERS {
            return;
        }
        let name = folder_name(root);
        self.worktree_db.said_quarter = quarter;
        let percent = u32::from(quarter) * 100 / QUARTERS as u32;
        self.add_log(format!("  the copy for {name}: {percent}%"), Hue::DarkGray);
    }

    /// A database job ended: when it was a worktree's copy, its record is kept and its apps move to it - the job is
    /// taken care of here.
    pub(super) fn worktree_copy_ended(&mut self, job: u64, result: &Result<Done, String>) -> bool {
        let Some(copying) = self.worktree_db.copying.take_if(|copying| copying.job == job) else { return false };
        let (name, record) = (folder_name(&copying.root), copying.record);
        if let Err(why) = result {
            self.add_log(format!("✗ Copying {} for {name} failed: {why}", record.source), Hue::Red);
            return true;
        }
        let Some(dir) = self.copy_dir(&copying.root) else { return true };
        let record = Record { made: crate::time::now_rfc3339(), ..record };
        if let Err(error) = record.save(&dir) {
            self.add_log(
                format!("✗ The copy {} is made, but {name} couldn't keep it ({error})", record.copy),
                Hue::Red,
            );
            return true;
        }
        self.worktree_db.records_at = None;
        self.measure(&record.server);
        let note = result
            .as_ref()
            .ok()
            .and_then(|done| done.note.clone())
            .map_or_else(String::new, |note| format!(" - {note}"));
        self.add_log(format!("✓ {name} has its own database: {} @ {}{note}", record.copy, record.server), Hue::Green);
        if worktrees::same_path(&copying.root, &self.root) {
            self.database_changed("its own database copy");
        }
        true
    }

    /// "Use main's database again": this worktree's apps go back to the shared database; the copy stays.
    pub fn use_shared_database(&mut self) -> Result<String, String> {
        let record = self.database_copy().filter(|record| record.active);
        let record = record.ok_or("this worktree uses the database the main checkout uses already")?;
        self.set_copy_active(record, false)
    }

    /// This worktree's copy in use again.
    pub fn use_database_copy(&mut self) -> Result<String, String> {
        let record = self.database_copy().ok_or("this worktree has no database copy - copy one first")?;
        if record.active {
            return Err(format!("this worktree uses its copy {} already", record.copy));
        }
        self.set_copy_active(record, true)
    }

    fn set_copy_active(&mut self, record: Record, active: bool) -> Result<String, String> {
        let dir = self.copy_dir(&self.root).ok_or(MAIN_HAS_NO_COPY)?;
        let copy = record.copy.clone();
        Record { active, ..record }.save(&dir).map_err(|error| error.to_string())?;
        self.worktree_db.records_at = None;
        let said = if active { format!("use this worktree's copy {copy}") } else { "use main's database again".into() };
        self.database_changed(if active { "its own database copy" } else { "main's database again" });
        Ok(said)
    }

    /// The database the apps use changed: what the screen and the registry say, the migrations' checks, and the
    /// running APIs restarted on it.
    fn database_changed(&mut self, reason: &str) {
        self.refresh_db_label();
        self.migrations_hash_due();
        self.refresh_databases();
        self.migrations_changed();
        let running: Vec<String> = self
            .apps
            .iter()
            .filter(|app| app.traits().uses_secrets && self.is_running(&app.key))
            .map(|app| app.key.clone())
            .collect();
        if !running.is_empty() {
            self.restart_api_processes(&running, reason);
        }
    }

    /// The label the screen gives the database in use: the copy's name when the worktree uses its copy.
    pub(super) fn copy_label(&self) -> Option<String> {
        let record = self.database_copy().filter(|record| record.active)?;
        Some(format!("{} (this worktree's copy)", record.copy))
    }

    /// A worktree was removed: a copy it had stays on its server, for the list to offer to drop it.
    pub(super) fn copy_left_behind(&mut self, root: &Path) {
        let dir = worktrees::linked_state_folder(&self.state_dir, root);
        if let Some(record) = Record::load(&dir) {
            self.worktree_db.left = Some((root.to_path_buf(), record));
        }
    }

    /// The copy of the worktree that was in `root` dropped, its record with it once it's gone.
    pub fn drop_worktree_copy(&mut self, root: &Path) -> Result<String, String> {
        let dir = worktrees::linked_state_folder(&self.state_dir, root);
        let record = Record::load(&dir).ok_or_else(|| format!("{} has no database copy", folder_name(root)))?;
        if record.copy.eq_ignore_ascii_case(&record.source) {
            return Err(format!("{} is the database the main checkout uses - it isn't dropped", record.copy));
        }
        let said = self.drop_database(&record.server, &record.copy)?;
        if let Some(work) = &self.db_work {
            self.worktree_db.dropping = Some((work.job, dir));
        }
        Ok(said)
    }

    /// A drop ended: a worktree's copy that went forgets its record.
    pub(super) fn worktree_drop_ended(&mut self, job: u64, ok: bool) {
        let Some((_, dir)) = self.worktree_db.dropping.take_if(|(dropping, _)| *dropping == job) else { return };
        if ok && let Err(error) = Record::forget(&dir) {
            self.add_log(format!("! The copy is dropped, but its record stays ({error})"), Hue::Yellow);
        }
        self.worktree_db.records_at = None;
    }

    /// What app `key` gets in a linked worktree on top of the slot's moves: its connection strings to the worktree's
    /// copy, then the profile's `worktreeEnv` - not what the start sheet overrides, which wins.
    pub fn worktree_vars(&self, key: &str) -> Vec<(String, String)> {
        let Some(app) = self.app(key).filter(|_| self.in_linked_worktree()) else { return Vec::new() };
        let mut vars = Vec::new();
        if app.traits().uses_secrets
            && let Some(record) = self.database_copy().filter(|record| record.active)
        {
            vars.extend(self.copy_vars(&record));
        }
        let (slot, worktree) = (self.slot().number, folder_name(&self.root));
        let env = db::worktree_env(&self.project.worktree_env, key);
        vars.extend(env.into_iter().map(|(name, value)| (name, db::expand(&value, slot, &worktree))));
        let own = self.env_overrides(key);
        vars.retain(|(name, _)| !own.iter().any(|found| found.name.eq_ignore_ascii_case(name)));
        vars
    }

    /// The active connection strings the copy covers, as variables naming the copy.
    fn copy_vars(&self, record: &Record) -> Vec<(String, String)> {
        let text = self.secrets_text().unwrap_or_default();
        let entries = secrets::connections(&text);
        entries
            .iter()
            .filter(|entry| entry.active && record.covers(&entry.key))
            .filter_map(|entry| {
                let value = secrets::connection_value(&text, entry)?;
                Some((db::env_name(&entry.key), sqlpackage::with_database(&value, &record.copy)))
            })
            .collect()
    }

    /// `command` as app `key` starts in a linked worktree ([`Self::worktree_vars`]): `-e` before a .NET app's own
    /// arguments, others' in its environment. Its label names them, not their values.
    pub(super) fn with_worktree(&self, key: &str, mut command: ServerCommand) -> ServerCommand {
        let vars = self.worktree_vars(key);
        if vars.is_empty() {
            return command;
        }
        if matches!(self.app(key).map(|app| &app.kind), Some(AppKind::Dotnet { .. })) {
            let at = command.spec.args.iter().position(|arg| arg == "--").unwrap_or(command.spec.args.len());
            let flags = vars.iter().flat_map(|(name, value)| [OsString::from("-e"), format!("{name}={value}").into()]);
            command.spec.args.splice(at..at, flags);
        } else {
            command.spec.env.extend(vars.iter().map(|(name, value)| (OsString::from(name), OsString::from(value))));
        }
        let names: Vec<&str> = vars.iter().map(|(name, _)| name.as_str()).collect();
        command.label = format!("{} · worktree env {}", command.label, names.join(" "));
        command
    }

    /// For the tests of the screen: a copy for the worktree in `root` as if it had run since `started`, `progress`
    /// through it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn pretend_worktree_copy(&mut self, root: &Path, started: Instant, progress: files::Progress) {
        let chore = Chore::Copy { to: format!("Shop_{}", folder_name(root)) };
        self.pretend_chore(chore, ("localhost", "Shop"), started, progress);
        let job = self.db_work.as_ref().map_or(0, |work| work.job);
        let record = Record::default();
        self.worktree_db.copying = Some(Copying { job, root: root.to_path_buf(), record });
    }
}
