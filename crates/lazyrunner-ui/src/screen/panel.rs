//! The control panel below the columns: a rule with the theme's name, the header (the lazyrunner chip, the
//! summary, branch, database and folder), the keys that matter now as keycaps, a notice line, and the log. The
//! settings live in the , menu.

use lazyrunner_core::links;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::app::Status as AppStatus;

use super::actions::Run;
use super::columns::{self, hue_color};
use super::icons::{self, Icon};
use super::magi::nerv;
use super::motion::Spot;
use super::mouse::Target;
use super::seg::{Seg, beads, limit, on, seg, width};
use super::theme::{C, no_color};
use super::{Ui, bundle, status};

const SPARKLE: [char; 2] = ['✦', '✧'];
/// The header's bar of the apps up while they start, a bead an app, this many at most; and its spinner with reduced
/// motion.
const MOST_BEADS: usize = 12;
const STILL_SPINNER: &str = "●";
const DEFAULT_LOG_LINES: usize = 5;
/// "panelLogLines" beyond this is a typo, not a wish.
const MAX_LOG_LINES: usize = 50;

pub fn rows(ui: &mut Ui, controller: &Controller, cells: usize) -> Vec<Vec<Seg>> {
    let mut rows = Vec::new();
    let tag = if ui.theme.id != "default" || no_color() { format!(" {} ", ui.theme.name) } else { String::new() };
    let rule = cells.saturating_sub(tag.chars().count());
    let mut rule =
        if nerv::is_on(ui) { nerv::header(ui, nerv::LOGS, rule) } else { super::worktrees::rule(ui, controller, rule) };
    rule.push(seg(tag, C::DarkGray));
    rows.push(rule);
    rows.push(header(ui, controller, cells));
    rows.push(if ui.follow.on {
        super::screens::shaken(ui, super::follow::ticker(ui, cells))
    } else {
        super::screens::shaken(ui, hints(ui, controller, cells))
    });
    rows.push(ui.scrolling_row(notice(ui, controller), 0, cells));
    let count = controller.config["panelLogLines"]
        .as_u64()
        .map_or(DEFAULT_LOG_LINES, |n| usize::try_from(n).unwrap_or(MAX_LOG_LINES).min(MAX_LOG_LINES));
    let entries: Vec<_> = controller.log.iter().rev().take(count).collect();
    let newest = entries.first().map(|entry| format!("{} {}", entry.time, entry.text));
    if newest != ui.log_newest.as_ref().map(|(text, _)| text.clone()) {
        // The first line lazyrunner shows was there already: only a new one slides in.
        let at = if ui.log_newest.is_none() { ui.now.checked_sub(SLIDE).unwrap_or(ui.now) } else { ui.now };
        ui.log_newest = newest.map(|text| (text, at));
    }
    let slid = sliding(ui).then(|| ui.log_newest.as_ref().map(|(_, at)| ui.now.saturating_duration_since(*at)));
    for (at, entry) in entries.iter().enumerate().rev() {
        let mut row = vec![seg(format!(" {} ", entry.time), C::DarkGray)];
        if at == 0
            && let Some(Some(since)) = slid
        {
            let left = 1.0 - since.as_secs_f64() / SLIDE.as_secs_f64();
            row.push(seg(" ".repeat((left * SLIDE_CELLS as f64).round() as usize), C::Gray));
        }
        let color = hue_color(entry.hue);
        let (mark, text) = marked(&entry.text, color);
        row.push(mark);
        // A line that doesn't fit scrolls sideways; its time and mark stay.
        let keep = row.len();
        match bundle::written(text) {
            Some(zip) => {
                // The zip's path is a link: its line doesn't scroll, which would merge it away.
                ui.links.push(links::Target::File { path: zip.into(), line: None, column: None });
                let mut path = seg(zip, color).at(Target::Reveal(ui.links.len() - 1));
                path.underline = true;
                row.extend([seg(bundle::WRITTEN, color), path, seg(bundle::SHARE, color)]);
                rows.push(row);
            }
            None => match super::settings_change::mention(text) {
                Some((start, end)) => {
                    // A field's name is a link to it in the settings editor: its line doesn't scroll.
                    ui.field_links.push(text[start..end].to_string());
                    let mut field = seg(&text[start..end], color).at(Target::Field(ui.field_links.len() - 1));
                    field.underline = true;
                    row.extend([seg(&text[..start], color), field, seg(&text[end..], color)]);
                    rows.push(row);
                }
                None => {
                    row.push(seg(text.to_string(), color));
                    rows.push(ui.scrolling_row(row, keep, cells));
                }
            },
        }
    }
    for _ in entries.len()..count {
        rows.push(Vec::new());
    }
    rows
}

/// The lazyrunner chip shimmers while something builds; a sparkle banner celebrates "ready". It fits `cells`: the
/// summary first, then the branch, then the chips (cut with `…`), then the database and the folder - the folder going
/// first.
fn header(ui: &mut Ui, controller: &Controller, cells: usize) -> Vec<Seg> {
    let lead = lead(ui, controller);
    let chips = chips(ui, controller);
    let mut branch = vec![
        super::branches::chip(ui, format!("   {} {}", icons::icon(ui.nerd, Icon::Branch), controller.branch))
            .at(Target::Branch),
    ];
    if let Some(chip) = super::branch_changes::chip(ui, controller) {
        branch.push(chip.at(Target::Branch)); // a click shows them (Alt+g)
    }
    let mut database = vec![
        seg(format!("   {} ", icons::icon(ui.nerd, Icon::Database)), C::DarkGray),
        seg(controller.db_label.clone().unwrap_or_else(|| "n/a".into()), C::Yellow),
    ];
    if let Some(pending) = super::migrations_rail::pending(controller) {
        database.push(seg(format!(" ○ {pending}"), C::Yellow)); // migrations pending on it
    }
    let folder = vec![seg(format!("   {}", controller.root.display()), C::DarkGray)];
    let Some(mark) = nerv::mark(ui) else { return fit_header(lead, branch, chips, [database, folder], cells) };
    let room = cells.saturating_sub(width(std::slice::from_ref(&mark)));
    let mut segs = fit_header(lead, branch, chips, [database, folder], room);
    segs.push(seg(" ".repeat(room.saturating_sub(width(&segs))), C::Gray));
    segs.push(mark);
    segs
}

/// The header's parts in `cells`, by priority: all of `lead`, the `branch` when the whole of it fits, the chips as far
/// as they fit (cut with `…`), then each of `places` while the whole of it fits.
fn fit_header(lead: Vec<Seg>, branch: Vec<Seg>, chips: Vec<Seg>, places: [Vec<Seg>; 2], cells: usize) -> Vec<Seg> {
    let mut segs = limit(&lead, cells);
    let mut room = cells.saturating_sub(width(&segs));
    if width(&branch) <= room {
        room -= width(&branch);
        segs.extend(branch);
    }
    if width(&chips) > room {
        segs.extend(limit(&chips, room));
        return segs;
    }
    room -= width(&chips);
    segs.extend(chips);
    for place in places {
        if width(&place) > room {
            break;
        }
        room -= width(&place);
        segs.extend(place);
    }
    segs
}

/// The lazyrunner chip and the summary: a spinner and a bar of the apps up while they start, a mark when it failed.
fn lead(ui: &Ui, controller: &Controller) -> Vec<Seg> {
    let tick = ui.tick();
    let busy = controller.building.is_some() || controller.npm_ci.is_some();
    let reduced = ui.reduced_motion;
    let chip = if !reduced && busy && tick % 8 < 4 { C::Blue } else { C::Cyan };
    let mut segs = vec![on(" lazyrunner ", C::Black, chip)];
    match &controller.celebrate {
        Some((text, _)) => {
            let spark = if reduced { SPARKLE[0] } else { SPARKLE[(tick / 2) as usize % 2] };
            segs.push(seg(format!("  {spark} {text} {spark}"), C::Green));
        }
        None => {
            let summary = status::summary(controller);
            match summary.starting {
                Some((up, of)) => {
                    let spinner = if reduced { STILL_SPINNER } else { columns::spinner(ui) };
                    segs.push(seg(format!("  {spinner} {}", summary.text), summary.color));
                    let (filled, track) = beads(up, of, MOST_BEADS);
                    segs.extend([seg(" ", C::Gray), seg(filled, C::Green), seg(track, C::DarkGray)]);
                }
                None => segs.push(seg(format!("  {}", summary.line(ui.nerd)), summary.color)),
            }
        }
    }
    segs.extend(nerv::build_label(ui, controller));
    segs
}

/// What's going on besides the apps: following an agent, the tasks, the jumps, the tests, what's new in each view,
/// coverage, ports and the last snapshot. A run's new errors show in its column and in E, the alerts in its column and
/// on the Health tab: the header keeps to what's going on.
fn chips(ui: &mut Ui, controller: &Controller) -> Vec<Seg> {
    let mut segs = Vec::new();
    if ui.follow.on {
        let who = super::follow::chip_name(ui, controller);
        segs.push(seg(format!("   {} following {who}", icons::icon(ui.nerd, Icon::Watching)), C::Magenta));
    }
    segs.extend(super::agent_chips::chips(ui, controller));
    segs.extend(super::task_chips::chips(ui, controller));
    if let Some(pinned) = super::save_points::chip(ui, controller) {
        segs.push(pinned.at(Target::Screen(super::screens::Screen::Database))); // a click opens d
    }
    if let Some((at, of)) = ui.jumps.count() {
        segs.push(seg(format!("   {} {at}/{of}", icons::icon(ui.nerd, Icon::Back)), C::DarkCyan));
    }
    if let Some(bookmarks) = super::bookmarks::chip(ui, controller) {
        segs.push(bookmarks); // a click opens '
    }
    if let Some(badge) = super::suites::badge(ui, controller) {
        segs.push(seg("   ", C::Gray));
        segs.extend(super::seg::aim(badge, Target::Tests)); // a click opens T
    }
    if let Some(watching) = super::suites::watching(ui, controller) {
        segs.push(watching.at(Target::Tests));
    }
    for chip in super::seen::chips(ui, controller) {
        let target = Target::News(chip.view);
        let popping = ui.motion.lit(&Spot::Hint(format!("new {}", chip.key)), ui.now).is_some();
        segs.push(seg("   ", C::Gray));
        segs.push(on(format!(" {} ", chip.key), C::Black, if popping { C::White } else { chip.color }).at(target));
        segs.push(seg(format!(" {}", chip.label), chip.color).at(target));
    }
    if let Some(label) = super::coverage::chip(ui, controller) {
        let popping = ui.motion.lit(&Spot::Hint(format!("new {}", super::coverage::CHIP_KEY)), ui.now).is_some();
        segs.push(seg("   ", C::Gray));
        segs.push(on(" T ", C::Black, if popping { C::White } else { C::Red }).at(Target::CoverageDrop));
        segs.push(seg(format!(" {label}"), C::Red).at(Target::CoverageDrop));
    }
    for chip in super::seen::busy(ui, controller) {
        let target = Target::News(chip.view);
        segs.push(seg("   ", C::Gray));
        segs.push(on(format!(" {} ", chip.key), C::Black, chip.color).at(target));
        segs.push(seg(format!(" {}", chip.label), chip.color).at(target));
    }
    if let Some(chip) = super::jobs::chip(ui, controller) {
        segs.extend(chip); // a click opens Alt+j on the failed jobs
    }
    if let Some((chip, popping)) = super::ports::chip(ui, controller) {
        segs.push(seg("   ", C::Gray));
        let chip = if popping { on(format!(" {chip} "), C::Black, C::Red) } else { seg(chip, C::Red) };
        segs.push(chip.at(Target::Ports)); // a click opens P on it
    }
    if let Some(chip) = super::snapshot::chip(ui) {
        segs.push(chip);
    }
    if let Some(newer) = controller.newer_elsewhere() {
        let said = format!("   {} v{newer} · restart to update", icons::icon(ui.nerd, Icon::Update));
        segs.push(seg(said, C::Cyan));
    }
    segs
}

/// A new log line slides in from the right over this long, from this far.
const SLIDE: std::time::Duration = std::time::Duration::from_millis(200);
const SLIDE_CELLS: usize = 24;

/// The marks a log line can start with, and their colours: they get a column of their own.
const MARKS: [(&str, C); 6] =
    [("✓", C::Green), ("✗", C::Red), ("×", C::Red), ("!", C::Yellow), ("▸", C::Cyan), ("■", C::DarkGray)];

/// A log line's mark in its own column (blank when it has none), and the rest of it.
fn marked(text: &str, color: C) -> (Seg, &str) {
    let found = text.split_once(' ').and_then(|(mark, rest)| {
        let (_, mark_color) = MARKS.iter().find(|(known, _)| *known == mark)?;
        Some((seg(format!("{mark} "), *mark_color), rest))
    });
    found.unwrap_or_else(|| (seg("  ", color), text))
}

/// Whether the newest log line is sliding in.
pub fn sliding(ui: &Ui) -> bool {
    let moving = ui.motion.enabled && !ui.reduced_motion;
    moving && ui.log_newest.as_ref().is_some_and(|(_, at)| ui.now.saturating_duration_since(*at) < SLIDE)
}

/// The keys that matter now, as keycaps: on the left the alerts and what the focused app can do as it is, on the
/// right what's always there (: and ? reach everything else). A key just pressed lights its keycap.
/// A hint's key as bound (#88): none when its action is unbound, so no hint names a key that doesn't work.
fn bound(ui: &Ui, run: &Run, default: &str) -> Option<String> {
    ui.keymap.first(&super::keymap::id(run), default)
}

/// The hints `wanted` (an action, its key, what the hint says), with their keys as bound.
fn with_keys<'a>(ui: &Ui, wanted: Vec<(Run, &str, &'a str, C)>) -> Vec<(String, &'a str, C)> {
    wanted
        .into_iter()
        .filter_map(|(run, default, label, color)| Some((bound(ui, &run, default)?, label, color)))
        .collect()
}

fn hints(ui: &Ui, controller: &Controller, cells: usize) -> Vec<Seg> {
    let repeat = super::repeat::said(ui, controller);
    let mut wanted: Vec<(Run, &str, &str, C)> = Vec::new();
    if controller.conflicts.iter().any(|conflict| conflict.from.is_some()) {
        wanted.push((Run::Adopt, "a", "adopt", C::Cyan));
    }
    if !controller.conflicts.is_empty() {
        wanted.push((Run::KillPortUser, "!", "kill port user", C::Red));
    }
    if !controller.lock_changed_keys().is_empty() {
        wanted.push((Run::Install, "i", "install", C::Yellow));
    }
    wanted.extend(focused_hints(ui, controller));
    if let Some(said) = &repeat {
        wanted.push((Run::Repeat, ".", said.as_str(), C::Gray));
    }
    let mut now = with_keys(ui, wanted);
    let always = with_keys(
        ui,
        vec![
            (Run::Palette, ":", "commands", C::Gray),
            (Run::Menu, "x", "menu", C::Gray),
            (Run::Help, "?", "keys", C::Gray),
            (Run::Settings, ",", "settings", C::Gray),
            (Run::Quit, "q", "quit", C::Gray),
        ],
    );
    // On a screen that gives a letter its own meaning, the screen's hints say what it does: the panel's don't.
    now.retain(|(key, ..)| !super::screen_keys::taken(ui, key));
    let always: Vec<(String, &str, C)> =
        always.into_iter().filter(|(key, ..)| !super::screen_keys::taken(ui, key)).collect();
    let pills = |items: &[(String, &str, C)], room: usize| {
        let mut segs = Vec::new();
        for (key, label, color) in items {
            let (key, label, color) = (key.as_str(), *label, *color);
            let lit = ui.motion.lit(&Spot::Hint(key.to_string()), ui.now).is_some();
            let (cap, text) = match (lit, color) {
                (true, _) => (C::Cyan, C::Cyan),
                (false, C::Gray) => (C::Gray, C::Gray),
                (false, alert) => (alert, alert),
            };
            let item = [on(format!(" {key} "), C::Black, cap), seg(format!(" {label}  "), text)];
            if width(&segs) + width(&item) > room {
                break;
            }
            segs.extend(item);
        }
        segs
    };
    // What's always there gives way first (quit, settings, keys, then the menu; : stays), then the right now from its
    // end.
    let wanted = width(&pills(&now, usize::MAX));
    let mut right = Vec::new();
    for kept in (1..=always.len()).rev() {
        right = pills(&always[..kept], cells.saturating_sub(1));
        if wanted + width(&right) + 2 <= cells {
            break;
        }
    }
    let mut segs = vec![seg(" ", C::Gray)];
    segs.extend(pills(&now, cells.saturating_sub(width(&right) + 2)));
    let gap = cells.saturating_sub(width(&segs) + width(&right));
    segs.push(seg(" ".repeat(gap), C::Gray));
    segs.extend(right);
    segs
}

/// What the focused app can do as it is: cancel what it's busy with, start or build it stopped, restart or stop or
/// open it running, look at what went wrong when it stopped with an error; then search, and start or stop all.
fn focused_hints(ui: &Ui, controller: &Controller) -> Vec<(Run, &'static str, &'static str, C)> {
    let (Some(app), Some(state)) = (controller.apps.get(ui.focus), controller.states.get(ui.focus)) else {
        return Vec::new();
    };
    let busy = controller.building.as_ref().is_some_and(|job| job.key == app.key)
        || controller.build_queue.contains(&app.key)
        || controller.npm_ci.as_ref().is_some_and(|job| job.key == app.key);
    let mut hints = Vec::new();
    match &state.status {
        _ if busy => hints.push((Run::StopFocused, "s", "cancel", C::Gray)),
        AppStatus::Running if state.external.is_some() || controller.leaves_running(&app.key) => {
            hints.push((Run::StopFocused, "s", "let go", C::Gray))
        }
        AppStatus::Exited(_) if state.external.is_some() => hints.push((Run::StartFocused, "u", "start here", C::Gray)),
        AppStatus::Stopped if controller.is_held(&app.key) => {
            hints.extend([(Run::StartFocused, "u", "start now", C::Gray), (Run::StopFocused, "s", "cancel", C::Gray)]);
        }
        AppStatus::Stopped => {
            hints.push((Run::StartFocused, "u", "start", C::Gray));
            if app.traits().builds {
                hints.push((Run::BuildFocused, "b", "build", C::Gray));
            }
        }
        AppStatus::Running if state.is_up() => {
            hints.extend([(Run::RestartFocused, "r", "restart", C::Gray), (Run::StopFocused, "s", "stop", C::Gray)]);
            if controller.port(&app.key).is_some() {
                hints.push((Run::OpenFocused, "w", "open", C::Gray));
            }
        }
        AppStatus::Running => hints.push((Run::StopFocused, "s", "stop", C::Gray)),
        AppStatus::Exited(_) | AppStatus::Error(_) => {
            hints.extend([
                (Run::RestartFocused, "r", "restart", C::Gray),
                (Run::Copy, "y", "copy", C::Gray),
                (Run::OpenLog, "o", "log", C::Gray),
            ]);
        }
    }
    if !state.output.is_empty() {
        hints.push((Run::Search, "/", "search", C::Gray));
    }
    let running = controller.states.iter().any(|state| state.is_running());
    hints.push(if running {
        (Run::StopAll, "S", "stop all", C::Gray)
    } else {
        (Run::StartAll, "U", "start all", C::Gray)
    });
    hints
}

/// The search prompt or where the search is, else a port conflict, else a changed package-lock.json.
fn notice(ui: &Ui, controller: &Controller) -> Vec<Seg> {
    if let Some(search) = &ui.search {
        if search.typing {
            let name = controller.app(&search.key).map_or("", |app| app.name.as_str());
            let count = controller.state(&search.key).map_or(0, |state| {
                columns::shown_lines(state, None).iter().filter(|item| item.matches(state, search)).count()
            });
            let matches = if count == 1 { "match" } else { "matches" };
            let switch = |on: bool, text: &str| seg(text.to_string(), if on { C::Cyan } else { C::DarkGray });
            let mut segs = vec![seg(" /", C::Cyan), seg(search.query.clone(), C::White), seg(ui.cursor(), C::Cyan)];
            if let Some(why) = &search.invalid {
                segs.push(seg(format!("   ! not a regex, so as plain text ({why})"), C::Yellow));
            }
            segs.extend([
                seg(format!("   {name} · {count} {matches} · "), C::DarkGray),
                switch(search.filter, "Tab filter"),
                seg(" · ", C::DarkGray),
                switch(search.regex, "Alt+r regex"),
                seg(" · ", C::DarkGray),
                switch(search.case, "Alt+c case"),
                seg(" · Enter finds · Esc cancels", C::DarkGray),
            ]);
            return segs;
        }
        let no_match = search.note == "no match";
        let switches = search.switches();
        let switches = if switches.is_empty() { switches } else { format!(" · {switches}") };
        let place = if no_match {
            format!("no match{switches}")
        } else {
            let note = if search.note.is_empty() { String::new() } else { format!(" · {}", search.note) };
            format!("match {} of {} (1 = newest){note}{switches}", search.position, search.total)
        };
        return vec![
            seg(format!(" /{}", search.query), C::Cyan),
            seg(format!("   {place} · n older · N newer · Esc clears"), if no_match { C::Yellow } else { C::DarkGray }),
        ];
    }
    if let Some(offer) = super::adopted::offer(ui, controller) {
        return offer;
    }
    if !controller.conflicts.is_empty() {
        let owners: Vec<String> = controller
            .conflicts
            .iter()
            .map(|c| match &c.held_by {
                Some(held_by) => format!("port {}: {held_by}", c.port),
                None => format!("port {} is used by {} (PID {})", c.port, c.name, c.pid),
            })
            .collect();
        return vec![
            seg(format!(" ! {} - ", owners.join(", ")), C::Red),
            seg("[!]", C::Cyan),
            seg(" kills it and starts", C::Red),
        ];
    }
    if let Some(banner) = super::crashes::held_banner(ui, controller) {
        return banner;
    }
    if let Some(busy) = ui.busy {
        let marker = if ui.reduced_motion { "●" } else { super::columns::spinner(ui) };
        return vec![seg(format!(" {marker} {busy}"), C::Yellow)];
    }
    let focused = controller.apps.get(ui.focus).map(|app| app.key.as_str());
    if !controller.lock_changed_keys().is_empty()
        && let Some(key) = controller.npm_ci_key(focused)
        && let Some(lazyrunner_core::profile::AppKind::Npm { dir, .. }) = controller.app(&key).map(|app| &app.kind)
    {
        let lock = lazyrunner_core::profile::join(dir, "package-lock.json");
        return vec![
            seg(format!(" ! {lock} changed since the last npm ci - "), C::Yellow),
            seg("[i]", C::Cyan),
            seg(" reinstalls the packages", C::Yellow),
        ];
    }
    super::parsed::notice(ui, controller).unwrap_or_else(|| vec![seg("", C::Gray)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_keeps_the_summary_and_the_branch_first_and_drops_the_folder_first() {
        let text = |segs: Vec<Seg>| segs.iter().map(|part| part.text.as_str()).collect::<String>();
        let places = || [vec![seg("   db", C::Yellow)], vec![seg("   /work", C::DarkGray)]];
        let header = |cells: usize, chips: &str| {
            let (lead, branch) = (vec![seg(" up", C::Green)], vec![seg("   main", C::Magenta)]);
            text(fit_header(lead, branch, vec![seg(chips.to_string(), C::Red)], places(), cells))
        };
        assert_eq!(header(40, " chip"), " up   main chip   db   /work");
        assert_eq!(header(22, " chip"), " up   main chip   db", "the folder goes first");
        assert_eq!(header(16, " chip"), " up   main chip");
        assert_eq!(
            header(30, " a long failure and more"),
            " up   main a long failure and…",
            "chips cut, never the branch"
        );
        assert_eq!(header(8, " chip"), " up chip", "no room for the whole branch: none of it");
        assert_eq!(header(2, " chip"), " …", "the summary cut last");
    }
}
