//! Background jobs in the controller (#120): which apps run Hangfire, found in the background; their jobs read from
//! the first database in secrets.json that has Hangfire's tables (the one found last asked first), a read at a time;
//! a failed job's exception read when it's opened; and a trigger or a requeue sent to the app's own dashboard.

use std::sync::Arc;
use std::time::Duration;

use super::Controller;
use crate::output::Hue;
use crate::run::Event;
use crate::run::jobs::{self, Found, Hosted};
use crate::run::jobs_dashboard::{Command, Kind};
use crate::run::secrets;

/// Where an app on this machine is asked.
const LOCAL: &str = "http://localhost";

impl Controller {
    /// Looks again, in the background, for the apps that run background jobs.
    pub fn find_jobs(&mut self) {
        if self.jobs.finding {
            return;
        }
        self.jobs.finding = true;
        let (root, apps, events) = (self.root.clone(), self.apps.clone(), self.events.clone());
        std::thread::spawn(move || {
            let hosted = jobs::detect(&root, &apps);
            let _ = events.send(Event::JobsFound { hosted });
        });
    }

    pub(super) fn jobs_found(&mut self, hosted: Vec<Hosted>) {
        self.jobs.finding = false;
        self.jobs.hosted = Some(hosted);
    }

    /// Reads the jobs when the last read is `every` old: the apps looked for first, nothing read without one on SQL
    /// Server, one read at a time.
    pub fn poll_jobs(&mut self, every: Duration) {
        if self.jobs.hosted.is_none() {
            self.find_jobs();
            return;
        }
        let now = (self.now)();
        let due = self.jobs.asked_at.is_none_or(|asked| now.saturating_duration_since(asked) >= every);
        if self.jobs.reads() && !self.jobs.reading && due {
            self.read_jobs();
        }
    }

    /// The databases the jobs may be in, each its server, name and connection string: the one they were found in
    /// first, then every one in use in secrets.json.
    fn jobs_databases(&self) -> Vec<(String, String, String)> {
        let text = self.secrets_text().unwrap_or_default();
        let found = self.jobs.found.as_ref().map(|found| (found.server.clone(), found.database.clone()));
        let in_use = secrets::connections(&text).into_iter().filter(|entry| entry.active);
        let mut places: Vec<(String, String)> = found.into_iter().collect();
        for entry in in_use {
            let known = places.iter().any(|(server, database)| {
                server.eq_ignore_ascii_case(&entry.server) && database.eq_ignore_ascii_case(&entry.database)
            });
            if !known {
                places.push((entry.server, entry.database));
            }
        }
        places
            .into_iter()
            .filter_map(|(server, database)| {
                self.connection(&server, &database).ok().map(|connection| (server, database, connection))
            })
            .collect()
    }

    /// Reads the jobs now, in the background; what an earlier read still says is dropped.
    pub fn read_jobs(&mut self) {
        self.jobs.generation += 1;
        self.jobs.asked_at = Some((self.now)());
        let generation = self.jobs.generation;
        if let Err(why) = self.sql.ready() {
            self.jobs.apply(generation, Err(why), (self.now)());
            return;
        }
        let places = self.jobs_databases();
        if places.is_empty() {
            let why = "secrets.json has no connection string to read the jobs through".to_string();
            self.jobs.apply(generation, Err(why), (self.now)());
            return;
        }
        self.jobs.reading = true;
        let (sql, events) = (Arc::clone(&self.sql), self.events.clone());
        std::thread::spawn(move || {
            let batch = jobs::batch();
            let mut read = Ok(None);
            for (server, database, connection) in places {
                let mut lines = Vec::new();
                let answer = sql
                    .read(&connection, Some(&database), &batch, jobs::SECONDS, &mut |line| lines.push(line.to_string()))
                    .and_then(|()| jobs::read(&lines));
                match answer {
                    Ok(Some(snapshot)) => {
                        read = Ok(Some(Found { server, database, snapshot }));
                        break;
                    }
                    Ok(None) => {}
                    Err(why) => read = Err(format!("{database} @ {server}: {why}")),
                }
            }
            let _ = events.send(Event::Jobs { generation, read });
        });
    }

    pub(super) fn jobs_read(&mut self, generation: u64, read: Result<Option<Found>, String>) {
        let new = self.jobs.apply(generation, read, (self.now)());
        if new > 0 {
            let jobs = if new == 1 { "job" } else { "jobs" };
            self.add_log(format!("✗ {new} background {jobs} failed - Alt+j shows them"), Hue::Red);
        }
    }

    /// Reads failed job `id`'s exception in the background, once.
    pub fn read_job_failure(&mut self, id: &str) {
        if self.jobs.failures.contains_key(id) {
            return;
        }
        let Some(found) = &self.jobs.found else { return };
        let Some(batch) = jobs::failure_batch(id) else { return };
        let (server, database) = (found.server.clone(), found.database.clone());
        let connection = self.sql.ready().and_then(|()| self.connection(&server, &database));
        let Ok(connection) = connection else {
            let why = connection.err().unwrap_or_default();
            self.jobs.failures.insert(id.to_string(), Some(Err(why)));
            return;
        };
        self.jobs.failures.insert(id.to_string(), None);
        let (sql, events, id) = (Arc::clone(&self.sql), self.events.clone(), id.to_string());
        std::thread::spawn(move || {
            let mut lines = Vec::new();
            let failure = sql
                .read(&connection, Some(&database), &batch, jobs::SECONDS, &mut |line| lines.push(line.to_string()))
                .and_then(|()| jobs::read_failure(&lines));
            let _ = events.send(Event::JobFailure { id, failure });
        });
    }

    /// The app whose dashboard is asked, and where it is (`http://localhost:5000`, `/hangfire`); why not when there's
    /// none to ask.
    fn dashboard(&self) -> Result<(Hosted, u16), String> {
        let apps = self.jobs.apps();
        if !self.jobs.reads() {
            return Err("no app here runs Hangfire on SQL Server".into());
        }
        let Some(hosted) = self.jobs.dashboard_app().cloned() else {
            let names: Vec<String> =
                apps.iter().filter_map(|hosted| self.app(&hosted.key)).map(|app| app.name.clone()).collect();
            return Err(format!("this app hosts no Hangfire dashboard ({})", names.join(", ")));
        };
        let name = self.app(&hosted.key).map_or(hosted.key.clone(), |app| app.name.clone());
        if !self.is_running(&hosted.key) {
            return Err(format!("{name} isn't running - start it to reach its Hangfire dashboard"));
        }
        let port = self.port(&hosted.key).ok_or_else(|| format!("{name} has no port to reach its dashboard on"))?;
        Ok((hosted, port))
    }

    /// A page of the app's dashboard in the browser (`/recurring`; none: the dashboard itself); why not when there's
    /// no dashboard to show.
    pub fn jobs_dashboard_url(&self, page: &str) -> Result<String, String> {
        let (hosted, port) = self.dashboard()?;
        Ok(Command::browser_url(&self.browser_url(port), hosted.dashboard.as_deref().unwrap_or_default(), page))
    }

    /// Asks the app's dashboard, in the background, to trigger recurring job `id` or requeue failed job `id`: one at a
    /// time, and only an app on this machine that hosts a dashboard and runs.
    pub fn send_to_dashboard(&mut self, kind: Kind, id: &str) -> Result<(), String> {
        if let Some(sending) = &self.jobs.sending {
            return Err(format!("still sending {} to the dashboard - one at a time", sending.id));
        }
        let (hosted, port) = self.dashboard()?;
        let command = Command {
            kind,
            id: id.to_string(),
            base: format!("{LOCAL}:{port}"),
            path: hosted.dashboard.unwrap_or_default(),
            app: hosted.key,
        };
        self.add_log(format!("Asking the Hangfire dashboard to {} {id}…", kind.verb()), Hue::Cyan);
        self.jobs.sending = Some(command.clone());
        let (send, events) = (self.jobs_dashboard, self.events.clone());
        std::thread::spawn(move || {
            let result = send(&command);
            let _ = events.send(Event::JobsSent { command, result });
        });
        Ok(())
    }

    pub(super) fn jobs_sent(&mut self, command: Command, result: Result<(), String>) {
        self.jobs.sending = None;
        let (verb, id) = (command.kind.verb(), &command.id);
        match &result {
            Ok(()) => self.add_log(format!("✓ The Hangfire dashboard took the {verb} of {id}"), Hue::Green),
            Err(why) => self.add_log(format!("✗ Didn't {verb} {id}: {why}"), Hue::Yellow),
        }
        self.jobs.sent = Some((command, result));
        self.read_jobs();
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::tests::controller;
    use crate::run::jobs_dashboard::Kind;
    use crate::testing::{TempDir, write};

    #[test]
    fn a_trigger_is_refused_without_a_dashboard_and_without_hangfire() {
        let temp = TempDir::new("jobs-refusal");
        let (mut controller, _events) = controller(&temp, json!({}));
        controller.jobs.hosted = Some(Vec::new());
        let refused = controller.send_to_dashboard(Kind::Trigger, "nightly").unwrap_err();
        assert!(refused.contains("no app here runs Hangfire"), "{refused}");
        let key = controller.keys()[0].clone();
        controller.jobs.hosted = Some(vec![crate::run::jobs::Hosted {
            key,
            storage: crate::run::jobs::Storage::SqlServer,
            dashboard: None,
        }]);
        let refused = controller.send_to_dashboard(Kind::Requeue, "42").unwrap_err();
        assert!(refused.starts_with("this app hosts no Hangfire dashboard"), "{refused}");
        assert!(controller.jobs.sending.is_none());
    }

    #[test]
    fn a_trigger_waits_for_the_app_to_run() {
        let temp = TempDir::new("jobs-not-running");
        let (mut controller, _events) = controller(&temp, json!({}));
        let key = controller.keys()[0].clone();
        controller.jobs.hosted = Some(vec![crate::run::jobs::Hosted {
            key,
            storage: crate::run::jobs::Storage::SqlServer,
            dashboard: Some("/hangfire".into()),
        }]);
        let refused = controller.send_to_dashboard(Kind::Trigger, "nightly").unwrap_err();
        assert!(refused.contains("isn't running"), "{refused}");
    }

    #[test]
    fn the_apps_that_run_hangfire_are_found_with_their_dashboard() {
        let temp = TempDir::new("jobs-find");
        let (controller, _events) = controller(&temp, json!({}));
        let orders = controller.apps.iter().find(|app| app.key == "orders").unwrap().clone();
        let crate::profile::AppKind::Dotnet { project, .. } = &orders.kind else { panic!("a .NET app") };
        let project = controller.root.join(project);
        write(
            &project,
            r#"<Project Sdk="Microsoft.NET.Sdk.Web"><ItemGroup><PackageReference Include="Hangfire.AspNetCore" Version="1.8.14" /><PackageReference Include="Hangfire.SqlServer" Version="1.8.14" /></ItemGroup></Project>"#,
        );
        write(project.parent().unwrap().join("Jobs.cs"), "app.MapHangfireDashboard(\"/ops/jobs\");");
        let hosted = crate::run::jobs::detect(&controller.root, &controller.apps);
        assert_eq!(hosted.len(), 1, "{hosted:?}");
        assert_eq!(hosted[0].key, "orders");
        assert_eq!(hosted[0].dashboard.as_deref(), Some("/ops/jobs"));
    }
}
