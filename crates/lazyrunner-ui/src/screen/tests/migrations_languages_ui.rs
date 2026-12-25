//! The migrations view and an agent's calls for a command app's migrations (#95): Django's and Alembic's beside EF
//! Core's, what a yes says of each, and that an agent gives the same yes and has the database looked at first too.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lazyrunner_core::profile::App;
use lazyrunner_core::run::child::Spec;
use lazyrunner_core::run::migration_tools::{self, Set, Tool};
use lazyrunner_core::run::migrations::{Context, Status as Checked};
use lazyrunner_core::run::tools::{Commands, ServerCommand, Tools};
use lazyrunner_core::testing::write;
use serde_json::json;

use super::{Screen, agent, screen, with_shop};
use crate::screen::Overlay;

const PLAN: &str = "\
[X]  auth.0001_initial
[X]  orders.0001_initial ... (auth.0001_initial)
[X]  billing.0001_initial ... (auth.0001_initial)
[X]  orders.0002_currency ... (orders.0001_initial)
[ ]  billing.0002_fees ... (billing.0001_initial)
[ ]  orders.0003_notes ... (orders.0002_currency)
";
const DJANGO: &str = "orders:django";

/// The sample's Orders as if it were Django's, checked: its currency and notes migrations are files.
fn django(screen: &mut Screen) {
    let folder = screen.temp.join("shop");
    let adds = "migrations.AddField(model_name='order', name='currency', field=models.CharField())";
    write(folder.join("orders/migrations/0002_currency.py"), adds);
    let listed = migration_tools::read(Tool::Django, &[PLAN.lines().map(String::from).collect()]).unwrap();
    let links = migration_tools::with_files(Tool::Django, &folder, listed.links);
    let command = vec!["python".into(), "manage.py".into()];
    let set = Set { tool: Tool::Django, command, database: "Orders's database".into(), links };
    let mut context = Context::of_tool("orders", "django", folder, set);
    (context.items, context.status) = (listed.items, Checked::Ok);
    (context.checked_at, context.db) = (Some(jiff::ZonedDateTime::now()), "Orders's database".into());
    screen.controller.contexts.get_or_insert_with(Vec::new).push(context);
    screen.ui.overlay = Some(Overlay::Migrations { index: 0, picking: None });
}

/// Answers every question with the same plan, and remembers the questions.
struct Answers {
    folder: std::path::PathBuf,
    plan: String,
    asked: Mutex<Vec<String>>,
}

impl Commands for Answers {
    fn server(&self, root: &Path, app: &App, active: &[App]) -> anyhow::Result<ServerCommand> {
        Tools.server(root, app, active)
    }

    fn build(&self, root: &Path, project: &str) -> Spec {
        Tools.build(root, project)
    }

    fn npm_ci(&self, dir: &Path) -> anyhow::Result<Spec> {
        Tools.npm_ci(dir)
    }

    fn migrations(&self, _: &Path, _: &App, words: &[String]) -> anyhow::Result<Spec> {
        self.asked.lock().unwrap().push(words.join(" "));
        write(self.folder.join("plan.txt"), &self.plan);
        let (program, args) =
            if cfg!(windows) { ("cmd", ["/C", "type plan.txt"]) } else { ("sh", ["-c", "cat plan.txt"]) };
        let args = args.map(Into::into).to_vec();
        Ok(Spec { program: program.into(), args, dir: self.folder.clone(), env: Vec::new() })
    }
}

async fn settle(screen: &mut Screen) {
    while screen.controller.migrations_active() {
        let event = tokio::time::timeout(Duration::from_secs(30), screen.events.recv()).await.unwrap().unwrap();
        screen.controller.handle(event);
    }
}

#[tokio::test]
async fn djangos_migrations_are_a_context_that_names_the_apps_own_database() {
    let mut screen = screen("migrations-django", json!({ "reducedMotion": true }));
    django(&mut screen);
    let frame = screen.frame();
    assert!(frame.contains("4 applied · 2 pending"), "{frame}");
    assert!(frame.contains("database is here · Orders's database"), "{frame}");
    assert!(frame.contains("manage.py runs in the app's folder") && !frame.contains("dotnet ef"), "{frame}");
    screen.press("u");
    let frame = screen.frame();
    assert!(frame.contains("Apply the pending migrations to Orders's database?"), "{frame}");
    assert!(frame.contains("billing.0002_fees, orders.0003_notes"), "{frame}");
}

#[tokio::test]
async fn going_back_names_only_what_it_takes_and_says_it_can_lose_data() {
    let mut screen = screen("migrations-django-back", json!({ "reducedMotion": true }));
    django(&mut screen);
    screen.press("l k k k k");
    assert!(screen.frame().contains("◂ reverts 1 - may lose data"), "{}", screen.frame());
    screen.press("m");
    let frame = screen.frame();
    let asked = "Revert 1 migration of django on Orders's database, back to orders.0001_initial?";
    assert!(frame.contains(asked), "not billing's, which doesn't need it: {frame}");
    assert!(frame.contains("Django unapplies them - that can drop tables, columns and the data in them."), "{frame}");
    assert!(frame.contains("Likely to lose data: orders.0002_currency"), "{frame}");
    screen.press("n l");
    assert!(!screen.controller.migrations_active(), "no is no");
}

#[tokio::test]
async fn going_on_takes_only_what_the_chosen_one_needs() {
    let mut screen = screen("migrations-django-on", json!({ "reducedMotion": true }));
    django(&mut screen);
    screen.press("l m");
    let frame = screen.frame();
    assert!(frame.contains("Apply 1 migration of django to Orders's database, up to orders.0003_notes?"), "{frame}");
    assert!(!frame.contains("Their Down() runs"));
}

#[tokio::test]
async fn both_kinds_at_once_are_each_applied_to_their_own_database() {
    let mut screen = screen("migrations-both", json!({ "reducedMotion": true }));
    with_shop(&mut screen, &[("20260101000000_Init", true), ("20260301000000_Invoices", false)]);
    django(&mut screen);
    screen.press("U");
    let frame = screen.frame();
    assert!(frame.contains("Apply the pending migrations to their databases?"), "{frame}");
    assert!(frame.contains("ShopDbContext: 1 pending on ShopLocal @ localhost - Invoices"), "{frame}");
    assert!(frame.contains("django: 2 pending on Orders's database - "), "{frame}");
}

#[tokio::test]
async fn a_yes_isnt_taken_for_another_move_than_the_box_named() {
    let mut screen = screen("migrations-box-stale", json!({ "reducedMotion": true }));
    django(&mut screen);
    screen.press("l k m");
    assert!(screen.frame().contains("up to billing.0002_fees?"), "{}", screen.frame());
    // A check that was under way ends while the box is open: the database is further, so the same target is a way back.
    let context = &mut screen.controller.contexts.as_mut().unwrap()[0];
    for item in &mut context.items {
        item.applied = Some(true);
    }
    screen.press("y");
    assert!(!screen.controller.migrations_active(), "nothing runs");
    assert!(screen.last_log().contains("has moved since you were asked, so nothing was run"), "{}", screen.last_log());
}

#[tokio::test]
async fn after_a_failed_move_the_rail_shows_what_the_new_list_says() {
    use lazyrunner_core::run::migrations::Run;
    let mut screen = screen("migrations-half", json!({ "reducedMotion": true }));
    django(&mut screen);
    let context = &mut screen.controller.contexts.as_mut().unwrap()[0];
    // Two to apply; one line came, and the tool died before it named the second: the list says the first is applied.
    context.items[4].applied = Some(true);
    let planned = vec!["billing.0002_fees".to_string(), "orders.0003_notes".into()];
    let ended = Some((screen.ui.now, Some("ValueError: no such currency".to_string())));
    let from = Some("orders.0002_currency".to_string());
    context.run = Some(Run { from, back: false, planned, began: vec![screen.ui.now], ended });
    let frame = screen.frame();
    assert!(frame.contains("5 applied · 1 pending"), "{frame}");
    let applied = frame.lines().find(|line| line.contains("billing.0002_fees") && line.contains('│')).unwrap();
    assert!(applied.contains('●') && !applied.contains('✗'), "it's applied: {frame}");
    let failed = super::line_with(&frame, "✗ ValueError: no such currency");
    assert!(failed.contains("orders.0003_notes") && failed.contains('○'), "{frame}");
}

#[tokio::test]
async fn an_agent_gives_the_same_yes_for_every_move_of_a_tools() {
    let mut screen = screen("migrations-agent", json!({}));
    django(&mut screen);
    let on = agent(&mut screen, "apply_migrations", json!({ "context": "django" }), None);
    assert_eq!(on["code"], "needs_confirm", "{on}");
    let said = on["error"].as_str().unwrap();
    assert!(said.contains("applying 2 (billing.0002_fees, orders.0003_notes) to Orders's database"), "{said}");
    let back = json!({ "context": DJANGO, "to": "orders.0001_initial" });
    let back = agent(&mut screen, "apply_migrations", back, None);
    assert_eq!(back["code"], "needs_confirm", "{back}");
    let said = back["error"].as_str().unwrap();
    assert!(said.contains("reverting 1 (orders.0002_currency) on") && said.contains("can drop tables"), "{said}");
    assert!(!screen.controller.migrations_active(), "nothing was asked of Django");
}

#[tokio::test]
async fn an_agents_move_has_the_database_looked_at_first_as_a_persons_does() {
    for by_agent in [true, false] {
        let mut screen = screen(&format!("migrations-look-{by_agent}"), json!({ "reducedMotion": true }));
        django(&mut screen);
        let folder = screen.temp.join("answers");
        std::fs::create_dir_all(&folder).unwrap();
        let plan = PLAN.replace("[ ]", "[X]"); // someone applied the rest since
        let answers = Arc::new(Answers { folder, plan, asked: Mutex::default() });
        screen.controller.answer_with(answers.clone());
        if by_agent {
            let yes = json!({ "context": "django", "to": "orders.0003_notes", "confirm": true });
            let moved = agent(&mut screen, "apply_migrations", yes, None);
            assert_eq!(moved["ok"], true, "{moved}");
        } else {
            screen.press("l m y");
        }
        settle(&mut screen).await;
        let asked = answers.asked.lock().unwrap().clone();
        assert_eq!(asked, ["python manage.py showmigrations --plan --verbosity 2"], "only looked at");
        let log = screen.controller.log.iter().any(|entry| entry.text.contains("has moved since it was checked"));
        assert!(log && screen.controller.context(DJANGO).unwrap().pending().is_empty());
    }
}

#[tokio::test]
async fn an_agent_sees_a_failed_check_as_an_error_with_nothing_applied_or_pending() {
    let mut screen = screen("migrations-agent-error", json!({}));
    django(&mut screen);
    let folder = screen.temp.join("answers");
    std::fs::create_dir_all(&folder).unwrap();
    let plan = "nothing it can read\n".to_string();
    screen.controller.answer_with(Arc::new(Answers { folder, plan, asked: Mutex::default() }));
    screen.controller.list_migrations(None);
    settle(&mut screen).await;
    let seen = agent(&mut screen, "migrations", json!({}), None);
    let context = &seen["result"]["contexts"][0];
    assert_eq!((&context["status"], &context["applied"]), (&json!("error"), &json!(0)), "{seen}");
    assert!(context["error"].as_str().unwrap().contains("printed no list"), "{seen}");
    let refused = agent(&mut screen, "apply_migrations", json!({ "context": "django", "confirm": true }), None);
    assert_eq!(refused["code"], "not_checked", "{refused}");
}
