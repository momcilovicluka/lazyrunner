//! The stack map's data for apps of other languages (#94): a made-up shop whose storefront is a Python app, its orders
//! a Go one, its billing a Rust one and its stock a Java one, each with its own client's log and dependency file.

use serde_json::{Value, json};

use super::super::Setup;
use super::*;
use crate::paths::Paths;
use crate::profile::{ProfileDirs, import};
use crate::testing::{TempDir, write};

/// The shop's controller, its files written first: `(file, text)` from the repo's root.
fn shop(temp: &TempDir, files: &[(&str, &str)]) -> Controller {
    let app = |key: &str, language: &str, port: u16, needs: Value| json!({ "key": key, "name": key, "type": language, "cwd": key, "run": "serve", "port": port, "dependsOn": needs });
    let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "detect": { "anyFile": ["shop.md"] },
        "watch": ["."], "apps": [
            app("storefront", "python", 48201, json!([])),
            app("orders", "go", 48202, json!(["billing"])),
            app("billing", "rust", 48203, json!([])),
            app("stock", "java", 48204, json!([])),
        ] });
    let root = temp.join("repo");
    write(root.join("shop.md"), "the shop");
    for key in ["storefront", "orders", "billing", "stock"] {
        std::fs::create_dir_all(root.join(key)).unwrap();
    }
    for (file, text) in files {
        write(root.join(file), text);
    }
    let paths = Paths {
        config_file: temp.join("config.json"),
        state_dir: temp.join("state"),
        profiles: ProfileDirs { user: temp.join("profiles"), bundled: temp.join("bundled"), only: None },
    };
    crate::config::write(&paths.config_file, &json!({})).unwrap();
    let file = temp.join("shop.json");
    crate::config::write(&file, &profile).unwrap();
    let project = import(&file, &paths.profiles).unwrap();
    let (events, _) = tokio::sync::mpsc::unbounded_channel();
    Controller::new(Setup { project, root, paths, events, guard: None }).unwrap()
}

fn print(controller: &mut Controller, key: &str, line: &str) {
    let generation = controller.state(key).unwrap().generation;
    let tag = crate::run::Tag::App { key: key.into(), generation };
    controller.handle(crate::run::Event::Output { tag, line: line.into() });
}

fn edge(controller: &Controller, from: &str, to: &str) -> Option<Edge> {
    controller.stack_edges().into_iter().find(|edge| edge.from == from && edge.to == to)
}

#[tokio::test]
async fn a_languages_client_log_draws_its_edges_with_a_p95_only_when_it_says_a_time() {
    let temp = TempDir::new("stack-languages");
    let mut shop = shop(&temp, &[]);
    for status in ["200 OK", "200 OK", "503 Service Unavailable"] {
        let line = format!(r#"INFO:httpx:HTTP Request: GET http://localhost:48202/orders "HTTP/1.1 {status}""#);
        print(&mut shop, "storefront", &line);
    }
    let called = "level=INFO msg=called method=POST url=http://127.0.0.1:48203/invoices status=201 duration=31ms";
    print(&mut shop, "orders", called);
    print(&mut shop, "billing", "[2026-12-24T10:00:00Z DEBUG ureq::run] GET http://localhost:48204/******");
    print(
        &mut shop,
        "billing",
        "[2026-12-24T10:00:00Z DEBUG ureq::run] Response { status: 200, version: HTTP/1.1, headers: {} }",
    );
    print(&mut shop, "stock", "INFO: <-- 200 OK http://localhost:48201/prices (7ms, 12-byte body)");
    let figures = |from: &str, to: &str| {
        let edge = edge(&shop, from, to).unwrap_or_else(|| panic!("{from} calls {to}"));
        (edge.calls, edge.failed, edge.p95_ms, edge.served, edge.declared_in)
    };
    assert_eq!(figures("storefront", "orders"), (3, 1, None, false, None));
    assert_eq!(figures("orders", "billing"), (1, 0, Some(31.0), false, Some("dependsOn".into())));
    assert_eq!(figures("billing", "stock"), (1, 0, None, false, None));
    assert_eq!(figures("stock", "storefront"), (1, 0, Some(7.0), false, None));
    assert!(shop.requests.items.is_empty(), "none of them is a request the caller served");
}

#[tokio::test]
async fn a_caller_that_logs_nothing_has_what_the_called_app_served_until_its_client_logs() {
    let temp = TempDir::new("stack-served");
    let mut shop = shop(&temp, &[]);
    let before = edge(&shop, "orders", "billing").unwrap();
    assert_eq!((before.seen, before.declared_in.as_deref()), (0, Some("dependsOn")));
    print(&mut shop, "billing", "INFO finished method=GET uri=/invoices status=200 latency=4ms");
    let served = edge(&shop, "orders", "billing").unwrap();
    assert!(served.served, "{served:?}");
    assert_eq!((served.calls, served.p95_ms), (1, Some(4.0)));
    print(&mut shop, "orders", "level=INFO msg=called method=GET url=http://localhost:48204/stock status=200");
    let silent = edge(&shop, "orders", "billing").unwrap();
    assert!(!silent.served && silent.seen == 0, "its client logs its calls now, and none went there");
}

#[tokio::test]
async fn an_apps_dependency_files_say_it_uses_the_database_until_its_sql_log_does() {
    let temp = TempDir::new("stack-drivers");
    let files = [
        ("storefront/requirements.txt", "django\nhttpx\n"),
        ("orders/go.mod", "module shop/orders\nrequire github.com/jackc/pgx/v5 v5.7.1\n"),
        ("billing/Cargo.toml", "[dependencies]\naxum = \"0.8\"\n[dev-dependencies]\nsqlx = \"0.8\"\n"),
        ("stock/build.gradle.kts", "dependencies {\n    runtimeOnly(libs.driver)\n}\n"),
        ("gradle/libs.versions.toml", "[libraries]\ndriver = \"com.oracle.database.jdbc:ojdbc11:23.4\"\n"),
    ];
    let mut shop = shop(&temp, &files);
    assert!(shop.database_users().is_empty(), "not read yet");
    shop.find_configured_calls();
    assert_eq!(shop.database_users(), ["orders", "stock"], "Django without a database configured uses none");
    write(shop.root.join("storefront/shop/settings/base.py"), "ENGINE = 'django.db.backends.postgresql'\n");
    shop.find_configured_calls();
    assert_eq!(shop.database_users(), ["storefront", "orders", "stock"]);
    assert!(!shop.database_seen("storefront") && shop.database_commands("storefront") == 0);

    print(&mut shop, "storefront", "(0.003) SELECT 1; args=(); alias=default");
    print(&mut shop, "storefront", "(0.009) SELECT 2; args=(); alias=default");
    assert!(shop.database_seen("storefront"));
    assert_eq!(shop.database_commands("storefront"), 2);
    let minute = shop.database_minute();
    assert_eq!((minute.commands, minute.total_ms, minute.slowest_ms), (2, Some(12.0), Some(9.0)));
    print(&mut shop, "stock", "Hibernate: select s1_0.id from stock s1_0");
    let minute = shop.database_minute();
    assert_eq!((minute.commands, minute.total_ms, minute.slowest_ms), (3, None, None), "one didn't say its time");
}

#[tokio::test]
async fn an_app_that_turns_its_database_off_uses_none() {
    let temp = TempDir::new("stack-no-database");
    let mut shop = shop(&temp, &[("orders/go.mod", "require github.com/lib/pq v1.10.9\n")]);
    let AppKind::Command(orders) = &mut shop.apps[1].kind else { panic!("a command app") };
    orders.database = Default::default();
    shop.find_configured_calls();
    assert!(shop.database_users().is_empty());
}

#[tokio::test]
async fn a_logged_call_or_query_is_an_error_only_when_the_apps_own_patterns_say_so() {
    let temp = TempDir::new("stack-plain-lines");
    let mut shop = shop(&temp, &[]);
    let errors = |shop: &Controller| shop.state("storefront").unwrap().errors;
    let failed = r#"HTTP Request: GET http://localhost:48202/orders "HTTP/1.1 500 Internal Server Error""#;
    print(&mut shop, "storefront", &format!("INFO:httpx:{failed}"));
    print(&mut shop, "storefront", "(0.004) SELECT * FROM errors; args=(); alias=default");
    assert_eq!(errors(&shop), 0, "the map has the failed call");
    print(&mut shop, "storefront", &format!("ERROR:shop:{failed}"));
    print(&mut shop, "storefront", "ValueError: no such order");
    assert_eq!(errors(&shop), 2);
}
