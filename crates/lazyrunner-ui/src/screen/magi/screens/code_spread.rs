//! What a change to the code map's picked box affects, spreading in NERV mode: a step of the graph each beat, against
//! the arrows - a `◆` along each line into what uses the last step, then that box in amber with how many steps away
//! it is on its edge - while the DAMAGE FORECAST counts the parts reached. With reduced motion, all of it at once.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use lazyrunner_core::run::code::{CodeMap, Link};

use super::super::super::Ui;
use super::super::super::graph::{Edge, Map, Node};
use super::super::super::seg::Seg;
use super::super::super::stack;
use super::super::super::theme::C;
use super::labels;
use super::map::PACKET;

/// A step of the graph takes this long: under three a second.
const BEAT: Duration = Duration::from_millis(350);
const STRUCK: C = C::DarkYellow;
const HEAD: (&str, C) = (PACKET, C::White);

/// What a change to a part reaches: each part's step (the picked one's 0), how many parts each step has, and when it
/// set off. Worked out once, until another part is picked or the map's links change.
#[derive(Clone, Debug)]
pub struct Spread {
    picked: String,
    pub links: Vec<Link>,
    steps: HashMap<usize, usize>,
    sizes: Vec<usize>,
    since: Instant,
}

impl Spread {
    fn of(map: &CodeMap, picked: usize, since: Instant) -> Self {
        let waves = map.waves(picked);
        let after = waves.iter().zip(1..).flat_map(|(wave, step)| wave.iter().map(move |&at| (at, step)));
        Self {
            picked: map.parts[picked].id.clone(),
            links: map.links.clone(),
            steps: std::iter::once((picked, 0)).chain(after).collect(),
            sizes: waves.iter().map(Vec::len).collect(),
            since,
        }
    }

    /// How many beats it has spread for; past its last step once it's over, or when nothing moves.
    fn beats(&self, ui: &Ui) -> f64 {
        let over = self.sizes.len() as f64 + 1.0;
        if !stack::moving(ui) || self.sizes.is_empty() {
            return over;
        }
        (ui.now.saturating_duration_since(self.since).as_secs_f64() / BEAT.as_secs_f64()).min(over)
    }

    /// The step it has got to.
    fn step(&self, ui: &Ui) -> usize {
        (self.beats(ui) as usize).min(self.sizes.len())
    }
}

/// Keeps the spread to what's picked on the map as it is now: from the start for another part, where it was when the
/// same one's links changed.
pub fn note(ui: &mut Ui, map: &CodeMap, picked: Option<usize>) {
    let Some(picked) = picked.filter(|_| labels(ui).is_some()) else {
        ui.magi.nerv.spread = None;
        return;
    };
    let same = ui.magi.nerv.spread.as_ref().filter(|spread| spread.picked == map.parts[picked].id);
    if same.is_some_and(|spread| spread.steps.get(&picked) == Some(&0) && spread.links == map.links) {
        return;
    }
    let since = same.map_or(ui.now, |spread| spread.since);
    ui.magi.nerv.spread = Some(Spread::of(map, picked, since));
}

/// The code map opened: what's picked spreads anew.
pub fn forget(ui: &mut Ui) {
    ui.magi.nerv.spread = None;
}

fn spread(ui: &Ui) -> Option<&Spread> {
    labels(ui)?;
    ui.magi.nerv.spread.as_ref()
}

/// Whether it spreads this frame.
pub fn moving(ui: &Ui) -> bool {
    spread(ui).is_some_and(|spread| spread.beats(ui) <= spread.sizes.len() as f64)
}

/// How many parts of `total` it has reached: `2/6`, then `6`.
pub fn count(ui: &Ui, total: usize) -> String {
    match spread(ui).map(|spread| (spread.step(ui), spread)) {
        Some((step, spread)) if step < spread.sizes.len() => {
            format!("{}/{total}", spread.sizes[..step].iter().sum::<usize>())
        }
        _ => total.to_string(),
    }
}

/// How far it has got: ` · step 1/2`, then ` · 2 steps`; and how many of the parts it reaches aren't `shown`, being
/// filtered out. Nothing for a change that affects nothing.
pub fn steps(ui: &Ui, shown: &[usize]) -> String {
    let Some(spread) = spread(ui).filter(|spread| !spread.sizes.is_empty()) else { return String::new() };
    let (step, last) = (spread.step(ui), spread.sizes.len());
    let steps = match last {
        _ if step < last => format!(" · step {step}/{last}"),
        1 => " · 1 step".into(),
        _ => format!(" · {last} steps"),
    };
    let hidden = spread.steps.keys().filter(|at| !shown.contains(at)).count();
    if hidden > 0 { format!("{steps} · {hidden} not shown") } else { steps }
}

/// The step part `at` is on once a change has reached it; none for the picked one.
fn reached(ui: &Ui, at: usize) -> Option<usize> {
    let spread = spread(ui)?;
    spread.steps.get(&at).copied().filter(|step| (1..=spread.step(ui)).contains(step))
}

/// Whether a change has reached part `at`.
pub fn struck(ui: &Ui, at: usize) -> bool {
    reached(ui, at).is_some()
}

/// Part `at`'s box as the change leaves it: amber once it's reached - a cycle's stays red.
pub fn strike(ui: &Ui, at: usize, node: Node) -> Node {
    if node.border == C::Red || !struck(ui, at) {
        return node;
    }
    let lines = match (node.bare, node.lines) {
        (true, lines) => {
            lines.into_iter().map(|line| line.into_iter().map(|part| Seg { fg: STRUCK, ..part }).collect()).collect()
        }
        (false, lines) => lines,
    };
    Node { lines, border: STRUCK, ..node }
}

/// The change on the drawn map of `parts`: along the first `links` of its edges, and each box's steps on its edge.
pub fn dress(ui: &Ui, map: &mut Map, parts: &[usize], (edges, links): (&[Edge], usize)) {
    let Some(spread) = spread(ui).filter(|spread| !spread.sizes.is_empty()) else { return };
    let beats = spread.beats(ui);
    let step = |index: usize| parts.get(index).and_then(|at| spread.steps.get(at));
    for (at, edge) in edges.iter().enumerate().take(links).filter(|(_, edge)| !edge.quiet) {
        let (Some(&from), Some(&to)) = (step(edge.from), step(edge.to)) else { continue };
        // Only a line into the next step carries it; one between boxes already reached just takes the colour.
        let share = if from == to + 1 { beats - to as f64 } else { (beats - from.max(to) as f64 + 1.0).floor() };
        if share > 0.0 {
            let color = (!matches!(edge.color, C::Red | C::Yellow)).then_some(STRUCK);
            map.flow(edges, at, share, (color, HEAD));
        }
    }
    for (index, &at) in parts.iter().enumerate() {
        if let Some(step) = reached(ui, at) {
            map.tag(index, &[format!("┤ +{step} ├"), format!("+{step}")], STRUCK);
        }
    }
}
