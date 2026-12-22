//! What the durations time, while it's under way: a build, an app starting, npm ci or install, a test suite, a lint, a task -
//! so `D` can count it up against its usual.

use std::time::Instant;

use super::{Controller, ToolJob};
use crate::run::history::Kind;
use crate::run::suites::Status;

impl Controller {
    /// When what `kind` times for `key` began, while it's under way.
    pub fn under_way(&self, kind: Kind, key: &str) -> Option<Instant> {
        let job = |job: &Option<ToolJob>| job.as_ref().filter(|job| job.key == key).map(|job| job.started);
        match kind {
            Kind::Build => job(&self.building),
            Kind::NpmCi | Kind::NpmInstall => job(&self.npm_ci),
            Kind::Start => {
                let state = self.state(key)?;
                state.started_at.filter(|_| state.is_running() && !state.is_up())
            }
            Kind::Test => self
                .suites
                .as_ref()?
                .iter()
                .find(|suite| suite.key == key)
                .and_then(|suite| suite.started.filter(|_| matches!(suite.status, Status::Running))),
            Kind::Task => self.task_jobs.iter().find(|job| job.key == key).map(|job| job.started),
            Kind::Lint => self.lint_began(key),
            Kind::Project => None,
        }
    }

    /// Whether anything the durations time is under way.
    pub fn anything_under_way(&self) -> bool {
        let starting =
            self.states.iter().any(|state| state.started_at.is_some() && state.is_running() && !state.is_up());
        let testing = self.suites.iter().flatten().any(|suite| matches!(suite.status, Status::Running));
        let linting = self.lint_running().is_some();
        self.building.is_some() || self.npm_ci.is_some() || !self.task_jobs.is_empty() || starting || testing || linting
    }
}
