//! The log receiver's side of the controller (`"logs": "lazyrunner"`): a .NET app that references Serilog.Sinks.Seq
//! starts with its Seq settings pointing at lazyrunner, and any app with OpenTelemetry's OTLP exporter with where its
//! logs go, unless its own args or env say so. The events it sends are kept and shown in its column - but for those its
//! console printed already, and a request's own log, which makes it a request in the requests view instead.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;

use super::{Controller, watch};
use crate::run::Event;
use crate::run::event_requests::{self, Pending};
use crate::run::log_events::{Events, LogEvent};
use crate::run::log_reach::{self, Reach};
use crate::run::tools::ServerCommand;
use crate::run::{otlp, otlp_logs, seq};

/// The newest lines of an app's column a Seq event's message is looked for in, as its console printed it.
const CONSOLE_LOOKBACK: usize = 200;
/// OpenTelemetry's exporters send what an app logged in batches, up to 5 s after it printed it: how far back an
/// exported event is looked for, and in how many lines at most.
const EXPORT_LOOKBACK: Duration = Duration::from_secs(15);
const EXPORT_LINES: usize = 2_000;
/// The events whose lines are remembered as theirs, per app.
const REMEMBERED: usize = EXPORT_LINES;

/// The receiver: its port (none while the profile leaves it off, or when no port could be had), the events
/// received, the lines of each app's column the events printed (first and last number, the newest last), and the
/// events kept for the requests they were logged in.
#[derive(Debug, Default)]
pub struct Receiver {
    pub port: Option<u16>,
    pub events: Events,
    printed: HashMap<String, VecDeque<(u64, u64)>>,
    /// The apps that send to Seq: what they export too is the same again.
    by_seq: HashSet<String>,
    /// The line of each app's console its newest exported event was found on.
    matched: HashMap<String, u64>,
    pending: Pending,
}

impl Receiver {
    /// Listening on a local port when the profile asks for it; off, and no port taken, when it doesn't.
    pub fn start(on: bool, events: UnboundedSender<Event>) -> Self {
        Self { port: on.then(|| seq::listen(events)).flatten(), ..Self::default() }
    }

    fn printed_by_events(&self, key: &str, number: u64) -> bool {
        self.printed.get(key).is_some_and(|lines| {
            let after = lines.partition_point(|(first, _)| *first <= number);
            after.checked_sub(1).is_some_and(|at| number <= lines[at].1)
        })
    }

    fn remember(&mut self, key: &str, first: u64, last: u64) {
        let lines = self.printed.entry(key.to_string()).or_default();
        lines.push_back((first, last));
        if lines.len() > REMEMBERED {
            lines.pop_front();
        }
    }
}

/// Finds the line of an app's column where its console printed an event's message, if it did.
type Printed = fn(&mut Controller, usize, &LogEvent) -> Option<u64>;

impl Controller {
    /// With `"logs": "lazyrunner"`, an app that can send its structured logs starts sending them to lazyrunner, under
    /// its own path: as to a Seq, or its OpenTelemetry logs alone - unless what it starts with already says where they
    /// go: then that stays its choice.
    pub(super) fn with_logs(&self, key: &str, mut command: ServerCommand) -> ServerCommand {
        let Some(port) = self.logs.port else { return command };
        let Some(app) = self.app(key) else { return command };
        let url = format!("http://127.0.0.1:{port}/{key}");
        let set = match log_reach::reach_started(&self.root, app, &command) {
            Some(Reach::Sends) => [(seq::SERVER_URL, url), (seq::API_KEY, seq::API_KEY_VALUE.to_string())],
            Some(Reach::Exports) => [
                (log_reach::LOGS_ENDPOINT, format!("{url}{}", otlp_logs::LOGS)),
                (log_reach::LOGS_PROTOCOL, otlp::PROTOBUF.to_string()),
            ],
            _ => return command,
        };
        command.spec.env.extend(set.map(|(name, value)| (OsString::from(name), value.into())));
        command
    }

    /// Events the apps sent to Seq.
    pub(super) fn log_events_arrived(&mut self, events: Vec<LogEvent>) {
        for event in events {
            if !self.logs.by_seq.contains(&event.app) {
                self.logs.by_seq.insert(event.app.clone());
            }
            self.log_event_arrived(event, Self::on_console);
        }
    }

    /// Events the apps exported with OpenTelemetry, but those of an app that sends to Seq as well.
    pub(super) fn otlp_logs_arrived(&mut self, events: Vec<LogEvent>) {
        for event in events {
            if !self.logs.by_seq.contains(&event.app) {
                self.log_event_arrived(event, Self::on_console_before);
            }
        }
    }

    /// An event is kept, and shown in its app's column unless `printed` finds its console printed it already; one that
    /// says a request finished is that request, with the events logged in it.
    fn log_event_arrived(&mut self, event: LogEvent, printed: Printed) {
        let Some(index) = self.index(&event.app) else { return };
        let counts = self.apps[index].traits().counts_requests;
        let lines = self.show_event(index, &event, counts && event_requests::is_request_log(&event), printed);
        if counts && let Some(request) = self.logs.pending.read(&event, lines) {
            self.event_request(index, request, &event);
        }
        self.logs.events.add(event);
    }

    /// Shows an event in its app's column, unless its console printed it already or it's a request's own log without
    /// an exception (that goes to the log file only, as its console line would): the numbers of the lines it's on.
    fn show_event(&mut self, index: usize, event: &LogEvent, request_log: bool, printed: Printed) -> Vec<u64> {
        let lines = event.lines();
        if request_log && event.exception.is_none() {
            self.states[index].log_event(&lines);
            return Vec::new();
        }
        let total = self.states[index].output.total();
        if let Some(number) = printed(self, index, event) {
            let last = (number + lines.len() as u64).saturating_sub(1).min(total);
            return (number..=last).collect();
        }
        self.states[index].add_event(&lines, (self.now)());
        let last = self.states[index].output.total();
        self.logs.remember(&event.app, total + 1, last);
        (total + 1..=last).collect()
    }

    /// A request an app's events say it served (but lazyrunner's own probe of it), with the requests its console said.
    fn event_request(&mut self, index: usize, request: crate::run::requests::Finished, event: &LogEvent) {
        if request.path == watch::probe_path(&self.apps[index]) {
            return;
        }
        let at = event.at.to_zoned_datetime(jiff::tz::TimeZone::system());
        if self.requests.merge(&event.app, request, at) {
            self.states[index].requests += 1;
        }
    }

    /// The newest of the app's newest lines where its console printed the event's message (an app that logs to the
    /// console and to Seq both): its number.
    fn on_console(&mut self, index: usize, event: &LogEvent) -> Option<u64> {
        let message = event.first_line();
        if message.is_empty() {
            return None;
        }
        let output = &self.states[index].output;
        let total = output.total();
        let numbers = (0..).map(|back| total.saturating_sub(back));
        output
            .newest_first(0)
            .take(CONSOLE_LOOKBACK)
            .zip(numbers)
            .find(|(line, number)| !self.logs.printed_by_events(&event.app, *number) && line.text.contains(message))
            .map(|(_, number)| number)
    }

    /// As [`Self::on_console`], for an event exported a while after its app printed it: events come in the order they
    /// were logged in, so the first such line after the event before's, else the newest.
    fn on_console_before(&mut self, index: usize, event: &LogEvent) -> Option<u64> {
        let message = event.first_line();
        if message.is_empty() {
            return None;
        }
        let output = &self.states[index].output;
        let (total, now) = (output.total(), (self.now)());
        let last = self.logs.matched.get(&event.app).copied().unwrap_or(0);
        let recent = output.newest_first(0).take(EXPORT_LINES).enumerate();
        let recent = recent.take_while(|(back, line)| {
            *back < CONSOLE_LOOKBACK || now.saturating_duration_since(line.born) <= EXPORT_LOOKBACK
        });
        let mut found = None;
        for (back, line) in recent {
            let number = total - back as u64;
            if number <= last && found.is_some() {
                break;
            }
            if line.text.contains(message) && !self.logs.printed_by_events(&event.app, number) {
                found = Some(number);
                if number <= last {
                    break;
                }
            }
        }
        if let Some(number) = found {
            self.logs.matched.insert(event.app.clone(), number);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tokio::sync::mpsc;

    use super::*;
    use crate::paths::Paths;
    use crate::profile::{ProfileDirs, import};
    use crate::run::requests::Source;
    use crate::testing::TempDir;

    const SINK: &str = r#"<Project Sdk="Microsoft.NET.Sdk.Web"><ItemGroup><PackageReference Include="Serilog.Sinks.Seq" Version="8.0.0" /></ItemGroup></Project>"#;

    /// A controller for two .NET apps that reference the Seq sink: web, whose args turn Seq off, and admin, which
    /// leaves it be - with `"logs"` as `logs` says (absent when `None`).
    fn controller(temp: &TempDir, logs: Option<&str>) -> Controller {
        let repo = temp.join("repo");
        crate::testing::write(repo.join("Shop.sln"), "");
        crate::testing::write(repo.join("src/Web/Web.csproj"), SINK);
        crate::testing::write(repo.join("src/Admin/Admin.csproj"), SINK);
        let mut profile = json!({
            "schemaVersion": 1, "id": "shop", "name": "Shop", "detect": { "anyFile": ["Shop.sln"] }, "watch": ["src"],
            "apps": [
                { "key": "web", "name": "Web", "type": "dotnet", "project": "src/Web/Web.csproj", "launchProfile": "Web", "args": ["--Seq:ApiKey="] },
                { "key": "admin", "name": "Admin", "type": "dotnet", "project": "src/Admin/Admin.csproj", "launchProfile": "Admin" },
            ]
        });
        if let Some(logs) = logs {
            profile["logs"] = json!(logs);
        }
        let file = temp.join("profile.json");
        crate::config::write(&file, &profile).unwrap();
        let profiles =
            ProfileDirs { user: temp.join("profiles"), bundled: temp.join("bundled"), only: Some(file.clone()) };
        let paths = Paths { config_file: temp.join("config.json"), state_dir: temp.join("state"), profiles };
        crate::config::write(&paths.config_file, &json!({})).unwrap();
        let project = import(&file, &paths.profiles).unwrap();
        let (events, _) = mpsc::unbounded_channel();
        Controller::new(super::super::Setup { project, root: repo, paths, events, guard: None }).unwrap()
    }

    /// App `key`'s command with its folder from the repo root, to compare two checkouts' commands.
    fn started(controller: &Controller, key: &str) -> ServerCommand {
        let mut command = controller.server_command(key).unwrap();
        command.spec.dir = command.spec.dir.strip_prefix(&controller.root).unwrap().to_path_buf();
        command
    }

    fn seq_env(command: &ServerCommand) -> Vec<(String, String)> {
        let lossy = |text: &OsString| text.to_string_lossy().into_owned();
        let env = command.spec.env.iter().map(|(name, value)| (lossy(name), lossy(value)));
        env.filter(|(name, _)| name.to_lowercase().starts_with("seq__")).collect()
    }

    #[tokio::test]
    async fn without_logs_the_apps_start_exactly_as_before_and_nothing_listens() {
        let temp = TempDir::new("logs-off");
        let off = controller(&temp, None);
        assert_eq!(off.logs.port, None, "no port taken");
        let web = off.server_command("web").unwrap();
        let expected: Vec<OsString> = [
            "run",
            "--no-build",
            "--launch-profile",
            "Web",
            "--",
            crate::run::requests::LOG_REQUESTS,
            crate::run::requests::LOG_SCOPES,
            crate::run::calls::LOG_CALLS,
            "--Seq:ApiKey=",
        ]
        .map(OsString::from)
        .to_vec();
        assert_eq!(web.spec.args, expected);
        assert_eq!(web.label, "dotnet run --launch-profile Web -- --Seq:ApiKey=");
        let admin = off.server_command("admin").unwrap();
        let mut expected_admin = expected[..expected.len() - 1].to_vec();
        expected_admin[3] = "Admin".into();
        assert_eq!(admin.spec.args, expected_admin);
        assert!(web.spec.env.is_empty() && admin.spec.env.is_empty(), "{:?} {:?}", web.spec.env, admin.spec.env);
    }

    #[tokio::test]
    async fn with_logs_an_app_that_leaves_seq_be_sends_to_lazyrunner_and_one_whose_args_set_it_keeps_them() {
        let (temp_off, temp_on) = (TempDir::new("logs-before"), TempDir::new("logs-on"));
        let (off, on) = (controller(&temp_off, None), controller(&temp_on, Some("lazyrunner")));
        let port = on.logs.port.expect("listening");
        assert_eq!(started(&on, "web"), started(&off, "web"), "web keeps its own key");
        let (before, mut after) = (started(&off, "admin"), started(&on, "admin"));
        assert_eq!(
            seq_env(&after),
            [
                (seq::SERVER_URL.to_string(), format!("http://127.0.0.1:{port}/admin")),
                (seq::API_KEY.to_string(), seq::API_KEY_VALUE.to_string())
            ]
        );
        after.spec.env.retain(|(name, _)| !name.to_string_lossy().starts_with("Seq__"));
        assert_eq!(after, before, "only the two variables are added");
        let notes = |controller: &Controller| {
            let problems = crate::profiletools::checkout_problems(&controller.project, &controller.root);
            let notes = problems.into_iter().filter(|problem| problem.level == crate::profiletools::Severity::Info);
            notes.map(|problem| format!("{}: {}", problem.at, problem.message)).collect::<Vec<_>>()
        };
        assert_eq!(
            notes(&on),
            [
                "apps[0] (web): web keeps Seq off (--Seq:ApiKey=); once that's removed its structured logs reach lazyrunner and its requests come from them"
            ]
        );
        assert!(notes(&off).is_empty(), "nothing said while off");
        let row = |controller: &Controller| {
            let checks = crate::run::checks::checks(controller);
            let check = checks.into_iter().find(|check| check.name == crate::run::checks::LOGS_CHECK)?;
            Some((check.run)(&mut |_: &str| {}))
        };
        let (status, said) = row(&on).expect("a Logs row while on");
        assert_eq!(status, crate::run::checks::Status::Ok);
        assert!(said.starts_with(&format!("receiving from admin on port {port} · web keeps Seq off")), "{said}");
        assert!(row(&off).is_none(), "no row while off");
    }

    #[tokio::test]
    async fn an_apps_events_show_in_its_column_once_and_are_kept_and_counted() {
        let temp = TempDir::new("logs-events");
        let mut on = controller(&temp, Some("lazyrunner"));
        let batch = concat!(
            r#"{"@t":"2026-12-15T09:30:01Z","@mt":"Polling {Queue}","Queue":"orders"}"#,
            "\n",
            r#"{"@t":"2026-12-15T09:30:02Z","@mt":"Polling {Queue}","Queue":"orders"}"#,
            "\n",
            r#"{"@t":"2026-12-15T09:30:03Z","@mt":"Boom","@l":"Error","@x":"System.Exception: boom\n   at A.B()"}"#,
            "\n",
            r#"{"@t":"2026-12-15T09:30:04Z","@mt":"Printed twice"}"#,
            "\n",
        );
        let generation = on.states[1].generation;
        let tag = crate::run::Tag::App { key: "admin".into(), generation };
        on.handle(Event::Output { tag, line: "[09:30:04 INF] Printed twice".into() });
        on.handle(Event::LogEvents(crate::run::log_events::parse(batch, "admin", 100)));
        on.handle(Event::LogEvents(crate::run::log_events::parse(batch, "nobody", 100)));
        let shown: Vec<String> = on.states[1].output.newest_first(0).map(|line| line.text.clone()).collect();
        let polled = shown.iter().filter(|text| text.ends_with(" INF] Polling orders")).count();
        assert_eq!(polled, 2, "the same message twice is two events: {shown:?}");
        assert_eq!(shown.iter().filter(|text| text.contains("Printed twice")).count(), 1, "{shown:?}");
        assert_eq!((shown[0].as_str(), shown[1].as_str()), ("   at A.B()", "System.Exception: boom"));
        assert_eq!(on.states[1].errors, 1);
        assert_eq!((on.logs.events.received("admin"), on.logs.events.received("nobody")), (4, 0));
        assert_eq!(on.logs.events.kept("admin").count(), 4);
    }

    /// What an app logging to its console and to Seq both sends for two requests, `NOW` its time: the first printed on
    /// the console too, the second only sent - each with a line logged in it and Serilog's request log.
    const BOTH_WAYS: &str = concat!(
        r#"{"@t":"NOW","@mt":"Loading {Order}","Order":42,"SourceContext":"Shop.Orders","RequestId":"0HN1:00000001","@tr":"aaaa"}"#,
        "\n",
        r#"{"@t":"NOW","@mt":"HTTP {RequestMethod} {RequestPath} responded {StatusCode} in {Elapsed:0.0000} ms","@r":["12.3456"],"RequestMethod":"GET","RequestPath":"/api/orders/42","StatusCode":200,"Elapsed":12.345612,"SourceContext":"Serilog.AspNetCore.RequestLoggingMiddleware","RequestId":"0HN1:00000001","ConnectionId":"0HN1","@tr":"aaaa"}"#,
        "\n",
        r#"{"@t":"NOW","@mt":"Saving {Order}","Order":7,"SourceContext":"Shop.Orders","RequestId":"0HN1:00000002","@tr":"bbbb"}"#,
        "\n",
        r#"{"@t":"NOW","@mt":"HTTP {RequestMethod} {RequestPath} responded {StatusCode} in {Elapsed:0.0000} ms","@r":["30.0000"],"RequestMethod":"POST","RequestPath":"/api/orders","StatusCode":201,"Elapsed":30.0,"SourceContext":"Serilog.AspNetCore.RequestLoggingMiddleware","RequestId":"0HN1:00000002","ConnectionId":"0HN1","@tr":"bbbb"}"#,
        "\n",
    );

    #[tokio::test]
    async fn a_request_seen_on_the_console_and_as_an_event_shows_once_from_its_events() {
        let temp = TempDir::new("logs-requests");
        let mut on = controller(&temp, Some("lazyrunner"));
        let generation = on.states[1].generation;
        let console = |line: &str| Event::Output {
            tag: crate::run::Tag::App { key: "admin".into(), generation },
            line: line.into(),
        };
        on.handle(console("[09:30:01 INF] Loading 42"));
        on.handle(console("[09:30:01 INF] HTTP GET /api/orders/42 responded 200 in 12.3456 ms"));
        assert_eq!(on.requests.items.len(), 1);
        assert_eq!(on.requests.items[0].source, Source::Console);
        let batch = BOTH_WAYS.replace("NOW", &jiff::Timestamp::now().to_string());
        on.handle(Event::LogEvents(crate::run::log_events::parse(&batch, "admin", 100)));
        let seen: Vec<(u64, &str, &str, Source)> = on
            .requests
            .items
            .iter()
            .map(|request| (request.seq, request.method.as_str(), request.path.as_str(), request.source))
            .collect();
        assert_eq!(
            seen,
            [(1, "GET", "/api/orders/42", Source::Events), (2, "POST", "/api/orders", Source::Events)],
            "the first once, its events' version"
        );
        assert_eq!(on.requests.items[0].ms, Some(12.345612));
        assert_eq!(on.states[1].requests, 2, "each counted once");
        let shown: Vec<String> = on.states[1].output.newest_first(0).map(|line| line.text.clone()).collect();
        assert!(!shown.iter().any(|text| text.contains("responded")), "requests stay out of the column: {shown:?}");
        assert_eq!(shown.iter().filter(|text| text.contains("Loading 42")).count(), 1, "{shown:?}");
        let (loading, saving) = (on.states[1].output.total() - 1, on.states[1].output.total());
        assert_eq!(on.requests.items[0].exact, Some(vec![loading]), "the console's line, by its event");
        assert_eq!(on.requests.items[1].exact, Some(vec![saving]));
    }

    /// Two apps with OpenTelemetry's exporter: a .NET one and a Python one.
    fn exporting(temp: &TempDir) -> Controller {
        let mut on = controller(temp, Some("lazyrunner"));
        let exporter = SINK.replace("Serilog.Sinks.Seq", "OpenTelemetry.Exporter.OpenTelemetryProtocol");
        crate::testing::write(on.root.join("src/Admin/Admin.csproj"), &exporter);
        crate::testing::write(on.root.join("mail/requirements.txt"), "opentelemetry-exporter-otlp-proto-http\n");
        let file = temp.join("mail.json");
        let mail = json!({ "key": "mail", "name": "Mail", "type": "python", "cwd": "mail", "run": "python mail.py" });
        let profile = json!({ "schemaVersion": 1, "id": "mail", "name": "Mail", "detect": { "anyFile": ["Shop.sln"] },
                              "watch": ["mail"], "apps": [mail] });
        crate::config::write(&file, &profile).unwrap();
        let dirs = ProfileDirs { user: temp.join("none"), bundled: temp.join("none"), only: None };
        on.apps[0] = import(&file, &dirs).unwrap().apps.remove(0);
        on
    }

    fn otel_env(command: &ServerCommand) -> Vec<(String, String)> {
        let lossy = |text: &OsString| text.to_string_lossy().into_owned();
        let env = command.spec.env.iter().map(|(name, value)| (lossy(name), lossy(value)));
        env.filter(|(name, _)| name.starts_with("OTEL_")).collect()
    }

    #[tokio::test]
    async fn an_app_with_opentelemetrys_exporter_sends_its_logs_alone_here_whatever_its_language() {
        let temp = TempDir::new("logs-exported");
        let mut on = exporting(&temp);
        let port = on.logs.port.unwrap();
        let expected = |key: &str| {
            [
                (log_reach::LOGS_ENDPOINT.to_string(), format!("http://127.0.0.1:{port}/{key}/v1/logs")),
                (log_reach::LOGS_PROTOCOL.to_string(), "http/protobuf".to_string()),
            ]
        };
        for key in ["admin", "mail"] {
            let command = on.server_command(key).unwrap();
            let sent = otel_env(&command);
            assert!(expected(key).iter().all(|pair| sent.contains(pair)), "{key}: {sent:?}");
            assert!(seq_env(&command).is_empty());
        }
        let said = |on: &Controller| {
            let checks = crate::run::checks::checks(on);
            let row = checks.into_iter().find(|check| check.name == crate::run::checks::LOGS_CHECK).unwrap();
            (row.run)(&mut |_: &str| {}).1
        };
        let one = said(&on);
        assert!(
            one.starts_with(&format!("receiving from mail on port {port} · admin exports its logs, spans")),
            "{one}"
        );
        crate::testing::write(on.root.join("src/Admin/Program.cs"), "services.UseOtlpExporter();");
        assert_eq!(said(&on), format!("receiving from mail, admin on port {port}"));
        on.apps[0].env = vec![(otlp::ENDPOINT.into(), "http://collector:4318".into())];
        let own = otel_env(&on.server_command("mail").unwrap());
        assert_eq!(own, [(otlp::ENDPOINT.to_string(), "http://collector:4318".to_string())], "its own choice");
        on.logs.port = None;
        assert!(!otel_env(&on.server_command("admin").unwrap()).iter().any(|(name, _)| name.contains("LOGS")));
    }

    fn exported(message: &str) -> LogEvent {
        let mut event = crate::run::log_events::parse(r#"{"@m":"x"}"#, "admin", 1).remove(0);
        event.message = message.to_string();
        event
    }

    #[tokio::test]
    async fn an_event_exported_long_after_its_console_line_isnt_shown_again_and_repeats_match_in_order() {
        let temp = TempDir::new("logs-exported-late");
        let mut on = exporting(&temp);
        let tag = crate::run::Tag::App { key: "admin".into(), generation: on.states[1].generation };
        let print = |on: &mut Controller, line: String| on.handle(Event::Output { tag: tag.clone(), line });
        print(&mut on, "info: Polling orders".into());
        (0..CONSOLE_LOOKBACK * 3).for_each(|number| print(&mut on, format!("info: Line {number}.")));
        print(&mut on, "info: Polling orders".into());
        let printed = on.states[1].output.total();
        assert_eq!(
            on.on_console_before(1, &exported("Polling orders")),
            Some(printed - CONSOLE_LOOKBACK as u64 * 3 - 1)
        );
        assert_eq!(on.on_console_before(1, &exported("Polling orders")), Some(printed));
        on.handle(Event::OtlpLogs(vec![exported("Line 5."), exported("Only exported"), exported("Only exported")]));
        assert_eq!(on.states[1].output.total(), printed + 2, "only what wasn't printed is added, each time it's sent");
        assert_eq!(on.logs.events.received("admin"), 3, "all are kept");
    }

    #[tokio::test]
    async fn an_app_that_sends_to_seq_as_well_as_exporting_shows_each_event_once() {
        let temp = TempDir::new("logs-both");
        let mut on = controller(&temp, Some("lazyrunner"));
        on.handle(Event::LogEvents(vec![exported("Placed 7")]));
        on.handle(Event::OtlpLogs(vec![exported("Placed 7")]));
        assert_eq!(on.logs.events.received("admin"), 1);
    }
}
