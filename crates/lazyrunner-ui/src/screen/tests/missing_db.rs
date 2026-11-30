//! A connection string whose database is no longer on the server: its row says so, and `Del` only removes the
//! connection string.

use lazyrunner_core::run::controller::database_files::Sizes;
use serde_json::json;

use super::super::{Overlay, Picker};
use super::{Silent, screen};

#[tokio::test]
async fn a_database_gone_from_the_server_is_marked_and_del_offers_to_remove_only_its_connection_string() {
    let mut screen = screen("missing-db", json!({}));
    let path = screen.temp.join("secrets.json");
    let secrets = "{
  \"DefaultConnection\": \"Server=localhost;Database=Shop;Trusted_Connection=True\",
  //\"DefaultConnection\": \"Server=localhost;Database=Shop_old;Trusted_Connection=True\",
}
";
    std::fs::write(&path, secrets).unwrap();
    screen.controller.use_sql(std::sync::Arc::new(Silent), std::sync::Arc::new(Silent), path.clone());
    let groups = lazyrunner_core::run::secrets::groups(secrets);
    let picker =
        Picker { path, groups, group: 0, index: 1, top: 0, filter: String::new(), filtering: false, new_name: None };
    screen.ui.picker = Some(picker);
    let databases = vec![("Shop".to_string(), Some(1024))];
    let sizes = Sizes { databases, at: Some(screen.ui.now), error: None, reading: None };
    screen.controller.db_sizes.insert("localhost".into(), sizes);
    let frame = screen.frame();
    let row = |name: &str| frame.lines().find(|line| line.contains(name)).unwrap_or_default().to_string();
    assert!(row("Shop_old @ localhost").contains("✗ no database"), "{frame}");
    assert!(!row("Shop @ localhost").contains("✗ no database"), "{frame}");
    assert!(
        screen.controller.is_missing("localhost", "Shop_old") && !screen.controller.is_missing("localhost", "Shop")
    );

    screen.press("Delete");
    let frame = screen.frame();
    assert!(matches!(screen.ui.overlay, Some(Overlay::Confirm(_))), "asked first: {frame}");
    assert!(frame.contains("Shop_old @ localhost isn't on the server"), "{frame}");
    assert!(frame.contains("y takes the connection string to Shop_old @ localhost out of secrets.json."), "{frame}");
    assert!(!frame.contains("Its data is gone for good"), "nothing to lose: {frame}");
}

#[tokio::test]
async fn databases_on_the_server_missing_from_secrets_json_are_offered_and_tab_fills_one_in() {
    let mut screen = screen("discovered-db", json!({}));
    let path = screen.temp.join("secrets.json");
    let secrets = "{\n  \"DefaultConnection\": \"Server=localhost;Database=Shop;Trusted_Connection=True\",\n}\n";
    std::fs::write(&path, secrets).unwrap();
    screen.controller.use_sql(std::sync::Arc::new(Silent), std::sync::Arc::new(Silent), path.clone());
    let groups = lazyrunner_core::run::secrets::groups(secrets);
    let picker = Picker {
        path: path.clone(),
        groups,
        group: 0,
        index: 0,
        top: 0,
        filter: String::new(),
        filtering: false,
        new_name: None,
    };
    screen.ui.picker = Some(picker);
    let on_server = ["master", "Shop", "Tenant_Acme", "Shop_Audit", "tempdb"];
    let databases = on_server.iter().map(|name| (name.to_string(), Some(1024))).collect();
    let sizes = Sizes { databases, at: Some(screen.ui.now), error: None, reading: None };
    screen.controller.db_sizes.insert("localhost".into(), sizes);
    assert_eq!(
        screen.controller.not_listed("localhost"),
        ["Shop_Audit", "Tenant_Acme"],
        "sorted, SQL Server's own left out"
    );
    let frame = screen.frame();
    assert!(
        frame.contains(
            "+ 2 more on localhost not in secrets.json (a compares them all, n adds one): Shop_Audit, Tenant_Acme"
        ),
        "{frame}"
    );

    screen.press("n t e n");
    let frame = screen.frame();
    assert!(frame.contains("on localhost, not in secrets.json (Tab fills one in): Tenant_Acme"), "{frame}");
    assert!(!frame.contains("Shop_Audit"), "only what matches: {frame}");
    screen.press("Tab");
    assert_eq!(screen.ui.picker.as_ref().unwrap().new_name.as_deref(), Some("Tenant_Acme"));
    screen.press("Tab");
    assert_eq!(screen.ui.picker.as_ref().unwrap().new_name.as_deref(), Some("Shop_Audit"), "Tab again: the next");
    screen.press("Enter");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("Database=Shop_Audit;"), "{text}");
    assert_eq!(screen.controller.not_listed("localhost"), ["Tenant_Acme"]);
    assert!(
        screen
            .frame()
            .contains("+ 1 more on localhost not in secrets.json (a compares them all, n adds one): Tenant_Acme")
    );
}

/// The database screen on Shop @ localhost: Shop_old gone from localhost, two connection strings to OLD-PC (this
/// machine's old name, which doesn't answer), and Tenant_Acme and Shop_Audit on localhost in none.
fn servers_and_secrets(label: &str) -> (super::Screen, std::path::PathBuf) {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use super::super::database::Reach;

    let mut screen = screen(label, json!({}));
    let path = screen.temp.join("secrets.json");
    let secrets = "{
  \"DefaultConnection\": \"Server=localhost;Database=Shop;Trusted_Connection=True\",
  //\"DefaultConnection\": \"Server=localhost;Database=Shop_old;Trusted_Connection=True\",
  //\"DefaultConnection\": \"Server=OLD-PC;Database=Orders;Trusted_Connection=True\",
  //\"DefaultConnection\": \"Server=OLD-PC;Database=Billing;Trusted_Connection=True\",
}
";
    std::fs::write(&path, secrets).unwrap();
    screen.controller.use_sql(Arc::new(Silent), Arc::new(Silent), path.clone());
    let groups = lazyrunner_core::run::secrets::groups(secrets);
    let picker = Picker {
        path: path.clone(),
        groups,
        group: 0,
        index: 2,
        top: 0,
        filter: String::new(),
        filtering: false,
        new_name: None,
    };
    screen.ui.picker = Some(picker);
    let on = ["master", "Shop", "Tenant_Acme", "Shop_Audit"];
    let databases = on.iter().map(|name| (name.to_string(), Some(1024))).collect();
    let sizes = Sizes { databases, at: Some(screen.ui.now), error: None, reading: None };
    screen.controller.db_sizes.insert("localhost".into(), sizes);
    let reach = HashMap::from([("localhost".to_string(), Reach::Up(3)), ("OLD-PC".to_string(), Reach::Down)]);
    screen.ui.db_reach = Some(Arc::new(Mutex::new(reach)));
    (screen, path)
}

#[tokio::test]
async fn a_compares_the_servers_with_secrets_json_and_r_makes_it_match() {
    let (mut screen, path) = servers_and_secrets("servers-and-secrets");
    screen.press("a");
    let frame = screen.frame();
    assert!(frame.contains("Servers and secrets.json"), "{frame}");
    assert!(frame.contains("✗ OLD-PC doesn't answer · 2 connection strings name it"), "{frame}");
    assert!(frame.contains("● localhost · 3 databases"), "SQL Server's own left out: {frame}");
    assert!(frame.contains("● Shop  in use") && frame.contains("+ Tenant_Acme  not in secrets.json"), "{frame}");
    assert!(frame.contains("✗ Shop_old  gone from the server"), "{frame}");
    assert!(frame.contains("2 to add · 3 to take out"), "{frame}");
    insta::assert_snapshot!("database_servers_and_secrets", frame);

    screen.press("r");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("Database=Shop;") && text.contains("Database=Tenant_Acme;"), "{text}");
    assert!(text.contains("Database=Shop_Audit;"), "{text}");
    assert!(!text.contains("Shop_old") && !text.contains("OLD-PC"), "{text}");
    assert!(text.contains("\"DefaultConnection\": \"Server=localhost;Database=Shop;"), "the one in use stays in use");
    let frame = screen.frame();
    assert!(frame.contains("0 to add · 0 to take out"), "{frame}");
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none());
}

#[tokio::test]
async fn del_on_a_server_that_doesnt_answer_offers_to_take_out_one_or_all_of_its_connection_strings() {
    let (mut screen, path) = servers_and_secrets("forget-old-pc");
    let picked = screen.ui.picker.as_ref().map(|picker| picker.entries()[picker.index].label.clone());
    assert_eq!(picked.as_deref(), Some("Orders @ OLD-PC"));
    screen.press("Delete");
    let frame = screen.frame();
    assert!(frame.contains("OLD-PC doesn't answer - an old name of this machine"), "{frame}");
    assert!(frame.contains("a takes all 2 connection strings to OLD-PC out."), "{frame}");
    assert!(!frame.contains("Its data is gone for good"), "nothing on a server: {frame}");
    screen.press("a");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("OLD-PC") && text.contains("Shop_old"), "only OLD-PC's: {text}");
    assert!(screen.controller.log.back().unwrap().text.starts_with("Removed 2 connection strings to OLD-PC"));
}

#[tokio::test]
async fn the_card_strikes_out_folds_away_slides_in_and_rolls_its_counts() {
    use std::time::Duration;

    let (mut screen, _) = servers_and_secrets("servers-and-secrets-motion");
    screen.ui.motion.enabled = true;
    screen.press("a");
    screen.frame();
    screen.ui.now += Duration::from_millis(500);
    screen.frame();
    screen.press("r");
    let start = screen.ui.now;
    let frame = screen.frame();
    assert!(frame.contains("✗ Shop_old  gone from the server"), "struck through where it was: {frame}");
    assert!(!frame.contains("0 to add · 0 to take out"), "the counts roll there: {frame}");
    screen.ui.now = start + Duration::from_millis(20);
    let frame = screen.frame();
    assert!(frame.contains("+ Tenant_A"), "sliding in, still a +: {frame}");
    screen.ui.now = start + Duration::from_millis(150);
    let frame = screen.frame();
    assert!(frame.contains("● Tenant_Acme") && !frame.contains("0 to add"), "a ● now, the counts rolling: {frame}");
    screen.ui.now = start + Duration::from_secs(1);
    let frame = screen.frame();
    assert!(!frame.contains("✗ Shop_old") && !frame.contains("✗ Orders"), "folded away: {frame}");
    assert!(frame.contains("● Tenant_Acme") && frame.contains("● Shop_Audit"), "now in both: {frame}");
    assert!(frame.contains("0 to add · 0 to take out"), "{frame}");
    assert!(!super::super::pull_view::animating(&screen.ui), "it settles");
}

#[tokio::test]
async fn an_agent_reads_the_comparison_and_makes_secrets_json_match_after_a_confirm() {
    let (mut screen, path) = servers_and_secrets("agent-servers-and-secrets");
    let read = super::agent(&mut screen, "sync_databases", json!({}), None);
    assert_eq!(read["ok"], true, "{read}");
    let result = &read["result"];
    assert_eq!((result["to_add"].clone(), result["to_take_out"].clone()), (json!(2), json!(3)), "{result}");
    let server =
        |name: &str| result["servers"].as_array().unwrap().iter().find(|server| server["server"] == name).cloned();
    let localhost = server("localhost").unwrap();
    assert_eq!((localhost["answers"].clone(), localhost["databases_on_server"].clone()), (json!(true), json!(3)));
    let state = |name: &str| {
        localhost["databases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|db| db["database"] == name)
            .map(|db| db["state"].clone())
    };
    assert_eq!(state("Shop"), Some(json!("both")));
    assert_eq!(state("Tenant_Acme"), Some(json!("only_on_server")));
    assert_eq!(state("Shop_old"), Some(json!("gone")));
    let old = server("OLD-PC").unwrap();
    assert_eq!((old["answers"].clone(), old["databases"].as_array().unwrap().len()), (json!(false), 2));
    let said = read.to_string();
    assert!(!said.contains("Trusted_Connection") && !said.contains("Server="), "no connection strings: {said}");

    let asked = super::agent(&mut screen, "sync_databases", json!({ "apply": "add" }), None);
    assert_eq!(asked["code"], "needs_confirm", "{asked}");
    assert!(asked["error"].as_str().unwrap().contains("Tenant_Acme @ localhost"), "{asked}");
    let wrong = super::agent(&mut screen, "sync_databases", json!({ "apply": "all", "confirm": true }), None);
    assert_eq!(wrong["code"], "bad_args");
    let added = super::agent(&mut screen, "sync_databases", json!({ "apply": "add", "confirm": true }), None);
    assert_eq!(added["ok"], true, "{added}");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("Database=Tenant_Acme;") && text.contains("Database=Shop_Audit;"), "{text}");
    assert!(text.contains("Shop_old") && text.contains("OLD-PC"), "add only adds: {text}");

    let removed = super::agent(&mut screen, "sync_databases", json!({ "apply": "both", "confirm": true }), None);
    assert_eq!(removed["ok"], true, "{removed}");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("Shop_old") && !text.contains("OLD-PC"), "{text}");
    assert!(text.contains("\"DefaultConnection\": \"Server=localhost;Database=Shop;"), "the one in use stays in use");
    let again = super::agent(&mut screen, "sync_databases", json!({ "apply": "both", "confirm": true }), None);
    assert_eq!(again["code"], "nothing_to_do", "{again}");
}

#[tokio::test]
async fn following_an_agent_that_compares_the_servers_opens_the_card() {
    let (mut screen, _) = servers_and_secrets("follow-servers-and-secrets");
    screen.ui.follow.on = true;
    let read = super::agent(&mut screen, "sync_databases", json!({}), None);
    assert_eq!(read["ok"], true, "{read}");
    assert!(screen.ui.picker.is_some(), "the database screen");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Pull(_))), "with the servers and secrets.json card");
}
