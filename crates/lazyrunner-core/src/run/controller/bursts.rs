//! Bursts (#121) in the controller: where one is sent, the app's CPU and memory during it, and what this worktree
//! keeps of an endpoint's.

use super::Controller;
use crate::output::Hue;
use crate::run::burst_store::{Bursts, Kept, worth_keeping};
use crate::run::burst_summary::Summary;
use crate::run::requests::{self, Request};

impl Controller {
    /// Where a burst of `request` goes: its app, which has to run here, on its own port.
    pub fn burst_url(&self, request: &Request) -> Result<String, String> {
        let name = self.app(&request.app).map_or(request.app.as_str(), |app| app.name.as_str());
        if !self.is_running(&request.app) {
            return Err(format!("{name} isn't running - start it first"));
        }
        requests::local_url(request, self.port(&request.app)).ok_or_else(|| format!("{name}'s port isn't known"))
    }

    /// App `key`'s CPU (% of the machine) and memory (MB) as last measured.
    pub fn load_of(&self, key: &str) -> Option<(f32, f32)> {
        let state = self.states.iter().find(|state| state.key == key)?;
        Some((state.cpu?, state.memory_mb?))
    }

    /// What's kept of the endpoint a burst was of.
    pub fn bursts_of(&self, app: &str, summary: &Summary) -> Kept {
        Bursts::load(&self.own_dir).of(app, summary)
    }

    /// Keeps a burst as its endpoint's last one, when it says enough; what was kept before it.
    pub fn keep_burst(&mut self, app: &str, summary: &Summary) -> Kept {
        let bursts = Bursts::load(&self.own_dir);
        if worth_keeping(summary) {
            self.save_bursts(&bursts.with_last(app, summary));
        }
        bursts.of(app, summary)
    }

    /// `m`: a burst is its endpoint's baseline from now on, or none is when it was already.
    pub fn mark_burst(&mut self, app: &str, summary: &Summary) -> bool {
        let bursts = Bursts::load(&self.own_dir);
        let marked = bursts.of(app, summary).baseline.is_none_or(|baseline| baseline.at != summary.at);
        self.save_bursts(&bursts.with_baseline(app, summary, marked.then(|| summary.clone())));
        marked
    }

    fn save_bursts(&mut self, bursts: &Bursts) {
        if let Err(error) = bursts.save(&self.own_dir) {
            self.add_log(format!("Couldn't keep the burst: {error}"), Hue::Yellow);
        }
    }
}
