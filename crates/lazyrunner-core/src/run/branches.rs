//! The repo's branches for the worktree list's Branches tab (#36): its local ones, and those of the configured
//! upstream remote it has no local branch for, the newest commit first. Each with its last commit's time and subject,
//! how far it's ahead of and behind the default branch (the remote's `HEAD`, else `main`, else `master`) and of its own
//! upstream. One `git for-each-ref` reads them all: from git 2.41 its `%(ahead-behind:<base>)` counts too; an older git
//! counts the most recent ones with `git rev-list --left-right --count`, one by one. And `git switch`, which moves the
//! checkout lazyrunner runs to another of them - never over changes it has.

use std::path::Path;
use std::process::Command;

use crate::run::pulls::{Pull, Pulls};
use crate::run::{tools, worktrees};

/// The branches an older git counts one by one, the most recent first: the rest show no counts.
pub const MOST_COUNTED: usize = 60;
/// The first git whose `for-each-ref` has `%(ahead-behind:<base>)`.
const AHEAD_BEHIND_SINCE: (u32, u32) = (2, 41);
const HEADS: &str = "refs/heads/";
const REMOTES: &str = "refs/remotes/";
/// A remote's own pointer to its default branch: not a branch.
const HEAD: &str = "HEAD";
const ORIGIN: &str = "origin";
/// The default branch when the remote has no `HEAD`: the first of these there is.
const DEFAULTS: [&str; 2] = ["main", "master"];
/// What the fields of a `for-each-ref` line are kept apart by (`%1f`, the unit separator).
const SEPARATOR: char = '\u{1f}';
const FIELDS: usize = 6;
/// What `%(upstream:track,nobracket)` says.
const GONE: &str = "gone";
const AHEAD: &str = "ahead ";
const BEHIND: &str = "behind ";
/// What a switch over changes says.
const CHANGES_FIRST: &str = "commit or stash first";
/// What git's version line starts with.
const VERSION_PREFIX: &str = "git version ";

/// A branch's upstream: its name (`origin/fix/login`), how far the branch is ahead of and behind it, and whether it's
/// gone from the remote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Upstream {
    pub name: String,
    pub ahead: usize,
    pub behind: usize,
    pub gone: bool,
}

/// A branch: its name (a remote one's without its remote), its remote when only the remote has it, its full ref, its
/// last commit's time (Unix seconds) and subject, how far it's ahead of and behind the default branch, its upstream.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub remote: Option<String>,
    pub reference: String,
    pub committed: Option<u64>,
    pub subject: String,
    pub base: Option<(usize, usize)>,
    pub upstream: Option<Upstream>,
}

impl Branch {
    /// What it's called on its remote, for a remote-only one (`origin/feature/cart`); else its name.
    pub fn shown(&self) -> String {
        match &self.remote {
            Some(remote) => format!("{remote}/{}", self.name),
            None => self.name.clone(),
        }
    }

    /// The switch that checks it out here.
    pub fn switch(&self) -> Switch {
        Switch { branch: self.name.clone(), remote: self.remote.clone() }
    }
}

/// The branches as read, the newest commit first; the default branch they're counted against (`origin/main`), and
/// the remote whose branches come along.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub branches: Vec<Branch>,
    pub base: Option<String>,
    pub remote: Option<String>,
}

/// The branches as the tab shows them: `current` first, then the newest commit first.
pub fn ordered<'a>(listing: &'a Listing, current: &str) -> Vec<&'a Branch> {
    let mut all: Vec<&Branch> = listing.branches.iter().collect();
    all.sort_by_key(|branch| {
        (!(branch.remote.is_none() && branch.name == current), std::cmp::Reverse(branch.committed))
    });
    all
}

/// A branch to check out here: a local one, or a remote one (`--track`, making a local one).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Switch {
    pub branch: String,
    pub remote: Option<String>,
}

impl Switch {
    /// `git switch`'s arguments.
    pub fn args(&self) -> Vec<String> {
        match &self.remote {
            Some(remote) => vec!["switch".into(), "--track".into(), format!("{remote}/{}", self.branch)],
            None => vec!["switch".into(), self.branch.clone()],
        }
    }
}

/// The branches as last read, the pull requests as `gh` last said them (kept while they're read again), whether a
/// read of each is under way, and which read is the latest of each (an older one's is dropped).
#[derive(Clone, Debug, Default)]
pub struct Board {
    pub listing: Option<Listing>,
    pub reading: bool,
    pub generation: u64,
    pub pulls: Pulls,
    pub pulls_reading: bool,
    pub pulls_generation: u64,
    /// When the latest read of the pull requests started.
    pub pulls_asked: Option<std::time::Instant>,
}

impl Board {
    /// Whether the pull requests were asked for within `fresh`: an agent's look at them doesn't ask `gh` again.
    pub fn pulls_fresh(&self, fresh: std::time::Duration) -> bool {
        self.pulls_asked.is_some_and(|asked| asked.elapsed() < fresh)
    }

    /// The branches read `generation` found; an older read's are dropped.
    pub fn listed(&mut self, generation: u64, listing: Option<Listing>) {
        if generation == self.generation {
            (self.listing, self.reading) = (listing, false);
        }
    }

    /// The pull requests read `generation` found; an older read's are dropped.
    pub fn pulled(&mut self, generation: u64, pulls: Pulls) {
        if generation == self.pulls_generation {
            (self.pulls, self.pulls_reading) = (pulls, false);
        }
    }

    /// The open pull request from `branch`, if `gh` named one.
    pub fn pull(&self, branch: &Branch) -> Option<&Pull> {
        self.pulls.from(&branch.name)
    }
}

/// `git version 2.45.1.windows.1`'s major and minor.
pub fn version(text: &str) -> Option<(u32, u32)> {
    let mut parts = text.trim().strip_prefix(VERSION_PREFIX)?.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// Whether git `version` counts ahead and behind in `for-each-ref` itself.
pub fn counts_itself(version: Option<(u32, u32)>) -> bool {
    version.is_some_and(|version| version >= AHEAD_BEHIND_SINCE)
}

/// The remote the branches come from: the current branch's upstream's, else `origin`, else the first one.
pub fn upstream_remote(root: &Path) -> Option<String> {
    let current = tools::git(root, &["symbolic-ref", "--quiet", "--short", HEAD]);
    let configured = current
        .and_then(|branch| tools::git(root, &["config", "--get", &format!("branch.{branch}.remote")]))
        .filter(|remote| !remote.is_empty() && remote != ".");
    if configured.is_some() {
        return configured;
    }
    let remotes = tools::git(root, &["remote"])?;
    let remotes: Vec<&str> = remotes.lines().map(str::trim).filter(|remote| !remote.is_empty()).collect();
    remotes.iter().find(|remote| **remote == ORIGIN).or(remotes.first()).map(|remote| remote.to_string())
}

/// The default branch: as shown (`origin/main`, `main`) and its full ref.
pub fn default_branch(root: &Path, remote: Option<&str>) -> Option<(String, String)> {
    let remote_head = remote.and_then(|remote| {
        let found = tools::git(root, &["symbolic-ref", "--quiet", &format!("{REMOTES}{remote}/{HEAD}")])?;
        let shown = found.strip_prefix(REMOTES)?.to_string();
        Some((shown, found))
    });
    remote_head.or_else(|| {
        DEFAULTS
            .iter()
            .map(|name| (name.to_string(), format!("{HEADS}{name}")))
            .find(|(_, reference)| tools::git(root, &["rev-parse", "--verify", "--quiet", reference]).is_some())
    })
}

/// `for-each-ref`'s format: the ref, its commit's time, its upstream and how it tracks it, how far it is from
/// `base` (when git counts it itself), its subject - kept apart by [`SEPARATOR`].
pub fn format(base: Option<&str>) -> String {
    let counted = base.map_or_else(String::new, |base| format!("%(ahead-behind:{base})"));
    format!(
        "%(refname)%1f%(committerdate:unix)%1f%(upstream:short)%1f%(upstream:track,nobracket)%1f{counted}%1f%(subject)"
    )
}

/// `%(upstream:track,nobracket)`: `ahead 2, behind 1`, `gone`, nothing when level.
pub fn track(text: &str) -> (usize, usize, bool) {
    let (mut ahead, mut behind) = (0, 0);
    for part in text.split(',').map(str::trim) {
        if let Some(count) = part.strip_prefix(AHEAD) {
            ahead = count.parse().unwrap_or(0);
        } else if let Some(count) = part.strip_prefix(BEHIND) {
            behind = count.parse().unwrap_or(0);
        }
    }
    (ahead, behind, text.trim() == GONE)
}

/// `%(ahead-behind:<base>)`: `2 1`, ahead then behind.
fn ahead_behind(text: &str) -> Option<(usize, usize)> {
    let mut numbers = text.split_whitespace().map(str::parse::<usize>);
    match (numbers.next(), numbers.next()) {
        (Some(Ok(ahead)), Some(Ok(behind))) => Some((ahead, behind)),
        _ => None,
    }
}

/// `for-each-ref`'s lines in [`format`] as branches: the local ones, and `remote`'s that have no local one (its
/// `HEAD` left out), in git's order.
pub fn parse(text: &str, remote: Option<&str>) -> Vec<Branch> {
    let fields: Vec<Vec<&str>> = text
        .lines()
        .map(|line| line.splitn(FIELDS, SEPARATOR).collect::<Vec<_>>())
        .filter(|f| f.len() == FIELDS)
        .collect();
    let locals: Vec<&str> = fields.iter().filter_map(|field| field[0].strip_prefix(HEADS)).collect();
    let remote_prefix = remote.map(|remote| format!("{REMOTES}{remote}/"));
    fields
        .iter()
        .filter_map(|field| {
            let reference = field[0];
            let (name, remote) = match reference.strip_prefix(HEADS) {
                Some(local) => (local, None),
                None => {
                    let name = reference.strip_prefix(remote_prefix.as_deref()?)?;
                    if name == HEAD || locals.contains(&name) {
                        return None;
                    }
                    (name, remote)
                }
            };
            let upstream = Some(field[2]).filter(|upstream| !upstream.is_empty()).map(|upstream| {
                let (ahead, behind, gone) = track(field[3]);
                Upstream { name: upstream.to_string(), ahead, behind, gone }
            });
            Some(Branch {
                name: name.to_string(),
                remote: remote.map(str::to_string),
                reference: reference.to_string(),
                committed: field[1].trim().parse().ok(),
                subject: field[5].trim_end().to_string(),
                base: ahead_behind(field[4]),
                upstream,
            })
        })
        .collect()
}

/// The branches of the repo `root` is in, counted against the default branch: by `for-each-ref` itself on a git that
/// can (`counts`), else one by one for the [`MOST_COUNTED`] newest. None when git can't list them.
pub fn read_with(root: &Path, counts: bool) -> Option<Listing> {
    let remote = upstream_remote(root);
    let base = default_branch(root, remote.as_deref());
    let base_ref = base.as_ref().map(|(_, reference)| reference.as_str());
    let mut patterns = vec![HEADS.trim_end_matches('/').to_string()];
    patterns.extend(remote.as_ref().map(|remote| format!("{REMOTES}{remote}")));
    let listed = |format: String| {
        let mut args = vec!["for-each-ref".to_string(), "--sort=-committerdate".into(), format!("--format={format}")];
        args.extend(patterns.iter().cloned());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        tools::git(root, &args)
    };
    let itself = counts.then(|| base_ref.and_then(|base| listed(format(Some(base))))).flatten();
    let counted = itself.is_some();
    let text = itself.or_else(|| listed(format(None)))?;
    let mut branches = parse(&text, remote.as_deref());
    if let Some(base) = base_ref.filter(|_| !counted) {
        for branch in branches.iter_mut().take(MOST_COUNTED) {
            let range = format!("{base}...{}", branch.reference);
            let counted = tools::git(root, &["rev-list", "--left-right", "--count", &range]);
            branch.base = counted.as_deref().and_then(worktrees::counts);
        }
    }
    Some(Listing { branches, base: base.map(|(shown, _)| shown), remote })
}

/// The branches of the repo `root` is in, counted the way its git can.
pub fn read(root: &Path) -> Option<Listing> {
    let version = tools::git(root, &["--version"]).as_deref().and_then(version);
    read_with(root, counts_itself(version))
}

/// Checks `switch`'s branch out in the checkout in `root`: refused while it has changed tracked files; git's reason
/// when git refuses.
pub fn switch(root: &Path, switch: &Switch) -> Result<(), String> {
    let changed = tools::git(root, &["status", "--porcelain", "-uno"]).map_or(0, |text| text.lines().count());
    if changed > 0 {
        let files = if changed == 1 { "file" } else { "files" };
        return Err(format!("this worktree has {changed} changed {files} - {CHANGES_FIRST}"));
    }
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(switch.args())
        .output()
        .map_err(|error| format!("git didn't start: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let why = said.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or("git refused");
    Err(why.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, write};

    fn line(fields: [&str; FIELDS]) -> String {
        fields.join(&SEPARATOR.to_string())
    }

    #[test]
    fn git_s_version_says_whether_it_counts_ahead_and_behind_itself() {
        assert_eq!(version("git version 2.45.1.windows.1"), Some((2, 45)));
        assert_eq!(version("git version 2.41.0\n"), Some((2, 41)));
        assert_eq!(version("not git"), None);
        assert!(counts_itself(Some((2, 41))) && counts_itself(Some((3, 0))));
        assert!(!counts_itself(Some((2, 40))) && !counts_itself(None));
    }

    #[test]
    fn a_line_reads_into_a_branch_and_a_remote_one_only_without_a_local_one() {
        let text = [
            line([
                "refs/heads/fix/login",
                "1700000300",
                "origin/fix/login",
                "ahead 2, behind 1",
                "3 4",
                "Log in, faster",
            ]),
            line(["refs/heads/main", "1700000200", "origin/main", "", "0 0", "Merge | things"]),
            line(["refs/remotes/origin/HEAD", "1700000200", "", "", "", "x"]),
            line(["refs/remotes/origin/main", "1700000200", "", "", "", "x"]),
            line(["refs/remotes/origin/feature/cart", "1700000100", "", "", "1 9", "Cart"]),
            line(["refs/remotes/fork/other", "1700000100", "", "", "", "Other remote"]),
            line(["refs/heads/old", "1600000000", "origin/old", "gone", "", "Old one"]),
        ]
        .join("\n");
        let branches = parse(&text, Some("origin"));
        let names: Vec<String> = branches.iter().map(Branch::shown).collect();
        assert_eq!(names, ["fix/login", "main", "origin/feature/cart", "old"]);
        let fix = &branches[0];
        assert_eq!(
            (fix.base, fix.committed, fix.subject.as_str()),
            (Some((3, 4)), Some(1_700_000_300), "Log in, faster")
        );
        let upstream = fix.upstream.clone().unwrap();
        assert_eq!(
            (upstream.name.as_str(), upstream.ahead, upstream.behind, upstream.gone),
            ("origin/fix/login", 2, 1, false)
        );
        assert_eq!(branches[1].upstream.as_ref().map(|up| (up.ahead, up.behind)), Some((0, 0)), "level");
        assert_eq!(branches[2].remote.as_deref(), Some("origin"));
        assert_eq!(branches[2].switch().args(), ["switch", "--track", "origin/feature/cart"]);
        assert!(branches[3].upstream.as_ref().is_some_and(|up| up.gone) && branches[3].base.is_none());
        assert_eq!(fix.switch().args(), ["switch", "fix/login"]);
    }

    #[test]
    fn the_current_branch_comes_first_then_the_newest() {
        let branch = |name: &str, at: u64, remote: Option<&str>| Branch {
            name: name.into(),
            committed: Some(at),
            remote: remote.map(str::to_string),
            ..Branch::default()
        };
        let listing = Listing {
            branches: vec![branch("new", 30, None), branch("main", 10, Some("origin")), branch("main", 20, None)],
            ..Listing::default()
        };
        let order: Vec<String> = ordered(&listing, "main").iter().map(|branch| branch.shown()).collect();
        assert_eq!(order, ["main", "new", "origin/main"]);
    }

    /// A repo with a bare "remote", a few branches and a worktree; git's own config only.
    fn repo(temp: &TempDir) -> Option<std::path::PathBuf> {
        let (remote, root) = (temp.join("remote.git"), temp.join("shop"));
        std::fs::create_dir_all(&root).unwrap();
        let git = |dir: &Path, args: &[&str]| {
            let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
            all.extend_from_slice(args);
            tools::git(dir, &all)
        };
        git(temp.path(), &["init", "-q", "--bare", "-b", "main", &remote.display().to_string()])?;
        git(&root, &["init", "-q", "-b", "main"])?;
        write(root.join("a.txt"), "one");
        git(&root, &["add", "-A"]).unwrap();
        git(&root, &["commit", "-q", "-m", "one"]).unwrap();
        git(&root, &["remote", "add", "origin", &remote.display().to_string()]).unwrap();
        git(&root, &["push", "-q", "-u", "origin", "main"]).unwrap();
        git(&root, &["remote", "set-head", "origin", "main"]).unwrap();
        git(&root, &["switch", "-q", "-c", "feature"]).unwrap();
        for subject in ["two", "three"] {
            write(root.join("a.txt"), subject);
            git(&root, &["commit", "-q", "-am", subject]).unwrap();
        }
        git(&root, &["push", "-q", "-u", "origin", "feature"]).unwrap();
        write(root.join("a.txt"), "four");
        git(&root, &["commit", "-q", "-am", "four"]).unwrap();
        git(&root, &["switch", "-q", "-c", "only-remote", "main"]).unwrap();
        git(&root, &["push", "-q", "origin", "only-remote"]).unwrap();
        git(&root, &["switch", "-q", "main"]).unwrap();
        git(&root, &["branch", "-q", "-D", "only-remote"]).unwrap();
        Some(root)
    }

    #[test]
    fn a_real_repo_s_branches_are_counted_against_origin_s_head_either_way_git_can() {
        let temp = TempDir::new("branches-read");
        let Some(root) = repo(&temp) else { return };
        assert_eq!(upstream_remote(&root).as_deref(), Some("origin"));
        for counts in [false, true] {
            let version = tools::git(&root, &["--version"]).as_deref().and_then(version);
            if counts && !counts_itself(version) {
                continue;
            }
            let listing = read_with(&root, counts).unwrap();
            assert_eq!(listing.base.as_deref(), Some("origin/main"), "counts itself: {counts}");
            let named = |name: &str| listing.branches.iter().find(|branch| branch.name == name).unwrap();
            assert_eq!(named("feature").base, Some((3, 0)), "counts itself: {counts}");
            let upstream = named("feature").upstream.clone().unwrap();
            assert_eq!((upstream.name.as_str(), upstream.ahead, upstream.behind), ("origin/feature", 1, 0));
            assert_eq!(named("feature").subject, "four");
            let remote = named("only-remote");
            assert_eq!((remote.remote.as_deref(), remote.base), (Some("origin"), Some((0, 0))));
            assert!(!listing.branches.iter().any(|branch| branch.name == HEAD), "the remote's HEAD left out");
            assert_eq!(
                listing.branches.iter().filter(|branch| branch.name == "main").count(),
                1,
                "origin/main is main's"
            );
        }
    }

    #[test]
    fn a_switch_checks_a_branch_out_tracks_a_remote_one_and_never_goes_over_changes() {
        let temp = TempDir::new("branches-switch");
        let Some(root) = repo(&temp) else { return };
        let current = || tools::git(&root, &["symbolic-ref", "--short", HEAD]).unwrap_or_default();
        switch(&root, &Switch { branch: "feature".into(), remote: None }).unwrap();
        assert_eq!(current(), "feature");
        write(root.join("a.txt"), "changed");
        let refused = switch(&root, &Switch { branch: "main".into(), remote: None }).unwrap_err();
        assert!(refused.contains("1 changed file") && refused.contains(CHANGES_FIRST), "{refused}");
        assert_eq!(current(), "feature", "nothing stashed, nothing moved");
        tools::git(&root, &["checkout", "--", "a.txt"]).unwrap();
        switch(&root, &Switch { branch: "only-remote".into(), remote: Some("origin".into()) }).unwrap();
        assert_eq!(current(), "only-remote");
        let upstream = tools::git(&root, &["rev-parse", "--abbrev-ref", "@{u}"]).unwrap_or_default();
        assert_eq!(upstream, "origin/only-remote", "it tracks the remote's");
        let wrong = switch(&root, &Switch { branch: "no-such".into(), remote: None }).unwrap_err();
        assert!(!wrong.is_empty(), "git's reason");
    }
}
