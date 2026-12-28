//! Lint for an agent (#125): the projects before anything linted, a project that doesn't lint refused with those that
//! do, a setup error every project shares answered once with them all - in the results, the status and the log - and
//! the findings filtered, paged and grouped. No linter runs: the workspace has no Nx in its node_modules, so each
//! project lands as that setup error, and the findings are set as a run would have found them.

use lazyrunner_core::profile::LintEntry;
use lazyrunner_core::run::lint::{Finding, Level};
use lazyrunner_core::testing::write;
use serde_json::json;

use super::super::lint::{Findings, View};
use super::super::mouse::Target;
use super::super::screens::Screen as Shown;
use super::super::{Overlay, follow};
use super::magi_lint_ui::{land, shop_with};
use super::{Screen, agent, copied, screen};

/// An agent's question or action, answered.
fn ask(screen: &mut Screen, op: &str, args: serde_json::Value) -> serde_json::Value {
    agent(screen, op, args, None)["result"].clone()
}

/// The shop app as an Nx workspace with two projects that lint, in a repo of the test's own.
fn nx_workspace(screen: &mut Screen) {
    screen.controller.root = screen.temp.join("repo");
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
    nx_workspace(&mut screen);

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

    screen.press("E");
    let drawn = screen.render(160, 30);
    assert!(drawn.contains("Lint: portal and 1 more can't lint -"), "{drawn}");
    screen.press("I");
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Lint(_))), "I opens Lint from there");
}

#[tokio::test]
async fn the_findings_come_filtered_a_page_at_a_time_and_grouped_by_file() {
    let mut screen = screen("lint-findings", json!({}));
    nx_workspace(&mut screen);
    agent(&mut screen, "run_lint", json!({ "project": "portal" }), None);
    let finding = |file: &str, line: u64, severity: Level| Finding {
        file: file.into(),
        line,
        column: 1,
        rule: Some(if severity == Level::Error { "no-unused-vars" } else { "no-console" }.into()),
        severity,
        message: "m".into(),
        fixable: severity == Level::Error,
        ..Finding::default()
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

#[tokio::test]
async fn the_profiles_folders_lint_as_projects_without_an_app_and_a_command_takes_no_files() {
    let mut screen = screen("lint-folders", json!({}));
    nx_workspace(&mut screen);
    let entry = |key: &str, run: &[&str]| LintEntry {
        key: key.into(),
        dir: format!("tests/{key}"),
        run: run.iter().map(|word| word.to_string()).collect(),
        ..LintEntry::default()
    };
    screen.controller.project.lint.folders = vec![entry("e2e", &[]), entry("api", &["npm", "run", "lint"])];
    let tests = screen.controller.root.join("tests");
    write(tests.join("api").join("login.js"), "");

    let results = ask(&mut screen, "lint", json!({}));
    let folder = &results["projects"][2];
    assert_eq!((&folder["name"], &folder["key"]), (&json!("e2e"), &json!("lint:e2e")), "{results}");
    assert!(folder["app"].is_null() && results["projects"][0]["app"] == "shop", "{results}");

    let files = agent(&mut screen, "run_lint", json!({ "files": "tests/api/login.js" }), None);
    assert_eq!(files["code"], "nothing_to_do", "{files}");
    assert!(files["error"].as_str().unwrap().contains("api's own command lints its whole folder"), "{files}");
    let fix = agent(&mut screen, "run_lint", json!({ "project": "api", "fix": true }), None);
    assert_eq!(fix["code"], "nothing_to_do", "{fix}");

    let ran = ask(&mut screen, "run_lint", json!({ "project": "e2e" }));
    assert_eq!(ran["doing"], "lint e2e", "{ran}");
    let setup = ask(&mut screen, "lint", json!({ "project": "e2e" }))["setup_errors"].clone();
    assert_eq!(setup[0]["kind"], "folder_missing", "{setup}");
}

#[tokio::test]
async fn a_solution_lints_as_one_project_of_its_dotnet_apps_with_a_baseline_of_lazyrunners() {
    let mut screen = screen("lint-dotnet", json!({}));
    nx_workspace(&mut screen);
    let controller = &mut screen.controller;
    write(controller.root.join(".editorconfig"), "");
    let dotnet: Vec<String> = controller.apps.iter().filter(|app| app.is_dotnet()).map(|app| app.key.clone()).collect();
    assert!(!dotnet.is_empty());

    let results = ask(&mut screen, "lint", json!({ "app": dotnet[0] }));
    let entry = &results["projects"][0];
    assert!(entry["key"].as_str().unwrap().starts_with("dotnet:"), "{results}");
    let suppress = agent(&mut screen, "run_lint", json!({ "app": dotnet[0], "suppress": "all" }), None);
    assert_eq!(suppress["code"], "needs_confirm", "{suppress}");
    assert!(suppress["error"].as_str().unwrap().contains("CI doesn't know it"), "{suppress}");
    let fix = agent(&mut screen, "run_lint", json!({ "app": dotnet[0], "fix": true }), None);
    assert!(fix["error"].as_str().unwrap().contains("dotnet format rewrites its files"), "{fix}");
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
        ..Finding::default()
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
    nx_workspace(&mut screen);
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
async fn a_project_whose_command_fails_without_findings_reads_as_failed_everywhere_never_as_clean() {
    let mut screen = shop_with(json!({}), &["orders", "billing"], Some("orders"));
    screen.press("r");
    land(&mut screen).await;
    let alone = screen.frame();
    assert!(alone.contains("✗ orders") && !alone.contains("clean"), "{alone}");
    assert!(alone.contains("failed - exit code 1") && alone.contains("1 failed"), "the row and the heading: {alone}");
    screen.controller.pretend_linted("billing", Vec::new());
    let both = screen.frame();
    assert!(both.contains("clean · 1 failed") && both.contains("✓ billing"), "the other is clean: {both}");
    screen.press("y");
    assert_eq!(copied(), ["orders: failed - exit code 1"]);

    let results = ask(&mut screen, "lint", json!({}));
    assert_eq!((&results["summary"]["failed"], &results["summary"]["errors"]), (&json!(1), &json!(0)), "{results}");
    assert_eq!(results["projects"][0]["status"], "failed", "{results}");
    let status = ask(&mut screen, "status", json!({}));
    assert_eq!((&status["lint"]["failed"], &status["lint"]["setup_errors"]), (&json!(1), &json!(0)), "{status}");

    screen.press("Enter");
    let open = screen.frame();
    assert!(
        open.contains("orders · failed") && open.contains("exit code 1") && open.contains("no-such-command"),
        "{open}"
    );
    assert!(!open.contains("No findings"), "{open}");
}

#[tokio::test]
async fn lint_is_a_screen_in_the_bar_reached_from_any_other_on_the_app_it_looks_at() {
    let mut screen = screen("lint-bar", json!({}));
    nx_workspace(&mut screen);
    let place = |screen: &Screen, key: &str| screen.controller.apps.iter().position(|app| app.key == key).unwrap();
    let shop = place(&screen, "shop");
    screen.press("K");
    assert!(screen.frame().contains("A  I  T  P"), "in the bar over every screen:\n{}", screen.frame());
    screen.click(Target::Screen(Shown::Lint));
    let frame = screen.frame();
    assert!(matches!(screen.ui.overlay, Some(Overlay::Lint(_))), "{frame}");
    assert!(frame.contains("⚑ LINT   T  P"), "under the bar, not a box:\n{frame}");
    assert!(!frame.contains('╭') && !frame.contains('┌'), "{frame}");

    screen.press("j A");
    let Some(Overlay::Audit { app, .. }) = &screen.ui.overlay else { panic!("the audit") };
    assert_eq!(*app, shop, "the app of the project picked");
    screen.press("I");
    assert_eq!(lint_view(&screen).picks[0], 0, "back on the app's first project");
    screen.press("I");
    assert!(screen.ui.overlay.is_none(), "its own key closes it");
    screen.press("Ctrl+O Ctrl+O");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Lint(_))), "back past the audit, to it");
}

#[tokio::test]
async fn the_lint_screen_filters_copies_and_picks_with_a_click() {
    let mut screen = screen("lint-rows", json!({}));
    nx_workspace(&mut screen);
    screen.press("I r");
    let cant = screen.frame();
    assert!(cant.contains("1 can't lint") && !cant.contains("clean"), "nothing linted, so nothing is clean:\n{cant}");
    screen.press("Enter");
    assert!(!screen.frame().contains("No findings"), "just why it can't");
    screen.press("Esc");
    screen.controller.pretend_linted("portal", portal_findings());
    screen.press("/ u i Enter");
    let frame = screen.frame();
    assert!(frame.contains(" / ui") && !frame.contains("✗ portal"), "only what passes:\n{frame}");
    assert_eq!(lint_view(&screen).picks[0], 1, "the pick moves onto a row that shows");
    screen.press("y");
    assert_eq!(copied().last().map(String::as_str), Some("ui: not linted"));
    screen.press("Esc");
    assert!(screen.frame().contains("✗ portal"), "Esc drops the filter first");

    screen.click(Target::Item(0));
    assert_eq!(lint_view(&screen).picks[0], 0);
    screen.press("Enter");
    screen.press("/ c o n s Enter y");
    let line = copied().last().cloned().unwrap_or_default();
    assert_eq!(line, "web/shop/apps/portal/a.ts:2:3 no-console no-console says so");
    screen.press("Esc Esc");
    assert_eq!(lint_view(&screen).findings, None, "Esc drops the filter, then goes back to the list");
    screen.press("/ z z z");
    assert!(screen.frame().contains("No row passes the filter"));
}

#[tokio::test]
async fn following_an_agent_that_lints_opens_the_view_on_its_project() {
    let mut screen = screen("lint-follow", json!({}));
    nx_workspace(&mut screen);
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
    nx_workspace(&mut screen);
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
    let affected = agent(&mut screen, "run_lint", json!({ "affected": true, "base": "nowhere" }), None);
    assert_eq!(affected["code"], "bad_args", "no such branch: {affected}");
}

/// The shop workspace with its packages: Nx and the lint executor, as far as lazyrunner looks.
fn with_packages(screen: &Screen) {
    let modules = screen.controller.root.join("web").join("shop").join("node_modules");
    write(modules.join("nx").join("package.json"), r#"{ "version": "22.7.8" }"#);
    write(modules.join("eslint").join("package.json"), r#"{ "version": "9.39.2" }"#);
}

const SUPPRESSIONS: &str = r#"{ "apps/portal/a.ts": { "no-unused-vars": { "count": 1 } } }"#;

#[tokio::test]
async fn an_agent_sees_whats_new_apart_from_whats_suppressed_and_is_asked_before_a_run_that_writes() {
    let mut screen = screen("lint-baseline-agent", json!({}));
    nx_workspace(&mut screen);
    with_packages(&screen);
    write(screen.controller.root.join("web/shop/eslint-suppressions.json"), SUPPRESSIONS);
    screen.controller.find_lint_targets();
    screen.controller.pretend_linted("portal", portal_findings());

    let all = ask(&mut screen, "lint", json!({ "project": "portal" }));
    let summary = &all["summary"];
    assert_eq!((&summary["errors"], &summary["new"], &summary["suppressed"]), (&json!(2), &json!(1), &json!(1)));
    let new = ask(&mut screen, "lint", json!({ "new_only": true, "errors_only": true }));
    assert_eq!(new["findings"].as_array().map(Vec::len), Some(1), "{new}");
    assert_eq!(new["findings"][0]["file"], "web/shop/apps/portal/b.ts");
    let status = ask(&mut screen, "status", json!({}));
    assert_eq!((&status["lint"]["new"], &status["lint"]["suppressed"]), (&json!(1), &json!(1)), "{status}");

    let fix = agent(&mut screen, "run_lint", json!({ "project": "portal", "fix": true }), None);
    assert_eq!(fix["code"], "needs_confirm", "{fix}");
    let prompt = fix["prompt"].as_str().unwrap();
    assert!(prompt.starts_with("Fix portal: ESLint's --fix rewrites its files (2 fixable by the last run)."), "{fix}");
    assert!(prompt.ends_with("rebuilds."), "what a yes does, not how to give it: {prompt}");
    let suppress = agent(&mut screen, "run_lint", json!({ "app": "shop", "suppress": ["no-unused-vars"] }), None);
    let asked = suppress["error"].as_str().unwrap();
    assert!(asked.contains(
        "Suppress 2 projects: the errors of no-unused-vars there are now go into web/shop/eslint-suppressions.json"
    ));
    assert!(asked.contains("1 more error by the last run, not counting projects that haven't linted"), "{asked}");
    assert!(asked.contains("Nx's lint executor doesn't read that file"), "{asked}");
    assert!(!screen.controller.lint_active(), "nothing ran");
    let both = json!({ "suppress": "all", "prune_suppressions": true });
    assert_eq!(agent(&mut screen, "run_lint", both, None)["code"], "bad_args");
}

#[tokio::test]
async fn a_finding_whose_file_changed_since_the_run_is_stale() {
    let mut screen = screen("lint-stale", json!({}));
    nx_workspace(&mut screen);
    write(screen.controller.root.join("web/shop/apps/portal/a.ts"), "var a;");
    write(screen.controller.root.join("web/shop/apps/portal/b.ts"), "var b;");
    screen.controller.find_lint_targets();
    let seen = |finding: Finding| {
        let seen = if finding.file.ends_with("a.ts") { 1 } else { i64::MAX };
        Finding { seen, ..finding }
    };
    screen.controller.pretend_linted("portal", portal_findings().into_iter().map(seen).collect());

    let found = ask(&mut screen, "lint", json!({ "errors_only": true }));
    let stale = |at: usize| (found["findings"][at]["file"].clone(), found["findings"][at]["stale"].clone());
    assert_eq!(stale(0), (json!("web/shop/apps/portal/a.ts"), json!(true)));
    assert_eq!(stale(1), (json!("web/shop/apps/portal/b.ts"), json!(false)));
    screen.press("I");
    assert!(screen.frame().contains("stale"), "{}", screen.frame());
}

/// The y/n box open: what it says.
fn asking(screen: &Screen) -> String {
    match &screen.ui.overlay {
        Some(Overlay::Confirm(confirm)) => confirm.lines.join(" "),
        other => panic!("asked first, not {:?}", other.as_ref().map(Overlay::kind)),
    }
}

#[tokio::test]
async fn the_view_fixes_suppresses_and_prunes_only_after_a_yes() {
    let mut screen = screen("lint-baseline-view", json!({}));
    nx_workspace(&mut screen);
    with_packages(&screen);
    write(screen.controller.root.join("web/shop/eslint-suppressions.json"), SUPPRESSIONS);
    screen.press("I");
    screen.controller.pretend_linted("portal", portal_findings());
    let list = screen.frame();
    assert!(list.contains("1 error ") && list.contains("1 suppressed"), "{list}");

    screen.press("f");
    assert!(asking(&screen).starts_with("Fix portal:"), "{}", asking(&screen));
    screen.press("n");
    screen.frame();
    assert!(!screen.controller.lint_active() && lint_view(&screen).findings.is_none(), "a no: the view again");
    screen.press("s");
    assert!(asking(&screen).starts_with("Suppress portal: the errors there are now"), "{}", asking(&screen));
    screen.press("n");
    screen.frame();
    screen.press("p");
    assert!(asking(&screen).starts_with("Prune portal:"), "{}", asking(&screen));
    screen.press("n");
    screen.frame();
    screen.press("Tab s");
    assert!(asking(&screen).contains("errors of no-console"), "the picked rule's: {}", asking(&screen));
    screen.press("n");
    screen.frame();
    screen.press("Tab Enter");
    let findings = screen.frame();
    let (new, suppressed) = (findings.find("b.ts:5:3").unwrap(), findings.find("a.ts:1:3").unwrap());
    assert!(new < suppressed && findings.contains("(fixable, suppressed)"), "the suppressed last:\n{findings}");

    screen.press("Esc f y");
    let fixes = screen.controller.log.iter().any(|entry| entry.text == "▸ Lint --fix: portal");
    assert!(fixes, "a yes runs it: {}", screen.last_log());
}
