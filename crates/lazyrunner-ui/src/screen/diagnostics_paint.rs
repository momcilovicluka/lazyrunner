//! The diagnostics box drawn (#131): the zips written before, what's inside one, or what a clean-up can take away; red
//! while it asks before it deletes.

use lazyrunner_core::run::Controller;

use super::diagnostics::{Inside, Showing, View, view, view_mut};
use super::diagnostics_files::{self as files, Leftover, Page, Zip};
use super::icons::{self, Icon};
use super::mouse::Target;
use super::overlays::{box_inner, boxed, boxed_in};
use super::seg::{Seg, aim, ellipsis, focus_row, pad, seg};
use super::theme::C;
use super::{Ui, columns};

const TITLE: &str = "Diagnostics";
const INNER: usize = 74;
const INSIDE_INNER: usize = 116;
/// The rows a box needs besides its list or its text, and the most a list takes.
const OTHER_ROWS: usize = 12;
const MOST_ROWS: usize = 12;
const WHEN_CELLS: usize = 18;
const VERSION_CELLS: usize = 11;
const SIZE_CELLS: usize = 8;
const WHAT_CELLS: usize = 34;
const ASK_FOOTER: &str = "y deletes · any other key doesn't";
const LIST_FOOTER: &str = "Enter look inside · o in folder · y copy path · d delete · Esc closes";
const EMPTY_FOOTER: &str = "g writes one · Esc closes";
const INSIDE_FOOTER: &str = "j k scroll · h l another file · o show in folder · y copy path · d delete · Esc back";
const CLEAN_FOOTER: &str = "Space picks · a all or none · Enter deletes the picked ones · Esc back";
/// Said of a zip from before the project was left out of them.
const TELLS: &str = "holds your apps' output";
const WARNING: &str = " Made by an older lazyrunner: it holds your apps' output or your screen. Don't attach it to a \
                       public issue - g writes one without them.";

pub fn rows(ui: &mut Ui, controller: &Controller, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(asking) = view(ui).map(|view| view.asking.as_ref().map(|ask| ask.question.clone())) else {
        return Vec::new();
    };
    let inside = matches!(view(ui), Some(View { showing: Showing::Inside(_), .. }));
    let inner = box_inner(cells, if inside { INSIDE_INNER } else { INNER });
    let room = rows.saturating_sub(OTHER_ROWS).max(1);
    let (title, mut lines, footer) = if inside {
        inside_rows(ui, inner, room)
    } else {
        let Some(view) = view(ui).cloned() else { return Vec::new() };
        match &view.showing {
            Showing::CleanUp { found, index } => clean_rows(ui, found, (*index, asking.is_some()), inner, room),
            Showing::Zips | Showing::Inside(_) => list_rows(ui, controller, &view, inner, room),
        }
    };
    let title = icons::titled(ui.nerd, Icon::Zip, &title);
    match asking {
        Some(question) => {
            lines.extend([Vec::new(), vec![seg(format!(" {question}"), C::Yellow)]]);
            boxed_in(C::Red, &title, lines, ASK_FOOTER, cells, rows, inner)
        }
        None => boxed(&title, lines, footer, cells, rows, inner),
    }
}

type Drawn = (String, Vec<Vec<Seg>>, &'static str);

fn key_line(key: &str, what: &str, aside: String) -> Vec<Seg> {
    vec![seg(format!("  {key}  "), C::Cyan), seg(pad(what, WHAT_CELLS), C::White), seg(aside, C::DarkGray)]
}

/// The rows of a list of `count` around the picked one that fit in `room`: the first, how many.
fn window(count: usize, picked: usize, room: usize) -> (usize, usize) {
    let room = room.clamp(1, MOST_ROWS);
    (picked.saturating_sub(room / 2).min(count.saturating_sub(room)), room)
}

/// What a click on a row does: picks it, but nothing while the box asks.
fn row_target(asks: bool, at: usize) -> Target {
    if asks { Target::Box } else { Target::Item(at) }
}

fn list_rows(ui: &mut Ui, controller: &Controller, view: &View, inner: usize, room: usize) -> Drawn {
    let free = if view.to_free > 0 { format!("{} to free", files::said(view.to_free)) } else { String::new() };
    let mut lines = vec![
        key_line("g", "New diagnostics zip", "leaves your project out".into()),
        key_line("c", "Clean up…", free),
        Vec::new(),
        vec![seg("  Earlier zips", C::DarkCyan), seg(format!(" · the last {} are kept", files::KEPT), C::DarkGray)],
    ];
    if ui.zip_writing.is_some() {
        let spin = if ui.reduced_motion { "…" } else { columns::spinner(ui) };
        lines.push(vec![seg(format!("   {spin} writing a new one…"), C::Yellow)]);
    }
    let bar = ui.motion.bar(view.index, ui.now);
    let now = jiff::ZonedDateTime::now();
    let (from, shown) = window(view.zips.len(), view.index, room);
    for (at, zip) in view.zips.iter().enumerate().skip(from).take(shown) {
        let row = zip_row(zip, &now, at == view.index);
        let target = row_target(view.asking.is_some(), at);
        lines.push(aim(if at == bar { focus_row(row, inner) } else { row }, target));
    }
    if view.zips.is_empty() && ui.zip_writing.is_none() {
        lines.push(vec![seg("   None yet: g writes one.", C::DarkGray)]);
    }
    let footer = if view.zips.is_empty() { EMPTY_FOOTER } else { LIST_FOOTER };
    (format!("{TITLE} · {}", controller.project.name), lines, footer)
}

fn version(zip: &Zip) -> String {
    zip.version.as_ref().map_or("can't be read".into(), |version| format!("v{version}"))
}

fn zip_row(zip: &Zip, now: &jiff::ZonedDateTime, picked: bool) -> Vec<Seg> {
    let mark = if picked { "▸" } else { " " };
    let mut row = vec![
        seg(format!("  {mark} {}", pad(&files::when(zip.taken, now), WHEN_CELLS)), C::White),
        seg(pad(&version(zip), VERSION_CELLS), C::Gray),
        seg(format!("{:>SIZE_CELLS$}", files::said(zip.bytes)), C::Gray),
    ];
    if zip.tells_of_project {
        row.push(seg(format!("  ! {TELLS}"), C::Yellow));
    }
    row
}

/// The names of a zip's files, the shown one lit.
fn tabs(pages: &[Page], shown: usize) -> Vec<Seg> {
    let name = |(at, page): (usize, &Page)| {
        let text = format!(" {} ", page.name);
        if at == shown { super::seg::on(text, C::FocusText, C::FocusBack) } else { seg(text, C::Gray) }
    };
    std::iter::once(seg(" ", C::Gray)).chain(pages.iter().enumerate().map(name)).collect()
}

/// The names from the first that leaves room for the shown one.
fn fitting_tabs(pages: &[Page], shown: usize, inner: usize) -> Vec<Seg> {
    let from = (0..=shown).find(|&from| {
        let upto = &pages[from..(shown + 1).min(pages.len())];
        super::seg::width(&tabs(upto, 0)) <= inner
    });
    let from = from.unwrap_or(shown).min(pages.len());
    columns::fit(tabs(&pages[from..], shown - from), inner)
}

fn inside_rows(ui: &mut Ui, inner: usize, room: usize) -> Drawn {
    let Some(View { showing: Showing::Inside(inside), .. }) = view_mut(ui) else {
        return (TITLE.into(), Vec::new(), INSIDE_FOOTER);
    };
    let title =
        format!("{TITLE} · {} · {}", files::when(inside.zip.taken, &jiff::ZonedDateTime::now()), version(&inside.zip));
    let mut lines = vec![fitting_tabs(&inside.pages, inside.page, inner), Vec::new()];
    if inside.zip.tells_of_project {
        lines.extend(super::seg::wrap(&[seg(WARNING, C::Yellow)], inner, 1, 3));
        lines.push(Vec::new());
    }
    lines.extend(text_rows(inside, inner, room));
    (title, lines, INSIDE_FOOTER)
}

/// The shown file from its top line on, and where that is in it.
fn text_rows(inside: &mut Inside, inner: usize, room: usize) -> Vec<Vec<Seg>> {
    let count = inside.lines(inner.saturating_sub(2)).len();
    inside.settle(room);
    let top = inside.top;
    let text = inside.lines(inner.saturating_sub(2)).iter().skip(top).take(room);
    let mut rows: Vec<Vec<Seg>> = text.map(|line| aim(vec![seg(format!(" {line}"), C::Gray)], Target::Box)).collect();
    rows.resize(room, Vec::new());
    let shown = format!(" lines {}-{} of {count}", (top + 1).min(count), (top + room).min(count));
    rows.push(vec![seg(if count > room { shown } else { String::new() }, C::DarkGray)]);
    rows
}

fn clean_rows(ui: &mut Ui, found: &[Leftover], (index, asks): (usize, bool), inner: usize, room: usize) -> Drawn {
    let bar = ui.motion.bar(index, ui.now);
    let (from, shown) = window(found.len(), index, room);
    let row = |(at, each): (usize, &Leftover)| {
        let (mark, color) = if each.picked { ("[x]", C::White) } else { ("[ ]", C::DarkGray) };
        let row = vec![
            seg(format!("  {mark} {}", pad(&ellipsis(&each.what, WHAT_CELLS), WHAT_CELLS)), color),
            seg(format!("{:>SIZE_CELLS$}", files::said(each.bytes)), color),
            seg(format!("  {}", each.note), C::DarkGray),
        ];
        aim(if at == bar { focus_row(row, inner) } else { row }, row_target(asks, at))
    };
    let mut lines: Vec<Vec<Seg>> = found.iter().enumerate().skip(from).take(shown).map(row).collect();
    let picked = found.iter().filter(|each| each.picked).map(|each| each.bytes).sum();
    let kept = " The logs being written now stay, and so does everything else.";
    lines.extend([
        Vec::new(),
        vec![seg(format!(" {} picked", files::said(picked)), C::White)],
        vec![seg(kept, C::DarkGray)],
    ]);
    (format!("{TITLE} · clean up"), lines, CLEAN_FOOTER)
}
