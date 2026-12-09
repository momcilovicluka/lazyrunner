//! The worktree list's databases (#36, 1.159.0): two checkouts on one database say so on both rows with an amber line
//! between them that pulses once as sharing appears, and `· migrations differ` when theirs do; a copy under way fills a
//! bar, collapses into a `⧉ copy` chip that pops in, and dissolves when it goes - none of it moving with reduced
//! motion. `c` on the main checkout says why not; a removed worktree's copy is offered to drop with `y` only; the new
//! worktree's form offers share or copy; `get_status` names each app's database and who shares it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lazyrunner_core::changelog::VERSION;
use lazyrunner_core::run::Event;
use lazyrunner_core::run::database_files::Progress;
use lazyrunner_core::run::instances;
use lazyrunner_core::run::worktree_db::{self as db, Record};
use lazyrunner_core::run::worktrees::{self, News, Worktree};
use lazyrunner_core::testing::other_lazyrunner;
use serde_json::json;

use super::super::Overlay;
use super::super::worktree_db as list_db;
use super::{Screen, Silent, agent, screen};

const WIDE: (u16, u16) = (170, 24);
const FIX: &str = "/work/sample-fix";
const SECRETS: &str =
    "{\n  \"ConnectionStrings:Shop\": \"Server=localhost;Database=Shop;Trusted_Connection=True\"\n}\n";

fn worktree(path: &Path, branch: &str) -> Worktree {
    Worktree { path: path.into(), head: "1a2b3c4d".into(), branch: Some(branch.into()), ..Worktree::default() }
}

/// The list open on this checkout and `FIX`, the apps on Shop; another lazyrunner on `FIX` using `theirs`.
fn opened(label: &str, config: serde_json::Value, theirs: &str) -> Screen {
    let mut screen = screen(label, config);
    let path = screen.temp.join("secrets.json");
    std::fs::write(&path, SECRETS).unwrap();
    screen.controller.use_sql(Arc::new(Silent), Arc::new(Silent), path);
    let state_dir = screen.controller.paths().state_dir.clone();
    let there = other_lazyrunner(&state_dir, (FIX, &screen.controller.project.id, VERSION), &[]);
    instances::set_databases(&state_dir, there.pid, vec![db::identity("(local)", theirs)], None).unwrap();
    screen.press("Alt+w");
    let worktrees = vec![worktree(&screen.controller.root.clone(), "main"), worktree(Path::new(FIX), "fix/login")];
    let generation = screen.controller.worktrees.generation;
    let news = News::Listed { worktrees: Some(worktrees), free: None };
    screen.controller.handle(Event::Worktrees { generation, news });
    screen.controller.read_instances(Duration::ZERO);
    screen
}

/// The worktree's row: the one its icon and name begin.
fn row(frame: &str, name: &str) -> String {
    let named = format!("⑂ {name} ");
    frame.lines().find(|line| line.contains(&named)).unwrap_or_default().to_string()
}

fn tick(screen: &mut Screen) {
    list_db::tick(&mut screen.ui, &mut screen.controller);
}

fn record_dir(screen: &Screen, root: &str) -> PathBuf {
    let project = screen.controller.paths().project_state(&screen.controller.project.id).unwrap();
    worktrees::linked_state_folder(&project, Path::new(root))
}

fn record(active: bool) -> Record {
    let keys = vec!["ConnectionStrings:Shop".to_string()];
    Record {
        server: "localhost".into(),
        source: "Shop".into(),
        copy: "Shop_sample-fix".into(),
        keys,
        active,
        made: String::new(),
    }
}

#[tokio::test]
async fn two_checkouts_on_one_database_say_so_with_an_amber_line_and_when_migrations_differ() {
    let mut screen = opened("worktree-db-shares", json!({}), "Shop");
    tick(&mut screen);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(row(&frame, "sample-fix").contains("shares Shop with main"), "{frame}");
    assert!(row(&frame, "sample").contains("shares Shop with sample-fix"), "both rows: {frame}");
    assert!(row(&frame, "sample").contains("┌⑂") && row(&frame, "sample-fix").contains("└⑂"), "the line: {frame}");
    assert!(!frame.contains("migrations differ"), "{frame}");
    screen.controller.worktree_db.fingerprint = Some("aaaa".into());
    let state_dir = screen.controller.paths().state_dir.clone();
    let pid = screen.controller.other_instances().first().map(|other| other.pid).unwrap();
    instances::set_databases(&state_dir, pid, vec![db::identity("localhost", "SHOP")], Some("bbbb".into())).unwrap();
    screen.controller.read_instances(Duration::ZERO);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(row(&frame, "sample-fix").contains("· migrations differ"), "{frame}");
    let status = agent(&mut screen, "status", json!({}), None);
    let databases = &status["result"]["apps"][0]["databases"][0];
    assert_eq!(databases["name"], "Shop", "{status}");
    assert_eq!((databases["copy"].clone(), databases["shared_with"].clone()), (json!(false), json!(["sample-fix"])));
    insta::assert_snapshot!("worktree_db_shares", frame);
}

#[tokio::test]
async fn a_database_of_its_own_neither_shares_nor_draws_the_line() {
    let mut screen = opened("worktree-db-apart", json!({}), "Shop_other");
    tick(&mut screen);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(!frame.contains("shares") && !frame.contains("┌⑂"), "{frame}");
    assert!(screen.controller.shared_database_note().is_none());
    let status = agent(&mut screen, "status", json!({}), None);
    assert_eq!(status["result"]["apps"][0]["databases"][0]["shared_with"], json!([]), "{status}");
}

#[tokio::test]
async fn sharing_that_appears_while_the_list_shows_pulses_its_line_once() {
    let mut screen = opened("worktree-db-pulse", json!({}), "Shop_other");
    screen.ui.motion.enabled = true;
    tick(&mut screen);
    assert!(!list_db::animating(&screen.ui, &screen.controller));
    let state_dir = screen.controller.paths().state_dir.clone();
    let pid = screen.controller.other_instances().first().map(|other| other.pid).unwrap();
    instances::set_databases(&state_dir, pid, vec![db::identity(".", "Shop")], None).unwrap();
    screen.controller.read_instances(Duration::ZERO);
    tick(&mut screen);
    assert!(list_db::animating(&screen.ui, &screen.controller), "the pulse");
    screen.ui.now += Duration::from_millis(250);
    assert!(!list_db::animating(&screen.ui, &screen.controller), "once, then it stays");
    assert!(screen.render(WIDE.0, WIDE.1).contains("┌⑂"));
}

#[tokio::test]
async fn a_copy_fills_a_bar_collapses_into_a_chip_that_pops_and_dissolves_when_it_goes() {
    let mut screen = opened("worktree-db-copy", json!({}), "Shop_other");
    screen.ui.motion.enabled = true;
    tick(&mut screen);
    screen.render(WIDE.0, WIDE.1);
    screen.ui.now += Duration::from_secs(1);
    let restoring = Progress { share: Some(0.5), restoring: true, ..Progress::default() };
    screen.controller.pretend_worktree_copy(Path::new(FIX), screen.ui.now, restoring);
    tick(&mut screen);
    let frame = screen.render(WIDE.0, WIDE.1);
    let copying = row(&frame, "sample-fix");
    assert!(copying.contains("copying") && copying.contains("75%") && copying.contains('█'), "{frame}");
    assert!(list_db::animating(&screen.ui, &screen.controller), "the highlight runs");

    record(true).save(&record_dir(&screen, FIX)).unwrap();
    screen.controller.db_work = None;
    screen.controller.read_copies(Duration::ZERO);
    tick(&mut screen);
    let collapsing = row(&screen.render(WIDE.0, WIDE.1), "sample-fix");
    assert!(!collapsing.contains("copying") && !collapsing.contains("⧉ copy"), "the bar collapses: {collapsing}");
    screen.ui.now += Duration::from_millis(120);
    assert!(list_db::animating(&screen.ui, &screen.controller), "the chip pops");
    screen.ui.now += Duration::from_millis(100);
    assert!(!list_db::animating(&screen.ui, &screen.controller));
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(row(&frame, "sample-fix").contains("⧉ copy"), "{frame}");
    insta::assert_snapshot!("worktree_db_copy", frame);

    record(false).save(&record_dir(&screen, FIX)).unwrap();
    screen.controller.read_copies(Duration::ZERO);
    tick(&mut screen);
    assert!(list_db::animating(&screen.ui, &screen.controller), "it dissolves");
    assert!(row(&screen.render(WIDE.0, WIDE.1), "sample-fix").contains("⧉ copy"), "still fading");
    screen.ui.now += Duration::from_millis(200);
    tick(&mut screen);
    assert!(!list_db::animating(&screen.ui, &screen.controller));
    assert!(!row(&screen.render(WIDE.0, WIDE.1), "sample-fix").contains("⧉"), "gone");
}

#[tokio::test]
async fn with_reduced_motion_the_chip_shows_in_place() {
    let mut screen = opened("worktree-db-still", json!({ "reducedMotion": true }), "Shop_other");
    screen.ui.motion.enabled = true;
    tick(&mut screen);
    record(true).save(&record_dir(&screen, FIX)).unwrap();
    screen.controller.read_copies(Duration::ZERO);
    tick(&mut screen);
    assert!(!list_db::animating(&screen.ui, &screen.controller));
    assert!(row(&screen.render(WIDE.0, WIDE.1), "sample-fix").contains("⧉ copy"));
}

#[tokio::test]
async fn c_on_the_main_checkout_says_it_gets_no_copy() {
    let mut screen = opened("worktree-db-main", json!({}), "Shop_other");
    screen.press("c");
    assert!(screen.last_log().contains("main checkout"), "{}", screen.last_log());
    assert!(screen.controller.copying().is_none());
}

#[tokio::test]
async fn a_removed_worktrees_copy_is_offered_to_drop_and_enter_keeps_it() {
    let mut screen = opened("worktree-db-drop", json!({}), "Shop_other");
    screen.controller.worktree_db.left = Some((PathBuf::from(FIX), record(true)));
    tick(&mut screen);
    assert!(matches!(screen.ui.overlay, Some(Overlay::Confirm(_))));
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("Drop sample-fix's database copy too?") && frame.contains("Enter / Esc no"), "{frame}");
    screen.press("Enter");
    assert!(!matches!(screen.ui.overlay, Some(Overlay::Confirm(_))), "Enter keeps it");
    assert!(screen.controller.db_work.is_none(), "nothing dropped");
}

#[tokio::test]
async fn the_new_worktrees_form_shares_the_database_until_space_says_copy() {
    let mut screen = opened("worktree-db-form", json!({}), "Shop_other");
    screen.press("n");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("database: (•) share main's   ( ) copy"), "{frame}");
    screen.press("Down Down Down Space");
    assert!(screen.render(WIDE.0, WIDE.1).contains("database: ( ) share main's   (•) copy"));
    screen.press("Down Up");
    assert!(screen.render(WIDE.0, WIDE.1).contains("(•) copy"), "round the fields and back");
}

#[tokio::test]
async fn the_palette_offers_no_copy_in_the_main_checkout() {
    let mut screen = opened("worktree-db-palette", json!({}), "Shop_other");
    assert!(list_db::actions(&screen.controller).is_empty());
    let refused = agent(&mut screen, "run_action", json!({ "key": "worktree-database-copy" }), None);
    assert!(refused["error"].as_str().is_some_and(|why| why.starts_with("no action")), "{refused}");
}

#[tokio::test]
async fn migrations_on_a_shared_database_name_the_other_worktree_and_an_agent_must_confirm() {
    let mut screen = opened("worktree-db-migrate", json!({ "reducedMotion": true }), "Shop");
    super::with_shop(&mut screen, &[("20260101000000_Init", true), ("20260301000000_Invoices", false)]);
    screen.press("u");
    let frame = screen.frame();
    assert!(frame.contains("Shared: Shop with sample-fix - migrations and test data here change"), "{frame}");
    screen.press("n");
    let refused = agent(&mut screen, "apply_migrations", json!({ "context": "ShopDbContext" }), None);
    assert_eq!(refused["code"], "shared_database", "{refused}");
    assert!(refused["error"].as_str().is_some_and(|why| why.contains("sample-fix")), "{refused}");
    let confirmed =
        agent(&mut screen, "apply_migrations", json!({ "context": "ShopDbContext", "confirm": true }), None);
    assert_eq!(confirmed["ok"], true, "{confirmed}");
}
