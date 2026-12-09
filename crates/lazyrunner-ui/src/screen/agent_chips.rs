//! The agents in the panel's header (#36, 1.158.0): a chip for each agent that called this lazyrunner in the last 10
//! minutes - its name (`claude-code · reviewer`, without the worktree, which is this one), in a colour of its own
//! picked by its identity as a worktree's is by its path, and its last op; its dot pulses while a build or test run
//! of its own runs. Three at most, then `+2`. A click on one, or `Enter` with the pointer on it, shows that agent's
//! last 20 calls with their times and results.
//!
//! It moves (not with reduced motion): a new chip slides in from the right, a call flashes its chip once, and a chip
//! whose agent went quiet fades out.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use lazyrunner_core::run::{Controller, format_age};
use ratatui::style::{Color, Style};

use super::mouse::Target;
use super::overlays::boxed;
use super::seg::{Seg, ellipsis, on, pad, seg, styled};
use super::theme::C;
use super::worktrees::ACCENTS;
use super::{Overlay, Ui};

/// An agent quiet this long has no chip (it fades out over [`FADE`]).
pub const RECENT: Duration = Duration::from_secs(600);
const SLIDE: Duration = Duration::from_millis(150);
const SLIDE_CELLS: usize = 12;
const FLASH: Duration = Duration::from_millis(150);
const FADE: Duration = Duration::from_millis(400);
/// The dot of an agent whose run runs turns over this often.
const PULSE_STEP: u128 = 300;
/// The chips shown, then `+N`; the calls kept of each agent; a chip's name at most.
const SHOWN: usize = 3;
const KEPT_CALLS: usize = 20;
const NAME_CELLS: usize = 24;
const GAP: &str = "   ";
const INNER: usize = 76;
const FOOTER: &str = "← → another agent · Esc closes";
const OP_CELLS: usize = 22;
const DARK: (u8, u8, u8) = (0, 0, 0);

/// A call, as the overlay lists it: when (the clock), what, and how it went (a refusal's code).
#[derive(Clone, Debug)]
struct Call {
    clock: String,
    at: Instant,
    op: String,
    refused: Option<String>,
}

/// An agent that called: who, when first and last, when its chip last flashed, its last calls (the newest last).
#[derive(Clone, Debug)]
struct Agent {
    identity: String,
    first: Instant,
    last: Instant,
    flashed: Option<Instant>,
    calls: VecDeque<Call>,
}

/// The agents that called this lazyrunner, in the order they first did.
#[derive(Debug, Default)]
pub struct Chips {
    agents: Vec<Agent>,
}

/// An agent called `op`: refused with `refused`'s code, or answered. A `wait`'s poll keeps its chip without a flash
/// or a line in its calls.
pub fn called(ui: &mut Ui, identity: &str, op: &str, refused: Option<&str>, poll: bool) {
    let now = ui.now;
    let agents = &mut ui.agent_chips.agents;
    let at = match agents.iter().position(|agent| agent.identity == identity) {
        Some(at) if now.saturating_duration_since(agents[at].last) < RECENT + FADE => at,
        Some(at) => {
            agents.remove(at);
            agents.push(fresh(identity, now));
            agents.len() - 1
        }
        None => {
            agents.push(fresh(identity, now));
            agents.len() - 1
        }
    };
    let agent = &mut agents[at];
    agent.last = now;
    if poll {
        return;
    }
    agent.flashed = Some(now);
    let clock = jiff::ZonedDateTime::now().strftime(lazyrunner_core::time::CLOCK).to_string();
    agent.calls.push_back(Call { clock, at: now, op: op.to_string(), refused: refused.map(str::to_string) });
    while agent.calls.len() > KEPT_CALLS {
        agent.calls.pop_front();
    }
}

fn fresh(identity: &str, now: Instant) -> Agent {
    Agent { identity: identity.to_string(), first: now, last: now, flashed: None, calls: VecDeque::new() }
}

/// The agents that called in the last 10 minutes.
pub fn recent(ui: &Ui) -> Vec<String> {
    shown(ui).into_iter().filter(|agent| !quiet(ui, agent)).map(|agent| agent.identity.clone()).collect()
}

/// The agents with a chip: those that called lately, and those whose chip still fades.
fn shown(ui: &Ui) -> Vec<&Agent> {
    let fading = ui.motion.enabled && !ui.reduced_motion;
    let limit = if fading { RECENT + FADE } else { RECENT };
    ui.agent_chips.agents.iter().filter(|agent| ui.now.saturating_duration_since(agent.last) < limit).collect()
}

fn quiet(ui: &Ui, agent: &Agent) -> bool {
    ui.now.saturating_duration_since(agent.last) >= RECENT
}

/// An agent's name: its identity without this lazyrunner's worktree, cut to fit a chip.
pub fn name(controller: &Controller, identity: &str) -> String {
    let worktree = controller.root.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let parts: Vec<&str> = identity.split(" · ").filter(|part| *part != worktree).collect();
    let said = if parts.is_empty() { identity.to_string() } else { parts.join(" · ") };
    ellipsis(&said, NAME_CELLS).trim_end().to_string()
}

/// An agent's colour, by its identity: the same every time.
pub fn color(identity: &str) -> C {
    let stamp = identity
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    ACCENTS[(stamp % ACCENTS.len() as u64) as usize]
}

fn moving(ui: &Ui) -> bool {
    ui.motion.enabled && !ui.reduced_motion
}

/// The header's agent chips, after the follow chip.
pub fn chips(ui: &Ui, controller: &Controller) -> Vec<Seg> {
    let agents = shown(ui);
    let mut segs = Vec::new();
    for (at, agent) in agents.iter().take(SHOWN).enumerate() {
        segs.extend(chip(ui, controller, agent, at));
    }
    if agents.len() > SHOWN {
        segs.push(seg(format!("{GAP}+{}", agents.len() - SHOWN), C::DarkGray));
    }
    segs
}

/// `   ● claude-code · reviewer build`: sliding in, flashing, fading out as the agent's chip does now.
fn chip(ui: &Ui, controller: &Controller, agent: &Agent, at: usize) -> Vec<Seg> {
    let tint = color(&agent.identity);
    let running = controller.doing_for(Some(&agent.identity)).is_some_and(|doing| doing.running);
    let pulse =
        running && moving(ui) && (ui.now.saturating_duration_since(agent.first).as_millis() / PULSE_STEP) % 2 == 1;
    let dot = if pulse { "○" } else { "●" };
    let op = agent.calls.back().map_or("", |call| call.op.as_str()).replace('_', " ");
    let label = format!("{dot} {}", name(controller, &agent.identity));
    let since_first = ui.now.saturating_duration_since(agent.first);
    let slide = if moving(ui) && since_first < SLIDE {
        let left = 1.0 - since_first.as_secs_f64() / SLIDE.as_secs_f64();
        " ".repeat((left * SLIDE_CELLS as f64).round() as usize)
    } else {
        String::new()
    };
    let target = Target::Agent(at);
    let quiet_for = ui.now.saturating_duration_since(agent.last).saturating_sub(RECENT);
    if quiet(ui, agent) {
        let share = 1.0 - quiet_for.as_secs_f64() / FADE.as_secs_f64();
        return vec![
            seg(format!("{GAP}{slide}"), C::Gray),
            faded(ui, label, tint, share).at(target),
            faded(ui, format!(" {op}"), C::DarkGray, share).at(target),
        ];
    }
    let flashing = moving(ui) && agent.flashed.is_some_and(|at| ui.now.saturating_duration_since(at) < FLASH);
    let label = if flashing { on(label, C::Black, tint) } else { seg(label, tint) };
    vec![seg(format!("{GAP}{slide}"), C::Gray), label.at(target), seg(format!(" {op}"), C::DarkGray).at(target)]
}

/// `text` in `color`, `share` of the way in from the background: a chip that fades out.
fn faded(ui: &Ui, text: String, color: C, share: f64) -> Seg {
    let (Some(target), share) = (ui.theme.rgb(color), share.clamp(0.0, 1.0)) else { return seg(text, color) };
    let from = ui.theme.background().unwrap_or(DARK);
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * share).round() as u8;
    styled(text, Style::new().fg(Color::Rgb(mix(from.0, target.0), mix(from.1, target.1), mix(from.2, target.2))))
}

/// Whether a chip slides in, flashes, pulses or fades out.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    moving(ui)
        && shown(ui).iter().any(|agent| {
            let since = |at: Instant| ui.now.saturating_duration_since(at);
            since(agent.first) < SLIDE
                || agent.flashed.is_some_and(|at| since(at) < FLASH)
                || quiet(ui, agent)
                || controller.doing_for(Some(&agent.identity)).is_some_and(|doing| doing.running)
        })
}

/// A click on a chip (or `Enter` with the pointer on it): that agent's calls.
pub fn open(ui: &mut Ui, at: usize) {
    if shown(ui).len() > at {
        ui.overlay = Some(Overlay::Agents { index: at });
    }
}

/// `Enter` with the pointer on an agent's chip opens its calls.
pub fn enter(ui: &mut Ui) -> bool {
    let Some(Target::Agent(at)) = ui.hover else { return false };
    open(ui, at);
    true
}

pub fn key(ui: &mut Ui, name: &str) {
    let count = shown(ui).len().max(1);
    let Some(Overlay::Agents { index }) = &mut ui.overlay else { return };
    match name {
        "Escape" | "q" | "Enter" => ui.overlay = None,
        "RightArrow" | "l" | "Tab" | "j" | "DownArrow" => *index = (*index + 1) % count,
        "LeftArrow" | "h" | "Shift+Tab" | "BackTab" | "k" | "UpArrow" => *index = (*index + count - 1) % count,
        _ => {}
    }
}

/// The overlay: the agent's last calls, the newest first - when, what, and whether it was refused (and why).
pub fn rows(ui: &Ui, controller: &Controller, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(Overlay::Agents { index }) = &ui.overlay else { return Vec::new() };
    let agents = shown(ui);
    let Some(agent) = agents.get(*index).or(agents.last()) else { return Vec::new() };
    let inner = cells.saturating_sub(8).clamp(30, INNER);
    let tint = color(&agent.identity);
    let doing = controller.doing_for(Some(&agent.identity)).map_or_else(
        || format!("idle {}", format_age(ui.now.saturating_duration_since(agent.last).as_secs_f64())),
        |doing| doing.text,
    );
    let mut lines = vec![vec![seg(format!(" {} ", agent.identity), tint), seg(format!("· {doing}"), C::Gray)]];
    lines.push(Vec::new());
    if agent.calls.is_empty() {
        lines.push(vec![seg(" No calls kept yet.", C::DarkGray)]);
    }
    for call in agent.calls.iter().rev() {
        let ago = format_age(ui.now.saturating_duration_since(call.at).as_secs_f64());
        let (said, color) = match &call.refused {
            None => ("ok".to_string(), C::Green),
            Some(code) => (code.clone(), C::Red),
        };
        lines.push(vec![
            seg(pad(&format!(" {} · {ago} ago", call.clock), 22), C::Gray),
            seg(pad(&call.op.replace('_', " "), OP_CELLS), C::White),
            seg(said, color),
        ]);
    }
    let title = format!("{} of {}: {}", index + 1, agents.len(), name(controller, &agent.identity));
    boxed(&title, lines, FOOTER, cells, rows, inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agents_colour_is_its_own_every_time() {
        assert_eq!(color("claude-code · shop · reviewer"), color("claude-code · shop · reviewer"));
        let colours: std::collections::HashSet<_> =
            ["claude-code · shop", "codex · shop", "claude-code · shop · reviewer", "cursor · shop"]
                .iter()
                .map(|identity| format!("{:?}", color(identity)))
                .collect();
        assert!(colours.len() > 1, "not all one colour");
    }
}
