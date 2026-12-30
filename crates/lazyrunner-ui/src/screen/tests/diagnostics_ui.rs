//! `, A z`: the diagnostics box (#131) – its zips, what's inside one, a clean-up, and what never goes.

use std::io::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::json;

use super::super::Overlay;
use super::super::diagnostics_files::zips;
use super::super::mouse::Target;
use super::{OPENED, Screen, agent, screen};

fn folder(screen: &Screen) -> PathBuf {
    screen.controller.state_folder().to_path_buf()
}

/// A file in the state folder with `bytes` in it.
fn kept(screen: &Screen, name: &str, bytes: usize) -> PathBuf {
    let path = folder(screen).join(name);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
    std::fs::write(&path, vec![b'x'; bytes]).expect("written");
    path
}

/// A zip in the state folder, as lazyrunner `version` wrote it.
fn zip(screen: &Screen, name: &str, version: &str, more: &[(&str, &str)]) -> PathBuf {
    let path = folder(screen).join(name);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).expect("made"));
    let about = format!("lazyrunner {version} (windows x86_64)\nopen for: 3 s");
    for (name, text) in [("about.txt", about.as_str())].iter().chain(more) {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).expect("started");
        zip.write_all(text.as_bytes()).expect("written");
    }
    zip.finish().expect("finished");
    path
}

fn two_zips(name: &str) -> (Screen, PathBuf, PathBuf) {
    let mut screen = screen(name, json!({}));
    let log: String = (1..=80).map(|line| format!("12:00:{line:02} line {line}\n")).collect();
    let newer = zip(
        &screen,
        "diagnostics/lazyrunner-diagnostics-20251112-143900.zip",
        "1.209.0",
        &[("settings.json", "{}"), ("lazyrunner.log", &log)],
    );
    let older = zip(
        &screen,
        "bug-reports/lazyrunner-bug-report-20251029-124100.zip",
        "1.35.0",
        &[("output/orders.log", "select 1")],
    );
    screen.press(", A z");
    (screen, newer, older)
}

/// The zip being written is done, and the box has drawn it.
fn written(screen: &mut Screen) {
    let said = screen.ui.replays.pop().expect("writing").recv_timeout(Duration::from_secs(60)).expect("it finishes");
    screen.controller.add_log(said.1, said.0);
    screen.render(130, 40);
}

#[tokio::test]
async fn the_box_lists_the_zips_newest_first_and_writes_none_by_itself() {
    let (mut screen, ..) = two_zips("diagnostics-list");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Diagnostics(_))));
    assert!(screen.ui.zip_writing.is_none() && screen.ui.replays.is_empty(), "g writes one, not opening the box");
    let frame = screen.render(130, 40);
    insta::assert_snapshot!("diagnostics_box", frame);
    let (newer, older) = (frame.find("v1.209.0").expect("it"), frame.find("v1.35.0").expect("it"));
    assert!(newer < older, "{frame}");
    assert!(frame.contains("holds your apps' output"), "an old one says so: {frame}");
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none());
}

#[tokio::test]
async fn with_no_zips_g_writes_the_first_one_and_enter_looks_inside() {
    let mut screen = screen("diagnostics-first", json!({}));
    screen.press(", A z");
    assert!(screen.render(130, 40).contains("None yet: g writes one."));
    screen.press("Enter o y d");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Diagnostics(_))), "nothing to do them to");
    screen.press("g g");
    assert_eq!(screen.ui.replays.len(), 1, "one at a time");
    assert!(screen.render(130, 40).contains("writing a new one…"));
    written(&mut screen);
    assert_eq!(zips(&folder(&screen)).len(), 1);
    screen.press("Enter");
    let frame = screen.render(130, 40);
    assert!(!frame.contains("screen: diagnostics"), "what was on screen before the box: {frame}");
    let version = format!("lazyrunner {}", lazyrunner_core::changelog::VERSION);
    assert!(frame.contains("about.txt") && frame.contains(&version), "{frame}");
    assert!(!frame.contains("Made by an older lazyrunner"), "{frame}");
}

#[tokio::test]
async fn a_zips_files_are_read_right_in_the_box() {
    let (mut screen, newer, _) = two_zips("diagnostics-inside");
    screen.press("Enter l l");
    let frame = screen.render(130, 40);
    insta::assert_snapshot!("diagnostics_inside", frame);
    assert!(frame.contains("line 1 ") && !frame.contains("line 80"), "{frame}");
    screen.press("End");
    let frame = screen.render(130, 40);
    assert!(frame.contains("line 80") && frame.contains("of 80"), "{frame}");
    screen.press("k");
    assert!(!screen.render(130, 40).contains("line 80"), "one line up from the end, not from past it");
    screen.press("o");
    let name = newer.file_name().expect("a name").to_string_lossy().into_owned();
    let opened = OPENED.with(|opened| opened.borrow().clone());
    assert!(opened.len() == 1 && opened[0].starts_with("reveal ") && opened[0].ends_with(&name), "{opened:?}");
    screen.press("l");
    assert!(screen.render(130, 40).contains("open for: 3 s"), "round to the first file");
    screen.press("Esc j Enter");
    assert!(screen.render(130, 40).contains("Made by an older lazyrunner"), "before it's put on a public issue");
    screen.press("Esc");
    assert!(screen.render(130, 40).contains("Earlier zips"), "back to the list");
}

#[tokio::test]
async fn d_deletes_only_after_a_y_and_only_the_one_it_asked_about() {
    let (mut screen, newer, older) = two_zips("diagnostics-delete");
    screen.press("d");
    let frame = screen.render(130, 40);
    assert!(frame.contains("Delete lazyrunner-diagnostics-20251112-143900.zip? It can't be undone."), "{frame}");
    assert!(!screen.ui.hits.iter().any(|hit| matches!(hit.target, Target::Item(_))), "nothing to pick meanwhile");
    screen.press("n");
    assert!(newer.exists() && older.exists(), "any other key doesn't");
    screen.press("g d");
    written(&mut screen);
    screen.press("y");
    assert!(!newer.exists(), "the one it asked about, though a newer one came on top");
    assert!(older.exists());
    assert_eq!(zips(&folder(&screen)).len(), 2, "the new one stays too");
    assert!(
        screen.last_log().starts_with("Deleted lazyrunner-diagnostics-20251112-143900.zip: "),
        "{}",
        screen.last_log()
    );
}

#[tokio::test]
async fn a_clean_up_frees_what_is_picked_and_leaves_the_rest() {
    let (mut screen, newer, older) = two_zips("diagnostics-clean");
    let key = screen.controller.apps[0].key.clone();
    let previous = kept(&screen, &format!("logs/{key}.prev.log"), 3_000);
    let other = kept(&screen, "logs/gone-app.prev.log", 50);
    let current = kept(&screen, &format!("logs/{key}.log"), 90);
    screen.press("c");
    let frame = screen.render(130, 40);
    insta::assert_snapshot!("diagnostics_clean_up", frame);
    assert!(frame.contains("previous log of Orders") && frame.contains("1 old bug report zip"), "{frame}");
    let at = frame.lines().filter(|line| line.contains("[x]")).position(|line| line.contains("gone-app"));
    screen.press(&"j ".repeat(at.expect("listed")));
    screen.press("Space Enter");
    assert!(screen.render(130, 40).contains("Delete 2 files and free "));
    screen.press("Esc");
    assert!(previous.exists(), "Esc deletes nothing");
    screen.press("Enter y");
    assert!(!previous.exists() && !older.exists());
    assert!(other.exists() && current.exists() && newer.exists(), "not picked, being written, the newest zip");
    assert!(screen.last_log().starts_with("Cleaned up: "), "{}", screen.last_log());
    screen.press("c a a Enter");
    assert!(screen.ui.overlay.is_some() && other.exists(), "none picked: nothing to ask");
}

#[tokio::test]
async fn an_agent_deletes_nothing_without_its_users_yes() {
    let (mut screen, newer, _) = two_zips("diagnostics-agent");
    let said = agent(&mut screen, "press_keys", json!({ "keys": "d y" }), None).to_string();
    assert!(said.contains("It can't be undone") && newer.exists(), "{said}");
    agent(&mut screen, "press_keys", json!({ "keys": "y", "confirm": true }), None);
    assert!(!newer.exists(), "with it, it does");
}
