//! What happened to the stack and when, for the views that lay time out (the requests heatmap, #122): an app started
//! or built, the branch or the worktree switched, a Health alert. The newest are kept while lazyrunner runs.

use std::collections::VecDeque;
use std::time::Instant;

use jiff::Timestamp;

/// The most moments kept.
const MAX_MOMENTS: usize = 500;

/// What kind of moment it is, the least telling first: where two share a column, the later one here shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Built,
    Started,
    Restarted,
    Branch,
    Worktree,
    BuildFailed,
    Alert,
}

impl Kind {
    /// Its name in the agent tools' answers.
    pub fn name(self) -> &'static str {
        match self {
            Self::Built => "built",
            Self::Started => "started",
            Self::Restarted => "restarted",
            Self::Branch => "branch",
            Self::Worktree => "worktree",
            Self::BuildFailed => "build_failed",
            Self::Alert => "alert",
        }
    }
}

/// One moment: when, by the clock and for its motion, what kind, the app it's about (its key) and what to say.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub at: Timestamp,
    pub seen: Instant,
    pub kind: Kind,
    pub app: Option<String>,
    pub text: String,
}

/// The moments so far, oldest first.
#[derive(Debug, Default)]
pub struct Moments {
    pub items: VecDeque<Moment>,
}

impl Moments {
    /// Keeps a moment that happens now; past the most kept, the oldest goes.
    pub fn note(&mut self, kind: Kind, app: Option<&str>, text: impl Into<String>, now: Instant) {
        if self.items.len() == MAX_MOMENTS {
            self.items.pop_front();
        }
        let (app, text) = (app.map(str::to_string), text.into());
        self.items.push_back(Moment { at: Timestamp::now(), seen: now, kind, app, text });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_moments_are_kept() {
        let mut moments = Moments::default();
        for number in 0..=MAX_MOMENTS {
            moments.note(Kind::Built, Some("orders"), format!("build {number}"), Instant::now());
        }
        assert_eq!(moments.items.len(), MAX_MOMENTS);
        assert_eq!(moments.items.front().map(|moment| moment.text.as_str()), Some("build 1"), "the oldest went");
    }

    #[test]
    fn an_alert_tells_more_than_a_build() {
        assert!(Kind::Alert > Kind::Restarted && Kind::Restarted > Kind::Built);
    }
}
