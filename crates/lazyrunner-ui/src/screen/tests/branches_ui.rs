//! The worktree list's Branches tab (`Alt+w` `Tab`, #36): a row each with where it's checked out, its bar against the
//! default branch, its upstream, its pull request and its checks; `Tab` back and forth; `Enter` refused on a branch
//! another worktree has (offering that worktree), on changes here and - asked first - where an agent works, and
//! otherwise asking before `git switch`; `n` the new worktree's form on the branch, `o` its pull request, `y` its name,
//! `/` filtering; `get_view branches`; without `gh`, a line says so; and the motion - none with reduced motion.

use std::path::PathBuf;
use std::time::Duration;

use lazyrunner_core::run::Event;
use lazyrunner_core::run::branches::{Branch, Listing, Switch, Upstream};
use lazyrunner_core::run::instances;
use lazyrunner_core::run::pulls::{Checks, Pull, Pulls};
use lazyrunner_core::run::worktrees::{Details, News, Worktree};
use serde_json::json;

use super::super::branches::{self, Tab};
use super::super::migrations::SavePointYes;
use super::super::{Overlay, worktrees as list};
use super::{Screen, agent, copied, last_opened, screen};

const WIDE: (u16, u16) = (170, 24);
const HERE: &str = "/work/sample";
const FIX: &str = "/work/sample-fix";
const DAY: u64 = 86_400;
/// The current branch's row, as the plain icons draw it.
const MAIN: &str = "⎇ main ";
const PR_URL: &str = "https://example.com/sample/pull/123";

fn worktree(path: &str, branch: &str) -> Worktree {
    Worktree { path: path.into(), head: "1a2b3c4d".into(), branch: Some(branch.into()), ..Worktree::default() }
}

fn branch(name: &str, days: u64, base: (usize, usize), subject: &str) -> Branch {
    Branch {
        name: name.into(),
        reference: format!("refs/heads/{name}"),
        committed: Some(instances::now_secs() - days * DAY),
        subject: subject.into(),
        base: Some(base),
        ..Branch::default()
    }
}

fn upstream(name: &str, ahead: usize, behind: usize) -> Option<Upstream> {
    Some(Upstream { name: name.into(), ahead, behind, gone: false })
}

/// The repo's branches: main here, fix/login checked out in sample-fix, feature/cart nowhere, and origin's release
/// without a local one.
fn listing() -> Listing {
    let main = Branch { upstream: upstream("origin/main", 0, 0), ..branch("main", 2, (0, 0), "Merge the cart work") };
    let fix =
        Branch { upstream: upstream("origin/fix/login", 2, 1), ..branch("fix/login", 1, (3, 12), "Fix the login") };
    let cart = branch("feature/cart", 4, (14, 0), "Add the cart page with a very long subject that runs out of room");
    let release = Branch {
        remote: Some("origin".into()),
        reference: "refs/remotes/origin/release".into(),
        ..branch("release", 9, (0, 5), "Cut the release")
    };
    Listing {
        branches: vec![cart, main, release, fix],
        base: Some("origin/main".into()),
        remote: Some("origin".into()),
    }
}

fn pulls() -> Pulls {
    let pull = |number, head: &str, checks, (draft, approved)| Pull {
        number,
        title: format!("{head} work"),
        head: head.into(),
        state: "OPEN".into(),
        draft,
        approved,
        checks,
        url: if number == 123 { PR_URL.into() } else { String::new() },
    };
    Pulls::Read(vec![
        pull(123, "fix/login", Checks::Passing, (false, true)),
        pull(130, "feature/cart", Checks::Pending, (true, false)),
    ])
}

fn tell(screen: &mut Screen, news: News) {
    let generation = screen.controller.worktrees.generation;
    screen.controller.handle(Event::Worktrees { generation, news });
}

fn listed(screen: &mut Screen, listing: Option<Listing>) {
    let generation = screen.controller.branches.generation;
    screen.controller.handle(Event::Branches { generation, listing });
}

fn pulled(screen: &mut Screen, pulls: Pulls) {
    let generation = screen.controller.branches.pulls_generation;
    screen.controller.handle(Event::Pulls { generation, pulls });
}

/// `Alt+w` then `Tab`, with the worktrees, the branches and the pull requests read; `dirty` files changed here.
fn opened_with(label: &str, dirty: usize, pulls: Pulls) -> Screen {
    opened_in(screen(label, json!({})), dirty, pulls)
}

fn opened_in(mut screen: Screen, dirty: usize, pulls: Pulls) -> Screen {
    screen.press("Alt+w");
    let worktrees = vec![worktree(HERE, "main"), worktree(FIX, "fix/login")];
    tell(&mut screen, News::Listed { worktrees: Some(worktrees), free: None });
    let details = Details { dirty: Some(dirty), ..Details::default() };
    tell(&mut screen, News::Details { path: HERE.into(), details });
    tell(&mut screen, News::Done);
    listed(&mut screen, Some(listing()));
    screen.press("Tab");
    pulled(&mut screen, pulls);
    screen
}

fn opened(label: &str) -> Screen {
    opened_with(label, 0, pulls())
}

fn tab(screen: &Screen) -> Option<Tab> {
    match &screen.ui.overlay {
        Some(Overlay::Worktrees { tab, .. }) => Some(*tab),
        _ => None,
    }
}

fn asked(screen: &Screen) -> Option<SavePointYes> {
    match &screen.ui.overlay {
        Some(Overlay::Confirm(confirm)) => confirm.save_point.clone(),
        _ => None,
    }
}

fn row<'a>(frame: &'a str, name: &str) -> &'a str {
    frame.lines().find(|line| line.contains(name)).unwrap_or_default()
}

#[tokio::test]
async fn the_rows_show_where_each_is_checked_out_its_bar_upstream_and_pull_request() {
    let mut screen = opened("branches-rows");
    let frame = screen.render(WIDE.0, WIDE.1);
    for said in ["4 branches", "ahead of and behind origin/main", "2 open pull requests", "Worktrees · Branches"] {
        assert!(frame.contains(said), "{said}: {frame}");
    }
    let fix = row(&frame, "fix/login");
    assert!(fix.contains("sample-fix") && fix.contains("↑2 ↓1") && fix.contains("#123 ✓ ●"), "{fix}");
    assert!(fix.contains("12 ") && fix.contains("▮▮▮│▮▮▮ ") && fix.contains(" 3"), "behind 12, ahead 3: {fix}");
    let main = row(&frame, MAIN);
    assert!(main.contains("main") && main.contains("here") && main.contains(" = "), "{main}");
    assert!(row(&frame, "origin/release").contains("remote"), "{frame}");
    assert!(row(&frame, "feature/cart").contains("#130"), "{frame}");
    let lines: Vec<&str> = frame.lines().collect();
    let at = |name: &str| lines.iter().position(|line| line.contains(name)).unwrap_or(usize::MAX);
    assert!(at(MAIN) < at("fix/login") && at("fix/login") < at("feature/cart"), "here first, newest next");
    assert!(at("feature/cart") < at("origin/release"), "{frame}");
    assert!(!frame.contains("pull requests: "), "gh read them: no note");
    insta::assert_snapshot!("branches", frame);
}

#[tokio::test]
async fn tab_goes_back_and_forth_and_asks_gh_once_per_open() {
    let mut screen = opened("branches-tab");
    assert_eq!(tab(&screen), Some(Tab::Branches));
    let asked = screen.controller.branches.pulls_generation;
    assert_eq!(asked, 1, "the tab asked for the pull requests");
    screen.press("Tab");
    assert_eq!(tab(&screen), Some(Tab::Worktrees));
    assert!(screen.render(WIDE.0, WIDE.1).contains("Tab branches"), "the worktrees' footer says how");
    pulled(&mut screen, pulls());
    screen.press("Tab");
    assert_eq!(screen.controller.branches.pulls_generation, asked, "once per open");
    screen.press("Esc Alt+w Tab");
    assert_eq!(screen.controller.branches.pulls_generation, asked + 1, "opened again: asked again");
}

#[tokio::test]
async fn without_gh_the_tab_says_why_once_and_the_rest_shows() {
    let mut screen = opened_with("branches-no-gh", 0, Pulls::Missing);
    let frame = screen.render(WIDE.0, WIDE.1);
    assert_eq!(frame.matches("pull requests: gh not found").count(), 1, "{frame}");
    assert!(row(&frame, "fix/login").contains("↑2 ↓1") && !frame.contains("#123"), "{frame}");
    pulled(&mut screen, Pulls::SignedOut);
    assert!(screen.render(WIDE.0, WIDE.1).contains("pull requests: not signed in"));
    insta::assert_snapshot!("branches_no_gh", frame);
}

#[tokio::test]
async fn enter_on_a_branch_another_worktree_has_offers_that_worktree() {
    let mut screen = opened("branches-elsewhere");
    screen.press("j Enter");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("checked out in") && frame.contains("Enter there instead"), "{frame}");
    assert_eq!(asked(&screen), Some(SavePointYes::GoToWorktree(PathBuf::from(FIX))));
    screen.press("y");
    assert_eq!(screen.ui.switch_root, Some(PathBuf::from(FIX)), "y switches lazyrunner to that worktree");
    assert!(screen.ui.overlay.is_none() && screen.ui.behind.is_none(), "it closes for the switch");
}

#[tokio::test]
async fn enter_with_changes_here_says_to_commit_or_stash_first() {
    let mut screen = opened_with("branches-dirty", 2, pulls());
    screen.press("j j Enter");
    assert_eq!(tab(&screen), Some(Tab::Branches), "nothing asked");
    let said = screen.last_log();
    assert!(said.contains("2 changed files - commit or stash first") && said.contains("never stashes"), "{said}");
}

#[tokio::test]
async fn enter_asks_before_switching_naming_the_command_and_y_switches() {
    let mut screen = opened("branches-switch");
    screen.press("Enter");
    assert_eq!(tab(&screen), Some(Tab::Branches), "the current one: nothing to switch to");
    screen.press("j j Enter");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(
        frame.contains("Switch this worktree to feature/cart?") && frame.contains("git switch feature/cart"),
        "{frame}"
    );
    assert!(frame.contains("Nothing runs, so nothing restarts."), "{frame}");
    let cart = Switch { branch: "feature/cart".into(), remote: None };
    assert_eq!(asked(&screen), Some(SavePointYes::SwitchBranch(cart)));
    insta::assert_snapshot!("branches_switch_asked", frame);
    screen.press("y");
    assert_eq!(screen.controller.switching_branch.as_deref(), Some("feature/cart"));
    assert!(screen.last_log().contains("Switching this worktree to feature/cart"), "{}", screen.last_log());

    let mut remote = opened("branches-switch-remote");
    remote.press("k Enter");
    let release = Switch { branch: "release".into(), remote: Some("origin".into()) };
    assert!(remote.render(WIDE.0, WIDE.1).contains("git switch --track origin/release"));
    assert_eq!(asked(&remote), Some(SavePointYes::SwitchBranch(release)));
}

#[tokio::test]
async fn a_switch_where_an_agent_works_asks_first_and_y_asks_as_always() {
    let mut screen = opened("branches-guard");
    screen.controller.agent_called("codex · sample", "run_tests");
    screen.press("j j Enter");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(
        frame.contains("An agent (codex) is working here") && frame.contains("Switching to feature/cart"),
        "{frame}"
    );
    screen.press("y");
    assert!(screen.render(WIDE.0, WIDE.1).contains("Switch this worktree to feature/cart?"), "then as always");
}

#[tokio::test]
async fn n_o_and_y_act_on_the_picked_branch() {
    let mut screen = opened("branches-actions");
    screen.press("j o");
    assert_eq!(last_opened().as_deref(), Some(PR_URL));
    screen.press("y");
    assert_eq!(copied().last().map(String::as_str), Some("fix/login"));
    screen.press("j o");
    assert!(screen.last_log().contains("feature/cart has no open pull request"), "{}", screen.last_log());
    screen.press("n");
    assert_eq!(tab(&screen), Some(Tab::Worktrees), "the form is on the worktrees");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("feature/cart") && frame.contains("sample-feature-cart"), "{frame}");
}

#[tokio::test]
async fn slash_filters_the_branches() {
    let mut screen = opened("branches-filter");
    screen.press("/ c a r t Enter");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("feature/cart") && !frame.contains("fix/login"), "{frame}");
    screen.press("Esc");
    assert!(screen.render(WIDE.0, WIDE.1).contains("fix/login"), "Esc clears it");
}

#[tokio::test]
async fn get_view_branches_gives_each_row_with_its_pull_request() {
    let mut screen = opened("branches-agent");
    let answer = agent(&mut screen, "branches", json!({}), None);
    let rows = answer["result"]["branches"].as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 4, "{answer}");
    assert_eq!((rows[0]["name"].as_str(), rows[0]["checked_out"].as_str()), (Some("main"), Some("here")));
    let fix = &rows[1];
    assert_eq!(
        (fix["checked_out"].as_str(), fix["ahead"].as_u64(), fix["behind"].as_u64()),
        (Some("sample-fix"), Some(3), Some(12))
    );
    assert_eq!(fix["upstream"], json!({"name": "origin/fix/login", "ahead": 2, "behind": 1, "gone": false}));
    assert_eq!(fix["pull"]["number"], 123);
    assert_eq!((fix["pull"]["checks"].as_str(), fix["pull"]["url"].as_str()), (Some("passing"), Some(PR_URL)));
    assert_eq!((rows[3]["name"].as_str(), rows[3]["remote"].as_str()), (Some("origin/release"), Some("origin")));
    assert_eq!(answer["result"]["base"], "origin/main");
    assert!(answer["result"]["hint"].as_str().is_some_and(|hint| hint.contains("press_keys")), "{answer}");
}

#[tokio::test]
async fn the_rows_cascade_in_and_a_switch_rises_and_flashes_the_chip_but_not_with_reduced_motion() {
    let mut screen = opened("branches-motion");
    screen.press("Tab");
    screen.ui.motion.enabled = true;
    screen.press("Tab");
    assert!(branches::animating(&screen.ui, &screen.controller), "the rows come in");
    let first = screen.render(WIDE.0, WIDE.1);
    assert!(!first.contains("origin/release"), "not in yet: {first}");
    screen.ui.now += Duration::from_millis(400);
    pulled(&mut screen, Pulls::Read(Vec::new()));
    let settled = screen.render(WIDE.0, WIDE.1);
    assert!(settled.contains("origin/release") && settled.contains("▮▮▮│▮▮▮"), "{settled}");
    assert!(!branches::animating(&screen.ui, &screen.controller), "all in, nothing pending");

    screen.controller.branch = "feature/cart".into();
    screen.controller.branch_switched = Some(("main".into(), "feature/cart".into()));
    branches::tick(&mut screen.ui, &mut screen.controller);
    assert!(branches::chip_lit(&screen.ui) && list::animating(&screen.ui, &screen.controller));
    let rising = screen.render(WIDE.0, WIDE.1);
    let at = |frame: &str, name: &str| frame.lines().position(|line| line.contains(name)).unwrap_or(usize::MAX);
    assert!(at(&rising, "feature/cart") > at(&rising, MAIN), "on its way up: {rising}");
    screen.ui.now += Duration::from_millis(400);
    let risen = screen.render(WIDE.0, WIDE.1);
    assert!(at(&risen, "feature/cart") < at(&risen, MAIN), "at the top: {risen}");
    assert!(!branches::chip_lit(&screen.ui));

    let mut still = opened_in(super::screen("branches-motion-reduced", json!({ "reducedMotion": true })), 0, pulls());
    still.ui.motion.enabled = true;
    still.press("Tab Tab");
    let frame = still.render(WIDE.0, WIDE.1);
    assert!(frame.contains("origin/release"), "every row at once: {frame}");
    still.controller.branch_switched = Some(("main".into(), "fix/login".into()));
    branches::tick(&mut still.ui, &mut still.controller);
    assert!(!branches::chip_lit(&still.ui) && !branches::animating(&still.ui, &still.controller));
}
