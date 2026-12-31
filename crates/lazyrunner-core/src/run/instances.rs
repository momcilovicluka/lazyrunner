//! The lazyrunners open on this machine (#36), one per checkout: `<state>/instances.json` keeps each one's root, its
//! project, its process and control channel, its version and when it started, and its apps - their state, process
//! and port. It's read and written only under its lock ([`crate::config::update`]), and every read drops the entries
//! whose process is gone (or was reused by another one since). A client finds the lazyrunner for its folder here
//! ([`resolve`]): the one whose checkout is the deepest that holds the folder.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::run::worktrees::normal;

pub const FILE: &str = "instances.json";
/// The entries' list in the file.
const LIST: &str = "instances";
/// A process that started more than this long after its entry did isn't the one that wrote it: its pid was reused.
const REUSED_AFTER_SECS: u64 = 2;
/// What a client says when no lazyrunner is open at all.
pub const NOT_RUNNING: &str = "lazyrunner is not running.";
/// The bytes of the hash a control channel's name carries.
const CHANNEL_BYTES: usize = 6;

/// An open lazyrunner, as the registry keeps it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    /// The checkout it runs, as it was opened (compared as [`normal`] compares paths).
    pub root: String,
    pub project: String,
    pub pid: u32,
    /// Its control channel: what `lazyrunner mcp`, `stop` and `do` talk to.
    pub channel: String,
    pub version: String,
    /// Started for an agent, without a terminal (1.156.0).
    #[serde(default)]
    pub headless: bool,
    /// How long it lives: on its terminal, on its own, or with the agent's session.
    #[serde(default)]
    pub lifetime: Lifetime,
    /// When it started, in seconds since 1970.
    pub started: u64,
    /// The slot its worktree leased (#36, 1.157.0): its host is `wt<n>.localhost` and its apps' ports moved; 0 for
    /// the main checkout.
    #[serde(default)]
    pub slot: u16,
    #[serde(default)]
    pub apps: Vec<InstanceApp>,
    /// The agents that called it lately, the latest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<AgentCall>,
    /// The databases its apps use (1.159.0): each its server and name, never how it signs in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub databases: Vec<InstanceDatabase>,
    /// A short hash of the migrations its checkout has: two that differ have different migrations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migrations: Option<String>,
}

/// A database an open lazyrunner's apps use: its server as [`crate::run::worktree_db::server_identity`] writes it,
/// and its name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceDatabase {
    pub server: String,
    pub name: String,
}

impl InstanceDatabase {
    /// Whether it's the same database as `other`: one server, one name (in any case).
    pub fn same(&self, other: &Self) -> bool {
        self.server == other.server && self.name.eq_ignore_ascii_case(&other.name)
    }
}

/// How long a lazyrunner lives: `interactive` on its terminal; a headless one started for an agent `detached` (on
/// its own, until it's idle, its folder goes or `lazyrunner release`), or `session` (it ends with the agent's
/// session too, when it couldn't be started outside it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lifetime {
    #[default]
    Interactive,
    Detached,
    Session,
}

impl Lifetime {
    pub fn name(self) -> &'static str {
        match self {
            Self::Interactive => "interactive",
            Self::Detached => "detached",
            Self::Session => "session",
        }
    }

    /// The lifetime a word names (`--lifetime`).
    pub fn named(word: &str) -> Option<Self> {
        [Self::Interactive, Self::Detached, Self::Session].into_iter().find(|lifetime| lifetime.name() == word)
    }
}

/// An agent's latest call: who (client · worktree, maybe its label), when (seconds since 1970) and what; and what of
/// theirs runs now (1.158.0): `building Orders`, `testing 41/120`, `queued behind fix-login` - a test run's progress
/// as tests done and expected.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentCall {
    pub identity: String,
    pub at: u64,
    pub op: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<(u32, u32)>,
}

/// An agent counts as recent this long after its last call (the worktree list shows it).
pub const RECENT_AGENT_SECS: u64 = 600;

/// One of an open lazyrunner's apps: its state in a word (up, starting, building, stopped, crashed), its process and
/// its port.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceApp {
    pub key: String,
    pub state: String,
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default)]
    pub port: Option<u16>,
}

impl Instance {
    /// The name its checkout's folder has: what the log and the list call it.
    pub fn folder(&self) -> String {
        let root = Path::new(&self.root);
        root.file_name().map_or_else(|| self.root.clone(), |name| name.to_string_lossy().into_owned())
    }

    /// Whether it runs `root`.
    pub fn runs(&self, root: &Path) -> bool {
        normal(Path::new(&self.root)) == normal(root)
    }

    /// Whether `folder` is its checkout or in it.
    pub fn holds(&self, folder: &Path) -> bool {
        let (root, folder) = (normal(Path::new(&self.root)), normal(folder));
        folder == root || folder.starts_with(&format!("{root}/"))
    }

    /// The agents that called it in the last [`RECENT_AGENT_SECS`] before `now`.
    pub fn recent_agents(&self, now: u64) -> impl Iterator<Item = &AgentCall> {
        self.agents.iter().filter(move |call| now.saturating_sub(call.at) < RECENT_AGENT_SECS)
    }

    /// Its app whose process is `pid`, or - running - holds `port` (a process it started may have started the one
    /// that listens).
    pub fn app_holding(&self, pid: u32, port: u16) -> Option<&InstanceApp> {
        let running = |app: &&InstanceApp| app.state != STOPPED && app.state != CRASHED;
        self.apps
            .iter()
            .find(|app| app.pid == Some(pid))
            .or_else(|| self.apps.iter().filter(running).find(|app| app.port == Some(port)))
    }
}

/// The words for an app that doesn't run.
pub const STOPPED: &str = "stopped";
pub const CRASHED: &str = "crashed";

/// The control channel of the lazyrunner that runs `root`, with its state in `state_dir`: one per checkout.
pub fn channel(state_dir: &Path, root: &Path) -> String {
    let named = format!("{}|{}", state_dir.display().to_string().to_lowercase(), normal(root));
    format!("ctl-{}", short_hash(&named))
}

/// The one control channel lazyrunner had before 1.155.0, by its state folder alone: an older lazyrunner, still open
/// after an update, listens on it.
pub fn legacy_channel(state_dir: &Path) -> String {
    format!("ctl-{}", short_hash(&state_dir.display().to_string().to_lowercase()))
}

fn short_hash(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().take(CHANNEL_BYTES).map(|byte| format!("{byte:02x}")).collect()
}

pub fn file(state_dir: &Path) -> PathBuf {
    state_dir.join(FILE)
}

/// Seconds since 1970, now.
pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// The lazyrunners open now, oldest first; the entries of those that are gone are dropped from the file too.
pub fn read(state_dir: &Path) -> Vec<Instance> {
    change(state_dir, |_| {}).unwrap_or_default()
}

/// Adds this lazyrunner, or replaces its entry (by its process).
pub fn register(state_dir: &Path, instance: Instance) -> Result<()> {
    change(state_dir, |all| {
        all.retain(|entry| entry.pid != instance.pid);
        all.push(instance);
    })
    .map(drop)
}

/// The apps of the lazyrunner in process `pid`, as they are now.
pub fn set_apps(state_dir: &Path, pid: u32, apps: Vec<InstanceApp>) -> Result<()> {
    change(state_dir, |all| {
        if let Some(entry) = all.iter_mut().find(|entry| entry.pid == pid) {
            entry.apps = apps;
        }
    })
    .map(drop)
}

/// The agents that called the lazyrunner in process `pid` lately.
pub fn set_agents(state_dir: &Path, pid: u32, agents: Vec<AgentCall>) -> Result<()> {
    change(state_dir, |all| {
        if let Some(entry) = all.iter_mut().find(|entry| entry.pid == pid) {
            entry.agents = agents;
        }
    })
    .map(drop)
}

/// The databases the apps of the lazyrunner in process `pid` use, and its migrations' hash.
pub fn set_databases(
    state_dir: &Path,
    pid: u32,
    databases: Vec<InstanceDatabase>,
    migrations: Option<String>,
) -> Result<()> {
    change(state_dir, |all| {
        if let Some(entry) = all.iter_mut().find(|entry| entry.pid == pid) {
            (entry.databases, entry.migrations) = (databases, migrations);
        }
    })
    .map(drop)
}

/// The lazyrunner in process `pid` switched to another checkout in place: its root, the channel it listens on and its
/// slot.
pub fn moved(state_dir: &Path, pid: u32, root: &Path, channel: &str, slot: u16) -> Result<()> {
    change(state_dir, |all| {
        if let Some(entry) = all.iter_mut().find(|entry| entry.pid == pid) {
            entry.root = root.display().to_string();
            entry.channel = channel.to_string();
            entry.slot = slot;
        }
    })
    .map(drop)
}

/// The lazyrunner in process `pid` is closing.
pub fn remove(state_dir: &Path, pid: u32) -> Result<()> {
    change(state_dir, |all| all.retain(|entry| entry.pid != pid)).map(drop)
}

/// Changes the list under the file's lock, the gone ones dropped first; the list as it is afterwards. The file's
/// other parts (the run gate's, [`crate::run::gate`]) stay as they are.
fn change(state_dir: &Path, change: impl FnOnce(&mut Vec<Instance>)) -> Result<Vec<Instance>> {
    crate::config::update_state(&file(state_dir), |value| {
        let read: Vec<Instance> = serde_json::from_value(value[LIST].clone()).unwrap_or_default();
        let mut all = read.clone();
        all.retain(alive);
        change(&mut all);
        if all != read {
            set(value, LIST, json!(all));
        }
        all
    })
}

/// Sets one part of the registry's file, the rest kept (a file that isn't an object yet becomes one).
pub(crate) fn set(value: &mut serde_json::Value, part: &str, to: serde_json::Value) {
    if !value.is_object() {
        *value = json!({});
    }
    value[part] = to;
}

/// Whether an entry's process still runs: there, and started no later than the entry was written.
fn alive(instance: &Instance) -> bool {
    runs_since(instance.pid, instance.started)
}

/// Whether process `pid` runs and started no later than `since` (seconds since 1970): it's the one that wrote an
/// entry then, not another that got its pid since.
pub(crate) fn runs_since(pid: u32, since: u64) -> bool {
    started(pid).is_some_and(|started| started <= since + REUSED_AFTER_SECS)
}

/// When process `pid` started, in seconds since 1970; none when there's no such process.
fn started(pid: u32) -> Option<u64> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate};
    let mut system = crate::metrics::system();
    let wanted = [Pid::from_u32(pid)];
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&wanted), true, ProcessRefreshKind::nothing());
    system.process(wanted[0]).map(sysinfo::Process::start_time)
}

/// The lazyrunner a client in `folder` talks to: the one whose checkout is the deepest that holds `folder`; else,
/// when only one is open, that one (it says itself when the folder isn't its own). Otherwise none - and the open ones.
pub fn resolve(open: Vec<Instance>, folder: &Path) -> Result<Instance, Vec<Instance>> {
    match (holding(&open, folder), open.len()) {
        (Some(found), _) => Ok(found.clone()),
        (None, 1) => Ok(open[0].clone()),
        (None, _) => Err(open),
    }
}

/// The open lazyrunner whose checkout is the deepest that holds `folder`, if one's does.
pub fn holding<'a>(open: &'a [Instance], folder: &Path) -> Option<&'a Instance> {
    open.iter().filter(|instance| instance.holds(folder)).max_by_key(|instance| normal(Path::new(&instance.root)).len())
}

/// What a client says when no lazyrunner is open for `folder`: which ones are.
pub fn none_for(folder: &Path, open: &[Instance]) -> String {
    let listed: Vec<String> = open.iter().map(|instance| format!("{} (PID {})", instance.root, instance.pid)).collect();
    if listed.is_empty() {
        return NOT_RUNNING.to_string();
    }
    format!("No lazyrunner is open for {} - open ones: {}", folder.display(), listed.join(", "))
}

/// The newest version another open lazyrunner runs, when it's newer than `own`.
pub fn newer_than<'a>(open: &'a [Instance], own: &str, pid: u32) -> Option<&'a str> {
    let newer = |instance: &&Instance| crate::update::compare(&instance.version, own) == Some(Ordering::Greater);
    let others = open.iter().filter(|instance| instance.pid != pid).filter(newer);
    others
        .max_by(|a, b| crate::update::compare(&a.version, &b.version).unwrap_or(Ordering::Equal))
        .map(|instance| instance.version.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    fn me(root: &str) -> Instance {
        Instance {
            root: root.into(),
            project: "sample".into(),
            pid: std::process::id(),
            channel: "ctl-test".into(),
            version: "1.155.0".into(),
            started: now_secs(),
            ..Instance::default()
        }
    }

    #[test]
    fn a_registry_cut_off_by_a_crash_is_set_aside_and_this_one_registers_anew() {
        let temp = TempDir::new("instances-zeroed");
        std::fs::write(file(temp.path()), [0u8; 839]).unwrap();
        register(temp.path(), me("C:/work/shop")).unwrap();
        assert_eq!(read(temp.path()).len(), 1, "it registered");
        let mut broken = file(temp.path()).into_os_string();
        broken.push(crate::config::BROKEN);
        assert_eq!(std::fs::read(broken).unwrap().len(), 839, "the broken one is kept for a look");
    }

    #[test]
    fn a_headless_one_keeps_its_lifetime_and_its_recent_agents_and_an_older_entry_reads_as_interactive() {
        let temp = TempDir::new("instances-headless");
        let mut headless = me("C:/work/shop-fix");
        (headless.headless, headless.lifetime) = (true, Lifetime::Session);
        register(temp.path(), headless).unwrap();
        let now = now_secs();
        let calls = vec![
            AgentCall {
                identity: "claude-code · shop-fix".into(),
                at: now,
                op: "build".into(),
                ..AgentCall::default()
            },
            AgentCall {
                identity: "codex · shop-fix".into(),
                at: now - RECENT_AGENT_SECS,
                op: "status".into(),
                ..AgentCall::default()
            },
        ];
        set_agents(temp.path(), std::process::id(), calls).unwrap();
        let found = read(temp.path()).remove(0);
        assert_eq!((found.headless, found.lifetime), (true, Lifetime::Session));
        let recent: Vec<&str> = found.recent_agents(now).map(|call| call.identity.as_str()).collect();
        assert_eq!(recent, ["claude-code · shop-fix"], "one that called 10 minutes ago no longer counts");
        let older: Instance = serde_json::from_value(json!({ "root": "C:/x", "project": "p", "pid": 1,
            "channel": "ctl", "version": "1.155.0", "started": 1 }))
        .unwrap();
        assert_eq!((older.lifetime, older.agents.len()), (Lifetime::Interactive, 0));
        assert_eq!(Lifetime::named("detached"), Some(Lifetime::Detached));
        assert!(holding(&[me("C:/work/shop")], Path::new("C:/work/other")).is_none(), "no fallback to the only one");
        remove(temp.path(), std::process::id()).unwrap();
    }

    fn app(key: &str, state: &str, pid: Option<u32>, port: Option<u16>) -> InstanceApp {
        InstanceApp { key: key.into(), state: state.into(), pid, port }
    }

    #[test]
    fn an_instance_registers_updates_its_apps_and_goes() {
        let temp = TempDir::new("instances");
        register(temp.path(), me("C:/work/shop")).unwrap();
        assert_eq!(read(temp.path()).len(), 1);
        let apps = vec![app("orders", "up", Some(42), Some(5000)), app("shop", STOPPED, None, Some(4200))];
        set_apps(temp.path(), std::process::id(), apps.clone()).unwrap();
        let found = read(temp.path());
        assert_eq!((found[0].apps.clone(), found[0].root.as_str()), (apps, "C:/work/shop"));
        moved(temp.path(), std::process::id(), Path::new("C:/work/shop-fix"), "ctl-fix", 1).unwrap();
        let found = read(temp.path()).remove(0);
        assert_eq!((found.root.as_str(), found.channel.as_str(), found.slot), ("C:/work/shop-fix", "ctl-fix", 1));
        register(temp.path(), me("C:/work/shop")).unwrap();
        assert_eq!(read(temp.path()).len(), 1, "registering again replaces its entry");
        remove(temp.path(), std::process::id()).unwrap();
        assert!(read(temp.path()).is_empty());
    }

    #[test]
    fn entries_of_processes_that_are_gone_or_reused_are_dropped_on_read() {
        let temp = TempDir::new("instances-prune");
        let mut gone = me("C:/work/gone");
        gone.pid = dead_pid();
        let mut reused = me("C:/work/reused");
        reused.started = 1; // this process started long after 1970: its pid was reused
        let all = json!({ LIST: [gone, reused, me("C:/work/shop")] });
        crate::config::write(&file(temp.path()), &all).unwrap();
        let open = read(temp.path());
        assert_eq!(open.iter().map(|instance| instance.root.as_str()).collect::<Vec<_>>(), ["C:/work/shop"]);
        let saved = crate::json::read(&file(temp.path())).unwrap();
        assert_eq!(saved[LIST].as_array().map(Vec::len), Some(1), "dropped from the file too");
    }

    /// A pid no process has: one that just exited.
    fn dead_pid() -> u32 {
        let program = if cfg!(windows) { "cmd" } else { "true" };
        let args: &[&str] = if cfg!(windows) { &["/c", "exit"] } else { &[] };
        let mut child = std::process::Command::new(program).args(args).spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        pid
    }

    #[test]
    fn two_lazyrunners_registering_at_once_are_both_kept() {
        let temp = TempDir::new("instances-two");
        let dir = temp.path().to_path_buf();
        let writer = |root: &'static str, apps: &'static str| {
            let dir = dir.clone();
            std::thread::spawn(move || {
                for round in 0..50u16 {
                    let mut entry = me(root);
                    entry.pid = if apps == "a" { std::process::id() } else { crate::testing::older_process() };
                    entry.started = now_secs();
                    entry.apps = vec![app(apps, "up", None, Some(round))];
                    register(&dir, entry).unwrap();
                }
            })
        };
        let (first, second) = (writer("C:/work/a", "a"), writer("C:/work/b", "b"));
        first.join().unwrap();
        second.join().unwrap();
        let open = read(temp.path());
        let roots: Vec<&str> = open.iter().map(|instance| instance.root.as_str()).collect();
        assert!(roots.contains(&"C:/work/a") && roots.contains(&"C:/work/b"), "{roots:?}");
        assert!(open.iter().all(|instance| instance.apps[0].port == Some(49)), "each one's last change kept");
    }

    #[test]
    fn a_client_gets_the_deepest_checkout_that_holds_its_folder_else_the_only_one() {
        let shop = me("C:/work/shop");
        let inner = me("C:/work/shop/.claude/worktrees/fix");
        let other = me("C:/work/other");
        let open = vec![shop.clone(), inner.clone(), other.clone()];
        let found = |folder: &str| resolve(open.clone(), Path::new(folder)).map(|found| found.root);
        assert_eq!(found("C:/work/shop/web"), Ok(shop.root.clone()));
        assert_eq!(found("C:/work/shop/.claude/worktrees/fix/src"), Ok(inner.root.clone()), "the deepest wins");
        if cfg!(windows) {
            assert_eq!(found("c:\\WORK\\other"), Ok(other.root.clone()), "any case, either slash");
        }
        assert!(found("C:/work/shop-fix").is_err(), "a folder none holds, with several open: none");
        assert!(resolve(open, Path::new("C:/work/shopping")).is_err(), "a name that starts the same isn't in it");
        let only = resolve(vec![shop.clone()], Path::new("D:/elsewhere")).map(|found| found.root);
        assert_eq!(only, Ok(shop.root), "the only one open: as before, it says itself whether the folder is its");
        assert!(resolve(Vec::new(), Path::new("C:/work")).is_err());
        assert!(none_for(Path::new("C:/x"), &[other]).contains("C:/work/other"));
    }

    #[test]
    fn an_apps_port_or_process_tells_whose_it_is_and_newer_versions_are_found() {
        let mut fix = me("C:/work/shop-fix");
        fix.pid = 7;
        fix.version = "1.156.0".into();
        fix.apps = vec![app("orders", "up", Some(42), Some(5000)), app("shop", STOPPED, Some(43), Some(4200))];
        assert_eq!(fix.app_holding(42, 1).map(|app| app.key.as_str()), Some("orders"), "by its process");
        assert_eq!(fix.app_holding(99, 5000).map(|app| app.key.as_str()), Some("orders"), "by its port, running");
        assert!(fix.app_holding(99, 4200).is_none(), "a stopped app holds nothing");
        assert_eq!(fix.folder(), "shop-fix");
        let open = vec![me("C:/work/shop"), fix];
        assert_eq!(newer_than(&open, "1.155.0", std::process::id()), Some("1.156.0"));
        assert_eq!(newer_than(&open, "1.156.0", std::process::id()), None);
        assert_ne!(
            channel(Path::new("C:/state"), Path::new("C:/work/shop")),
            channel(Path::new("C:/state"), Path::new("C:/work/shop-fix"))
        );
        let shop = channel(Path::new("C:/state"), Path::new("C:/work/shop"));
        assert_eq!(shop, channel(Path::new("C:/state"), Path::new("C:/work/shop/")), "the same checkout");
    }
}
