//! Screen B's Y: the hub, and three arms round it, each a closed parallelogram of line glyphs - `─` along its top and
//! bottom, a slant closing both ends, every row one column on from the one above - joined to the hub by a line. The
//! main arm stands on its own side, leaning `╲`, its rows centred on the hub and as many as the screen's height
//! allows; the other two pair on the other side, the upper leaning `╲` up and away, the lower `╱` down and away, mirror
//! images of each other. A mirrored Y opens to the left, every lean mirrored. Each arm's title sits in its far line,
//! a `▸` at the picked row's hub end, and an amber `┃` on its outer edge shows where its window sits in its suites.

use unicode_width::UnicodeWidthStr;

use super::canvas::{Canvas, hue};
use super::cut;
use super::poly::{ACROSS, Cell, FALLING, RISING, mirror};
use super::rows::{self, Arm, Columns};
use super::scroll::{Item, Slots, Span, items};

/// The hub's size, and the share of the screen's width it stands off the middle towards the paired arms.
pub const HUB_WIDE: i32 = 20;
pub const HUB_TALL: i32 = 5;
const HUB_SHIFT: i32 = 20;
/// The cells of line between the hub and a paired arm, and from the hub to the main arm's near end.
const LINK: i32 = 1;
const MAIN_GAP: i32 = 4;
/// An arm's rows' cells at most, and the least the main arm narrows to before it gives up rows.
const ARM_MOST: i32 = 64;
const WIDE_LEAST: i32 = 24;
/// What an arm without suites says.
pub const EMPTY: &str = "— EMPTY · NO SUITES ON THIS MAGI —";
const EMPTY_SHORTER: [&str; 3] = [EMPTY, "— EMPTY · NO SUITES —", "— EMPTY —"];
const TIP: &str = "▸";
const MARK: char = '┃';

/// The hub's box, its cells inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hub {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Hub {
    pub fn middle(&self) -> i32 {
        (self.top + self.bottom) / 2
    }
}

/// The hub in `width` × `rows`: in the middle - a cell wider on an odd screen, so the Y mirrors cell for cell - or,
/// `shifted`, a little towards the paired arms (the left), leaving the main arm more room.
pub fn hub(width: i32, rows: i32, shifted: bool) -> Hub {
    let wide = HUB_WIDE + (width - HUB_WIDE).rem_euclid(2);
    let left = (width - wide) / 2 - if shifted { width / HUB_SHIFT } else { 0 };
    let top = rows / 2 - HUB_TALL / 2;
    Hub { left, top, right: left + wide - 1, bottom: top + HUB_TALL - 1 }
}

impl Hub {
    fn mirrored(self, width: i32) -> Self {
        Self { left: width - 1 - self.right, right: width - 1 - self.left, ..self }
    }
}

/// The room each side of the hub in the middle, for which way the Y opens.
pub fn sides(width: i32, rows: i32) -> (i32, i32) {
    let hub = hub(width, rows, false);
    (hub.left, width - 1 - hub.right)
}

/// The slots of the Y.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Main,
    Upper,
    Lower,
}

/// A row of an arm: its text's cells, the cell its `▸` takes and its outer edge's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub y: i32,
    pub left: i32,
    pub right: i32,
    pub tip: i32,
    pub far: i32,
}

/// An arm's frame: its outline in order round it, the line to the hub, its rows top to bottom, and where its title
/// goes in its far line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub outline: Vec<Cell>,
    pub link: Vec<Cell>,
    pub rows: Vec<Place>,
    pub title: (i32, i32, i32),
}

impl Frame {
    /// Its mirror image in a screen `width` cells across.
    fn mirrored(self, width: i32) -> Self {
        let x = |at: i32| width - 1 - at;
        let flip = |cells: Vec<Cell>| cells.into_iter().map(|(at, y, glyph)| (x(at), y, mirror(glyph))).collect();
        let rows = self
            .rows
            .into_iter()
            .map(|place| Place {
                y: place.y,
                left: x(place.right),
                right: x(place.left),
                tip: x(place.tip),
                far: x(place.far),
            })
            .collect();
        let (y, left, right) = self.title;
        Self { outline: flip(self.outline), link: flip(self.link), rows, title: (y, x(right), x(left)) }
    }

    /// The cells it was drawn over, row by row, for the wheel.
    fn spans(&self, arm: usize) -> Vec<Span> {
        let mut spans: Vec<Span> = Vec::new();
        for (x, y, _) in &self.outline {
            match spans.iter_mut().find(|span| span.y == *y) {
                Some(span) => (span.left, span.right) = (span.left.min(*x), span.right.max(*x)),
                None => spans.push(Span { arm, y: *y, left: *x, right: *x }),
            }
        }
        spans
    }
}

/// An arm's shape before it's placed: its slot, rows and cells across.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Size {
    slot: Slot,
    rows: i32,
    wide: i32,
}

/// The screen's Y: the hub and each arm's frame, by arm.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub hub: Hub,
    pub frames: [Frame; 3],
}

/// The Y for `slots` in `width` × `rows` with the arms in rows `low` to `high`, each holding `counts` suites,
/// `reach` of the way unfolded.
pub fn layout(
    width: i32,
    rows: i32,
    (low, high): (i32, i32),
    (slots, counts): (Slots, [usize; 3]),
    reach: f64,
) -> Layout {
    let hub = hub(width, rows, true);
    let paired = (hub.top - LINK - 2 - low).min(high - hub.bottom - LINK - 2).max(1);
    let paired_wide = (hub.left - LINK - paired - 4).min(ARM_MOST);
    let need = |arm: usize| counts[arm].max(1) as i32;
    let mut sizes = [Size { slot: Slot::Main, rows: 1, wide: 1 }; 3];
    sizes[slots.upper] = Size { slot: Slot::Upper, rows: need(slots.upper).min(paired), wide: paired_wide };
    sizes[slots.lower] = Size { slot: Slot::Lower, rows: need(slots.lower).min(paired), wide: paired_wide };
    let mut main = need(slots.main).min(high - low - 1).max(1);
    while main > 1 && main_wide(width, &hub, (low, high), main) < WIDE_LEAST {
        main -= 1;
    }
    sizes[slots.main] = Size { slot: Slot::Main, rows: main, wide: main_wide(width, &hub, (low, high), main) };
    let frames = sizes.map(|size| {
        let unfolded = Size {
            rows: ((f64::from(size.rows) * reach).ceil() as i32).clamp(1, size.rows),
            wide: ((f64::from(size.wide) * reach).round() as i32).clamp(2, size.wide.max(2)),
            ..size
        };
        let frame = frame(&hub, (low, high), unfolded);
        if slots.mirrored { frame.mirrored(width) } else { frame }
    });
    Layout { hub: if slots.mirrored { hub.mirrored(width) } else { hub }, frames }
}

/// The main arm's first row with `rows` rows, centred on the hub within the band.
fn main_top(hub: &Hub, (low, high): (i32, i32), rows: i32) -> i32 {
    (hub.middle() - (rows - 1) / 2).clamp(low + 1, (high - rows).max(low + 1))
}

/// The main arm's near end in row `y`: a step out from the hub, a column further each row down.
fn main_near(hub: &Hub, y: i32) -> i32 {
    hub.right + MAIN_GAP + (y - hub.middle())
}

/// The cells across the main arm gets with `rows` rows: to the screen's edge from its lowest line.
fn main_wide(width: i32, hub: &Hub, band: (i32, i32), rows: i32) -> i32 {
    let bottom = main_top(hub, band, rows) + rows;
    (width - 3 - main_near(hub, bottom)).min(ARM_MOST)
}

/// An arm's frame (opening to the right) for its size: rows, near end, far end, and the line to the hub.
fn frame(hub: &Hub, band: (i32, i32), size: Size) -> Frame {
    let Size { slot, rows, wide } = size;
    let (top, near, glyph, outward): (i32, Box<dyn Fn(i32) -> i32>, char, i32) = match slot {
        Slot::Main => (main_top(hub, band, rows) - 1, Box::new(|y| main_near(hub, y)), FALLING, 1),
        Slot::Upper => (hub.top - LINK - rows - 2, Box::new(|y| hub.left - hub.top + y), FALLING, -1),
        Slot::Lower => (hub.bottom + LINK + 1, Box::new(|y| hub.left + hub.bottom - y), RISING, -1),
    };
    let bottom = top + rows + 1;
    let far = |y: i32| near(y) + outward * (wide + 1);
    let (left, right) = (|y: i32| near(y).min(far(y)), |y: i32| near(y).max(far(y)));
    let mut outline: Vec<Cell> = Vec::new();
    for (y, line) in [(top, true), (bottom, false)] {
        let mut cells: Vec<Cell> =
            (left(y)..=right(y)).map(|x| (x, y, if x == left(y) || x == right(y) { glyph } else { ACROSS })).collect();
        if !line {
            cells.reverse();
        }
        outline.extend(cells);
        if line {
            outline.extend((top + 1..bottom).map(|y| (right(y), y, glyph)));
        } else {
            outline.extend((top + 1..bottom).rev().map(|y| (left(y), y, glyph)));
        }
    }
    let places = (top + 1..bottom)
        .map(|y| match outward {
            1 => Place { y, left: near(y) + 2, right: far(y) - 1, tip: near(y) + 1, far: far(y) },
            _ => Place { y, left: far(y) + 1, right: near(y) - 2, tip: near(y) - 1, far: far(y) },
        })
        .collect();
    let link = match slot {
        Slot::Main => (hub.right + 1..near(hub.middle())).map(|x| (x, hub.middle(), ACROSS)).collect(),
        Slot::Upper => (0..LINK).map(|j| (hub.left - 1 - j, hub.top - 1 - j, FALLING)).collect(),
        Slot::Lower => (0..LINK).map(|j| (hub.left - 1 - j, hub.bottom + 1 + j, RISING)).collect(),
    };
    let line = if slot == Slot::Lower { bottom } else { top };
    Frame { outline, link, rows: places, title: (line, left(line) + 2, right(line) - 2) }
}

/// What an arm is drawn with: its suites, the first of them its window shows, whether it's the arm picked, and the
/// clock and stillness the rows spin by.
pub struct Drawn<'a> {
    pub arm: &'a Arm,
    pub offset: usize,
    pub picked: bool,
    pub clock: f64,
    pub still: bool,
    /// Its rows unfolded: their words too.
    pub open: bool,
}

/// Draws an arm in its frame - its outline and line to the hub in orange (amber when picked), its title in its far
/// line, its window of rows, the `▸` at the picked one, the scroll mark - and gives where it went.
pub fn draw(canvas: &mut Canvas, frame: &Frame, drawn: &Drawn, at: usize) -> Vec<Span> {
    let color = if drawn.picked { hue::busy() } else { hue::accent() };
    for (x, y, glyph) in frame.outline.iter().chain(&frame.link) {
        canvas.set(*x, *y, *glyph, color);
    }
    for place in &frame.rows {
        canvas.hush(place.left.min(place.tip), place.y, (place.right - place.left).unsigned_abs() as usize + 2, 1);
    }
    if !drawn.open {
        return frame.spans(at);
    }
    title(canvas, frame, drawn);
    let lines = &drawn.arm.lines;
    let Some(first) = frame.rows.first() else { return frame.spans(at) };
    if lines.is_empty() {
        let wide = (first.right - first.left + 1).max(0);
        let fits = EMPTY_SHORTER.iter().find(|text| text.width() as i32 <= wide).copied();
        let text = cut(fits.unwrap_or(EMPTY), wide as usize);
        let x = first.left + (wide - text.width() as i32) / 2;
        canvas.put(x, first.y, &text, hue::accent_dim(), None, false);
        return frame.spans(at);
    }
    let columns: Columns = rows::columns(lines, (first.right - first.left + 1).max(0) as usize);
    let room = frame.rows.len();
    for (item, place) in items(lines.len(), room, drawn.offset).iter().zip(&frame.rows) {
        match item {
            Item::Line(index) => {
                let line = &lines[*index];
                rows::row(canvas, line, (place.left, place.y), &columns, (drawn.clock, drawn.still));
                if line.picked {
                    canvas.put(place.tip, place.y, TIP, hue::busy(), None, true);
                }
            }
            Item::Above(more) | Item::Below(more) => {
                let arrow = if matches!(item, Item::Above(_)) { "▲" } else { "▼" };
                canvas.put(place.left + 2, place.y, &format!("{arrow} {more} MORE"), hue::accent_dim(), None, false);
            }
        }
    }
    scroll_mark(canvas, frame, (lines.len(), drawn.offset));
    frame.spans(at)
}

/// The arm's name and count in its far line, bright when it's picked.
fn title(canvas: &mut Canvas, frame: &Frame, drawn: &Drawn) {
    let (y, left, right) = frame.title;
    let room = (right - left + 1 - 2).max(0) as usize;
    let text = cut(&format!("{} · {}", drawn.arm.name, drawn.arm.summary()), room);
    let color = if drawn.picked { hue::busy() } else { hue::accent_dim() };
    canvas.put(left, y, &format!(" {text} "), color, None, true);
}

/// Where the window sits in the suites: a run of the outer edge in bright amber, as long as the window's share.
fn scroll_mark(canvas: &mut Canvas, frame: &Frame, (count, offset): (usize, usize)) {
    let room = frame.rows.len();
    if count <= room || room == 0 {
        return;
    }
    let offset = offset.min(count - room);
    let from = offset * room / count;
    let to = ((offset + room) * room).div_ceil(count).clamp(from + 1, room);
    for place in &frame.rows[from..to] {
        canvas.set(place.far, place.y, MARK, hue::busy());
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    const BAND: (i32, i32) = (4, 30);

    fn laid(slots: Slots, counts: [usize; 3]) -> Layout {
        layout(120, 35, BAND, (slots, counts), 1.0)
    }

    fn cells(frame: &Frame) -> HashSet<(i32, i32)> {
        frame.outline.iter().chain(&frame.link).map(|(x, y, _)| (*x, *y)).collect()
    }

    #[test]
    fn every_arm_is_a_closed_slanted_frame_a_column_a_row() {
        for counts in [[0, 0, 0], [25, 2, 0], [3, 3, 3], [40, 40, 40]] {
            let layout = laid(Slots::default(), counts);
            for (arm, frame) in layout.frames.iter().enumerate() {
                let outline = &frame.outline;
                let next = outline.iter().cycle().skip(1);
                for ((x, y, _), (nx, ny, _)) in outline.iter().zip(next) {
                    assert!((x - nx).abs() <= 1 && (y - ny).abs() <= 1, "{counts:?} arm {arm}: a gap at {x},{y}");
                }
                assert!(outline.iter().all(|(.., glyph)| *glyph != '│'), "{counts:?} arm {arm}: a straight end");
                let shifts: Vec<i32> = frame.rows.windows(2).map(|pair| pair[1].left - pair[0].left).collect();
                assert!(shifts.iter().all(|shift| shift.abs() == 1), "{counts:?} arm {arm}: {shifts:?}");
                assert!(!frame.rows.is_empty(), "{counts:?} arm {arm}: always a row");
            }
        }
    }

    #[test]
    fn the_arms_lean_away_from_the_hub_and_a_mirrored_y_mirrors_every_lean() {
        let layout = laid(Slots::default(), [9, 4, 4]);
        let leans = |frame: &Frame| {
            frame.outline.iter().map(|(.., glyph)| *glyph).filter(|glyph| *glyph != ACROSS).collect::<HashSet<_>>()
        };
        assert_eq!(leans(&layout.frames[0]), HashSet::from([FALLING]), "the main arm leans ╲");
        assert_eq!(leans(&layout.frames[1]), HashSet::from([FALLING]), "the upper arm ╲");
        assert_eq!(leans(&layout.frames[2]), HashSet::from([RISING]), "the lower arm ╱");
        assert!(layout.frames[0].rows[0].left > layout.hub.right - MAIN_GAP, "the main arm on the right");
        let mirrored = laid(Slots { mirrored: true, ..Slots::default() }, [9, 4, 4]);
        for (plain, mirrored) in layout.frames.iter().zip(&mirrored.frames) {
            let flipped: HashSet<Cell> =
                plain.outline.iter().map(|(x, y, glyph)| (119 - x, *y, mirror(*glyph))).collect();
            assert_eq!(flipped, mirrored.outline.iter().copied().collect::<HashSet<_>>());
        }
        assert_eq!(mirrored.hub, layout.hub.mirrored(120), "the hub mirrored with it");
    }

    #[test]
    fn the_paired_arms_are_mirror_images_with_the_same_room_and_never_overlap() {
        for (width, rows) in [(100, 29), (120, 35), (200, 59), (101, 30)] {
            let band = (4, rows - 5);
            for counts in [[0, 0, 0], [30, 0, 3], [3, 30, 30], [1, 2, 0]] {
                let layout = layout(width, rows, band, (Slots::default(), counts), 1.0);
                let (upper, lower) = (&layout.frames[1], &layout.frames[2]);
                let width_of = |frame: &Frame| frame.rows[0].right - frame.rows[0].left;
                assert_eq!(width_of(upper), width_of(lower), "{width}x{rows} {counts:?}: the same span");
                if counts[1] == counts[2] {
                    let middle = layout.hub.top + layout.hub.bottom;
                    let flipped: HashSet<(i32, i32)> = cells(upper).iter().map(|(x, y)| (*x, middle - y)).collect();
                    assert_eq!(flipped, cells(lower), "{width}x{rows} {counts:?}: mirror images");
                }
                let mut seen = HashSet::new();
                for frame in &layout.frames {
                    for (x, y) in cells(frame) {
                        assert!(seen.insert((x, y)), "{width}x{rows} {counts:?}: {x},{y} twice");
                        assert!((band.0..=band.1).contains(&y) && (1..width - 1).contains(&x), "{x},{y} off the band");
                        let hub = &layout.hub;
                        assert!(!((hub.left..=hub.right).contains(&x) && (hub.top..=hub.bottom).contains(&y)));
                    }
                }
            }
        }
    }

    #[test]
    fn the_main_arm_takes_the_height_and_an_empty_arm_only_its_row() {
        let layout = laid(Slots { main: 1, upper: 2, lower: 0, mirrored: false }, [0, 28, 0]);
        assert_eq!(layout.frames[1].rows.len(), 25, "the big arm: the whole band");
        assert_eq!((layout.frames[0].rows.len(), layout.frames[2].rows.len()), (1, 1), "the empty: one row");
        let few = laid(Slots::default(), [3, 2, 0]);
        assert_eq!(few.frames.iter().map(|frame| frame.rows.len()).collect::<Vec<_>>(), [3, 2, 1], "what they need");
        let link = &layout.frames[1].link;
        assert!(link.iter().all(|(_, y, glyph)| *y == layout.hub.middle() && *glyph == ACROSS), "a level line in");
        assert_eq!(link.first().map(|(x, ..)| *x), Some(layout.hub.right + 1), "from the hub");
    }

    #[test]
    fn the_scroll_mark_is_as_long_as_the_windows_share_and_where_it_sits() {
        let layout = laid(Slots::default(), [30, 0, 0]);
        let frame = &layout.frames[0];
        let room = frame.rows.len();
        let marked = |offset: usize| {
            let mut canvas = Canvas::new(120, 36);
            scroll_mark(&mut canvas, frame, (30, offset));
            frame
                .rows
                .iter()
                .enumerate()
                .filter(|(_, place)| canvas.glyph(place.far, place.y) == Some(MARK))
                .map(|(at, _)| at)
                .collect::<Vec<_>>()
        };
        let top = marked(0);
        assert_eq!(top.first(), Some(&0));
        assert_eq!(top.len(), (room * room).div_ceil(30));
        let bottom = marked(30 - room);
        assert_eq!(bottom.last(), Some(&(room - 1)), "at the end: the mark at the bottom");
        assert!(marked(0).len() < room, "a share of the edge");
    }
}
