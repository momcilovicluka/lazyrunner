//! The worktrees (`Alt+w`, #36): each row with its branch, changed files, ahead/behind, age, size and `here`, the bar
//! picking with `j` `k`, `Enter` asking the loop to switch (nothing on `here`, a log line on a folder that's gone), the
//! `/` filter, `y` copying the path, `get_view worktrees`, and the switch's motion - none with reduced motion. A
//! worktree another lazyrunner runs shows its apps' dots, and `Enter` there says where that one runs; one on a newer
//! version puts "restart to update" in the panel. A headless one's row says so and names the agents that called it
//! lately; `Enter` there takes it over, or says to open lazyrunner there while apps run here.

use std::path::PathBuf;
use std::time::Duration;

use lazyrunner_core::changelog::VERSION;
use lazyrunner_core::run::app::Status;
use lazyrunner_core::run::instances::{self, AgentCall};
use lazyrunner_core::testing::{headless_lazyrunner, older_process, other_lazyrunner};

use lazyrunner_core::run::Event;
use lazyrunner_core::run::worktrees::{Details, News, Size, Worktree};
use serde_json::json;

use super::super::Overlay;
use super::super::actions::{self, Run};
use super::super::keymap;
use super::super::worktrees as list;
use super::{Screen, agent, copied, screen};

const WIDE: (u16, u16) = (150, 24);
const GB: u64 = 1024 * 1024 * 1024;
const HERE: &str = "/work/sample";
const FIX: &str = "/work/sample-fix";
const OLD: &str = "/work/sample-old";

fn worktree(path: &str, branch: Option<&str>) -> Worktree {
    Worktree {
        path: path.into(),
        head: "1a2b3c4d5e6f7a8b".into(),
        branch: branch.map(str::to_string),
        ..Worktree::default()
    }
}

fn tell(screen: &mut Screen, news: News) {
    let generation = screen.controller.worktrees.generation;
    screen.controller.handle(Event::Worktrees { generation, news });
}

/// `Alt+w` with three worktrees read: this one, a fix branch ahead of its upstream with changes, one whose folder is
/// gone.
fn opened(label: &str) -> Screen {
    let mut screen = screen(label, json!({}));
    screen.press("Alt+w");
    let gone = Worktree { prunable: true, branch: None, ..worktree(OLD, None) };
    let worktrees = vec![worktree(HERE, Some("main")), worktree(FIX, Some("fix/login")), gone];
    tell(&mut screen, News::Listed { worktrees: Some(worktrees), free: Some(120 * GB) });
    let read = [
        (HERE, Details { dirty: Some(0), ahead_behind: Some((0, 0)), commit_age: Some(2 * 3600) }),
        (FIX, Details { dirty: Some(3), ahead_behind: Some((2, 1)), commit_age: Some(4 * 86_400) }),
    ];
    for (path, details) in read {
        tell(&mut screen, News::Details { path: path.into(), details });
    }
    tell(&mut screen, News::Size { path: HERE.into(), size: Size { bytes: 3 * GB, complete: true } });
    tell(&mut screen, News::Size { path: FIX.into(), size: Size { bytes: 12 * GB, complete: false } });
    tell(&mut screen, News::Done);
    screen
}

fn picked(screen: &Screen) -> Option<usize> {
    match &screen.ui.overlay {
        Some(Overlay::Worktrees { index, .. }) => Some(*index),
        _ => None,
    }
}

#[tokio::test]
async fn the_rows_show_each_worktree_s_branch_changes_and_which_one_runs_here() {
    let mut screen = opened("worktrees-rows");
    let frame = screen.render(WIDE.0, WIDE.1);
    for said in ["3 worktrees", "120 GB free", "sample-fix", "fix/login", "●3", "↑2 ↓1", "4d", "≥12 GB", "here"]
    {
        assert!(frame.contains(said), "{said}: {frame}");
    }
    assert!(frame.contains("(detached)") && frame.contains("(folder gone)"), "{frame}");
    let here_row = frame.lines().find(|line| line.contains(" here ")).unwrap_or_default();
    assert!(here_row.contains("sample ") && here_row.contains("main"), "here is the running one: {here_row}");
    assert!(runs(&screen).contains(&Run::Worktrees) && keymap::IDS.contains(&"worktrees"));
    insta::assert_snapshot!("worktrees", frame);
}

fn runs(screen: &Screen) -> Vec<Run> {
    actions::defaults(&screen.ui, &screen.controller).into_iter().map(|action| action.run).collect()
}

#[tokio::test]
async fn j_and_k_pick_and_enter_on_here_does_nothing() {
    let mut screen = opened("worktrees-pick");
    assert_eq!(picked(&screen), Some(0));
    screen.press("Enter");
    assert!(screen.ui.switch_root.is_none() && picked(&screen) == Some(0), "here: nothing to switch to");
    screen.press("j j");
    assert_eq!(picked(&screen), Some(2));
    screen.press("k");
    assert_eq!(picked(&screen), Some(1));
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none());
}

#[tokio::test]
async fn enter_elsewhere_asks_the_loop_to_switch_and_a_gone_folder_says_so() {
    let mut screen = opened("worktrees-switch");
    screen.press("j j Enter");
    assert!(screen.ui.switch_root.is_none() && screen.last_log().contains("folder is gone"), "{}", screen.last_log());
    screen.press("k Enter");
    assert_eq!(screen.ui.switch_root, Some(PathBuf::from(FIX)));
    assert!(screen.ui.overlay.is_none(), "it closes for the switch");
}

#[tokio::test]
async fn a_worktree_another_lazyrunner_runs_shows_its_apps_and_enter_there_says_where_it_runs() {
    let mut screen = opened("worktrees-instance");
    let state_dir = screen.controller.paths().state_dir.clone();
    let apps = [("orders", "up", 47201), ("shop", "starting", 47301), ("billing", "stopped", 47202)];
    let there = other_lazyrunner(&state_dir, (FIX, "sample", VERSION), &apps);
    screen.controller.read_instances(Duration::ZERO);
    let frame = screen.render(WIDE.0, WIDE.1);
    let row = frame.lines().find(|line| line.contains("sample-fix")).unwrap_or_default();
    assert!(row.contains("lazyrunner ●●○"), "{row}");
    assert!(!frame.contains("restart to update"), "the same version: {frame}");
    screen.press("j Enter");
    assert!(screen.ui.switch_root.is_none(), "it doesn't take that worktree over");
    let said = screen.last_log();
    assert!(said.contains("a lazyrunner of its own") && said.contains(&format!("PID {}", there.pid)), "{said}");
    insta::assert_snapshot!("worktrees_instance", frame);
}

#[tokio::test]
async fn a_headless_lazyrunners_worktree_says_so_names_its_agents_and_enter_takes_it_over() {
    let mut screen = opened("worktrees-headless");
    let state_dir = screen.controller.paths().state_dir.clone();
    let channel = headless_lazyrunner(&state_dir, FIX, older_process());
    let now = instances::now_secs();
    let calls =
        [("claude-code · sample-fix · reviewer", now - 30, "build"), ("cursor · sample-fix", now - 3600, "logs")];
    let mut calls = calls.map(|(identity, at, op)| AgentCall {
        identity: identity.into(),
        at,
        op: op.into(),
        ..AgentCall::default()
    });
    calls[0].doing = Some("testing 41/120".into());
    calls[0].progress = Some((41, 120));
    instances::set_agents(&state_dir, older_process(), calls.to_vec()).unwrap();
    screen.controller.read_instances(Duration::ZERO);
    let frame = screen.render(WIDE.0, WIDE.1);
    let row = frame.lines().find(|line| line.contains("sample-fix")).unwrap_or_default();
    assert!(row.contains("headless ") && row.contains("▸ claude-code · reviewer: testin"), "{row}");
    assert!(!row.contains("cursor"), "an hour ago isn't lately: {row}");
    screen.controller.states[0].status = Status::Running;
    screen.press("j Enter");
    assert!(screen.ui.take_over.is_none(), "apps run here: not in place");
    assert!(screen.last_log().contains("open lazyrunner in /work/sample-fix to take it over"), "{}", screen.last_log());
    screen.controller.states[0].status = Status::Stopped;
    screen.press("Enter");
    assert_eq!(screen.ui.take_over, Some((PathBuf::from(FIX), channel)), "nothing runs here: taken over in place");
    assert!(screen.ui.overlay.is_none());
    insta::assert_snapshot!("worktrees_headless", frame);
}

#[tokio::test]
async fn another_lazyrunner_on_a_newer_version_says_restart_to_update() {
    let mut screen = screen("worktrees-newer", json!({}));
    let state_dir = screen.controller.paths().state_dir.clone();
    other_lazyrunner(&state_dir, (FIX, "sample", "999.0.0"), &[]);
    screen.controller.read_instances(Duration::ZERO);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("v999.0.0 · restart to update"), "{frame}");
}

#[tokio::test]
async fn the_filter_narrows_the_rows_and_y_copies_the_picked_path() {
    let mut screen = opened("worktrees-filter");
    screen.press("/ f i x");
    assert!(super::super::keys::prompt(&screen.ui), "its keys are text while it's typed");
    screen.press("Enter");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("/ fix") && frame.contains("sample-fix"), "{frame}");
    assert!(!frame.contains("sample-old") && !frame.contains(" here "), "{frame}");
    screen.press("y");
    assert_eq!(copied().last().map(String::as_str), Some(FIX));
    screen.press("Esc");
    assert!(picked(&screen).is_some(), "Esc drops the filter first");
    screen.press("Alt+w");
    assert!(screen.ui.overlay.is_none(), "Alt+w closes it");
}

#[tokio::test]
async fn an_agent_reads_the_worktrees_with_here_marked() {
    let mut screen = opened("worktrees-agent");
    let answer = agent(&mut screen, "worktrees", json!({}), None);
    let rows = answer["result"]["worktrees"].as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 3, "{answer}");
    assert_eq!((rows[0]["here"].clone(), rows[1]["ahead"].clone()), (json!(true), json!(2)));
    assert_eq!((rows[1]["changed_files"].clone(), rows[1]["size_complete"].clone()), (json!(3), json!(false)));
    assert_eq!(answer["result"]["free_bytes"], json!(120 * GB));
}

#[tokio::test]
async fn a_switch_wipes_the_columns_in_and_flashes_the_rule_but_not_with_reduced_motion() {
    let mut screen = opened("worktrees-motion");
    screen.press("Esc");
    screen.controller.root = PathBuf::from(FIX);
    screen.ui.motion.enabled = true;
    list::switched(&mut screen.ui, &screen.controller);
    assert!(list::animating(&screen.ui, &screen.controller), "drawn every frame while it moves");
    let frame = screen.render(WIDE.0, WIDE.1);
    let rule = frame.lines().find(|line| line.starts_with("───")).unwrap_or_default();
    assert!(rule.contains("⑂ sample-fix"), "the rule names it: {frame}");
    assert!(!frame.lines().next().unwrap_or_default().contains("Orders"), "the columns wipe in from nothing: {frame}");
    screen.ui.now += std::time::Duration::from_secs(2);
    assert!(!list::animating(&screen.ui, &screen.controller), "once");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.lines().next().unwrap_or_default().contains("Orders"), "the columns are back: {frame}");

    let mut still = super::screen("worktrees-still", json!({ "reducedMotion": true }));
    still.ui.motion.enabled = true;
    still.render(WIDE.0, WIDE.1);
    list::switched(&mut still.ui, &still.controller);
    assert!(!list::animating(&still.ui, &still.controller), "reduced motion: no wipe, no flash");
}

#[tokio::test]
async fn del_or_a_switch_where_an_agent_works_asks_first_and_y_does_it_anyway() {
    let mut screen = opened("worktrees-guard");
    let state_dir = screen.controller.paths().state_dir.clone();
    headless_lazyrunner(&state_dir, FIX, older_process());
    let call = AgentCall {
        identity: "claude-code · sample-fix · reviewer".into(),
        at: instances::now_secs() - 30,
        op: "build".into(),
        ..AgentCall::default()
    };
    instances::set_agents(&state_dir, older_process(), vec![call]).unwrap();
    screen.controller.read_instances(Duration::ZERO);
    screen.press("j Delete");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("An agent (claude-code · reviewer) is working here - y to do it anyway."), "{frame}");
    screen.press("y");
    assert!(screen.render(WIDE.0, WIDE.1).contains("Remove the worktree sample-fix?"), "then as always");
    screen.press("n Esc");

    let mut here = opened("worktrees-guard-here");
    here.controller.agent_called("codex · sample", "run_tests");
    here.press("j Enter");
    assert!(here.ui.switch_root.is_none(), "an agent works here: asked first");
    assert!(here.render(WIDE.0, WIDE.1).contains("An agent (codex) is working here"));
    here.press("y");
    assert_eq!(here.ui.switch_root, Some(PathBuf::from(FIX)), "y switches anyway");
}
