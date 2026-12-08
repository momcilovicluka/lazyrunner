//! A new worktree's steps (#36) on real repos in temp folders - a new branch, a local one, a remote one tracked, one
//! from another branch, a pull request's (with `gh` stood in for); the changes carried over as a patch, binary ones
//! too; only ignored files the globs name copied; installs run there, a failed one keeping the worktree; a failed
//! `git worktree add` leaving nothing behind - and `git worktree remove`, `--force` and a locked worktree.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use super::checks::Status;
use super::child::Spec;
use super::tools;
use super::worktree_steps::*;
use crate::testing::{TempDir, write};

/// The tests' gitignore: env files (but the sample), local settings, packages, build output and logs.
const IGNORED: &str = ".env*\n!.env.sample\n*.local.json\n*.local.ts\nnode_modules/\nbin/\nobj/\n*.log\n";
const ATTRIBUTES: &str = "*.txt text eol=crlf\n*.bin binary\n";
const LOGO: [u8; 6] = [0, 1, 2, 255, 0, 10];

fn git_in(dir: &Path, args: &[&str]) -> Option<String> {
    let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
    all.extend_from_slice(args);
    tools::git(dir, &all)
}

/// A repo with one commit on `main`: a text file, a binary one, its gitignore and attributes. None without git.
fn repo(at: &Path) -> Option<PathBuf> {
    std::fs::create_dir_all(at).unwrap();
    git_in(at, &["init", "-q", "-b", "main"])?;
    write(at.join("a.txt"), "one\n");
    write(at.join(".gitignore"), IGNORED);
    write(at.join(".gitattributes"), ATTRIBUTES);
    std::fs::write(at.join("logo.bin"), LOGO).unwrap();
    git_in(at, &["add", "-A"])?;
    git_in(at, &["commit", "-q", "-m", "one"])?;
    Some(at.to_path_buf())
}

fn no_gh(_: &Path, _: u32) -> Result<String, String> {
    Err("gh isn't called in the tests".into())
}

fn plan(source: &Path, folder: PathBuf, wanted: Wanted) -> Plan {
    Plan {
        source: source.to_path_buf(),
        folder,
        wanted,
        bring: false,
        files: Vec::new(),
        installs: Vec::new(),
        pull_branch: no_gh,
    }
}

fn typed(branch: &str) -> Wanted {
    Wanted::Typed(branch.into())
}

/// Runs `plan`, its rows as they ended.
fn made(plan: &Plan) -> Creation {
    let creation = Mutex::new(Creation::new(1, plan));
    run(plan, &|news| creation.lock().unwrap().apply(news, Instant::now()));
    creation.into_inner().unwrap()
}

fn head(dir: &Path) -> Option<String> {
    tools::git(dir, &["rev-parse", "--abbrev-ref", "HEAD"])
}

fn statuses(creation: &Creation) -> Vec<Status> {
    creation.rows.iter().map(|row| row.status).collect()
}

fn has_branch(dir: &Path, branch: &str) -> bool {
    tools::git(dir, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")]).is_some()
}

#[test]
fn a_new_branch_a_local_one_a_remote_one_and_one_from_another_each_get_a_worktree() {
    let temp = TempDir::new("worktree-add");
    let Some(origin) = repo(&temp.join("origin")) else { return };
    git_in(&origin, &["branch", "remote-only"]).unwrap();
    git_in(temp.path(), &["clone", "-q", &origin.display().to_string(), "shop"]).unwrap();
    let shop = temp.join("shop");
    git_in(&shop, &["branch", "existing"]).unwrap();

    let new = made(&plan(&shop, temp.join("shop-feature"), typed("feature")));
    assert!(new.made(), "{:?}", new.rows);
    assert_eq!(new.rows[0].detail, "feature · new, from HEAD");
    assert_eq!(head(&temp.join("shop-feature")).as_deref(), Some("feature"));

    let local = made(&plan(&shop, temp.join("shop-existing"), typed("existing")));
    assert_eq!((local.made(), local.rows[0].detail.as_str()), (true, "existing"));
    assert_eq!(head(&temp.join("shop-existing")).as_deref(), Some("existing"));

    let remote = made(&plan(&shop, temp.join("shop-remote"), typed("origin/remote-only")));
    assert_eq!(remote.rows[0].detail, "remote-only · tracks origin/remote-only", "{:?}", remote.rows);
    let upstream = tools::git(&temp.join("shop-remote"), &["rev-parse", "--abbrev-ref", "@{u}"]);
    assert_eq!(upstream.as_deref(), Some("origin/remote-only"), "a local branch that tracks it");
    assert_eq!(checkout_of(&shop, "remote-only"), Checkout::Existing("remote-only".into()), "it's local now");

    let from = Wanted::From { name: "existing-2".into(), start: "existing".into() };
    let second = made(&plan(&shop, temp.join("shop-existing-2"), from));
    assert_eq!(second.rows[0].detail, "existing-2 · new, from existing");
    assert_eq!(head(&temp.join("shop-existing-2")).as_deref(), Some("existing-2"));
    let listed = super::worktrees::list(&shop).unwrap();
    assert_eq!(listed.len(), 5, "{listed:?}");
}

#[test]
fn a_failed_add_leaves_nothing_behind_and_a_folder_with_files_in_it_is_refused() {
    let temp = TempDir::new("worktree-add-fails");
    let Some(shop) = repo(&temp.join("shop")) else { return };

    let twice = made(&plan(&shop, temp.join("shop-main"), typed("main")));
    assert_eq!(statuses(&twice), [Status::Fail, Status::Skip], "{:?}", twice.rows);
    assert!(twice.rows[0].detail.contains("main"), "git's reason: {}", twice.rows[0].detail);
    assert_eq!(twice.ended, Some(false));
    assert!(!temp.join("shop-main").exists(), "no folder left");

    let from = Wanted::From { name: "made-then".into(), start: "no-such-branch".into() };
    let bad_start = made(&plan(&shop, temp.join("shop-made"), from));
    assert!(!bad_start.made() && !temp.join("shop-made").exists());
    assert!(!has_branch(&shop, "made-then"), "no branch left");

    write(temp.join("shop-full/kept.txt"), "mine");
    let full = made(&plan(&shop, temp.join("shop-full"), typed("other")));
    assert!(full.rows[0].detail.contains("isn't empty"), "{:?}", full.rows);
    assert!(temp.join("shop-full/kept.txt").exists() && !has_branch(&shop, "other"));
    assert_eq!(super::worktrees::list(&shop).unwrap().len(), 1);
}

#[test]
fn the_local_changes_come_along_as_changes_binary_ones_too() {
    let temp = TempDir::new("worktree-patch");
    let Some(shop) = repo(&temp.join("shop")) else { return };
    write(shop.join("a.txt"), "one\ntwo\n");
    std::fs::write(shop.join("logo.bin"), [9u8, 0, 255, 7]).unwrap();
    git_in(&shop, &["add", "logo.bin"]).unwrap();
    write(shop.join("untracked.txt"), "not carried");

    let folder = temp.join("shop-carry");
    let carried = made(&Plan { bring: true, ..plan(&shop, folder.clone(), typed("carry")) });
    assert!(carried.made(), "{:?}", carried.rows);
    assert_eq!(carried.rows[1].what, "local changes");
    assert_eq!(carried.rows[1].detail, "2 files - changed here too");
    let text = std::fs::read_to_string(folder.join("a.txt")).unwrap().replace("\r\n", "\n");
    assert_eq!(text, "one\ntwo\n");
    assert_eq!(std::fs::read(folder.join("logo.bin")).unwrap(), [9, 0, 255, 7], "binary-safe");
    let status = tools::git(&folder, &["status", "--porcelain"]).unwrap();
    assert!(status.contains(" M a.txt") && status.contains(" M logo.bin"), "changes, not commits: {status}");
    assert!(!folder.join("untracked.txt").exists(), "only tracked files' changes");
    assert!(tools::git(&shop, &["status", "--porcelain"]).unwrap().contains("M  logo.bin"), "the source keeps its own");

    git_in(&folder, &["reset", "-q", "--hard"]).unwrap();
    let nothing = made(&Plan { bring: true, ..plan(&folder, temp.join("shop-nothing"), typed("nothing")) });
    assert_eq!(nothing.rows[1].detail, "nothing changed there");
}

#[test]
fn only_ignored_files_the_globs_name_are_copied_none_from_packages_or_build_output() {
    let temp = TempDir::new("worktree-files");
    let Some(shop) = repo(&temp.join("shop")) else { return };
    for (file, text) in [
        (".env", "ROOT=1"),
        ("web/.env.local", "WEB=1"),
        ("api/appsettings.Development.local.json", "{}"),
        ("web/src/environments/environment.local.ts", "export const x = 1;"),
        ("node_modules/pkg/.env", "no"),
        ("api/bin/Debug/.env", "no"),
        ("debug.log", "no glob names it"),
        (".env.sample", "not ignored"),
    ] {
        write(shop.join(file), text);
    }
    let folder = temp.join("shop-files");
    let files = DEFAULT_FILES.map(str::to_string).to_vec();
    let copied = made(&Plan { files, ..plan(&shop, folder.clone(), typed("files")) });
    assert!(copied.made(), "{:?}", copied.rows);
    assert!(copied.rows[1].detail.starts_with("4 copied: "), "{}", copied.rows[1].detail);
    for file in [".env", "web/.env.local", "api/appsettings.Development.local.json"] {
        assert!(folder.join(file).is_file(), "{file}");
    }
    assert!(folder.join("web/src/environments/environment.local.ts").is_file());
    for file in ["node_modules/pkg/.env", "api/bin/Debug/.env", "debug.log", ".env.sample"] {
        assert!(!folder.join(file).exists(), "{file}");
    }
    let none = made(&plan(&shop, temp.join("shop-none"), typed("none")));
    assert_eq!(none.rows[1].detail, "none of worktreeFiles' globs names an ignored file");
}

#[test]
fn a_glob_without_a_folder_names_a_file_anywhere_and_packages_are_skipped() {
    let listed = ".env\0web/.env.local\0web/NODE_MODULES/x/.env\0obj/.env\0src/environment.local.ts\0";
    let globs = vec![".env*".to_string(), "src/*.ts".to_string()];
    assert_eq!(ignored_matches(listed, &globs), [".env", "web/.env.local", "src/environment.local.ts"]);
    assert!(ignored_matches(listed, &[]).is_empty());
}

#[test]
fn installs_run_in_the_new_worktree_and_a_failed_one_stops_the_rest_but_keeps_it() {
    let temp = TempDir::new("worktree-installs");
    let Some(shop) = repo(&temp.join("shop")) else { return };
    let folder = temp.join("shop-installs");
    let git = |args: &[&str]| Spec {
        program: "git".into(),
        args: args.iter().map(Into::into).collect(),
        dir: folder.clone(),
        env: Vec::new(),
    };
    let installs = vec![
        Install::Run { what: "in the worktree".into(), spec: git(&["rev-parse", "--show-toplevel"]) },
        Install::There { what: "uv sync · pricing".into(), why: "run it there".into() },
        Install::Run { what: "broken".into(), spec: git(&["no-such-command"]) },
        Install::Run { what: "never".into(), spec: git(&["--version"]) },
    ];
    let ran = made(&Plan { installs, ..plan(&shop, folder.clone(), typed("installs")) });
    let names: Vec<&str> = ran.rows.iter().map(|row| row.what.as_str()).collect();
    assert_eq!(names, ["git worktree add", "ignored files", "in the worktree", "uv sync · pricing", "broken", "never"]);
    let expected = [Status::Ok, Status::Ok, Status::Ok, Status::Warn, Status::Fail, Status::Skip];
    assert_eq!(statuses(&ran), expected, "{:?}", ran.rows);
    assert!(ran.rows[4].detail.contains("no-such-command"), "git's reason: {}", ran.rows[4].detail);
    assert!(ran.failed() && !ran.made() && ran.ended == Some(true), "the worktree stays");
    assert!(folder.join("a.txt").is_file());
}

fn gh_names_pr_head(_: &Path, number: u32) -> Result<String, String> {
    if number == 7 { Ok("pr-head".into()) } else { Err(format!("no pull request #{number}")) }
}

#[test]
fn a_pull_request_s_branch_is_fetched_and_tracked_and_gh_s_refusal_leaves_nothing() {
    let temp = TempDir::new("worktree-pull");
    let Some(origin) = repo(&temp.join("origin")) else { return };
    git_in(temp.path(), &["clone", "-q", &origin.display().to_string(), "shop"]).unwrap();
    let shop = temp.join("shop");
    git_in(&origin, &["checkout", "-q", "-b", "pr-head"]).unwrap();
    write(origin.join("pr.txt"), "the pull request's");
    git_in(&origin, &["add", "-A"]).unwrap();
    git_in(&origin, &["commit", "-q", "-m", "pr"]).unwrap();

    let folder = temp.join("shop-pr-7");
    let pulled = made(&Plan { pull_branch: gh_names_pr_head, ..plan(&shop, folder.clone(), Wanted::Pull(7)) });
    assert_eq!(pulled.rows[0].detail, "#7: pr-head · tracks origin/pr-head", "{:?}", pulled.rows);
    assert!(folder.join("pr.txt").is_file(), "fetched first");

    let refused = made(&Plan { pull_branch: gh_names_pr_head, ..plan(&shop, temp.join("shop-pr-8"), Wanted::Pull(8)) });
    assert_eq!((refused.rows[0].status, refused.rows[0].detail.as_str()), (Status::Fail, "no pull request #8"));
    assert!(!temp.join("shop-pr-8").exists());
    assert_eq!(head_ref(r#"{"headRefName":"fix/login"}"#).as_deref(), Some("fix/login"));
    assert_eq!((head_ref(r#"{"headRefName":""}"#), head_ref("not json")), (None, None));
}

#[test]
fn removing_takes_ignored_build_output_along_needs_force_for_changes_and_leaves_a_locked_one() {
    let temp = TempDir::new("worktree-remove");
    let Some(shop) = repo(&temp.join("shop")) else { return };
    let add = |name: &str| {
        let folder = temp.join(name);
        git_in(&shop, &["worktree", "add", "-q", "-b", name, &folder.display().to_string()]).unwrap();
        folder
    };

    let built = add("built");
    for file in ["bin/Debug/app.dll", "obj/project.assets.json", "node_modules/pkg/index.js", ".env"] {
        write(built.join(file), "ignored");
    }
    assert_eq!(remove(&shop, &built, false), Ok(()), "ignored files don't make it unclean");
    assert!(!built.exists(), "its ignored build output and packages are gone with it");

    let changed = add("changed");
    write(changed.join("a.txt"), "changed");
    let refusal = remove(&shop, &changed, false).unwrap_err();
    assert!(needs_force(&refusal) && changed.exists(), "{refusal}");
    assert_eq!(remove(&shop, &changed, true), Ok(()));
    assert!(!changed.exists());

    let untracked = add("untracked");
    write(untracked.join("new.txt"), "mine");
    assert!(remove(&shop, &untracked, false).is_err_and(|why| needs_force(&why)));

    let locked = add("locked");
    git_in(&shop, &["worktree", "lock", &locked.display().to_string()]).unwrap();
    let refusal = remove(&shop, &locked, false).unwrap_err();
    assert!(!needs_force(&refusal) && locked.exists(), "locked: no --force offered - {refusal}");
}

#[test]
fn the_rows_follow_the_news_and_a_failure_skips_what_s_left() {
    let installs = vec![Install::Run {
        what: "npm ci · Shop".into(),
        spec: Spec { program: "npm".into(), args: Vec::new(), dir: PathBuf::new(), env: Vec::new() },
    }];
    let plan = Plan { bring: true, installs, ..plan(Path::new("/work/shop"), "/work/shop-x".into(), typed("x")) };
    let mut creation = Creation::new(4, &plan);
    let names: Vec<&str> = creation.rows.iter().map(|row| row.what.as_str()).collect();
    assert_eq!(names, ["git worktree add", "local changes", "ignored files", "npm ci · Shop"]);
    let start = Instant::now();
    creation.apply(News::Started(0), start);
    assert_eq!((creation.rows[0].status, creation.rows[0].started), (Status::Running, Some(start)));
    creation.apply(News::Done(0, "x · new, from HEAD".into()), start + std::time::Duration::from_secs(2));
    assert_eq!(creation.rows[0].took, Some(std::time::Duration::from_secs(2)));
    creation.apply(News::Started(1), start);
    creation.apply(News::Failed(1, "patch does not apply".into()), start);
    creation.apply(News::Ended { made: true }, start);
    assert_eq!(statuses(&creation), [Status::Ok, Status::Fail, Status::Skip, Status::Skip]);
    assert!(creation.failed() && !creation.made());
}
