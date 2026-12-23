//! The bursts a worktree remembers (#121), in `bursts.json` in its own state: an endpoint's last one and the baseline
//! `m` marked, so the next one is compared with both. One that was stopped, or that nothing answered, isn't kept.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::burst_figures::Ending;
use super::burst_summary::Summary;

pub const FILE: &str = "bursts.json";
/// The endpoints it remembers: past this many the ones not sent for longest go, those with a baseline last.
const MOST_ENDPOINTS: usize = 200;

/// What's kept of an endpoint.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<Summary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<Summary>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Bursts(BTreeMap<String, Kept>);

/// An endpoint of an app: `orders GET /api/orders/{id}`.
fn key(app: &str, summary: &Summary) -> String {
    format!("{app} {} {}", summary.method, summary.endpoint)
}

/// Whether a burst says enough to compare the next one with.
pub fn worth_keeping(summary: &Summary) -> bool {
    summary.ending != Ending::Stopped && summary.latency.is_some()
}

impl Bursts {
    pub fn load(dir: &Path) -> Self {
        let saved = crate::json::read(&dir.join(FILE));
        saved.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        crate::config::write(&dir.join(FILE), &serde_json::to_value(self)?)
    }

    /// What's kept of the endpoint a burst was of.
    pub fn of(&self, app: &str, summary: &Summary) -> Kept {
        self.0.get(&key(app, summary)).cloned().unwrap_or_default()
    }

    /// With `summary` as its endpoint's last burst.
    pub fn with_last(&self, app: &str, summary: &Summary) -> Self {
        let kept = Kept { last: Some(summary.clone()), ..self.of(app, summary) };
        self.with(key(app, summary), kept)
    }

    /// With `baseline` as its endpoint's; none takes it off.
    pub fn with_baseline(&self, app: &str, summary: &Summary, baseline: Option<Summary>) -> Self {
        self.with(key(app, summary), Kept { baseline, ..self.of(app, summary) })
    }

    fn with(&self, key: String, kept: Kept) -> Self {
        let mut all = self.0.clone();
        all.insert(key.clone(), kept);
        while all.len() > MOST_ENDPOINTS {
            let age = |kept: &Kept| (kept.baseline.is_some(), kept.last.as_ref().map(|last| last.at));
            let oldest = all.iter().filter(|(each, _)| **each != key).min_by_key(|(_, kept)| age(kept));
            let Some(oldest) = oldest.map(|(each, _)| each.clone()) else { break };
            all.remove(&oldest);
        }
        Self(all)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::run::burst::{Settings, Target};
    use crate::run::burst_figures::{Outcome, Tally};
    use crate::testing::TempDir;

    fn summary(path: &str, at: i64) -> Summary {
        let now = std::time::Instant::now();
        let mut tally = Tally::new(Settings::default(), 1);
        tally.open(now);
        tally.take(0, now);
        tally.record(0, Outcome::Answered(200), 10.0, now + Duration::from_millis(10));
        let target = Target { method: "GET".into(), url: format!("http://localhost:5001{path}"), ..Target::default() };
        let at = jiff::Timestamp::from_millisecond(at).unwrap();
        Summary::new(&target, Settings::default(), at, Ending::Complete, tally.figures(now))
    }

    #[test]
    fn an_endpoints_last_burst_and_baseline_are_read_back_whatever_its_arguments() {
        let temp = TempDir::new("bursts");
        let dir = temp.path();
        let (first, second) = (summary("/api/orders/1", 1), summary("/api/orders/2", 2));
        let bursts = Bursts::default().with_last("orders", &first).with_baseline("orders", &first, Some(first.clone()));
        bursts.with_last("orders", &second).save(dir).unwrap();
        let read = Bursts::load(dir).of("orders", &first);
        assert_eq!((read.last, read.baseline), (Some(second.clone()), Some(first.clone())));
        assert_eq!(Bursts::load(dir).of("billing", &first), Kept::default(), "another app's");
        let without = Bursts::load(dir).with_baseline("orders", &first, None);
        assert_eq!(without.of("orders", &first).baseline, None);
        assert_eq!(Bursts::load(&dir.join("nowhere")), Bursts::default());
    }

    #[test]
    fn a_stopped_burst_or_one_nothing_answered_isnt_worth_keeping() {
        let whole = summary("/api/orders", 1);
        assert!(worth_keeping(&whole));
        assert!(!worth_keeping(&Summary { ending: Ending::Stopped, ..whole.clone() }));
        assert!(!worth_keeping(&Summary { latency: None, ..whole }));
    }

    #[test]
    fn past_the_most_the_oldest_without_a_baseline_goes() {
        let marked = summary("/api/first", 0);
        let mut bursts = Bursts::default().with_last("a", &marked).with_baseline("a", &marked, Some(marked.clone()));
        for at in 0..MOST_ENDPOINTS {
            bursts = bursts.with_last("a", &summary(&format!("/api/p{}x", "y".repeat(at)), 10 + at as i64));
        }
        assert_eq!(bursts.0.len(), MOST_ENDPOINTS);
        assert!(bursts.of("a", &marked).baseline.is_some());
        assert_eq!(bursts.of("a", &summary("/api/px", 0)), Kept::default(), "the oldest");
    }
}
