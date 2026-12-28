//! Lint (`I`) in NERV mode: a wall of slabs over the projects, each standing as its last result or the run has it -
//! shut, open, bolted or dashed - moving as that changes, on the picked one's page, plates for one or two projects,
//! and nothing of it outside NERV mode.

use std::time::Duration;

use lazyrunner_core::profile::LintEntry;
use lazyrunner_core::run::lint::{Finding, Level};
use lazyrunner_core::run::{Event, Tag};
use lazyrunner_core::testing::write;
use serde_json::{Value, json};

use super::super::Overlay;
use super::super::magi::{self, labels::Labels, screens::lint};
use super::super::mouse::Target;
use super::super::theme::Theme;
use super::magi_screens_ui::{both, nerv, shown};
use super::{SIZE, Screen, screen};

const WIDE: (u16, u16) = (170, 44);
const MIDDLE: (u16, u16) = (120, 35);
const SMALL: (u16, u16) = (80, 24);
/// Past a slab's opening or shutting.
const SETTLED: Duration = Duration::from_secs(1);
const SHUT: &str = "╱──────────────╱";
const OPEN: &str = "╱───       ────╱";

/// A folder that isn't there: it can't lint.
const GONE: &str = "portal";

/// The shop as folders that lint, each with a command of its own - one that passes at once, but `fails` - and `portal`
/// gone; Lint open on them.
pub(super) fn shop_with(config: Value, names: &[&str], fails: Option<&str>) -> Screen {
    let mut screen = screen("nerv-lint", config);
    let repo = screen.temp.join("repo");
    let entry = |name: &&str| {
        if *name != GONE {
            write(repo.join("web").join(name).join("a.ts"), "let x = 1;");
        }
        let command = if fails == Some(*name) { "no-such-command" } else { "--version" };
        LintEntry {
            key: (*name).into(),
            dir: format!("web/{name}"),
            run: vec!["git".into(), command.into()],
            ..LintEntry::default()
        }
    };
    screen.controller.project.lint.folders = names.iter().map(entry).collect();
    screen.press("I");
    // Found in the test's own folder, which no frame names.
    let shown = std::mem::replace(&mut screen.controller.root, repo);
    screen.controller.find_lint_targets();
    screen.controller.root = shown;
    screen
}

fn shop(names: &[&str]) -> Screen {
    shop_with(json!({}), names, None)
}

fn found(errors: usize, warnings: usize) -> Vec<Finding> {
    let finding = |line: usize, severity: Level| Finding {
        file: "web/shop/a.ts".into(),
        line: line as u64,
        column: 1,
        rule: Some("no-unused-vars".into()),
        severity,
        message: "'x' is never used".into(),
        ..Finding::default()
    };
    let errors = (0..errors).map(|line| finding(line + 1, Level::Error));
    errors.chain((0..warnings).map(|line| finding(line + 1, Level::Warning))).collect()
}

/// One project of each: clean, with errors, with a warning, that can't lint, and not linted.
pub(super) fn linted() -> Screen {
    let mut screen = shop(&["orders", "billing", "shop", GONE, "docs"]);
    screen.press("j j j r k k k");
    screen.controller.pretend_linted("orders", found(0, 0));
    screen.controller.pretend_linted("billing", found(2, 1));
    screen.controller.pretend_linted("shop", found(0, 1));
    screen
}

/// Hands the screen what its lint run does up to the end of the project linting.
pub(super) async fn land(screen: &mut Screen) {
    loop {
        let event = tokio::time::timeout(Duration::from_secs(30), screen.events.recv()).await.unwrap().unwrap();
        let ended = matches!(&event, Event::Exited { tag: Tag::Lint { .. }, .. });
        screen.controller.handle(event);
        if ended {
            return;
        }
    }
}

/// Why a project can't lint has its folder in it, another on every machine and in every run.
fn told(frame: String) -> String {
    regex::Regex::new("can't lint - .*").unwrap().replace_all(&frame, "can't lint - why").into_owned()
}

/// A frame's slabs' rows, from the one `name` is on.
fn slab(frame: &str, name: &str) -> [String; 4] {
    let lines: Vec<&str> = frame.lines().collect();
    let row = lines.iter().position(|line| line.contains('╱') && line.contains(name)).unwrap_or_else(|| {
        panic!("{name} on the wall: {frame}");
    });
    let named: Vec<char> = lines[row].chars().collect();
    let text: String = named.iter().collect();
    let at = text[..text.find(name).unwrap()].chars().count() - 2;
    let cut = |row: usize, from: usize| lines[row].chars().skip(from).take(SHUT.chars().count()).collect();
    [cut(row - 1, at + 1), cut(row, at), cut(row + 1, at - 1), cut(row + 2, at - 2)]
}

fn pages(frame: &str) -> bool {
    frame.contains("more in the list")
}

#[tokio::test]
async fn the_projects_stand_as_a_wall_of_slabs_each_as_its_last_result_has_it() {
    let mut screen = linted();
    let (plain, frame, narrow) = both(&mut screen);
    assert!(!plain.contains("LOCKED") && !plain.contains("ORDERS"), "{plain}");
    for said in ["構文検査 · LINT", "CLEAN", "2 ERRORS", "1 WARNING", "LOCKED", "NOT LINTED"] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    for row in ["✓ orders", "✗ billing", "⚠ shop", "! portal", "· docs", "2 errors"] {
        assert!(frame.contains(row) && narrow.contains(row), "every row stays - {row}: {frame}");
    }
    let [top, name, state, bottom] = slab(&frame, "ORDERS");
    assert_eq!([top, bottom], [SHUT; 2], "clean, shut: {frame}");
    assert_eq!([name, state], ["╱ ORDERS       ╱", "╱ CLEAN        ╱"]);
    assert_eq!(slab(&frame, "BILLING")[0], OPEN, "open with its errors: {frame}");
    assert_eq!(slab(&frame, "SHOP ")[0], SHUT, "a warning is no error: {frame}");
    assert!(slab(&frame, "PORTAL")[0].contains("══"), "bolted: {frame}");
    assert!(slab(&frame, "DOCS")[0].contains("╌╌"), "nothing known: {frame}");
    let small = screen.render(SMALL.0, SMALL.1);
    assert!(small.contains("LOCKED") && small.contains("· docs"), "the wall and every row: {small}");
    insta::assert_snapshot!("nerv_lint", told(frame));
    insta::assert_snapshot!("nerv_lint_80", told(narrow));
    insta::assert_snapshot!("nerv_lint_80x24", told(small));
    insta::assert_snapshot!("nerv_lint_120", told(screen.render(MIDDLE.0, MIDDLE.1)));
    insta::assert_snapshot!("nerv_lint_170", told(screen.render(WIDE.0, WIDE.1)));
}

#[tokio::test]
async fn while_a_run_lints_the_slabs_wait_open_and_shut_one_after_another() {
    let mut screen = shop(&["orders", "billing", "shop"]);
    nerv(&mut screen, true);
    screen.frame();
    screen.press("R");
    let begun = screen.frame();
    assert!(slab(&begun, "ORDERS")[2].contains("LINTING") && slab(&begun, "BILLING")[2].contains("WAITING"), "{begun}");
    assert!(slab(&begun, "SHOP ")[2].contains("WAITING"), "{begun}");
    assert!(["ORDERS", "BILLING", "SHOP "].iter().all(|name| slab(&begun, name)[0] == OPEN), "all open: {begun}");
    land(&mut screen).await;
    let first = screen.frame();
    assert_eq!([&slab(&first, "ORDERS")[0], &slab(&first, "BILLING")[0]], [SHUT, OPEN], "{first}");
    assert!(slab(&first, "BILLING")[2].contains("LINTING"), "its turn: {first}");
    land(&mut screen).await;
    land(&mut screen).await;
    let done = screen.frame();
    assert_eq!(done.matches(SHUT).count(), 6, "all shut: {done}");
}

#[tokio::test]
async fn one_that_isnt_in_the_run_stays_as_it_was() {
    let mut screen = shop(&["orders", "billing", "shop"]);
    nerv(&mut screen, true);
    screen.controller.pretend_linted("billing", found(2, 0));
    screen.press("r");
    let frame = screen.frame();
    assert!(slab(&frame, "ORDERS")[2].contains("LINTING"), "{frame}");
    assert!(slab(&frame, "BILLING")[2].contains("2 ERRORS") && slab(&frame, "SHOP ")[2].contains("NOT"), "{frame}");
}

#[tokio::test]
async fn a_command_that_fails_without_findings_stands_open() {
    let mut screen = shop_with(json!({}), &["orders", "billing", "shop"], Some("orders"));
    nerv(&mut screen, true);
    screen.press("r");
    land(&mut screen).await;
    let frame = screen.frame();
    assert_eq!(slab(&frame, "ORDERS")[0], OPEN, "{frame}");
    assert!(slab(&frame, "ORDERS")[2].contains("FAILED"), "{frame}");
}

#[tokio::test]
async fn a_slab_shuts_smoothly_as_its_result_lands_and_at_once_with_reduced_motion() {
    for reduced in [false, true] {
        let mut screen = shop_with(json!({ "reducedMotion": reduced }), &["orders", "billing", "shop"], None);
        nerv(&mut screen, true);
        screen.controller.pretend_linted("orders", found(2, 0));
        screen.frame();
        screen.ui.motion.enabled = true;
        screen.ui.now += SETTLED;
        assert_eq!(slab(&screen.frame(), "ORDERS")[0], OPEN);
        assert!(!lint::moving(&screen.ui), "it just stands");
        screen.controller.pretend_linted("orders", found(0, 0));
        let edge = |screen: &mut Screen| slab(&screen.frame(), "ORDERS")[0].matches(' ').count();
        let landed = edge(&mut screen);
        assert_eq!(lint::moving(&screen.ui), !reduced);
        assert_eq!(magi::animating(&screen.ui, &screen.controller), !reduced);
        screen.ui.now += Duration::from_millis(225);
        let halfway = edge(&mut screen);
        screen.ui.now += SETTLED;
        assert_eq!(edge(&mut screen), 0, "shut");
        if reduced {
            assert_eq!((landed, halfway), (0, 0));
        } else {
            assert!(landed > halfway && halfway > 0, "{landed} then {halfway}");
        }
        assert!(!lint::moving(&screen.ui));
    }
}

#[tokio::test]
async fn one_or_two_projects_have_plates_instead_of_a_wall() {
    let mut screen = shop(&["orders", GONE]);
    screen.press("j r k");
    screen.controller.pretend_linted("orders", found(2, 0));
    let (plain, frame, narrow) = both(&mut screen);
    assert!(!plain.contains('╔'), "{plain}");
    for said in ["ORDERS   不合格 · 2 ERRORS", "PORTAL   施錠 · LOCKED"] {
        assert!(frame.contains(&shown(said)) && narrow.contains(&shown(said)), "{said}: {frame}");
    }
    assert!(!frame.contains(SHUT) && frame.matches('╔').count() == 2, "{frame}");
    insta::assert_snapshot!("nerv_lint_plates", told(frame));
    insta::assert_snapshot!("nerv_lint_plates_80", told(narrow));
}

#[tokio::test]
async fn a_long_name_on_a_plate_is_cut_before_how_it_stands() {
    let mut screen = shop(&["orders", "orders-back-office-administration"]);
    nerv(&mut screen, true);
    screen.controller.pretend_linted("orders-back-office-administration", found(12, 0));
    let narrow = screen.render(80, 32);
    assert!(narrow.contains("ORDERS-BACK") && narrow.contains("12 ERRORS ║"), "{narrow}");
}

/// Thirty projects, the last with errors.
fn many() -> Screen {
    let names: Vec<String> = (1..=30).map(|at| format!("part-{at:02}")).collect();
    let mut screen = shop(&names.iter().map(String::as_str).collect::<Vec<_>>());
    for name in &names {
        screen.controller.pretend_linted(name, found(if name == "part-30" { 3 } else { 0 }, 0));
    }
    screen
}

#[tokio::test]
async fn with_many_projects_the_wall_shows_the_picked_one_s_page() {
    let mut screen = many();
    nerv(&mut screen, true);
    let first = screen.frame();
    assert!(first.contains("PART-01") && !first.contains("PART-30") && pages(&first), "{first}");
    assert!(first.lines().filter(|line| line.contains("✓ part-")).count() >= 5, "the list keeps its room: {first}");
    screen.press("G");
    let last = screen.frame();
    assert!(last.contains("PART-30") && last.contains("3 ERRORS") && !last.contains("PART-01"), "{last}");
    screen.press("/ p a r t - 0 Enter");
    let passing = screen.render(WIDE.0, WIDE.1);
    assert!(passing.contains("PART-09") && !passing.contains("PART-10") && !pages(&passing), "{passing}");
    screen.press("Esc g");
    insta::assert_snapshot!("nerv_lint_many_170", told(screen.render(WIDE.0, WIDE.1)));
}

#[tokio::test]
async fn a_click_on_a_slab_picks_its_project() {
    let mut screen = linted();
    nerv(&mut screen, true);
    screen.frame();
    let wall = |screen: &Screen, at: usize| screen.ui.hits.iter().filter(|hit| hit.target == Target::Item(at)).count();
    assert!(wall(&screen, 1) > 1, "its row and its slab");
    screen.click(Target::Item(1));
    let Some(Overlay::Lint(view)) = &screen.ui.overlay else { panic!("the lint view") };
    assert_eq!(view.picks[0], 1);
}

#[tokio::test]
async fn the_wall_is_only_over_the_projects_and_goes_when_there_is_no_room() {
    let mut screen = linted();
    nerv(&mut screen, true);
    assert!(!screen.render(SIZE.0, 20).contains("LOCKED"), "no room");
    screen.press("Enter");
    assert!(!screen.frame().contains("LOCKED"), "a project's findings");
    screen.press("Esc Tab");
    assert!(!screen.frame().contains("LOCKED"), "the rules");
}

#[tokio::test]
async fn it_speaks_english_alone_when_asked_and_reads_without_colours() {
    let mut plates = shop(&["orders", "billing"]);
    plates.controller.pretend_linted("orders", found(2, 0));
    for mut screen in [plates, linted()] {
        nerv(&mut screen, true);
        screen.ui.magi.labels = Some(Labels { english: true });
        let frame = screen.frame();
        assert!(frame.contains("2 ERRORS") && frame.contains("NOT LINTED"), "{frame}");
        assert!(!frame.contains(['構', '不', '未', '施']), "{frame}");
        screen.ui.theme = Theme::no_color();
        assert_eq!(frame.matches('╱').count(), screen.frame().matches('╱').count(), "the same shapes");
    }
}
