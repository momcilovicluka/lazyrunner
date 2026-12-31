use std::path::Path;

use serde_json::json;
use tokio::sync::mpsc;

use super::super::seq_web::Seq;
use super::*;
use crate::paths::Paths;
use crate::profile::{ProfileDirs, import};
use crate::run::controller::Setup;
use crate::run::installed_seq::tests::{LISTENS, RUNNING, STOPPED, fake, ran};
use crate::testing::{TempDir, clock};

type Events = mpsc::UnboundedReceiver<Event>;

/// The shop with an installed Seq that is `state`: a made-up `seq` command, no service of this computer's.
fn shop(temp: &TempDir, state: &str) -> (Controller, Events) {
    let repo = temp.join("repo");
    crate::testing::write(repo.join("shop.sln"), "");
    let profile = json!({
        "schemaVersion": 1, "id": "shop", "name": "Shop", "detect": { "anyFile": ["shop.sln"] }, "watch": ["."],
        "apps": [{ "key": "web", "name": "Web", "type": "command", "run": "node web.js" }],
        "services": ["seq:installed"]
    });
    let file = temp.join("profile.json");
    crate::config::write(&file, &profile).unwrap();
    let profiles = ProfileDirs { user: temp.join("profiles"), bundled: temp.join("bundled"), only: Some(file.clone()) };
    let paths = Paths { config_file: temp.join("config.json"), state_dir: temp.join("state"), profiles };
    crate::config::write(&paths.config_file, &json!({})).unwrap();
    let project = import(&file, &paths.profiles).unwrap();
    let (events, received) = mpsc::unbounded_channel();
    let mut controller = Controller::new(Setup { project, root: repo, paths, events, guard: None }).unwrap();
    controller.now = clock::now;
    controller.installed.ways = fake(&seq_folder(temp), state, LISTENS);
    (controller, received)
}

fn seq_folder(temp: &TempDir) -> std::path::PathBuf {
    temp.join("seq")
}

fn only() -> [String; 1] {
    [services::INSTALLED_KEY.to_string()]
}

/// Handles events until the start on its way has ended.
async fn begun(controller: &mut Controller, events: &mut Events) {
    while controller.installed.start.is_some() {
        let event = tokio::time::timeout(Duration::from_secs(30), events.recv()).await.unwrap().unwrap();
        controller.handle(event);
    }
}

fn wait_for_stop(controller: &mut Controller) {
    let status = controller.installed.stopping.as_mut().unwrap().wait().unwrap();
    assert!(status.success());
}

fn status(controller: &Controller) -> &Status {
    &controller.states[1].status
}

fn log(controller: &Controller) -> String {
    controller.log.iter().map(|entry| format!("{}\n", entry.text)).collect()
}

fn column(controller: &Controller) -> String {
    controller.states[1].output.newest_first(0).map(|line| format!("{}\n", line.text)).collect()
}

fn started(folder: &Path) -> bool {
    ran(folder).contains("service start")
}

fn stopped(folder: &Path) -> bool {
    ran(folder).contains("service stop")
}

#[tokio::test]
async fn it_starts_with_the_stack_is_up_once_it_answers_and_stops_as_lazyrunner_quits() {
    let temp = TempDir::new("installed-ours");
    let (mut controller, mut events) = shop(&temp, STOPPED);
    assert_eq!(controller.seq().unwrap().state, Seq::Stopped);
    controller.start(Some(&only()), false);
    assert_eq!(controller.seq().unwrap().state, Seq::Starting);
    assert!(controller.handover_blocked().is_some(), "nobody knows yet whose it is");
    begun(&mut controller, &mut events).await;
    assert!(started(&seq_folder(&temp)) && column(&controller).contains("lazyrunner started it"));
    assert!(!controller.states[1].is_up(), "its page hasn't answered");
    controller.pretend_seq(1, 5342, true);
    assert!(controller.states[1].is_up() && log(&controller).contains("Ready in"), "{}", log(&controller));
    let seq = controller.seq().unwrap();
    assert_eq!((seq.state, seq.port, controller.is_only_seq(1)), (Seq::Ready, Some(5342), true));
    assert!(!controller.leaves_running(services::INSTALLED_KEY));
    controller.shutdown();
    wait_for_stop(&mut controller);
    assert!(stopped(&seq_folder(&temp)));
}

#[tokio::test]
async fn one_that_ran_before_is_used_and_never_stopped() {
    let temp = TempDir::new("installed-theirs");
    let (mut controller, mut events) = shop(&temp, RUNNING);
    controller.start(Some(&only()), false);
    begun(&mut controller, &mut events).await;
    assert!(controller.leaves_running(services::INSTALLED_KEY) && column(&controller).contains("leaves it running"));
    controller.stop(Some(&only()), false);
    assert!(log(&controller).contains("Let Seq go"), "{}", log(&controller));
    controller.start(Some(&only()), false);
    begun(&mut controller, &mut events).await;
    controller.shutdown();
    assert!(controller.installed.stopping.is_none());
    assert!(!started(&seq_folder(&temp)) && !stopped(&seq_folder(&temp)), "{}", ran(&seq_folder(&temp)));
}

#[tokio::test]
async fn without_the_rights_the_log_says_what_to_run_and_the_others_go_on() {
    let temp = TempDir::new("installed-rights");
    let (mut controller, mut events) = shop(&temp, STOPPED);
    crate::testing::write(seq_folder(&temp).join("denied"), "");
    controller.start(Some(&only()), false);
    begun(&mut controller, &mut events).await;
    assert!(matches!(status(&controller), Status::Error(_)));
    assert!(log(&controller).contains("needs an administrator"), "{}", log(&controller));
    assert!(controller.ready_pending.is_empty(), "nothing waits for it to be ready");
    controller.shutdown();
    assert!(!stopped(&seq_folder(&temp)));
}

#[tokio::test]
async fn quitting_while_it_starts_stops_what_it_started() {
    let temp = TempDir::new("installed-quit");
    let (mut controller, mut events) = shop(&temp, STOPPED);
    controller.start(Some(&only()), false);
    controller.shutdown();
    let folder = seq_folder(&temp);
    // However far the start had got: its own stop, or the one of the quit, is on its way.
    if started(&folder) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !stopped(&folder) && Instant::now() < deadline {
            std::thread::sleep(QUIT_LOOKS);
        }
        assert!(stopped(&folder), "{}", ran(&folder));
    }
    while let Ok(event) = events.try_recv() {
        controller.handle(event);
    }
    assert_eq!(*status(&controller), Status::Stopped);
    assert_eq!(ran(&folder).matches("service stop").count(), usize::from(started(&folder)), "once");
}

#[tokio::test]
async fn stopped_and_started_again_it_waits_for_its_own_stop() {
    let temp = TempDir::new("installed-again");
    let (mut controller, mut events) = shop(&temp, STOPPED);
    controller.start(Some(&only()), false);
    begun(&mut controller, &mut events).await;
    controller.restart("by hand", Some(&only()), false);
    begun(&mut controller, &mut events).await;
    assert!(!controller.leaves_running(services::INSTALLED_KEY), "still lazyrunner's");
    let service: Vec<String> =
        ran(&seq_folder(&temp)).lines().filter(|line| line.starts_with("service st")).map(str::to_string).collect();
    let once = ["service status", "service start"];
    assert_eq!(service, [&once[..], &["service stop"], &once[..]].concat());
}

#[tokio::test]
async fn once_its_service_stops_by_itself_its_column_says_so() {
    let temp = TempDir::new("installed-gone");
    let (mut controller, mut events) = shop(&temp, RUNNING);
    controller.start(Some(&only()), false);
    begun(&mut controller, &mut events).await;
    controller.pretend_seq(1, 5342, true);
    controller.pretend_seq(1, 5342, false);
    let answer = tokio::time::timeout(Duration::from_secs(30), events.recv()).await.unwrap().unwrap();
    controller.handle(answer);
    assert!(controller.states[1].is_running(), "its service runs: it only didn't answer");
    crate::testing::write(seq_folder(&temp).join("state"), STOPPED);
    controller.pretend_seq(1, 5342, false);
    let answer = tokio::time::timeout(Duration::from_secs(30), events.recv()).await.unwrap().unwrap();
    controller.handle(answer);
    assert_eq!(*status(&controller), Status::Exited(None));
    assert_eq!(controller.seq().unwrap().state, Seq::Stopped);
    controller.shutdown();
    assert!(!stopped(&seq_folder(&temp)));
}

#[tokio::test]
async fn the_next_lazyrunner_knows_whose_it_is() {
    let temp = TempDir::new("installed-handover");
    let (mut before, mut events) = shop(&temp, STOPPED);
    before.start(Some(&only()), false);
    begun(&mut before, &mut events).await;
    before.pretend_seq(1, 5342, true);
    let releasing = before.release_running().unwrap();
    let passed = before.write_handover(releasing).unwrap();
    before.shutdown();
    assert!(!stopped(&seq_folder(&temp)), "it's the next one's now");

    let handover = super::super::handover::read(&passed.file).unwrap();
    let (mut after, _events) = shop(&temp, RUNNING);
    // SAFETY: the handover has no handles: no other app ran.
    let restart = unsafe { after.take_over(handover) };
    assert!(restart.is_empty() && after.states[1].is_up() && !after.leaves_running(services::INSTALLED_KEY));
    after.shutdown();
    wait_for_stop(&mut after);
    assert!(stopped(&seq_folder(&temp)));
}
