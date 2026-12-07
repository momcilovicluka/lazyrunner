//! The database screen (`d`): the connection strings in the user secrets, each with whether its server answers -
//! checked as the screen opens, the dots breathing meanwhile - the apps that use it, its pending migrations and when
//! you last switched to it. `Enter` switches and restarts the APIs; `n` adds one (a copy), `/` filters, `y` copies a
//! row, `h` `l` another key, `Esc` goes back. Its rows come in one after another as it opens, and each answer flashes
//! as it arrives. Under them, the highlighted database's save points and what changed since ([`super::save_points`]),
//! then the files its backups and exports make; each row says how big its database is, and a copy, backup or export
//! washes across it as it runs ([`super::database_files`]). Under the files, the database sources
//! ([`super::sources`], #114). A database linked to its remote twin says so on its row - `↔ qa/Shop · pulled 12 d
//! ago`, a `•` when the twin changed after the copy, dim once it's older than `stalePulled` - the `↔` drawing itself
//! in as it's linked; `Ctrl+L` links or unlinks, `U` updates it from its twin.

use std::collections::HashMap;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::secrets::Entry;
use unicode_width::UnicodeWidthStr;

use super::Ui;
use super::mouse::Target;
use super::seg::{Seg, aim, focus_row, on, pad, seg, take_cells};
use super::theme::C;

/// Whether a server answered: being checked, answering (in how many ms), or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Checking,
    Up(u128),
    Down,
}

/// The servers' answers, by server, filled in by background checks.
pub type Reachability = Arc<Mutex<HashMap<String, Reach>>>;

/// How long a server has to answer, and SQL Server's port when the connection string names none.
const TIMEOUT: Duration = Duration::from_millis(1500);
const SQL_PORT: u16 = 1433;
/// The config's record of when each database was switched to, by its label.
pub const SWITCHED: &str = "databaseSwitched";
/// The columns' titles; between two columns at least `GAP` cells, at most `MOST_GAP` when the screen is wide; the
/// database and server never narrower than `LABEL_LEAST`; before them the active one's dot. The size column's beads
/// are drawn in the accent, its number plain.
const TITLES: [&str; 6] = ["DATABASE @ SERVER", "ANSWERS", "APPS ON IT", "MIGRATIONS", "SIZE", "SWITCHED TO"];
const SIZE_AT: usize = 4;
const SIZE_BEAD: char = '▰';
const GAP: usize = 2;
const MOST_GAP: usize = 6;
const LABEL_LEAST: usize = 24;
const MARK_CELLS: usize = 3;
/// While a pull runs, the table makes room for its graph and at least this many rows of the sources.
const SOURCES_LEAST: usize = 4;
const CUT: &str = "…";
/// The answer of a server that doesn't answer: the widest the answers column holds, so it's never narrower.
const NO_ANSWER: &str = "✗ no answer";
const NO_DATABASE: &str = "✗ no database";
/// Each row comes in this long after the one above it, dim at first for this long; an answer flashes this long.
const ROW_STAGGER: Duration = Duration::from_millis(35);
const ROW_DIM: Duration = Duration::from_millis(120);
const ANSWER_FLASH: Duration = Duration::from_millis(500);
/// A link's text draws itself in this long; its row's name and its link are told apart at this mark; a copy younger
/// than this was pulled "just now".
pub const LINK_DRAW: Duration = Duration::from_millis(360);
const LINK_MARK: &str = "  ↔ ";
const JUST_NOW: Duration = Duration::from_secs(60);
/// What a linked row's twin shows when it changed after the copy.
const CHANGED_MARK: &str = " •";

/// The screen's motion: when it opened, and when each server's answer came in.
#[derive(Debug, Default)]
pub struct Motion {
    opened: Option<Instant>,
    answered: HashMap<String, Instant>,
}

impl Motion {
    pub fn opened(now: Instant) -> Self {
        Self { opened: Some(now), answered: HashMap::new() }
    }
}

/// A server's host and port from its connection string: `host`, `host,port`, `tcp:host,port`, `host\instance`; none
/// for a local named instance or a pipe.
fn address(server: &str) -> Option<(String, u16)> {
    let server = server.trim().trim_start_matches("tcp:");
    if server.starts_with('(') || server.starts_with("np:") || server.is_empty() {
        return None;
    }
    let (host, port) = match server.split_once(',') {
        Some((host, port)) => (host, port.trim().parse().ok()?),
        None => (server, SQL_PORT),
    };
    let host = host.split('\\').next().filter(|host| !host.is_empty() && *host != ".").unwrap_or("localhost");
    Some((host.to_string(), port))
}

/// Checks each entry's server in the background: does it answer, and how fast.
pub fn check(entries: &[Entry]) -> Reachability {
    let reach: Reachability = Arc::default();
    for entry in entries {
        let server = entry.server.clone();
        let Some((host, port)) = address(&server) else { continue };
        let Ok(mut known) = reach.lock() else { continue };
        if known.contains_key(&server) {
            continue;
        }
        known.insert(server.clone(), Reach::Checking);
        drop(known);
        let shared = Arc::clone(&reach);
        std::thread::spawn(move || {
            let started = Instant::now();
            let address = (host.as_str(), port).to_socket_addrs().ok().and_then(|mut found| found.next());
            let up = address.is_some_and(|address| TcpStream::connect_timeout(&address, TIMEOUT).is_ok());
            let answer = if up { Reach::Up(started.elapsed().as_millis()) } else { Reach::Down };
            if let Ok(mut known) = shared.lock() {
                known.insert(server, answer);
            }
        });
    }
    reach
}

pub(crate) fn reach_of(ui: &Ui, server: &str) -> Option<Reach> {
    ui.db_reach.as_ref()?.lock().ok()?.get(server).copied()
}

/// Whether a server is still being checked (its dot breathes), rows still come in, or an answer flashes.
pub fn animating(ui: &Ui) -> bool {
    let checking = ui
        .db_reach
        .as_ref()
        .and_then(|reach| reach.lock().ok().map(|known| known.values().any(|reach| *reach == Reach::Checking)))
        .unwrap_or(false);
    let since = |at: &Instant| ui.now.saturating_duration_since(*at);
    let rows = ui.picker.as_ref().map_or(0, |picker| picker.entries().len()) as u32;
    let coming = ui.db_motion.opened.is_some_and(|at| since(&at) < ROW_STAGGER * rows + ROW_DIM);
    let flashing = ui.db_motion.answered.values().any(|at| since(at) < ANSWER_FLASH);
    ui.picker.is_some() && !ui.reduced_motion && (checking || coming || flashing)
}

/// Notes when each server's answer came in (it flashes then).
fn note_answers(ui: &mut Ui) {
    let Some(known) = ui.db_reach.as_ref().and_then(|reach| reach.lock().ok().map(|known| known.clone())) else {
        return;
    };
    for (server, reach) in known {
        if reach != Reach::Checking && !ui.db_motion.answered.contains_key(&server) {
            ui.db_motion.answered.insert(server, ui.now);
        }
    }
}

/// The answer cell: answering in so many ms, not answering, being checked (breathing), or a local instance.
fn answer(ui: &Ui, server: &str) -> Seg {
    let lit = ui.reduced_motion || ui.tick() % 4 < 2;
    if let Some(answer) = super::magi::screens::database::answer(ui, reach_of(ui, server), lit) {
        return answer;
    }
    match reach_of(ui, server) {
        Some(Reach::Up(ms)) => seg(format!("● {ms} ms"), C::Green),
        Some(Reach::Down) => seg(NO_ANSWER, C::Red),
        Some(Reach::Checking) => seg("◌ checking", if lit { C::Yellow } else { C::DarkYellow }),
        None => seg("– local", C::DarkGray),
    }
}

/// How long ago an RFC 3339 time was, as the checklist says it: `12 min ago`, `2 h ago`, `3 d ago`.
fn ago(at: &str) -> Option<String> {
    let at = at.parse::<jiff::Timestamp>().ok()?;
    let seconds = jiff::Timestamp::now().duration_since(at).as_secs().max(0) as u64;
    Some(lazyrunner_core::run::session::ago(Duration::from_secs(seconds)))
}

/// A linked database's link as its row says it: `↔ qa/Shop · pulled 12 d ago`, `•` when its twin changed after the
/// copy; drawing itself in for a moment once it's linked.
fn link_text(ui: &Ui, controller: &Controller, entry: &Entry) -> Option<(String, bool)> {
    let link = controller.link_of(&entry.server, &entry.database)?;
    let age = link.pulled.as_deref().and_then(|at| at.parse::<jiff::Timestamp>().ok()).map(|at| {
        let seconds = jiff::Timestamp::now().duration_since(at).as_secs().max(0) as u64;
        match Duration::from_secs(seconds) {
            age if age < JUST_NOW => " · pulled just now".to_string(),
            age => format!(" · pulled {}", lazyrunner_core::run::session::ago(age)),
        }
    });
    let changed = if controller.twin_changed(link) { CHANGED_MARK } else { "" };
    let linked = super::magi::screens::database::linked(ui).unwrap_or_default();
    let text = format!("{linked}{}{}{changed}", link.twin(), age.unwrap_or_default());
    let key = lazyrunner_core::run::controller::save_points::db_key(&entry.server, &entry.database);
    let drawn =
        ui.sources_view.linked.as_ref().filter(|(linked, _)| *linked == key && !ui.reduced_motion && ui.motion.enabled);
    let text = match drawn.map(|(_, at)| ui.now.saturating_duration_since(*at)) {
        Some(after) if after < LINK_DRAW => {
            let count = text.chars().count();
            text.chars().take((count as f64 * after.as_secs_f64() / LINK_DRAW.as_secs_f64()).ceil() as usize).collect()
        }
        _ => text,
    };
    Some((text, controller.is_stale(link)))
}

/// An entry's columns: its database and server (and its link), whether it answers, the apps on it, its pending
/// migrations, its size (its bar a share of `most`, the biggest listed), when it was last switched to.
fn parts(ui: &Ui, controller: &Controller, entry: &Entry, most: u64) -> [Seg; 6] {
    let apps = if entry.active {
        let users = controller.database_users();
        let names: Vec<&str> =
            users.iter().filter_map(|key| controller.app(key)).map(|app| app.name.as_str()).collect();
        if names.is_empty() { "-".to_string() } else { names.join(", ") }
    } else {
        "-".to_string()
    };
    let contexts = controller.contexts.as_deref().unwrap_or_default();
    let pending: usize =
        contexts.iter().filter(|context| context.db == entry.database).map(|context| context.pending().len()).sum();
    let pending = if pending > 0 { seg(format!("{pending} pending"), C::Yellow) } else { seg("-", C::DarkGray) };
    let last = controller.config[SWITCHED][&entry.label].as_str().and_then(ago).unwrap_or_else(|| "-".to_string());
    let link = link_text(ui, controller, entry);
    let stale = link.as_ref().is_some_and(|(_, stale)| *stale);
    let color = match (entry.active, stale) {
        (_, true) => C::DarkGray,
        (true, _) => C::Green,
        _ => C::Gray,
    };
    let text = match &link {
        Some((link, _)) => format!("{}{LINK_MARK}{link}", entry.label),
        None => entry.label.clone(),
    };
    let label = seg(text, color);
    let apps = super::save_points::apps_back(ui, controller, entry).unwrap_or_else(|| seg(apps, C::Gray));
    let size = super::database_jobs::size_cell(controller, entry, most);
    let answer = if controller.is_missing(&entry.server, &entry.database) {
        seg(NO_DATABASE, C::Red)
    } else {
        answer(ui, &entry.server)
    };
    [label, answer, apps, pending, size, seg(last, C::DarkGray)]
}

/// Each column's width and the gap between them for `cells`: each as wide as the most it holds (its title at least,
/// the answers `answers` wide, as wide as [`NO_ANSWER`] or NERV's, so an answer coming in doesn't shift the columns after it); the database and
/// server get what the others leave, down to [`LABEL_LEAST`]; what's still left widens the gaps.
fn widths(all: &[[Seg; 6]], cells: usize, answers: usize) -> ([usize; 6], usize) {
    let most = |at: usize| all.iter().map(|parts| parts[at].text.width()).chain([TITLES[at].width()]).max();
    let mut widths: [usize; 6] = std::array::from_fn(|at| most(at).unwrap_or_default());
    widths[1] = widths[1].max(answers);
    let others = MARK_CELLS + widths[1..].iter().sum::<usize>() + GAP * (TITLES.len() - 1);
    widths[0] = widths[0].min(cells.saturating_sub(others)).max(LABEL_LEAST);
    let left = cells.saturating_sub(others + widths[0]);
    (widths, GAP + (left / (TITLES.len() - 1)).min(MOST_GAP - GAP))
}

/// `text` in `cells`: padded, or cut with `…` when it's longer.
fn cell(text: &str, cells: usize) -> String {
    if text.width() <= cells {
        return pad(text, cells);
    }
    format!("{}{CUT}", take_cells(text, cells.saturating_sub(CUT.width())))
}

/// An entry's row in the columns' widths: the active one's dot, then its columns (a fresh answer flashing); the one
/// under the selection bar lit across `cells`, keeping its colours.
fn row(
    entry: &Entry,
    parts: [Seg; 6],
    (widths, gap): ([usize; 6], usize),
    picked: Option<usize>,
    (flash, active): (bool, Option<&Seg>),
) -> Vec<Seg> {
    let mut out = match active.filter(|_| entry.active) {
        Some(active) => vec![active.clone()],
        None => vec![seg(if entry.active { " ● " } else { "   " }, C::Green)],
    };
    for (at, part) in parts.into_iter().enumerate() {
        let after = if at + 1 == TITLES.len() { 0 } else { gap };
        let text = pad(&cell(&part.text, widths[at]), widths[at] + after);
        if at == 0
            && let Some(mark) = text.find(LINK_MARK)
        {
            let link_color = if part.fg == C::DarkGray { C::DarkGray } else { C::DarkCyan };
            let (link, changed) = match text[mark..].find(CHANGED_MARK.trim()) {
                Some(dot) => (&text[mark..mark + dot], &text[mark + dot..]),
                None => (&text[mark..], ""),
            };
            out.push(Seg { text: text[..mark].to_string(), ..part.clone() });
            out.push(seg(link.to_string(), link_color));
            out.push(seg(changed.to_string(), C::Yellow));
            continue;
        }
        match text.find(SIZE_BEAD).filter(|_| at == SIZE_AT) {
            Some(beads) => {
                out.push(seg(text[..beads].to_string(), C::Gray));
                out.push(Seg { text: text[beads..].to_string(), ..part });
            }
            None if at == 1 && flash => out.push(on(text, C::Black, part.fg)),
            None => out.push(Seg { text, ..part }),
        }
    }
    match picked {
        Some(cells) => focus_row(out, cells),
        None => out,
    }
}

/// Whether `entry`'s server answered a moment ago (its answer flashes).
fn flashing(ui: &Ui, entry: &Entry) -> bool {
    let since = ui.db_motion.answered.get(&entry.server).map(|at| ui.now.saturating_duration_since(*at));
    !ui.reduced_motion && since.is_some_and(|since| since < ANSWER_FLASH)
}

pub fn rows(ui: &mut Ui, controller: &Controller, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    note_answers(ui);
    let bar = ui.picker.as_ref().map(|picker| picker.index).map_or(0, |index| ui.motion.bar(index, ui.now));
    let cursor = ui.cursor().to_string();
    let Some(picker) = ui.picker.as_ref() else { return Vec::new() };
    let entries = picker.entries();
    let (key, size) = picker.groups.get(picker.group).map_or((String::new(), 0), |(key, all)| (key.clone(), all.len()));
    let groups = if picker.groups.len() > 1 {
        format!(" · key {}/{} (h l)", picker.group + 1, picker.groups.len())
    } else {
        String::new()
    };
    let mut lines = vec![vec![
        seg(format!(" {key}"), C::White),
        seg(format!("{groups} · secrets.json · {size} connection strings · the active one ●"), C::DarkGray),
    ]];
    if let Some(card) = super::magi::screens::database::header(ui, &key, &groups, size) {
        lines[0] = card;
    }
    let linked = entries.get(picker.index).and_then(|entry| controller.link_of(&entry.server, &entry.database));
    let update = linked.map_or_else(String::new, |link| {
        let stale = if controller.is_stale(link) { " (older than stalePulled)" } else { "" };
        format!(" U update from {}{stale} ·", link.twin())
    });
    let hint = if picker.filtering {
        " type to filter · Enter keeps it · Esc clears it".to_string()
    } else if picker.new_name.is_some() {
        " type the database name · Enter adds it (inactive) · Esc cancels".to_string()
    } else if let Some(hint) = super::database_files::hint(ui)
        .map(str::to_string)
        .or_else(|| super::pull_view::hint(ui).map(str::to_string))
        .or_else(|| super::save_points::hint(ui).map(str::to_string))
        .or_else(|| super::sources::hint(ui, controller))
    {
        hint
    } else {
        format!(
            "{update} j k choose · Enter switch + restart the APIs · s snapshot · S backup save point · r rewind · R pin \
             · u changes · c copy · b back up · e export · i import · Del drop · p pull{} · Ctrl+L link{} · o \
             folder · Tab save points, files, pull, sources · n new connection string · a servers vs secrets.json · / filter · y copy row · Esc back",
            if controller.pull_sources().is_empty() { "" } else { " · . pull again" },
            if linked.is_some() { " (unlink)" } else { "" }
        )
    };
    lines.extend(super::viewbar::keys(&hint, cells));
    if picker.filtering || !picker.filter.is_empty() {
        lines.push(vec![seg(
            format!(" / {}{}", picker.filter, if picker.filtering { cursor.as_str() } else { "" }),
            C::Cyan,
        )]);
    }
    lines.push(Vec::new());
    let most = entries.iter().filter_map(|entry| controller.size_of(&entry.server, &entry.database)).max().unwrap_or(0);
    let all: Vec<[Seg; 6]> = entries.iter().map(|entry| parts(ui, controller, entry, most)).collect();
    let answers = super::magi::screens::database::answer_cells(ui).unwrap_or(NO_ANSWER.width());
    let (widths, gap) = widths(&all, cells, answers);
    let active = super::magi::screens::database::active(ui);
    let titles: String = TITLES
        .iter()
        .enumerate()
        .map(|(at, title)| if at + 1 == TITLES.len() { title.to_string() } else { pad(title, widths[at] + gap) })
        .collect();
    lines.push(vec![seg(format!("{}{titles}", " ".repeat(MARK_CELLS)), C::DarkCyan)]);
    if entries.is_empty() {
        lines.push(vec![seg("   nothing matches", C::DarkGray)]);
    }
    let pulling = super::pull_graph::height(ui, controller, cells, super::pull_graph::LEAST);
    let beside_pull = if pulling > 0 { pulling + 1 + SOURCES_LEAST } else { 0 };
    let lower = if entries.is_empty() { 0 } else { super::save_points::LOWER_LEAST + beside_pull };
    let room = rows.saturating_sub(lines.len() + 2 + lower).max(1).min(entries.len().max(1));
    let (index, mut top) = (picker.index, picker.top);
    if index < top {
        top = index;
    }
    if index >= top + room {
        top = index + 1 - room;
    }
    let opened = ui.db_motion.opened.filter(|_| !ui.reduced_motion).map(|at| ui.now.saturating_duration_since(at));
    for (shown, ((at, entry), parts)) in entries.iter().enumerate().zip(all).skip(top).take(room).enumerate() {
        let comes = ROW_STAGGER * shown as u32;
        let picked = (at == bar).then_some(cells);
        if let Some(gone) = super::database_jobs::leaving_at(ui, at) {
            lines.push(gone);
        }
        let mut line = super::columns::fit(
            row(entry, parts, (widths, gap), picked, (flashing(ui, entry), active.as_ref())),
            cells,
        );
        line = super::database_jobs::job_row(ui, controller, entry, line, cells, widths[0] + gap, picked.is_some());
        if let Some(through) = super::save_points::glint(ui, entry) {
            line = super::seg::sweep(line, through, cells, C::Black, C::Cyan);
        }
        if let Some((_, at)) = ui.sources_view.updated.as_ref().filter(|(key, _)| {
            *key == lazyrunner_core::run::controller::save_points::db_key(&entry.server, &entry.database)
        }) && !ui.reduced_motion
            && ui.now.saturating_duration_since(*at) < super::motion::SWEEP
        {
            let through = ui.now.saturating_duration_since(*at).as_secs_f64() / super::motion::SWEEP.as_secs_f64();
            line = super::seg::sweep(line, through, cells, C::Black, C::Green);
        }
        match opened {
            Some(since) if since < comes => line = Vec::new(),
            Some(since) if since < comes + ROW_DIM && at != index => {
                line.iter_mut().for_each(|part| part.fg = C::DarkGray);
            }
            _ => {}
        }
        lines.push(aim(line, Target::Item(at)));
        if let Some(ghost) = super::database_jobs::ghost_after(ui, controller, Some(entry), cells, widths[0] + gap) {
            lines.push(ghost);
        }
    }
    if let Some(gone) = super::database_jobs::leaving_at(ui, entries.len()) {
        lines.push(gone);
    }
    if let Some(ghost) = super::database_jobs::ghost_after(ui, controller, None, cells, widths[0] + gap) {
        lines.push(ghost);
    }
    if let Some(prompt) = super::database_files::prompt(ui) {
        lines.push(Vec::new());
        lines.push(prompt);
    }
    let spare = entries.get(picker.index).map(|entry| (entry.server.clone(), controller.not_listed(&entry.server)));
    let spare = spare.filter(|(_, spare)| !spare.is_empty());
    if let Some(name) = picker.new_name.clone() {
        lines.push(Vec::new());
        lines.push(vec![seg(format!(" + new database (a copy of the picked one): {name}{cursor}"), C::Cyan)]);
        if let Some((server, spare)) = &spare {
            let typed = name.to_lowercase();
            let matching: Vec<&str> =
                spare.iter().filter(|spare| spare.to_lowercase().contains(&typed)).map(String::as_str).collect();
            let text = if matching.is_empty() {
                format!("   none of {server}'s databases missing from secrets.json matches")
            } else {
                format!("   on {server}, not in secrets.json (Tab fills one in): {}", matching.join(" · "))
            };
            lines.push(super::columns::fit(vec![seg(text, C::DarkGray)], cells));
        }
    } else if let Some((server, spare)) = &spare {
        let count = spare.len();
        let text = format!(
            " + {count} more on {server} not in secrets.json (a compares them all, n adds one): {}",
            spare.join(", ")
        );
        lines.push(super::columns::fit(vec![seg(text, C::DarkGray)], cells));
    }
    if let Some(picker) = ui.picker.as_mut() {
        picker.top = top;
    }
    let left = rows.saturating_sub(lines.len() + 1);
    if left > 0 && !entries.is_empty() {
        let files = super::database_files::height(controller, left);
        let kept = super::sources::height(ui, controller, SOURCES_LEAST);
        let beside = left.saturating_sub(files + 2 + kept + 2);
        let room = if beside >= super::pull_graph::LEAST { beside } else { left.saturating_sub(files + 2) };
        let pull = super::pull_graph::height(ui, controller, cells, room);
        let taken = files + 2 + if pull > 0 { pull + 1 } else { 0 };
        let sources = super::sources::height(ui, controller, left.saturating_sub(taken + 1));
        let below = files + if sources > 0 { sources + 1 } else { 0 };
        lines.push(Vec::new());
        if pull > 0 {
            lines.extend(super::pull_graph::rows(ui, controller, cells, pull));
            lines.push(Vec::new());
        }
        let points = left.saturating_sub(below + 1 + if pull > 0 { pull + 1 } else { 0 });
        if points > 0 {
            lines.extend(super::save_points::rows(ui, controller, cells, points));
        }
        lines.push(Vec::new());
        lines.extend(super::database_files::rows(ui, controller, cells, files));
        if sources > 0 {
            lines.push(Vec::new());
            lines.extend(super::sources::rows(ui, controller, cells, sources));
        }
    }
    lines.truncate(rows);
    lines.resize(rows, Vec::new());
    lines.into_iter().map(|line| aim(line, Target::Box)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(label: &str) -> [Seg; 6] {
        [
            seg(label, C::Gray),
            seg("● 1 ms", C::Green),
            seg("WebAPI, Admin", C::Gray),
            seg("-", C::Gray),
            seg("2.4 GB ▰▰▰▰▰▰▰▰▰▰", C::Cyan),
            seg("-", C::Gray),
        ]
    }

    #[test]
    fn the_names_get_the_width_the_screen_has_and_the_gaps_what_is_left() {
        let long = "shop-orders-data-uat-copy-110320 @ BUILD-MACHINE-01";
        let all = [entry("shop @ here"), entry(long)];
        let (wide, gap) = widths(&all, 200, NO_ANSWER.width());
        assert_eq!((wide[0], gap), (long.width(), MOST_GAP), "the longest name whole, the gaps at their widest");
        let (narrow, gap) = widths(&all, 110, NO_ANSWER.width());
        assert_eq!((narrow[0], gap), (110 - MARK_CELLS - narrow[1..].iter().sum::<usize>() - GAP * 5, GAP));
        assert_eq!(widths(&all, 40, NO_ANSWER.width()).0[0], LABEL_LEAST, "never narrower than that");
        assert_eq!(cell(long, 10), "shop-orde…");
        assert_eq!(cell("so", 4), "so  ");
    }

    #[test]
    fn the_answers_column_keeps_its_width_as_answers_come_in() {
        let answered = [entry("shop")];
        let mut checking = [entry("shop")];
        checking[0][1] = seg("◌ checking", C::Yellow);
        assert_eq!(
            widths(&checking, 120, NO_ANSWER.width()),
            widths(&answered, 120, NO_ANSWER.width()),
            "◌ checking → ● 1 ms: nothing after it moves"
        );
        assert_eq!(widths(&answered, 120, NO_ANSWER.width()).0[1], NO_ANSWER.width());
    }

    #[test]
    fn a_servers_address_is_its_host_and_port_and_a_local_instance_has_none() {
        assert_eq!(address("dev-sql"), Some(("dev-sql".into(), 1433)));
        assert_eq!(address("tcp:dev-sql,14330"), Some(("dev-sql".into(), 14330)));
        assert_eq!(address(r"localhost\SQLEXPRESS"), Some(("localhost".into(), 1433)));
        assert_eq!(address("(localdb)\\MSSQLLocalDB"), None);
    }
}
