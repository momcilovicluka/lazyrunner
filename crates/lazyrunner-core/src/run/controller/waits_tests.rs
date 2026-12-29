//! Apps that wait for others (`"waitFor"`): a made-up shop whose web app needs its services, and an API that's built.

use std::time::Duration;

use serde_json::{Value, json};

use super::Setup;
use super::*;
use crate::paths::Paths;
use crate::profile::{ProfileDirs, import};
use crate::run::app::Status;
use crate::run::compose::{Service, State};
use crate::testing::{TempDir, write};

/// `infra` is held to its ready line, `web` waits for it, `mail` for both.
fn shop(temp: &TempDir) -> Controller {
    let app = |key: &str, name: &str, wait: Value| {
        json!({ "key": key, "name": name, "type": "command", "run": ["cmd", "/c", "ping -n 60 127.0.0.1"],
                "ready": { "line": "never said" }, "waitFor": wait })
    };
    let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "detect": { "anyFile": ["shop.md"] },
        "watch": ["."], "apps": [
            app("web", "Web", json!(["infra"])),
            app("infra", "Infra", json!([])),
            app("mail", "Mail", json!(["Web", "infra"])),
        ] });
    let root = temp.join("repo");
    write(root.join("shop.md"), "the shop");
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

fn up(controller: &mut Controller, key: &str) {
    let index = controller.index(key).unwrap();
    let state = &mut controller.states[index];
    (state.status, state.up_generation) = (Status::Running, Some(state.generation));
}

fn end(controller: &mut Controller, key: &str, status: Status) {
    let index = controller.index(key).unwrap();
    controller.states[index].status = status;
}

fn tick(controller: &mut Controller) {
    let now = (controller.now)();
    controller.tick_waits(now);
}

fn said(controller: &Controller, text: &str) -> bool {
    controller.log.iter().any(|entry| entry.text.contains(text))
}

#[tokio::test]
async fn apps_start_one_after_another_as_what_they_wait_for_gets_up() {
    let temp = TempDir::new("waits-order");
    let mut shop = shop(&temp);
    shop.start(None, false);
    assert!(shop.is_running("infra") && !shop.is_running("web") && !shop.is_running("mail"));
    assert_eq!(shop.held_keys(), ["web", "mail"]);
    assert!(said(&shop, "Web waits for Infra"), "{:?}", shop.log);
    tick(&mut shop);
    assert!(!shop.is_running("web"), "it isn't up yet");
    up(&mut shop, "infra");
    tick(&mut shop);
    assert!(shop.is_running("web") && !shop.is_running("mail"), "the mail still waits for the web app");
    assert!(said(&shop, "Starting Web - Infra is up"), "{:?}", shop.log);
    assert_eq!(shop.waiting_for("mail").as_deref(), Some("Web"));
    up(&mut shop, "web");
    shop.watch_states();
    assert!(!said(&shop, "Ready in"), "one of the start is still held");
    tick(&mut shop);
    assert!(shop.is_running("mail") && shop.held_keys().is_empty());
    up(&mut shop, "mail");
    shop.watch_states();
    assert!(said(&shop, "Ready in"), "{:?}", shop.log);
    shop.shutdown();
}

#[tokio::test]
async fn what_needs_an_app_that_failed_doesnt_start_and_says_why() {
    let temp = TempDir::new("waits-failed");
    let mut shop = shop(&temp);
    shop.start(None, false);
    end(&mut shop, "infra", Status::Exited(Some(1)));
    tick(&mut shop);
    assert!(!shop.is_running("web") && shop.held_keys().is_empty(), "nor does the mail, which needs both");
    assert!(said(&shop, "✗ Web not started: Infra, which it waits for, exited"), "{:?}", shop.log);
    shop.shutdown();
}

#[tokio::test]
async fn a_restart_after_a_crash_is_waited_for() {
    let temp = TempDir::new("waits-restart");
    let mut shop = shop(&temp);
    shop.start(None, false);
    end(&mut shop, "infra", Status::Exited(Some(1)));
    let next = Some(((shop.now)(), Duration::from_secs(1)));
    shop.recoveries.insert("infra".into(), Recovery { next, ..Recovery::default() });
    tick(&mut shop);
    assert!(shop.is_held("web"), "it starts again in a moment");
    shop.shutdown();
}

#[tokio::test]
async fn u_starts_a_held_app_anyway_and_a_stop_lets_it_go() {
    let temp = TempDir::new("waits-anyway");
    let mut shop = shop(&temp);
    shop.start(None, false);
    shop.start(None, false);
    assert!(said(&shop, "Web waits for Infra (u starts it anyway)"), "U again says so: {:?}", shop.log);
    assert!(shop.handover_blocked().is_some(), "the next lazyrunner wouldn't know that they wait");
    shop.start(Some(&["web".to_string()]), false);
    assert!(shop.is_running("web") && shop.is_held("mail"));
    assert!(said(&shop, "Web doesn't wait for Infra any longer"), "{:?}", shop.log);
    assert!(shop.getting_ready().contains(&"web".to_string()), "a wait for ready goes on");
    shop.stop(Some(&["mail".to_string()]), false);
    assert!(shop.held_keys().is_empty() && said(&shop, "Mail no longer waits to start."), "{:?}", shop.log);
    up(&mut shop, "infra");
    up(&mut shop, "web");
    tick(&mut shop);
    assert!(!shop.is_running("mail"), "stopped, so it stays stopped");
    shop.shutdown();
}

#[tokio::test]
async fn one_app_started_by_itself_doesnt_wait_for_what_isnt_running() {
    let temp = TempDir::new("waits-alone");
    let mut shop = shop(&temp);
    shop.start(Some(&["web".to_string()]), false);
    assert!(shop.is_running("web") && said(&shop, "Web starts without Infra, which it waits for"), "{:?}", shop.log);
    shop.start(Some(&["infra".to_string()]), false);
    shop.start(Some(&["mail".to_string()]), false);
    assert!(shop.is_held("mail"), "both are on their way up");
    shop.shutdown();
}

#[tokio::test]
async fn an_app_queued_for_its_build_is_waited_for_and_a_failed_build_isnt() {
    let temp = TempDir::new("waits-build");
    let mut shop = shop(&temp);
    shop.build_queue = vec!["infra".into()];
    let web = ["web".to_string()];
    assert!(shop.start_in_order(&web, &[], &[]).is_empty() && shop.is_held("web"));
    shop.build_queue.clear();
    tick(&mut shop);
    assert!(!shop.is_running("web") && said(&shop, "isn't running (u starts it anyway)"), "{:?}", shop.log);
    shop.build_only = true;
    shop.build_queue = vec!["infra".into()];
    assert_eq!(shop.start_in_order(&web, &[], &[]), web, "b leaves it stopped: nothing to wait for");
    shop.build_only = false;
    shop.build_queue.clear();
    shop.shutdown();
}

#[tokio::test]
async fn a_long_wait_is_said_once_with_the_service_that_isnt_up() {
    let temp = TempDir::new("waits-long");
    let mut shop = shop(&temp);
    shop.start(None, false);
    let service = |name: &str, state| Service { name: name.into(), state, ..Service::default() };
    let services = vec![service("cache", State::Up), service("db", State::Starting)];
    let generation = shop.state("infra").unwrap().generation;
    shop.composed.pretend("infra", generation, services);
    assert_eq!(shop.waiting_for("web").as_deref(), Some("Infra · db starting"));
    assert_eq!((shop.readiness("infra"), shop.readiness("web")), (0.5, 0.0));
    let later = (shop.now)() + Duration::from_secs(61);
    shop.tick_waits(later);
    shop.tick_waits(later);
    let long = shop.log.iter().filter(|entry| entry.text.contains("Web still waits for Infra · db starting")).count();
    assert_eq!(long, 1, "{:?}", shop.log);
    shop.shutdown();
}

#[tokio::test]
async fn the_map_draws_what_an_app_waits_for() {
    let temp = TempDir::new("waits-map");
    let shop = shop(&temp);
    let declared: Vec<_> =
        shop.stack_edges().into_iter().map(|edge| (edge.from, edge.to, edge.declared_in.unwrap_or_default())).collect();
    assert!(declared.contains(&("mail".into(), "web".into(), "waitFor".into())), "{declared:?}");
}

#[tokio::test]
async fn an_app_stopped_for_a_rewind_is_waited_for() {
    let temp = TempDir::new("waits-rewind");
    let mut shop = shop(&temp);
    shop.start(None, false);
    end(&mut shop, "infra", Status::Stopped);
    let mut work = shop.work(1, super::save_points::Doing::Rewinding("s1".into()), "localhost", "ShopLocal");
    work.stopped = vec!["infra".into()];
    shop.db_work = Some(work);
    tick(&mut shop);
    assert!(shop.is_held("web"), "infra starts again after the rewind");
    shop.db_work = None;
    tick(&mut shop);
    assert!(!shop.is_held("web"), "it didn't");
    shop.shutdown();
}

#[tokio::test]
async fn an_app_that_nothing_says_is_up_counts_as_up_once_it_runs() {
    let temp = TempDir::new("waits-worker");
    let mut shop = shop(&temp);
    let index = shop.index("infra").unwrap();
    shop.apps[index].kind = crate::profile::AppKind::Dotnet {
        project: "Worker/Worker.csproj".into(),
        launch_profile: String::new(),
        swagger: None,
        args: Vec::new(),
    };
    end(&mut shop, "infra", Status::Running);
    let web = ["web".to_string()];
    assert_eq!(shop.start_in_order(&web, &[], &[]), web, "a worker without a port: it would wait forever");
    shop.shutdown();
}

#[tokio::test]
async fn a_held_app_is_built_again_when_its_code_changes() {
    let temp = TempDir::new("waits-stale");
    let mut shop = shop(&temp);
    shop.start(None, false);
    let index = shop.index("web").unwrap();
    let crate::profile::AppKind::Command(command) = &mut shop.apps[index].kind else { panic!("a command app") };
    command.build = ["cmd", "/c", "exit 0"].map(String::from).to_vec();
    shop.set_setting("restartOnCodeChange", json!(true));
    let at = (shop.now)();
    shop.command_changes.insert("web".into(), (at, "web/app.py".into()));
    shop.test_command_changes(at + Duration::from_secs(60));
    assert!(said(&shop, "Restarting Web (code changed: app.py)"), "{:?}", shop.log);
    assert!(shop.building.as_ref().is_some_and(|job| job.key == "web"), "{:?}", shop.log);
    shop.shutdown();
}

#[tokio::test]
async fn an_install_keeps_a_held_app_waiting_and_s_ends_both() {
    let temp = TempDir::new("waits-install");
    let mut shop = shop(&temp);
    shop.start(None, false);
    let index = shop.index("web").unwrap();
    let crate::profile::AppKind::Command(command) = &mut shop.apps[index].kind else { panic!("a command app") };
    command.install = ["cmd", "/c", "ping -n 60 127.0.0.1"].map(String::from).to_vec();
    shop.npm_ci(Some("web"));
    assert!(shop.npm_ci.is_some(), "{:?}", shop.log);
    up(&mut shop, "infra");
    tick(&mut shop);
    assert!(!shop.is_running("web") && shop.is_held("web"), "not onto a half-written install");
    shop.stop_focused("web");
    assert!(shop.npm_ci.is_none() && !shop.is_held("web"), "s ends the install and the wait: {:?}", shop.log);
    shop.shutdown();
}

#[tokio::test]
async fn the_kept_session_has_the_apps_that_wait() {
    let temp = TempDir::new("waits-session");
    let mut shop = shop(&temp);
    shop.start(None, false);
    shop.save_session(json!({}));
    let kept = crate::run::session::load(&shop.own_dir, &shop.branch, jiff::Timestamp::now()).unwrap();
    assert_eq!(kept.running, ["web", "infra", "mail"]);
    shop.shutdown();
}
