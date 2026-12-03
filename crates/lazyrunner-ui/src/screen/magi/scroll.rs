//! Screen B's arms over a session: which arm takes which slot of the Y - the main one on its own side of the hub, the
//! other two paired on the other side, above and below - and where each arm's window of rows sits in its suites. The
//! slots change only when the filter, the deal or the suites do, and then only for a clear lead; a window moves a
//! row a frame to where it's going, follows the suite running unless it was scrolled a moment ago, and keeps the
//! picked suite a row from its ends.

use std::time::{Duration, Instant};

/// How long an arm scrolled by hand keeps still before it follows the run again.
pub const FOLLOW_PAUSE: Duration = Duration::from_secs(5);
/// How far another arm's suites must pass the main arm's before they swap.
const SWAP_LEAD: f64 = 1.25;
/// The rows the wheel scrolls an arm by.
pub const WHEEL_ROWS: usize = 3;

/// Which arm sits in which slot, and whether the Y opens to the left (mirrored).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slots {
    pub main: usize,
    pub upper: usize,
    pub lower: usize,
    pub mirrored: bool,
}

impl Default for Slots {
    fn default() -> Self {
        Self { main: 0, upper: 1, lower: 2, mirrored: false }
    }
}

impl Slots {
    /// `main` in the main slot, the others paired in name order.
    pub fn with_main(main: usize, names: &[String; 3], mirrored: bool) -> Self {
        let mut others: Vec<usize> = (0..3).filter(|arm| *arm != main).collect();
        others.sort_by(|a, b| names[*a].cmp(&names[*b]).then(a.cmp(b)));
        Self { main, upper: others[0], lower: others[1], mirrored }
    }

    /// The arms top to bottom, as `j` and `k` go: the upper, the main, the lower.
    pub fn order(&self) -> [usize; 3] {
        [self.upper, self.main, self.lower]
    }
}

/// The arm whose suites should take the main slot: the one there now unless another passes it by a clear lead.
pub fn main_arm(counts: [usize; 3], incumbent: usize) -> usize {
    let leader = (0..3).rev().max_by_key(|arm| (counts[*arm], *arm == incumbent)).unwrap_or(incumbent);
    let lead = counts[leader] as f64 > counts[incumbent] as f64 * SWAP_LEAD;
    if leader != incumbent && lead { leader } else { incumbent }
}

/// Whether the Y opens to the left: only when that side has more room.
pub fn opens_left((left, right): (i32, i32)) -> bool {
    left > right
}

/// An arm's window: where it's going, where it shows now, when it was last scrolled by hand, and the rows and suites
/// it had last frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scroll {
    pub target: usize,
    pub shown: usize,
    pub touched: Option<Instant>,
    pub room: usize,
    pub count: usize,
}

impl Scroll {
    fn most(&self) -> usize {
        self.count.saturating_sub(self.room)
    }

    /// Keeps suite `at` in the window, a row from its ends.
    pub fn follow(&mut self, at: usize) {
        self.target = follow(self.target, at, self.count, self.room);
    }

    /// Scrolled by hand: `by` rows (a page each way), to the top or to the bottom.
    pub fn scroll(&mut self, by: isize, now: Instant) {
        self.target = self.target.saturating_add_signed(by).min(self.most());
        self.touched = Some(now);
    }

    pub fn page(&self) -> isize {
        self.room.saturating_sub(2).max(1) as isize
    }

    pub fn ends(&mut self, bottom: bool, now: Instant) {
        self.target = if bottom { self.most() } else { 0 };
        self.touched = Some(now);
    }

    /// Whether it was scrolled by hand a moment ago.
    pub fn held(&self, now: Instant) -> bool {
        self.touched.is_some_and(|at| now.saturating_duration_since(at) < FOLLOW_PAUSE)
    }

    /// This frame: `count` suites in `room` rows, following `running` (the first suite running) unless held, the
    /// window a row nearer where it's going - there at once when `still`.
    pub fn settle(&mut self, (count, room): (usize, usize), running: Option<usize>, now: Instant, still: bool) {
        (self.count, self.room) = (count, room);
        if let Some(at) = running.filter(|_| !self.held(now)) {
            self.follow(at);
        }
        self.target = self.target.min(self.most());
        self.shown = match self.shown.cmp(&self.target) {
            _ if still => self.target,
            std::cmp::Ordering::Less => self.shown + 1,
            std::cmp::Ordering::Greater => self.shown - 1,
            std::cmp::Ordering::Equal => self.shown,
        }
        .min(self.most());
    }
}

/// The window's first suite that keeps suite `at` of `count` in `room` rows a row from either end (or at an end of the
/// list), moving `offset` as little as it can.
pub fn follow(offset: usize, at: usize, count: usize, room: usize) -> usize {
    if count <= room {
        return 0;
    }
    let most = count - room;
    if room < 3 {
        return at.saturating_sub(room / 2).min(most);
    }
    let (low, high) = ((at + 2).saturating_sub(room), at.saturating_sub(1));
    offset.clamp(low, high.max(low)).min(most)
}

/// What a row shows: a suite, or how many more there are above or below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Line(usize),
    Above(usize),
    Below(usize),
}

/// The rows of a window from `offset` over `count` suites in `room` rows: the suites, the first row `▲ N MORE` when
/// there are more above, the last `▼ N MORE` when there are more below.
pub fn items(count: usize, room: usize, offset: usize) -> Vec<Item> {
    if count <= room {
        return (0..count).map(Item::Line).collect();
    }
    let offset = offset.min(count - room);
    let mut items: Vec<Item> = (offset..offset + room).map(Item::Line).collect();
    if offset > 0 && room > 1 {
        items[0] = Item::Above(offset + 1);
    }
    if offset + room < count && room > 1 {
        items[room - 1] = Item::Below(count - (offset + room - 1));
    }
    items
}

/// Where an arm was drawn: its rows from `left` to `right`, for the wheel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub arm: usize,
    pub y: i32,
    pub left: i32,
    pub right: i32,
}

/// Screen B's arms over the session: their slots (and the slots before, while they swap), each one's window, where
/// they were drawn, and the suite picked.
#[derive(Clone, Debug, Default)]
pub struct Arms {
    pub slots: Slots,
    key: Option<u64>,
    pub reslot: Option<(Instant, Slots)>,
    pub scroll: [Scroll; 3],
    pub spans: Vec<Span>,
    /// The arm of the suite picked last frame, and that suite.
    pub picked: usize,
    pub pick: Option<String>,
}

impl Arms {
    /// The slots for the arms' suites as `key` fingerprints them (the filter, the deal, which suites): worked out
    /// again only when that changed, swapping only for a clear lead - folding into the hub and out again, unless
    /// `still`.
    pub fn reslot(
        &mut self,
        key: u64,
        (counts, names): ([usize; 3], &[String; 3]),
        room: (i32, i32),
        now: Instant,
        still: bool,
    ) {
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        let main = main_arm(counts, self.slots.main);
        let slots = Slots::with_main(main, names, opens_left(room));
        if slots != self.slots {
            self.reslot = (!still).then_some((now, self.slots));
            self.slots = slots;
        }
    }

    /// The arm drawn at cell (`x`, `y`).
    pub fn at(&self, x: i32, y: i32) -> Option<usize> {
        self.spans.iter().find(|span| span.y == y && (span.left..=span.right).contains(&x)).map(|span| span.arm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_biggest_arm_takes_the_main_slot_only_by_a_clear_lead() {
        assert_eq!(main_arm([3, 3, 3], 0), 0, "balanced: where it was");
        assert_eq!(main_arm([0, 28, 0], 0), 1);
        assert_eq!(main_arm([10, 12, 0], 0), 0, "12 is under 25 % past 10");
        assert_eq!(main_arm([10, 13, 0], 0), 1);
        assert_eq!(main_arm([0, 0, 0], 2), 2);
        let names = ["MELCHIOR-1".to_string(), "BALTHASAR-2".into(), "CASPER-3".into()];
        assert_eq!(Slots::with_main(0, &names, false), Slots::default(), "the canonical places");
        let swapped = Slots::with_main(1, &names, false);
        assert_eq!((swapped.upper, swapped.lower), (2, 0), "the others paired in name order");
        assert_eq!(swapped.order(), [2, 1, 0]);
        assert!(!opens_left((40, 40)) && opens_left((41, 40)), "ties open right");
    }

    #[test]
    fn the_slots_change_only_when_the_suites_do_and_fold_while_they_swap() {
        let names = ["A".to_string(), "B".into(), "C".into()];
        let now = Instant::now();
        let mut arms = Arms::default();
        arms.reslot(1, ([2, 30, 0], &names), (40, 40), now, false);
        assert_eq!((arms.slots.main, arms.reslot.map(|(_, old)| old.main)), (1, Some(0)));
        arms.reslot = None;
        arms.reslot(1, ([40, 0, 0], &names), (40, 40), now, false);
        assert_eq!(arms.slots.main, 1, "the same suites: no change, whatever the counts say");
        arms.reslot(2, ([30, 26, 0], &names), (40, 40), now, true);
        assert_eq!((arms.slots.main, arms.reslot), (1, None), "a lead under 25 %: kept");
        arms.reslot(3, ([40, 26, 0], &names), (40, 40), now, true);
        assert_eq!((arms.slots.main, arms.reslot), (0, None), "reduced motion: at once");
    }

    #[test]
    fn the_window_keeps_the_pick_a_row_from_its_ends() {
        for at in 0..30 {
            let offset = follow(0, at, 30, 9);
            let row = at - offset;
            assert!(offset <= 21, "{at}: {offset}");
            assert!(row >= 1 || offset == 0, "{at}: row {row}");
            assert!(row <= 7 || offset == 21, "{at}: row {row}");
        }
        assert_eq!(follow(10, 14, 30, 9), 10, "already in view: it stays");
        assert_eq!(follow(5, 3, 4, 9), 0, "all fit");
    }

    #[test]
    fn a_window_shows_how_many_more_above_and_below() {
        let shown = items(25, 9, 8);
        assert_eq!(shown.len(), 9);
        assert_eq!((shown[0], shown[8]), (Item::Above(9), Item::Below(9)));
        let hidden: usize = shown
            .iter()
            .map(|item| match item {
                Item::Above(n) | Item::Below(n) => *n,
                Item::Line(_) => 1,
            })
            .sum();
        assert_eq!(hidden, 25, "every suite is a row or counted in a marker");
        assert_eq!(items(25, 9, 0)[0], Item::Line(0));
        assert_eq!(items(25, 9, 99)[8], Item::Line(24), "past the end: the last page");
        assert_eq!(items(5, 9, 3).len(), 5);
    }

    #[test]
    fn a_window_moves_a_row_a_frame_and_follows_the_run_unless_held() {
        let now = Instant::now();
        let mut scroll = Scroll::default();
        scroll.settle((30, 9), None, now, false);
        scroll.scroll(10, now);
        scroll.settle((30, 9), Some(0), now, false);
        assert_eq!((scroll.target, scroll.shown), (10, 1), "scrolled by hand: held, one row this frame");
        scroll.settle((30, 9), Some(0), now, false);
        assert_eq!(scroll.shown, 2);
        let later = now + FOLLOW_PAUSE;
        scroll.settle((30, 9), Some(0), later, true);
        assert_eq!((scroll.target, scroll.shown), (0, 0), "five seconds on it follows the run; still: at once");
        scroll.ends(true, later);
        scroll.settle((30, 9), None, later, true);
        assert_eq!(scroll.shown, 21);
        scroll.settle((12, 9), None, later, true);
        assert_eq!(scroll.shown, 3, "fewer suites: never past the end");
    }
}
