//! Lint for an agent (#125): the projects before anything linted, a project that doesn't lint refused with those that
//! do, a setup error every project shares answered once with them all - in the results, the status and the log - and
//! the findings filtered, paged and grouped. No linter runs: the workspace has no Nx in its node_modules, so each
//! project lands as that setup error, and the findings are set as a run would have found them.

use lazyrunner_core::run::lint::{Finding, Level};
use lazyrunner_core::testing::write;
use serde_json::json;

use super::{Screen, agent, screen};

/// An agent's question or action, answered.
fn ask(screen: &mut Screen, op: &str, args: serde_json::Value) -> serde_json::Value {
    agent(screen, op, args, None)["result"].clone()
}

/// The shop app as an Nx workspace with two projects that lint.
fn nx_workspace(screen: &Screen) {
    let shop = screen.controller.root.join("web").join("shop");
    write(shop.join("nx.json"), "{}");
    let project =
        |name: &str| format!(r#"{{ "name": "{name}", "targets": {{ "lint": {{ "executor": "@nx/eslint:lint" }} }} }}"#);
    write(shop.join("apps").join("portal").join("project.json"), &project("portal"));
    write(shop.join("libs").join("ui").join("project.json"), &project("ui"));
}

#[tokio::test]
async fn an_agent_lints_and_a_setup_error_every_project_shares_comes_back_once_with_them_all() {
    let mut screen = screen("lint-agent", json!({}));
    nx_workspace(&screen);

    let before = ask(&mut screen, "lint", json!({}));
    assert_eq!(before["projects"][0]["status"], "not_run", "{before}");
    assert_eq!(before["note"], "nothing has linted yet - run_lint lints");
    let unknown = agent(&mut screen, "run_lint", json!({ "project": "nope" }), None);
    assert_eq!(unknown["code"], "bad_args", "{unknown}");
    assert!(unknown["error"].as_str().unwrap().contains("these lint: portal, ui"), "{unknown}");

    let ran = ask(&mut screen, "run_lint", json!({ "app": "shop" }));
    assert_eq!(ran["doing"], "lint 2 projects", "{ran}");
    assert!(ran["run"].as_u64().is_some_and(|run| run > 0), "{ran}");

    let results = ask(&mut screen, "lint", json!({}));
    let setup = &results["setup_errors"];
    assert_eq!(setup.as_array().map(Vec::len), Some(1), "{results}");
    assert_eq!(setup[0]["kind"], "packages_missing");
    assert_eq!(setup[0]["projects"], json!(["portal", "ui"]));
    assert_eq!(setup[0]["hint"], "install_packages installs them");
    assert_eq!(results["projects"][1]["status"], "setup_error");
    let status = ask(&mut screen, "status", json!({}));
    assert_eq!((status["lint"]["setup_errors"].clone(), status["busy"]["lint"].clone()), (json!(2), json!(false)));
    assert_eq!(status["mine"]["lint"]["state"], "failed", "{status}");
    let said = screen.controller.log.iter().filter(|entry| entry.text.contains("can't lint -")).count();
    assert_eq!(said, 1, "said once");
}

#[tokio::test]
async fn the_findings_come_filtered_a_page_at_a_time_and_grouped_by_file() {
    let mut screen = screen("lint-findings", json!({}));
    nx_workspace(&screen);
    agent(&mut screen, "run_lint", json!({ "project": "portal" }), None);
    let finding = |file: &str, line: u64, severity: Level| Finding {
        file: file.into(),
        line,
        column: 1,
        rule: Some(if severity == Level::Error { "no-unused-vars" } else { "no-console" }.into()),
        severity,
        message: "m".into(),
        fixable: severity == Level::Error,
    };
    let findings = vec![
        finding("web/shop/apps/portal/a.ts", 2, Level::Warning),
        finding("web/shop/apps/portal/a.ts", 1, Level::Error),
        finding("web/shop/apps/portal/b.ts", 5, Level::Error),
    ];
    screen.controller.pretend_linted("portal", findings);

    let errors = ask(&mut screen, "lint", json!({ "project": "portal", "errors_only": true, "limit": 1 }));
    assert_eq!(errors["summary"]["errors"], 2, "{errors}");
    assert_eq!(errors["findings"].as_array().map(Vec::len), Some(1));
    let first = (errors["findings"][0]["file"].clone(), errors["next_offset"].clone());
    assert_eq!(first, (json!("web/shop/apps/portal/a.ts"), json!(1)));
    assert_eq!(errors["by_rule"][0]["rule"], "no-unused-vars");
    let by_file = ask(&mut screen, "lint", json!({ "group_by": "file" }));
    let a = json!({ "file": "web/shop/apps/portal/a.ts", "errors": 1, "warnings": 1, "fixable": 1 });
    assert_eq!(by_file["by_file"][0], a, "{by_file}");
    assert!(by_file["findings"].is_null(), "grouped, not listed");
    let rule = ask(&mut screen, "lint", json!({ "rule": "no-console", "file": "A.TS" }));
    assert_eq!(rule["findings"].as_array().map(Vec::len), Some(1), "{rule}");
}
