//! Tests that can't be built because the app they belong to runs, run in a target folder of their own instead
//! ([`crate::run::held_program`], #91).

use super::Controller;
use crate::metrics::tree_programs;
use crate::output::Hue;
use crate::run::held_program::{OwnTarget, held_program, is_held};

impl Controller {
    /// Suite `key`'s run ended because one of the running apps holds the program cargo had to replace: runs the same
    /// tests again in a folder of their own. False when it's anything else, or was in that folder already.
    pub(super) fn run_beside_app(&mut self, key: &str) -> bool {
        let Some(held) = self.suite(key).and_then(|suite| {
            let there = suite.runner.command()?.own_target.as_ref().is_some_and(|own| own.used);
            if there { None } else { held_program(&suite.lines) }
        }) else {
            return false;
        };
        let holds = |pid: u32| tree_programs(pid).iter().any(|program| is_held(&held, program));
        let Some(app) = self.apps.iter().find(|app| self.app_pid(&app.key).is_some_and(holds)) else { return false };
        let Some(own) = OwnTarget::new(&app.key, &held) else { return false };
        let (app, folder) = (app.name.clone(), own.folder());
        let shown = folder.strip_prefix(&self.root).unwrap_or(&folder).display().to_string();
        let first = if folder.is_dir() { "" } else { ". The first time that builds everything again" };
        let program = held.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Some(suite) = self.suite_mut(key) else { return false };
        let Some(tests) = suite.runner.command_mut() else { return false };
        tests.own_target = Some(own);
        suite.child = None;
        let name = suite.name.clone();
        self.add_log(
            format!(
                "↻ {name}'s tests run in a folder of their own, {shown}, until {app} stops: Windows can't replace \
                 {program} while it runs{first}"
            ),
            Hue::Yellow,
        );
        self.start_suite(key);
        true
    }

    /// Whether suite `key`'s next run builds in the folder of its own it once needed: while that app runs.
    pub(super) fn choose_target(&mut self, key: &str) {
        let own = self.suite(key).and_then(|suite| suite.runner.command()?.own_target.as_ref());
        let Some(app) = own.map(|own| own.app.clone()) else { return };
        let runs = self.app_pid(&app).is_some();
        let own = self.suite_mut(key).and_then(|suite| suite.runner.command_mut()?.own_target.as_mut());
        if let Some(own) = own {
            own.used = runs;
        }
    }

    /// The process app `key` runs as, here or outside lazyrunner.
    fn app_pid(&self, key: &str) -> Option<u32> {
        let state = self.states.iter().find(|state| state.key == key && state.is_running())?;
        let outside = state.external.as_ref().filter(|external| !external.gone).map(|external| external.pid);
        state.child.as_ref().map(|child| child.pid).or(outside)
    }
}
