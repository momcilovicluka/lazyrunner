//! The repo's worktrees (#36): `git worktree list --porcelain` read into rows, and of each, read in the background,
//! the tracked files it changed, how far it's ahead of and behind its upstream, how long ago its last commit was and
//! how big its folder is - a walk that stops after a budget and then says "at least" - with the free space of the
//! volume the repo is on. Paths compare as Windows compares them there: any case, either slash.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::run::tools;

/// The most changed files counted: more reads as this many.
pub const MOST_DIRTY: usize = 999;
/// A folder's size is walked for this long, over this many entries at most: past either it's "at least".
pub const BUDGET: Budget = Budget { time: Duration::from_secs(3), entries: 400_000 };

const WORKTREE: &str = "worktree";
const HEAD: &str = "HEAD";
const BRANCH: &str = "branch";
const LOCKED: &str = "locked";
const PRUNABLE: &str = "prunable";
const BARE: &str = "bare";
const HEADS: &str = "refs/heads/";
/// The folder git keeps a linked worktree's own git folder in, under the repo's.
const LINKED_PARENT: &str = "worktrees";
/// FNV-1a's start and prime: a path's stamp is the same on every run and machine.
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// A worktree as git lists it: its folder, the commit it's on, its branch (none when detached), and whether it's the
/// bare repo itself, locked, or prunable (its folder is gone).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worktree {
    pub path: PathBuf,
    pub head: String,
    pub branch: Option<String>,
    pub bare: bool,
    pub locked: bool,
    pub prunable: bool,
}

impl Worktree {
    /// Its folder's name: what the list calls it.
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map_or_else(|| self.path.display().to_string(), |name| name.to_string_lossy().into_owned())
    }
}

/// What's read of a worktree with git: the tracked files it changed (at most [`MOST_DIRTY`]), how far it's ahead of
/// and behind its upstream (none without one), and how long ago its last commit was, in seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Details {
    pub dirty: Option<usize>,
    pub ahead_behind: Option<(usize, usize)>,
    pub commit_age: Option<u64>,
}

/// A folder's size: its files' bytes, and whether the walk saw them all (else it's at least this).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub bytes: u64,
    pub complete: bool,
}

/// How long a size's walk may take, and how many entries it may look at.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub time: Duration,
    pub entries: usize,
}

/// A worktree with what's been read of it so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub worktree: Worktree,
    pub details: Option<Details>,
    pub size: Option<Size>,
}

/// The list as read: its worktrees (none when git couldn't list them), the free space on the repo's volume, whether a
/// read is under way, and which read is the latest (an older one's news is dropped).
#[derive(Clone, Debug, Default)]
pub struct Board {
    pub entries: Option<Vec<Entry>>,
    pub free: Option<u64>,
    pub reading: bool,
    pub generation: u64,
}

/// What a read in the background says as it goes: the worktrees and the free space first, then each one's details,
/// then each one's size, then that it's done.
#[derive(Debug)]
pub enum News {
    Listed { worktrees: Option<Vec<Worktree>>, free: Option<u64> },
    Details { path: PathBuf, details: Details },
    Size { path: PathBuf, size: Size },
    Done,
}

impl Board {
    /// Folds in what read `generation` says; an older read's news is dropped.
    pub fn apply(&mut self, generation: u64, news: News) {
        if generation != self.generation {
            return;
        }
        match news {
            News::Listed { worktrees, free } => {
                let entry = |worktree: Worktree| {
                    let kept = self.entry(&worktree.path);
                    let (details, size) = kept.map_or((None, None), |kept| (kept.details, kept.size));
                    Entry { worktree, details, size }
                };
                self.entries = worktrees.map(|worktrees| worktrees.into_iter().map(entry).collect());
                self.free = free;
            }
            News::Details { path, details } => {
                if let Some(entry) = self.entry_mut(&path) {
                    entry.details = Some(details);
                }
            }
            News::Size { path, size } => {
                if let Some(entry) = self.entry_mut(&path) {
                    entry.size = Some(size);
                }
            }
            News::Done => self.reading = false,
        }
    }

    /// The worktree in `path`, if it's listed.
    pub fn entry(&self, path: &Path) -> Option<&Entry> {
        self.entries.as_ref()?.iter().find(|entry| same_path(&entry.worktree.path, path))
    }

    fn entry_mut(&mut self, path: &Path) -> Option<&mut Entry> {
        self.entries.as_mut()?.iter_mut().find(|entry| same_path(&entry.worktree.path, path))
    }
}

/// `git worktree list --porcelain`'s worktrees, in its order (the main one first).
pub fn parse(text: &str) -> Vec<Worktree> {
    let mut found: Vec<Worktree> = Vec::new();
    for line in text.lines().map(str::trim_end) {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        if word == WORKTREE {
            found.push(Worktree { path: PathBuf::from(crate::profile::native(rest)), ..Worktree::default() });
            continue;
        }
        let Some(last) = found.last_mut() else { continue };
        match word {
            HEAD => last.head = rest.to_string(),
            BRANCH => last.branch = Some(rest.strip_prefix(HEADS).unwrap_or(rest).to_string()),
            LOCKED => last.locked = true,
            PRUNABLE => last.prunable = true,
            BARE => last.bare = true,
            _ => {}
        }
    }
    found
}

/// The checkouts of the repo `root` is in (the bare repo itself left out); none when git can't list them.
pub fn list(root: &Path) -> Option<Vec<Worktree>> {
    let text = tools::git(root, &["worktree", "list", "--porcelain"])?;
    Some(parse(&text).into_iter().filter(|worktree| !worktree.bare).collect())
}

/// `git rev-list --left-right --count @{u}...HEAD`'s `behind ahead`, as (ahead, behind).
pub fn counts(text: &str) -> Option<(usize, usize)> {
    let mut numbers = text.split_whitespace().map(str::parse::<usize>);
    match (numbers.next(), numbers.next(), numbers.next()) {
        (Some(Ok(behind)), Some(Ok(ahead)), None) => Some((ahead, behind)),
        _ => None,
    }
}

/// What git says of the worktree in `path`, its last commit's age from `now`.
pub fn details(path: &Path, now: SystemTime) -> Details {
    let dirty = tools::git(path, &["status", "--porcelain", "-uno"]).map(|text| text.lines().count().min(MOST_DIRTY));
    let ahead_behind =
        tools::git(path, &["rev-list", "--left-right", "--count", "@{u}...HEAD"]).as_deref().and_then(counts);
    let seconds = now.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let commit_age = tools::git(path, &["log", "-1", "--format=%ct"])
        .and_then(|text| text.trim().parse::<u64>().ok())
        .map(|at| seconds.saturating_sub(at));
    Details { dirty, ahead_behind, commit_age }
}

/// The bytes of every file under `folder`, links not followed; past `budget` the walk stops and the size is "at
/// least".
pub fn folder_size(folder: &Path, budget: Budget) -> Size {
    let started = Instant::now();
    let (mut bytes, mut seen) = (0, 0);
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(listed) = std::fs::read_dir(&folder) else { continue };
        for entry in listed.flatten() {
            seen += 1;
            if seen > budget.entries || started.elapsed() > budget.time {
                return Size { bytes, complete: false };
            }
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file() {
                bytes += entry.metadata().map_or(0, |metadata| metadata.len());
            }
        }
    }
    Size { bytes, complete: true }
}

/// The free space of the volume `path` is on.
pub fn free_space(path: &Path) -> Option<u64> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mounts: Vec<(PathBuf, u64)> =
        disks.list().iter().map(|disk| (disk.mount_point().to_path_buf(), disk.available_space())).collect();
    volume_free(path, &mounts)
}

/// Of `mounts` (each mount point with its free space), the free space of the one `path` is under - the deepest.
pub fn volume_free(path: &Path, mounts: &[(PathBuf, u64)]) -> Option<u64> {
    let path = normal(path);
    mounts
        .iter()
        .map(|(mount, free)| (normal(mount), *free))
        .filter(|(mount, _)| path == *mount || path.starts_with(&format!("{mount}/")))
        .max_by_key(|(mount, _)| mount.len())
        .map(|(_, free)| free)
}

/// Reads the worktrees of the repo `root` is in, saying each step to `send`: the list and the free space, every
/// worktree's details, then every one's size (none of a worktree whose folder is gone).
pub fn read(root: &Path, send: impl Fn(News)) {
    let worktrees = list(root);
    let there = worktrees.iter().flatten().filter(|worktree| !worktree.prunable);
    let paths: Vec<PathBuf> = there.map(|worktree| worktree.path.clone()).collect();
    send(News::Listed { worktrees, free: free_space(root) });
    for path in &paths {
        send(News::Details { path: path.clone(), details: details(path, SystemTime::now()) });
    }
    for path in paths {
        let size = folder_size(&path, BUDGET);
        send(News::Size { path, size });
    }
    send(News::Done);
}

/// A path as Windows compares it (any case, forward slashes, no trailing one); as it is elsewhere.
pub fn normal(path: &Path) -> String {
    let text = path.display().to_string().replace('\\', "/");
    let text = text.trim_end_matches('/').to_string();
    if cfg!(windows) { text.to_lowercase() } else { text }
}

/// Whether two paths are the same folder, as [`normal`] compares them.
pub fn same_path(a: &Path, b: &Path) -> bool {
    normal(a) == normal(b)
}

/// A number of a worktree's own, from its path: the same on every run, so its colour is too.
pub fn stamp(path: &Path) -> u64 {
    normal(path).bytes().fold(FNV_OFFSET, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME))
}

/// Whether `git_dir` (a checkout's own git folder) is a linked worktree's, not the main checkout's.
pub fn linked(git_dir: &Path) -> bool {
    git_dir.parent().and_then(Path::file_name).is_some_and(|name| name == LINKED_PARENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, write};

    const WINDOWS_LIST: &str = "worktree C:/work/shop\r\nHEAD 1a2b3c4d5e6f\r\nbranch refs/heads/main\r\n\r\n\
                                worktree C:/work/shop-fix\r\nHEAD 9f8e7d6c5b4a\r\nbranch refs/heads/fix/login\r\n\
                                locked\r\n\r\nworktree C:/work/shop-old\r\nHEAD 0a0b0c0d\r\ndetached\r\nprunable \
                                gitdir file points to non-existent location\r\n";
    const UNIX_LIST: &str =
        "worktree /srv/repo.git\nbare\n\nworktree /home/me/shop\nHEAD 1234\nbranch refs/heads/dev\n";

    #[test]
    fn the_porcelain_list_reads_into_worktrees_with_windows_paths() {
        let found = parse(WINDOWS_LIST);
        assert_eq!(found.len(), 3);
        assert!(same_path(&found[0].path, Path::new("c:\\work\\shop")), "any case, either slash: {:?}", found[0].path);
        assert_eq!((found[0].head.as_str(), found[0].branch.as_deref()), ("1a2b3c4d5e6f", Some("main")));
        assert_eq!(found[1].branch.as_deref(), Some("fix/login"), "a branch with a slash keeps it");
        assert!(found[1].locked && !found[1].prunable);
        assert_eq!((found[2].branch.as_deref(), found[2].prunable), (None, true), "detached, its folder gone");
        assert_eq!(found[1].name(), "shop-fix");
    }

    #[test]
    fn the_porcelain_list_reads_unix_paths_and_marks_the_bare_repo() {
        let found = parse(UNIX_LIST);
        assert_eq!(found.len(), 2);
        assert!(found[0].bare && found[0].branch.is_none());
        assert!(same_path(&found[1].path, Path::new("/home/me/shop")));
        assert_eq!(found[1].branch.as_deref(), Some("dev"));
    }

    #[test]
    fn ahead_and_behind_come_from_git_s_left_right_counts() {
        assert_eq!(counts("1\t2"), Some((2, 1)), "behind first, then ahead");
        assert_eq!(counts("0 0\n"), Some((0, 0)));
        assert_eq!(counts(""), None);
        assert_eq!(counts("fatal: no upstream"), None);
    }

    #[test]
    fn a_size_walk_past_its_budget_says_at_least() {
        let temp = TempDir::new("worktree-size");
        write(temp.join("a.txt"), "12345");
        write(temp.join("inner/b.txt"), "123");
        write(temp.join("inner/c.txt"), "1");
        let whole = folder_size(temp.path(), BUDGET);
        assert_eq!(whole, Size { bytes: 9, complete: true });
        let cut = folder_size(temp.path(), Budget { time: BUDGET.time, entries: 2 });
        assert!(!cut.complete && cut.bytes <= 9, "{cut:?}");
        let timed = folder_size(temp.path(), Budget { time: Duration::ZERO, entries: BUDGET.entries });
        assert!(!timed.complete, "no time left: at least");
    }

    #[test]
    fn the_free_space_is_the_deepest_volume_s_the_path_is_on() {
        let mounts = [(PathBuf::from("/"), 10), (PathBuf::from("/mnt/data"), 20), (PathBuf::from("C:\\"), 30)];
        assert_eq!(volume_free(Path::new("/mnt/data/shop"), &mounts), Some(20));
        assert_eq!(volume_free(Path::new("/home/me"), &mounts), Some(10));
        assert_eq!(volume_free(Path::new("/mnt/database"), &mounts), Some(10), "a whole folder name, not a prefix");
        if cfg!(windows) {
            assert_eq!(volume_free(Path::new("c:/work/shop"), &mounts), Some(30));
        }
    }

    #[test]
    fn a_paths_stamp_is_the_same_however_it_is_written_and_a_linked_worktree_is_told_apart() {
        if cfg!(windows) {
            assert_eq!(stamp(Path::new("C:\\Work\\Shop\\")), stamp(Path::new("c:/work/shop")));
        }
        assert_ne!(stamp(Path::new("/work/shop")), stamp(Path::new("/work/shop-fix")));
        assert!(linked(Path::new("/work/shop/.git/worktrees/fix")));
        assert!(!linked(Path::new("/work/shop/.git")));
    }

    #[test]
    fn a_folder_s_news_lands_on_its_row_and_an_older_read_s_is_dropped() {
        let mut board = Board { generation: 2, reading: true, ..Board::default() };
        let worktree = Worktree { path: "/work/shop".into(), ..Worktree::default() };
        board.apply(1, News::Listed { worktrees: Some(vec![worktree.clone()]), free: Some(5) });
        assert!(board.entries.is_none(), "an older read's");
        board.apply(2, News::Listed { worktrees: Some(vec![worktree]), free: Some(5) });
        let details = Details { dirty: Some(3), ..Details::default() };
        board.apply(2, News::Details { path: "/work/shop/".into(), details });
        board.apply(2, News::Size { path: "/work/shop".into(), size: Size { bytes: 7, complete: false } });
        board.apply(2, News::Done);
        let entry = board.entry(Path::new("/work/shop")).unwrap();
        assert_eq!((entry.details, entry.size.map(|size| size.bytes)), (Some(details), Some(7)));
        assert!(!board.reading && board.free == Some(5));
    }

    #[test]
    fn a_real_repo_lists_its_worktrees_with_what_they_changed_and_how_far_ahead_they_are() {
        let temp = TempDir::new("worktrees");
        let root = temp.join("shop");
        std::fs::create_dir_all(&root).unwrap();
        let git_in = |dir: &Path, args: &[&str]| {
            let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
            all.extend_from_slice(args);
            tools::git(dir, &all)
        };
        if git_in(&root, &["init", "-q", "-b", "main"]).is_none() {
            return;
        }
        write(root.join("a.txt"), "one");
        git_in(&root, &["add", "-A"]).unwrap();
        git_in(&root, &["commit", "-q", "-m", "one"]).unwrap();
        let fix = temp.join("shop-fix");
        git_in(&root, &["worktree", "add", "-q", "-b", "fix", &fix.display().to_string()]).unwrap();
        let listed = list(&root).unwrap();
        let branches: Vec<Option<&str>> = listed.iter().map(|worktree| worktree.branch.as_deref()).collect();
        assert_eq!(branches, [Some("main"), Some("fix")]);
        assert_eq!(listed[1].name(), "shop-fix", "{:?}", listed[1].path);
        assert!(tools::git_dir(&fix).is_some_and(|dir| linked(&dir)) && !linked(&tools::git_dir(&root).unwrap()));

        let fresh = details(&fix, SystemTime::now());
        assert_eq!((fresh.dirty, fresh.ahead_behind), (Some(0), None), "clean, no upstream");
        assert!(fresh.commit_age.is_some_and(|age| age < 3600));
        git_in(&fix, &["branch", "-q", "--set-upstream-to=main"]).unwrap();
        write(fix.join("a.txt"), "two");
        assert_eq!(details(&fix, SystemTime::now()).dirty, Some(1));
        git_in(&fix, &["commit", "-q", "-am", "two"]).unwrap();
        assert_eq!(details(&fix, SystemTime::now()).ahead_behind, Some((1, 0)));

        let news = std::sync::Mutex::new(Vec::new());
        read(&root, |said| news.lock().unwrap().push(said));
        let news = news.into_inner().unwrap();
        assert!(matches!(news.first(), Some(News::Listed { worktrees: Some(found), .. }) if found.len() == 2));
        assert!(matches!(news.last(), Some(News::Done)));
        let sizes = news.iter().filter(|said| matches!(said, News::Size { size, .. } if size.bytes > 0)).count();
        assert_eq!(sizes, 2);
    }
}
