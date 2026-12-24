//! Command apps' suites run by a controller, a script that prints or writes samples in the place of their tools.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

use super::Controller;
use super::tests::controller;
use crate::profile::{App, Found, ProfileDirs, REPO_PROFILE_FILE, Source, resolve};
use crate::run::Event;
use crate::run::suites::{Outcome, Status, Suite, discover};
use crate::testing::{TempDir, write};

const KEY: &str = "rust:services/cart";

/// A cart service whose tests are `tests` on top of its language's.
fn app(root: &Path, language: &str, tests: Value) -> App {
    let app = json!({ "key": "cart", "name": "Cart", "type": language, "cwd": "services/cart", "run": "serve", "tests": tests });
    let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "watch": ["."], "apps": [app] });
    let path = root.join("services").join(REPO_PROFILE_FILE);
    write(&path, &profile.to_string());
    let dirs = ProfileDirs { user: root.join("none"), bundled: root.join("none"), only: None };
    let found = Found { path, source: Source::Repo, root: Some(root.to_path_buf()) };
    resolve(&found, &dirs).unwrap().apps.remove(0)
}

/// Prints `whole.txt`, or `picked.txt` when it's asked for some tests, leaves what's in `leaves` in its folder and
/// exits with what `exit.txt` says.
fn stand_in(root: &Path) -> Value {
    let folder = root.join("services/cart");
    write(folder.join("exit.txt"), "0");
    if cfg!(windows) {
        let script = "@echo off\r\nif \"%1\"==\"\" (type whole.txt) else (type picked.txt)\r\nif exist leaves xcopy /s /y /q /i leaves . >nul\r\nset /p code=<exit.txt\r\nexit /b %code%\r\n";
        write(folder.join("tests.cmd"), script);
        json!("./tests.cmd")
    } else {
        write(
            folder.join("tests.sh"),
            "if [ -z \"$1\" ]; then cat whole.txt; else cat picked.txt; fi\nif [ -d leaves ]; then cp -R leaves/. .; fi\nexit $(cat exit.txt)\n",
        );
        json!("sh tests.sh")
    }
}

pub(super) fn says(root: &Path, file: &str, text: &str) {
    write(root.join("services/cart").join(file), text);
}

/// What cargo prints of one program's tests.
pub(super) fn printed(tests: &[(&str, &str)]) -> String {
    let lines: String = tests.iter().map(|(name, result)| format!("test {name} ... {result}\n")).collect();
    let failed: Vec<&str> = tests.iter().filter(|(_, result)| *result == "FAILED").map(|(name, _)| *name).collect();
    let state = if failed.is_empty() { "ok" } else { "FAILED" };
    let names: String = failed.iter().map(|name| format!("    {name}\n")).collect();
    let failures = if failed.is_empty() { String::new() } else { format!("\nfailures:\n\nfailures:\n{names}") };
    let error = if failed.is_empty() {
        ""
    } else {
        "\nerror: test failed, to rerun pass `--lib`\nerror: 1 target failed:\n    `--lib`\n"
    };
    format!(
        "     Running unittests src/lib.rs (target/debug/deps/shop-1073bef460a0dab7)\n\nrunning {} tests\n{lines}{failures}\ntest result: {state}. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s\n{error}",
        tests.len()
    )
}

pub(super) struct Shop {
    pub controller: Controller,
    events: UnboundedReceiver<Event>,
    pub root: std::path::PathBuf,
}

impl Shop {
    pub fn new(temp: &TempDir, language: &str, format: Value) -> Self {
        let (mut controller, events) = controller(temp, json!({}));
        let root = controller.root.clone();
        let mut tests = format;
        tests["run"] = stand_in(&root);
        tests["detect"] = json!({});
        controller.apps = vec![app(&root, language, tests)];
        controller.suites = Some(command_suites(&root, &controller.apps));
        Self { controller, events, root }
    }

    pub async fn settle(&mut self) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        while self.controller.tests_active() {
            match tokio::time::timeout_at(deadline, self.events.recv()).await {
                Ok(Some(event)) => self.controller.handle(event),
                _ => panic!("timed out; the log:\n{}", self.log()),
            }
        }
    }

    pub async fn run(&mut self, failed_only: bool) {
        self.controller.run_tests(&[self.key()], failed_only);
        self.settle().await;
    }

    pub fn key(&self) -> String {
        self.controller.suites.as_ref().unwrap()[0].key.clone()
    }

    pub fn suite(&self) -> &Suite {
        &self.controller.suites.as_ref().unwrap()[0]
    }

    pub fn log(&self) -> String {
        self.controller.log.iter().map(|entry| entry.text.as_str()).collect::<Vec<_>>().join("\n")
    }

    /// The suite as lazyrunner shows it after a restart.
    pub fn restarted(&self) -> Suite {
        let mut found = command_suites(&self.root, &self.controller.apps).remove(0);
        found.load_last(&self.controller.tests_dir());
        found
    }
}

fn command_suites(root: &Path, apps: &[App]) -> Vec<Suite> {
    discover(root, apps).into_iter().filter(|suite| suite.runner.command().is_some()).collect()
}

pub(super) fn counts(suite: &Suite) -> (Status, usize, usize, usize) {
    (suite.status, suite.passed, suite.failed, suite.skipped)
}

#[tokio::test]
async fn a_rust_suite_runs_shows_its_failure_and_runs_the_failed_test_again() {
    let temp = TempDir::new("command-run");
    let mut shop = Shop::new(&temp, "rust", json!({}));
    assert_eq!(shop.key(), KEY);
    says(
        &shop.root,
        "whole.txt",
        &printed(&[("cart::adds", "ok"), ("cart::totals", "FAILED"), ("cart::later", "ignored")]),
    );
    says(&shop.root, "exit.txt", "101");
    shop.run(false).await;
    assert_eq!(counts(shop.suite()), (Status::Failed, 1, 1, 1), "{}", shop.log());
    assert_eq!(shop.suite().done, 3, "each counted as it finished");
    assert_eq!(counts(&shop.restarted()), (Status::Failed, 1, 1, 1));

    says(&shop.root, "picked.txt", &printed(&[("cart::totals", "ok")]));
    says(&shop.root, "exit.txt", "0");
    shop.run(true).await;
    assert_eq!(counts(shop.suite()), (Status::Passed, 2, 0, 1), "{}", shop.log());
    assert!(shop.log().contains("✓ Cart (1 test again)"), "{}", shop.log());
    assert_eq!(counts(&shop.restarted()), (Status::Passed, 2, 0, 1));

    let key = shop.key();
    shop.controller.run_class(&key, "shop.cart");
    assert_eq!(shop.suite().rerun, ["shop.cart.*"]);
    shop.settle().await;
    let key = shop.key();
    shop.controller.run_class(&key, "shop");
    assert!(shop.suite().rerun.is_empty(), "a whole program can't be asked for by name");
    assert!(shop.log().contains("cargo test") || shop.log().contains("can't be asked for that by name"));
    shop.settle().await;
}

#[tokio::test]
async fn a_run_that_broke_off_is_an_error_and_stays_one_after_a_restart_and_after_its_failed_tests_pass() {
    let temp = TempDir::new("command-broke");
    let mut shop = Shop::new(&temp, "rust", json!({}));
    says(&shop.root, "whole.txt", &printed(&[("adds", "ok"), ("totals", "ok")]));
    shop.run(false).await;
    assert_eq!(shop.suite().status, Status::Passed);

    // A test that calls exit(0): cargo is content, and the program's summary is missing.
    let cut = "     Running unittests src/lib.rs (target/debug/deps/shop-1073bef460a0dab7)\n\nrunning 2 tests\ntest adds ... ok\n";
    says(&shop.root, "whole.txt", cut);
    shop.run(false).await;
    assert_ne!(shop.suite().status, Status::Passed, "{}", shop.log());
    assert!(shop.suite().broke_off.as_deref().is_some_and(|why| why.contains("ended after 1 of its 2 tests")));
    assert_eq!(shop.restarted().status, shop.suite().status);
    assert_eq!(shop.restarted().broke_off, shop.suite().broke_off);

    // Its whole program failed, so running that again is a run of the whole suite.
    says(&shop.root, "whole.txt", &printed(&[("adds", "ok"), ("totals", "ok")]));
    shop.run(true).await;
    assert_eq!(counts(shop.suite()), (Status::Passed, 2, 0, 0), "{}", shop.log());
    assert_eq!(shop.restarted().status, Status::Passed);
}

#[tokio::test]
async fn a_build_error_says_itself_and_never_leaves_the_last_green_standing() {
    let temp = TempDir::new("command-build");
    let mut shop = Shop::new(&temp, "rust", json!({}));
    says(&shop.root, "whole.txt", &printed(&[("adds", "ok")]));
    shop.run(false).await;
    says(
        &shop.root,
        "whole.txt",
        "error[E0425]: cannot find value `rate` in this scope\n --> src/lib.rs:4:5\n\nerror: could not compile `shop` (lib test) due to 1 previous error\n",
    );
    says(&shop.root, "exit.txt", "101");
    shop.run(false).await;
    assert_eq!(shop.suite().status, Status::Error);
    assert!(shop.suite().note.contains("cannot find value `rate`"), "{}", shop.suite().note);
    let restarted = shop.restarted();
    assert_eq!((restarted.status, restarted.note.as_str()), (Status::Error, shop.suite().note.as_str()));

    // Nor the last red: its failed tests are the run's before.
    let broken = std::fs::read_to_string(shop.root.join("services/cart/whole.txt")).unwrap();
    says(&shop.root, "whole.txt", &printed(&[("adds", "FAILED")]));
    shop.run(false).await;
    assert_eq!(shop.restarted().status, Status::Failed);
    says(&shop.root, "whole.txt", &broken);
    shop.run(false).await;
    let restarted = shop.restarted();
    assert_eq!((restarted.status, restarted.failed), (Status::Error, 1));
    assert!(restarted.note.contains("cannot find value `rate`"), "{}", restarted.note);
}

#[tokio::test]
async fn an_exit_code_nothing_explains_is_an_error() {
    let temp = TempDir::new("command-exit");
    let mut shop = Shop::new(&temp, "rust", json!({}));
    says(&shop.root, "whole.txt", &printed(&[("adds", "ok")]));
    says(&shop.root, "exit.txt", "3");
    shop.run(false).await;
    assert_eq!(counts(shop.suite()), (Status::Error, 1, 0, 0), "{}", shop.log());
    assert!(shop.suite().note.contains("exit code 3"), "{}", shop.suite().note);
}

#[tokio::test]
async fn results_a_tool_left_from_an_earlier_run_arent_this_runs() {
    let temp = TempDir::new("command-stale");
    let mut shop = Shop::new(&temp, "python", json!({ "results": "report.xml" }));
    says(&shop.root, "whole.txt", "nothing to see\n");
    says(
        &shop.root,
        "report.xml",
        r#"<testsuite><testcase classname="tests.test_cart" name="test_adds"/></testsuite>"#,
    );
    shop.run(false).await;
    let suite = shop.suite();
    assert_eq!((suite.status, suite.note.as_str()), (Status::Error, "no results (exit code 0)"), "{}", shop.log());
    assert_eq!(suite.total(), 0);
}

#[tokio::test]
async fn a_file_that_failed_as_a_whole_brings_its_tests_when_it_loads_again() {
    let temp = TempDir::new("command-whole-file");
    let mut shop = Shop::new(&temp, "go", json!({}));
    let event = |action: &str, test: &str| {
        format!("{{\"Action\":\"{action}\",\"Package\":\"shop/cart\",\"Test\":\"{test}\"}}\n")
    };
    let end = |action: &str| format!("{{\"Action\":\"{action}\",\"Package\":\"shop/cart\"}}\n");
    says(&shop.root, "whole.txt", &(event("run", "TestAdds") + &event("fail", "TestAdds") + &end("fail")));
    says(&shop.root, "exit.txt", "1");
    shop.run(false).await;
    assert_eq!(counts(shop.suite()), (Status::Failed, 0, 1, 0), "{}", shop.log());
    says(&shop.root, "picked.txt", &(event("run", "TestAdds") + &event("pass", "TestAdds") + &end("pass")));
    says(&shop.root, "exit.txt", "0");
    shop.run(true).await;
    assert_eq!(counts(shop.suite()), (Status::Passed, 1, 0, 0), "{}", shop.log());
    let log = std::fs::read_to_string(shop.controller.suite_log(&shop.key()).unwrap()).unwrap();
    assert!(!log.contains("\"Action\""), "its log is for people: {log}");
    assert_eq!(shop.suite().tests[0].outcome, Outcome::Passed);
}

#[tokio::test]
async fn an_install_in_its_folder_comes_before_its_tests() {
    let temp = TempDir::new("command-install");
    let mut shop = Shop::new(&temp, "rust", json!({}));
    says(&shop.root, "whole.txt", &printed(&[("adds", "ok")]));
    shop.controller.run_tests(&[shop.key()], false);
    let folder = shop.root.join("services/cart");
    shop.controller.pause_npm_suites(&folder);
    assert_eq!((shop.suite().status, shop.suite().note.as_str()), (Status::Queued, "waits for its install"));
    assert!(shop.log().ends_with("Tests paused for its install - Cart run again after it"), "{}", shop.log());
    shop.controller.stop_tests(true);
}

#[tokio::test]
async fn a_save_of_its_code_runs_a_watched_suite_and_other_files_dont() {
    let temp = TempDir::new("command-watch");
    let mut shop = Shop::new(&temp, "rust", json!({}));
    let key = shop.key();
    shop.controller.toggle_watch(std::slice::from_ref(&key));
    let folder = shop.root.join("services/cart");
    let now = std::time::Instant::now();
    for other in ["cart/notes.md", "cart/target/debug/build/gen.rs", "stock/src/lib.rs"] {
        shop.controller.test_file_saved(&shop.root.join("services").join(other), false, now);
        assert_eq!(shop.controller.test_watch.due_for(&key), None, "{other}");
    }
    shop.controller.test_file_saved(&folder.join("src/bin/seed.rs"), false, now);
    assert_eq!(shop.controller.test_watch.due_for(&key), Some(None));
}
