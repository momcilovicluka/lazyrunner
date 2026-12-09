//! The memory floor's confirm (#36, 1.158.0): starting every app when what they needed at their peaks last time would
//! leave less memory free than `memoryFloorGb` asks first - the memory free, what the stack needs and the floor, over a
//! bar of the machine's memory with the floor marked. The stack's part grows from what's in use towards the floor, and
//! turns red where it crosses it (at once with reduced motion).

use std::time::{Duration, Instant};

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::controller::LowMemory;

use super::migrations::{Confirm, Risk, SavePointYes};
use super::seg::{Seg, seg};
use super::theme::C;
use super::{Overlay, Ui};

/// The stack's part of the bar grows over this long.
const GROW: Duration = Duration::from_millis(250);
const USED: &str = "█";
const FREE: &str = "░";
const FLOOR: &str = "┃";

/// A yes starts every app: the numbers it was asked with (MB), and when it was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub free_mb: u64,
    pub need_mb: u64,
    pub floor_mb: u64,
    pub total_mb: u64,
    pub opened: Instant,
}

/// Starting every app (`U`): asked first when it would leave too little memory; else started.
pub fn start_all(ui: &mut Ui, controller: &mut Controller) -> bool {
    let Some(low) = controller.low_memory(None) else { return false };
    let mb = |value: f64| value.max(0.0).round() as u64;
    let asked = Asked {
        free_mb: mb(low.free_mb),
        need_mb: mb(low.need_mb),
        floor_mb: mb(low.floor_mb),
        total_mb: mb(low.total_mb),
        opened: ui.now,
    };
    let lines = lines(&low);
    let confirm =
        Confirm { lines, jobs: Vec::new(), risk: Risk::Revert, save_point: Some(SavePointYes::LowMemory(asked)) };
    if ui.overlay.is_some() {
        ui.behind = ui.overlay.take();
    }
    ui.overlay = Some(Overlay::Confirm(Box::new(confirm)));
    true
}

fn lines(low: &LowMemory) -> Vec<String> {
    vec![
        "Start every app with this little memory?".into(),
        format!("{}.", capitalised(&low.said())),
        "What's left would fall below memoryFloorGb - the machine may slow down or kill something.".into(),
    ]
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

fn moving(ui: &Ui) -> bool {
    ui.motion.enabled && !ui.reduced_motion
}

/// The bar, `cells` wide: what's in use, the stack's part growing on from it (red past the floor), what's free, the
/// floor marked.
pub fn bar(ui: &Ui, asked: &Asked, cells: usize) -> Vec<Vec<Seg>> {
    let grown = if moving(ui) {
        (ui.now.saturating_duration_since(asked.opened).as_secs_f64() / GROW.as_secs_f64()).min(1.0)
    } else {
        1.0
    };
    let legend = vec![
        seg(USED, C::Gray),
        seg(" in use  ", C::DarkGray),
        seg(USED, C::Yellow),
        seg(" the stack  ", C::DarkGray),
        seg(FLOOR, C::Red),
        seg(" memoryFloorGb", C::DarkGray),
    ];
    vec![drawn(asked, cells, grown), legend]
}

/// The bar's cells, the stack's part `grown` of the way out.
fn drawn(asked: &Asked, cells: usize, grown: f64) -> Vec<Seg> {
    let total = asked.total_mb.max(1) as f64;
    let at = |mb: u64| ((mb as f64 / total * cells as f64).round() as usize).min(cells);
    let used = at(asked.total_mb.saturating_sub(asked.free_mb));
    let floor = at(asked.total_mb.saturating_sub(asked.floor_mb)).min(cells.saturating_sub(1));
    let need = ((at(asked.need_mb) as f64 * grown).round() as usize).min(cells - used);
    let mut segs = Vec::new();
    for cell in 0..cells {
        let (text, color) = match cell {
            _ if cell == floor => (FLOOR, C::Red),
            _ if cell < used => (USED, C::Gray),
            _ if cell < used + need && cell > floor => (USED, C::Red),
            _ if cell < used + need => (USED, C::Yellow),
            _ => (FREE, C::DarkGray),
        };
        segs.push(seg(text, color));
    }
    merged(segs)
}

/// Neighbouring cells of one colour as one segment.
fn merged(segs: Vec<Seg>) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    for each in segs {
        match out.last_mut() {
            Some(last) if last.fg == each.fg => last.text.push_str(&each.text),
            _ => out.push(each),
        }
    }
    out
}

/// Whether the bar's stack part grows.
pub fn animating(ui: &Ui) -> bool {
    let Some(Overlay::Confirm(confirm)) = &ui.overlay else { return false };
    let Some(SavePointYes::LowMemory(asked)) = &confirm.save_point else { return false };
    moving(ui) && ui.now.saturating_duration_since(asked.opened) < GROW
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stacks_part_grows_from_whats_in_use_and_turns_red_past_the_floor() {
        let asked = Asked { free_mb: 4000, need_mb: 3500, floor_mb: 2000, total_mb: 10000, opened: Instant::now() };
        let row: Vec<(String, C)> = drawn(&asked, 10, 1.0).iter().map(|seg| (seg.text.clone(), seg.fg)).collect();
        let want = [("██████".to_string(), C::Gray), ("██".to_string(), C::Yellow), ("┃█".to_string(), C::Red)];
        assert_eq!(row, want);
        let half: Vec<String> = drawn(&asked, 10, 0.5).iter().map(|seg| seg.text.clone()).collect();
        assert_eq!(half, ["██████", "██", "┃", "░"], "half grown: up to the floor");
    }
}
