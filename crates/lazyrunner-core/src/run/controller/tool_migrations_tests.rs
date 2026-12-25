//! A command app's migrations moved by a controller, a stand-in answering in the place of Alembic and Django: what
//! it's asked, in what order, and that nothing runs on a database other than the one a yes was given for.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

use super::Controller;
use super::tests::controller;
use crate::profile::{App, Found, ProfileDirs, REPO_PROFILE_FILE, Source, resolve};
use crate::run::Event;
use crate::run::child::Spec;
use crate::run::migrations::{Context, Status};
use crate::run::tools::{Commands, ServerCommand};
use crate::testing::{TempDir, write};

const DJANGO: &str = "shop:django";
const NAMES: [&str; 3] = ["0001_initial", "0002_currency", "0003_notes"];
const REFUSED: &str = "django.db.utils.InterfaceError: could not connect to postgresql://shop:hunter2@db/shop";

/// How the stand-in's database is: how many of its migrations are applied, how many a move gets through before it
/// fails (none: all), whether it can be reached, what it was asked.
struct Database {
    applied: usize,
    fails_after: Option<usize>,
    reached: bool,
    asked: Vec<Vec<String>>,
}

struct Tool {
    folder: PathBuf,
    database: Mutex<Database>,
}

impl Tool {
    /// Its answer to these words, and what it exits with.
    fn answer(&self, words: &[String]) -> (String, i32) {
        let mut database = self.database.lock().unwrap();
        database.asked.push(words.to_vec());
        if !database.reached {
            return (format!("Traceback (most recent call last):\n{REFUSED}\n"), 1);
        }
        match words[0].as_str() {
            "--version" => ("alembic 1.4.2\n".into(), 0),
            "showmigrations" => (plan(database.applied), 0),
            "migrate" => {
                let wanted = words.get(3).and_then(|name| NAMES.iter().position(|each| each == name));
                let to = wanted.map_or(NAMES.len(), |at| at + 1);
                database.applied = database.fails_after.map_or(to, |some| (database.applied + some).min(to));
                match database.fails_after {
                    Some(_) => ("  Applying orders.0002_currency... OK\nValueError: no such currency\n".into(), 1),
                    None => ("Running migrations:\n  Applying orders.0002_currency... OK\n".into(), 0),
                }
            }
            other => panic!("asked for {other}"),
        }
    }
}

fn plan(applied: usize) -> String {
    let row = |(at, name): (usize, &&str)| {
        let mark = if at < applied { "X" } else { " " };
        let after = if at == 0 { String::new() } else { format!(" ... (orders.{})", NAMES[at - 1]) };
        format!("[{mark}]  orders.{name}{after}\n")
    };
    NAMES.iter().enumerate().map(row).collect()
}

fn shell(script: String, dir: &Path) -> Spec {
    let (program, flag) = if cfg!(windows) { ("cmd", "/C") } else { ("sh", "-c") };
    Spec { program: program.into(), args: vec![flag.into(), script.into()], dir: dir.to_path_buf(), env: Vec::new() }
}

impl Commands for Tool {
    fn server(&self, root: &Path, app: &App, _: &[App]) -> anyhow::Result<ServerCommand> {
        Ok(ServerCommand { spec: shell("exit 0".into(), root), label: app.name.clone(), script: None })
    }

    fn build(&self, root: &Path, _: &str) -> Spec {
        shell("exit 0".into(), root)
    }

    fn npm_ci(&self, dir: &Path) -> anyhow::Result<Spec> {
        Ok(shell("exit 0".into(), dir))
    }

    fn migrations(&self, _: &Path, _: &App, words: &[String]) -> anyhow::Result<Spec> {
        let (text, code) = self.answer(&words[1..]);
        let count = self.database.lock().unwrap().asked.len();
        write(self.folder.join(format!("{count}.txt")), &text);
        let show = if cfg!(windows) { "type" } else { "cat" };
        let and = if cfg!(windows) { "&" } else { ";" };
        Ok(shell(format!("{show} {count}.txt {and} exit {code}"), &self.folder))
    }
}

fn app(root: &Path, migrations: Value) -> App {
    let app = json!({ "key": "shop", "name": "Shop", "type": "python", "cwd": "services/shop", "run": "serve", "migrations": migrations });
    let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "watch": ["."], "apps": [app] });
    let path = root.join("services").join(REPO_PROFILE_FILE);
    write(&path, &profile.to_string());
    let dirs = ProfileDirs { user: root.join("none"), bundled: root.join("none"), only: None };
    let found = Found { path, source: Source::Repo, root: Some(root.to_path_buf()) };
    resolve(&found, &dirs).unwrap().apps.remove(0)
}

struct Shop {
    controller: Controller,
    events: UnboundedReceiver<Event>,
    tool: Arc<Tool>,
}

impl Shop {
    fn new(temp: &TempDir, tool: &str) -> Self {
        let (mut controller, events) = controller(temp, json!({}));
        let folder = temp.join("answers");
        std::fs::create_dir_all(&folder).unwrap();
        let database = Database { applied: 1, fails_after: None, reached: true, asked: Vec::new() };
        let stand_in = Arc::new(Tool { folder, database: Mutex::new(database) });
        controller.answer_with(stand_in.clone());
        controller.apps = vec![app(&controller.root, json!({ "tool": tool, "command": "tool" }))];
        Self { controller, events, tool: stand_in }
    }

    /// Checked, with what it was asked for that forgotten.
    async fn checked(temp: &TempDir) -> Self {
        let mut shop = Self::new(temp, "django");
        assert!(shop.controller.reload_migrations());
        shop.settle().await;
        shop.asked();
        shop
    }

    fn database(&self, change: impl FnOnce(&mut Database)) {
        change(&mut self.tool.database.lock().unwrap());
    }

    fn asked(&self) -> Vec<String> {
        let asked = std::mem::take(&mut self.tool.database.lock().unwrap().asked);
        asked.iter().map(|words| words.join(" ")).collect()
    }

    async fn settle(&mut self) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        while self.controller.migrations_active() {
            match tokio::time::timeout_at(deadline, self.events.recv()).await {
                Ok(Some(event)) => self.controller.handle(event),
                _ => panic!("timed out; the log:\n{}", self.log()),
            }
        }
    }

    async fn migrate(&mut self, target: Option<&str>) {
        self.controller.migrate(DJANGO, target.map(String::from), "moved".into());
        self.settle().await;
    }

    fn context(&self) -> &Context {
        self.controller.context(DJANGO).unwrap()
    }

    fn log(&self) -> String {
        self.controller.log.iter().map(|entry| format!("{}\n", entry.text)).collect()
    }
}

const LIST: &str = "showmigrations --plan --verbosity 2";

#[tokio::test]
async fn a_command_apps_migrations_are_found_without_asking_its_tool() {
    let temp = TempDir::new("tool-found");
    let mut shop = Shop::new(&temp, "django");
    assert!(shop.controller.open_migrations());
    assert_eq!((shop.context().status, shop.context().name.as_str()), (Status::Idle, "django"));
    assert_eq!(shop.asked(), Vec::<String>::new(), "nothing runs until it's to be checked");
    shop.controller.list_migrations(None);
    shop.settle().await;
    assert_eq!(shop.asked(), [LIST]);
    let context = shop.context();
    assert_eq!((context.pending().len(), context.current(), context.db.as_str()), (2, Some(0), "Shop's database"));
}

#[tokio::test]
async fn a_move_lists_first_and_lists_again_after_it() {
    let temp = TempDir::new("tool-move");
    let mut shop = Shop::checked(&temp).await;
    shop.migrate(None).await;
    assert_eq!(shop.asked(), [LIST, "migrate --noinput", LIST]);
    assert!(shop.context().pending().is_empty() && shop.log().contains("✓ django on Shop's database: moved"));
    shop.migrate(Some("orders.0002_currency")).await;
    assert_eq!(shop.asked(), [LIST, "migrate --noinput orders 0002_currency", LIST], "back");
    assert_eq!(shop.context().current(), Some(1));
}

#[tokio::test]
async fn a_database_that_moved_since_it_was_checked_isnt_touched() {
    let temp = TempDir::new("tool-moved");
    let mut shop = Shop::checked(&temp).await;
    shop.database(|database| database.applied = 3);
    // Agreed to as going on to the second one; from where it is now the same words would go back.
    shop.migrate(Some("orders.0002_currency")).await;
    assert_eq!(shop.asked(), [LIST], "only looked at");
    assert!(
        shop.log().contains("Shop's database has moved since it was checked, so nothing was run"),
        "{}",
        shop.log()
    );
    let context = shop.context();
    assert_eq!((context.status, context.pending().len(), context.run.is_none()), (Status::Ok, 0, true));
}

#[tokio::test]
async fn a_move_that_fails_says_so_and_shows_where_it_left_the_database() {
    let temp = TempDir::new("tool-failed");
    let mut shop = Shop::checked(&temp).await;
    shop.database(|database| database.fails_after = Some(1));
    shop.migrate(None).await;
    assert_eq!(shop.asked(), [LIST, "migrate --noinput", LIST]);
    let context = shop.context();
    assert_eq!((context.pending().len(), context.current()), (1, Some(1)), "as it is now, half way");
    assert_eq!(context.run.as_ref().unwrap().failure(), Some("ValueError: no such currency"));
    let log = shop.log();
    assert!(log.contains("✗ Migrating django failed: ValueError: no such currency"), "{log}");
    assert!(!log.contains("before it moved anything"), "it had begun: {log}");
}

#[tokio::test]
async fn after_a_move_a_database_that_cant_be_read_shows_no_old_list() {
    let temp = TempDir::new("tool-lost");
    let mut shop = Shop::checked(&temp).await;
    shop.database(|database| database.fails_after = Some(1));
    shop.controller.migrate(DJANGO, None, "moved".into());
    while shop.tool.database.lock().unwrap().asked.len() < 2 {
        let event = tokio::time::timeout(Duration::from_secs(30), shop.events.recv()).await.unwrap().unwrap();
        shop.controller.handle(event);
    }
    shop.database(|database| database.reached = false);
    shop.settle().await;
    let context = shop.context();
    assert_eq!((context.status, context.items.len()), (Status::Error, 0), "not the list of before the move");
    let said = &context.error;
    assert!(said.contains("the move failed (ValueError: no such currency)") && said.contains("isn't known"), "{said}");
    assert!(!format!("{}{said}{:?}", shop.log(), context.output).contains("hunter2"), "no password anywhere");
}

#[tokio::test]
async fn a_move_stopped_by_closing_lazyrunner_leaves_no_check_for_the_next_run() {
    let temp = TempDir::new("tool-stopped");
    let mut shop = Shop::checked(&temp).await;
    let kept = |shop: &Shop| {
        let saved = std::fs::read_to_string(shop.controller.own_dir.join("migrations.json")).unwrap();
        saved.contains("0002_currency")
    };
    assert!(kept(&shop));
    shop.controller.migrate(DJANGO, None, "moved".into());
    assert!(kept(&shop), "still true while it only looks");
    while shop.tool.database.lock().unwrap().asked.len() < 2 {
        let event = tokio::time::timeout(Duration::from_secs(30), shop.events.recv()).await.unwrap().unwrap();
        shop.controller.handle(event);
    }
    shop.controller.stop_migrations();
    assert!(!kept(&shop), "how far it came isn't known");
}

#[tokio::test]
async fn a_tool_that_cant_be_asked_moves_nothing_and_isnt_up_to_date() {
    let temp = TempDir::new("tool-refused");
    let mut shop = Shop::checked(&temp).await;
    shop.database(|database| database.reached = false);
    shop.migrate(None).await;
    assert_eq!(shop.asked(), [LIST]);
    let context = shop.context();
    assert_eq!((context.status, context.items.len()), (Status::Error, 0));
    assert!(context.error.contains("shop:***@db/shop"), "{}", context.error);
    assert!(
        shop.log().contains("✗ Migrating django failed before it moved anything: django.db.utils"),
        "{}",
        shop.log()
    );
}

#[tokio::test]
async fn an_old_alembic_is_asked_its_version_and_nothing_more() {
    let temp = TempDir::new("tool-old");
    let mut shop = Shop::new(&temp, "alembic");
    shop.controller.reload_migrations();
    shop.settle().await;
    assert_eq!(shop.asked(), ["--version"]);
    let context = shop.controller.context("shop:alembic").unwrap();
    assert!(context.status == Status::Error && context.error.contains("1.4.3 or later is needed"), "{}", context.error);
}

#[tokio::test]
async fn the_next_run_shows_the_last_check_and_knows_what_a_move_takes_with_it() {
    let temp = TempDir::new("tool-kept");
    let shop = Shop::checked(&temp).await;
    let own_dir = shop.controller.own_dir.clone();
    let mut next = Shop::new(&temp, "django");
    next.controller.own_dir = own_dir;
    assert!(next.controller.open_migrations());
    assert_eq!((next.context().status, next.context().pending().len()), (Status::Ok, 2));
    assert_eq!(next.context().moves(2), Some((false, vec![1, 2])));
    assert_eq!(next.asked(), Vec::<String>::new());
}
