//! This lazyrunner in the machine-wide registry (#36, [`crate::run::instances`]): registered as it opens, its apps
//! written again only when one changes, moved when it switches to another worktree in place, removed as it closes.
//! The other lazyrunners open are read now and then (every second while the worktree list shows them): the list
//! shows where each runs, a port one of their apps holds is named as theirs, and a newer version among them says
//! "restart to update". The run gate's slots are read with them (the worktree list's header says how full it is).

use std::path::Path;
use std::time::{Duration, Instant};

use super::Controller;
use crate::changelog::VERSION;
use crate::run::app::Status;
use crate::run::gate::{self, Gate};
use crate::run::instances::{self, Instance, InstanceApp, InstanceDatabase};

/// How often the other lazyrunners are read while nothing shows them.
pub const READ_EVERY: Duration = Duration::from_secs(10);

/// This lazyrunner's part of the registry.
#[derive(Default)]
pub struct Registry {
    /// It's in the registry (only a lazyrunner on a terminal registers, not a test's controller).
    registered: bool,
    /// Its apps as it last wrote them.
    published: Vec<InstanceApp>,
    /// Its databases and its migrations' hash as it last wrote them.
    databases: Option<(Vec<InstanceDatabase>, Option<String>)>,
    /// The other lazyrunners open, as last read.
    pub others: Vec<Instance>,
    /// The run gate's slots held and runs waiting, as last read.
    pub gate: Gate,
    read_at: Option<Instant>,
}

impl Controller {
    /// App `index`'s state in a word: up, starting, building, stopped or crashed.
    pub fn app_state_word(&self, index: usize) -> &'static str {
        let state = &self.states[index];
        match &state.status {
            _ if self.building.as_ref().is_some_and(|job| job.key == self.apps[index].key) => "building",
            Status::Running if state.is_up() => "up",
            Status::Running => "starting",
            Status::Stopped | Status::Exited(Some(0)) => instances::STOPPED,
            Status::Exited(_) | Status::Error(_) => instances::CRASHED,
        }
    }

    /// The control channel this lazyrunner listens on: its checkout's.
    pub fn control_channel(&self) -> String {
        instances::channel(&self.paths.state_dir, &self.root)
    }

    /// Puts this lazyrunner in the registry.
    pub fn register_instance(&mut self) -> anyhow::Result<()> {
        let apps = self.instance_apps();
        self.migrations_hash_due();
        self.refresh_databases();
        let (databases, migrations) = (self.worktree_db.ids.clone(), self.worktree_db.fingerprint.clone());
        let instance = Instance {
            root: self.root.display().to_string(),
            project: self.project.id.clone(),
            pid: std::process::id(),
            channel: self.control_channel(),
            version: VERSION.to_string(),
            headless: self.is_headless(),
            lifetime: self.lifetime(),
            started: instances::now_secs(),
            slot: self.slot().number,
            apps: apps.clone(),
            agents: Vec::new(),
            databases: databases.clone(),
            migrations: migrations.clone(),
        };
        instances::register(&self.paths.state_dir, instance)?;
        self.registry.registered = true;
        self.registry.published = apps;
        self.registry.databases = Some((databases, migrations));
        self.read_instances(Duration::ZERO);
        Ok(())
    }

    /// After a switch to another worktree in place: the registry says where this lazyrunner runs now.
    pub fn instance_moved(&mut self) {
        if self.registry.registered {
            let (state_dir, root, channel) = (&self.paths.state_dir, &self.root, self.control_channel());
            let _ = instances::moved(state_dir, std::process::id(), root, &channel, self.slot().number);
        }
    }

    /// Writes its apps to the registry when one changed since.
    fn publish_instance_apps(&mut self) {
        let apps = self.instance_apps();
        if apps != self.registry.published
            && instances::set_apps(&self.paths.state_dir, std::process::id(), apps.clone()).is_ok()
        {
            self.registry.published = apps;
        }
    }

    /// Writes its databases and its migrations' hash to the registry when they changed since.
    pub(super) fn publish_databases(&mut self) {
        let now = (self.worktree_db.ids.clone(), self.worktree_db.fingerprint.clone());
        if !self.registry.registered || self.registry.databases.as_ref() == Some(&now) {
            return;
        }
        let (databases, migrations) = now.clone();
        if instances::set_databases(&self.paths.state_dir, std::process::id(), databases, migrations).is_ok() {
            self.registry.databases = Some(now);
        }
    }

    /// On the tick: its apps and its agents written when they changed, the others read again now and then.
    pub(super) fn tick_instances(&mut self) {
        if self.registry.registered {
            self.publish_instance_apps();
            self.publish_agents();
            self.read_instances(READ_EVERY);
        }
    }

    /// Reads the other lazyrunners again when the last read is `every` old.
    pub fn read_instances(&mut self, every: Duration) {
        let now = (self.now)();
        if self.registry.read_at.is_some_and(|at| now.saturating_duration_since(at) < every) {
            return;
        }
        self.registry.read_at = Some(now);
        let own = std::process::id();
        self.registry.others =
            instances::read(&self.paths.state_dir).into_iter().filter(|other| other.pid != own).collect();
        self.registry.gate = gate::read(&self.paths.state_dir);
        self.refresh_databases();
    }

    /// The run gate's slots held and runs waiting, as last read with the other lazyrunners.
    pub fn machine_gate(&self) -> &Gate {
        &self.registry.gate
    }

    /// `parallelRuns`: how many builds and test runs go at once on this machine.
    pub fn parallel_runs(&self) -> usize {
        gate::limit(&self.config)
    }

    /// The other lazyrunners open, as last read.
    pub fn other_instances(&self) -> &[Instance] {
        &self.registry.others
    }

    /// The other lazyrunner that runs `root`, if one does.
    pub fn instance_at(&self, root: &Path) -> Option<&Instance> {
        self.registry.others.iter().find(|other| other.runs(root))
    }

    /// The newer version another lazyrunner open runs: this one gets it once it restarts.
    pub fn newer_elsewhere(&self) -> Option<&str> {
        instances::newer_than(&self.registry.others, VERSION, std::process::id())
    }

    /// When the process `pid` holding `port` is an app of another lazyrunner: what to say about it - "Orders runs
    /// in worktree fix-login (lazyrunner there, PID 4242)".
    pub(super) fn held_elsewhere(&self, pid: u32, port: u16) -> Option<String> {
        let own = std::process::id();
        let others = instances::read(&self.paths.state_dir).into_iter().filter(|other| other.pid != own);
        others.into_iter().find_map(|other| {
            let app = other.app_holding(pid, port)?;
            let name = self.app(&app.key).map_or_else(|| app.key.clone(), |own| own.name.clone());
            let place = if other.project == self.project.id { "worktree " } else { "" };
            Some(format!("{name} runs in {place}{} (lazyrunner there, PID {})", other.folder(), other.pid))
        })
    }

    /// Its apps as the registry keeps them.
    fn instance_apps(&self) -> Vec<InstanceApp> {
        (0..self.apps.len())
            .map(|index| {
                let (app, state) = (&self.apps[index], &self.states[index]);
                InstanceApp {
                    key: app.key.clone(),
                    state: self.app_state_word(index).to_string(),
                    pid: state
                        .child
                        .as_ref()
                        .map(|child| child.pid)
                        .or(state.external.as_ref().map(|external| external.pid)),
                    port: self.port(&app.key),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::super::tests::controller;
    use crate::run::instances;
    use crate::testing::{ORDERS_PORT, TempDir, other_lazyrunner};

    #[tokio::test]
    async fn this_lazyrunner_registers_with_its_apps_and_names_another_ones_app_on_a_port() {
        let temp = TempDir::new("controller-instances");
        let (mut controller, _events) = controller(&temp, json!({}));
        let state_dir = controller.paths.state_dir.clone();
        controller.register_instance().unwrap();
        let open = instances::read(&state_dir);
        let mine = open.iter().find(|instance| instance.pid == std::process::id()).expect("registered");
        assert_eq!((mine.channel.clone(), mine.apps.len()), (controller.control_channel(), controller.apps.len()));
        assert!(mine.apps.iter().all(|app| app.state == instances::STOPPED));
        let fix = temp.join("repo-fix").display().to_string();
        let there =
            other_lazyrunner(&state_dir, (&fix, &controller.project.id, "999.0.0"), &[("orders", "up", ORDERS_PORT)]);
        let held = controller.held_elsewhere(4242, ORDERS_PORT).unwrap_or_default();
        assert_eq!(held, format!("Orders runs in worktree repo-fix (lazyrunner there, PID {})", there.pid));
        assert_eq!(controller.held_elsewhere(4242, ORDERS_PORT + 1), None, "a port none of its apps has");
        controller.read_instances(Duration::ZERO);
        assert_eq!(controller.newer_elsewhere(), Some("999.0.0"));
        assert!(controller.instance_at(std::path::Path::new(&fix)).is_some());
        instances::remove(&state_dir, std::process::id()).unwrap();
    }
}
