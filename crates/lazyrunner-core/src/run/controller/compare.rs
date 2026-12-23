//! Where a request can be compared (#118): the project's other worktrees whose lazyrunner runs the same app now, and the
//! URLs both get it at - and every endpoint of this run, for one other worktree.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::Controller;
use crate::run::compare_all::Target;
use crate::run::compare_pick::{self, Skip};
use crate::run::instances;
use crate::run::requests::{self, Request};
use crate::run::worktrees;

/// Another worktree that runs the app: its checkout, what it's called, the app's port there, and the database both use
/// when it's one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct There {
    pub root: PathBuf,
    pub name: String,
    pub port: u16,
    pub shared_database: Option<String>,
}

/// Another worktree every endpoint can be compared with: its checkout, what it's called, the apps (their keys) that run
/// both here and there, and the database both use when it's one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elsewhere {
    pub root: PathBuf,
    pub name: String,
    pub apps: Vec<String>,
    pub shared_database: Option<String>,
}

/// Every endpoint of this run, for one other worktree.
#[derive(Clone, Default)]
pub struct EveryEndpoint {
    /// The GET endpoints to compare, for [`crate::run::compare_all::CompareAll::start`].
    pub targets: Vec<Target>,
    /// The other methods' endpoints, each by its last request: compared one by one, once asked about.
    pub others: Vec<Request>,
    /// GET endpoints that aren't compared, and why.
    pub skipped: Vec<(Request, Skip)>,
    /// The apps (their keys) whose endpoints can't be compared now, and why.
    pub left_out: Vec<(String, String)>,
}

const UP: &str = "up";
pub(super) const NONE_OPEN: &str = "no other worktree has a lazyrunner open: open one there first (Alt+w lists them)";

impl Controller {
    /// The other worktrees that answer for `app` now, as last read; why none does otherwise.
    pub fn comparable(&self, app: &str) -> Result<Vec<There>, String> {
        let name = self.app(app).map_or(app, |app| app.name.as_str());
        let elsewhere = |root: &str| !worktrees::same_path(&PathBuf::from(root), &self.root);
        let others: Vec<_> = self
            .other_instances()
            .iter()
            .filter(|other| other.project == self.project.id && elsewhere(&other.root))
            .collect();
        if others.is_empty() {
            return Err(NONE_OPEN.into());
        }
        let sharing = self.sharing();
        let found: Vec<There> = others
            .iter()
            .filter_map(|other| {
                let theirs = other.apps.iter().find(|theirs| theirs.key == app && theirs.state == UP)?;
                let root = PathBuf::from(&other.root);
                let shared = sharing.iter().find(|sharer| worktrees::same_path(&sharer.root, &root));
                Some(There {
                    port: theirs.port?,
                    name: self.worktree_name(&root),
                    shared_database: shared.map(|sharer| sharer.database.clone()),
                    root,
                })
            })
            .collect();
        if found.is_empty() {
            let states: Vec<String> = others
                .iter()
                .map(|other| {
                    let state = other.apps.iter().find(|theirs| theirs.key == app).map(|theirs| theirs.state.as_str());
                    let state = state.unwrap_or(instances::STOPPED);
                    format!("{} in {}", state, self.worktree_name(&PathBuf::from(&other.root)))
                })
                .collect();
            return Err(format!("{name} is {} - start it there first", states.join(", ")));
        }
        Ok(found)
    }

    /// Where `request` goes in this worktree and in `there`, by the other lazyrunners as last read: `there` may have
    /// closed, or moved its app to another port, since it was picked.
    pub fn compare_urls(&self, request: &Request, there: &There) -> Result<(String, String), String> {
        self.compare_ports(&request.app, &there.root, &there.name).map(|ports| urls(request, ports))
    }

    /// App `app`'s port here and in the worktree in `root` (called `name`), as last read; why it can't be compared
    /// otherwise.
    fn compare_ports(&self, app: &str, root: &Path, name: &str) -> Result<(u16, u16), String> {
        let called = self.app(app).map_or(app, |app| app.name.as_str());
        if !self.is_running(app) {
            return Err(format!("{called} isn't running here - start it to compare"));
        }
        let own = self.port(app).ok_or_else(|| format!("{called}'s port here isn't known"))?;
        let now = self.comparable(app)?.into_iter().find(|now| worktrees::same_path(&now.root, root));
        let port = now.ok_or_else(|| format!("{called} no longer runs in {name}"))?.port;
        if port == own {
            return Err(format!("{called} has the same port, {own}, here and in {name}: it would get both"));
        }
        Ok((own, port))
    }

    /// The other worktrees where an app that runs here runs too, as last read; why there are none otherwise.
    pub fn comparable_worktrees(&self) -> Result<Vec<Elsewhere>, String> {
        let mut found: Vec<Elsewhere> = Vec::new();
        let mut why = None;
        for app in self.apps.iter().filter(|app| self.is_running(&app.key)) {
            let others = self.comparable(&app.key).unwrap_or_else(|reason| {
                why.get_or_insert(reason);
                Vec::new()
            });
            for There { root, name, shared_database, .. } in others {
                match found.iter_mut().find(|known| worktrees::same_path(&known.root, &root)) {
                    Some(known) => known.apps.push(app.key.clone()),
                    None => found.push(Elsewhere { root, name, apps: vec![app.key.clone()], shared_database }),
                }
            }
        }
        if found.is_empty() {
            return Err(why.unwrap_or_else(|| "no app runs here - start the ones to compare".into()));
        }
        Ok(found)
    }

    /// Every endpoint the apps served in this run and where each goes here and in the worktree in `root`, by the other
    /// lazyrunners as last read ([`Controller::compare_urls`]' checks, once an app). `headers` are those a request goes
    /// with: the log has none.
    pub fn every_endpoint(&self, root: &Path, headers: impl Fn(&Request) -> Vec<(String, String)>) -> EveryEndpoint {
        let picked = compare_pick::pick(self.requests.items.iter());
        let name = self.worktree_name(root);
        let mut apps: HashMap<&str, Option<(u16, u16)>> = HashMap::new();
        let mut every = EveryEndpoint::default();
        for request in picked.gets {
            let app = request.app.as_str();
            let ports = *apps.entry(app).or_insert_with(|| match self.compare_ports(app, root, &name) {
                Ok(ports) => Some(ports),
                Err(why) => {
                    every.left_out.push((app.to_string(), why));
                    None
                }
            });
            let Some(ports) = ports else { continue };
            let (here, there) = urls(request, ports);
            every.targets.push(Target { request: request.clone(), headers: headers(request), here, there });
        }
        every.others = picked.others.into_iter().cloned().collect();
        every.skipped = picked.skipped.into_iter().map(|(request, skip)| (request.clone(), skip)).collect();
        every
    }

    /// Where the lazyrunner of the checkout in `root` keeps its suites' results: a suite of the same key and runner
    /// reads its last ones there ([`crate::run::suites::Suite::load_last`]), to be compared with this one's.
    pub fn tests_dir_in(&self, root: &Path) -> PathBuf {
        if worktrees::same_path(root, &self.root) {
            return self.tests_dir();
        }
        let main = self.is_main_checkout(root);
        let own = if main { self.state_dir.clone() } else { worktrees::linked_state_folder(&self.state_dir, root) };
        own.join(super::own_state::TESTS)
    }
}

/// Where `request` goes at its app's port here and at the one there, as its app here is served (http, https).
fn urls(request: &Request, (own, port): (u16, u16)) -> (String, String) {
    let here = requests::local_url(request, Some(own)).unwrap_or_default();
    let scheme = here.split("://").next().unwrap_or("http");
    let there = format!("{scheme}://localhost:{port}{}", request.path);
    (here, there)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;

    use super::super::tests::controller;
    use super::*;
    use crate::run::app::Status;
    use crate::run::requests::Finished;
    use crate::testing::{BILLING_PORT, ORDERS_PORT, SHOP_PORT, TempDir, other_lazyrunner};

    const THERE: u16 = 47401;

    /// Orders and Billing running here with a request each, and a lazyrunner on another worktree with `apps`.
    fn beside(temp: &TempDir, apps: &[(&str, &str, u16)]) -> (Controller, PathBuf) {
        let (mut controller, _events) = controller(temp, json!({}));
        for key in ["orders", "billing"] {
            let at = controller.apps.iter().position(|app| app.key == key).unwrap();
            controller.states[at].status = Status::Running;
        }
        for (app, method, path, content) in [
            ("orders", "GET", "/api/orders/7?full=1", "application/json"),
            ("orders", "POST", "/api/orders", "application/json"),
            ("orders", "GET", "/api/orders/events", "text/event-stream"),
            ("billing", "GET", "/api/invoices", "application/json"),
        ] {
            let (method, path, content) = (method.into(), path.into(), content.into());
            let finished = Finished { method, path, content, status: 200, ..Finished::default() };
            controller.requests.add(app, finished, jiff::ZonedDateTime::now());
        }
        let root = temp.join("repo-fix");
        let there = root.display().to_string();
        other_lazyrunner(&controller.paths.state_dir, (&there, &controller.project.id, "1.0.0"), apps);
        controller.read_instances(Duration::ZERO);
        (controller, root)
    }

    #[tokio::test]
    async fn every_endpoint_gets_its_url_in_both_worktrees_and_an_app_that_cant_is_left_out_once() {
        let temp = TempDir::new("compare-every");
        let (mut controller, root) = beside(&temp, &[("orders", "up", THERE), ("billing", "stopped", BILLING_PORT)]);
        let headers = |request: &Request| vec![("X-App".to_string(), request.app.clone())];
        let every = controller.every_endpoint(&root, headers);
        let [target] = &every.targets[..] else { panic!("{} targets", every.targets.len()) };
        assert_eq!(target.here, format!("http://localhost:{ORDERS_PORT}/api/orders/7?full=1"));
        assert_eq!(target.there, format!("http://localhost:{THERE}/api/orders/7?full=1"));
        assert_eq!(target.headers, [("X-App".to_string(), "orders".to_string())]);
        assert_eq!(every.others.iter().map(|other| other.method.as_str()).collect::<Vec<_>>(), ["POST"]);
        assert_eq!(every.skipped.iter().map(|(_, skip)| *skip).collect::<Vec<_>>(), [Skip::Stream]);
        let [(app, why)] = &every.left_out[..] else { panic!("{:?}", every.left_out) };
        assert!(app == "billing" && why == "Billing is stopped in repo-fix - start it there first", "{why}");

        instances::remove(&controller.paths.state_dir, controller.registry.others[0].pid).unwrap();
        controller.read_instances(Duration::ZERO);
        let closed = controller.every_endpoint(&root, headers);
        assert_eq!((closed.targets.len(), closed.left_out.len()), (0, 2), "it closed since");
    }

    #[tokio::test]
    async fn an_app_at_the_same_port_in_both_gets_nothing_sent() {
        let temp = TempDir::new("compare-every-port");
        let (controller, root) = beside(&temp, &[("orders", "up", ORDERS_PORT), ("billing", "up", THERE)]);
        let every = controller.every_endpoint(&root, |_| Vec::new());
        assert_eq!(every.targets.iter().map(|target| target.request.app.as_str()).collect::<Vec<_>>(), ["billing"]);
        assert!(every.left_out[0].1.contains("has the same port"), "{:?}", every.left_out);
    }

    #[tokio::test]
    async fn another_worktrees_suite_results_are_read_where_its_lazyrunner_keeps_them() {
        use crate::run::controller::own_state::own_state_dir;
        use crate::run::suites::{Outcome, Runner, Suite, TestResult};
        let temp = TempDir::new("compare-tests-dir");
        let (controller, _events) = controller(&temp, json!({}));
        assert_eq!(controller.tests_dir_in(&controller.root), controller.tests_dir());
        let git = |args: &[&str]| {
            let who = ["-c", "user.name=tests", "-c", "user.email=tests@localhost", "-c", "commit.gpgsign=false"];
            let done = std::process::Command::new("git").current_dir(&controller.root).args(who).args(args).output();
            assert!(done.is_ok_and(|done| done.status.success()), "git {args:?}");
        };
        let fix = temp.join("repo-fix");
        git(&["init", "-q"]);
        git(&["commit", "-q", "--allow-empty", "-m", "one"]);
        git(&["worktree", "add", "-q", "-b", "fix", &fix.display().to_string()]);
        let dir = controller.tests_dir_in(&fix);
        assert_eq!(dir, own_state_dir(&controller.state_dir, &fix).join("tests"), "where its own lazyrunner writes");
        let suite = || Suite::new("npm:cart", "Cart", Runner::Npm { dir: "web/cart".into(), vitest: false });
        let (name, message, stack) = ("Cart adds".into(), String::new(), String::new());
        let theirs =
            Suite { tests: vec![TestResult { name, outcome: Outcome::Passed, ms: 4.0, message, stack }], ..suite() };
        std::fs::create_dir_all(&dir).unwrap();
        theirs.save_merged(&dir).unwrap();
        let mut read = suite();
        read.load_last(&dir);
        assert_eq!(read.tests, theirs.tests);
    }

    #[tokio::test]
    async fn the_worktrees_to_compare_with_are_those_an_app_runs_in_too() {
        let temp = TempDir::new("compare-worktrees");
        let up = [("orders", "up", THERE), ("billing", "up", THERE + 1), ("shop", "up", SHOP_PORT)];
        let (mut controller, root) = beside(&temp, &up);
        let found = controller.comparable_worktrees().unwrap();
        let [other] = &found[..] else { panic!("{found:?}") };
        assert_eq!((&other.root, other.name.as_str()), (&root, "repo-fix"));
        assert_eq!(other.apps, ["orders", "billing"], "Shop doesn't run here");
        for state in &mut controller.states {
            state.status = Status::Stopped;
        }
        assert!(controller.comparable_worktrees().unwrap_err().starts_with("no app runs here"));
    }
}
