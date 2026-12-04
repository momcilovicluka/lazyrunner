//! What moves in MAGI mode, and since when: the title card, the opening (screen A's, or screen B's own), a magi
//! picked, votes flipping, the verdict's split-flap and stamp, a panel's shake at its first failure, the mosaic, the
//! switch between the screens, the red pulses on the rings, the PATTERN banners and the power-down. Every one is drawn every frame while it moves; with reduced motion (or the tests' frozen
//! frames) none moves and each shows as it ends.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::alert::Alerts;
use super::mosaic::Growth;
use super::verdict::{Board, Verdict, Vote};

/// The title card before the opening.
pub const TITLE: Duration = Duration::from_millis(1200);
/// Screen B opened straight onto: the rings rippling out, the arms unfolding, the corner boxes typing in.
pub const OPENING: Duration = Duration::from_millis(600);
/// The opening: scan lines and the system typing in, each panel traced, then the colour flooding from the hub.
pub const BOOT: Duration = Duration::from_millis(1400);
pub const SCAN: Duration = Duration::from_millis(500);
pub const TRACE: Duration = Duration::from_millis(600);
/// A magi picked: a bright dash runs round its edge once.
pub const PICK: Duration = Duration::from_millis(200);
/// A vote that changed: a white frame, then the new colour fading in; the verdict box flipping over to its word.
pub const FLASH: Duration = Duration::from_millis(40);
pub const FLIP: Duration = Duration::from_millis(300);
/// All green: `終了` stamping in, a glint along the bars.
pub const STAMP: Duration = Duration::from_millis(500);
/// The first failure shakes its panel a cell and back.
pub const SHAKE: Duration = Duration::from_millis(160);
/// `審議中` blinking, the bars passing a pulse round.
pub const BLINK: Duration = Duration::from_millis(1200);
pub const PASS: Duration = Duration::from_millis(400);
/// The panels sliding into the hub and the star unfolding out of it (and back).
pub const SWITCH: Duration = Duration::from_millis(400);
/// Screen B's arms folding into the hub and out into their new slots.
pub const RESLOT: Duration = Duration::from_millis(400);
/// A red pulse running out along the rings from a suite that failed.
pub const PULSE: Duration = Duration::from_millis(900);
/// A PATTERN banner across the top.
pub const ALERT: Duration = Duration::from_millis(2000);
/// The power-down.
pub const CLOSE: Duration = Duration::from_millis(500);

/// The two screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// Screen A: the verdict (定期検診).
    Check,
    /// Screen B: the defense screen, over the Tests screen.
    Defense,
}

/// A panel's vote as last drawn, and its last change: from what, when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub vote: Vote,
    pub before: Vote,
    pub at: Option<Instant>,
}

#[derive(Clone, Debug, Default)]
pub struct Moves {
    /// The title card, and screen B's own opening.
    pub title: Option<Instant>,
    pub opening: Option<Instant>,
    pub boot: Option<Instant>,
    pub picked: Option<Instant>,
    pub votes: HashMap<String, Change>,
    /// The verdict's word as last drawn, the one before, and when it changed.
    pub word: Option<(String, String, Instant)>,
    /// When the verdict last turned all green.
    pub stamp: Option<Instant>,
    pub shaken: HashMap<String, Instant>,
    pub mosaic: Growth,
    /// The screen being switched to, since when.
    pub switch: Option<(Face, Instant)>,
    /// The power-down, and the screen it ends.
    pub closing: Option<(Face, Instant)>,
    /// Red pulses: from which suite, since when; each suite's failures as last seen.
    pub pulses: Vec<(String, Instant)>,
    pub failures: HashMap<String, usize>,
    /// The PATTERN banners, one after another.
    pub alerts: Alerts,
}

/// How far a motion `length` long that began `at` has got, 0 to 1 (1 when there is none, or nothing moves).
pub fn progress(at: Option<Instant>, length: Duration, now: Instant, still: bool) -> f64 {
    match at {
        Some(at) if !still => (now.saturating_duration_since(at).as_secs_f64() / length.as_secs_f64()).min(1.0),
        _ => 1.0,
    }
}

/// Whether `at` is less than `length` ago.
pub fn within(at: Option<Instant>, length: Duration, now: Instant) -> bool {
    at.is_some_and(|at| now.saturating_duration_since(at) < length)
}

/// Screen B's own opening `t` of the way (0 to 1): how far the rings and the arms are out, and how much of the corner
/// boxes' text is typed - one after the other, overlapping a little.
pub fn opening(t: f64) -> (f64, f64, f64) {
    let part = |from: f64, to: f64| ((t - from) / (to - from)).clamp(0.0, 1.0);
    (ease(part(0.0, 0.45)), ease(part(0.25, 0.7)), part(0.6, 1.0))
}

/// Eased: slow out of the start, slow into the end.
pub fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Moves {
    /// This frame's board: votes that changed flash and shake, a new verdict flips, all green stamps. The first board
    /// seen just sets what was.
    pub fn note(&mut self, board: &Board, word: &str, now: Instant) {
        let first = self.votes.is_empty() && self.word.is_none();
        for magus in &board.magi {
            let entry = self.votes.entry(magus.name.clone()).or_insert(Change {
                vote: magus.vote,
                before: magus.vote,
                at: None,
            });
            if entry.vote != magus.vote {
                if magus.vote == Vote::Reject {
                    self.shaken.insert(magus.name.clone(), now);
                }
                *entry = Change { vote: magus.vote, before: entry.vote, at: Some(now) };
            }
        }
        let before = self.word.as_ref().map(|(word, ..)| word.clone());
        if before.as_deref() != Some(word) {
            let at = if first { now.checked_sub(FLIP).unwrap_or(now) } else { now };
            self.word = Some((word.to_string(), before.unwrap_or_default(), at));
            if board.verdict == Verdict::AllGreen && !first {
                self.stamp = Some(now);
            }
        }
    }

    /// A panel's vote change: how far it has faded to its new colour, and whether it shows white this frame.
    pub fn fade(&self, name: &str, now: Instant, still: bool) -> (Option<Vote>, f64, bool) {
        let Some(change) = self.votes.get(name).filter(|change| change.at.is_some() && !still) else {
            return (None, 1.0, false);
        };
        let at = change.at.unwrap_or(now);
        let since = now.saturating_duration_since(at);
        if since < FLASH {
            return (Some(change.before), 0.0, true);
        }
        let faded = (since - FLASH).as_secs_f64() / (FLIP - FLASH).as_secs_f64();
        (Some(change.before), faded.min(1.0), false)
    }

    /// A panel's sideways shake, in cells.
    pub fn shake(&self, name: &str, now: Instant, still: bool) -> i32 {
        match self.shaken.get(name) {
            Some(at) if !still && now.saturating_duration_since(*at) < SHAKE / 2 => 1,
            Some(at) if !still && now.saturating_duration_since(*at) < SHAKE => -1,
            _ => 0,
        }
    }

    /// Whether anything here still moves.
    pub fn moving(&self, now: Instant) -> bool {
        within(self.title, TITLE, now)
            || within(self.opening, OPENING, now)
            || within(self.boot, BOOT, now)
            || within(self.picked, PICK, now)
            || self.votes.values().any(|change| within(change.at, FLIP, now))
            || self.word.as_ref().is_some_and(|(_, _, at)| within(Some(*at), FLIP, now))
            || within(self.stamp, STAMP, now)
            || self.shaken.values().any(|at| within(Some(*at), SHAKE, now))
            || self.mosaic.moving(now)
            || self.switch.is_some_and(|(_, at)| within(Some(at), SWITCH, now))
            || self.closing.is_some_and(|(_, at)| within(Some(at), CLOSE, now))
            || self.pulses.iter().any(|(_, at)| within(Some(*at), PULSE, now))
            || self.alerts.moving()
    }

    /// Forgets what's over.
    pub fn settle(&mut self, now: Instant) {
        self.pulses.retain(|(_, at)| within(Some(*at), PULSE, now));
        self.shaken.retain(|_, at| within(Some(*at), SHAKE, now));
        if !within(self.boot, BOOT, now) {
            self.boot = None;
        }
        if !within(self.opening, OPENING, now) {
            self.opening = None;
        }
        self.alerts.settle(now);
        if self.switch.is_some_and(|(_, at)| !within(Some(at), SWITCH, now)) {
            self.switch = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::magi::verdict::Magus;

    fn board(vote: Vote) -> Board {
        let magus = Magus { name: "BALTHASAR".into(), vote, ..Magus::default() };
        let verdict = if vote == Vote::Approve { Verdict::AllGreen } else { Verdict::Rejected };
        Board { magi: vec![magus], verdict, code: 0, priority: String::new(), appeal: false }
    }

    #[test]
    fn a_vote_that_turns_flashes_fades_and_shakes_once_the_first_board_only_sets_what_was() {
        let start = Instant::now();
        let mut moves = Moves::default();
        moves.note(&board(Vote::Approve), "終了", start);
        assert_eq!(moves.fade("BALTHASAR", start, false), (None, 1.0, false), "nothing moves at first");
        assert!(moves.stamp.is_none() && !moves.moving(start));

        let later = start + Duration::from_secs(1);
        moves.note(&board(Vote::Reject), "否決", later);
        assert_eq!(moves.fade("BALTHASAR", later, false), (Some(Vote::Approve), 0.0, true), "white for a frame");
        assert_eq!(moves.shake("BALTHASAR", later, false), 1);
        assert_eq!(moves.shake("BALTHASAR", later, true), 0, "not with reduced motion");
        assert_eq!(moves.fade("BALTHASAR", later + FLIP, false).1, 1.0);
        moves.note(&board(Vote::Approve), "終了", later + FLIP);
        assert_eq!(moves.stamp, Some(later + FLIP), "all green again stamps");
        assert!(moves.moving(later + FLIP) && !moves.moving(later + FLIP * 4));
    }
}
