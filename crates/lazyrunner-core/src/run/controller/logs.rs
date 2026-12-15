//! The Seq receiver's side of the controller (`"logs": "lazyrunner"`): a .NET app that references Serilog.Sinks.Seq
//! starts with its Seq settings pointing at lazyrunner, unless its own args or env set Seq, and the events it sends
//! are kept and shown in its column - but for those its console printed already.

use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;

use tokio::sync::mpsc::UnboundedSender;

use super::Controller;
use crate::run::Event;
use crate::run::log_events::{Events, LogEvent};
use crate::run::seq::{self, Reach};
use crate::run::tools::ServerCommand;

/// The newest lines of an app's column an event's message is looked for in, as its console printed it, and the
/// events whose lines are remembered as theirs.
const CONSOLE_LOOKBACK: usize = 200;

/// The receiver: its port (none while the profile leaves it off, or when no port could be had), the events
/// received, and the lines of each app's column the events printed (first and last number, the newest last).
#[derive(Debug, Default)]
pub struct Receiver {
    pub port: Option<u16>,
    pub events: Events,
    printed: HashMap<String, VecDeque<(u64, u64)>>,
}

impl Receiver {
    /// Listening on a local port when the profile asks for it; off, and no port taken, when it doesn't.
    pub fn start(on: bool, events: UnboundedSender<Event>) -> Self {
        Self { port: on.then(|| seq::listen(events)).flatten(), ..Self::default() }
    }

    fn printed_by_events(&self, key: &str, number: u64) -> bool {
        self.printed.get(key).is_some_and(|lines| lines.iter().any(|(first, last)| (*first..=*last).contains(&number)))
    }

    fn remember(&mut self, key: &str, first: u64, last: u64) {
        let lines = self.printed.entry(key.to_string()).or_default();
        lines.push_back((first, last));
        if lines.len() > CONSOLE_LOOKBACK {
            lines.pop_front();
        }
    }
}

impl Controller {
    /// With `"logs": "lazyrunner"`, a .NET app that can send to Seq starts sending to lazyrunner, under its own path -
    /// unless what it starts with already sets a Seq key: then that stays its choice.
    pub(super) fn with_seq(&self, key: &str, mut command: ServerCommand) -> ServerCommand {
        let Some(port) = self.logs.port else { return command };
        let Some(app) = self.app(key) else { return command };
        if seq::reach_started(&self.root, app, &command) != Some(Reach::Sends) {
            return command;
        }
        let url = format!("http://127.0.0.1:{port}/{key}");
        command.spec.env.push((OsString::from(seq::SERVER_URL), url.into()));
        command.spec.env.push((OsString::from(seq::API_KEY), seq::API_KEY_VALUE.into()));
        command
    }

    /// Events the apps sent: each kept, and shown in its app's column unless its console printed it already.
    pub(super) fn log_events_arrived(&mut self, events: Vec<LogEvent>) {
        let now = (self.now)();
        for event in events {
            let Some(index) = self.index(&event.app) else { continue };
            if !self.on_console(index, &event) {
                let first = self.states[index].output.total() + 1;
                self.states[index].add_event(&event.lines(), now);
                let last = self.states[index].output.total();
                self.logs.remember(&event.app, first, last);
            }
            self.logs.events.add(event);
        }
    }

    /// Whether the app's console printed the event's message among its newest lines (an app that logs to the console
    /// and to Seq both).
    fn on_console(&self, index: usize, event: &LogEvent) -> bool {
        let message = event.first_line();
        if message.is_empty() {
            return false;
        }
        let output = &self.states[index].output;
        let total = output.total();
        let numbers = (0..).map(|back| total.saturating_sub(back));
        output
            .newest_first(0)
            .take(CONSOLE_LOOKBACK)
            .zip(numbers)
            .any(|(line, number)| !self.logs.printed_by_events(&event.app, number) && line.text.contains(message))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tokio::sync::mpsc;

    use super::*;
    use crate::paths::Paths;
    use crate::profile::{ProfileDirs, import};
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
                "apps[0] (web): web keeps Seq off (--Seq:ApiKey=); its structured logs reach lazyrunner once that's removed"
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
}
