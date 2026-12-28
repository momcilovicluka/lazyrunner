//! A new worktree from the list (`n`, #36): the form with its branch, folder and changes toggle, `Tab` completing a
//! branch, a branch another worktree has offered two ways (`g`, `b`), the steps as checklist rows (a failure keeping
//! the worktree, `Esc` closing; all done, the switch), the disk floor (amber, and refused), and `Del`'s y/n box - the
//! `--force` one only after git refused.

use std::path::PathBuf;
use std::time::Duration;

use lazyrunner_core::run::Event;
use lazyrunner_core::run::checks::Status;
use lazyrunner_core::run::worktree_steps;
use lazyrunner_core::run::worktrees::{Branches, Details, News, Worktree};
use serde_json::json;

use super::super::Overlay;
use super::super::migrations::{Risk, SavePointYes};
use super::super::theme::C;
use super::super::worktree_new::{self as new, Field};
use super::{Screen, screen};

const WIDE: (u16, u16) = (150, 30);
const GB: u64 = 1024 * 1024 * 1024;
const HERE: &str = "/work/sample";
const FIX: &str = "/work/sample-fix";
const REFUSED: &str = "fatal: '/work/sample-fix' contains modified or untracked files, use --force to delete it";

fn worktree(path: &str, branch: &str) -> Worktree {
    Worktree { path: path.into(), head: "1a2b3c4d".into(), branch: Some(branch.into()), ..Worktree::default() }
}

fn tell(screen: &mut Screen, news: News) {
    let generation = screen.controller.worktrees.generation;
    screen.controller.handle(Event::Worktrees { generation, news });
}

/// `Alt+w` on two worktrees - this one with 3 changed files, a fix branch - `free` on the volume, the branches read.
fn listed(label: &str, free: u64) -> Screen {
    let mut screen = screen(label, json!({}));
    screen.press("Alt+w");
    let worktrees = vec![worktree(HERE, "main"), worktree(FIX, "fix/login")];
    tell(&mut screen, News::Listed { worktrees: Some(worktrees), free: Some(free) });
    let branches = Branches {
        local: vec!["main".into(), "fix/login".into(), "feature/cart".into()],
        remote: vec!["origin/main".into(), "origin/feature/search".into()],
    };
    tell(&mut screen, News::Branches(Some(branches)));
    let details = |dirty| Details { dirty: Some(dirty), ahead_behind: Some((0, 0)), commit_age: Some(3600) };
    tell(&mut screen, News::Details { path: HERE.into(), details: details(3) });
    tell(&mut screen, News::Details { path: FIX.into(), details: details(0) });
    tell(&mut screen, News::Done);
    screen
}

fn form(screen: &Screen) -> Option<&new::Form> {
    match &screen.ui.overlay {
        Some(Overlay::Worktrees { form, .. }) => form.as_deref(),
        _ => None,
    }
}

fn typed(screen: &mut Screen, text: &str) {
    for c in text.chars() {
        screen.press(&c.to_string());
    }
}

#[tokio::test]
async fn n_opens_the_form_its_folder_follows_the_branch_and_its_changes_toggle_is_on_with_changes() {
    let mut screen = listed("worktree-form", 120 * GB);
    screen.press("n");
    assert!(super::super::keys::prompt(&screen.ui), "its keys are text");
    typed(&mut screen, "fix/new");
    let filled = form_of(&screen);
    assert_eq!((filled.branch.as_str(), filled.folder.as_str()), ("fix/new", "/work/sample-fix-new"));
    let frame = screen.render(WIDE.0, WIDE.1);
    for said in ["new worktree", "branch", "/work/sample-fix-new", "[x] bring my local changes · 3 modified files"] {
        assert!(frame.contains(said), "{said}: {frame}");
    }
    assert!(frame.contains("Enter makes it"), "its keys in the footer: {frame}");
    insta::assert_snapshot!("worktree_form", frame);

    screen.press("Down Down Space");
    assert_eq!((form_of(&screen).field, form_of(&screen).bring), (Field::Bring, Some(false)));
    screen.press("Up");
    typed(&mut screen, "-x");
    assert_eq!(form_of(&screen).folder, "/work/sample-fix-new-x", "typed: it no longer follows the branch");
    screen.press("Up Backspace");
    assert_eq!(form_of(&screen).folder, "/work/sample-fix-new-x");
    screen.press("Esc");
    assert!(form(&screen).is_none() && matches!(screen.ui.overlay, Some(Overlay::Worktrees { .. })), "Esc: the list");
}

fn form_of(screen: &Screen) -> &new::Form {
    form(screen).expect("the form is open")
}

#[tokio::test]
async fn tab_completes_from_local_then_remote_branches_round_and_round() {
    let mut screen = listed("worktree-tab", 120 * GB);
    screen.press("n");
    typed(&mut screen, "f");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("Tab: fix/login · feature/cart"), "{frame}");
    screen.press("Tab");
    assert_eq!(form_of(&screen).branch, "fix/login");
    screen.press("Tab Tab");
    assert_eq!(form_of(&screen).branch, "fix/login", "round again (fix/login, feature/cart)");
    screen.press("Esc n");
    typed(&mut screen, "origin/f");
    screen.press("Tab");
    assert_eq!(form_of(&screen).branch, "origin/feature/search");
    assert_eq!(form_of(&screen).folder, "/work/sample-origin-feature-search");
    let mut pull = listed("worktree-pull-hint", 120 * GB);
    pull.press("n");
    typed(&mut pull, "#12");
    let frame = pull.render(WIDE.0, WIDE.1);
    assert!(frame.contains("pull request #12") && frame.contains("/work/sample-pr-12"), "{frame}");
}

#[tokio::test]
async fn a_branch_another_worktree_has_is_marked_and_offered_g_to_go_there_or_b_for_a_branch_of_its_own() {
    let mut screen = listed("worktree-same", 120 * GB);
    screen.press("n");
    typed(&mut screen, "fix/login");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("fix/login is checked out in sample-fix"), "the form says: {frame}");
    let row = frame.lines().find(|line| line.contains("sample-fix ")).unwrap_or_default();
    assert!(row.contains("◂ checked out in sample-fix"), "its row says: {row}");
    screen.press("Enter");
    let offer = form_of(&screen).offer.clone().expect("the offer");
    assert_eq!((offer.branch.as_str(), offer.free.as_str()), ("fix/login", "fix/login-2"));
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("go to that worktree") && frame.contains("new branch fix/login-2 from it"), "{frame}");
    insta::assert_snapshot!("worktree_same_branch", frame);

    screen.press("g");
    assert_eq!(screen.ui.switch_root, Some(PathBuf::from(FIX)), "g: the switch, as Enter on its row");

    let mut second = listed("worktree-same-b", 120 * GB);
    second.press("n");
    typed(&mut second, "fix/login");
    second.press("Enter b");
    let form = form_of(&second);
    assert_eq!((form.branch.as_str(), form.folder.as_str()), ("fix/login-2", "/work/sample-fix-login-2"));
    assert!(form.creating.is_some() && second.controller.new_worktree.is_some(), "b: it's being made");
}

/// The form filled in with a new branch and `Enter`: the steps start (the thread's own news isn't read here).
fn creating(label: &str) -> (Screen, u64) {
    let mut screen = listed(label, 120 * GB);
    screen.press("n");
    typed(&mut screen, "feature/new");
    screen.press("Enter");
    let job = form_of(&screen).creating.expect("it's being made");
    (screen, job)
}

fn news(screen: &mut Screen, job: u64, news: worktree_steps::News) {
    screen.controller.handle(Event::NewWorktree { job, news });
}

#[tokio::test]
async fn the_steps_run_as_checklist_rows_and_a_failure_keeps_the_worktree_and_esc_closes() {
    let (mut screen, job) = creating("worktree-steps");
    let names: Vec<String> =
        screen.controller.new_worktree.as_ref().unwrap().rows.iter().map(|row| row.what.clone()).collect();
    assert_eq!(&names[..3], ["git worktree add", "local changes", "ignored files"], "{names:?}");
    assert!(
        names.iter().any(|name| name.starts_with("dotnet restore"))
            && names.iter().any(|name| name.starts_with("npm ci"))
    );
    use worktree_steps::News::*;
    news(&mut screen, job, Started(0));
    news(&mut screen, job, Done(0, "feature/new · new, from HEAD".into()));
    news(&mut screen, job, Started(1));
    news(&mut screen, job, Done(1, "3 files - changed here too".into()));
    news(&mut screen, job, Started(2));
    let now = screen.ui.now;
    for (at, row) in screen.controller.new_worktree.as_mut().unwrap().rows.iter_mut().enumerate() {
        row.started = row.started.map(|_| now - Duration::from_millis(1500 - at as u64 * 500));
        row.took = row.took.map(|_| Duration::from_millis(400));
    }
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("NEW WORKTREE") && frame.contains("feature/new · new, from HEAD"), "{frame}");
    assert!(frame.contains("0.4 s") && frame.contains("0.5 s"), "the times, running too: {frame}");
    insta::assert_snapshot!("worktree_steps_midway", frame);

    news(&mut screen, job, Failed(2, "a.env: Access is denied.".into()));
    news(&mut screen, job, Ended { made: true });
    let rows = &screen.controller.new_worktree.as_ref().unwrap().rows;
    assert_eq!((rows[2].status, rows[3].status), (Status::Fail, Status::Skip), "the rest is stopped");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("a.env: Access is denied.") && frame.contains("the worktree stays in"), "{frame}");
    assert!(screen.controller.log.iter().any(|entry| entry.text.contains("the worktree stays in")));
    super::super::worktree_new::tick(&mut screen.ui, &mut screen.controller);
    assert!(screen.ui.switch_root.is_none(), "no switch after a failure");
    screen.press("Esc");
    assert!(form(&screen).is_none(), "Esc closes it");
}

#[tokio::test]
async fn once_every_step_is_done_lazyrunner_switches_to_it() {
    let (mut screen, job) = creating("worktree-made");
    let count = screen.controller.new_worktree.as_ref().unwrap().rows.len();
    for at in 0..count {
        news(&mut screen, job, worktree_steps::News::Started(at));
        news(&mut screen, job, worktree_steps::News::Done(at, String::new()));
    }
    news(&mut screen, job, worktree_steps::News::Ended { made: true });
    news(&mut screen, job + 1, worktree_steps::News::Failed(0, "another job's".into()));
    assert!(screen.controller.new_worktree.as_ref().unwrap().made());
    super::super::worktree_new::tick(&mut screen.ui, &mut screen.controller);
    assert_eq!(screen.ui.switch_root, Some(PathBuf::from("/work/sample-feature-new")));
    assert!(screen.ui.overlay.is_none(), "the list closes for the switch");
    screen.ui.switch_root = None;
    super::super::worktree_new::tick(&mut screen.ui, &mut screen.controller);
    assert!(screen.ui.switch_root.is_none(), "once");
}

#[tokio::test]
async fn below_the_disk_floor_the_free_space_is_amber_and_a_new_worktree_is_refused() {
    let mut screen = listed("worktree-floor", 9 * GB);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("9.0 GB free on this volume - below diskFloorGb (15 GB)"), "{frame}");
    let (buffer, _) = screen.cells();
    let amber = color_of(&buffer, "below diskFloorGb");
    assert_eq!(Some(amber), screen.ui.theme.style(C::Yellow, None).fg, "amber");
    screen.press("n");
    typed(&mut screen, "feature/new");
    screen.press("Enter");
    let form = form_of(&screen);
    assert!(form.creating.is_none(), "refused");
    assert!(form.error.as_deref().is_some_and(|error| error.contains("below diskFloorGb (15 GB)")), "{:?}", form.error);

    let mut lower = listed("worktree-floor-set", 9 * GB);
    lower.controller.config["diskFloorGb"] = json!(5);
    let frame = lower.render(WIDE.0, WIDE.1);
    assert!(frame.contains("9.0 GB free on this volume") && !frame.contains("below diskFloorGb"), "{frame}");
}

/// The colour of the cell where `text` starts.
fn color_of(buffer: &ratatui::buffer::Buffer, text: &str) -> ratatui::style::Color {
    let area = buffer.area;
    for y in area.top()..area.bottom() {
        let line: String = (area.left()..area.right()).map(|x| buffer[(x, y)].symbol().to_string()).collect();
        if let Some(at) = line.find(text) {
            let x = line[..at].chars().count() as u16;
            return buffer[(x, y)].fg;
        }
    }
    panic!("{text} isn't on screen");
}

#[tokio::test]
async fn del_asks_first_and_asks_again_for_force_only_once_git_refused() {
    let mut screen = listed("worktree-remove", 120 * GB);
    screen.press("Delete");
    assert!(screen.last_log().contains("lazyrunner runs sample"), "not here: {}", screen.last_log());
    screen.press("j Delete");
    let Some(Overlay::Confirm(confirm)) = &screen.ui.overlay else { panic!("a y/n box") };
    assert_eq!(confirm.risk, Risk::Revert);
    assert_eq!(confirm.save_point, Some(SavePointYes::RemoveWorktree { path: FIX.into(), force: false }));
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("Remove the worktree sample-fix?") && frame.contains("its branch stays"), "{frame}");
    screen.press("y");
    assert_eq!(screen.controller.removing_worktree, Some(PathBuf::from(FIX)));
    super::super::worktree_new::tick(&mut screen.ui, &mut screen.controller);
    assert!(!matches!(screen.ui.overlay, Some(Overlay::Confirm(_))), "no --force before git refuses");

    let refused = Err(REFUSED.to_string());
    screen.controller.handle(Event::WorktreeRemoved { path: FIX.into(), force: false, result: refused });
    super::super::worktree_new::tick(&mut screen.ui, &mut screen.controller);
    let Some(Overlay::Confirm(confirm)) = &screen.ui.overlay else { panic!("the --force box") };
    assert_eq!(
        (confirm.risk, confirm.save_point.clone()),
        (Risk::LosesData, Some(SavePointYes::RemoveWorktree { path: FIX.into(), force: true }))
    );
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("use --force to delete it") && frame.contains("can't be brought back"), "{frame}");
    screen.press("y");
    assert!(screen.last_log().contains("(--force)"), "{}", screen.last_log());

    let other = Err("fatal: cannot remove a locked working tree".to_string());
    screen.controller.handle(Event::WorktreeRemoved { path: FIX.into(), force: false, result: other });
    super::super::worktree_new::tick(&mut screen.ui, &mut screen.controller);
    assert!(!matches!(screen.ui.overlay, Some(Overlay::Confirm(_))), "locked: said, no --force");
    assert!(screen.last_log().contains("wasn't removed"), "{}", screen.last_log());
}
