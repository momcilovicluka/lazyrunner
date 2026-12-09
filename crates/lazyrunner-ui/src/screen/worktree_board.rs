//! The worktree list as the agents' board (#36, 1.158.0): each row names the agents that called its lazyrunner in the
//! last 10 minutes with what each is doing now - `building Orders`, `testing 41/120`, `queued behind fix-login`,
//! `idle 3m` - and the header says how full the machine's run gate is: `runs 2/2 · 1 queued`. Another lazyrunner's
//! agents come from the registry, where it writes what they do at most once a second.
//!
//! It moves (not with reduced motion): an agent's status cross-fades as it changes, and `testing 41/120` has a thin
//! underline that glides as the tests go.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use lazyrunner_core::run::instances::{self, AgentCall};
use lazyrunner_core::run::{Controller, format_age};
use ratatui::style::{Color, Style};

use super::Ui;
use super::motion::ease;
use super::seg::{Seg, seg, styled};
use super::theme::C;

/// An agent's status cross-fades over this long; the progress underline glides over this long.
const CROSS_FADE: Duration = Duration::from_millis(120);
const GLIDE: Duration = Duration::from_millis(300);
const DARK: (u8, u8, u8) = (0, 0, 0);

/// What a row last showed of each agent (by its worktree and identity): the text, the one before and since when;
/// the progress underline's share, where it glides from, and since when.
#[derive(Debug, Default)]
pub struct Board {
    said: HashMap<String, (String, String, Instant)>,
    progress: HashMap<String, (f64, f64, Instant)>,
}

/// What an agent is doing, as the board says it: its words, its progress (done, expected) and whether a run of its
/// own runs.
pub struct Status {
    pub text: String,
    pub progress: Option<(u32, u32)>,
}

/// What agent `call` is doing: what of its own runs (this lazyrunner knows it; another wrote it to the registry),
/// else `idle 3m`.
pub fn status(controller: &Controller, call: &AgentCall, here: bool) -> Status {
    let doing = if here {
        controller.doing_for(Some(&call.identity)).map(|doing| (doing.text, doing.progress))
    } else {
        call.doing.clone().map(|text| (text, call.progress))
    };
    match doing {
        Some((text, progress)) => Status { text, progress },
        None => {
            let quiet = instances::now_secs().saturating_sub(call.at);
            Status { text: format!("idle {}", format_age(quiet as f64)), progress: None }
        }
    }
}

fn moving(ui: &Ui) -> bool {
    ui.motion.enabled && !ui.reduced_motion
}

/// A row's agents, noted before the rows are drawn: a status that changed starts its cross-fade, a progress that
/// moved its glide.
pub fn note(ui: &mut Ui, folder: &str, statuses: &[(String, Status)]) {
    let now = ui.now;
    for (identity, status) in statuses {
        let key = format!("{folder}\u{1}{identity}");
        let said = ui.board.said.entry(key.clone()).or_insert_with(|| (status.text.clone(), status.text.clone(), now));
        if said.0 != status.text && !same_kind(&said.0, &status.text) {
            *said = (status.text.clone(), std::mem::take(&mut said.0), now);
        } else {
            said.0.clone_from(&status.text);
        }
        if let Some((done, total)) = status.progress.filter(|(_, total)| *total > 0) {
            let share = f64::from(done) / f64::from(total);
            let glide = ui.board.progress.entry(key).or_insert((share, share, now));
            if (glide.0 - share).abs() > f64::EPSILON {
                *glide = (share, shown_share(glide, now), now);
            }
        }
    }
}

/// Whether two statuses are the same thing going on (`testing 41/120`, `testing 42/120`; `idle 3m`, `idle 4m`): the
/// count moves in place, without a cross-fade.
fn same_kind(before: &str, now: &str) -> bool {
    let word = |text: &str| text.split(' ').next().unwrap_or_default().to_string();
    word(before) == word(now) && matches!(word(now).as_str(), "testing" | "idle")
}

/// Where the underline is now, gliding from its last share to its new one.
fn shown_share(glide: &(f64, f64, Instant), now: Instant) -> f64 {
    let (to, from, since) = *glide;
    let gone = now.saturating_duration_since(since).as_secs_f64() / GLIDE.as_secs_f64();
    if gone >= 1.0 { to } else { from + (to - from) * ease(gone) }
}

/// `▸ claude-code: testing 41/120 `: an agent and what it's doing now, cross-fading from what it did, the tests done
/// underlined.
pub fn agent(ui: &Ui, folder: &str, who: &str, identity: &str, status: &Status) -> Vec<Seg> {
    let key = format!("{folder}\u{1}{identity}");
    let mut segs = vec![seg(format!("▸ {who}: "), C::Magenta)];
    let (text, before, since) =
        ui.board.said.get(&key).cloned().unwrap_or_else(|| (status.text.clone(), String::new(), ui.now));
    let gone = ui.now.saturating_duration_since(since).as_secs_f64() / CROSS_FADE.as_secs_f64();
    let color = if status.progress.is_some() { C::Yellow } else { tint(&text) };
    if moving(ui) && gone < 1.0 && !before.is_empty() {
        let (shown, share) = if gone < 0.5 { (before.clone(), 1.0 - gone * 2.0) } else { (text, gone * 2.0 - 1.0) };
        let shown_color = if gone < 0.5 { tint(&before) } else { color };
        segs.push(faded(ui, shown, shown_color, share));
        segs.push(seg(" ", C::Gray));
        return segs;
    }
    let share = match ui.board.progress.get(&key) {
        Some(glide) if status.progress.is_some() => Some(if moving(ui) { shown_share(glide, ui.now) } else { glide.0 }),
        _ => None,
    };
    match share {
        Some(share) => segs.extend(underlined(&status.text, share, color)),
        None => segs.push(seg(status.text.clone(), color)),
    }
    segs.push(seg(" ", C::Gray));
    segs
}

/// The status's colour: building and testing amber, waiting dim, idle grey.
fn tint(text: &str) -> C {
    match text.split(' ').next().unwrap_or_default() {
        "building" | "testing" => C::Yellow,
        "queued" => C::DarkYellow,
        _ => C::DarkGray,
    }
}

/// `text` with its first `share` of cells underlined: the progress of a test run.
fn underlined(text: &str, share: f64, color: C) -> Vec<Seg> {
    let chars: Vec<char> = text.chars().collect();
    let lit = ((share.clamp(0.0, 1.0) * chars.len() as f64).round() as usize).min(chars.len());
    let (done, rest): (String, String) = (chars[..lit].iter().collect(), chars[lit..].iter().collect());
    let mut done = seg(done, color);
    done.underline = true;
    vec![done, seg(rest, color)]
}

/// `text` in `color`, `share` of the way in from the background.
fn faded(ui: &Ui, text: String, color: C, share: f64) -> Seg {
    let Some(target) = ui.theme.rgb(color) else { return seg(text, color) };
    let from = ui.theme.background().unwrap_or(DARK);
    let share = share.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * share).round() as u8;
    styled(text, Style::new().fg(Color::Rgb(mix(from.0, target.0), mix(from.1, target.1), mix(from.2, target.2))))
}

/// The header's word on the machine's run gate: `runs 2/2 · 1 queued`, amber while runs wait.
pub fn gate(controller: &Controller) -> Seg {
    let gate = controller.machine_gate();
    let said = format!(" · {}", gate.said(controller.parallel_runs()));
    seg(said, if gate.queued.is_empty() { C::Gray } else { C::Yellow })
}

/// Whether a status cross-fades or an underline glides, while the list shows.
pub fn animating(ui: &Ui, _controller: &Controller) -> bool {
    let showing = matches!(ui.overlay, Some(super::Overlay::Worktrees { .. }));
    let since = |at: &Instant| ui.now.saturating_duration_since(*at);
    showing
        && moving(ui)
        && (ui.board.said.values().any(|(_, _, at)| since(at) < CROSS_FADE)
            || ui.board.progress.values().any(|(_, _, at)| since(at) < GLIDE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tests_done_are_underlined_and_a_count_moves_in_place() {
        let segs = underlined("testing 60/120", 0.5, C::Yellow);
        assert_eq!((segs[0].text.as_str(), segs[0].underline), ("testing", true));
        assert_eq!((segs[1].text.as_str(), segs[1].underline), (" 60/120", false));
        assert!(same_kind("testing 41/120", "testing 42/120"));
        assert!(same_kind("idle 3m", "idle 4m"));
        assert!(!same_kind("building Orders", "building Billing"));
        assert!(!same_kind("queued behind shop", "testing 0/120"));
    }
}
