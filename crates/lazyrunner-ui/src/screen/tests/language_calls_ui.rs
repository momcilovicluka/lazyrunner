//! The stack map and the start sheet for a command app's own calls and its database (#94): what its HTTP client and its
//! SQL log said, what its packages declare, and what turns a silent client's log on.

use lazyrunner_core::json::field;
use lazyrunner_core::profile::{AppKind, Command, Ready, outgoing, preset};
use lazyrunner_core::run::app::Status;
use lazyrunner_core::run::{Event, Tag};
use serde_json::json;

use super::{Screen, agent, screen};

const WIDE: (u16, u16) = (160, 40);
/// Enough for the map to say more in its boxes.
const ROOMY: (u16, u16) = (200, 70);

/// The sample's first app as a Python one, with its preset's calls and database, whose requirements name psycopg.
fn python(label: &str) -> Screen {
    let mut screen = screen(label, json!({}));
    let preset = preset::bundled().into_iter().find(|preset| preset["id"] == "python").unwrap();
    let command = Command {
        tests: None,
        run: vec!["serve".into()],
        cwd: "python".into(),
        port: Some(47201),
        build: Vec::new(),
        install: Vec::new(),
        ready: Ready::Started,
        watch: Vec::new(),
        errors: Vec::new(),
        warnings: Vec::new(),
        frames: None,
        requests: Vec::new(),
        calls: outgoing::log(field(&preset, outgoing::CALLS)),
        database: outgoing::database(field(&preset, outgoing::DATABASE)),
        audit: None,
        preset: None,
        path: Vec::new(),
        tools: Vec::new(),
        compose: None,
        migrations: None,
        setup: Vec::new(),
        install_from: Vec::new(),
    };
    screen.controller.apps[0].kind = AppKind::Command(Box::new(command));
    screen.controller.states[0].status = Status::Running;
    screen.controller.root = screen.temp.join("shop");
    lazyrunner_core::testing::write(screen.controller.root.join("python/requirements.txt"), "psycopg[binary]\n");
    screen
}

fn print(screen: &mut Screen, line: &str) {
    let (key, generation) = (screen.controller.apps[0].key.clone(), screen.controller.states[0].generation);
    screen.controller.handle(Event::Output { tag: Tag::App { key, generation }, line: line.into() });
}

const CALL: &str = r#"INFO:httpx:HTTP Request: GET http://localhost:47202/invoices "HTTP/1.1 200 OK""#;
const SQL: &str = "2026-12-24 10:00:00,001 INFO sqlalchemy.engine.Engine [generated in 0.00021s] {}";

#[tokio::test]
async fn the_map_has_a_python_apps_calls_and_its_database_by_its_packages_then_its_log() {
    let mut screen = python("language-calls-map");
    screen.press("K");
    let map = screen.render(WIDE.0, WIDE.1);
    assert!(map.contains("its packages · no command seen yet"), "{map}");
    print(&mut screen, CALL);
    print(&mut screen, SQL);
    let map = screen.render(ROOMY.0, ROOMY.1);
    assert!(map.contains("Orders → Billing                    1/min"), "{map}");
    assert!(map.contains("1 commands/min") && !map.contains("1 commands/min ·"), "SQLAlchemy says no time: {map}");
    assert!(!map.contains("no command seen yet"), "{map}");
}

#[tokio::test]
async fn an_agents_stack_has_a_python_apps_calls_and_its_database() {
    let mut screen = python("language-calls-agent");
    let stack = agent(&mut screen, "stack", json!({}), None);
    let user = &stack["result"]["database"]["usedBy"][0];
    assert_eq!((user["app"].as_str(), user["commandsSeen"].as_bool()), (Some("orders"), Some(false)), "{stack}");
    print(&mut screen, CALL);
    print(&mut screen, SQL);
    let stack = agent(&mut screen, "stack", json!({}), None);
    let edges = stack["result"]["edges"].as_array().unwrap();
    let edge = edges.iter().find(|edge| edge["from"] == "orders" && edge["to"] == "billing").expect("its call");
    assert_eq!((edge["callsLastMinute"].as_u64(), edge["p95Ms"].is_null()), (Some(1), true), "{edge}");
    let user = &stack["result"]["database"]["usedBy"][0];
    assert_eq!((user["commandsLastMinute"].as_u64(), user["commandsSeen"].as_bool()), (Some(1), Some(true)), "{stack}");
}

#[tokio::test]
async fn the_start_sheet_says_what_turns_a_silent_clients_log_on_and_sets_nothing() {
    let mut screen = python("language-calls-sheet");
    let env = screen.controller.server_command("orders").map(|command| command.spec.env);
    let sheet = |screen: &mut Screen| {
        let answer = agent(screen, "sheet", json!({ "app": "orders" }), None);
        answer["result"]["text"].as_str().unwrap().to_string()
    };
    let text = sheet(&mut screen);
    assert!(text.contains("httpx: logging.basicConfig(level=logging.INFO)"), "{text}");
    assert!(text.contains("sqlalchemy: create_engine(..., echo=True)"), "{text}");
    assert_eq!(screen.controller.server_command("orders").map(|command| command.spec.env).ok(), env.ok());
    screen.press("x");
    screen.press("e");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("Calls · none in its log yet, what logs them:"), "{frame}");
    print(&mut screen, CALL);
    let text = sheet(&mut screen);
    assert!(!text.contains("httpx") && text.contains("sqlalchemy"), "its client logs now: {text}");
    print(&mut screen, SQL);
    assert!(!sheet(&mut screen).contains("sqlalchemy"));
}

#[tokio::test]
async fn an_app_without_a_database_isnt_told_how_to_log_its_commands() {
    let mut screen = python("language-calls-no-database");
    lazyrunner_core::testing::write(screen.controller.root.join("python/requirements.txt"), "httpx\n");
    let sheet = agent(&mut screen, "sheet", json!({ "app": "orders" }), None);
    let text = sheet["result"]["text"].as_str().unwrap();
    assert!(text.contains("httpx") && !text.contains("sqlalchemy"), "{text}");
}
