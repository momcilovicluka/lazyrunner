//! `Alt+o`: Seq's page on the picked request, the focused app, or as it is; and what's said while there's none to open.

use lazyrunner_core::json;
use lazyrunner_core::run::compose::{Service, State};
use lazyrunner_core::run::requests::Finished;
use lazyrunner_core::run::{Event, app::Status};
use serde_json::json;

use super::super::Overlay;
use super::{OPENED, Screen, agent, composed, of_profile, sample_profile, screen};

const PAGE: &str = "http://localhost:5381/#/events";

fn opened() -> Vec<String> {
    OPENED.with(|opened| opened.borrow_mut().drain(..).collect())
}

fn seq(state: State) -> Service {
    Service {
        name: "seq".into(),
        state,
        detail: "running".into(),
        image: "datalust/seq:2026".into(),
        local: vec![(80, 5381)],
        ..Service::default()
    }
}

/// The first app is a compose app that runs `services`, Seq's page on 5381; the second is Billing, a .NET app.
fn running(label: &str, services: Vec<Service>, ready: bool) -> Screen {
    let mut screen = composed(label);
    let key = screen.controller.apps[0].key.clone();
    screen.controller.handle(Event::ComposeServices { key, generation: 1, services: Ok(services) });
    screen.controller.pretend_seq(0, 5381, ready);
    screen
}

fn log(screen: &Screen) -> String {
    screen.controller.log.iter().map(|entry| format!("{}\n", entry.text)).collect()
}

fn served(screen: &mut Screen, path: &str, request_id: Option<&str>) {
    let app = screen.controller.apps[1].key.clone();
    let request = Finished {
        method: "GET".into(),
        path: path.into(),
        status: 200,
        request_id: request_id.map(str::to_string),
        ..Finished::default()
    };
    screen.controller.requests.merge(&app, request, jiff::ZonedDateTime::now());
}

#[tokio::test]
async fn without_a_seq_the_key_says_what_would_give_one() {
    let mut screen = screen("seq-none", json!({}));
    screen.press("Alt+o");
    assert!(opened().is_empty());
    let said = screen.last_log();
    assert!(said.contains(r#""services": ["seq"]"#) && said.contains("datalust/seq"), "{said}");
    assert!(agent(&mut screen, "status", json!({}), None)["result"].get("seq").is_none());
    screen.press("H");
    assert!(!screen.render(170, 40).contains("in Seq"), "no hint for what isn't there");
}

#[tokio::test]
async fn it_opens_only_once_seq_answers() {
    let mut screen = running("seq-not-ready", vec![seq(State::Up)], false);
    screen.press("Alt+o");
    assert_eq!(screen.last_log(), "Seq is still starting - try again in a moment");
    let status = agent(&mut screen, "status", json!({}), None);
    assert_eq!(status["result"]["seq"], json!({ "url": "http://localhost:5381", "ready": false }));
    let key = screen.controller.apps[0].key.clone();
    let down = Ok(vec![seq(State::Down)]);
    screen.controller.handle(Event::ComposeServices { key, generation: 1, services: down });
    screen.press("Alt+o");
    assert!(screen.last_log().starts_with("✗ Seq isn't answering"), "{}", screen.last_log());
    screen.controller.states[0].status = Status::Stopped;
    screen.controller.handle(Event::ComposeConfig {
        key: screen.controller.apps[0].key.clone(),
        config: Ok(lazyrunner_core::run::compose::Config { ports: vec![5381], has_seq: true }),
    });
    screen.press("Alt+o");
    let name = screen.controller.apps[0].name.clone();
    assert_eq!(screen.last_log(), format!("Seq isn't running: start {name}, then open it"));
    assert!(opened().is_empty(), "never a page that fails");
}

#[tokio::test]
async fn from_a_column_it_shows_the_app_from_a_request_that_request_and_elsewhere_everything() {
    let mut screen = running("seq-open", vec![seq(State::Up)], true);
    screen.press("2 Alt+o");
    let page = opened();
    assert!(page[0].starts_with(&format!("{PAGE}?filter=SourceContext%20%3D%20%27")), "{page:?}");
    assert!(log(&screen).contains("Opening Seq (http://localhost:5381) on SourceContext = '"), "{}", log(&screen));

    served(&mut screen, "/api/bills/7", Some("0HN7:00000002"));
    served(&mut screen, "/it's?all=1", None);
    screen.press("H Alt+o");
    assert_eq!(opened(), [format!("{PAGE}?filter=RequestPath%20%3D%20%27%2Fit%27%27s%27")], "the newest");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))), "the view stays");
    screen.press("j Enter Alt+o");
    let by_id = format!("{PAGE}?filter=RequestId%20%3D%20%270HN7%3A00000002%27");
    assert_eq!(opened(), std::slice::from_ref(&by_id), "from its details too");
    assert!(screen.render(170, 40).contains("Alt+o in Seq"), "{}", screen.render(170, 40));
    screen.press(": o p e n Space s e q Enter");
    assert_eq!(opened(), [by_id], "and from the palette over it: {}", log(&screen));
    screen.frame();
    screen.press("Esc Tab Alt+o");
    assert_eq!(opened(), [PAGE], "an endpoint isn't a request");
    screen.press("Esc Esc T Alt+o");
    assert_eq!(opened(), [PAGE]);
    let status = agent(&mut screen, "status", json!({}), None);
    assert_eq!(status["result"]["seq"], json!({ "url": "http://localhost:5381", "ready": true }));
}

#[tokio::test]
async fn an_o_typed_with_alt_in_a_filter_is_text() {
    let mut screen = running("seq-typing", vec![seq(State::Up)], true);
    screen.press("H / Alt+o");
    assert!(opened().is_empty());
}

#[tokio::test]
async fn enter_on_seqs_own_box_opens_its_page_and_on_any_other_goes_to_its_column() {
    let mut screen = running("seq-map", vec![seq(State::Up)], true);
    screen.press("1 K");
    assert!(screen.render(170, 40).contains("Enter Seq's page"), "{}", screen.render(170, 40));
    screen.press("Enter");
    assert_eq!(opened(), [PAGE]);
    assert!(matches!(screen.ui.overlay, Some(Overlay::Stack { .. })), "the map stays");
    screen.controller.pretend_seq(0, 5381, false);
    screen.press("Enter");
    assert!(opened().is_empty() && screen.ui.overlay.is_none(), "its column says how it's doing");

    let redis = Service { name: "redis".into(), state: State::Up, ..Service::default() };
    let mut both = running("seq-map-both", vec![redis, seq(State::Up)], true);
    both.press("1 K");
    assert!(both.render(170, 40).contains("Enter its column"));
    both.press("Enter");
    assert!(opened().is_empty() && both.ui.overlay.is_none(), "the box is redis' too");
}

/// The shop with the Seq installed on this computer in its profile, as if its service ran.
fn installed(label: &str, ours: bool) -> Screen {
    let mut profile = json::read(&sample_profile()).unwrap();
    profile["services"] = json!(["seq:installed"]);
    let mut screen = of_profile(label, json!({}), &profile);
    let at = screen.controller.apps.len() - 1;
    let state = &mut screen.controller.states[at];
    (state.status, state.generation) = (Status::Running, 1);
    screen.controller.pretend_installed(5342, ours);
    screen
}

#[tokio::test]
async fn the_installed_seq_opens_from_its_column_the_map_and_w() {
    let mut screen = installed("seq-installed", true);
    let at = screen.controller.apps.len() - 1;
    screen.ui.focus = at;
    screen.press("w");
    assert_eq!(screen.last_log(), "Seq is still starting - try again in a moment");
    screen.controller.pretend_seq(at, 5342, true);
    let page = "http://localhost:5342/#/events";
    screen.press("w Alt+o");
    assert_eq!(opened(), [page, page]);
    assert_eq!(screen.last_log(), "Opening Seq (http://localhost:5342)");
    screen.press("K");
    let map = screen.render(170, 90);
    assert!(map.contains("its Windows service") && map.contains(":5342") && map.contains("Enter Seq's page"), "{map}");
    screen.press("Enter");
    assert_eq!(opened(), [page]);
    let status = agent(&mut screen, "status", json!({}), None);
    assert_eq!(status["result"]["seq"], json!({ "url": "http://localhost:5342", "ready": true }));
}

#[tokio::test]
async fn a_seq_that_ran_before_is_let_go_and_the_panel_says_so() {
    let mut screen = installed("seq-installed-theirs", false);
    let at = screen.controller.apps.len() - 1;
    screen.ui.focus = at;
    assert!(screen.render(170, 40).contains("let go"), "{}", screen.render(170, 40));
    screen.press("s");
    assert_eq!(screen.last_log(), "Let Seq go - running on outside lazyrunner.");
    screen.press("Alt+o");
    assert_eq!(screen.last_log(), "Seq isn't running: start Seq, then open it");
    screen.press("x e");
    assert!(screen.render(170, 60).contains("left alone when it runs already"), "{}", screen.render(170, 60));
}
