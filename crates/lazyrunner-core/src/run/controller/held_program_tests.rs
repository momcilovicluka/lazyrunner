//! A Rust app's tests while the app itself runs with older code: a script says what cargo says then, unless it's given
//! a target folder of its own, and a real program in the target folder stands in for the app.

use std::path::{Path, PathBuf};

use serde_json::json;

use super::command_suites_tests::{Shop, printed, says};
use crate::run::Tag;
use crate::run::app::Status as AppStatus;
use crate::run::child::{Child, Spec};
use crate::run::suites::Status;
use crate::testing::{TempDir, write};

const OWN: &str = "target/lazyrunner-tests";
const RAN: &str = "ran.txt";

/// A program that runs for a while, and what it's asked.
fn lasting() -> (PathBuf, &'static [&'static str]) {
    if cfg!(windows) {
        let system = std::env::var_os("SystemRoot").map_or_else(|| "C:/Windows".into(), PathBuf::from);
        (system.join("System32").join("ping.exe"), &["-n", "120", "127.0.0.1"])
    } else {
        ("/bin/sleep".into(), &["120"])
    }
}

fn cart(shop: &Shop) -> PathBuf {
    shop.root.join("services").join("cart")
}

fn program(shop: &Shop) -> PathBuf {
    cart(shop).join("target").join("debug").join(format!("cart{}", std::env::consts::EXE_SUFFIX))
}

/// What cargo 1.100 says when it can't replace `program`.
fn held(program: &Path) -> String {
    format!(
        "   Compiling cart v0.1.0\nerror: failed to remove file `{}`\n\nCaused by:\n  Access is denied. (os error 5)\n",
        program.display()
    )
}

/// The Cart suite with its program built; its tests print `held.txt` and fail in the app's own target folder, and
/// `whole.txt` in another. Each run leaves a line in `ran.txt`.
fn shop(temp: &TempDir) -> Shop {
    let shop = Shop::new(temp, "rust", json!({}));
    let script = if cfg!(windows) {
        "@echo off\r\necho [%CARGO_TARGET_DIR%] %*>>ran.txt\r\nif \"%CARGO_TARGET_DIR%\"==\"\" (type held.txt & exit /b 101)\r\ntype whole.txt\r\n"
    } else {
        "echo \"[$CARGO_TARGET_DIR] $*\" >>ran.txt\nif [ -z \"$CARGO_TARGET_DIR\" ]; then cat held.txt; exit 101; fi\ncat whole.txt\n"
    };
    says(&shop.root, if cfg!(windows) { "tests.cmd" } else { "tests.sh" }, script);
    says(&shop.root, "target/CACHEDIR.TAG", "Signature: 8a477f597d28d172789f06886806bc55\n");
    write(program(&shop), "");
    std::fs::copy(lasting().0, program(&shop)).unwrap();
    says(&shop.root, "held.txt", &held(&program(&shop)));
    says(&shop.root, "whole.txt", &printed(&[("adds", "ok"), ("totals", "ok")]));
    shop
}

/// Cart runs, from its target folder.
fn start(shop: &mut Shop) {
    let spec = Spec {
        program: program(shop),
        args: lasting().1.iter().map(Into::into).collect(),
        dir: cart(shop),
        env: Vec::new(),
    };
    let tag = Tag::App { key: "cart".into(), generation: 0 };
    let child = Child::spawn(&spec, tag, shop.controller.events.clone(), None).unwrap();
    let state = &mut shop.controller.states[0];
    state.key = "cart".into();
    state.status = AppStatus::Running;
    state.child = Some(child);
}

fn stop(shop: &mut Shop) {
    let state = &mut shop.controller.states[0];
    state.child = None;
    state.status = AppStatus::Stopped;
}

/// The runs so far: whether each had the target folder of its own, and what it was asked for.
fn runs(shop: &Shop) -> Vec<(bool, String)> {
    let ran = std::fs::read_to_string(cart(shop).join(RAN)).unwrap_or_default().replace('\\', "/");
    ran.lines()
        .map(|line| {
            let (target, asked) = line.trim_start_matches('[').split_once(']').unwrap();
            assert!(target.is_empty() || target.ends_with(OWN), "{target}");
            (!target.is_empty(), asked.trim().to_string())
        })
        .collect()
}

#[tokio::test]
async fn tests_whose_app_holds_its_program_run_in_a_folder_of_their_own_while_its_up() {
    let temp = TempDir::new("held-program");
    let mut shop = shop(&temp);
    start(&mut shop);
    shop.run(false).await;
    assert_eq!((shop.suite().status, shop.suite().passed), (Status::Passed, 2), "{}", shop.log());
    assert_eq!(runs(&shop).iter().map(|(own, _)| *own).collect::<Vec<_>>(), [false, true]);
    let log = shop.log().replace('\\', "/");
    assert!(log.contains("services/cart/target/lazyrunner-tests"), "{log}");
    assert!(log.contains("builds everything again"), "{log}");

    shop.run(false).await;
    assert_eq!(runs(&shop).len(), 3, "it doesn't fail first again");
    assert!(runs(&shop)[2].0);
    assert_eq!(shop.log().matches("builds everything again").count(), 1);

    stop(&mut shop);
    says(&shop.root, "held.txt", &printed(&[("adds", "ok")]));
    shop.run(false).await;
    assert!(!runs(&shop)[3].0, "the app stopped, so its own target folder does again");
}

#[tokio::test]
async fn the_failed_tests_run_again_there_too() {
    let temp = TempDir::new("held-picked");
    let mut shop = shop(&temp);
    says(&shop.root, "whole.txt", &printed(&[("adds", "ok"), ("totals", "FAILED")]));
    start(&mut shop);
    shop.run(false).await;
    assert_eq!((shop.suite().status, shop.suite().failed), (Status::Failed, 1), "{}", shop.log());
    says(&shop.root, "whole.txt", &printed(&[("totals", "ok")]));
    shop.run(true).await;
    assert_eq!((shop.suite().status, shop.suite().passed), (Status::Passed, 2), "{}", shop.log());
    let runs = runs(&shop);
    assert!(runs[2].0 && runs[2].1.contains("totals"), "{runs:?}");
}

#[tokio::test]
async fn a_program_something_else_holds_and_any_other_failure_say_their_own_reason_after_one_run() {
    let temp = TempDir::new("held-by-another");
    let mut shop = shop(&temp);
    shop.run(false).await;
    assert_eq!(runs(&shop).len(), 1, "no app of lazyrunner's runs it: {}", shop.log());
    assert_eq!(shop.suite().status, Status::Error);
    assert!(shop.suite().note.contains("failed to remove file"), "{}", shop.suite().note);

    start(&mut shop);
    says(&shop.root, "held.txt", &held(&cart(&shop).join("target").join("debug").join("stock.exe")));
    shop.run(false).await;
    assert_eq!(runs(&shop).len(), 2, "Cart runs another program: {}", shop.log());
    says(&shop.root, "held.txt", "error[E0425]: cannot find value `rate` in this scope\n --> src/main.rs:4:5\n");
    shop.run(false).await;
    assert_eq!(runs(&shop).len(), 3, "{}", shop.log());
    assert!(shop.suite().note.contains("cannot find value `rate`"), "{}", shop.suite().note);
}

#[tokio::test]
async fn a_run_that_fails_the_same_in_its_own_folder_isnt_made_a_third_time() {
    let temp = TempDir::new("held-again");
    let mut shop = shop(&temp);
    says(&shop.root, "whole.txt", &held(&program(&shop)));
    start(&mut shop);
    shop.run(false).await;
    assert_eq!(runs(&shop).len(), 2, "{}", shop.log());
    assert_eq!(shop.suite().status, Status::Error);
    assert!(shop.suite().note.contains("failed to remove file"), "{}", shop.suite().note);
}
