//! A suite's row on screen B's arms: a spinner while it runs (else what it came to), its name, its bar - a bright
//! sweep running along it while it runs - its counts, its state and its time, the columns giving way in that order
//! from the end as the arm narrows.

use lazyrunner_core::run::suites::Status;
use unicode_width::UnicodeWidthStr;

use super::canvas::{Canvas, Rgb, hue, mix};
use super::cut;

/// A row's name at most and at least, its bar at least, its state's and its time's cells.
const NAME_MOST: usize = 24;
const NAME_LEAST: usize = 8;
pub const BAR_LEAST: usize = 6;
const STATE_WIDE: usize = 7;
const TIME_WIDE: usize = 6;
/// The spinner's frames and how many a second; the sweep's speed (cells a second) and width.
const SPINNER: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
pub const SPINNER_STILL: char = '▶';
const SPIN: f64 = 12.0;
const SWEEP: f64 = 24.0;
const SWEEP_WIDE: i32 = 4;

/// A suite's row.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub key: String,
    pub name: String,
    pub passed: usize,
    pub failed: usize,
    pub total: usize,
    /// Tests the run under way has finished.
    pub done: usize,
    pub status: Status,
    pub picked: bool,
    /// How long it has run, or its last run took.
    pub seconds: Option<f64>,
}

impl Line {
    pub fn running(&self) -> bool {
        self.status == Status::Running
    }

    /// Where it sorts while a run is under way: running, then queued, then the rest.
    pub fn rank(&self) -> u8 {
        match self.status {
            Status::Running => 0,
            Status::Queued => 1,
            _ => 2,
        }
    }
}

/// An arm of the star: its name and its suites.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arm {
    pub name: String,
    pub lines: Vec<Line>,
}

impl Arm {
    /// Its count: its suites, how many run and how many failed - or none.
    pub fn summary(&self) -> String {
        let running = self.lines.iter().filter(|line| line.running()).count();
        let failed = self.lines.iter().filter(|line| matches!(line.status, Status::Failed | Status::Error)).count();
        let count = self.lines.len();
        if count == 0 {
            return "NO SUITES".into();
        }
        let mut parts = vec![format!("{count} SUITE{}", if count == 1 { "" } else { "S" })];
        if running > 0 {
            parts.push(format!("{running} RUNNING"));
        }
        if failed > 0 {
            parts.push(format!("{failed} FAILED"));
        }
        parts.join(" · ")
    }
}

/// The columns an arm's rows take: the name's cells, the bar's, and which of the counts, the state and the time fit
/// - the time goes first, then the counts, then the bar, then the name shrinks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Columns {
    pub name: usize,
    pub bar: usize,
    pub counts: Option<usize>,
    pub state: bool,
    pub time: bool,
}

impl Columns {
    fn fixed(&self, bar: bool) -> usize {
        2 + self.name
            + 1
            + if bar { BAR_LEAST + 1 } else { 0 }
            + self.counts.map_or(0, |cells| cells + 1)
            + if self.state { STATE_WIDE + 1 } else { 0 }
            + if self.time { TIME_WIDE + 1 } else { 0 }
    }
}

pub fn columns(lines: &[Line], wide: usize) -> Columns {
    let name = lines.iter().map(|line| line.name.width()).max().unwrap_or(0).min(NAME_MOST);
    let counts =
        lines.iter().map(|line| counts(line).iter().map(|(text, _)| text.width()).sum::<usize>()).max().unwrap_or(0);
    let mut columns = Columns { name, bar: 0, counts: Some(counts), state: true, time: true };
    let mut bar = true;
    loop {
        if wide >= columns.fixed(bar) {
            columns.bar = if bar { wide - columns.fixed(bar) + BAR_LEAST } else { 0 };
            return columns;
        }
        match () {
            _ if columns.time => columns.time = false,
            _ if columns.counts.is_some() => columns.counts = None,
            _ if bar => bar = false,
            _ if columns.name > NAME_LEAST => columns.name -= 1,
            _ if columns.state => columns.state = false,
            _ => return columns,
        }
    }
}

/// A suite's state, and its colour.
pub fn state(line: &Line) -> (&'static str, Rgb) {
    match line.status {
        Status::Running => ("RUNNING", hue::busy()),
        Status::Queued => ("QUEUED", hue::accent_dim()),
        Status::Passed => ("PASSED", hue::good()),
        Status::Failed => ("FAILED", hue::bad()),
        Status::Error => ("ERROR", hue::bad()),
        Status::Cancelled => ("STOPPED", hue::accent_dim()),
        Status::Idle => ("IDLE", hue::accent_dim()),
    }
}

/// A row's mark: the spinner while it runs (still: a fixed mark), else what it came to.
pub fn mark(line: &Line, clock: f64, still: bool) -> char {
    match line.status {
        Status::Running if still => SPINNER_STILL,
        Status::Running => SPINNER[(clock * SPIN) as usize % SPINNER.len()],
        Status::Queued => '◦',
        Status::Passed => '✓',
        Status::Failed | Status::Error => '✗',
        Status::Cancelled => '■',
        Status::Idle => '·',
    }
}

/// A row's counts: done of all while it runs, else passed, failed and all.
fn counts(line: &Line) -> Vec<(String, Rgb)> {
    if matches!(line.status, Status::Running | Status::Queued) {
        return vec![(format!("{}/{}", line.done, line.total), hue::busy())];
    }
    let failed = if line.failed > 0 { hue::bad() } else { hue::accent_dim() };
    vec![
        (line.passed.to_string(), hue::good()),
        ("/".into(), hue::accent_dim()),
        (line.failed.to_string(), failed),
        (format!("/{}", line.total), hue::accent()),
    ]
}

/// A row's time: seconds, or minutes and seconds.
pub fn time(seconds: f64) -> String {
    if seconds < 60.0 {
        format!("{seconds:.1}s")
    } else {
        format!("{}m{:02}s", seconds as u64 / 60, seconds as u64 % 60)
    }
}

/// A suite's row from cell (`x`, `y`): its mark, its name (solid orange when picked), its bar, then its counts, its
/// state and its time as they fit.
pub fn row(canvas: &mut Canvas, line: &Line, (x, y): (i32, i32), columns: &Columns, (clock, still): (f64, bool)) {
    let (state_text, color) = state(line);
    let mut x = x;
    let mut glyph = [0u8; 4];
    x += canvas.put(x, y, mark(line, clock, still).encode_utf8(&mut glyph), color, None, true) as i32;
    x += canvas.put(x, y, " ", color, None, false) as i32;
    let name = cut(&line.name, columns.name);
    let name = format!("{name}{}", " ".repeat(columns.name.saturating_sub(name.width())));
    let (fg, bg) = if line.picked { (hue::ink(), Some(hue::accent())) } else { (color, None) };
    canvas.put(x, y, &name, fg, bg, true);
    x += columns.name as i32 + 1;
    if columns.bar > 0 {
        bar(canvas, (x, y), columns.bar, line, (clock, still));
        x += columns.bar as i32 + 1;
    }
    if let Some(cells) = columns.counts {
        let parts = counts(line);
        let used: usize = parts.iter().map(|(text, _)| text.width()).sum();
        let mut at = x + cells.saturating_sub(used) as i32;
        for (text, color) in &parts {
            at += canvas.put(at, y, text, *color, None, false) as i32;
        }
        x += cells as i32 + 1;
    }
    if columns.state {
        canvas.put(x, y, &format!("{state_text:<STATE_WIDE$}"), color, None, true);
        x += STATE_WIDE as i32 + 1;
    }
    if columns.time {
        let text = line.seconds.map(time).unwrap_or_default();
        canvas.put(x, y, &format!("{text:>TIME_WIDE$}"), hue::accent_dim(), None, false);
    }
}

/// A suite's bar `wide` cells from (`x`, `y`): running, what's done so far solid and the rest dashed with a bright
/// sweep running along it; queued, dashed and dim; else its passed and failed tests solid and the rest pale.
pub fn bar(canvas: &mut Canvas, (x, y): (i32, i32), wide: usize, line: &Line, (clock, still): (f64, bool)) {
    let share = |count: usize| if line.total == 0 { 0 } else { (count * wide).div_ceil(line.total).min(wide) };
    let sweep = |at: i32| {
        let lap = wide as i32 + SWEEP_WIDE * 2;
        let head = (clock * SWEEP) as i32 % lap.max(1) - SWEEP_WIDE;
        !still && (head..head + SWEEP_WIDE).contains(&at)
    };
    let mut glyph = [0u8; 4];
    for at in 0..wide as i32 {
        let (symbol, color) = match line.status {
            Status::Running if (at as usize) < share(line.done) => {
                ('█', if sweep(at) { mix(hue::good(), hue::bright(), 0.5) } else { hue::good() })
            }
            Status::Running => ('╌', if sweep(at) { hue::busy() } else { hue::accent_dim() }),
            Status::Queued => ('╌', hue::accent_dim()),
            _ => {
                let (failed, passed) = (share(line.failed), share(line.passed));
                let passed = passed.min(wide.saturating_sub(failed));
                match at as usize {
                    at if at < passed => ('█', hue::good()),
                    at if at < passed + failed => ('▓', hue::bad()),
                    _ => ('░', hue::good_dim()),
                }
            }
        };
        canvas.put(x + at, y, symbol.encode_utf8(&mut glyph), color, None, false);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub fn line(arm: usize, at: usize, status: Status) -> Line {
        Line {
            key: format!("{arm}.{at}"),
            name: format!("Suite{arm}{at}"),
            passed: 3,
            failed: usize::from(at == 0),
            total: 5,
            done: 2,
            status,
            picked: false,
            seconds: Some(1.5),
        }
    }

    #[test]
    fn the_columns_give_way_time_first_then_the_counts_then_the_bar() {
        let lines = vec![line(0, 0, Status::Passed)];
        let wide = columns(&lines, 60);
        assert!(wide.time && wide.counts.is_some() && wide.state && wide.bar >= BAR_LEAST);
        let narrow = columns(&lines, 32);
        assert!(!narrow.time && narrow.counts.is_some() && narrow.bar >= BAR_LEAST, "{narrow:?}");
        let tight = columns(&lines, 26);
        assert!(!tight.time && tight.counts.is_none() && tight.bar >= BAR_LEAST, "{tight:?}");
        let tighter = columns(&lines, 19);
        assert_eq!((tighter.bar, tighter.name, tighter.state), (0, 7, true), "the bar goes before the name shrinks");
    }

    #[test]
    fn a_running_suite_spins_and_its_bar_sweeps_a_finished_one_stands_still() {
        let running = line(0, 1, Status::Running);
        assert_ne!(mark(&running, 0.0, false), mark(&running, 0.1, false), "the spinner turns");
        assert_eq!(mark(&running, 0.0, true), SPINNER_STILL, "still: a fixed mark");
        assert_eq!((mark(&line(0, 1, Status::Passed), 0.0, false), state(&running).0), ('✓', "RUNNING"));
        let drawn = |line: &Line, clock: f64, still: bool| {
            let mut canvas = Canvas::new(20, 1);
            bar(&mut canvas, (0, 0), 20, line, (clock, still));
            let area = ratatui::layout::Rect::new(0, 0, 20, 1);
            let mut buf = ratatui::buffer::Buffer::empty(area);
            canvas.flush(&mut buf, area, false);
            buf
        };
        let (early, later) = (drawn(&running, 0.3, false), drawn(&running, 0.6, false));
        assert!(early.content.iter().any(|cell| cell.symbol() == "╌"), "the rest dashed");
        assert_ne!(early, later, "the sweep moves");
        assert_eq!(drawn(&running, 0.3, true), drawn(&running, 0.6, true), "still: no sweep");
        let finished = drawn(&line(0, 1, Status::Passed), 0.3, false);
        assert!(finished.content.iter().all(|cell| cell.symbol() != "╌"), "a finished bar has no dashes");
        assert_eq!(finished, drawn(&line(0, 1, Status::Passed), 0.6, false));
        assert_eq!(time(4.25), "4.2s");
        assert_eq!(time(125.0), "2m05s");
    }
}
