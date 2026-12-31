//! The scenes of a stack on its way up: its dev services and the apps that wait for them on the stack map, and a build
//! going on over the code map.

use lazyrunner_core::profile::services;
use lazyrunner_core::run::child::{Child, Spec};
use lazyrunner_core::run::compose::{Service, State};
use lazyrunner_core::run::controller::ToolJob;
use lazyrunner_core::run::{Event, Tag};

use super::work::{BUILT, orders_build};
use super::*;

/// The stack map (K) as the shop starts: its dev services in one box, PostgreSQL not answering yet, the APIs held until
/// it does and the frontends until the APIs are up.
pub fn waiting(demo: &mut Demo) {
    let index = demo.index("docs");
    demo.controller.apps[index] = dev_services(demo);
    let state = &mut demo.controller.states[index];
    state.output.clear();
    state.key = services::KEY.into();
    (state.up_generation, state.up_after, state.started_at) = (None, None, Some(demo.ui.now - SERVICES_AGE));
    (state.cpu, state.memory_mb) = (Some(4.0), Some(388.0));
    let service = |(name, image, state): &(&str, &str, State)| Service {
        name: (*name).into(),
        state: *state,
        detail: if *state == State::Up { "running (healthy)" } else { "running (starting)" }.into(),
        image: (*image).into(),
        ..Service::default()
    };
    let polled = Ok(DEV_SERVICES.iter().map(service).collect());
    demo.controller.handle(Event::ComposeServices { key: services::KEY.into(), generation: 1, services: polled });
    for (key, on) in WAITS {
        let index = demo.index(key);
        demo.controller.apps[index].wait_for = on.iter().map(|need| (*need).into()).collect();
        let state = &mut demo.controller.states[index];
        state.output.clear();
        (state.status, state.started_at, state.up_generation) = (Status::Stopped, None, None);
        (state.errors, state.warnings, state.cpu, state.memory_mb) = (0, 0, None, None);
        demo.controller.pretend_held(key, on);
    }
    demo.controller.db_label = Some("shop @ localhost".into());
    demo.controller.log.clear();
    for (text, hue) in WAITING_LOG {
        demo.log(text, hue);
    }
    demo.ui.focus = demo.index("orders");
    demo.press(KeyCode::Char('K'));
}

/// What `"services"` in the profile adds to the apps: one compose app.
fn dev_services(demo: &Demo) -> lazyrunner_core::profile::App {
    let folder = demo.temp.join("services");
    let app = json!({ "key": "worker", "name": "Worker", "type": "command", "run": "worker" });
    let names: Vec<&str> = DEV_SERVICES.iter().map(|(name, ..)| *name).collect();
    let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "watch": ["."],
        "detect": { "anyFile": ["Shop.sln"] }, "apps": [app], "services": names });
    write(folder.join("shop.json"), &profile.to_string());
    let dirs = ProfileDirs { user: folder.join("none"), bundled: folder.join("none"), only: None };
    let apps = import(&folder.join("shop.json"), &dirs).expect("the services' profile").apps;
    apps.into_iter().find(|app| app.key == services::KEY).expect("the services' app")
}

/// The code map while Orders builds (Alt+b): what's done, a box filling against its usual build time, one past it,
/// and the API still waiting for both.
pub fn building(demo: &mut Demo) {
    let mut run = orders_build(demo);
    for project in &mut run.projects {
        project.done_at = project.done_at.filter(|at| *at < BUILDING_FOR);
    }
    for ((name, ..), usual) in BUILT.iter().zip(USUAL) {
        for _ in 0..2 {
            demo.controller.durations.add(Kind::Project, &format!("orders/{name}"), name, usual, true);
        }
    }
    demo.controller.builds_began.insert("orders".into(), demo.ui.now - Duration::from_secs_f64(BUILDING_FOR));
    demo.controller.building = Some(build_job(demo, run.projects.iter().filter(|own| own.done_at.is_some()).count()));
    demo.controller.build_runs.insert("orders".into(), run);
    let orders = demo.index("orders");
    let state = &mut demo.controller.states[orders];
    (state.status, state.started_at, state.up_generation) = (Status::Stopped, None, None);
    demo.controller.log.clear();
    for (text, hue) in BUILDING_LOG {
        demo.log(text, hue);
    }
    demo.press_alt('b');
}

/// Orders' build as the panel has it, `done` of its projects built. Its process is one that ends at once.
fn build_job(demo: &Demo, done: usize) -> ToolJob {
    let spec = Spec { program: "git".into(), args: vec!["--version".into()], dir: demo.temp.join(""), env: Vec::new() };
    let (events, _) = tokio::sync::mpsc::unbounded_channel();
    let child = Child::spawn(&spec, Tag::Build { key: "orders".into(), job: 1 }, events, None).expect("git");
    ToolJob {
        key: "orders".into(),
        id: 1,
        child,
        started: demo.ui.now - Duration::from_secs_f64(BUILDING_FOR),
        lines: Vec::new(),
        done,
        total: BUILT.len(),
        warnings: 0,
        start_after: true,
        what: "dotnet build",
    }
}

/// How long the services have been starting.
const SERVICES_AGE: Duration = Duration::from_secs(6);
const DEV_SERVICES: [(&str, &str, State); 3] = [
    ("postgres", "postgres:18", State::Starting),
    ("redis", "redis:8", State::Up),
    ("seq", "datalust/seq:2026", State::Up),
];
/// Who waits for whom.
const WAITS: [(&str, &[&str]); 4] = [
    ("orders", &[services::KEY]),
    ("billing", &[services::KEY]),
    ("shop", &["orders", "billing"]),
    ("console", &["orders"]),
];
const WAITING_LOG: [(&str, Hue); 5] = [
    ("Starting Dev services", Hue::Cyan),
    ("Orders waits for Dev services", Hue::DarkGray),
    ("Billing waits for Dev services", Hue::DarkGray),
    ("Shop waits for Orders + Billing", Hue::DarkGray),
    ("Console waits for Orders", Hue::DarkGray),
];

/// How far Orders' build is, in seconds.
const BUILDING_FOR: f64 = 6.0;
/// How long each of its projects usually takes, in the same order.
const USUAL: [f64; 7] = [1.6, 2.9, 0.9, 1.4, 2.6, 0.8, 2.0];
const BUILDING_LOG: [(&str, Hue); 2] =
    [("Ready in 38s", Hue::Green), ("Restarting Orders (code changed: Checkout.cs)", Hue::Cyan)];
