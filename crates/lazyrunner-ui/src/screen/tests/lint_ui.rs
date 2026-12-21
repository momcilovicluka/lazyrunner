//! Lint for an agent (#125): the projects before anything linted, a project that doesn't lint refused with those that
//! do, a setup error every project shares answered once with them all - in the results, the status and the log - and
//! the findings filtered, paged and grouped. No linter runs: the workspace has no Nx in its node_modules, so each
//! project lands as that setup error, and the findings are set as a run would have found them.

use lazyrunner_core::run::lint::{Finding, Level};
use lazyrunner_core::testing::write;
use serde_json::json;

use super::super::lint::{Findings, View};
use super::super::{Overlay, follow};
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

/// The lint view open, as it is.
fn lint_view(screen: &Screen) -> View {
    match &screen.ui.overlay {
        Some(Overlay::Lint(view)) => (**view).clone(),
        _ => panic!("the lint view"),
    }
}

fn portal_findings() -> Vec<Finding> {
    let finding = |file: &str, line: u64, rule: &str, severity: Level| Finding {
        file: format!("web/shop/apps/portal/{file}"),
        line,
        column: 3,
        rule: Some(rule.into()),
        severity,
        message: format!("{rule} says so"),
        fixable: severity == Level::Error,
    };
    vec![
        finding("b.ts", 5, "no-unused-vars", Level::Error),
        finding("a.ts", 1, "no-unused-vars", Level::Error),
        finding("a.ts", 2, "no-console", Level::Warning),
    ]
}

#[tokio::test]
async fn the_lint_view_shows_each_project_and_rule_with_their_findings_and_why_a_project_cant_lint() {
    let mut screen = screen("lint-view", json!({}));
    nx_workspace(&screen);
    screen.press("I");
    assert!(screen.frame().contains("Nothing has linted yet - R lints every project."));

    screen.controller.pretend_linted("portal", portal_findings());
    let projects = screen.frame();
    assert!(projects.contains("2 errors") && projects.contains("1 warning ") && projects.contains("2 fixable"));
    assert!(projects.contains("not linted"), "ui hasn't linted:\n{projects}");
    screen.press("j r");
    let cant = screen.frame();
    assert!(cant.contains("can't lint"), "{cant}");
    screen.press("Enter");
    let why = screen.frame();
    assert!(why.contains("packages_missing:"), "its setup error, with its hint:\n{why}");
    assert!(why.contains("ui · can't lint"), "{why}");
    screen.press("Esc Tab");
    let rules = screen.frame();
    assert!(rules.contains("no-unused-vars") && rules.contains("1 project"), "{rules}");
    screen.press("Enter");
    let unused = screen.frame();
    assert!(unused.contains("web/shop/apps/portal/a.ts:1:3"), "{unused}");
    assert!(unused.contains("web/shop/apps/portal/b.ts:5:3") && !unused.contains("a.ts:2:3"), "only the rule's");
    assert_eq!(lint_view(&screen).findings, Some(Findings::Rule("no-unused-vars".into())));
    screen.press("Esc Esc");
    assert!(screen.ui.overlay.is_none(), "Esc closes it");
}

#[tokio::test]
async fn following_an_agent_that_lints_opens_the_view_on_its_project() {
    let mut screen = screen("lint-follow", json!({}));
    nx_workspace(&screen);
    screen.controller.find_lint_targets();
    screen.controller.pretend_linted("portal", portal_findings());
    screen.ui.follow.on = true;
    let call = |screen: &mut Screen, op: &str, args: serde_json::Value| {
        let result = json!({ "doing": "lint" });
        follow::agent_call(&mut screen.ui, &mut screen.controller, op, &args, &result, "claude-code");
        lint_view(screen)
    };

    let read = call(&mut screen, "lint", json!({ "project": "portal" }));
    let portal = screen.controller.lint_targets()[0].key.clone();
    assert_eq!(read.findings, Some(Findings::Project(portal)), "its findings");
    assert!(screen.frame().contains("web/shop/apps/portal/a.ts:2:3"));
    let ran = call(&mut screen, "run_lint", json!({ "project": "ui" }));
    assert_eq!((ran.findings, ran.picks[0]), (None, 1), "the list, on the project it lints");
    let rule = call(&mut screen, "lint", json!({ "rule": "no-console" }));
    assert_eq!(rule.findings, Some(Findings::Rule("no-console".into())));
}

#[tokio::test]
async fn an_agent_lints_just_some_files_or_what_changed() {
    let mut screen = screen("lint-scope", json!({}));
    nx_workspace(&screen);
    let a = "web/shop/apps/portal/src/a.ts";
    write(screen.controller.root.join(a), "let x = 1;");
    write(screen.controller.root.join("web/shop/README.md"), "#");

    let ran = ask(&mut screen, "run_lint", json!({ "files": [a, "web/shop/README.md"] }));
    assert_eq!(ran["doing"], "lint 1 file in 1 project (left out: web/shop/README.md)", "{ran}");
    assert!(screen.controller.log.iter().any(|entry| entry.text == "▸ Lint: portal (1 file)"));
    let outside = agent(&mut screen, "run_lint", json!({ "files": ["web/shop/apps/portal/src/gone.ts"] }), None);
    assert_eq!(outside["code"], "nothing_to_do", "{outside}");
    assert!(outside["error"].as_str().unwrap().ends_with("gone.ts (not found)"), "{outside}");
    let elsewhere = agent(&mut screen, "run_lint", json!({ "files": [a], "project": "ui" }), None);
    assert_eq!(elsewhere["code"], "nothing_to_do", "only in the projects picked: {elsewhere}");
    let affected = agent(&mut screen, "run_lint", json!({ "affected": true, "base": "main" }), None);
    assert_eq!(affected["code"], "bad_args", "no git here: {affected}");
}
