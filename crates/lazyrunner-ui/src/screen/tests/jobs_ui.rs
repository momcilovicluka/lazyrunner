//! The background jobs (`Alt+j`, #120): the Recurring, Jobs and Servers tabs as they read, a failed job's exception
//! with the app's own frames bright, `t` and `r` refused without a dashboard to ask (and asked first with one), the
//! storages not read yet, the panel's chip opening the failed jobs, `get_view jobs` and the agents' actions needing a
//! yes. No SQL Server and no app is ever asked: the jobs are set as a read would have found them.

use std::sync::Arc;

use lazyrunner_core::run::jobs::{
    Counts, Failure, Found, Hosted, Job, Queue, Recurring, Server, Snapshot, State, Storage,
};
use lazyrunner_core::run::jobs_dashboard::Kind;
use lazyrunner_core::testing::TempDir;
use serde_json::json;

use super::super::Overlay;
use super::super::jobs::Tab;
use super::super::migrations::SavePointYes;
use super::super::mouse::Target;
use super::{Screen, Silent, agent, screen};

const WIDE: (u16, u16) = (150, 26);

fn recurring() -> Vec<Recurring> {
    vec![
        Recurring {
            id: "nightly-cleanup".into(),
            cron: "0 2 * * *".into(),
            next_in: Some(40_800),
            last_ago: Some(45_600),
            last_job: Some("41".into()),
            last_state: Some("Succeeded".into()),
            last_ms: Some(1_234),
            ..Recurring::default()
        },
        Recurring {
            id: "send-digest".into(),
            cron: "*/15 * * * *".into(),
            next_in: Some(300),
            last_ago: Some(600),
            last_job: Some("42".into()),
            last_state: Some("Failed".into()),
            ..Recurring::default()
        },
        Recurring { id: "quarterly-report".into(), cron: "0 6 1 1,4,7,10 *".into(), ..Recurring::default() },
    ]
}

fn job(id: &str, state: State, name: &str) -> Job {
    Job {
        id: id.into(),
        state,
        name: name.into(),
        recurring: None,
        since: None,
        due_in: None,
        exception: None,
        message: None,
        server: None,
        reason: None,
    }
}

fn jobs() -> Vec<Job> {
    vec![
        Job { since: Some(12), server: Some("web:1234:abc".into()), ..job("44", State::Processing, "Import.Run") },
        Job {
            since: Some(600),
            exception: Some("System.InvalidOperationException".into()),
            message: Some("The cart is empty".into()),
            recurring: Some("send-digest".into()),
            ..job("42", State::Failed, "Digest.Send")
        },
        Job { due_in: Some(60), ..job("43", State::Scheduled, "Mailer.Send") },
    ]
}

fn snapshot() -> Snapshot {
    Snapshot {
        recurring: recurring(),
        jobs: jobs(),
        queues: vec![
            Queue { name: "default".into(), enqueued: 3, fetched: 1 },
            Queue { name: "emails".into(), enqueued: 0, fetched: 0 },
        ],
        servers: vec![
            Server {
                id: "web:1234:abc".into(),
                workers: 20,
                queues: vec!["default".into(), "emails".into()],
                heartbeat_ago: Some(4),
            },
            Server { id: "old:99:def".into(), workers: 5, queues: vec!["default".into()], heartbeat_ago: Some(900) },
        ],
        counts: Counts { processing: 1, failed: 1, scheduled: 1, enqueued: 3 },
    }
}

/// A screen whose first app runs Hangfire on SQL Server - with a dashboard at `dashboard` - and whose jobs were just
/// read; no read is ever started (one is "under way"), and SQL answers nothing.
pub(super) fn with_jobs(label: &str, dashboard: Option<&str>) -> (Screen, TempDir) {
    let temp = TempDir::new(label);
    let mut screen = screen(label, json!({}));
    screen.controller.use_sql(Arc::new(Silent), Arc::new(Silent), temp.join("secrets.json"));
    let key = screen.controller.keys()[0].clone();
    let hosted = Hosted { key, storage: Storage::SqlServer, dashboard: dashboard.map(str::to_string) };
    let board = &mut screen.controller.jobs;
    board.hosted = Some(vec![hosted]);
    board.found = Some(Found { server: "localhost".into(), database: "ShopLocal".into(), snapshot: snapshot() });
    (board.read_at, board.reading) = (Some(screen.ui.now), true);
    (screen, temp)
}

fn view(screen: &Screen) -> Option<(Tab, Option<String>)> {
    match &screen.ui.overlay {
        Some(Overlay::Jobs(view)) => Some((view.tab, view.exception.clone())),
        _ => None,
    }
}

fn frame(screen: &mut Screen) -> String {
    screen.render(WIDE.0, WIDE.1)
}

fn row<'a>(frame: &'a str, text: &str) -> &'a str {
    frame.lines().find(|line| line.contains(text)).unwrap_or_default()
}

#[tokio::test]
async fn alt_j_shows_the_recurring_jobs_with_their_schedule_in_words_and_their_fuse() {
    let (mut screen, _temp) = with_jobs("jobs-recurring", Some("/hangfire"));
    screen.press("Alt+j");
    assert_eq!(view(&screen), Some((Tab::Recurring, None)));
    let frame = frame(&mut screen);
    let nightly = row(&frame, "nightly-cleanup");
    assert!(nightly.contains("daily at 02:00") && nightly.contains("0 2 * * *"), "{nightly}");
    assert!(nightly.contains("in 11h 20m") && nightly.contains("✓") && nightly.contains("1.2s"), "{nightly}");
    assert!(row(&frame, "send-digest").contains("every 15 min"), "{frame}");
    let quarterly = row(&frame, "quarterly-report");
    assert!(
        quarterly.contains("0 6 1 1,4,7,10 *") && quarterly.contains("never run"),
        "a cron without words: {quarterly}"
    );
    insta::assert_snapshot!("jobs_recurring", frame);
    screen.press("Alt+j");
    assert_eq!(view(&screen), None, "Alt+j again closes it");
}

#[tokio::test]
async fn tab_shows_the_jobs_with_the_failed_ones_exception_and_the_queues_then_the_servers() {
    let (mut screen, _temp) = with_jobs("jobs-tabs", Some("/hangfire"));
    screen.press("Alt+j Tab");
    let frame = frame(&mut screen);
    assert!(row(&frame, "#44").contains("running 12s") && row(&frame, "#44").contains("on web:1234:abc"), "{frame}");
    let failed = row(&frame, "#42");
    assert!(
        failed.contains("InvalidOperationException: The cart is empty") && failed.contains("10m00s ago"),
        "{failed}"
    );
    assert!(row(&frame, "#43").contains("enqueued in 1m"), "{frame}");
    assert!(row(&frame, "default").contains("3 enqueued"), "{frame}");
    insta::assert_snapshot!("jobs_jobs", frame);
    screen.press("Tab");
    let frame = self::frame(&mut screen);
    assert!(
        row(&frame, "web:1234:abc").contains("20 workers") && row(&frame, "web:1234:abc").contains("heartbeat 4s ago")
    );
    assert!(row(&frame, "old:99:def").contains("dead · last heartbeat 15m00s ago"), "{frame}");
    insta::assert_snapshot!("jobs_servers", frame);
    screen.press("Tab");
    assert_eq!(view(&screen).map(|(tab, _)| tab), Some(Tab::Recurring), "round again");
}

#[tokio::test]
async fn enter_on_a_failed_job_shows_its_exception_with_the_apps_own_frames_bright() {
    let (mut screen, _temp) = with_jobs("jobs-exception", Some("/hangfire"));
    screen.press("Alt+j Tab j");
    let failure = Failure {
        exception: "System.InvalidOperationException".into(),
        message: "The cart is empty".into(),
        details: "System.InvalidOperationException: The cart is empty\r\n   at Shop.Jobs.Digest.Send() in \
                  C:\\src\\Shop\\Jobs\\Digest.cs:line 42\r\n   at System.Threading.Tasks.Task.Run()"
            .into(),
        failed_at: None,
    };
    screen.controller.jobs.failures.insert("42".into(), Some(Ok(failure)));
    screen.press("Enter");
    assert_eq!(view(&screen), Some((Tab::Jobs, Some("42".to_string()))));
    let frame = frame(&mut screen);
    assert!(frame.contains("#42 Digest.Send · failed") && frame.contains("Digest.cs:line 42"), "{frame}");
    insta::assert_snapshot!("jobs_exception", frame);
    let (buffer, _) = screen.cells();
    let color_of = |text: &str| {
        let lines: Vec<String> = (0..buffer.area.height)
            .map(|y| (0..buffer.area.width).map(|x| buffer[(x, y)].symbol().to_string()).collect())
            .collect();
        let (y, line) = lines.iter().enumerate().find(|(_, line)| line.contains(text))?;
        let x = line.chars().position(|_| true).and_then(|_| line.find(text).map(|at| line[..at].chars().count()))?;
        Some(buffer[(x as u16, y as u16)].fg)
    };
    assert_ne!(color_of("at Shop.Jobs"), color_of("at System.Threading"), "the app's frame stands out");
    screen.press("Esc");
    assert_eq!(view(&screen), Some((Tab::Jobs, None)), "Esc leaves the exception first");
}

#[tokio::test]
async fn t_and_r_are_refused_without_a_dashboard_and_asked_first_with_one() {
    let (mut screen, _temp) = with_jobs("jobs-no-dashboard", None);
    screen.press("Alt+j t");
    let frame = frame(&mut screen);
    assert!(frame.contains("this app hosts no Hangfire dashboard"), "{frame}");
    insta::assert_snapshot!("jobs_no_dashboard", frame);
    screen.press("Tab j r");
    assert!(self::frame(&mut screen).contains("this app hosts no Hangfire dashboard"));
    assert!(matches!(screen.ui.overlay, Some(Overlay::Jobs(_))), "nothing asked");
    let (mut stopped, _temp) = with_jobs("jobs-stopped", Some("/hangfire"));
    stopped.press("Alt+j t");
    assert!(self::frame(&mut stopped).contains("isn't running - start it to reach its Hangfire dashboard"));
}

#[tokio::test]
async fn the_yes_sends_the_trigger_to_the_dashboard_and_a_sign_in_it_wants_is_said_plainly() {
    let (mut screen, _temp) = with_jobs("jobs-trigger", Some("/hangfire"));
    screen.running();
    screen.controller.jobs_dashboard = |command| {
        assert_eq!(
            (command.kind, command.id.as_str(), command.path.as_str()),
            (Kind::Trigger, "nightly-cleanup", "/hangfire")
        );
        Err("the dashboard refused it (401) - it wants a sign-in or a role lazyrunner can't give".into())
    };
    screen.press("Alt+j t");
    match &screen.ui.overlay {
        Some(Overlay::Confirm(confirm)) => {
            assert_eq!(confirm.save_point, Some(SavePointYes::Jobs(Kind::Trigger, "nightly-cleanup".into())));
            assert!(confirm.lines[1].contains("never writes Hangfire's tables"), "{:?}", confirm.lines);
        }
        other => panic!("asked first, not {:?}", other.as_ref().map(Overlay::kind)),
    }
    screen.press("y");
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let event = tokio::time::timeout_at(deadline, screen.events.recv()).await.unwrap().unwrap();
        let sent = matches!(event, lazyrunner_core::run::Event::JobsSent { .. });
        screen.controller.handle(event);
        if sent {
            break;
        }
    }
    super::super::jobs::tick(&mut screen.ui, &mut screen.controller);
    let frame = frame(&mut screen);
    assert!(view(&screen).is_some(), "back on the jobs after the yes");
    assert!(frame.contains("(401) - it wants a sign-in"), "{frame}");
}

#[tokio::test]
async fn an_app_on_another_storage_or_quartz_is_said_to_be_unsupported() {
    let mut screen = screen("jobs-unsupported", json!({}));
    let keys = screen.controller.keys();
    screen.controller.jobs.hosted = Some(vec![
        Hosted {
            key: keys[0].clone(),
            storage: Storage::Other("Hangfire.Redis.StackExchange".into()),
            dashboard: None,
        },
        Hosted { key: keys[1].clone(), storage: Storage::Quartz, dashboard: None },
    ]);
    screen.press("Alt+j");
    let frame = frame(&mut screen);
    assert!(frame.contains("Hangfire.Redis.StackExchange - not supported yet"), "{frame}");
    assert!(frame.contains("on Quartz.NET - not supported yet"), "{frame}");
    insta::assert_snapshot!("jobs_unsupported", frame);
}

#[tokio::test]
async fn failures_elsewhere_show_a_chip_whose_click_opens_the_failed_jobs() {
    let (mut screen, _temp) = with_jobs("jobs-chip", Some("/hangfire"));
    screen.controller.jobs.unseen_failures = 2;
    assert!(frame(&mut screen).contains("jobs 2 failed"), "{}", frame(&mut screen));
    screen.click(Target::Jobs);
    assert_eq!(view(&screen).map(|(tab, _)| tab), Some(Tab::Jobs));
    assert_eq!(screen.controller.jobs.unseen_failures, 0, "seen once open");
    assert!(!frame(&mut screen).contains("jobs 2 failed"), "the chip goes");
}

#[tokio::test]
async fn reduced_motion_draws_the_same_frame_twice() {
    let (mut screen, _temp) = with_jobs("jobs-reduced", Some("/hangfire"));
    screen.ui.motion.enabled = true;
    screen.ui.reduced_motion = true;
    screen.press("Alt+j");
    frame(&mut screen);
    screen.ui.now += std::time::Duration::from_secs(1);
    let first = frame(&mut screen);
    screen.ui.now += std::time::Duration::from_millis(250);
    assert_eq!(first, frame(&mut screen), "nothing moves");
}

#[tokio::test]
async fn get_view_jobs_gives_the_recurring_the_jobs_and_the_servers() {
    let (mut screen, _temp) = with_jobs("jobs-agent", Some("/hangfire"));
    let answer = agent(&mut screen, "jobs", json!({}), None);
    let result = &answer["result"];
    assert_eq!(result["recurring"][0]["schedule"], "daily at 02:00", "{answer}");
    assert_eq!(result["jobs"][1]["state"], "failed");
    assert_eq!(result["jobs"][1]["exception"], "System.InvalidOperationException");
    assert_eq!(result["servers"][1]["dead"], true);
    assert_eq!(result["apps"][0]["dashboard"], "/hangfire");
    assert_eq!(result["database"], "ShopLocal @ localhost");
}

#[tokio::test]
async fn the_agents_trigger_and_requeue_need_an_id_and_a_yes() {
    let (mut screen, _temp) = with_jobs("jobs-agent-actions", None);
    let listed = agent(&mut screen, "actions", json!({}), None);
    let ids: Vec<String> = listed["result"]["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|action| action["id"].as_str().map(str::to_string))
        .collect();
    assert!(ids.contains(&"jobs-trigger".to_string()) && ids.contains(&"jobs-requeue".to_string()), "{listed}");
    let run = |screen: &mut Screen, args| agent(screen, "run_action", args, None);
    let missing = run(&mut screen, json!({"key": "jobs-trigger"}));
    assert!(missing["error"].to_string().contains("which job"), "{missing}");
    let unknown = run(&mut screen, json!({"key": "jobs-requeue", "id": "44"}));
    assert!(unknown["error"].to_string().contains("no failed job '44'"), "{unknown}");
    let asked = run(&mut screen, json!({"key": "jobs-trigger", "id": "nightly-cleanup"}));
    assert!(asked.to_string().contains("needs_confirm"), "{asked}");
    let refused = run(&mut screen, json!({"key": "jobs-trigger", "id": "nightly-cleanup", "confirm": true}));
    assert!(refused.to_string().contains("this app hosts no Hangfire dashboard"), "{refused}");
}

#[tokio::test]
async fn a_triggers_pulse_travels_a_drawn_path_to_the_apps_column_title() {
    let (mut screen, _temp) = with_jobs("jobs-pulse", Some("/hangfire"));
    screen.ui.motion.enabled = true;
    screen.press("Alt+j");
    frame(&mut screen);
    screen.ui.now += std::time::Duration::from_secs(1);
    let still = frame(&mut screen);
    super::super::jobs_motion::triggered(&mut screen.ui, "nightly-cleanup");
    screen.ui.now += std::time::Duration::from_millis(200);
    let pulsing = frame(&mut screen);
    assert!(!still.contains('╭') && pulsing.contains('╭') && pulsing.contains('╯'), "{pulsing}");
    assert!(pulsing.contains('•'), "its dot on the way: {pulsing}");
    screen.ui.now += std::time::Duration::from_secs(1);
    assert!(!frame(&mut screen).contains('╭'), "gone once it arrived");
}

#[tokio::test]
async fn a_new_failure_drops_into_its_row_once_the_drop_is_over() {
    let (mut screen, _temp) = with_jobs("jobs-drop", Some("/hangfire"));
    screen.ui.motion.enabled = true;
    screen.press("Alt+j Tab");
    frame(&mut screen);
    screen.ui.now += std::time::Duration::from_secs(1);
    super::super::jobs::tick(&mut screen.ui, &mut screen.controller);
    let failed = Job {
        since: Some(1),
        exception: Some("System.TimeoutException".into()),
        ..job("45", State::Failed, "Sync.Run")
    };
    let board = &mut screen.controller.jobs;
    let found = board.found.as_mut().unwrap();
    found.snapshot.jobs.insert(1, failed);
    found.snapshot.counts.failed = 2;
    board.read_at = Some(screen.ui.now + std::time::Duration::from_secs(1));
    screen.ui.now += std::time::Duration::from_secs(1);
    super::super::jobs::tick(&mut screen.ui, &mut screen.controller);
    screen.ui.now += std::time::Duration::from_millis(30);
    let dropping = frame(&mut screen);
    assert!(!dropping.contains("#45"), "still dropping: {dropping}");
    assert!(dropping.contains("Jobs 1"), "the count only starts to roll: {dropping}");
    screen.ui.now += std::time::Duration::from_secs(1);
    let landed = frame(&mut screen);
    assert!(landed.contains("#45") && landed.contains("Jobs 2"), "{landed}");
}
