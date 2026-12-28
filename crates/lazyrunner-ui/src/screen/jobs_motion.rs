//! What moves on the background jobs' overlay (#120), none of it with reduced motion - there values change in place.
//! A recurring job's fuse burns down to its next run, its tip glowing; when the job fires the fuse snaps empty, a
//! ripple runs across its row and its spinner starts; when its run succeeds a green sweep crosses the row and its tick
//! pops. A processing job's row has marching ants, paced to the spinner. A new failure drops into its row with a
//! two-cell shake, the Jobs tab's count rolls like an odometer, and the panel's chip slides in from the panel's edge.
//! A trigger sends a pulse from its row to the app's column title along a drawn path, and the title flashes once as it
//! arrives. A server whose heartbeat stops flatlines, fading from green to red.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::jobs::{Job, Recurring, Server, Snapshot, State, Storage};
use ratatui::style::{Color, Style};

use super::jobs::{Tab, next_in};
use super::motion::ease;
use super::mouse::Target;
use super::seg::{self, Seg, cells, seg, styled, take_cells};
use super::theme::C;
use super::{Overlay, Ui};

/// How long each motion lasts.
const SLIDE: Duration = Duration::from_millis(150);
const RIPPLE: Duration = Duration::from_millis(150);
const FIRED: Duration = Duration::from_millis(600);
const SWEEP: Duration = Duration::from_millis(120);
const POP: Duration = Duration::from_millis(240);
const DROP: Duration = Duration::from_millis(90);
const SHAKE: Duration = Duration::from_millis(300);
const ROLL: Duration = Duration::from_millis(400);
const CHIP_SLIDE: Duration = Duration::from_millis(200);
const TRAVEL: Duration = Duration::from_millis(500);
const FLASH: Duration = Duration::from_millis(150);
const FADE: Duration = Duration::from_millis(400);
/// A fuse's tip glows once this often; a heartbeat's blip crosses its line once this often.
const GLOW: Duration = Duration::from_millis(800);
const BEAT: Duration = Duration::from_millis(1200);
/// The cells a ripple or a sweep lights at once, a shake's reach and how often it swings, and how far a chip slides.
const BAND: usize = 8;
const SHAKE_CELLS: f64 = 2.0;
const SHAKE_SWINGS: f64 = 3.0;
const CHIP_CELLS: usize = 24;
const CHIP_GAP: &str = "   ";
/// A tick bigger than this pops as the heavy one.
const POP_FROM: f64 = 1.4;
const POP_HEAVY: f64 = 1.2;
/// The cells of a fuse, of a processing row's ants and of a heartbeat's line.
const FUSE_CELLS: usize = 12;
const ANT_CELLS: usize = 9;
const BEAT_CELLS: usize = 12;
const FUSE: &str = "━";
const BURNT: &str = "╌";
const TIP: &str = "•";
const ANTS: [&str; 3] = ["━", "━", " "];
const LEVEL: &str = "─";
const BLIP: [&str; 2] = ["╱", "╲"];
const TICK: &str = "✓";
const HEAVY_TICK: &str = "✔";
const FAILED: &str = "✗";
const SCHEDULED: &str = "◷";
const NEVER: &str = "·";
const DOT: &str = "•";
const TAIL: usize = 2;

/// A recurring job as last noted: its last job and that one's state, when it fired and when its run succeeded.
#[derive(Debug, Default)]
struct Run {
    job: Option<String>,
    state: Option<String>,
    fired: Option<Instant>,
    succeeded: Option<Instant>,
}

/// What moves, and what was last noted to tell what changed: the read noted last, the note shown in the box, the
/// last tab switch, each recurring job's runs, the failed jobs seen (none before the first read) with when each new
/// one dropped in, the failed count rolling from one to another, each server's death, the chip's count and when it
/// slid in, and a trigger's pulse with where its row and the app's column title are.
#[derive(Debug, Default)]
pub struct Motion {
    pub note: Option<String>,
    read_at: Option<Instant>,
    tab: Option<(Tab, Instant)>,
    runs: HashMap<String, Run>,
    failed: Option<HashSet<String>>,
    dropped: HashMap<String, Instant>,
    count: Option<(u64, u64, Option<Instant>)>,
    servers: HashMap<String, (bool, Option<Instant>)>,
    chip: (usize, Option<Instant>),
    pulse: Option<(String, Instant)>,
    from: Option<(usize, usize)>,
    title: Option<(usize, usize, usize)>,
}

fn moving(ui: &Ui) -> bool {
    super::stack::moving(ui)
}

/// How far into a motion that began `at` it is now, 0 to 1, while it lasts `length` and motion runs.
pub(super) fn into(ui: &Ui, at: Option<Instant>, length: Duration) -> Option<f64> {
    let since = ui.now.saturating_duration_since(at?);
    (moving(ui) && since < length).then_some(since.as_secs_f64() / length.as_secs_f64())
}

/// Each tick: what changed since the last read noted - a recurring job fired or succeeded, a job failed, the failed
/// count changed, a server died - and the chip's failures.
pub fn note(ui: &mut Ui, controller: &mut Controller) {
    if let Some((command, result)) = controller.jobs.sent.take() {
        ui.jobs.note = Some(match result {
            Ok(()) => format!("{TICK} the dashboard took the {} of {}", command.kind.verb(), command.id),
            Err(why) => format!("{FAILED} {why}"),
        });
    }
    let unseen = controller.jobs.unseen_failures;
    if unseen > 0 && ui.jobs.chip.0 == 0 {
        ui.jobs.chip.1 = Some(ui.now);
    }
    ui.jobs.chip.0 = unseen;
    if ui.jobs.read_at == controller.jobs.read_at {
        return;
    }
    ui.jobs.read_at = controller.jobs.read_at;
    let Some(snapshot) = controller.jobs.snapshot() else { return };
    let now = ui.now;
    note_runs(&mut ui.jobs, snapshot, now);
    let failed: HashSet<String> = snapshot.in_state(State::Failed).map(|job| job.id.clone()).collect();
    if let Some(seen) = &ui.jobs.failed {
        for id in failed.difference(seen) {
            ui.jobs.dropped.insert(id.clone(), now);
        }
    }
    ui.jobs.dropped.retain(|id, _| failed.contains(id));
    ui.jobs.failed = Some(failed);
    let count = snapshot.counts.failed;
    ui.jobs.count = Some(match ui.jobs.count {
        Some((from, to, at)) if to != count => (rolled(ui, from, to, at), count, Some(now)),
        Some(same) => same,
        None => (count, count, None),
    });
    for server in &snapshot.servers {
        let dead = server.dead();
        let died = match ui.jobs.servers.get(&server.id) {
            Some((false, _)) if dead => Some(now),
            Some((_, died)) => *died,
            None => None,
        };
        ui.jobs.servers.insert(server.id.clone(), (dead, died));
    }
}

/// Each recurring job's last run noted: a new one (or one starting) fired it, one that succeeded since pops.
fn note_runs(motion: &mut Motion, snapshot: &Snapshot, now: Instant) {
    for recurring in &snapshot.recurring {
        let state = recurring.last_state.clone();
        let run = match motion.runs.remove(&recurring.id) {
            Some(before) => {
                let new = before.job != recurring.last_job;
                let started = recurring.running() && before.state != state;
                let succeeded = recurring.succeeded() && (new || before.state != state);
                Run {
                    job: recurring.last_job.clone(),
                    state,
                    fired: if new || started { Some(now) } else { before.fired },
                    succeeded: if succeeded { Some(now) } else { before.succeeded },
                }
            }
            None => Run { job: recurring.last_job.clone(), state, ..Run::default() },
        };
        motion.runs.insert(recurring.id.clone(), run);
    }
}

/// `Tab`: the tab's content slides in.
pub fn tab_switched(ui: &mut Ui, _from: Tab, to: Tab) {
    ui.jobs.tab = Some((to, ui.now));
}

/// A trigger sent: its pulse sets off from its row.
pub fn triggered(ui: &mut Ui, id: &str) {
    ui.jobs.pulse = Some((id.to_string(), ui.now));
    (ui.jobs.from, ui.jobs.title) = (None, None);
}

/// The panel's chip, `text`, sliding in from the panel's edge; a click opens the failed jobs.
pub fn chip(ui: &Ui, text: &str) -> Vec<Seg> {
    let slide =
        into(ui, ui.jobs.chip.1, CHIP_SLIDE).map_or(0, |t| ((1.0 - ease(t)) * CHIP_CELLS as f64).round() as usize);
    vec![seg(format!("{CHIP_GAP}{}", " ".repeat(slide)), C::Gray), seg(text, C::Red).at(Target::Jobs)]
}

fn pulsing(ui: &Ui) -> bool {
    into(ui, ui.jobs.pulse.as_ref().map(|(_, at)| *at), TRAVEL + FLASH).is_some()
}

/// Whether anything moves: on the open overlay its fuses, ants and heartbeats always do; the chip as it slides in and
/// a trigger's pulse on its way.
pub fn animating(ui: &Ui, controller: &Controller) -> bool {
    let open = matches!(ui.overlay, Some(Overlay::Jobs(_))) && controller.jobs.snapshot().is_some();
    moving(ui) && (open || pulsing(ui) || into(ui, ui.jobs.chip.1, CHIP_SLIDE).is_some())
}

/// The tab's content sliding in after `Tab`.
pub fn slide(ui: &Ui, lines: Vec<Vec<Seg>>, inner: usize) -> Vec<Vec<Seg>> {
    let Some((_, at)) = ui.jobs.tab else { return lines };
    let Some(t) = into(ui, Some(at), SLIDE) else { return lines };
    super::screens::slid(lines, inner, t, true)
}

/// The failed count as shown: rolling from the last one to `count` like an odometer, `count` once it's settled.
pub fn odometer(ui: &Ui, count: u64) -> u64 {
    match ui.jobs.count {
        Some((from, to, at)) if to == count => rolled(ui, from, to, at),
        _ => count,
    }
}

/// A count rolling from `from` to `to` since `at`: `to` once it's settled.
fn rolled(ui: &Ui, from: u64, to: u64, at: Option<Instant>) -> u64 {
    let Some(t) = into(ui, at, ROLL) else { return to };
    let rolled = from as f64 + (to as f64 - from as f64) * ease(t);
    rolled.round().max(0.0) as u64
}

/// The recurring row a pulse leaves from, while it travels.
pub fn pulsed_row(ui: &Ui, snapshot: &Snapshot) -> Option<usize> {
    let (id, _) = ui.jobs.pulse.as_ref().filter(|_| pulsing(ui))?;
    snapshot.recurring.iter().position(|recurring| recurring.id == *id)
}

/// Where the pulse's row is on the screen: its line `from` in a box `boxed` rows tall, centred.
pub fn place_row(ui: &mut Ui, from: Option<usize>, (cells, rows, inner): (usize, usize, usize), boxed: usize) {
    let Some(line) = from else { return };
    let top = rows.saturating_sub(boxed) / 2;
    let left = cells.saturating_sub(super::overlays::box_inner(cells, inner) + 4) / 2;
    ui.jobs.from = Some((top + 1 + line, left));
}

/// Where the app's column title is in the columns behind the box, before they're dimmed: the pulse's end.
pub fn spot_title(ui: &mut Ui, controller: &Controller, lines: &[Vec<Seg>]) {
    if !matches!(ui.overlay, Some(Overlay::Jobs(_))) || !pulsing(ui) {
        return;
    }
    let Some(index) = app_index(controller) else { return };
    let target = Some(Target::Title(index));
    for (y, line) in lines.iter().enumerate() {
        let Some(first) = line.iter().position(|part| part.target == target) else { continue };
        let x = seg::width(&line[..first]);
        let width = seg::width(&line.iter().filter(|part| part.target == target).cloned().collect::<Vec<_>>());
        ui.jobs.title = Some((y, x, width));
        return;
    }
}

/// The app whose dashboard took the trigger, by its column.
fn app_index(controller: &Controller) -> Option<usize> {
    let board = &controller.jobs;
    let hosted =
        board.dashboard_app().or_else(|| board.apps().iter().find(|hosted| hosted.storage == Storage::SqlServer))?;
    controller.apps.iter().position(|app| app.key == hosted.key)
}

/// A trigger's path from its row's left edge, out to the box's side, up and across to the app's column title.
fn path(
    (y, left): (usize, usize),
    (title_y, title_x, title_width): (usize, usize, usize),
) -> Vec<(usize, usize, &'static str)> {
    let turn = title_y + 1;
    if left < 3 || y <= turn {
        return Vec::new();
    }
    let gutter = left - 2;
    let target = title_x + title_width / 2;
    let mut cells: Vec<(usize, usize, &str)> = (gutter + 1..left).rev().map(|x| (y, x, "─")).collect();
    cells.push((y, gutter, "╰"));
    cells.extend((turn + 1..y).rev().map(|row| (row, gutter, "│")));
    match target.cmp(&gutter) {
        std::cmp::Ordering::Greater => {
            cells.push((turn, gutter, "╭"));
            cells.extend((gutter + 1..target).map(|x| (turn, x, "─")));
            cells.push((turn, target, "╯"));
        }
        std::cmp::Ordering::Less => {
            cells.push((turn, gutter, "╮"));
            cells.extend((target + 1..gutter).rev().map(|x| (turn, x, "─")));
            cells.push((turn, target, "╰"));
        }
        std::cmp::Ordering::Equal => cells.push((turn, gutter, "│")),
    }
    cells
}

/// `row` with `part` at cell `x`, a cell wide.
fn put(row: Vec<Seg>, x: usize, part: Seg) -> Vec<Seg> {
    let mut out = cells(&row, 0, x);
    let short = x.saturating_sub(seg::width(&out));
    if short > 0 {
        out.push(seg(" ".repeat(short), C::Gray));
    }
    out.push(part);
    out.extend(cells(&row, x + 1, usize::MAX));
    out
}

/// `row` with its cells `from..to` in `fg`: no background, so the empty cells stay empty.
pub(super) fn tint(row: Vec<Seg>, from: usize, to: usize, fg: C) -> Vec<Seg> {
    let mut out = cells(&row, 0, from);
    out.extend(cells(&row, from, to).into_iter().map(|part| Seg { fg, style: None, ..part }));
    out.extend(cells(&row, to, usize::MAX));
    out
}

/// The screen with a trigger's pulse on it: the path drawn, its dot travelling it, then the title flashing once.
pub fn pulse(ui: &Ui, mut lines: Vec<Vec<Seg>>) -> Vec<Vec<Seg>> {
    let at = ui.jobs.pulse.as_ref().map(|(_, at)| *at);
    let (Some(t), Some(from), Some(title)) = (into(ui, at, TRAVEL + FLASH), ui.jobs.from, ui.jobs.title) else {
        return lines;
    };
    let travel = TRAVEL.as_secs_f64() / (TRAVEL + FLASH).as_secs_f64();
    let cells = path(from, title);
    let reached = ((t / travel).min(1.0) * cells.len() as f64) as usize;
    for (step, (y, x, glyph)) in cells.iter().enumerate() {
        let Some(row) = lines.get_mut(*y) else { continue };
        let part = match step {
            _ if step == reached && t < travel => seg(DOT, C::White),
            _ if step < reached && reached - step <= TAIL && t < travel => seg(*glyph, C::Cyan),
            _ => seg(*glyph, C::DarkCyan),
        };
        *row = put(std::mem::take(row), *x, part);
    }
    let (title_y, title_x, width) = title;
    if t >= travel
        && let Some(row) = lines.get_mut(title_y)
    {
        *row = tint(std::mem::take(row), title_x, title_x + width, C::White);
    }
    lines
}

/// A row as it moves: a recurring job's ripple as it fires and green sweep as it succeeds, a failed job dropping in
/// with a shake.
pub fn row_motion(ui: &Ui, tab: Tab, snapshot: &Snapshot, at: usize, row: Vec<Seg>, inner: usize) -> Vec<Seg> {
    match tab {
        Tab::Recurring => {
            let Some(run) = snapshot.recurring.get(at).and_then(|recurring| ui.jobs.runs.get(&recurring.id)) else {
                return row;
            };
            let band = |row: Vec<Seg>, t: f64, fg: C| {
                let front = (t * (inner + BAND) as f64) as usize;
                tint(row, front.saturating_sub(BAND), front, fg)
            };
            let row = match into(ui, run.fired, RIPPLE) {
                Some(t) => band(row, t, C::White),
                None => row,
            };
            match into(ui, run.succeeded, SWEEP) {
                Some(t) => band(row, t, C::Green),
                None => row,
            }
        }
        Tab::Jobs => {
            let Some(job) = snapshot.jobs.get(at).filter(|job| job.state == State::Failed) else { return row };
            shaken(ui, ui.jobs.dropped.get(&job.id).copied(), row)
        }
        Tab::Servers => row,
    }
}

/// A new failure's row: not there yet as it drops, then landing with a two-cell shake that dies away.
fn shaken(ui: &Ui, dropped: Option<Instant>, row: Vec<Seg>) -> Vec<Seg> {
    if into(ui, dropped, DROP).is_some() {
        return Vec::new();
    }
    let Some(t) = into(ui, dropped.map(|at| at + DROP), SHAKE) else { return row };
    let swing = (t * SHAKE_SWINGS * std::f64::consts::TAU).sin() * SHAKE_CELLS * (1.0 - t);
    let by = swing.round() as isize;
    match by {
        0 => row,
        right if right > 0 => [vec![seg(" ".repeat(right.unsigned_abs()), C::Gray)], row].concat(),
        left => cells(&row, left.unsigned_abs(), usize::MAX),
    }
}

/// The spinner's frame now, a cell wide.
fn spinner(ui: &Ui) -> String {
    take_cells(ui.spinner.frame(ui.now.saturating_duration_since(ui.started)), 1)
}

/// A recurring job's mark: its last run's tick (popping as it succeeds), cross, spinner, or a dot.
pub fn mark(ui: &Ui, recurring: &Recurring) -> Seg {
    if recurring.error.is_some() || recurring.failed() {
        return seg(format!(" {FAILED} "), C::Red);
    }
    if recurring.running() {
        return seg(format!(" {} ", spinner(ui)), C::Cyan);
    }
    if !recurring.succeeded() {
        return seg(format!(" {NEVER} "), C::DarkGray);
    }
    let popped = ui.jobs.runs.get(&recurring.id).and_then(|run| into(ui, run.succeeded, POP));
    let size = popped.map_or(1.0, |t| POP_FROM - (POP_FROM - 1.0) * ease(t));
    if size > POP_HEAVY { seg(format!(" {HEAVY_TICK} "), C::White) } else { seg(format!(" {TICK} "), C::Green) }
}

/// A job's mark: a spinner while it runs, a cross when it failed, a clock when it's scheduled.
pub fn job_mark(ui: &Ui, job: &Job) -> Seg {
    match job.state {
        State::Processing => seg(format!(" {} ", spinner(ui)), C::Cyan),
        State::Failed => seg(format!(" {FAILED} "), C::Red),
        State::Scheduled => seg(format!(" {SCHEDULED} "), C::DarkCyan),
    }
}

/// `text` in a colour `share` of the way from `from` to `to`, when the theme says what they are.
pub(super) fn mixed(ui: &Ui, text: String, (from, to): (C, C), share: f64) -> Seg {
    let (Some(a), Some(b)) = (ui.theme.rgb(from), ui.theme.rgb(to)) else {
        return seg(text, if share < 0.5 { from } else { to });
    };
    let share = share.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * share).round() as u8;
    styled(text, Style::new().fg(Color::Rgb(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))))
}

/// How far through its cycle of `period` the clock is, 0 to 1.
pub(super) fn phase(ui: &Ui, period: Duration) -> f64 {
    let since = ui.now.saturating_duration_since(ui.started).as_millis();
    (since % period.as_millis()) as f64 / period.as_millis() as f64
}

/// A recurring job's fuse: what's left of the wait for its next run, burning down, its tip glowing; empty as it fires.
pub fn fuse(ui: &Ui, controller: &Controller, recurring: &Recurring) -> Vec<Seg> {
    let (Some(left), Some(next)) = (next_in(ui, controller, recurring), recurring.next_in) else {
        return vec![seg(" ".repeat(FUSE_CELLS), C::DarkGray)];
    };
    let span = (next + recurring.last_ago.unwrap_or_default()).max(1) as f64;
    let fired = ui.jobs.runs.get(&recurring.id).and_then(|run| into(ui, run.fired, FIRED)).is_some();
    let share = if fired { 0.0 } else { (left.max(0) as f64 / span).clamp(0.0, 1.0) };
    let room = FUSE_CELLS - 1;
    let lit = (share * room as f64).ceil() as usize;
    let mut segs = vec![seg(" ", C::Gray)];
    if lit > 0 {
        segs.push(seg(FUSE.repeat(lit - 1), C::DarkYellow));
        let glow = if moving(ui) { (phase(ui, GLOW) * std::f64::consts::TAU).sin() * 0.5 + 0.5 } else { 0.0 };
        segs.push(mixed(ui, TIP.to_string(), (C::Yellow, C::White), glow));
    }
    segs.push(seg(BURNT.repeat(room - lit), C::DarkGray));
    segs
}

/// A processing job's marching ants, a step each spinner frame.
pub fn ants(ui: &Ui) -> Vec<Seg> {
    let step = if moving(ui) { ui.spinner.step(ui.now.saturating_duration_since(ui.started)) } else { 0 };
    let ants: String = (0..ANT_CELLS).map(|at| ANTS[(at + ANTS.len() - step % ANTS.len()) % ANTS.len()]).collect();
    vec![seg(format!(" {ants}"), C::DarkCyan)]
}

/// A server's heartbeat: a blip crossing its line while it's alive, flat once it's dead - fading from green to red.
pub fn heartbeat(ui: &Ui, server: &Server) -> Vec<Seg> {
    if server.dead() {
        let died = ui.jobs.servers.get(&server.id).and_then(|(_, died)| *died);
        let line = format!(" {}", LEVEL.repeat(BEAT_CELLS));
        return vec![match into(ui, died, FADE) {
            Some(t) => mixed(ui, line, (C::Green, C::Red), ease(t)),
            None => seg(line, C::Red),
        }];
    }
    let at = if moving(ui) { (phase(ui, BEAT) * BEAT_CELLS as f64) as usize } else { BEAT_CELLS / 2 };
    let line: String = (0..BEAT_CELLS)
        .map(|cell| match cell.checked_sub(at) {
            Some(0) => BLIP[0],
            Some(1) => BLIP[1],
            _ => LEVEL,
        })
        .collect();
    vec![seg(format!(" {line}"), C::Green)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_triggers_path_leaves_the_box_climbs_and_turns_to_the_title() {
        let cells = path((10, 6), (0, 20, 8));
        assert_eq!(cells.first(), Some(&(10, 5, "─")));
        assert!(cells.contains(&(10, 4, "╰")));
        assert!(cells.contains(&(5, 4, "│")));
        assert!(cells.contains(&(1, 4, "╭")));
        assert_eq!(cells.last(), Some(&(1, 24, "╯")));
        assert_eq!(path((10, 2), (0, 20, 8)), Vec::new(), "no room beside the box");
        let leftward = path((10, 30), (0, 4, 6));
        assert_eq!(leftward.last(), Some(&(1, 7, "╰")));
    }

    #[test]
    fn a_tint_changes_only_the_colour() {
        let row = vec![seg("abcdef", C::Gray)];
        let tinted = tint(row, 2, 4, C::White);
        assert_eq!(tinted.iter().map(|part| part.text.as_str()).collect::<String>(), "abcdef");
        assert!(tinted.iter().all(|part| part.bg.is_none()));
        assert_eq!(tinted[1].fg, C::White);
    }
}
