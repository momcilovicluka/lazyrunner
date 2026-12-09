//! A worktree's database (#36, 1.159.0): sharing told from the registry, a copy made for a worktree and its apps
//! started on it, back to the shared one, and a removed worktree's copy dropped.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;
use tokio::sync::mpsc::UnboundedReceiver;

use super::Controller;
use super::tests::controller;
use crate::run::checks::{self, SHARED_CHECK};
use crate::run::database_files::News;
use crate::run::sql::Sql;
use crate::run::sqlpackage::{Action, Package};
use crate::run::worktree_db::{self as db, Record};
use crate::run::{Event, instances};
use crate::testing::{TempDir, other_lazyrunner};

/// A removed worktree's copy, on the server still.
const LEFT_BEHIND: &str = "Shop_repo-gone";
const SECRETS: &str = "{\n  \"ConnectionStrings:Shop\": \"Server=.;Database=Shop;Trusted_Connection=True\"\n}\n";

/// SQL that answers a copy's questions from a script and keeps what it was asked.
#[derive(Default)]
struct Scripted {
    asked: Mutex<Vec<String>>,
}

impl Sql for Scripted {
    fn run(&self, _: &str, _: Option<&str>, sql: &str, line: &mut dyn FnMut(&str)) -> Result<(), String> {
        self.asked.lock().unwrap().push(sql.to_string());
        if sql.contains("DB_ID(") && sql.contains("ISNULL") {
            line(if sql.contains(LEFT_BEHIND) { "7" } else { "0" });
        } else if sql.contains("sys.master_files WHERE") {
            line("0|Shop|C:\\Data\\Shop.mdf");
            line("1|Shop_log|C:\\Data\\Shop_log.ldf");
        } else if sql.contains("InstanceDefaultDataPath") {
            line("C:\\Data\\|C:\\Logs\\");
        } else if sql.contains("InstanceDefaultBackupPath") {
            line("C:\\Backup");
        } else if sql.contains("BACKUP DATABASE") || sql.contains("RESTORE DATABASE") {
            line("50 percent processed.");
            line("100 percent processed.");
        } else if sql.contains("dm_os_file_exists") {
            line("0|C:\\Backup\\x.bak");
        } else if sql.contains("GROUP BY d.name") {
            line("1048576|Shop");
        }
        Ok(())
    }

    fn ready(&self) -> Result<(), String> {
        Ok(())
    }
}

struct NoPackage;

impl Package for NoPackage {
    fn run(&self, _: Action, _: &str, _: &str, _: &Path, _: &mut dyn FnMut(&str)) -> Result<(), String> {
        Err("not in these tests".into())
    }

    fn ready(&self) -> Result<(), String> {
        Ok(())
    }
}

fn use_secrets(temp: &TempDir, controller: &mut Controller) -> Arc<Scripted> {
    let secrets = temp.join("secrets.json");
    std::fs::write(&secrets, SECRETS).unwrap();
    let sql = Arc::new(Scripted::default());
    controller.use_sql(sql.clone(), Arc::new(NoPackage), secrets);
    sql
}

fn git(dir: &Path, args: &[&str]) {
    let done =
        std::process::Command::new("git").current_dir(dir).args(["-c", "core.autocrlf=false"]).args(args).output();
    assert!(done.is_ok_and(|done| done.status.success()), "git {args:?}");
}

async fn done(rx: &mut UnboundedReceiver<Event>, controller: &mut Controller) {
    loop {
        match rx.recv().await.unwrap() {
            Event::DatabaseFiles { job, news: news @ News::Done(_) } => return controller.files_news(job, news),
            Event::DatabaseFiles { job, news } => controller.files_news(job, news),
            _ => continue,
        }
    }
}

fn args(controller: &Controller, key: &str) -> (Vec<String>, String) {
    let command = controller.server_command(key).unwrap();
    (command.spec.args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect(), command.label)
}

#[tokio::test]
async fn another_lazyrunner_on_the_database_in_use_shares_it_and_says_when_its_migrations_differ() {
    let temp = TempDir::new("worktree-db-sharing");
    let (mut controller, _events) = controller(&temp, json!({}));
    use_secrets(&temp, &mut controller);
    let state_dir = controller.paths().state_dir.clone();
    let fix = temp.join("repo-fix").display().to_string();
    let there = other_lazyrunner(&state_dir, (&fix, &controller.project.id, "1.0.0"), &[]);
    let theirs = vec![db::identity("localhost", "SHOP")];
    instances::set_databases(&state_dir, there.pid, theirs, Some("aaaa".into())).unwrap();
    controller.read_instances(Duration::ZERO);
    assert_eq!(controller.worktree_db.ids, [db::identity(".", "Shop")]);
    let sharing = controller.sharing();
    assert_eq!(sharing.len(), 1, "{sharing:?}");
    assert_eq!((sharing[0].name.as_str(), sharing[0].database.as_str()), ("repo-fix", "Shop"));
    let note = controller.shared_database_note().unwrap_or_default();
    assert_eq!(note, "Shop with repo-fix - migrations and test data here change repo-fix's database too.");
    let rows = checks::checks(&controller);
    assert!(rows.iter().any(|row| row.name == SHARED_CHECK), "a Warn row in the checklist");
    controller.worktree_db.fingerprint = Some("bbbb".into());
    assert!(controller.sharing()[0].migrations_differ);
    assert!(
        controller.shared_database_note().is_some_and(|note| note.ends_with("Their migrations differ from these."))
    );
    instances::set_databases(&state_dir, there.pid, vec![db::identity("localhost", "Other")], None).unwrap();
    controller.read_instances(Duration::ZERO);
    assert!(controller.sharing().is_empty() && controller.shared_database_note().is_none());
    instances::remove(&state_dir, there.pid).unwrap();
}

#[tokio::test]
async fn a_worktree_gets_a_copy_its_apps_then_start_on_until_it_goes_back_to_main() {
    let temp = TempDir::new("worktree-db-copy");
    let (mut controller, mut rx) = controller(&temp, json!({ "diskFloorGb": 0 }));
    let sql = use_secrets(&temp, &mut controller);
    let main = controller.root.clone();
    assert!(controller.copy_database_for(&main).unwrap_err().contains("main checkout"));
    let fix = temp.join("shop fix");
    git(&main, &["worktree", "add", "-q", "-b", "fix", &fix.display().to_string()]);
    controller.set_root(&fix);
    let said = controller.copy_database_for(&fix).unwrap();
    assert!(said.ends_with("as Shop_shop-fix"), "{said}");
    assert!(controller.copying().is_some_and(|(root, share)| root == fix && share == 0.0));
    assert!(controller.copy_database_for(&fix).is_err(), "one database job at a time");
    done(&mut rx, &mut controller).await;
    assert!(controller.copying().is_none());
    let asked = sql.asked.lock().unwrap().clone();
    assert!(asked.iter().any(|text| text.contains("RESTORE DATABASE [Shop_shop-fix]")), "{asked:?}");
    let record = controller.database_copy().expect("kept in the worktree's own state");
    assert!(record.active && record.keys == ["ConnectionStrings:Shop"] && record.copy == "Shop_shop-fix");
    let secrets = std::fs::read_to_string(temp.join("secrets.json")).unwrap();
    assert_eq!(secrets, SECRETS, "the shared secrets.json stays as it was");
    let used = controller.used_databases();
    assert!(used.len() == 1 && used[0].copy && used[0].database == "Shop_shop-fix", "{used:?}");
    assert!(controller.db_label.as_deref().is_some_and(|label| label.contains("this worktree's copy")));
    let (orders, label) = args(&controller, "orders");
    let wanted = "ConnectionStrings__Shop=Server=.;Database=Shop_shop-fix;Trusted_Connection=True";
    let at = orders.iter().position(|arg| arg == wanted).expect("the copy as an -e");
    assert_eq!(orders[at - 1], "-e");
    assert!(at < orders.iter().position(|arg| arg == "--").unwrap_or(orders.len()), "before the app's own arguments");
    assert!(label.contains("worktree env ConnectionStrings__Shop") && !label.contains("Shop_shop-fix"), "{label}");
    controller.set_env_override("orders", "ConnectionStrings__Shop", "Server=.;Database=Mine", false);
    assert!(controller.worktree_vars("orders").is_empty(), "the start sheet's own wins");
    controller.remove_env_override("orders", "ConnectionStrings__Shop");
    assert!(controller.copy_database_for(&fix).unwrap_err().contains("has its own copy already"));
    controller.use_shared_database().unwrap();
    assert!(controller.worktree_vars("orders").is_empty() && !controller.used_databases()[0].copy);
    assert!(controller.use_shared_database().is_err());
    controller.use_database_copy().unwrap();
    assert_eq!(controller.worktree_vars("orders").len(), 1);
}

#[tokio::test]
async fn worktree_env_comes_only_in_a_linked_worktree_after_the_slot_and_under_the_start_sheet() {
    let temp = TempDir::new("worktree-db-env");
    let (mut controller, _events) = controller(&temp, json!({}));
    let env = json!({ "*": { "Jobs__Enabled": "false" }, "orders": { "Cache__Prefix": "wt{slot}-{worktree}" } });
    controller.project.worktree_env = serde_json::from_value(env).unwrap();
    assert!(controller.worktree_vars("orders").is_empty(), "nothing in the main checkout");
    let main = controller.root.clone();
    let fix = temp.join("wt-env");
    git(&main, &["worktree", "add", "-q", "-b", "env", &fix.display().to_string()]);
    controller.set_root(&fix);
    let vars = controller.worktree_vars("orders");
    assert!(vars.contains(&("Cache__Prefix".into(), "wt1-wt-env".into())), "{vars:?}");
    assert!(vars.contains(&("Jobs__Enabled".into(), "false".into())), "{vars:?}");
    let (orders, _) = args(&controller, "orders");
    let urls = orders.iter().position(|arg| arg == "--urls");
    let jobs = orders.iter().position(|arg| arg == "Jobs__Enabled=false").expect("an -e");
    assert!(urls.is_none_or(|urls| jobs < urls), "{orders:?}");
    controller.set_env_override("orders", "Jobs__Enabled", "true", false);
    let (orders, _) = args(&controller, "orders");
    assert!(orders.contains(&"Jobs__Enabled=true".to_string()) && !orders.contains(&"Jobs__Enabled=false".to_string()));
}

#[tokio::test]
async fn a_removed_worktrees_copy_is_offered_to_drop_and_its_record_goes_with_it() {
    let temp = TempDir::new("worktree-db-drop");
    let (mut controller, mut rx) = controller(&temp, json!({}));
    let sql = use_secrets(&temp, &mut controller);
    let gone = temp.join("repo-gone");
    let dir = crate::run::worktrees::linked_state_folder(&controller.state_dir, &gone);
    let record = Record {
        server: ".".into(),
        source: "Shop".into(),
        copy: LEFT_BEHIND.into(),
        keys: vec!["ConnectionStrings:Shop".into()],
        active: true,
        made: String::new(),
    };
    record.save(&dir).unwrap();
    controller.copy_left_behind(&gone);
    assert_eq!(controller.worktree_db.left.as_ref().map(|(_, left)| left.copy.as_str()), Some(LEFT_BEHIND));
    controller.drop_worktree_copy(&gone).unwrap();
    done(&mut rx, &mut controller).await;
    assert!(sql.asked.lock().unwrap().iter().any(|text| text.contains(&format!("DROP DATABASE [{LEFT_BEHIND}]"))));
    assert_eq!(Record::load(&dir), None, "its record goes with it");
}
