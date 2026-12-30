//! `, A z`: the diagnostics box (#131). `g` writes a new zip in the background; the ones written before are listed,
//! newest first: `Enter` looks inside one right here - what to do before it goes on a public issue - `o` shows it in
//! its folder, `y` copies its path, `d` deletes it after a y/n. `c` cleans up: older zips and the logs from before the
//! current ones, picked with `Space`, gone after one y/n that says how much it frees.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::diagnostics_files::{self as files, Leftover, Page, Zip};
use super::{Overlay, Ui, keys};

/// Lines a page key moves by.
const PAGE: isize = 15;

/// The open box: the zips, the picked one, how much a clean-up could free, what it shows, and the y/n it asks.
#[derive(Clone, Debug)]
pub struct View {
    pub zips: Vec<Zip>,
    pub index: usize,
    pub to_free: u64,
    pub showing: Showing,
    pub asking: Option<Ask>,
}

/// A y/n before files go: what it asks about is what `y` deletes, whatever happened to the list since.
#[derive(Clone, Debug)]
pub struct Ask {
    pub question: String,
    paths: Vec<PathBuf>,
    /// What the log says once they're gone.
    done: String,
}

#[derive(Clone, Debug)]
pub enum Showing {
    Zips,
    Inside(Inside),
    CleanUp { found: Vec<Leftover>, index: usize },
}

/// What's inside a zip: its files, the one shown, the line at the top; its lines as they were last broken, for how many
/// cells.
#[derive(Clone, Debug)]
pub struct Inside {
    pub zip: Zip,
    pub pages: Vec<Page>,
    pub page: usize,
    pub top: usize,
    lines: Vec<String>,
    laid: Option<(usize, usize)>,
}

impl Inside {
    /// The shown file's lines, broken to `cells`: nothing in it is cut off, so nothing is missed.
    pub fn lines(&mut self, cells: usize) -> &[String] {
        if self.laid != Some((self.page, cells)) {
            let text = self.pages.get(self.page).map_or("", |page| page.text.as_str());
            self.lines = text.lines().flat_map(|line| broken(line, cells)).collect();
            self.laid = Some((self.page, cells));
        }
        &self.lines
    }

    /// Keeps the top where `rows` lines from it are all there, when there are as many.
    pub fn settle(&mut self, rows: usize) {
        self.top = self.top.min(self.lines.len().saturating_sub(rows));
    }
}

/// `line` in pieces of at most `cells`.
fn broken(line: &str, cells: usize) -> Vec<String> {
    let mut pieces = vec![String::new()];
    let mut used = 0;
    for grapheme in line.graphemes(true) {
        let wide = grapheme.width();
        if used + wide > cells.max(1) && used > 0 {
            pieces.push(String::new());
            used = 0;
        }
        if let Some(piece) = pieces.last_mut() {
            piece.push_str(grapheme);
        }
        used += wide;
    }
    pieces
}

pub(super) fn view(ui: &Ui) -> Option<&View> {
    match &ui.overlay {
        Some(Overlay::Diagnostics(view)) => Some(view),
        _ => None,
    }
}

pub(super) fn view_mut(ui: &mut Ui) -> Option<&mut View> {
    match &mut ui.overlay {
        Some(Overlay::Diagnostics(view)) => Some(view),
        _ => None,
    }
}

/// The picked row of what the box shows, for a click.
pub fn picked_row(view: &View) -> usize {
    match &view.showing {
        Showing::CleanUp { index, .. } => *index,
        Showing::Zips | Showing::Inside(_) => view.index,
    }
}

/// What `y` would delete now: an agent asks its user first.
pub fn asking(ui: &Ui) -> Option<String> {
    view(ui)?.asking.as_ref().map(|ask| ask.question.clone())
}

fn ask_zip(zip: &Zip) -> Ask {
    let name = name_of(&zip.path);
    Ask {
        question: format!("Delete {name}? It can't be undone."),
        paths: vec![zip.path.clone()],
        done: format!("Deleted {name}"),
    }
}

/// The y/n for the picked ones of `found`, when any is.
fn ask_clean_up(found: &[Leftover]) -> Option<Ask> {
    let picked = || found.iter().filter(|each| each.picked);
    let paths: Vec<PathBuf> = picked().flat_map(|each| each.files.clone()).collect();
    let bytes = files::said(picked().map(|each| each.bytes).sum());
    let what = if paths.len() == 1 { "1 file".to_string() } else { format!("{} files", paths.len()) };
    (!paths.is_empty()).then(|| Ask {
        question: format!("Delete {what} and free {bytes}? It can't be undone."),
        paths,
        done: "Cleaned up".into(),
    })
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

fn leftovers(controller: &Controller) -> Vec<Leftover> {
    let named = |key: &str| {
        controller.apps.iter().find(|app| app.key == key).map_or_else(|| key.to_string(), |app| app.name.clone())
    };
    files::leftovers(controller.state_folder(), &controller.paths().state_dir, named)
}

fn read(controller: &Controller) -> (Vec<Zip>, u64) {
    let to_free = leftovers(controller).iter().map(|each| each.bytes).sum();
    (files::zips(controller.state_folder()), to_free)
}

/// `, A z`: the box, on the newest zip.
pub fn open(ui: &mut Ui, controller: &Controller) {
    let (zips, to_free) = read(controller);
    let view = View { zips, index: 0, to_free, showing: Showing::Zips, asking: None };
    ui.overlay = Some(Overlay::Diagnostics(Box::new(view)));
}

/// The list as it is on disk now, the pick on `wanted`, or where it was.
fn refresh(ui: &mut Ui, controller: &Controller, wanted: Option<&Path>) {
    let (zips, to_free) = read(controller);
    let Some(view) = view_mut(ui) else { return };
    let kept = wanted.map(Path::to_path_buf).or_else(|| view.zips.get(view.index).map(|zip| zip.path.clone()));
    let found = zips.iter().position(|zip| Some(&zip.path) == kept.as_ref());
    view.index = found.unwrap_or_else(|| view.index.min(zips.len().saturating_sub(1)));
    (view.zips, view.to_free) = (zips, to_free);
}

/// A zip being written that's done: it's on top of the open list, picked - unless the box shows or asks about another.
pub fn poll(ui: &mut Ui, controller: &Controller) {
    let Some(writing) = &ui.zip_writing else { return };
    let written = match writing.try_recv() {
        Ok(written) => written,
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => None,
    };
    ui.zip_writing = None;
    let at_list = view(ui).is_some_and(|view| matches!(view.showing, Showing::Zips) && view.asking.is_none());
    refresh(ui, controller, written.as_deref().filter(|_| at_list));
}

/// Whether a zip is being written while the box is open: its row spins.
pub fn stepping(ui: &Ui) -> bool {
    ui.zip_writing.is_some() && view(ui).is_some()
}

/// What tells the box its zip was written: where, or that it couldn't be.
pub type Writing = Receiver<Option<PathBuf>>;

pub fn key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let Some(view) = view(ui) else { return };
    match (&view.showing, view.asking.is_some()) {
        (_, true) => answer(ui, controller, name),
        (Showing::Zips, _) => list_key(ui, controller, name),
        (Showing::Inside(_), _) => inside_key(ui, controller, name),
        (Showing::CleanUp { .. }, _) => clean_key(ui, name),
    }
}

fn list_key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let zip = view(ui).and_then(|view| view.zips.get(view.index).cloned());
    match (name, zip) {
        ("Escape" | "q", _) => ui.overlay = None,
        ("g", _) => super::bundle::write(ui, controller),
        ("c", _) => clean_up(ui, controller),
        ("j" | "DownArrow", _) => step(ui, 1),
        ("k" | "UpArrow", _) => step(ui, -1),
        ("Enter" | "Space", Some(zip)) => look_inside(ui, controller, zip),
        (_, Some(zip)) => zip_key(ui, controller, name, &zip),
        _ => {}
    }
}

/// What can be done with a zip, in the list and inside it: show it in its folder, copy its path, delete it.
fn zip_key(ui: &mut Ui, controller: &mut Controller, name: &str, zip: &Zip) {
    match name {
        "o" => super::bundle::show(ui, controller, &zip.path),
        "y" => super::copy::put(ui.clipboard, controller, &zip.path.display().to_string(), "the zip's path"),
        "d" | "Delete" => {
            if let Some(view) = view_mut(ui) {
                view.asking = Some(ask_zip(zip));
            }
        }
        _ => {}
    }
}

fn step(ui: &mut Ui, by: isize) {
    let Some(view) = view_mut(ui) else { return };
    match &mut view.showing {
        Showing::Zips => view.index = keys::wrapped(view.index, by, view.zips.len()),
        Showing::CleanUp { found, index } => *index = keys::wrapped(*index, by, found.len()),
        Showing::Inside(inside) => inside.top = inside.top.saturating_add_signed(by),
    }
}

/// `Enter`: the zip's files, right in the box.
fn look_inside(ui: &mut Ui, controller: &mut Controller, zip: Zip) {
    match files::pages(&zip.path) {
        Ok(pages) => {
            let inside = Inside { zip, pages, page: 0, top: 0, lines: Vec::new(), laid: None };
            if let Some(view) = view_mut(ui) {
                view.showing = Showing::Inside(inside);
            }
        }
        Err(error) => controller.add_log(format!("✗ Couldn't open {}: {error}", name_of(&zip.path)), Hue::Red),
    }
}

/// Inside a zip: j k and the page keys scroll, h l (Tab) go through its files, o y d as in the list, Esc goes back.
fn inside_key(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let Some(View { showing: Showing::Inside(inside), .. }) = view_mut(ui) else { return };
    let count = inside.pages.len();
    let turned = match name {
        "l" | "RightArrow" | "Tab" => Some(1),
        "h" | "LeftArrow" | "Shift+Tab" => Some(-1),
        _ => None,
    };
    if let Some(by) = turned.filter(|_| count > 0) {
        (inside.page, inside.top) = (keys::wrapped(inside.page, by, count), 0);
        return;
    }
    match name {
        "Escape" | "q" | "Backspace" => {
            if let Some(view) = view_mut(ui) {
                view.showing = Showing::Zips;
            }
        }
        "j" | "DownArrow" => step(ui, 1),
        "k" | "UpArrow" => step(ui, -1),
        "PageDown" | "Ctrl+D" | "Space" => step(ui, PAGE),
        "PageUp" | "Ctrl+U" => step(ui, -PAGE),
        "Home" | "<" => inside.top = 0,
        "End" | ">" | "G" => inside.top = usize::MAX,
        _ => {
            let zip = inside.zip.clone();
            zip_key(ui, controller, name, &zip);
        }
    }
}

/// `c`: what can go, when anything can.
fn clean_up(ui: &mut Ui, controller: &mut Controller) {
    let found = leftovers(controller);
    if found.is_empty() {
        controller
            .add_log("Nothing to clean up: no older zips, and no logs from before the current ones", Hue::DarkGray);
        return;
    }
    if let Some(view) = view_mut(ui) {
        view.showing = Showing::CleanUp { found, index: 0 };
    }
}

fn clean_key(ui: &mut Ui, name: &str) {
    let Some(view) = view_mut(ui) else { return };
    let Showing::CleanUp { found, index } = &mut view.showing else { return };
    match name {
        "Escape" | "q" | "Backspace" => view.showing = Showing::Zips,
        "j" | "DownArrow" => step(ui, 1),
        "k" | "UpArrow" => step(ui, -1),
        "Space" => {
            if let Some(each) = found.get_mut(*index) {
                each.picked = !each.picked;
            }
        }
        "a" => {
            let all = found.iter().all(|each| each.picked);
            found.iter_mut().for_each(|each| each.picked = !all);
        }
        "Enter" => view.asking = ask_clean_up(found),
        _ => {}
    }
}

/// The y/n: only `y` deletes.
fn answer(ui: &mut Ui, controller: &mut Controller, name: &str) {
    let Some(view) = view_mut(ui) else { return };
    let Some(ask) = view.asking.take().filter(|_| name == "y") else { return };
    view.showing = Showing::Zips;
    let freed = files::delete(&ask.paths);
    if freed.failed.is_empty() {
        controller.add_log(format!("{}: {} freed", ask.done, files::said(freed.bytes)), Hue::Cyan);
    }
    for failed in &freed.failed {
        controller.add_log(format!("✗ Couldn't delete {failed}"), Hue::Red);
    }
    refresh(ui, controller, None);
}
