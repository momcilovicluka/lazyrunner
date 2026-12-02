//! The database screen's servers next to secrets.json (`a`): a card with every server the connection strings name and,
//! for each, its databases compared with them (`lazyrunner_core::run::db_sync`) - `●` in both, `+` on the server but
//! in no connection string, `✗` in a connection string but gone from the server, or every connection string of a
//! server that doesn't answer (an old name of this machine). `Enter` acts on one row (adds a `+`, takes a `✗` out, goes
//! to a `●`); `+` adds every `+`, `-` takes every `✗` out, `r` does both - secrets.json made to match the servers.
//! Nothing on a server is touched. What changes moves: a row taken out strikes through, then folds away; a row added
//! slides in, its `+` turning into a green `●`; the counts roll to their new numbers. The rows are read again each
//! frame, so the card keeps a short record of what just changed - whoever changed it (a key, or an agent). A server
//! folds its databases away under it (#116, `fold`): `Enter` or `Space` on it, a click on it, `z` every server.

use std::time::{Duration, Instant};

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::db_sync::{self as sync, Row, Server};
use lazyrunner_core::run::secrets::Entry;

use super::database::Reach;
use super::fold;
use super::motion::ease;
use super::mouse::Target;
use super::overlays::boxed_in;
use super::pull_view::Card;
use super::seg::{Seg, aim, focus_row, seg};
use super::theme::C;
use super::{Overlay, Ui};

/// The card's text at most this wide; its rows at most this many at a time.
const INNER: usize = 76;
const ROWS_MOST: usize = 18;
/// A row a key just changed glints this long.
const GLINT: Duration = Duration::from_millis(400);
/// A row taken out is struck through this long, then folds away over this long.
const STRIKE: Duration = Duration::from_millis(300);
const FOLD: Duration = Duration::from_millis(220);
/// A row added slides in over this long; its `+` turns into a `●` this far through.
const SLIDE: Duration = Duration::from_millis(320);
const TURN_AT: f64 = 0.6;
/// The rolling counts' ids.
const ROLL_ADDS: &str = "sync:adds";
const ROLL_OUTS: &str = "sync:outs";
/// A folding row under half its height is a line.
const SQUASHED: f64 = 0.5;
/// The card's folds: its servers.
const LIST: &str = "servers";
const FOLD_HINT: &str = " Enter or Space on a server folds it · z folds every server";

/// A row just taken out: where it was among the rows, what it said, and when it went.
#[derive(Clone, Debug)]
struct Went {
    at: usize,
    row: Row,
    since: Instant,
}

/// The card: the row picked, when a key last changed what it lists, and what moves.
#[derive(Debug)]
pub struct SyncCard {
    pub index: usize,
    pub changed: Option<Instant>,
    /// The rows last frame: what's gone or turned since was just changed.
    last: Option<Vec<Row>>,
    went: Vec<Went>,
    /// Databases just added (server, database), and when.
    came: Vec<(String, String, Instant)>,
    /// The counts to add and to take out as they roll, each with its tint while it changes.
    shown: [(f64, Option<C>); 2],
}

impl SyncCard {
    fn new(index: usize) -> Self {
        Self { index, changed: None, last: None, went: Vec::new(), came: Vec::new(), shown: [(0.0, None); 2] }
    }
}

/// `a`: opens the card on the first row it can act on.
pub fn open(ui: &mut Ui, controller: &mut Controller) {
    let rows = rows_of(ui, controller);
    let index = rows.iter().position(|row| matches!(row, Row::Missing { .. } | Row::Gone { active: false, .. }));
    let index = index.or_else(|| rows.iter().position(Row::is_database)).unwrap_or(0);
    let (adds, outs) = (sync::missing(&rows).len() as f64, sync::gone(&rows).len() as f64);
    let mut card = SyncCard::new(index);
    card.shown = [ui.roll(ROLL_ADDS, adds, false, true), ui.roll(ROLL_OUTS, outs, false, true)];
    super::pull_view::open(ui, Card::Sync(Box::new(card)));
}

/// Every connection string's server and database, the one in use marked, each pair once.
fn connections(ui: &Ui) -> Vec<Entry> {
    let Some(picker) = ui.picker.as_ref() else { return Vec::new() };
    sync::connections(picker.groups.iter().flat_map(|(_, entries)| entries.iter().cloned()))
}

/// The card's lines: each server the connection strings name, then its databases compared with them.
pub fn rows_of(ui: &Ui, controller: &Controller) -> Vec<Row> {
    controller.sync_rows(&connections(ui), |server| super::database::reach_of(ui, server) == Some(Reach::Down))
}

/// Adds a connection string for each database: a copy of one to its server with the database's name, not in use.
fn add(ui: &mut Ui, controller: &mut Controller, wanted: &[(String, String)]) {
    let Some(picker) = ui.picker.as_ref() else { return };
    let path = picker.path.clone();
    let mut templates: Vec<Entry> =
        picker.groups.get(picker.group).map(|(_, entries)| entries.clone()).unwrap_or_default();
    templates.extend(connections(ui));
    let (added, failed) = sync::add(&path, &templates, wanted);
    for why in failed {
        controller.add_log(format!("✗ {why}"), Hue::Red);
    }
    if added > 0 {
        controller.add_log(sync::added_said(added), Hue::Cyan);
    }
    super::database_files::reload(ui, None);
}

/// Takes the connection strings out of secrets.json, a server at a time.
fn take_out(ui: &mut Ui, controller: &mut Controller, wanted: &[(String, String)]) {
    let mut servers: Vec<String> = wanted.iter().map(|(server, _)| server.clone()).collect();
    servers.dedup_by(|one, other| one.eq_ignore_ascii_case(other));
    for server in servers {
        let databases: Vec<String> = wanted
            .iter()
            .filter(|(of, _)| of.eq_ignore_ascii_case(&server))
            .map(|(_, database)| database.clone())
            .collect();
        super::database_files::forget(ui, controller, &server, &databases);
    }
}

/// `Enter` on a `●`: the card closes on its row in the list.
fn go_to(ui: &mut Ui, server: &str, database: &str) {
    ui.overlay = None;
    let Some(picker) = ui.picker.as_mut() else { return };
    let named =
        |entry: &Entry| entry.server.eq_ignore_ascii_case(server) && entry.database.eq_ignore_ascii_case(database);
    let Some(group) = picker.groups.iter().position(|(_, entries)| entries.iter().any(named)) else { return };
    picker.group = group;
    picker.filter.clear();
    if let Some(at) = picker.entries().iter().position(named) {
        picker.index = at;
    }
}

/// A server's name, for its row.
fn server_of(row: &Row) -> Option<&str> {
    match row {
        Row::Server { server, .. } => Some(server),
        _ => None,
    }
}

/// Which rows a folded server hides: with `moving`, as far as its databases have folded up or unfolded down.
fn hidden(ui: &Ui, rows: &[Row], moving: bool) -> Vec<bool> {
    let mut out = vec![false; rows.len()];
    for (at, row) in rows.iter().enumerate() {
        let Some(server) = server_of(row) else { continue };
        let len = rows[at + 1..].iter().take_while(|row| row.is_database()).count();
        let shown = match moving {
            true => fold::shown(ui, LIST, server, len),
            false if ui.folds.folded(LIST, server) => 0,
            false => len,
        };
        for each in out.iter_mut().skip(at + 1 + shown).take(len - shown) {
            *each = true;
        }
    }
    out
}

/// Whether a key can pick row `at`: a server, or a database a fold doesn't hide.
fn pickable(rows: &[Row], hidden: &[bool], at: usize) -> bool {
    rows.get(at).is_some() && !hidden.get(at).copied().unwrap_or(false)
}

/// The next row a key can pick from `at`, a row at a time in `step`'s direction, going round.
fn step_to(rows: &[Row], hidden: &[bool], at: usize, step: isize) -> usize {
    let count = rows.len().max(1) as isize;
    let mut next = at as isize;
    for _ in 0..count {
        next = (next + step).rem_euclid(count);
        if pickable(rows, hidden, next as usize) {
            return next as usize;
        }
    }
    at
}

/// Folds the server at `at`, or unfolds it, or with `z` every server; the pick goes up to the server that hides it.
fn fold_key(ui: &mut Ui, rows: &[Row], at: Option<usize>) {
    match at.and_then(|at| rows.get(at)).and_then(server_of) {
        Some(server) => {
            ui.folds.toggle(LIST, server, ui.now);
        }
        None => {
            let servers: Vec<String> = rows.iter().filter_map(server_of).map(str::to_string).collect();
            ui.folds.all(LIST, &servers, ui.now);
        }
    }
    let hidden = hidden(ui, rows, false);
    if let Some(Overlay::Pull(card)) = ui.overlay.as_mut()
        && let Card::Sync(card) = card.as_mut()
    {
        if let Some(at) = at {
            card.index = at;
        }
        while card.index > 0 && !pickable(rows, &hidden, card.index) {
            card.index -= 1;
        }
    }
}

/// A click on a row picks it; on a server it folds it, or unfolds it.
pub fn click(ui: &mut Ui, controller: &Controller, target: Option<Target>) -> bool {
    let Some(Overlay::Pull(card)) = ui.overlay.as_mut() else { return false };
    let Card::Sync(card) = card.as_mut() else { return false };
    let Some(Target::Item(at)) = target else { return false };
    card.index = at;
    let rows = rows_of(ui, controller);
    if rows.get(at).and_then(server_of).is_some() {
        fold_key(ui, &rows, Some(at));
    }
    true
}

/// The card's keys.
pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let rows = rows_of(ui, controller);
    let hidden = hidden(ui, &rows, false);
    let now = ui.now;
    let Some(Overlay::Pull(card)) = ui.overlay.as_mut() else { return };
    let Card::Sync(card) = card.as_mut() else { return };
    let picked = rows.get(card.index).cloned();
    match name {
        "Enter" | "Space" if picked.as_ref().and_then(server_of).is_some() => {
            let at = card.index;
            return fold_key(ui, &rows, Some(at));
        }
        fold::ALL_KEY => return fold_key(ui, &rows, None),
        "j" | "DownArrow" => card.index = step_to(&rows, &hidden, card.index, 1),
        "k" | "UpArrow" => card.index = step_to(&rows, &hidden, card.index, -1),
        "Escape" | "q" | "a" => ui.overlay = None,
        "+" => {
            card.changed = Some(now);
            add(ui, controller, &sync::missing(&rows));
        }
        "-" | "Delete" => {
            card.changed = Some(now);
            take_out(ui, controller, &sync::gone(&rows));
        }
        "r" => {
            card.changed = Some(now);
            take_out(ui, controller, &sync::gone(&rows));
            add(ui, controller, &sync::missing(&rows));
        }
        "Enter" => match picked {
            Some(Row::Missing { server, database }) => {
                card.changed = Some(now);
                add(ui, controller, &[(server, database)]);
            }
            Some(Row::Gone { server, database, active: false, .. }) => {
                card.changed = Some(now);
                take_out(ui, controller, &[(server, database)]);
            }
            Some(Row::Gone { database, active: true, .. }) => controller.add_log(
                format!("{database} is the one in use - switch to another database before taking it out"),
                Hue::Yellow,
            ),
            Some(Row::Both { server, database, .. }) => go_to(ui, &server, &database),
            _ => {}
        },
        _ => {}
    }
    let after = rows_of(ui, controller);
    let hidden = self::hidden(ui, &after, false);
    if let Some(Overlay::Pull(card)) = ui.overlay.as_mut()
        && let Card::Sync(card) = card.as_mut()
        && !pickable(&after, &hidden, card.index)
    {
        let back = card.index.min(after.len().saturating_sub(1));
        card.index = if pickable(&after, &hidden, back) { back } else { step_to(&after, &hidden, back, -1) };
    }
}

/// Whether the motion is off: reduced motion, or frozen frames (the screen tests).
fn still(ui: &Ui) -> bool {
    ui.reduced_motion || !ui.motion.enabled
}

/// Each frame while the card is open: what changed since the last one - rows gone, `+` rows now in both - is noted
/// to move, and the counts roll towards their numbers.
pub fn poll(ui: &mut Ui, controller: &Controller) {
    let open = matches!(&ui.overlay, Some(Overlay::Pull(card)) if matches!(card.as_ref(), Card::Sync(_)));
    if !open {
        return;
    }
    let rows = rows_of(ui, controller);
    let (adds, outs) = (sync::missing(&rows).len() as f64, sync::gone(&rows).len() as f64);
    let shown = [ui.roll(ROLL_ADDS, adds, false, true), ui.roll(ROLL_OUTS, outs, false, true)];
    let (now, still) = (ui.now, still(ui));
    let Some(Overlay::Pull(card)) = ui.overlay.as_mut() else { return };
    let Card::Sync(card) = card.as_mut() else { return };
    card.shown = shown;
    if let Some(last) = card.last.take().filter(|_| !still) {
        noticed(card, &last, &rows, now);
    }
    card.went.retain(|went| now.saturating_duration_since(went.since) < STRIKE + FOLD);
    card.came.retain(|(.., since)| now.saturating_duration_since(*since) < SLIDE);
    card.last = Some(rows);
}

/// What changed between two frames' rows: the rows gone, and the `+` rows now in both.
fn noticed(card: &mut SyncCard, last: &[Row], rows: &[Row], now: Instant) {
    for (at, row) in last.iter().enumerate().filter(|(_, row)| row.is_database()) {
        if !rows.iter().any(|kept| kept.names() == row.names()) {
            card.went.push(Went { at, row: row.clone(), since: now });
        }
    }
    for row in rows {
        let Row::Both { server, database, .. } = row else { continue };
        if last.iter().any(|before| matches!(before, Row::Missing { .. }) && before.names() == row.names()) {
            card.came.push((server.clone(), database.clone(), now));
        }
    }
}

/// Whether the card moves: a row glinting, striking through, folding or sliding in, or a count rolling.
pub fn animating(ui: &Ui, card: &SyncCard) -> bool {
    if still(ui) {
        return false;
    }
    let within = |since: Instant, length: Duration| ui.now.saturating_duration_since(since) < length;
    card.changed.is_some_and(|at| within(at, GLINT))
        || card.went.iter().any(|went| within(went.since, STRIKE + FOLD))
        || card.came.iter().any(|(.., since)| within(*since, SLIDE))
        || ui.rolling("sync:")
}

/// A row's mark (two cells, then its sign), text and colour; `sign` instead of a `●` row's own.
fn line(row: &Row, picked: bool, sign: Option<Seg>) -> Vec<Seg> {
    let mark = if picked { " ▸ " } else { "   " };
    match row {
        Row::Server { server, state: Server::Answers(count) } => {
            vec![seg(format!(" ● {server}"), C::White), seg(format!(" · {count} databases"), C::DarkGray)]
        }
        Row::Server { server, state: Server::Down(count) } => vec![
            seg(format!(" ✗ {server}"), C::Red),
            seg(format!(" doesn't answer · {count} connection strings name it"), C::DarkGray),
        ],
        Row::Server { server, state: Server::Reading } => {
            vec![seg(format!(" ◌ {server}"), C::Gray), seg(" · its databases aren't read yet", C::DarkGray)]
        }
        Row::Both { database, active, .. } => {
            let sign = sign.unwrap_or_else(|| seg("●", C::Green));
            let mut line = vec![seg(mark, C::Green), sign, seg(format!(" {database}"), C::Green)];
            if *active {
                line.push(seg("  in use", C::DarkGreen));
            }
            line
        }
        Row::Missing { database, .. } => {
            vec![seg(format!("{mark}+ {database}"), C::Cyan), seg("  not in secrets.json", C::DarkCyan)]
        }
        Row::Gone { database, down, active, .. } => {
            let why = match (down, active) {
                (_, true) => "  in use - switch first",
                (true, false) => "",
                (false, false) => "  gone from the server",
            };
            vec![seg(format!("{mark}✗ {database}"), C::Red), seg(why, C::DarkRed)]
        }
    }
}

/// A row on the list: one of the rows now (by its place), or one just taken out.
enum Shown<'a> {
    Now(usize),
    Went(&'a Went),
}

/// The rows now with the ones just taken out back where they were, while they strike through and fold.
fn shown(card: &SyncCard, count: usize) -> Vec<Shown<'_>> {
    let mut list: Vec<Shown> = (0..count).map(Shown::Now).collect();
    let mut went: Vec<&Went> = card.went.iter().collect();
    went.sort_by_key(|went| went.at);
    for went in went {
        list.insert(went.at.min(list.len()), Shown::Went(went));
    }
    list
}

/// A row on its way out: struck through, then folding - the last of its batch squashed to a line under half its
/// height - or gone (none).
fn going(ui: &Ui, card: &SyncCard, went: &Went) -> Option<Vec<Seg>> {
    let after = ui.now.saturating_duration_since(went.since);
    let struck = || -> Vec<Seg> {
        line(&went.row, false, None).into_iter().map(|part| Seg { fg: C::DarkRed, strike: true, ..part }).collect()
    };
    if after < STRIKE {
        return Some(struck());
    }
    let folded = ease((after - STRIKE).as_secs_f64() / FOLD.as_secs_f64());
    let batch: Vec<&Went> = card.went.iter().filter(|other| other.since == went.since).collect();
    let place = batch.iter().position(|other| other.at == went.at).unwrap_or(0);
    let left = batch.len() as f64 * (1.0 - folded);
    let kept = left.ceil() as usize;
    if place >= kept {
        return None;
    }
    if place + 1 == kept && left.fract() > 0.0 && left.fract() < SQUASHED {
        let wide = super::seg::width(&struck());
        return Some(vec![seg(format!("   {}", "▔".repeat(wide.saturating_sub(3))), C::DarkRed)]);
    }
    Some(struck())
}

/// A row added: sliding in from the right, its `+` turning into a green `●` on the way.
fn arriving(ui: &Ui, card: &SyncCard, row: &Row, picked: bool) -> Option<Vec<Seg>> {
    let names = row.names();
    let (.., since) =
        card.came.iter().find(|(server, database, _)| Some((server.as_str(), database.as_str())) == names)?;
    let through = ease(ui.now.saturating_duration_since(*since).as_secs_f64() / SLIDE.as_secs_f64());
    let sign = if through < TURN_AT { seg("+", C::Cyan) } else { seg("●", C::Green) };
    Some(super::db_rows::slide_in(line(row, picked, Some(sign)), through, INNER))
}

/// The counts, rolling to their numbers and tinted while they change.
fn counts(card: &SyncCard) -> Vec<Seg> {
    let [(adds, add_tint), (outs, out_tint)] = card.shown;
    vec![
        seg(" ", C::Gray),
        seg(format!("{adds:.0}"), add_tint.unwrap_or(C::Gray)),
        seg(" to add · ", C::Gray),
        seg(format!("{outs:.0}"), out_tint.unwrap_or(C::Gray)),
        seg(" to take out", C::Gray),
        seg(" · nothing on a server is touched", C::DarkGray),
    ]
}

/// A server's row: its fold triangle, what it says, and folded, how many of its rows it hides.
fn server_line(ui: &Ui, row: &Row, hides: usize) -> Vec<Seg> {
    let Some(server) = server_of(row) else { return line(row, false, None) };
    let mut segs = vec![seg(format!(" {}", fold::mark(ui, LIST, server)), C::DarkCyan)];
    segs.extend(line(row, false, None));
    segs.extend(fold::summary(ui, LIST, server, vec![seg(format!(" · {hides} folded"), C::DarkCyan)]));
    segs
}

/// The card, centred over the database screen.
pub fn rows(ui: &Ui, controller: &Controller, card: &SyncCard, width: usize, rows: usize) -> Vec<Vec<Seg>> {
    let all = rows_of(ui, controller);
    let index = card.index.min(all.len().saturating_sub(1));
    let hidden = hidden(ui, &all, true);
    let server_of_went = |went: &Went| {
        let server = went.row.names().map(|(server, _)| server.to_string());
        server.is_some_and(|server| ui.folds.folded(LIST, &server))
    };
    let list: Vec<Shown> = shown(card, all.len())
        .into_iter()
        .filter(|row| match row {
            Shown::Now(now) => !hidden[*now],
            Shown::Went(went) => !server_of_went(went),
        })
        .collect();
    let at = list.iter().position(|row| matches!(row, Shown::Now(now) if *now == index)).unwrap_or(0);
    let top = (at + 1).saturating_sub(ROWS_MOST);
    let since = card.changed.filter(|_| !still(ui)).map(|at| ui.now.saturating_duration_since(at));
    let glint = since.filter(|since| *since < GLINT).map(|since| since.as_secs_f64() / GLINT.as_secs_f64());
    let mut lines: Vec<Vec<Seg>> = Vec::new();
    for row in list.iter().skip(top).take(ROWS_MOST) {
        match row {
            Shown::Went(went) => lines.extend(going(ui, card, went)),
            Shown::Now(now) => {
                let row = &all[*now];
                let picked = *now == index;
                let hides = all[*now + 1..].iter().take_while(|row| row.is_database()).count();
                let drawn = match server_of(row) {
                    Some(_) => server_line(ui, row, hides),
                    None => arriving(ui, card, row, picked).unwrap_or_else(|| line(row, picked, None)),
                };
                let drawn = aim(drawn, Target::Item(*now));
                let mut drawn = if picked { focus_row(drawn, INNER) } else { drawn };
                if let Some(through) = glint.filter(|_| *now == index) {
                    drawn = super::seg::sweep(drawn, through, INNER, C::Black, C::Cyan);
                }
                lines.push(drawn);
            }
        }
    }
    let more = list.len().saturating_sub(top + ROWS_MOST);
    if more > 0 {
        lines.push(vec![seg(format!("   … {more} more (j k)"), C::DarkGray)]);
    }
    lines.push(Vec::new());
    lines.push(counts(card));
    lines.push(vec![seg(" Enter this row · + add all · - take all out · r both · j k pick · Esc close", C::DarkGray)]);
    lines.push(vec![seg(FOLD_HINT, C::DarkGray)]);
    boxed_in(C::Cyan, " Servers and secrets.json", lines, "", width, rows, INNER)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(server: &str, database: &str) -> (String, String) {
        (server.into(), database.into())
    }

    #[test]
    fn rows_gone_and_plus_rows_now_in_both_are_noticed_between_frames() {
        let now = Instant::now();
        let before = vec![
            Row::Server { server: "localhost".into(), state: Server::Answers(2) },
            Row::Missing { server: "localhost".into(), database: "Orders".into() },
            Row::Gone { server: "localhost".into(), database: "Old".into(), down: false, active: false },
            Row::Both { server: "localhost".into(), database: "Shop".into(), active: true },
        ];
        let after = vec![
            Row::Server { server: "localhost".into(), state: Server::Answers(2) },
            Row::Both { server: "localhost".into(), database: "Orders".into(), active: false },
            Row::Both { server: "localhost".into(), database: "Shop".into(), active: true },
        ];
        let mut card = SyncCard::new(1);
        noticed(&mut card, &before, &after, now);
        assert_eq!(card.went.len(), 1);
        assert_eq!((card.went[0].at, card.went[0].row.names()), (2, Some(("localhost", "Old"))));
        assert_eq!(
            card.came.iter().map(|(server, database, _)| (server.clone(), database.clone())).collect::<Vec<_>>(),
            vec![named("localhost", "Orders")]
        );
        let list = shown(&card, after.len());
        assert!(matches!(list[2], Shown::Went(_)), "back where it was, among the rows now");
        assert_eq!(list.len(), 4);
    }
}
