//! What the magi vote, from what lazyrunner already knows: [`gather`] reads the builds, the suites and their history,
//! the apps with their health and errors, the migrations and the pull into [`Facts`]; everything after is a pure
//! function of those - the votes, the verdict, the status block, the suite rows and the time left.
//!
//! By statement MELCHIOR·1 asks whether it builds, BALTHASAR·2 whether the tests pass, CASPER·3 whether it runs well
//! (the apps up and healthy, no new errors, the database up to date). By app each panel is one app, voting on its
//! own build, tests and health; past six apps the panels are clusters by side, voting with their worst app.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::mem::discriminant;
use std::time::Instant;

use lazyrunner_core::config::Toggle;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::app::Status as AppStatus;
use lazyrunner_core::run::migrations::Status as ContextStatus;
use lazyrunner_core::run::suites::{Outcome, Status as SuiteStatus, Suite};

use super::super::Ui;
use super::labels;

/// A magi's vote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Vote {
    Approve,
    Reject,
    /// Something it watches is running: it hasn't decided.
    Deciding,
    /// Nothing to judge: it doesn't vote.
    #[default]
    Abstain,
}

impl Vote {
    /// Its letter in `PRIORITY`.
    pub fn letter(self) -> char {
        match self {
            Self::Approve => 'A',
            Self::Reject => 'X',
            Self::Deciding | Self::Abstain => '-',
        }
    }
}

/// Which side an app is on (the clusters past six apps, the star's arms).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    Backend,
    Frontend,
    #[default]
    Other,
}

impl Side {
    pub const ALL: [Side; 3] = [Side::Backend, Side::Frontend, Side::Other];

    pub fn name(self) -> &'static str {
        match self {
            Self::Backend => "BACKEND",
            Self::Frontend => "FRONTEND",
            Self::Other => "OTHER",
        }
    }
}

/// An app as the magi see it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppFacts {
    pub key: String,
    pub name: String,
    pub side: Side,
    pub building: bool,
    pub build_failed: bool,
    /// Built, or started, this session.
    pub built: bool,
    pub passed: usize,
    pub failed: usize,
    pub testing: bool,
    /// Its failed tests' names.
    pub failing: Vec<String>,
    pub running: bool,
    pub up: bool,
    pub crashed: bool,
    pub breached: bool,
}

/// The test suites, all together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tests {
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
    /// Suites that didn't run (their build failed).
    pub errors: usize,
    /// Suites with results.
    pub ran: usize,
    pub running: bool,
    pub failing: Vec<String>,
}

/// The database: pending migrations, checks under way, a `database update` or a pull that failed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Database {
    pub pending: usize,
    pub busy: bool,
    pub failed: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub project: String,
    pub branch: String,
    /// Restart on code change, or a suite watched.
    pub watching: bool,
    pub building: bool,
    pub apps: Vec<AppFacts>,
    pub tests: Tests,
    pub database: Database,
    /// New errors since the Problems screen was last open.
    pub new_errors: bool,
}

/// A panel: a magi (or an app, or a cluster), its vote, the fact it shows, what it rejects for (the mosaic's seeds)
/// and how much of it that is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Magus {
    pub name: String,
    pub number: usize,
    pub vote: Vote,
    pub fact: String,
    pub causes: Vec<String>,
    pub share: f64,
    /// The app it is, by app.
    pub app: Option<String>,
    /// A cluster's apps: name and vote.
    pub rows: Vec<(String, Vote)>,
    /// A spare panel (fewer than three apps).
    pub offline: bool,
}

/// The verdict box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    AllGreen,
    /// More approve than reject: who dissented.
    Majority {
        approve: usize,
        voted: usize,
        dissent: Vec<String>,
    },
    Rejected,
    Deliberating,
    Standby,
}

/// What screen A shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub magi: Vec<Magus>,
    pub verdict: Verdict,
    /// `CODE`: the tests of the last run, or the failures while any reject.
    pub code: usize,
    pub priority: String,
    /// A magi rejects: the headings turn to 提訴 / 決議.
    pub appeal: bool,
}

/// How the panels are dealt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Deal {
    #[default]
    Statements,
    Apps,
}

/// The least share of a panel a rejection takes, so one failure shows.
pub const LEAST_SHARE: f64 = 0.12;

fn share(bad: usize, all: usize) -> f64 {
    if bad == 0 { 0.0 } else { (bad as f64 / all.max(1) as f64).clamp(LEAST_SHARE, 1.0) }
}

fn magus(name: &str, number: usize, vote: Vote, fact: String) -> Magus {
    Magus { name: name.into(), number, vote, fact, ..Magus::default() }
}

/// MELCHIOR·1: does it build.
fn melchior(facts: &Facts) -> Magus {
    let failed: Vec<&AppFacts> = facts.apps.iter().filter(|app| app.build_failed).collect();
    let built = facts.apps.iter().filter(|app| app.built && !app.build_failed).count();
    let mut magus = if facts.building {
        magus(labels::MELCHIOR, 1, Vote::Deciding, "BUILDING".into())
    } else if let Some(first) = failed.first() {
        let more = if failed.len() > 1 { format!(" +{}", failed.len() - 1) } else { String::new() };
        magus(labels::MELCHIOR, 1, Vote::Reject, format!("BUILD FAILED · {}{more}", first.name.to_uppercase()))
    } else if built > 0 {
        magus(labels::MELCHIOR, 1, Vote::Approve, format!("{built}/{built} BUILT"))
    } else {
        magus(labels::MELCHIOR, 1, Vote::Abstain, "NOT BUILT YET".into())
    };
    magus.causes = failed.iter().map(|app| app.key.clone()).collect();
    magus.share = share(failed.len(), facts.apps.len());
    magus
}

/// BALTHASAR·2: do the tests pass.
fn balthasar(facts: &Facts) -> Magus {
    let tests = &facts.tests;
    let all = tests.passed + tests.failed + tests.skipped;
    let mut magus = if tests.running {
        magus(labels::BALTHASAR, 2, Vote::Deciding, "TESTING".into())
    } else if tests.failed > 0 || tests.errors > 0 {
        let fact = if tests.failed > 0 {
            format!("{} FAILED OF {}", tests.failed, all)
        } else {
            format!("{} SUITE{} DID NOT RUN", tests.errors, if tests.errors == 1 { "" } else { "S" })
        };
        magus(labels::BALTHASAR, 2, Vote::Reject, fact)
    } else if tests.ran > 0 {
        magus(labels::BALTHASAR, 2, Vote::Approve, format!("{}/{} PASSED", tests.passed, tests.passed))
    } else {
        magus(labels::BALTHASAR, 2, Vote::Abstain, "NO TEST RUN".into())
    };
    magus.causes = tests.failing.clone();
    if magus.causes.is_empty() && tests.errors > 0 {
        magus.causes.push("errors".into());
    }
    magus.share = share(tests.failed.max(tests.errors), all.max(tests.errors));
    magus
}

/// CASPER·3: does it run well, the database too.
fn casper(facts: &Facts) -> Magus {
    let apps = &facts.apps;
    let running: Vec<&AppFacts> = apps.iter().filter(|app| app.running).collect();
    let up = running.iter().filter(|app| app.up).count();
    let crashed: Vec<&AppFacts> = apps.iter().filter(|app| app.crashed).collect();
    let breached: Vec<&AppFacts> = apps.iter().filter(|app| app.breached).collect();
    let db = &facts.database;
    let starting = running.iter().any(|app| !app.up);
    let mut causes: Vec<String> = crashed.iter().chain(&breached).map(|app| app.key.clone()).collect();
    let reason = if let Some(app) = crashed.first() {
        Some(format!("CRASHED · {}", app.name.to_uppercase()))
    } else if let Some(app) = breached.first() {
        Some(format!("HEALTH · {}", app.name.to_uppercase()))
    } else if let Some(failed) = &db.failed {
        causes.push(failed.clone());
        Some(failed.to_uppercase())
    } else if db.pending > 0 {
        causes.extend((0..db.pending).map(|at| format!("migration {at}")));
        Some(format!("{} PENDING MIGRATION{}", db.pending, if db.pending == 1 { "" } else { "S" }))
    } else if facts.new_errors && !running.is_empty() {
        causes.push("errors".into());
        Some("NEW ERRORS".into())
    } else {
        None
    };
    let mut magus = match reason {
        _ if starting || db.busy => magus(labels::CASPER, 3, Vote::Deciding, "STARTING".into()),
        Some(reason) => magus(labels::CASPER, 3, Vote::Reject, reason),
        None if up > 0 => magus(labels::CASPER, 3, Vote::Approve, format!("{up}/{} UP", running.len())),
        None => magus(labels::CASPER, 3, Vote::Abstain, "NOTHING RUNNING".into()),
    };
    if magus.vote == Vote::Reject {
        magus.share = share(causes.len(), apps.len().max(causes.len()));
        magus.causes = causes;
    }
    magus
}

/// One app's own vote: its build, its tests, its health.
pub fn app_vote(app: &AppFacts) -> (Vote, String) {
    if app.building || app.testing || (app.running && !app.up) {
        let doing = if app.building {
            "BUILDING"
        } else if app.testing {
            "TESTING"
        } else {
            "STARTING"
        };
        return (Vote::Deciding, doing.into());
    }
    if app.build_failed {
        return (Vote::Reject, "BUILD FAILED".into());
    }
    if app.crashed {
        return (Vote::Reject, "CRASHED".into());
    }
    if app.failed > 0 {
        return (Vote::Reject, format!("{} FAILED OF {}", app.failed, app.failed + app.passed));
    }
    if app.breached {
        return (Vote::Reject, "HEALTH BREACHED".into());
    }
    if app.up {
        let tests = if app.passed > 0 { format!(" · {} PASSED", app.passed) } else { String::new() };
        return (Vote::Approve, format!("UP{tests}"));
    }
    if app.passed > 0 {
        return (Vote::Approve, format!("{}/{} PASSED", app.passed, app.passed));
    }
    if app.built {
        return (Vote::Approve, "BUILT".into());
    }
    (Vote::Abstain, "STOPPED".into())
}

fn app_magus(app: &AppFacts, number: usize) -> Magus {
    let (vote, fact) = app_vote(app);
    let mut causes = app.failing.clone();
    if causes.is_empty() && vote == Vote::Reject {
        causes.push(app.key.clone());
    }
    let share = if app.failed > 0 { share(app.failed, app.failed + app.passed) } else { share(causes.len(), 1) };
    Magus {
        name: app.name.to_uppercase(),
        number,
        vote,
        fact,
        causes,
        share: if vote == Vote::Reject { share } else { 0.0 },
        app: Some(app.key.clone()),
        ..Magus::default()
    }
}

/// The worst of some votes: a rejection, else one deciding, else an approval; none voting abstains.
fn worst(votes: impl Iterator<Item = Vote>) -> Vote {
    let votes: Vec<Vote> = votes.collect();
    [Vote::Reject, Vote::Deciding, Vote::Approve].into_iter().find(|vote| votes.contains(vote)).unwrap_or_default()
}

/// The clusters past six apps (and in the compact layout past three): one per side, its apps a row each.
pub fn clusters(facts: &Facts) -> Vec<Magus> {
    Side::ALL
        .iter()
        .enumerate()
        .map(|(at, side)| {
            let apps: Vec<&AppFacts> = facts.apps.iter().filter(|app| app.side == *side).collect();
            let rows: Vec<(String, Vote)> = apps.iter().map(|app| (app.name.to_uppercase(), app_vote(app).0)).collect();
            let vote = worst(rows.iter().map(|(_, vote)| *vote));
            let against = rows.iter().filter(|(_, vote)| *vote == Vote::Reject).count();
            let fact = format!("{} APP{} · {against} AGAINST", rows.len(), if rows.len() == 1 { "" } else { "S" });
            let causes: Vec<String> = apps
                .iter()
                .filter(|app| app_vote(app).0 == Vote::Reject)
                .flat_map(|app| if app.failing.is_empty() { vec![app.key.clone()] } else { app.failing.clone() })
                .collect();
            Magus {
                name: side.name().into(),
                number: at + 1,
                vote,
                fact,
                share: if vote == Vote::Reject { share(against, rows.len()) } else { 0.0 },
                causes,
                rows,
                offline: apps.is_empty(),
                ..Magus::default()
            }
        })
        .collect()
}

/// The panels for `deal`: the three magi, or the apps (spare ones offline up to three), or the clusters.
pub fn panels(facts: &Facts, deal: Deal) -> Vec<Magus> {
    match deal {
        Deal::Statements => vec![melchior(facts), balthasar(facts), casper(facts)],
        Deal::Apps if facts.apps.len() > SIX => clusters(facts),
        Deal::Apps => {
            let mut panels: Vec<Magus> =
                facts.apps.iter().enumerate().map(|(at, app)| app_magus(app, at + 1)).collect();
            while panels.len() < 3 {
                let number = panels.len() + 1;
                panels.push(Magus {
                    name: labels::OFFLINE.into(),
                    number,
                    fact: labels::OFFLINE.into(),
                    offline: true,
                    ..Magus::default()
                });
            }
            panels
        }
    }
}

/// The most apps that get a panel each.
pub const SIX: usize = 6;

/// The verdict of some panels (spare ones don't vote).
pub fn verdict(panels: &[Magus]) -> Verdict {
    let voting: Vec<&Magus> = panels.iter().filter(|magus| !magus.offline).collect();
    if voting.iter().any(|magus| magus.vote == Vote::Deciding) {
        return Verdict::Deliberating;
    }
    let approve = voting.iter().filter(|magus| magus.vote == Vote::Approve).count();
    let against: Vec<String> =
        voting.iter().filter(|magus| magus.vote == Vote::Reject).map(|magus| magus.name.clone()).collect();
    match (approve, against.len()) {
        (0, 0) => Verdict::Standby,
        (_, 0) => Verdict::AllGreen,
        (approve, reject) if approve > reject => {
            Verdict::Majority { approve, voted: approve + reject, dissent: against }
        }
        _ => Verdict::Rejected,
    }
}

/// Screen A's board.
pub fn board(facts: &Facts, deal: Deal) -> Board {
    let magi = panels(facts, deal);
    let verdict = verdict(&magi);
    let appeal = magi.iter().any(|magus| magus.vote == Vote::Reject);
    let statements = panels(facts, Deal::Statements);
    let priority = statements.iter().map(|magus| magus.vote.letter()).collect();
    let tests = &facts.tests;
    let failures = if tests.failed > 0 { tests.failed } else { magi.iter().map(|magus| magus.causes.len()).sum() };
    let code = if appeal { failures } else { tests.passed + tests.failed + tests.skipped };
    Board { magi, verdict, code, priority, appeal }
}

/// A suite in the run, for the time left: whether it runs or waits, how long it should take, how long it has run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phase {
    pub running: bool,
    pub estimate: Option<f64>,
    pub elapsed: f64,
}

/// The run's time left in seconds - below zero past the estimate - from the suites running and waiting (a suite
/// without a history takes the others' average); none when nothing runs or nothing is known.
pub fn remaining(phases: &[Phase]) -> Option<f64> {
    if phases.is_empty() {
        return None;
    }
    let known: Vec<f64> = phases.iter().filter_map(|phase| phase.estimate).collect();
    if known.is_empty() {
        return None;
    }
    let average = known.iter().sum::<f64>() / known.len() as f64;
    let left = phases
        .iter()
        .map(|phase| {
            let estimate = phase.estimate.unwrap_or(average);
            if phase.running { estimate - phase.elapsed } else { estimate }
        })
        .sum();
    Some(left)
}

/// How long a suite should take: its tests' last times, else its last run's.
pub fn estimate(controller: &Controller, suite: &Suite) -> Option<f64> {
    let history = controller.test_history.suite(&suite.key);
    let ms: u64 = history
        .map_or(0, |history| history.ms.values().filter_map(|times| times.last()).map(|ms| u64::from(*ms)).sum());
    if ms > 0 {
        return Some(ms as f64 / 1000.0);
    }
    (suite.seconds > 0.0).then_some(suite.seconds)
}

/// The suites running and waiting, as [`remaining`] takes them.
pub fn phases(controller: &Controller, now: Instant) -> Vec<Phase> {
    controller
        .suites
        .iter()
        .flatten()
        .filter(|suite| suite.is_active())
        .map(|suite| Phase {
            running: suite.status == SuiteStatus::Running,
            estimate: estimate(controller, suite),
            elapsed: suite.started.map_or(0.0, |started| now.saturating_duration_since(started).as_secs_f64()),
        })
        .collect()
}

/// When the test run began: its first suite's start.
pub fn run_started(controller: &Controller) -> Option<Instant> {
    controller.test_run_started().or_else(|| {
        let active = controller.suites.iter().flatten().filter(|suite| suite.is_active());
        active.filter_map(|suite| suite.started).min()
    })
}

/// A suite's side by its name and runner: e2e, else backend (.NET, a command app's) or frontend.
pub fn suite_arm(suite: &Suite) -> usize {
    let name = suite.name.to_lowercase();
    if ["e2e", "playwright", "cypress", "end-to-end"].iter().any(|word| name.contains(word)) {
        2
    } else if suite.runner.backend() {
        0
    } else {
        1
    }
}

/// The side an app is on: .NET the backend, a frontend's traits the frontend.
pub fn side(app: &lazyrunner_core::profile::App) -> Side {
    if matches!(app.kind, lazyrunner_core::profile::AppKind::Dotnet { .. }) {
        Side::Backend
    } else if app.traits().frontend {
        Side::Frontend
    } else {
        Side::Other
    }
}

/// What the magi know, read from the controller and the screen.
pub fn gather(ui: &Ui, controller: &Controller) -> Facts {
    let suites: Vec<&Suite> = controller.suites.iter().flatten().collect();
    let failing = |suite: &Suite| -> Vec<String> {
        suite.tests.iter().filter(|test| test.outcome == Outcome::Failed).map(|test| test.name.clone()).collect()
    };
    let building = controller.building.as_ref().map(|job| job.key.clone());
    let apps = controller
        .apps
        .iter()
        .zip(&controller.states)
        .map(|(app, state)| {
            let own: Vec<&&Suite> = suites.iter().filter(|suite| suite.app.as_deref() == Some(&app.key)).collect();
            let crashed = matches!(&state.status, AppStatus::Exited(code) if *code != Some(0))
                || matches!(state.status, AppStatus::Error(_));
            AppFacts {
                key: app.key.clone(),
                name: app.name.clone(),
                side: side(app),
                building: building.as_deref() == Some(app.key.as_str()) || controller.build_queue.contains(&app.key),
                build_failed: controller.failed_build_errors.contains_key(&app.key),
                built: state.generation > 0 || controller.build_runs.get(&app.key).is_some_and(|run| run.ok.is_some()),
                passed: own.iter().map(|suite| suite.passed).sum(),
                failed: own.iter().map(|suite| suite.failed).sum(),
                testing: own.iter().any(|suite| suite.is_active()),
                failing: own.iter().flat_map(|suite| failing(suite)).collect(),
                running: state.is_running(),
                up: state.is_up(),
                crashed,
                breached: controller.health.of(&app.key).any(|breach| breach.alert()),
            }
        })
        .collect();
    let totals = controller.test_totals();
    let tests = Tests {
        passed: totals.passed,
        failed: totals.failed,
        skipped: totals.skipped,
        errors: totals.errors,
        ran: totals.ran,
        running: controller.tests_active(),
        failing: suites.iter().flat_map(|suite| failing(suite)).collect(),
    };
    Facts {
        project: controller.project.name.clone(),
        branch: controller.branch.clone(),
        watching: controller.setting(Toggle::RestartOnCodeChange) || !controller.test_watch.suites.is_empty(),
        building: controller.building.is_some() || !controller.build_queue.is_empty(),
        apps,
        tests,
        database: database(controller),
        new_errors: super::super::seen::new_problem_errors(ui),
    }
}

/// A fingerprint of everything [`gather`] reads (and the deal): while it stays, so do the facts and the board, and a
/// frame needn't read them again.
pub fn fingerprint(ui: &Ui, controller: &Controller, deal: Deal) -> u64 {
    let mut hasher = DefaultHasher::new();
    let h = &mut hasher;
    (deal == Deal::Apps).hash(h);
    (&controller.project.name, &controller.branch).hash(h);
    controller.setting(Toggle::RestartOnCodeChange).hash(h);
    controller.test_watch.suites.len().hash(h);
    controller.tests_active().hash(h);
    for suite in controller.suites.iter().flatten() {
        (&suite.key, &suite.app, discriminant(&suite.status)).hash(h);
        (suite.passed, suite.failed, suite.skipped, suite.tests.len(), suite.last_run.is_some()).hash(h);
    }
    for (app, state) in controller.apps.iter().zip(&controller.states) {
        let code = if let AppStatus::Exited(code) = state.status { code } else { None };
        (&app.key, discriminant(&state.status), code, state.generation, state.is_running(), state.is_up()).hash(h);
        controller.health.of(&app.key).any(|breach| breach.alert()).hash(h);
        controller.build_runs.get(&app.key).map(|run| run.ok.is_some()).hash(h);
        controller.failed_build_errors.contains_key(&app.key).hash(h);
    }
    controller.building.as_ref().map(|job| &job.key).hash(h);
    controller.build_queue.hash(h);
    let db = database(controller);
    (db.pending, db.busy, db.failed).hash(h);
    super::super::seen::new_problem_errors(ui).hash(h);
    hasher.finish()
}

fn database(controller: &Controller) -> Database {
    let contexts = controller.contexts.iter().flatten();
    let pending = contexts.clone().map(|context| context.pending().len()).sum();
    let busy = contexts.clone().any(|context| {
        matches!(context.status, ContextStatus::Queued | ContextStatus::Loading | ContextStatus::Migrating)
    }) || controller.pull.as_ref().is_some_and(|pull| pull.ended.is_none());
    let update = contexts
        .filter_map(|context| context.run.as_ref()?.ended.as_ref()?.1.as_ref().map(|_| context.name.clone()))
        .next()
        .map(|name| format!("UPDATE FAILED · {name}"));
    let pull = controller
        .pull
        .as_ref()
        .filter(|pull| pull.error.is_some() && !pull.cancelled)
        .map(|pull| format!("PULL FAILED · {}", pull.database));
    Database { pending, busy, failed: update.or(pull) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(key: &str) -> AppFacts {
        AppFacts { key: key.into(), name: key.into(), ..AppFacts::default() }
    }

    fn up(key: &str) -> AppFacts {
        AppFacts { built: true, running: true, up: true, ..app(key) }
    }

    fn green() -> Facts {
        Facts {
            apps: vec![up("orders"), up("billing")],
            tests: Tests { passed: 214, ran: 4, ..Tests::default() },
            ..Facts::default()
        }
    }

    fn votes(board: &Board) -> Vec<Vote> {
        board.magi.iter().map(|magus| magus.vote).collect()
    }

    #[test]
    fn all_three_approve_all_green() {
        let board = board(&green(), Deal::Statements);
        assert_eq!(votes(&board), [Vote::Approve; 3]);
        assert_eq!((board.verdict.clone(), board.priority.as_str(), board.code), (Verdict::AllGreen, "AAA", 214));
        assert_eq!(board.magi[1].fact, "214/214 PASSED");
        assert_eq!(board.magi[2].fact, "2/2 UP");
    }

    #[test]
    fn one_rejects_a_majority_naming_the_dissenter_two_reject_rejected() {
        let mut facts = green();
        facts.tests.failed = 3;
        facts.tests.failing = vec!["A".into(), "B".into(), "C".into()];
        let board = board(&facts, Deal::Statements);
        let dissent = vec![labels::BALTHASAR.to_string()];
        assert_eq!(board.verdict, Verdict::Majority { approve: 2, voted: 3, dissent });
        assert!(board.appeal && board.code == 3 && board.priority == "AXA");
        assert_eq!(board.magi[1].share, LEAST_SHARE, "3 of 217 is less than the least share");
        facts.apps[0].build_failed = true;
        assert_eq!(super::board(&facts, Deal::Statements).verdict, Verdict::Rejected);
    }

    #[test]
    fn a_magi_without_data_doesnt_vote_and_none_at_all_is_standby() {
        assert_eq!(board(&Facts::default(), Deal::Statements).verdict, Verdict::Standby);
        let facts = Facts { tests: Tests { passed: 5, ran: 1, ..Tests::default() }, ..Facts::default() };
        let board = board(&facts, Deal::Statements);
        assert_eq!(votes(&board), [Vote::Abstain, Vote::Approve, Vote::Abstain]);
        assert_eq!((board.verdict, board.priority.as_str()), (Verdict::AllGreen, "-A-"));
    }

    #[test]
    fn anything_running_deliberates() {
        let mut facts = green();
        facts.tests.running = true;
        assert_eq!(board(&facts, Deal::Statements).verdict, Verdict::Deliberating);
        let mut facts = green();
        facts.building = true;
        assert_eq!(board(&facts, Deal::Statements).magi[0].vote, Vote::Deciding);
    }

    #[test]
    fn casper_rejects_pending_migrations_a_failed_pull_a_crash_or_a_breach() {
        type Change = fn(&mut Facts);
        let cases: [(&str, Change); 4] = [
            ("2 PENDING MIGRATIONS", |facts| facts.database.pending = 2),
            ("PULL FAILED · SHOP", |facts| facts.database.failed = Some("PULL FAILED · SHOP".into())),
            ("CRASHED · BILLING", |facts| facts.apps[1].crashed = true),
            ("HEALTH · ORDERS", |facts| facts.apps[0].breached = true),
        ];
        for (fact, change) in cases {
            let mut facts = green();
            change(&mut facts);
            let casper = &board(&facts, Deal::Statements).magi[2];
            assert_eq!((casper.vote, casper.fact.as_str()), (Vote::Reject, fact));
            assert!(!casper.causes.is_empty() && casper.share >= LEAST_SHARE);
        }
        let mut facts = green();
        facts.database.busy = true;
        assert_eq!(board(&facts, Deal::Statements).magi[2].vote, Vote::Deciding, "a pull or a check under way");
    }

    #[test]
    fn by_app_up_to_three_spares_go_offline_four_to_six_a_panel_each_past_that_clusters() {
        let mut facts = green();
        let three = panels(&facts, Deal::Apps);
        assert_eq!(three.len(), 3);
        assert!(three[2].offline && three[2].name == labels::OFFLINE);
        assert_eq!(verdict(&three), Verdict::AllGreen, "a spare panel doesn't vote");

        facts.apps = (0..5).map(|at| up(&format!("app{at}"))).collect();
        facts.apps[4].failed = 1;
        let five = panels(&facts, Deal::Apps);
        assert_eq!(five.len(), 5);
        assert_eq!(verdict(&five), Verdict::Majority { approve: 4, voted: 5, dissent: vec!["APP4".into()] });

        facts.apps = (0..8).map(|at| up(&format!("app{at}"))).collect();
        for (at, side) in [Side::Backend, Side::Backend, Side::Frontend].into_iter().enumerate() {
            facts.apps[at].side = side;
        }
        facts.apps[7].crashed = true;
        let sides = panels(&facts, Deal::Apps);
        assert_eq!(sides.len(), 3, "clusters by side");
        assert_eq!((sides[0].rows.len(), sides[1].rows.len(), sides[2].rows.len()), (2, 1, 5));
        assert_eq!(sides[2].vote, Vote::Reject, "a cluster votes with its worst app");
        assert_eq!(verdict(&sides), Verdict::Majority { approve: 2, voted: 3, dissent: vec!["OTHER".into()] });
    }

    #[test]
    fn the_time_left_counts_down_and_below_zero_past_the_estimate() {
        let phase = |running, estimate, elapsed| Phase { running, estimate, elapsed };
        assert_eq!(remaining(&[]), None);
        assert_eq!(remaining(&[phase(true, None, 3.0)]), None, "nothing known");
        assert_eq!(remaining(&[phase(true, Some(10.0), 4.0), phase(false, Some(5.0), 0.0)]), Some(11.0));
        assert_eq!(remaining(&[phase(true, Some(10.0), 4.0), phase(false, None, 0.0)]), Some(16.0), "the average");
        assert_eq!(remaining(&[phase(true, Some(2.0), 5.0)]), Some(-3.0), "past it");
    }
}
