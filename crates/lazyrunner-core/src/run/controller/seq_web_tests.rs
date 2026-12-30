use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::*;
use crate::paths::Paths;
use crate::profile::{ProfileDirs, import};
use crate::run::app::Status;
use crate::run::compose::{Config, Service};
use crate::run::controller::Setup;
use crate::testing::{TempDir, clock};

/// A controller for a web app beside what `profile` adds; nothing is started and no engine is looked for.
fn controller(temp: &TempDir, more: &[(&str, Value)]) -> (Controller, mpsc::UnboundedReceiver<Event>) {
    let repo = temp.join("repo");
    crate::testing::write(repo.join("shop.sln"), "");
    let mut profile = json!({
        "schemaVersion": 1, "id": "shop", "name": "Shop", "detect": { "anyFile": ["shop.sln"] }, "watch": ["."],
        "apps": [{ "key": "web", "name": "Web", "type": "command", "run": "node web.js" },
                 { "key": "infra", "name": "Infra", "type": "compose" }]
    });
    more.iter().for_each(|(field, value)| profile[*field] = value.clone());
    let file = temp.join("profile.json");
    crate::config::write(&file, &profile).unwrap();
    let profiles = ProfileDirs { user: temp.join("profiles"), bundled: temp.join("bundled"), only: Some(file.clone()) };
    let paths = Paths { config_file: temp.join("config.json"), state_dir: temp.join("state"), profiles };
    crate::config::write(&paths.config_file, &json!({})).unwrap();
    let project = import(&file, &paths.profiles).unwrap();
    let (events, received) = mpsc::unbounded_channel();
    let mut controller = Controller::new(Setup { project, root: repo, paths, events, guard: None }).unwrap();
    controller.now = clock::now;
    (controller, received)
}

fn seq(state: State, port: Option<u16>) -> Service {
    let local = port.map(|port| (CONTAINER_PORT, port)).into_iter().collect();
    Service { name: "seq".into(), state, image: "datalust/seq:2026".into(), local, ..Service::default() }
}

/// App `key` in its first run, with these services as last polled.
fn runs(controller: &mut Controller, key: &str, services: Vec<Service>) {
    let index = controller.index(key).unwrap();
    let state = &mut controller.states[index];
    (state.status, state.generation) = (Status::Running, 1);
    controller.composed.pretend(key, 1, services);
}

fn said(controller: &Controller) -> Option<(Seq, Option<u16>)> {
    controller.seq().map(|seq| (seq.state, seq.port))
}

#[tokio::test]
async fn theres_no_seq_until_the_profile_or_a_compose_file_has_one() {
    let temp = TempDir::new("seq-web-none");
    let (mut without, _events) = controller(&temp, &[]);
    assert_eq!(said(&without), None);
    without.compose_config_arrived("infra".into(), Ok(Config { ports: vec![8081], has_seq: true }));
    assert_eq!(said(&without), Some((Seq::Stopped, None)), "the repo's own compose file runs one");
    without.compose_config_arrived("infra".into(), Ok(Config::default()));
    assert_eq!(said(&without), None, "the file changed");
    let temp = TempDir::new("seq-web-listed");
    let (listed, _events) = controller(&temp, &[("services", json!(["redis", "seq"]))]);
    assert_eq!(said(&listed), Some((Seq::Stopped, None)), "before anything was asked");
    assert_eq!(listed.seq().unwrap().app, listed.index("devservices").unwrap());
}

#[tokio::test]
async fn seq_is_ready_once_its_container_runs_and_it_answers_on_the_port_it_really_has() {
    let temp = TempDir::new("seq-web-ready");
    let (mut controller, _events) = controller(&temp, &[("services", json!(["seq"]))]);
    runs(&mut controller, "devservices", Vec::new());
    assert_eq!(said(&controller), Some((Seq::Starting, None)), "its container isn't there yet");
    runs(&mut controller, "devservices", vec![seq(State::Starting, Some(5381))]);
    assert_eq!(said(&controller), Some((Seq::Starting, Some(5381))));
    runs(&mut controller, "devservices", vec![seq(State::Up, Some(5381))]);
    let now = (controller.now)();
    controller.tick_seq(now);
    assert_eq!(said(&controller), Some((Seq::Starting, Some(5381))), "its container runs, Seq doesn't answer yet");
    controller.seq_answered((5381, 1), false);
    assert_eq!(said(&controller), Some((Seq::Starting, Some(5381))));
    controller.seq_answered((5380, 1), true);
    assert_eq!(said(&controller), Some((Seq::Starting, Some(5381))), "another one's answer");
    controller.seq_answered((5381, 1), true);
    assert_eq!(said(&controller), Some((Seq::Ready, Some(5381))));
    assert_eq!(controller.seq().unwrap().address().as_deref(), Some("http://localhost:5381"));
    controller.seq_answered((5381, 1), false);
    assert_eq!(said(&controller), Some((Seq::Down, Some(5381))), "it answered before");

    runs(&mut controller, "devservices", vec![seq(State::Up, None)]);
    assert_eq!(said(&controller), Some((Seq::NoPage, None)));
    runs(&mut controller, "devservices", vec![seq(State::Down, Some(5381))]);
    assert_eq!(said(&controller), Some((Seq::Down, Some(5381))));
}

#[tokio::test]
async fn a_seq_that_runs_goes_before_one_that_doesnt() {
    let temp = TempDir::new("seq-web-two");
    let (mut controller, _events) = controller(&temp, &[("services", json!(["seq"]))]);
    controller.compose_config_arrived("infra".into(), Ok(Config { ports: vec![], has_seq: true }));
    let (infra, listed) = (controller.index("infra").unwrap(), controller.index("devservices").unwrap());
    assert_eq!(controller.seq().unwrap().app, infra);
    let services = vec![seq(State::Up, Some(5380)), Service { name: "redis".into(), ..Service::default() }];
    runs(&mut controller, "devservices", services);
    assert_eq!(controller.seq().unwrap().app, listed);
    assert!(!controller.is_only_seq(listed), "redis is in it too");
    runs(&mut controller, "devservices", vec![seq(State::Up, Some(5380))]);
    assert!(controller.is_only_seq(listed) && !controller.is_only_seq(infra));
}

/// Answers one request with this status line; its port.
fn answers(status: &'static str) -> u16 {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut asked = [0u8; 256];
        let read = stream.read(&mut asked).unwrap();
        assert!(String::from_utf8_lossy(&asked[..read]).starts_with("GET /health "));
        let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n");
    });
    port
}

#[tokio::test]
async fn it_is_asked_in_the_background_and_a_503_isnt_in_service() {
    for (status, ready) in [("200 OK", true), ("404 Not Found", true), ("503 Service Unavailable", false)] {
        let temp = TempDir::new("seq-web-asked");
        let (mut controller, mut events) = controller(&temp, &[("services", json!(["seq"]))]);
        let port = answers(status);
        runs(&mut controller, "devservices", vec![seq(State::Up, Some(port))]);
        let now = (controller.now)();
        controller.tick_seq(now);
        controller.tick_seq(now);
        let answer = loop {
            let event = tokio::time::timeout(Duration::from_secs(10), events.recv()).await.unwrap().unwrap();
            if matches!(event, Event::SeqAnswered { .. }) {
                break event;
            }
        };
        assert!(
            matches!(answer, Event::SeqAnswered { of, ready: said } if of == (port, 1) && said == ready),
            "{status}"
        );
        controller.handle(answer);
        assert_eq!(controller.seq().unwrap().state == Seq::Ready, ready, "{status}");
        controller.tick_seq(now);
        assert!(!controller.seq_web.asking, "not again at once");
        clock::advance(ASK_READY);
        let later = (controller.now)();
        controller.tick_seq(later);
        assert!(controller.seq_web.asking);
    }
}
