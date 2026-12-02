//! Foldable groups, alike on every screen (#116): where a list is split by headers, `Space` or `Enter` on a header -
//! or a click on it - folds its group up under it, and `z` folds every group of the screen, or opens them all again.
//! A header shows `▾` open and `▸` folded, and folded says how many rows it hides. The triangle turns, the rows fold
//! up or unfold down, and the count fades in (none of it with reduced motion). The folds are kept per screen while
//! lazyrunner runs, and the picked row is never one a fold hides: `j` `k` step onto its header instead.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use super::Ui;
use super::icons::{self, Icon};
use super::seg::{Seg, seg};
use super::theme::C;
use unicode_width::UnicodeWidthStr;

/// Folds every group of the screen, or opens them all when they all are.
pub const ALL_KEY: &str = "z";
/// What the key reference says of the fold keys.
pub const HEADER_SAID: &str = "fold or unfold the group (on its header)";
pub const ALL_SAID: &str = "fold / unfold every group";
/// How long a group's rows take to fold up or unfold down, the triangle to turn and the count to fade in.
const LASTS: Duration = Duration::from_millis(150);
/// The triangle halfway through its turn.
const TURNING: &str = "◢";

/// Each screen's folded groups (by the screen's list and the group's key), kept while lazyrunner runs, and the
/// groups folding or unfolding now.
#[derive(Default)]
pub struct Folds {
    folded: HashMap<&'static str, HashSet<String>>,
    moving: Vec<Moving>,
}

#[derive(Clone, Debug)]
struct Moving {
    list: &'static str,
    group: String,
    opening: bool,
    at: Instant,
}

impl Folds {
    /// Whether `group` of `list` is folded.
    pub fn folded(&self, list: &str, group: &str) -> bool {
        self.folded.get(list).is_some_and(|groups| groups.contains(group))
    }

    /// How many of `groups` are folded.
    pub fn count<'a>(&self, list: &str, groups: impl IntoIterator<Item = &'a str>) -> usize {
        groups.into_iter().filter(|group| self.folded(list, group)).count()
    }

    /// Folds `group`, or unfolds it; whether it's folded now.
    pub fn toggle(&mut self, list: &'static str, group: &str, now: Instant) -> bool {
        let fold = !self.folded(list, group);
        self.set(list, group, fold, now);
        fold
    }

    /// `z`: folds every one of `groups`, or unfolds them all when they all are; whether they're folded now.
    pub fn all(&mut self, list: &'static str, groups: &[String], now: Instant) -> bool {
        let fold = groups.iter().any(|group| !self.folded(list, group));
        for group in groups {
            self.set(list, group, fold, now);
        }
        fold
    }

    fn set(&mut self, list: &'static str, group: &str, fold: bool, now: Instant) {
        if self.folded(list, group) == fold {
            return;
        }
        let groups = self.folded.entry(list).or_default();
        if fold {
            groups.insert(group.to_string());
        } else {
            groups.remove(group);
        }
        self.moving.retain(|each| now.saturating_duration_since(each.at) < LASTS && !each.is(list, group));
        self.moving.push(Moving { list, group: group.to_string(), opening: !fold, at: now });
    }
}

impl Moving {
    fn is(&self, list: &str, group: &str) -> bool {
        self.list == list && self.group == group
    }
}

/// What the folds draw with: the folds, whether they move (not in the screen tests' frozen frames, nor with reduced
/// motion), the time of the frame and the icon set - for a view that can't borrow the whole `Ui` while it draws.
#[derive(Clone, Copy)]
pub struct Sight<'a> {
    pub folds: &'a Folds,
    pub moves: bool,
    pub now: Instant,
    pub nerd: bool,
}

/// The folds as `ui` draws them.
pub fn sight(ui: &Ui) -> Sight<'_> {
    Sight { folds: &ui.folds, moves: ui.motion.enabled && !ui.reduced_motion, now: ui.now, nerd: ui.nerd }
}

impl Sight<'_> {
    /// `group` folding or unfolding now: whether it's opening, and how far along it is (eased).
    fn progress(&self, list: &str, group: &str) -> Option<(bool, f64)> {
        if !self.moves {
            return None;
        }
        let moving = self.folds.moving.iter().rev().find(|each| each.is(list, group))?;
        let done = self.now.saturating_duration_since(moving.at).as_secs_f64() / LASTS.as_secs_f64();
        (done < 1.0).then(|| (moving.opening, super::motion::ease(done)))
    }

    /// How many of a group's `len` rows show now: all open, none folded, and as many as it has got to while it folds
    /// up or unfolds down.
    pub fn shown(&self, list: &str, group: &str, len: usize) -> usize {
        match self.progress(list, group) {
            Some((opening, done)) => {
                let share = if opening { done } else { 1.0 - done };
                (len as f64 * share).ceil() as usize
            }
            None if self.folds.folded(list, group) => 0,
            None => len,
        }
    }

    /// The header's triangle: `▾` open, `▸` folded, turning between them.
    pub fn mark(&self, list: &str, group: &str) -> &'static str {
        let open = !self.folds.folded(list, group);
        match self.progress(list, group) {
            Some((_, done)) if (1.0 / 3.0..2.0 / 3.0).contains(&done) && !self.nerd => TURNING,
            Some((opening, done)) if done < 0.5 && self.nerd => icons::icon(true, Icon::Fold { open: !opening }),
            Some((opening, done)) if done < 1.0 / 3.0 => icons::icon(false, Icon::Fold { open: !opening }),
            _ => icons::icon(self.nerd, Icon::Fold { open }),
        }
    }

    /// What a folded header adds after its title, fading in as the group folds up: none while it's open.
    pub fn summary(&self, list: &str, group: &str, segs: Vec<Seg>) -> Vec<Seg> {
        if !self.folds.folded(list, group) {
            return Vec::new();
        }
        match self.progress(list, group) {
            Some((_, done)) if done < 1.0 / 3.0 => {
                segs.into_iter().map(|part| Seg { text: " ".repeat(part.text.width()), ..part }).collect()
            }
            Some((_, done)) if done < 2.0 / 3.0 => {
                segs.into_iter().map(|part| Seg { fg: C::DarkGray, ..part }).collect()
            }
            _ => segs,
        }
    }
}

/// Whether a group is folding or unfolding now.
pub fn animating(ui: &Ui) -> bool {
    sight(ui).moves && ui.folds.moving.iter().any(|each| ui.now.saturating_duration_since(each.at) < LASTS)
}

/// How many of a group's `len` rows show now (`Sight::shown`).
pub fn shown(ui: &Ui, list: &str, group: &str, len: usize) -> usize {
    sight(ui).shown(list, group, len)
}

/// The header's triangle (`Sight::mark`).
pub fn mark(ui: &Ui, list: &str, group: &str) -> &'static str {
    sight(ui).mark(list, group)
}

/// What a folded header adds after its title (`Sight::summary`).
pub fn summary(ui: &Ui, list: &str, group: &str, segs: Vec<Seg>) -> Vec<Seg> {
    sight(ui).summary(list, group, segs)
}

/// A header: its triangle, its title (in `color`), and folded, how many rows it hides - `▸ FILES · 12`.
pub fn header(ui: &Ui, list: &str, group: &str, title: &str, color: C, hidden: usize) -> Vec<Seg> {
    let mut segs = vec![seg(format!(" {} {title}", mark(ui, list, group)), color)];
    segs.extend(summary(ui, list, group, vec![seg(format!(" · {hidden}"), C::DarkGray)]));
    segs
}

/// A pickable line of a grouped list: a group's header (its place among the groups), or a row (its place across
/// every group's rows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Header(usize),
    Row(usize),
}

/// What can be picked, in order: each group's header, then its rows while it's open. `groups` are each group's key
/// and how many rows it has.
pub fn entries(folds: &Folds, list: &str, groups: &[(String, usize)]) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut row = 0;
    for (at, (group, len)) in groups.iter().enumerate() {
        out.push(Entry::Header(at));
        if !folds.folded(list, group) {
            out.extend((row..row + len).map(Entry::Row));
        }
        row += len;
    }
    out
}

/// A line of a grouped list as drawn now: a header or a row, and which entry it is - none for a row still folding
/// up, which can't be picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub line: Entry,
    pub entry: Option<usize>,
}

/// The lines a grouped list draws now: each header, and the rows of its group that show while it folds or opens.
pub fn lines(ui: &Ui, list: &str, groups: &[(String, usize)]) -> Vec<Drawn> {
    let (mut out, mut row, mut entry) = (Vec::new(), 0, 0);
    for (at, (group, len)) in groups.iter().enumerate() {
        out.push(Drawn { line: Entry::Header(at), entry: Some(entry) });
        entry += 1;
        let open = !ui.folds.folded(list, group);
        for each in row..row + shown(ui, list, group, *len) {
            out.push(Drawn { line: Entry::Row(each), entry: open.then_some(entry) });
            entry += usize::from(open);
        }
        if open {
            entry += len.saturating_sub(shown(ui, list, group, *len));
        }
        row += len;
    }
    out
}

/// The entry to pick once the folds changed: the one `was` on, or its group's header when that folded.
pub fn kept(entries: &[Entry], groups: &[(String, usize)], was: Option<Entry>) -> usize {
    let Some(was) = was else { return 0 };
    if let Some(at) = entries.iter().position(|entry| *entry == was) {
        return at;
    }
    let Entry::Row(row) = was else { return 0 };
    let mut first = 0;
    for (at, (_, len)) in groups.iter().enumerate() {
        if row < first + len {
            return entries.iter().position(|entry| *entry == Entry::Header(at)).unwrap_or(0);
        }
        first += len;
    }
    0
}

/// The group a row is in.
pub fn group_of(groups: &[(String, usize)], row: usize) -> Option<usize> {
    let mut first = 0;
    for (at, (_, len)) in groups.iter().enumerate() {
        if row < first + len {
            return Some(at);
        }
        first += len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groups() -> Vec<(String, usize)> {
        vec![("a".into(), 2), ("b".into(), 3)]
    }

    #[test]
    fn a_folded_group_keeps_its_header_and_hides_its_rows() {
        let mut folds = Folds::default();
        let now = Instant::now();
        assert_eq!(entries(&folds, "list", &groups()).len(), 7);
        assert!(folds.toggle("list", "a", now));
        assert_eq!(
            entries(&folds, "list", &groups()),
            [Entry::Header(0), Entry::Header(1), Entry::Row(2), Entry::Row(3), Entry::Row(4)]
        );
        assert!(folds.folded("list", "a") && !folds.folded("other", "a"), "kept per screen");
        assert!(!folds.toggle("list", "a", now));
        assert_eq!(folds.count("list", ["a", "b"]), 0);
    }

    #[test]
    fn folding_all_folds_every_group_and_again_opens_them() {
        let mut folds = Folds::default();
        let now = Instant::now();
        let keys: Vec<String> = groups().into_iter().map(|(key, _)| key).collect();
        folds.toggle("list", "a", now);
        assert!(folds.all("list", &keys, now), "one open: all fold");
        assert_eq!(folds.count("list", ["a", "b"]), 2);
        assert!(!folds.all("list", &keys, now), "all folded: all open");
        assert_eq!(entries(&folds, "list", &groups()).len(), 7);
    }

    #[test]
    fn the_pick_moves_onto_the_header_of_a_group_that_folded() {
        let mut folds = Folds::default();
        folds.toggle("list", "b", Instant::now());
        let entries = entries(&folds, "list", &groups());
        assert_eq!(kept(&entries, &groups(), Some(Entry::Row(3))), 3, "row 3 is in b: its header");
        assert_eq!(kept(&entries, &groups(), Some(Entry::Row(1))), 2, "an open row stays");
        assert_eq!(group_of(&groups(), 4), Some(1));
        assert_eq!(group_of(&groups(), 5), None);
    }
}
