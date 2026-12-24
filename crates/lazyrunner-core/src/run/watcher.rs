//! Watching the .NET sources (the profile's watch folder) and each command app's code (its `watch` globs) for "restart
//! on code change", and a watched npm or Nx test suite's folder for test watch: a saved source file is an event;
//! build output, packages and virtual environments are not.

use std::path::{Component, Path, PathBuf};

use regex::Regex;

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc::UnboundedSender;

use super::Event;

const SOURCE_EXTENSIONS: [&str; 9] = ["cs", "csproj", "json", "config", "props", "targets", "cshtml", "razor", "resx"];
const IGNORED_FOLDERS: [&str; 3] = ["bin", "obj", "node_modules"];
/// A front end's sources, and what its tests' tools leave behind.
const TEST_EXTENSIONS: [&str; 13] =
    ["ts", "tsx", "js", "jsx", "mjs", "cjs", "mts", "cts", "vue", "html", "json", "scss", "css"];
const TEST_IGNORED_FOLDERS: [&str; 9] =
    ["bin", "obj", "node_modules", ".git", "dist", ".nx", ".angular", "coverage", "TestResults"];

/// Folders a command app's code is never in: build output, packages, virtual environments, caches.
const COMMAND_IGNORED_FOLDERS: [&str; 12] = [
    ".git",
    ".venv",
    "venv",
    "node_modules",
    "target",
    "__pycache__",
    ".mypy_cache",
    ".pytest_cache",
    "bin",
    "obj",
    "dist",
    "build",
];

/// A folder of build output - but for Rust, whose programs' sources can be in `src/bin`.
const BIN: &str = "bin";

/// Watches while it lives.
pub struct CodeWatcher {
    _watcher: RecommendedWatcher,
}

/// Starts watching `dir` (nothing when it isn't a folder or can't be watched).
pub fn watch(dir: &Path, events: UnboundedSender<Event>) -> Option<CodeWatcher> {
    watch_with(dir, events, is_source, Event::FileChanged)
}

/// Starts watching a test suite's folder for its sources.
pub fn watch_tests(dir: &Path, events: UnboundedSender<Event>) -> Option<CodeWatcher> {
    watch_with(dir, events, is_test_source, Event::TestFileChanged)
}

/// Starts watching a command app's folder for the files its `watch` globs name.
pub fn watch_command(dir: &Path, globs: &[String], key: &str, events: UnboundedSender<Event>) -> Option<CodeWatcher> {
    let (sources, any) = (Sources::new(dir, globs), !globs.is_empty());
    let wanted = move |path: &Path| any && sources.has(path);
    let key = key.to_string();
    watch_with(dir, events, wanted, move |path| Event::CommandFileChanged { key: key.clone(), path })
}

/// Starts watching a command app's folder for what its tests run on.
pub fn watch_command_tests(sources: Sources, events: UnboundedSender<Event>) -> Option<CodeWatcher> {
    let folder = sources.folder.clone();
    watch_with(&folder, events, move |path| sources.has(path), Event::TestFileChanged)
}

/// A command app's code: the files its `watch` globs name, from its folder, outside the folders its code is never in;
/// every file there without globs.
pub struct Sources {
    folder: PathBuf,
    patterns: Vec<Regex>,
}

impl Sources {
    pub fn new(folder: &Path, globs: &[String]) -> Self {
        let patterns = globs.iter().filter_map(|glob| glob_pattern(glob)).collect();
        Self { folder: folder.to_path_buf(), patterns }
    }

    /// Whether `folder`, somewhere in it, can hold code.
    pub fn enters(folder: &Path) -> bool {
        let name = folder.file_name().unwrap_or_default();
        let programs = name.eq_ignore_ascii_case(BIN) && folder.parent().is_some_and(|parent| parent.ends_with("src"));
        programs || !COMMAND_IGNORED_FOLDERS.iter().any(|ignored| name.eq_ignore_ascii_case(ignored))
    }

    pub fn has(&self, path: &Path) -> bool {
        let Ok(relative) = path.strip_prefix(&self.folder) else { return false };
        let rust = is_rust(path);
        let ignored = relative.components().any(|part| match part {
            Component::Normal(name) if rust && name.eq_ignore_ascii_case(BIN) => false,
            Component::Normal(name) => COMMAND_IGNORED_FOLDERS.iter().any(|ignored| name.eq_ignore_ascii_case(ignored)),
            _ => false,
        });
        let relative = relative.to_string_lossy().replace('\\', "/");
        !ignored && (self.patterns.is_empty() || self.patterns.iter().any(|pattern| pattern.is_match(&relative)))
    }
}

/// A glob (`**/*.py`, `src/*.go`) as a pattern for a path from its folder, `/` between folders: `**` any folders,
/// `*` and `?` within one name; any case.
pub fn glob_pattern(glob: &str) -> Option<Regex> {
    let glob: Vec<char> = glob.replace('\\', "/").chars().collect();
    let mut pattern = String::from("(?i)^");
    let mut at = 0;
    while at < glob.len() {
        match glob[at] {
            '*' if glob.get(at + 1) == Some(&'*') && glob.get(at + 2) == Some(&'/') => {
                pattern.push_str("(?:.*/)?");
                at += 3;
                continue;
            }
            '*' if glob.get(at + 1) == Some(&'*') => {
                pattern.push_str(".*");
                at += 2;
                continue;
            }
            '*' => pattern.push_str("[^/]*"),
            '?' => pattern.push_str("[^/]"),
            other => pattern.push_str(&regex::escape(&other.to_string())),
        }
        at += 1;
    }
    pattern.push('$');
    Regex::new(&pattern).ok()
}

fn watch_with(
    dir: &Path,
    events: UnboundedSender<Event>,
    wanted: impl Fn(&Path) -> bool + Send + 'static,
    event: impl Fn(PathBuf) -> Event + Send + 'static,
) -> Option<CodeWatcher> {
    if !dir.is_dir() {
        return None;
    }
    let root = dir.to_path_buf();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        let Ok(change) = result else { return };
        if matches!(change.kind, EventKind::Access(_)) {
            return;
        }
        let ours = |path: &PathBuf| wanted(path) && super::tools::inner_checkout(&root, path).is_none();
        for path in change.paths.into_iter().filter(ours) {
            let _ = events.send(event(path));
        }
    })
    .ok()?;
    watcher.watch(dir, RecursiveMode::Recursive).ok()?;
    Some(CodeWatcher { _watcher: watcher })
}

/// A front-end source file a test suite's run depends on (not build output, packages or test results).
pub fn is_test_source(path: &Path) -> bool {
    sourced(path, &TEST_IGNORED_FOLDERS, &TEST_EXTENSIONS)
}

/// A Rust source: one in a `bin` folder is no build output.
pub fn is_rust(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("rs"))
}

/// A source file a rebuild depends on (not build output or packages).
pub fn is_source(path: &Path) -> bool {
    sourced(path, &IGNORED_FOLDERS, &SOURCE_EXTENSIONS)
}

fn sourced(path: &Path, ignored: &[&str], extensions: &[&str]) -> bool {
    let in_ignored = path.components().any(|part| match part {
        Component::Normal(name) => ignored.iter().any(|ignored| name.eq_ignore_ascii_case(ignored)),
        _ => false,
    });
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default();
    !in_ignored && extensions.contains(&extension.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn only_sources_count() {
        assert!(is_source(Path::new("services/Orders/Program.cs")));
        assert!(is_source(Path::new("services/Orders/appsettings.json")));
        assert!(!is_source(Path::new("services/Orders/obj/project.assets.json")));
        assert!(!is_source(Path::new("services/Orders/BIN/Debug/x.cs")));
        assert!(!is_source(Path::new("services/Orders/readme.md")));
        assert!(is_test_source(Path::new("web/shop/src/cart.spec.ts")));
        assert!(!is_test_source(Path::new("web/shop/coverage/lcov.json")));
        assert!(!is_test_source(Path::new("web/shop/src/cart.cs")));
    }

    #[test]
    fn a_command_apps_globs_name_its_code_outside_virtual_environments_and_build_output() {
        let any = glob_pattern("**/*.py").unwrap();
        let python = ["**/*.py".to_string()];
        assert!(any.is_match("main.py") && any.is_match("app/api.py") && !any.is_match("main.pyc"));
        let one = glob_pattern("src/*.go").unwrap();
        assert!(one.is_match("src/a.go") && one.is_match("SRC/A.GO") && !one.is_match("src/x/a.go"));
        let folder = Path::new("repo").join("pricing");
        let code = Sources::new(&folder, &python);
        assert!(code.has(&folder.join("app").join("api.py")));
        assert!(!code.has(&folder.join(".venv").join("Lib").join("x.py")));
        assert!(!code.has(&folder.join("__pycache__").join("x.py")));
        assert!(!code.has(&Path::new("elsewhere").join("x.py")));
        assert!(!code.has(&folder.join("prices.json")));
        let every = Sources::new(&folder, &[]);
        assert!(every.has(&folder.join("prices.json")) && !every.has(&folder.join("target").join("prices.json")));
        assert!(every.has(&folder.join("src/bin/seed.rs")) && !every.has(&folder.join("bin/seed.dll")));
    }

    #[tokio::test]
    async fn a_saved_source_file_is_an_event() {
        let dir = crate::testing::TempDir::new("watch");
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let _watcher = watch(dir.path(), tx).expect("watching");
        tokio::time::sleep(Duration::from_millis(200)).await;
        crate::testing::write(dir.join("obj/x.cs"), "ignored");
        crate::testing::write(dir.join("Program.cs"), "// changed");
        let event = tokio::time::timeout(Duration::from_secs(10), rx.recv()).await.expect("an event in time");
        let Some(Event::FileChanged(path)) = event else { panic!("{event:?}") };
        assert!(path.ends_with("Program.cs"), "{}", path.display());
    }

    #[tokio::test]
    async fn a_file_saved_in_a_worktree_inside_the_repo_is_not_this_ones() {
        let dir = crate::testing::TempDir::new("watch-worktree");
        let worktree = dir.join(".claude/worktrees/fix");
        crate::testing::write(worktree.join(".git"), "gitdir: ../../../.git/worktrees/fix");
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let _watcher = watch(dir.path(), tx).expect("watching");
        tokio::time::sleep(Duration::from_millis(200)).await;
        crate::testing::write(worktree.join("services/Orders/Program.cs"), "// an agent's edit");
        crate::testing::write(dir.join("Program.cs"), "// changed here");
        let event = tokio::time::timeout(Duration::from_secs(10), rx.recv()).await.expect("an event in time");
        let Some(Event::FileChanged(path)) = event else { panic!("{event:?}") };
        assert!(!path.starts_with(&worktree), "the worktree's edit isn't ours: {}", path.display());
        assert!(path.ends_with("Program.cs"), "{}", path.display());
    }
}
