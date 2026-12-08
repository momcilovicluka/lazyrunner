//! A new worktree (#36), step by step in a thread of its own, each step said as it starts and ends: `git worktree add`
//! (a local branch checked out, a remote one (`origin/x`) tracked by a new local branch, a new one made from HEAD (or
//! from another branch: git won't check one branch out twice), a pull request's (`#123`) head branch found through
//! `gh` and fetched first); then the tracked changes of the checkout it's made from, carried over as a patch so they
//! stay changes there; the ignored files the profile's `worktreeFiles` globs name, copied; and the apps' installs. A
//! failed step stops the rest. A failed `git worktree add` leaves nothing behind (the folder, the branch it made); after
//! it the worktree stays. And `git worktree remove`: `--force` only when asked for again.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::run::checks::Status;
use crate::run::child::Spec;
use crate::run::tools;
use crate::run::watcher::glob_pattern;

/// What `worktreeFiles` is when the profile doesn't say: env files, .NET apps' and Angular apps' local settings.
pub const DEFAULT_FILES: [&str; 3] = [".env*", "**/appsettings.*.local.json", "**/environment*.local.ts"];
/// What gives a pull request's branch: the GitHub CLI.
pub const GH: &str = "gh";
/// Said when `#123` is typed and `gh` isn't on PATH.
pub const GH_NEEDED: &str =
    "#123 opens a pull request's branch through gh, the GitHub CLI - put it on PATH (cli.github.com)";
/// The row of `git worktree add`; the others come after it.
pub const ADD: usize = 0;
const ADD_STEP: &str = "git worktree add";
const CHANGES_STEP: &str = "local changes";
const FILES_STEP: &str = "ignored files";
/// Never copied from: packages and build output (the installs make their own).
const SKIPPED: [&str; 3] = ["node_modules", "bin", "obj"];
/// The remote a pull request's branch comes from.
const ORIGIN: &str = "origin";
const LOCAL_REFS: &str = "refs/heads/";
const REMOTE_REFS: &str = "refs/remotes/";
/// What `gh pr view --json` names a pull request's branch.
const PULL_HEAD: &str = "headRefName";
/// What git says when only `--force` removes a worktree.
const FORCE_HINT: &str = "--force";
/// A patch's line that starts a file.
const FILE_HEADER: &[u8] = b"diff --git ";
/// A failed command's last lines a row says, and the copied files it names.
const TAIL_LINES: usize = 3;
const NAMED_FILES: usize = 3;

/// The branch asked for: as typed (a local or remote branch, or a new name), a pull request's, or a new one made from
/// another branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    Typed(String),
    Pull(u32),
    From { name: String, start: String },
}

/// What `git worktree add` checks out: a local branch, a new local branch tracking a remote one, or a new branch (from
/// HEAD, or from `start`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checkout {
    Existing(String),
    Track { name: String, remote: String },
    New { name: String, start: Option<String> },
}

impl Checkout {
    /// The local branch the worktree is on.
    pub fn branch(&self) -> &str {
        match self {
            Self::Existing(name) | Self::Track { name, .. } | Self::New { name, .. } => name,
        }
    }

    /// `git worktree add`'s arguments, the worktree going in `folder`.
    pub fn args(&self, folder: &str) -> Vec<String> {
        let mut args = vec!["worktree".to_string(), "add".to_string()];
        match self {
            Self::Existing(name) => args.extend([folder.to_string(), name.clone()]),
            Self::Track { name, remote } => {
                args.extend(["--track".into(), "-b".into(), name.clone(), folder.to_string(), remote.clone()]);
            }
            Self::New { name, start } => {
                args.extend(["-b".into(), name.clone(), folder.to_string()]);
                args.extend(start.clone());
            }
        }
        args
    }

    fn said(&self) -> String {
        match self {
            Self::Existing(name) => name.clone(),
            Self::Track { name, remote } => format!("{name} · tracks {remote}"),
            Self::New { name, start: Some(start) } => format!("{name} · new, from {start}"),
            Self::New { name, start: None } => format!("{name} · new, from HEAD"),
        }
    }
}

/// An install the new worktree's apps need: run there, or - when it can't be run from here - one to run there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Install {
    Run { what: String, spec: Spec },
    There { what: String, why: String },
}

impl Install {
    pub fn what(&self) -> &str {
        match self {
            Self::Run { what, .. } | Self::There { what, .. } => what,
        }
    }
}

/// What finds a pull request's branch (`gh`; the tests' stand-in).
pub type PullBranch = fn(&Path, u32) -> Result<String, String>;

/// A new worktree: the checkout it's made from, its folder, its branch, whether that checkout's changes come along,
/// the globs of the ignored files copied, and the installs.
#[derive(Clone, Debug)]
pub struct Plan {
    pub source: PathBuf,
    pub folder: PathBuf,
    pub wanted: Wanted,
    pub bring: bool,
    pub files: Vec<String>,
    pub installs: Vec<Install>,
    pub pull_branch: PullBranch,
}

impl Plan {
    /// Its steps' names, in order: a row each.
    pub fn steps(&self) -> Vec<String> {
        let mut steps = vec![ADD_STEP.to_string()];
        if self.bring {
            steps.push(CHANGES_STEP.into());
        }
        steps.push(FILES_STEP.into());
        steps.extend(self.installs.iter().map(|install| install.what().to_string()));
        steps
    }
}

/// What the thread says as it goes: a step started, ended (what it did), is one to run there, or failed (why); then
/// that it's over, and whether the worktree was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    Started(usize),
    Done(usize, String),
    There(usize, String),
    Failed(usize, String),
    Ended { made: bool },
}

/// A step's row: its name, how it stands, what it did or why it failed, when it started and how long it took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub what: String,
    pub status: Status,
    pub detail: String,
    pub started: Option<Instant>,
    pub took: Option<Duration>,
}

/// A new worktree being made: its job, folder, rows, whether it's over (and the worktree made), and whether
/// lazyrunner has switched to it.
#[derive(Clone, Debug)]
pub struct Creation {
    pub job: u64,
    pub folder: PathBuf,
    pub rows: Vec<Row>,
    pub ended: Option<bool>,
    pub switched: bool,
}

impl Creation {
    pub fn new(job: u64, plan: &Plan) -> Self {
        let row =
            |what: String| Row { what, status: Status::Pending, detail: String::new(), started: None, took: None };
        let rows = plan.steps().into_iter().map(row).collect();
        Self { job, folder: plan.folder.clone(), rows, ended: None, switched: false }
    }

    /// Folds in what the thread said, at `now`; once it's over, the steps a failure stopped are skipped.
    pub fn apply(&mut self, news: News, now: Instant) {
        let took = |row: &Row| row.started.map(|started| now.saturating_duration_since(started));
        match news {
            News::Started(at) => self.set(at, |row| (row.status, row.started) = (Status::Running, Some(now))),
            News::Done(at, detail) => {
                self.set(at, |row| (row.status, row.detail, row.took) = (Status::Ok, detail, took(row)))
            }
            News::There(at, detail) => self.set(at, |row| (row.status, row.detail) = (Status::Warn, detail)),
            News::Failed(at, why) => {
                self.set(at, |row| (row.status, row.detail, row.took) = (Status::Fail, why, took(row)))
            }
            News::Ended { made } => {
                self.ended = Some(made);
                for row in self.rows.iter_mut().filter(|row| row.status == Status::Pending) {
                    row.status = Status::Skip;
                }
            }
        }
    }

    fn set(&mut self, at: usize, change: impl FnOnce(&mut Row)) {
        if let Some(row) = self.rows.get_mut(at) {
            change(row);
        }
    }

    /// Whether a step failed.
    pub fn failed(&self) -> bool {
        self.rows.iter().any(|row| row.status == Status::Fail)
    }

    /// Whether every step is done and the worktree is there: lazyrunner switches to it.
    pub fn made(&self) -> bool {
        self.ended == Some(true) && !self.failed()
    }
}

/// Makes the worktree `plan` asks for, saying each step to `say`.
pub fn run(plan: &Plan, say: &(dyn Fn(News) + Sync)) {
    say(News::Started(ADD));
    let made = match add(plan) {
        Ok(said) => {
            say(News::Done(ADD, said));
            true
        }
        Err(why) => {
            say(News::Failed(ADD, why));
            false
        }
    };
    if made {
        let _ = after_add(plan, say);
    }
    say(News::Ended { made });
}

/// The steps after `git worktree add`, in turn, up to the first that fails.
fn after_add(plan: &Plan, say: &(dyn Fn(News) + Sync)) -> Result<(), ()> {
    let mut at = ADD + 1;
    if plan.bring {
        step(at, say, || bring_changes(&plan.source, &plan.folder))?;
        at += 1;
    }
    step(at, say, || copy_files(&plan.source, &plan.folder, &plan.files))?;
    for install in &plan.installs {
        at += 1;
        match install {
            Install::Run { spec, .. } => step(at, say, || run_install(spec))?,
            Install::There { why, .. } => say(News::There(at, why.clone())),
        }
    }
    Ok(())
}

/// One step: said as it starts, then what it did or why it failed.
fn step(at: usize, say: &(dyn Fn(News) + Sync), work: impl FnOnce() -> Result<String, String>) -> Result<(), ()> {
    say(News::Started(at));
    match work() {
        Ok(said) => {
            say(News::Done(at, said));
            Ok(())
        }
        Err(why) => {
            say(News::Failed(at, why));
            Err(())
        }
    }
}

/// Why `folder` can't take a new worktree: it's there and has something in it.
pub fn folder_problem(folder: &Path) -> Option<String> {
    let mut listed = std::fs::read_dir(folder).ok()?;
    listed.next().is_some().then(|| format!("{} is there and isn't empty - type another folder", folder.display()))
}

/// `git worktree add`, what it checked out said; when it fails, the folder and the branch it made are taken away.
fn add(plan: &Plan) -> Result<String, String> {
    if let Some(problem) = folder_problem(&plan.folder) {
        return Err(problem);
    }
    let (checkout, pull) = resolve(plan)?;
    let existed = plan.folder.exists();
    let branch_ref = format!("{LOCAL_REFS}{}", checkout.branch());
    let had_branch = has_ref(&plan.source, &branch_ref);
    let args = checkout.args(&plan.folder.display().to_string());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if let Err(why) = git(&plan.source, &args) {
        if !existed && plan.folder.exists() {
            let _ = std::fs::remove_dir_all(&plan.folder);
        }
        let _ = git(&plan.source, &["worktree", "prune"]);
        if !had_branch && has_ref(&plan.source, &branch_ref) {
            let _ = git(&plan.source, &["branch", "-D", checkout.branch()]);
        }
        return Err(why);
    }
    Ok(format!("{pull}{}", checkout.said()))
}

/// What `plan`'s branch checks out, and how a pull request's was found (`#12: `).
fn resolve(plan: &Plan) -> Result<(Checkout, String), String> {
    match &plan.wanted {
        Wanted::Typed(typed) => Ok((checkout_of(&plan.source, typed.trim()), String::new())),
        Wanted::From { name, start } => {
            Ok((Checkout::New { name: name.clone(), start: Some(start.clone()) }, String::new()))
        }
        Wanted::Pull(number) => {
            let head = (plan.pull_branch)(&plan.source, *number)?;
            fetch_pull(&plan.source, *number, &head)?;
            Ok((checkout_of(&plan.source, &head), format!("#{number}: ")))
        }
    }
}

/// What a typed branch checks out in the repo `source` is in: a local branch; a remote one's local branch (made to
/// track it when there's none); `origin`'s branch of that name, tracked; else a new branch from HEAD.
pub fn checkout_of(source: &Path, typed: &str) -> Checkout {
    let local = |name: &str| has_ref(source, &format!("{LOCAL_REFS}{name}"));
    let remote = |name: &str| has_ref(source, &format!("{REMOTE_REFS}{name}"));
    if local(typed) {
        return Checkout::Existing(typed.to_string());
    }
    if remote(typed)
        && let Some((_, name)) = typed.split_once('/')
    {
        return if local(name) {
            Checkout::Existing(name.to_string())
        } else {
            Checkout::Track { name: name.to_string(), remote: typed.to_string() }
        };
    }
    let on_origin = format!("{ORIGIN}/{typed}");
    if remote(&on_origin) {
        return Checkout::Track { name: typed.to_string(), remote: on_origin };
    }
    Checkout::New { name: typed.to_string(), start: None }
}

fn has_ref(dir: &Path, reference: &str) -> bool {
    tools::git(dir, &["rev-parse", "--verify", "--quiet", reference]).is_some()
}

/// A pull request's branch fetched from `origin`; from a fork (not on `origin`), its head as a local branch.
fn fetch_pull(source: &Path, number: u32, head: &str) -> Result<(), String> {
    let fetched = git(source, &["fetch", "-q", ORIGIN, head]).is_ok();
    if fetched && has_ref(source, &format!("{REMOTE_REFS}{ORIGIN}/{head}")) {
        return Ok(());
    }
    let refspec = format!("pull/{number}/head:{LOCAL_REFS}{head}");
    git(source, &["fetch", "-q", ORIGIN, &refspec]).map(|_| ())
}

/// Whether `gh` is on PATH: `#123` needs it.
pub fn has_gh() -> bool {
    tools::find_on_path(GH).is_some()
}

/// Pull request `number`'s branch, as `gh pr view` says it in the repo `root` is in.
pub fn pull_branch(root: &Path, number: u32) -> Result<String, String> {
    let gh = tools::find_on_path(GH).ok_or_else(|| GH_NEEDED.to_string())?;
    let mut command = Command::new(gh);
    command.args(["pr", "view", &number.to_string(), "--json", PULL_HEAD]).current_dir(root).stdin(Stdio::null());
    let output = tools::own_console(&mut command).output().map_err(|error| format!("gh didn't start: {error}"))?;
    if !output.status.success() {
        return Err(tail(&output.stderr));
    }
    head_ref(&String::from_utf8_lossy(&output.stdout)).ok_or_else(|| format!("gh named no branch for #{number}"))
}

/// `gh pr view --json headRefName`'s branch.
pub fn head_ref(text: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    value[PULL_HEAD].as_str().filter(|head| !head.is_empty()).map(str::to_string)
}

/// The tracked changes of `source` (staged or not, binary files too) applied in `folder`: changes there as well.
fn bring_changes(source: &Path, folder: &Path) -> Result<String, String> {
    let args = [
        "diff",
        "--binary",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--ignore-submodules",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "HEAD",
    ];
    let patch = git_bytes(source, &args, None)?;
    if patch.is_empty() {
        return Ok("nothing changed there".into());
    }
    let files = patch.split(|byte| *byte == b'\n').filter(|line| line.starts_with(FILE_HEADER)).count();
    git_bytes(folder, &["apply", "--whitespace=nowarn", "-"], Some(&patch))?;
    Ok(format!("{files} {} - changed here too", plural(files, "file")))
}

/// The ignored files of `source` that `globs` name, copied to the same place in `folder` (one already there kept).
fn copy_files(source: &Path, folder: &Path, globs: &[String]) -> Result<String, String> {
    let excluded: Vec<String> = SKIPPED.iter().map(|name| format!(":(exclude,glob,icase)**/{name}/**")).collect();
    let mut args = vec!["ls-files", "--others", "--ignored", "--exclude-standard", "-z", "--", "."];
    args.extend(excluded.iter().map(String::as_str));
    let listed = git(source, &args)?;
    let found = ignored_matches(&listed, globs);
    for relative in &found {
        let (from, to) = (source.join(relative), folder.join(relative));
        if to.exists() {
            continue;
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|error| format!("{relative}: {error}"))?;
        }
        std::fs::copy(&from, &to).map_err(|error| format!("{relative}: {error}"))?;
    }
    if found.is_empty() {
        return Ok("none of worktreeFiles' globs names an ignored file".into());
    }
    let named: Vec<&str> = found.iter().take(NAMED_FILES).map(String::as_str).collect();
    let more = found.len().saturating_sub(NAMED_FILES);
    let more = if more > 0 { format!(" +{more}") } else { String::new() };
    Ok(format!("{} copied: {}{more}", found.len(), named.join(", ")))
}

/// Of `git ls-files -z`'s files, the ones `globs` name - a glob without a folder in it names a file in any folder,
/// as in .gitignore - and none in node_modules, bin or obj.
pub fn ignored_matches(listed: &str, globs: &[String]) -> Vec<String> {
    let anywhere = |glob: &String| if glob.contains(['/', '\\']) { glob.clone() } else { format!("**/{glob}") };
    let patterns: Vec<regex::Regex> = globs.iter().map(anywhere).filter_map(|glob| glob_pattern(&glob)).collect();
    let skipped = |path: &str| path.split('/').any(|part| SKIPPED.iter().any(|name| part.eq_ignore_ascii_case(name)));
    listed
        .split('\0')
        .filter(|path| !path.is_empty() && !skipped(path))
        .filter(|path| patterns.iter().any(|pattern| pattern.is_match(path)))
        .map(str::to_string)
        .collect()
}

/// An install, run to its end.
fn run_install(spec: &Spec) -> Result<String, String> {
    let mut command = Command::new(&spec.program);
    command.args(&spec.args).current_dir(&spec.dir).stdin(Stdio::null());
    command.envs(spec.env.iter().map(|(name, value)| (name, value)));
    let program = spec.program.file_stem().map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
    let output =
        tools::own_console(&mut command).output().map_err(|error| format!("{program} didn't start: {error}"))?;
    if output.status.success() {
        return Ok(String::new());
    }
    Err(tail(&[output.stdout, output.stderr].concat()))
}

/// `git worktree remove` of the worktree in `path`; `force` (only after git refused and a second yes) removes one with
/// changes or untracked files too. git's reason when it refuses.
pub fn remove(source: &Path, path: &Path, force: bool) -> Result<(), String> {
    let path = path.display().to_string();
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push(FORCE_HINT);
    }
    args.push(&path);
    git(source, &args).map(|_| ())
}

/// Whether git refused a removal that `--force` would do (changes, untracked files) - not a locked worktree.
pub fn needs_force(refusal: &str) -> bool {
    refusal.contains(FORCE_HINT)
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    git_bytes(dir, args, None).map(|out| String::from_utf8_lossy(&out).into_owned())
}

/// `git <args>` in `dir`, `input` on its stdin: its output, or what it said on failing.
fn git_bytes(dir: &Path, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir).args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    let mut child = tools::own_console(&mut command).spawn().map_err(|error| format!("git didn't start: {error}"))?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin.write_all(input).map_err(|error| format!("git: {error}"))?;
    }
    let output = child.wait_with_output().map_err(|error| format!("git: {error}"))?;
    if output.status.success() { Ok(output.stdout) } else { Err(tail(&output.stderr)) }
}

/// The last few lines a command printed, on one line.
fn tail(output: &[u8]) -> String {
    let text = crate::output::strip_ansi(&String::from_utf8_lossy(output));
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    lines[lines.len().saturating_sub(TAIL_LINES)..].join(" · ")
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 { word.to_string() } else { format!("{word}s") }
}
