//! Rust and Java apps' builds followed into their maps by a controller (#95), a script that prints what the tool would
//! in its place.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

use super::Controller;
use super::tests::controller;
use crate::profile::{Found, ProfileDirs, REPO_PROFILE_FILE, Source, resolve};
use crate::run::Event;
use crate::run::build_map::{self, BuildRun, ProjectRun, ProjectState};
use crate::testing::{TempDir, write};

const KEY: &str = "cart";
const CORE: &str = "lazyrunner-task {\"task\":\":core:compileJava\",\"took\":900,\"ago\":0,\"result\":\"worked\"}";
const WEB_FAILED: &str = "lazyrunner-task {\"task\":\":web:compileJava\",\"took\":80,\"ago\":0,\"result\":\"failed\"}";
const WEB: &str = "lazyrunner-task {\"task\":\":web:compileJava\",\"took\":300,\"ago\":0,\"result\":\"worked\"}";
const WARNING: &str = "Cart.java:3: warning: [removal] stop() in Thread has been deprecated";
const ERROR: &str = "Page.java:7: error: ';' expected";

struct Shop {
    controller: Controller,
    events: UnboundedReceiver<Event>,
    folder: PathBuf,
}

/// Leaves what it was asked in `asked.txt`, prints `says.txt`, goes on for a while when there's a `lasts.txt`, and
/// exits with what `exit.txt` says.
fn stand_in(folder: &Path, name: &str) {
    write(folder.join("exit.txt"), "0");
    if cfg!(windows) {
        let script = "@echo off\r\necho %*>asked.txt\r\ntype says.txt\r\nif exist lasts.txt ping -n 120 127.0.0.1 >nul\r\nset /p code=<exit.txt\r\nexit /b %code%\r\n";
        write(folder.join(format!("{name}.bat")), script);
    } else {
        let script = "#!/bin/sh\necho \"$*\" >asked.txt\ncat says.txt\nif [ -f lasts.txt ]; then exec sleep 120; fi\nexit $(cat exit.txt)\n";
        write(folder.join(name), script);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(folder.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}

impl Shop {
    /// A cart app of `language` with `files`, and on top of its preset what `more` says.
    fn new(temp: &TempDir, language: &str, tool: &str, files: &[(&str, &str)], more: Value) -> Self {
        let (mut controller, events) = controller(temp, json!({}));
        let root = controller.root.clone();
        let folder = root.join("services/cart");
        files.iter().for_each(|(name, text)| write(folder.join(name), text));
        stand_in(&folder, tool);
        let mut app = json!({ "key": KEY, "name": "Cart", "type": language, "cwd": "services/cart", "run": "serve" });
        app.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "watch": ["."], "apps": [app] });
        let path = root.join("services").join(REPO_PROFILE_FILE);
        write(&path, &profile.to_string());
        let dirs = ProfileDirs { user: root.join("none"), bundled: root.join("none"), only: None };
        let found = Found { path, source: Source::Repo, root: Some(root) };
        controller.apps = vec![resolve(&found, &dirs).unwrap().apps.remove(0)];
        controller.states.truncate(1);
        controller.states[0].key = KEY.into();
        // The last build's map, of another day.
        let kernel = ProjectRun { name: "old".into(), done_at: Some(1.0), ..ProjectRun::default() };
        let old = BuildRun { key: KEY.into(), seconds: Some(2.0), ok: Some(true), ..BuildRun::default() };
        let old = BuildRun { projects: vec![kernel], ..old };
        assert_eq!(build_map::save(&controller.own_dir, &old), None);
        controller.build_runs.insert(KEY.into(), old);
        Self { controller, events, folder }
    }

    fn gradle(temp: &TempDir) -> Self {
        let web = "dependencies { implementation project(':core') }\n";
        let files = [
            ("settings.gradle", "include 'core', 'web'\n"),
            ("build.gradle", ""),
            ("core/build.gradle", ""),
            ("core/src/main/java/Cart.java", ""),
            ("web/build.gradle", web),
            ("web/src/main/java/Page.java", ""),
        ];
        Self::new(temp, "java", "gradlew", &files, json!({}))
    }

    fn cargo(temp: &TempDir, build: &str) -> Self {
        let files = [("Cargo.toml", "[package]\nname = \"cart\"\nversion = \"0.1.0\"\n"), ("src/lib.rs", "")];
        Self::new(temp, "rust", "cargo", &files, json!({ "build": build }))
    }

    async fn until(&mut self, is_there: impl Fn(&Controller) -> bool) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        while !is_there(&self.controller) {
            match tokio::time::timeout_at(deadline, self.events.recv()).await {
                Ok(Some(event)) => self.controller.handle(event),
                _ => panic!("timed out; the log:\n{}", self.log()),
            }
        }
    }

    /// Builds it, the tool printing `lines` and exiting with `code`.
    async fn build(&mut self, lines: &[&str], code: i32) {
        write(self.folder.join("says.txt"), &(lines.join("\n") + "\n"));
        write(self.folder.join("exit.txt"), &code.to_string());
        self.controller.build_only(Some(&[KEY.to_string()]));
        assert!(self.controller.building.is_some(), "{}", self.log());
        self.until(|controller| controller.building.is_none()).await;
    }

    fn log(&self) -> String {
        self.controller.log.iter().map(|entry| entry.text.as_str()).collect::<Vec<_>>().join("\n")
    }

    fn column(&self) -> String {
        let lines = self.controller.states[0].output.newest_first(0);
        lines.map(|line| line.text.clone()).collect::<Vec<_>>().join("\n")
    }

    /// What the tool was asked for (Windows quotes an argument with a `=` for a batch file).
    fn asked(&self) -> String {
        std::fs::read_to_string(self.folder.join("asked.txt")).unwrap_or_default().replace('"', "")
    }

    fn states(&self) -> Vec<(String, ProjectState)> {
        let run = self.controller.build_run(KEY).expect("a map");
        (0..run.projects.len()).map(|at| (run.projects[at].name.clone(), run.state(at))).collect()
    }

    /// Neither a map in this session nor one for the next.
    fn has_no_map(&self) -> bool {
        self.controller.build_run(KEY).is_none() && build_map::load(&self.controller.own_dir, KEY).is_none()
    }
}

fn of(states: [(&str, ProjectState); 2]) -> Vec<(String, ProjectState)> {
    states.map(|(name, state)| (name.to_string(), state)).to_vec()
}

#[tokio::test]
async fn a_gradle_builds_modules_are_its_map_and_its_column_shows_only_what_gradle_said() {
    let temp = TempDir::new("build-map-gradle");
    let mut shop = Shop::gradle(&temp);
    shop.build(&[CORE, WARNING, WEB], 0).await;
    assert_eq!(shop.states(), of([("core", ProjectState::Done), ("web", ProjectState::Done)]), "{}", shop.log());
    assert!(shop.asked().contains("-q classes") && shop.asked().contains("--init-script"), "{}", shop.asked());
    let column = shop.column();
    assert!(column.contains(WARNING) && !column.contains("lazyrunner-task"), "{column}");
    assert!(column.contains("gradlew -q classes ────"), "the command as the profile has it: {column}");
    let kept = build_map::load(&shop.controller.own_dir, KEY).expect("kept for the next session");
    assert_eq!((kept.ok, kept.projects.len()), (Some(true), 2));
}

#[tokio::test]
async fn a_build_that_fails_shows_its_error_and_where_it_stopped() {
    let temp = TempDir::new("build-map-fails");
    let mut shop = Shop::gradle(&temp);
    shop.build(&[CORE, ERROR, WEB_FAILED], 1).await;
    assert_eq!(shop.states(), of([("core", ProjectState::Done), ("web", ProjectState::Failed)]));
    let run = shop.controller.build_run(KEY).unwrap();
    assert_eq!((run.ok, run.done()), (Some(false), 1));
    assert!(shop.column().contains(ERROR), "{}", shop.column());
    let errors = shop.controller.failed_build_errors.get(KEY).expect("its errors, for y");
    assert!(!format!("{errors:?}").contains("lazyrunner-task"), "{errors:?}");
}

#[tokio::test]
async fn a_stopped_build_isnt_a_finished_map() {
    let temp = TempDir::new("build-map-stopped");
    let mut shop = Shop::gradle(&temp);
    write(shop.folder.join("says.txt"), &format!("{CORE}\n"));
    write(shop.folder.join("lasts.txt"), "");
    shop.controller.build_only(Some(&[KEY.to_string()]));
    shop.until(|controller| controller.build_run(KEY).is_some_and(|run| run.projects[0].started_at.is_some())).await;
    shop.controller.cancel_build(false);
    assert_eq!(shop.states(), of([("core", ProjectState::Unfinished), ("web", ProjectState::Skipped)]));
    assert_eq!(shop.controller.build_run(KEY).unwrap().ok, Some(false));
}

#[tokio::test]
async fn a_build_that_says_nothing_of_its_modules_leaves_no_map_not_even_the_last_one() {
    let temp = TempDir::new("build-map-silent");
    let mut shop = Shop::gradle(&temp);
    shop.build(&["BUILD SUCCESSFUL"], 0).await;
    assert!(shop.has_no_map());
    assert!(shop.log().contains("No build map of Cart"), "{}", shop.log());
}

#[tokio::test]
async fn a_command_of_the_users_runs_as_it_is_written_and_has_a_map_only_when_it_says_enough() {
    let temp = TempDir::new("build-map-own");
    let mut shop = Shop::cargo(&temp, "./cargo build --release");
    shop.build(&["   Compiling cart v0.1.0", "    Finished `release` profile"], 0).await;
    assert_eq!(shop.asked().trim(), "build --release");
    assert!(shop.has_no_map() && !shop.log().contains("No build map"), "{}", shop.log());

    let temp = TempDir::new("build-map-own-json");
    let mut shop = Shop::cargo(&temp, "./cargo build --message-format=json");
    let manifest = serde_json::to_string(&shop.folder.join("Cargo.toml")).unwrap();
    let done = format!(
        r#"{{"reason":"compiler-artifact","manifest_path":{manifest},"target":{{"kind":["lib"]}},"fresh":false}}"#
    );
    shop.build(&[&done, r#"{"reason":"build-finished","success":true}"#], 0).await;
    assert_eq!(shop.asked().trim(), "build --message-format=json");
    assert_eq!(shop.states(), [("cart".to_string(), ProjectState::Done)], "{}", shop.log());
}
