//! The Health tab's pictures (#35): each card's chart - a filled braille area of the last minute, the target dotted
//! across, what's over it red - the stack's share of the machine's memory and CPU, the picked app's side panel (its
//! targets against its readings, its slowest endpoints, its alerts, its last profile), and the log of alerts.

use std::time::Duration;

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::app::Status;
use lazyrunner_core::run::calls::p95;
use lazyrunner_core::run::health::Metric;
use lazyrunner_core::run::profile::short;
use lazyrunner_core::run::requests::{Request, endpoints, slowest_first};
use lazyrunner_core::run::runtime::Counters;

use super::health::Rolled;
use super::icons::Icon;
use super::last_run::{self, Dots};
use super::magi::labels::Labels;
use super::magi::screens::health as nerv;
use super::seg::{EIGHTHS, Seg, eighths, seg};
use super::theme::C;

/// What a card's chart can draw: `v` steps through them, the same on every card; the last four are a .NET app's
/// runtime (#119).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chart {
    Cpu,
    Memory,
    P95,
    Errors,
    Requests,
    Gc,
    Heap,
    ThreadPool,
    Exceptions,
}

/// Seconds between a chart's samples: the metrics' and the runtime's.
const METRICS_SECONDS: usize = 2;
const RUNTIME_SECONDS: usize = 1;

impl Chart {
    pub const ALL: [Self; 9] = [
        Self::Cpu,
        Self::Memory,
        Self::P95,
        Self::Errors,
        Self::Requests,
        Self::Gc,
        Self::Heap,
        Self::ThreadPool,
        Self::Exceptions,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Memory => "memory",
            Self::P95 => "p95",
            Self::Errors => "5xx",
            Self::Requests => "requests/s",
            Self::Gc => "gc",
            Self::Heap => "heap",
            Self::ThreadPool => "thread pool",
            Self::Exceptions => "exceptions",
        }
    }

    pub fn metric(self) -> Option<Metric> {
        match self {
            Self::Cpu => Some(Metric::Cpu),
            Self::Memory => Some(Metric::Memory),
            Self::P95 => Some(Metric::P95),
            Self::Errors => Some(Metric::Errors),
            Self::Gc => Some(Metric::Gc),
            Self::ThreadPool => Some(Metric::Starvation),
            Self::Exceptions => Some(Metric::Exceptions),
            Self::Requests | Self::Heap => None,
        }
    }

    /// Whether it's read from a .NET app's runtime.
    pub fn runtime(self) -> bool {
        matches!(self, Self::Gc | Self::Heap | Self::ThreadPool | Self::Exceptions)
    }

    /// Seconds between its samples.
    pub fn seconds(self) -> usize {
        if self.runtime() { RUNTIME_SECONDS } else { METRICS_SECONDS }
    }

    /// A sample of it as it's said.
    pub fn say(self, value: f64) -> String {
        match (self, self.metric()) {
            (Self::Heap, _) => format!("{value:.0} MB"),
            (_, Some(metric)) => metric.say(value),
            (_, None) => format!("{value:.1}/s"),
        }
    }
}

/// The apps' colours in the capacity bars.
const APPS: [C; 8] = [C::Cyan, C::Green, C::Yellow, C::Magenta, C::Blue, C::DarkCyan, C::DarkGreen, C::DarkYellow];
/// Braille dots from the bottom up: the left column, the right one.
pub(super) const DOTS: [[u32; 4]; 2] = [[0x40, 0x04, 0x02, 0x01], [0x80, 0x20, 0x10, 0x08]];
/// The capacity bar's cells at most.
const CAPACITY: usize = 50;
/// The side panel's rows: its slowest endpoints and the log's lines.
const PANEL_ENDPOINTS: usize = 5;
pub const LOG_LINES: usize = 4;
const RECENT: Duration = Duration::from_secs(60);
const ENDPOINTS: Duration = Duration::from_secs(5 * 60);
/// The cells a target's name takes at least while `,` edits them.
const TARGET_NAME: usize = 12;
/// A reading this close to its target is a warning.
pub const NEAR: f64 = 0.8;

/// How an app is: failing (crashed, or an alert not acknowledged), warning (a breach, an acknowledged alert, a reading
/// near its target), healthy, or stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    Failing,
    Warning,
    Healthy,
    Stopped,
}

/// Whether a reading is near its target, or over it. A thread pool's queue never is: it's a problem only once the pool
/// starves.
fn near(metric: Metric, (value, target): (f64, f64)) -> bool {
    metric != Metric::Starvation && value > target * NEAR
}

pub fn condition(controller: &Controller, index: usize) -> Condition {
    let state = &controller.states[index];
    let key = &controller.apps[index].key;
    let open_alert = controller.health.of(key).any(|breach| breach.alert() && !breach.acknowledged);
    if matches!(state.status, Status::Exited(_) | Status::Error(_)) || open_alert {
        return Condition::Failing;
    }
    if !state.is_up() {
        return Condition::Stopped;
    }
    let near =
        Metric::ALL.iter().any(|&metric| controller.reading(index, metric).is_some_and(|read| near(metric, read)));
    if controller.health.of(key).next().is_some() || near { Condition::Warning } else { Condition::Healthy }
}

/// App `index`'s series for `chart` (oldest first) and its target; none when it has no such reading.
pub fn series(controller: &Controller, index: usize, chart: Chart) -> Option<(Vec<f32>, Option<f64>)> {
    let (app, state) = (&controller.apps[index], &controller.states[index]);
    let kept = |series: &std::collections::VecDeque<f32>| series.iter().copied().collect::<Vec<f32>>();
    let target = chart.metric().map(|metric| metric.target(&app.health));
    let runtime = || controller.runtime_of(&app.key).filter(|_| app.is_dotnet());
    let values = match chart {
        Chart::Cpu => kept(&state.cpu_history),
        Chart::Memory => kept(&state.memory_history),
        Chart::Requests if app.traits().counts_requests => kept(&state.request_history),
        Chart::P95 if app.traits().counts_requests => kept(controller.health.p95.get(&app.key)?),
        Chart::Errors if app.traits().counts_requests => kept(controller.health.errors.get(&app.key)?),
        Chart::Gc => runtime()?.series(|second| second.gc_percent),
        Chart::Heap => runtime()?.series(|second| second.heap_mb),
        Chart::ThreadPool => runtime()?.series(|second| second.queue),
        Chart::Exceptions => runtime()?.series(Counters::exceptions_per_second),
        _ => return None,
    };
    Some((values, target))
}

/// A filled braille area of `series`, `cells` wide and `rows` high (the top row first), stretched across the width:
/// the target dotted across where the area is under it, a cell over it red.
pub fn area(series: &[f32], target: Option<f64>, size: (usize, usize), color: C) -> Vec<Vec<Seg>> {
    area_over(series, &[], target, size, color)
}

/// [`area`] with a thin line behind it: `behind` at each of its samples, none where there's nothing to draw (all of it,
/// when it's empty).
pub fn area_over(
    series: &[f32],
    behind: &[Option<f32>],
    target: Option<f64>,
    (cells, rows): (usize, usize),
    color: C,
) -> Vec<Vec<Seg>> {
    let columns = cells * 2;
    let levels = rows * 4;
    let blank = || vec![seg(" ".repeat(cells), C::Gray)];
    if series.is_empty() || columns == 0 {
        return (0..rows).map(|_| blank()).collect();
    }
    let sample = |column: usize| (column * series.len() / columns).min(series.len() - 1);
    let value = |column: usize| f64::from(series[sample(column)]);
    let drawn = series.iter().chain(behind.iter().flatten());
    let highest = drawn.map(|&value| f64::from(value)).fold(0.0, f64::max);
    let top = target.map_or(highest, |target| highest.max(target * 4.0 / 3.0)).max(f64::EPSILON);
    let level = |value: f64| {
        let level = ((value / top) * levels as f64).round() as usize;
        if value > 0.0 { level.clamp(1, levels) } else { 0 }
    };
    let height = |column: usize| level(value(column));
    let last = |column: usize| behind.get(sample(column)).copied().flatten().map(|value| level(f64::from(value)));
    let strokes = last_run::strokes(&(0..columns).map(last).collect::<Vec<_>>());
    let line = target.map(|target| (((target / top) * levels as f64).round() as usize).clamp(1, levels));
    (0..rows)
        .map(|row| {
            let base = (rows - 1 - row) * 4;
            (0..cells)
                .map(|cell| {
                    let mut bits = 0;
                    let mut last = Dots::default();
                    for (side, dots) in DOTS.iter().enumerate() {
                        let height = height(cell * 2 + side);
                        let filled = height.saturating_sub(base).min(4);
                        bits |= dots.iter().take(filled).fold(0, |all, dot| all | dot);
                        let own = strokes[cell * 2 + side].map(|stroke| stroke.dots(side, base, height));
                        last = last.with(own.unwrap_or_default());
                    }
                    let is_last = bits == 0 && last.over != 0;
                    bits = if bits == 0 { last.over } else { bits & !last.through | last.apart };
                    if let Some(line) = line.filter(|&line| line > base && line <= base + 4)
                        && height(cell * 2) < line
                        && cell % 2 == 0
                    {
                        bits |= DOTS[0][line - base - 1];
                    }
                    let is_over = target.is_some_and(|target| (0..2).any(|side| value(cell * 2 + side) > target));
                    let glyph = char::from_u32(0x2800 + bits).unwrap_or(' ');
                    let color = match () {
                        _ if is_last => last_run::LINE,
                        _ if is_over => C::Red,
                        _ => color,
                    };
                    seg(glyph.to_string(), color)
                })
                .collect()
        })
        .collect()
}

/// A value said in MB or GB.
pub(super) fn megabytes(mb: f64) -> String {
    if mb >= 1024.0 { format!("{:.1} GB", mb / 1024.0) } else { format!("{mb:.0} MB") }
}

/// The stack's share of the machine: its memory and its CPU, a segment per app in its colour to an eighth of a cell,
/// the rest free. The readings are the cards' (`rolled`), so the segments glide as their figures roll.
pub fn capacity(controller: &Controller, rolled: &Rolled, machine_memory: f32, cells: usize) -> Vec<Vec<Seg>> {
    let width = cells.saturating_sub(34).min(CAPACITY);
    if width < 10 {
        return Vec::new();
    }
    let total_memory = f64::from(machine_memory).max(1.0);
    let reading = |at: usize, metric: Metric| rolled.get(&(at, metric)).map_or(0.0, |(value, _)| *value);
    let used: Vec<(usize, f64, f64)> = (0..controller.apps.len())
        .filter(|&at| controller.states[at].is_running())
        .map(|at| (at, reading(at, Metric::Memory), reading(at, Metric::Cpu)))
        .collect();
    let bar = |label: &str, share: &dyn Fn(&(usize, f64, f64)) -> f64, said: String| {
        let mut line = vec![seg(format!(" {label:<7}▕"), C::DarkGray)];
        let mut drawn = 0;
        let steps = EIGHTHS.len();
        for each in &used {
            let filled = ((share(each) * (width * steps) as f64).round() as usize).min((width - drawn) * steps);
            if filled > 0 {
                let cells_of = filled.div_ceil(steps);
                line.push(seg(eighths(filled as f64 / (cells_of * steps) as f64, cells_of), APPS[each.0 % APPS.len()]));
                drawn += cells_of;
            }
        }
        line.push(seg("░".repeat(width - drawn), C::DarkGray));
        line.push(seg(format!("▏ {said}"), C::Gray));
        line
    };
    let memory: f64 = used.iter().map(|(_, memory, _)| memory).sum();
    let cpu: f64 = used.iter().map(|(_, _, cpu)| cpu).sum();
    let free = megabytes((total_memory - memory).max(0.0));
    let memory_said = format!("{} of {} · {free} free", megabytes(memory), megabytes(total_memory));
    let mut legend = vec![seg(format!(" {:<7} ", ""), C::Gray)];
    for (at, ..) in &used {
        legend.push(seg("■ ", APPS[at % APPS.len()]));
        legend.push(seg(format!("{}  ", controller.apps[*at].name), C::DarkGray));
    }
    vec![
        bar("memory", &|(_, memory, _)| memory / total_memory, memory_said),
        bar("cpu", &|(_, _, cpu)| cpu / 100.0, format!("{cpu:.0}% of the machine · {:.0}% headroom", 100.0 - cpu)),
        legend,
    ]
}

/// The stack's last minute: its p95, its requests a second and their share of 5xx, as the header says them.
pub fn stack_minute(controller: &Controller) -> Option<String> {
    let since = jiff::ZonedDateTime::now() - RECENT;
    let recent: Vec<&Request> = controller.requests.items.iter().filter(|request| request.at >= since).collect();
    if recent.is_empty() {
        return None;
    }
    let count = recent.len();
    let failed = recent.iter().filter(|request| request.status >= 500).count();
    let mut times: Vec<f64> = recent.iter().filter_map(|request| request.ms).collect();
    let p95 = p95(&mut times).map_or("-".into(), |p95| format!("{p95:.0} ms"));
    let rate = count as f64 / RECENT.as_secs_f64();
    Some(format!("p95 {p95} · {rate:.1} req/s · {:.1}% 5xx", failed as f64 / count as f64 * 100.0))
}

/// The side panel for app `index`: its targets against its readings, its alerts, its slowest endpoints, its last
/// profile, then `life` - the targets' bars in NERV mode: the most urgent first, so a short screen cuts the least.
pub fn panel(
    (nerd, labels, life): (bool, Option<Labels>, Vec<Vec<Seg>>),
    controller: &Controller,
    index: usize,
    now: std::time::Instant,
    width: usize,
    editing: Option<(usize, &str)>,
) -> Vec<Vec<Seg>> {
    let app = &controller.apps[index];
    let title = nerv::targets(labels, &app.name).unwrap_or_else(|| format!(" {} · targets", app.name));
    let mut lines = vec![vec![seg(title, C::White)]];
    if let Some(editing) = editing {
        lines[0].push(seg(" · editing", C::Cyan));
        lines.extend(editing_lines(controller, index, editing));
        return lines.into_iter().map(|line| super::columns::fit(line, width)).collect();
    }
    lines.push(vec![seg(format!(" {:<14}{:>10}{:>10}", "", "target", "now"), C::DarkGray)]);
    for metric in Metric::ALL.into_iter().filter(|metric| app.is_dotnet() || !metric.runtime()) {
        let target = metric.target(&app.health);
        let over = controller.judged(index, metric).is_some_and(|(value, target)| value > target);
        let (now_said, mark) = match controller.reading(index, metric) {
            Some((value, _)) if over => (metric.say(value), nerv::stamp(labels, true).unwrap_or(seg(" ✗", C::Red))),
            Some(read) if near(metric, read) => (metric.say(read.0), seg(" △", C::Yellow)),
            Some((value, _)) => (metric.say(value), nerv::stamp(labels, false).unwrap_or(seg(" ✓", C::Green))),
            None => ("-".to_string(), seg("", C::Gray)),
        };
        let mut row = vec![seg(format!(" {:<14}{:>10}{:>10}", metric.name(), metric.say(target), now_said), C::Gray)];
        row.push(mark);
        lines.push(row);
    }
    lines.push(Vec::new());
    lines.extend(alert_lines(labels, controller, &app.key, now));
    lines.push(Vec::new());
    lines.extend(slowest_lines(nerd, controller, &app.key, width));
    lines.push(Vec::new());
    lines.push(vec![seg(" PROFILE", C::DarkCyan)]);
    match controller.profiles_of(&app.key).last() {
        Some(last) => {
            let at = last.at.get(11..19).unwrap_or(&last.at);
            let hottest = last.top(1).first().map_or(String::new(), |hot| {
                format!(" · hottest {} {:.0}%", short(&hot.name), hot.own / last.total().max(f64::EPSILON) * 100.0)
            });
            lines.push(vec![seg(format!(" {at}{hottest}"), C::Gray)]);
            lines.push(vec![seg(" p profiles it again · Alt+p opens it", C::DarkGray)]);
        }
        None => lines.push(vec![seg(" p profiles its CPU", C::DarkGray)]),
    }
    if !life.is_empty() {
        lines.push(Vec::new());
        lines.extend(life);
    }
    lines.into_iter().map(|line| super::columns::fit(line, width)).collect()
}

/// App `index`'s targets as `,` edits them: the one being edited with what's typed, the rest as they are.
fn editing_lines(controller: &Controller, index: usize, (field, text): (usize, &str)) -> Vec<Vec<Seg>> {
    let targets = controller.targets(index);
    let named = targets.iter().map(|(name, _)| name.len()).max().unwrap_or_default().max(TARGET_NAME);
    let health = &controller.apps[index].health;
    let mut lines: Vec<Vec<Seg>> = targets
        .iter()
        .enumerate()
        .map(|(at, (name, metric))| {
            if at == field {
                vec![
                    seg(format!(" ▸ {name:<named$}"), C::White),
                    super::seg::on(format!(" {text}▏"), C::FocusText, C::FocusBack),
                ]
            } else {
                vec![seg(format!("   {name:<named$} {}", metric.say(metric.target(health))), C::Gray)]
            }
        })
        .collect();
    lines.push(vec![seg("   errorRate is a share: 0.02 is 2%", C::DarkGray)]);
    lines
}

/// App `app`'s alerts, headed - between hazard stripes in NERV mode while one waits.
fn alert_lines(labels: Option<Labels>, controller: &Controller, app: &str, now: std::time::Instant) -> Vec<Vec<Seg>> {
    let breaches: Vec<_> = controller.health.of(app).collect();
    let waiting = breaches.iter().any(|breach| breach.alert() && !breach.acknowledged);
    let (alerts, color) = nerv::warning(labels, waiting).unwrap_or((" ALERTS".into(), C::DarkCyan));
    let mut lines = vec![vec![seg(alerts, color)]];
    if breaches.is_empty() {
        lines.push(vec![seg(" none", C::DarkGray)]);
    }
    for breach in breaches {
        let lasted = lazyrunner_core::run::format_age(now.saturating_duration_since(breach.since).as_secs_f64());
        let (mark, color, state) = match () {
            _ if breach.alert() && breach.acknowledged => ("!", C::Yellow, " · acknowledged"),
            _ if breach.alert() => ("!", C::Red, " · a acknowledges"),
            _ => ("△", C::Yellow, " · not an alert yet"),
        };
        let text =
            format!(" {mark} {} > {} for {lasted}{state}", breach.metric.name(), breach.metric.say(breach.target));
        lines.push(vec![seg(text, color)]);
    }
    lines
}

/// App `app`'s slowest endpoints over the last 5 minutes, headed.
fn slowest_lines(nerd: bool, controller: &Controller, app: &str, width: usize) -> Vec<Vec<Seg>> {
    let mut lines =
        vec![super::viewbar::heading(nerd, (Icon::Hourglass, C::Yellow), " SLOWEST ENDPOINTS · 5 min", C::DarkCyan)];
    let since = jiff::ZonedDateTime::now() - ENDPOINTS;
    let mine = controller.requests.items.iter().filter(|request| request.app == app && request.at >= since);
    let mut slow = endpoints(mine);
    slow.sort_by(|a, b| slowest_first(a.p95(), b.p95()));
    if slow.is_empty() {
        lines.push(vec![seg(" none in the last 5 minutes", C::DarkGray)]);
    }
    for endpoint in slow.iter().take(PANEL_ENDPOINTS) {
        let path = format!("{} {}", endpoint.method, endpoint.endpoint);
        let took = endpoint.p95().map_or("-   ".into(), |p95| format!("{p95:.0} ms"));
        let tail = format!("{took:>10} {:>4} err", endpoint.errors);
        let room = width.saturating_sub(tail.chars().count() + 2);
        let path: String = path.chars().take(room).collect();
        let errors = if endpoint.errors > 0 { C::Red } else { C::Gray };
        lines.push(vec![seg(format!(" {path:<room$} "), C::Gray), seg(tail, errors)]);
    }
    lines
}

/// The log of alerts and recoveries, the newest first.
pub fn log(controller: &Controller, width: usize) -> Vec<Vec<Seg>> {
    let mut lines = vec![vec![seg(" RECENT ALERTS", C::DarkCyan)]];
    if controller.health.log.is_empty() {
        lines.push(vec![seg(" none yet - a reading over its target for a minute is one", C::DarkGray)]);
    }
    for logged in controller.health.log.iter().rev().take(LOG_LINES) {
        let (mark, color) = if logged.recovered { ("✓", C::Green) } else { ("!", C::Red) };
        lines.push(super::columns::fit(
            vec![seg(format!(" {} ", logged.at), C::DarkGray), seg(format!("{mark} {}", logged.text), color)],
            width,
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(row: &[Seg]) -> String {
        row.iter().map(|part| part.text.as_str()).collect()
    }

    #[test]
    fn a_line_behind_an_area_is_dim_over_it_and_left_out_of_it() {
        let behind = |mb: f32| [Some(mb); 4];
        let over = area_over(&[25.0; 4], &behind(100.0), None, (2, 2), C::Cyan);
        assert_eq!(
            (text(&over[0]), text(&over[1])),
            ("⠉⠉".into(), "⣤⣤".into()),
            "the line at the top, the area under it"
        );
        assert_eq!((over[0][0].fg, over[1][0].fg), (last_run::LINE, C::Cyan));
        let through = area_over(&[100.0; 4], &behind(25.0), None, (2, 2), C::Cyan);
        assert_eq!((text(&through[0]), text(&through[1])), ("⣿⣿".into(), "⣛⣛".into()));
        let near = area_over(&[75.0; 4], &behind(100.0), None, (2, 2), C::Cyan);
        assert_eq!((text(&near[0]).as_str(), near[0][0].fg), ("⣭⣭", C::Cyan), "in one cell: a dot between them");
        let level = area_over(&[100.0; 4], &behind(100.0), None, (2, 2), C::Cyan);
        assert_eq!(level, area(&[100.0; 4], None, (2, 2), C::Cyan), "level with it: the area alone");
    }

    #[test]
    fn a_line_raises_the_charts_top_and_ends_where_the_run_did() {
        let rows = area_over(&[50.0; 4], &[Some(100.0), Some(100.0), None, None], None, (4, 2), C::Cyan);
        assert_eq!(text(&rows[0]), "⠉⠉\u{2800}\u{2800}", "nothing after it");
        assert_eq!(text(&rows[1]), "⣿⣿⣿⣿", "half as high as the line");
    }

    #[test]
    fn a_line_that_jumps_is_drawn_up_to_where_it_goes_on() {
        let rows = area_over(&[0.0, 0.0], &[Some(25.0), Some(100.0)], None, (1, 2), C::Cyan);
        assert_eq!((text(&rows[0]), text(&rows[1])), ("⢸".into(), "⠜".into()));
    }

    #[test]
    fn an_area_fills_up_to_each_reading_with_its_target_dotted_and_what_is_over_it_red() {
        let rows = area(&[0.0, 50.0, 100.0, 150.0], Some(100.0), (4, 2), C::Cyan);
        assert_eq!(rows.len(), 2);
        let text = |row: &Vec<Seg>| row.iter().map(|part| part.text.clone()).collect::<String>();
        assert_eq!(text(&rows[1]).chars().count(), 4);
        assert_eq!(rows[1][3].fg, C::Red, "150 is over 100");
        assert_eq!(rows[1][0].fg, C::Cyan);
        assert!(text(&rows[0]).chars().any(|ch| ch != '\u{2800}'), "the tallest reaches the top row");
        assert_eq!(area(&[], Some(1.0), (4, 2), C::Cyan).len(), 2, "no samples: blank rows");
    }
}
