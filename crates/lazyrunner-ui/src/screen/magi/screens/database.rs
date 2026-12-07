//! The database screen (`d`) in NERV mode, as the data banks: the header a MAGI file card (`CODE` · `FILE` · `UNITS`),
//! each server's answer a periodic check - 点検中 · CHECKING while it's asked, 応答 · ONLINE or 無応答 · NO RESPONSE once
//! it answers - the active database marked `◆`, the save points a record with the lift's 現在位置 marker and their
//! changes mirrored ladders round a `║` spine, a pull's steps named as NERV names them with the tables streaming past
//! as numbered blocks and a failed pull refused in a `╔═╗` plate, and the files and sources sections an archive and
//! the links out. A linked twin reads 同期 · LINKED.

use lazyrunner_core::run::pull::Step;
use unicode_width::UnicodeWidthStr;

use super::super::super::Ui;
use super::super::super::database::Reach;
use super::super::super::save_rail::Look;
use super::super::super::seg::{Seg, styled};
use super::super::canvas::hue;
use super::super::nerv;
use super::{labels, pair, plate, plate_box};

const CHECKING: (&str, &str) = ("点検中", "CHECKING");
const ONLINE: (&str, &str) = ("応答", "ONLINE");
const NO_RESPONSE: (&str, &str) = ("無応答", "NO RESPONSE");
const ACTIVE: &str = " ◆ ";
const SAVE_POINTS: (&str, &str) = ("保存記録", "SAVE POINTS");
const HERE: (&str, &str) = ("現在位置", "YOU ARE HERE");
const ARCHIVE: (&str, &str) = ("保管庫", "ARCHIVE");
const SOURCES: (&str, &str) = ("接続先", "SOURCES");
const LINKED: (&str, &str) = ("同期", "LINKED");
const REFUSED: (&str, &str) = ("拒絶", "PULL REFUSED");
/// The ladders' rung and spine, and the lift's marker.
const RUNG: &str = "┃";
const SPINE: &str = "║";
const LIFT: &str = "◆";
/// The card's cut corners.
const CARD: (&str, &str) = (" ╱ ", " ╲");
/// How many of the tables streaming past show, and the block before each.
const BLOCKS: usize = 3;
const BLOCK: &str = "▸";

/// The header as a MAGI file card: the connection strings' key, the file, how many, and the active one's mark.
pub fn header(ui: &Ui, key: &str, groups: &str, size: usize) -> Option<Vec<Seg>> {
    labels(ui)?;
    let (open, close) = CARD;
    let text = format!("{open}CODE: {key}{groups} · FILE: secrets.json · UNITS: {size} · {LIFT} ACTIVE{close}");
    Some(vec![styled(text, nerv::style(ui, hue::accent(), false))])
}

/// A server's answer as a periodic check: asked (`lit` while it breathes), online in so many ms, or no response;
/// none for a local instance, which keeps its own.
pub fn answer(ui: &Ui, reach: Option<Reach>, lit: bool) -> Option<Seg> {
    let labels = labels(ui)?;
    let (text, color, bold) = match reach? {
        Reach::Up(ms) => (format!("{} {ms} ms", pair(labels, ONLINE)), hue::good(), false),
        Reach::Down => (pair(labels, NO_RESPONSE), hue::bad(), true),
        Reach::Checking => (pair(labels, CHECKING), if lit { hue::busy() } else { hue::accent_dim() }, false),
    };
    Some(styled(text, nerv::style(ui, color, bold)))
}

/// The answers' least width, so an answer coming in doesn't shift the columns after it.
pub fn answer_cells(ui: &Ui) -> Option<usize> {
    let labels = labels(ui)?;
    Some(pair(labels, NO_RESPONSE).width().max(pair(labels, ONLINE).width() + " 9999 ms".len()))
}

/// The active database's mark.
pub fn active(ui: &Ui) -> Option<Seg> {
    labels(ui)?;
    Some(styled(ACTIVE, nerv::style(ui, hue::accent(), true)))
}

/// What goes before a linked twin's name.
pub fn linked(ui: &Ui) -> Option<String> {
    Some(format!("{} ", pair(labels(ui)?, LINKED)))
}

/// How the save points are worded and drawn.
pub fn look(ui: &Ui) -> Option<Look> {
    let labels = labels(ui)?;
    Some(Look { title: pair(labels, SAVE_POINTS), marker: LIFT, here: pair(labels, HERE), bead: RUNG, axis: SPINE })
}

/// The files section's name.
pub fn archive(ui: &Ui) -> Option<String> {
    Some(pair(labels(ui)?, ARCHIVE))
}

/// The sources section's name.
pub fn sources(ui: &Ui) -> Option<String> {
    Some(pair(labels(ui)?, SOURCES))
}

/// A pull step's name as NERV names it.
pub fn step(ui: &Ui, step: Step) -> Option<String> {
    let japanese = match step {
        Step::Check => "確認",
        Step::Export => "抽出",
        Step::Import => "注入",
        Step::AfterPull => "後処理",
        Step::Migrations => "移行",
        Step::Switch => "切替",
        Step::Swap => "交換",
    };
    Some(plate(labels(ui)?, (japanese, &step.name().to_uppercase())))
}

/// The tables streaming past while data flows: the last few done as numbered blocks, then the one going now.
pub fn stream(ui: &Ui, tables: Option<(usize, usize)>, table: Option<&str>) -> Option<Vec<Seg>> {
    labels(ui)?;
    let (at, _) = tables?;
    let blocks: Vec<String> = (at.saturating_sub(BLOCKS - 1).max(1)..=at).map(|n| format!("{BLOCK}{n:05}")).collect();
    let mut line = vec![styled(format!("   {}", blocks.join(" ")), nerv::style(ui, hue::accent_dim(), false))];
    if let Some(table) = table {
        line.push(styled(format!(" {table}"), nerv::style(ui, hue::accent(), false)));
    }
    Some(line)
}

/// A failed pull refused: the plate, its step and the first line of why, `inner` cells wide.
pub fn refused(ui: &Ui, step: Step, why: &str, inner: usize) -> Option<Vec<Vec<Seg>>> {
    let labels = labels(ui)?;
    let words = format!(" {}   {} · {why}", pair(labels, REFUSED), step.name());
    Some(plate_box(ui, &words, hue::bad(), inner))
}
