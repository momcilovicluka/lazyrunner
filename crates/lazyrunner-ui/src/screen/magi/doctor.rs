//! The doctor as 定期検診 (PERIODIC CHECK), in NERV mode: its checks voted on by the three magi in a line of screen A's
//! panels at a compact size - MELCHIOR the tools and SDKs, BALTHASAR the project and its config, CASPER the ports and
//! the database - each 承認 while its checks pass and 否決 once one fails, the verdict box beside them. The doctor's
//! own rows stay under it as they are. The checks go by kind, not by the doctor's groups: the ports are in its
//! PROJECT group, but CASPER watches them.

use lazyrunner_core::run::checks::{Kind, Status};
use unicode_width::UnicodeWidthStr;

use super::super::Ui;
use super::super::checklist::Checklist;
use super::super::seg::{Seg, styled};
use super::super::theme::Theme;
use super::canvas::{Canvas, Rgb, hue};
use super::check::color_of;
use super::labels::{self, Labels};
use super::layout::LEVEL;
use super::poly::Shape;
use super::verdict::Vote;
use super::{cut, letter_spaced, nerv};

/// The rows the vote takes, and the panels' cut.
pub const ROWS: usize = 5;
const CUT: i32 = 2;
/// The verdict box's width, and the pipes' between the panels.
const VERDICT_WIDE: usize = 16;
const PIPE: i32 = 3;
/// The magi as they stand on screen A, left to right: their names, numbers and cut corners.
const MAGI: [(&str, u8, [bool; 4]); 3] = [
    (labels::CASPER, 3, [false, true, false, false]),
    (labels::BALTHASAR, 2, [false, false, true, true]),
    (labels::MELCHIOR, 1, [true, false, false, false]),
];

/// The box's title in NERV mode.
pub fn title(labels: Labels) -> &'static str {
    if labels.english { "PERIODIC CHECK" } else { "定期検診 · PERIODIC CHECK" }
}

/// Which magi watches a check: MELCHIOR (2) the tools, BALTHASAR (1) the project, CASPER (0) the ports and database.
fn watcher(kind: &Kind) -> usize {
    match kind {
        Kind::Version | Kind::Tool | Kind::Update => 2,
        Kind::Project | Kind::Branch | Kind::Session(_) | Kind::Packages(_) | Kind::Audit | Kind::Coverage => 1,
        Kind::Ports | Kind::Slot | Kind::Database => 0,
    }
}

/// Each magi's vote, left to right: against once a check fails, deciding while one runs, for once all pass,
/// abstaining with none.
pub fn votes(list: &Checklist) -> [Vote; 3] {
    std::array::from_fn(|at| {
        let statuses: Vec<Status> = (0..list.items.len())
            .filter(|index| list.rows.get(*index).is_some_and(|row| watcher(&row.kind) == at))
            .filter(|index| !list.is_ignored(*index))
            .map(|index| list.items[index].status)
            .collect();
        match () {
            _ if statuses.contains(&Status::Fail) => Vote::Reject,
            _ if statuses.iter().any(|status| matches!(status, Status::Pending | Status::Running)) => Vote::Deciding,
            _ if statuses.is_empty() => Vote::Abstain,
            _ => Vote::Approve,
        }
    })
}

/// A vote's stamp, and its ink and patch.
fn stamp(vote: Vote, labels: Labels) -> (&'static str, Rgb, Option<Rgb>) {
    match vote {
        Vote::Approve => (labels.approve(), hue::ink(), None),
        Vote::Reject => (labels.rejected(), hue::bright(), Some(hue::bad())),
        Vote::Deciding => (labels.deliberating(), hue::ink(), None),
        Vote::Abstain => (labels.standby(), hue::ink(), None),
    }
}

/// The verdict: rejected once one is against, deliberating while one decides, else carried.
fn verdict(votes: &[Vote; 3], labels: Labels) -> (&'static str, Rgb) {
    match () {
        _ if votes.contains(&Vote::Reject) => (labels.rejected(), hue::bad()),
        _ if votes.contains(&Vote::Deciding) => (labels.deliberating(), hue::accent()),
        _ => (labels.passed(), color_of(Vote::Approve, false, false)),
    }
}

/// Writes `text` centred in a panel's row, on its fill (or `patch`).
fn label(canvas: &mut Canvas, shape: &Shape, row: i32, text: &str, (ink, patch): (Rgb, Option<Rgb>), bold: bool) {
    let Some((left, right)) = shape.cells().span(row, 1) else { return };
    let room = (right - left + 1).max(0) as usize;
    let text = format!(" {} ", cut(text, room.saturating_sub(2)));
    let text = cut(&text, room);
    let x = left + (room as i32 - text.width() as i32) / 2;
    let under = patch.or_else(|| canvas.get(x, row)).unwrap_or(hue::ink());
    canvas.put(x, row, &text, ink, Some(under), bold);
}

/// The vote drawn `inner` cells wide: the three panels joined by pipes, and the verdict box.
pub fn draw(votes: &[Vote; 3], labels: Labels, inner: usize) -> Canvas {
    let mut canvas = Canvas::new(inner, ROWS);
    let room = inner.saturating_sub(VERDICT_WIDE + 2) as i32;
    let wide = ((room - PIPE * 2) / 3).max(CUT * 2 + 4);
    for (at, ((name, number, corners), vote)) in MAGI.iter().zip(votes).enumerate() {
        let left = at as i32 * (wide + PIPE);
        let shape = Shape { left, top: 0, right: left + wide, bottom: ROWS as i32, cut: CUT, corners: *corners };
        let cells = shape.cells();
        let fill = color_of(*vote, false, true);
        for (x, y, glyph) in &cells.fill {
            canvas.set(*x, *y, *glyph, fill);
        }
        let edge = if *vote == Vote::Reject { hue::bad() } else { color_of(*vote, false, false) };
        for (x, y, glyph) in &cells.outline {
            canvas.set(*x, *y, *glyph, edge);
        }
        let named = format!("{name}·{number}");
        let named = if letter_spaced(&named).width() + 2 < wide as usize { letter_spaced(&named) } else { named };
        label(&mut canvas, &shape, 1, &named, (hue::ink(), None), true);
        let (word, ink, patch) = stamp(*vote, labels);
        label(&mut canvas, &shape, 3, word, (ink, patch), true);
        if at > 0 {
            let pipe = LEVEL.to_string().repeat(PIPE as usize);
            canvas.put(left - PIPE, ROWS as i32 / 2, &pipe, hue::accent(), None, false);
        }
    }
    let left = 3 * wide + 2 * PIPE + 2;
    let (word, color) = verdict(votes, labels);
    let box_wide = (inner as i32 - left).max(4) as usize;
    let line = LEVEL.to_string().repeat(box_wide.saturating_sub(2));
    let centred = |text: &str| {
        let text = cut(text, box_wide.saturating_sub(2));
        let pad = box_wide.saturating_sub(2 + text.width());
        format!("{}{text}{}", " ".repeat(pad / 2), " ".repeat(pad - pad / 2))
    };
    canvas.put(left, 0, &centred(&letter_spaced(labels.resolution())), hue::accent(), None, true);
    canvas.put(left, 1, &format!("╔{line}╗"), color, None, false);
    canvas.put(left, 2, &format!("║{}║", centred(&letter_spaced(word))), color, None, true);
    canvas.put(left, 3, &format!("╚{line}╝"), color, None, false);
    canvas
}

/// The vote's rows for the doctor's box, `inner` cells wide, in NERV mode (none otherwise).
pub fn rows(ui: &Ui, list: &Checklist, inner: usize) -> Vec<Vec<Seg>> {
    if !nerv::is_on(ui) {
        return Vec::new();
    }
    let labels = ui.magi.labels.unwrap_or_default();
    let mono = ui.theme.name == Theme::no_color().name || super::super::theme::no_color();
    let canvas = draw(&votes(list), labels, inner);
    let mut rows: Vec<Vec<Seg>> = canvas
        .runs(mono)
        .into_iter()
        .map(|row| row.into_iter().map(|(text, style)| styled(text, style)).collect())
        .collect();
    rows.push(Vec::new());
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_magi_votes_on_its_own_checks() {
        assert_eq!([Kind::Tool, Kind::Project, Kind::Ports, Kind::Database].map(|kind| watcher(&kind)), [2, 1, 0, 0]);
        let votes = [Vote::Reject, Vote::Approve, Vote::Approve];
        assert_eq!(verdict(&votes, Labels::default()).0, "否決");
        assert_eq!(verdict(&[Vote::Approve; 3], Labels { english: true }).0, "CARRIED");
    }
}
