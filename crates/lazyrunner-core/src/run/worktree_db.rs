//! A worktree's database (#36, 1.159.0). A checkout's apps use the databases its active connection strings name, so
//! every worktree shares the main checkout's until it gets a copy: two lazyrunners open on one database are told
//! apart from the registry, where each says which it uses by its server and name - never how it signs in. A copy is
//! made only when asked, named after the worktree's folder (`Shop_fix-login`), and kept in that worktree's own state
//! ([`Record`]); its apps then get it through their connection strings' variables. The profile's `worktreeEnv` gives
//! the linked worktrees' apps variables of their own (`{slot}` and `{worktree}` in their values).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::run::database_files::{NAME_MOST, size};
use crate::run::instances::InstanceDatabase;

/// A worktree's copy, in its own state folder.
pub const FILE: &str = "database-copy.json";
/// What `worktreeEnv` names every app by.
pub const EVERY_APP: &str = "*";
/// In a `worktreeEnv` value: the worktree's slot number, and its folder's name.
pub const SLOT_PLACEHOLDER: &str = "{slot}";
pub const WORKTREE_PLACEHOLDER: &str = "{worktree}";
/// What a copy's name ends with when the worktree's folder has no letter or digit in it.
const UNNAMED: &str = "worktree";
/// A copy's name keeps at least this much of the worktree's folder, the database's name cut shorter if need be.
const LEAST_SLUG: usize = 8;
/// What a server is written as when it's this machine, however its connection string says so.
const THIS_MACHINE: &str = "localhost";
const THIS_MACHINE_NAMES: [&str; 6] = [".", "(local)", "localhost", "127.0.0.1", "::1", "[::1]"];
const DEFAULT_PORT: &str = "1433";
/// The bytes of a migrations' hash.
const HASH_BYTES: usize = 6;
/// The keys of a connection string to a server lazyrunner can't copy on (Npgsql's, MySQL's): SQL Server's has none.
const OTHER_KINDS: [&str; 6] = ["host", "port", "username", "sslmode", "ssl mode", "allowpublickeyretrieval"];

/// A database an app uses: the connection string's key (`ConnectionStrings:Shop`), its server as written and its
/// name; whether it's the worktree's copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsedDatabase {
    pub key: String,
    pub server: String,
    pub database: String,
    pub copy: bool,
}

/// A worktree's copy of a database: on which server, of which database, its own name, the connection strings' keys
/// that get it, whether its apps use it now (not after "use main's database again"), and when it was made.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub server: String,
    pub source: String,
    pub copy: String,
    pub keys: Vec<String>,
    pub active: bool,
    #[serde(default)]
    pub made: String,
}

impl Record {
    /// The copy kept in the state folder `dir`, if there is one.
    pub fn load(dir: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(file(dir)).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn save(&self, dir: &Path) -> anyhow::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(file(dir), serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// The copy is gone (dropped): its record with it.
    pub fn forget(dir: &Path) -> std::io::Result<()> {
        match std::fs::remove_file(file(dir)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// Whether the connection string `key` gets the copy.
    pub fn covers(&self, key: &str) -> bool {
        self.active && self.keys.iter().any(|kept| kept.eq_ignore_ascii_case(key))
    }
}

fn file(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// A server as two lazyrunners compare it: lowercase, without `tcp:` or the default port, and this machine as
/// `localhost` however it's written (`.`, `(local)`, `127.0.0.1`); a named instance stays (`localhost\sqlexpress`).
pub fn server_identity(server: &str) -> String {
    let lower = server.trim().to_lowercase();
    let bare = lower.strip_prefix("tcp:").unwrap_or(&lower);
    let (address, port) = bare.split_once(',').map_or((bare, None), |(address, port)| (address, Some(port.trim())));
    let (host, instance) = address.split_once('\\').map_or((address, None), |(host, name)| (host, Some(name)));
    let host = host.trim();
    let host = if THIS_MACHINE_NAMES.contains(&host) { THIS_MACHINE } else { host };
    let mut identity = host.to_string();
    if let Some(instance) = instance.map(str::trim).filter(|name| !name.is_empty()) {
        identity = format!("{identity}\\{instance}");
    }
    match port.filter(|port| !port.is_empty() && *port != DEFAULT_PORT) {
        Some(port) => format!("{identity},{port}"),
        None => identity,
    }
}

/// A database as the registry keeps it.
pub fn identity(server: &str, database: &str) -> InstanceDatabase {
    InstanceDatabase { server: server_identity(server), name: database.trim().to_string() }
}

/// The first of `mine` that `theirs` uses too.
pub fn shared<'a>(mine: &'a [InstanceDatabase], theirs: &[InstanceDatabase]) -> Option<&'a InstanceDatabase> {
    mine.iter().find(|database| theirs.iter().any(|other| database.same(other)))
}

/// A worktree's copy of `database`: `<database>_<folder>`, the folder's name with only letters, digits, `-` and `_`,
/// the whole at most as long as a database's name may be here.
pub fn copy_name(database: &str, folder: &str) -> String {
    let dashed: String = folder.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '-' }).collect();
    let slug = dashed.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    let slug = if slug.is_empty() { UNNAMED.to_string() } else { slug };
    let room = NAME_MOST.saturating_sub(database.chars().count() + 1).max(LEAST_SLUG);
    let slug: String = slug.chars().take(room).collect();
    let slug = slug.trim_end_matches('-');
    let base: String = database.chars().take(NAME_MOST.saturating_sub(slug.chars().count() + 1)).collect();
    format!("{base}_{slug}")
}

/// Whether a connection string is SQL Server's, the only kind a copy is made on: one naming a host, a port or a user
/// name as Npgsql and MySQL do isn't.
pub fn copies_on(connection: &str) -> bool {
    connection.split(';').filter_map(|part| part.split_once('=')).all(|(key, _)| {
        let key = key.trim().to_lowercase();
        !OTHER_KINDS.contains(&key.as_str())
    })
}

/// Whether a copy of `needed` bytes leaves `floor` bytes free on a volume with `free` bytes: unknown either way, it
/// goes ahead (a server elsewhere, a size not measured yet).
pub fn room(free: Option<u64>, needed: Option<u64>, floor: u64) -> Result<(), String> {
    let (Some(free), Some(bytes)) = (free, needed) else { return Ok(()) };
    if free >= bytes.saturating_add(floor) {
        return Ok(());
    }
    Err(format!(
        "the copy needs {} and diskFloorGb keeps {} free, but only {} is free where the server keeps its data",
        size(bytes),
        size(floor),
        size(free)
    ))
}

/// A short hash of the migrations' ids (in any order): two checkouts whose hashes differ have different migrations.
/// None without any.
pub fn fingerprint(ids: &[String]) -> Option<String> {
    let mut ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return None;
    }
    let digest = Sha256::digest(ids.join("\n").as_bytes());
    Some(digest.iter().take(HASH_BYTES).map(|byte| format!("{byte:02x}")).collect())
}

/// A connection string's key as the variable that overrides it: `ConnectionStrings:Shop` is `ConnectionStrings__Shop`.
pub fn env_name(key: &str) -> String {
    key.replace(':', "__")
}

/// `value` with the slot's number and the worktree's folder's name in place of their placeholders.
pub fn expand(value: &str, slot: u16, worktree: &str) -> String {
    value.replace(SLOT_PLACEHOLDER, &slot.to_string()).replace(WORKTREE_PLACEHOLDER, worktree)
}

/// What `worktreeEnv` gives app `key`: every app's, then its own (by its key in any case) over them.
pub fn worktree_env(env: &BTreeMap<String, BTreeMap<String, String>>, key: &str) -> Vec<(String, String)> {
    let every = env.get(EVERY_APP).into_iter().flatten();
    let own = env.iter().filter(|(app, _)| app.eq_ignore_ascii_case(key)).flat_map(|(_, vars)| vars);
    let mut merged: Vec<(String, String)> = Vec::new();
    for (name, value) in every.chain(own) {
        merged.retain(|(each, _)| !each.eq_ignore_ascii_case(name));
        merged.push((name.clone(), value.clone()));
    }
    merged
}

/// A copy's size in words, or nothing when it isn't known.
pub fn said_size(bytes: Option<u64>) -> String {
    bytes.map_or_else(String::new, |bytes| format!(" ({})", size(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn a_server_is_compared_as_this_machine_however_its_written_and_without_its_default_port() {
        for written in ["localhost", ".", "(local)", "tcp:127.0.0.1,1433", "LOCALHOST ", "tcp:localhost"] {
            assert_eq!(server_identity(written), "localhost", "{written}");
        }
        assert_eq!(server_identity(r".\SQLEXPRESS"), r"localhost\sqlexpress");
        assert_eq!(server_identity("db.example.test,14330"), "db.example.test,14330");
        assert!(identity(".", "Shop").same(&identity("localhost", "shop")));
        assert!(!identity(".", "Shop").same(&identity("other", "Shop")));
        let (mine, theirs) =
            (vec![identity(".", "Shop")], vec![identity("localhost", "Other"), identity("(local)", "SHOP")]);
        assert_eq!(shared(&mine, &theirs).map(|found| found.name.as_str()), Some("Shop"));
        assert_eq!(shared(&mine, &theirs[..1]), None);
    }

    #[test]
    fn a_copy_is_named_after_the_worktrees_folder_its_odd_characters_dashed_and_capped() {
        assert_eq!(copy_name("Shop", "shop-fix-login"), "Shop_shop-fix-login");
        assert_eq!(copy_name("Shop", "shop fix/login#2"), "Shop_shop-fix-login-2");
        assert_eq!(copy_name("Shop", "###"), "Shop_worktree");
        let long = copy_name(&"D".repeat(120), &"w".repeat(50));
        assert_eq!(long.chars().count(), NAME_MOST);
        assert!(long.ends_with(&format!("_{}", "w".repeat(LEAST_SLUG))), "{long}");
        let name = copy_name("Shop", &"x".repeat(200));
        assert_eq!(name.chars().count(), NAME_MOST);
        assert!(crate::run::database_files::valid_name(&name).is_ok());
    }

    #[test]
    fn a_copy_is_made_only_on_sql_server_and_only_with_room_left_above_the_floor() {
        assert!(copies_on("Server=.;Database=Shop;Trusted_Connection=True;TrustServerCertificate=True"));
        assert!(copies_on("Data Source=localhost,1433;Initial Catalog=Shop;User Id=sa;Password=x"));
        assert!(!copies_on("Host=localhost;Port=5432;Database=shop;Username=app"));
        assert!(!copies_on("Server=localhost;Port=3306;Database=shop;Uid=app"));
        const GB: u64 = 1 << 30;
        assert!(room(Some(20 * GB), Some(2 * GB), 15 * GB).is_ok());
        let refused = room(Some(16 * GB), Some(2 * GB), 15 * GB).unwrap_err();
        assert!(refused.contains("2.0 GB") && refused.contains("16 GB"), "{refused}");
        assert!(room(None, Some(2 * GB), 15 * GB).is_ok() && room(Some(GB), None, 15 * GB).is_ok());
    }

    #[test]
    fn migrations_hash_the_same_in_any_order_and_differ_when_one_is_missing() {
        let ids = |list: &[&str]| list.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        let one = fingerprint(&ids(&["20240101000000_Init", "20240202000000_Orders"]));
        assert_eq!(one, fingerprint(&ids(&["20240202000000_Orders", "20240101000000_Init"])));
        assert_ne!(one, fingerprint(&ids(&["20240101000000_Init"])));
        assert_eq!(fingerprint(&[]), None);
    }

    #[test]
    fn worktree_env_gives_every_apps_then_the_apps_own_with_its_placeholders_filled() {
        let mut env = BTreeMap::new();
        env.insert("*".to_string(), BTreeMap::from([("Jobs__Enabled".to_string(), "false".to_string())]));
        let own = BTreeMap::from([
            ("jobs__enabled".to_string(), "true".to_string()),
            ("Cache__Prefix".to_string(), "wt{slot}-{worktree}".to_string()),
        ]);
        env.insert("Orders".to_string(), own);
        let orders = worktree_env(&env, "orders");
        assert_eq!(orders.len(), 2, "{orders:?}");
        assert!(orders.contains(&("jobs__enabled".to_string(), "true".to_string())), "the app's own win");
        assert_eq!(worktree_env(&env, "web"), [("Jobs__Enabled".to_string(), "false".to_string())]);
        assert_eq!(expand("wt{slot}-{worktree}", 2, "shop-fix"), "wt2-shop-fix");
        assert_eq!(env_name("ConnectionStrings:Shop"), "ConnectionStrings__Shop");
    }

    #[test]
    fn a_copys_record_is_kept_in_the_worktrees_state_folder_and_forgotten_once() {
        let temp = TempDir::new("worktree-db-record");
        let dir = temp.join("state");
        assert_eq!(Record::load(&dir), None);
        let record = Record {
            server: "localhost".into(),
            source: "Shop".into(),
            copy: "Shop_fix".into(),
            keys: vec!["ConnectionStrings:Shop".into()],
            active: true,
            made: String::new(),
        };
        record.save(&dir).unwrap();
        assert_eq!(Record::load(&dir).as_ref(), Some(&record));
        assert!(record.covers("connectionstrings:shop") && !record.covers("ConnectionStrings:Other"));
        Record::forget(&dir).unwrap();
        Record::forget(&dir).unwrap();
        assert_eq!(Record::load(&dir), None);
    }

    #[test]
    fn a_projects_migrations_are_its_migration_files_not_their_designer_files() {
        let temp = TempDir::new("worktree-db-migrations");
        let folder = temp.join("Shop.Data").join("Migrations");
        std::fs::create_dir_all(&folder).unwrap();
        for file in ["20240101000000_Init.cs", "20240101000000_Init.Designer.cs", "ShopModelSnapshot.cs", "x.cs"] {
            std::fs::write(folder.join(file), "").unwrap();
        }
        let project = temp.join("Shop.Data").join("Shop.Data.csproj");
        std::fs::write(&project, "<Project />").unwrap();
        assert_eq!(crate::run::migrations::migration_ids(&project), ["20240101000000_Init"]);
    }
}
