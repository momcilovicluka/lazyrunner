//! A Rust app's tests while the app itself runs (#91). An integration test needs the app's program, so `cargo test`
//! builds that too, and Windows doesn't let it replace a program that runs: with changed code no test would run until
//! the app stops. Such tests run in a target folder of their own inside the app's, so `cargo clean` and `.gitignore`
//! cover it. cargo is told by its variable, so the command stays as its owner wrote it.

use std::path::{Path, PathBuf};

use super::worktrees::same_path;
use crate::output::strip_ansi;

/// cargo's variable for the folder it builds in.
pub const TARGET_VARIABLE: &str = "CARGO_TARGET_DIR";
/// The tests' own folder in the app's target folder.
const OWN_FOLDER: &str = "lazyrunner-tests";
/// What cargo says when it can't replace a program, before its path.
const NOT_REMOVED: &str = "error: failed to remove file `";
/// Windows' numbers for a file it won't give away, whatever language it says so in: access denied, sharing violation.
const IN_USE: [&str; 2] = ["(os error 5)", "(os error 32)"];
/// The file cargo marks a target folder with.
const TARGET_MARK: &str = "CACHEDIR.TAG";

/// A target folder of the tests' own, and the running app they need it for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnTarget {
    /// The key of the app whose program was held.
    pub app: String,
    /// The app's target folder.
    target: PathBuf,
    /// This run builds in the tests' own; not while the app doesn't run.
    pub used: bool,
}

impl OwnTarget {
    pub fn new(app: &str, held: &Path) -> Option<Self> {
        Some(Self { app: app.to_string(), target: target_of(held)?.to_path_buf(), used: true })
    }

    pub fn folder(&self) -> PathBuf {
        self.target.join(OWN_FOLDER)
    }

    /// Where `place`, a results file or folder, is in a run that builds here: a tool that writes it in the target
    /// folder (nextest) writes it in this one now.
    pub fn moved(&self, place: PathBuf) -> PathBuf {
        let whole = std::path::absolute(&place).unwrap_or_else(|_| place.clone());
        whole.strip_prefix(&self.target).map_or(place, |inside| self.folder().join(inside))
    }
}

/// The program cargo couldn't replace, by what it printed.
pub fn held_program(lines: &[String]) -> Option<PathBuf> {
    let lines: Vec<String> = lines.iter().map(|line| strip_ansi(line)).collect();
    let at = lines.iter().position(|line| line.starts_with(NOT_REMOVED))?;
    let in_use = lines[at..].iter().any(|line| IN_USE.iter().any(|sign| line.trim_end().ends_with(sign)));
    let path = lines[at].trim_end().strip_prefix(NOT_REMOVED)?.strip_suffix('`')?;
    in_use.then(|| PathBuf::from(path))
}

/// Whether `running`, a program that runs, is the one that couldn't be replaced: the same file, or a link to it with
/// cargo's hash behind its name (`deps/shop-1073bef460a0dab7.exe`).
pub fn is_held(held: &Path, running: &Path) -> bool {
    let same_folder =
        || target_of(held).zip(target_of(running)).is_some_and(|(held, running)| same_path(held, running));
    let name = |path: &Path| path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let (held_name, name) = (name(held), name(running));
    let linked = held_name.strip_prefix(&name).is_some_and(|rest| rest.is_empty() || rest.starts_with('-'));
    linked && same_folder()
}

fn target_of(program: &Path) -> Option<&Path> {
    program.ancestors().skip(1).find(|folder| folder.join(TARGET_MARK).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, write};

    fn said(text: &str) -> Option<PathBuf> {
        held_program(&text.lines().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn only_a_program_windows_wont_give_away_is_held() {
        let held = "   Compiling shop v0.1.0\nerror: failed to remove file `C:\\shop\\target\\debug\\shop.exe`\n\nCaused by:\n";
        let shop = PathBuf::from("C:\\shop\\target\\debug\\shop.exe");
        assert_eq!(said(&format!("{held}  Access is denied. (os error 5)")), Some(shop.clone()));
        assert_eq!(said(&format!("{held}  Zugriff verweigert (os error 5)")), Some(shop.clone()));
        let colored = "\u{1b}[1m\u{1b}[91merror\u{1b}[0m: failed to remove file `C:\\shop\\target\\debug\\shop.exe`\n  x (os error 32)";
        assert_eq!(said(colored), Some(shop));
        assert_eq!(said(&format!("{held}  The disk is broken. (os error 1117)")), None);
        assert_eq!(said("error: could not compile `shop`\n  Access is denied. (os error 5)"), None);
        assert_eq!(said("error: failed to remove file `"), None);
        assert_eq!(said(""), None);
    }

    #[test]
    fn the_running_program_is_the_held_one_by_its_name_and_target_folder() {
        let temp = TempDir::new("held");
        for folder in ["shop", "stock"] {
            write(temp.join(folder).join("target").join(TARGET_MARK), "");
        }
        let target = temp.join("shop").join("target");
        let running = target.join("debug").join("shop.exe");
        assert!(is_held(&running, &running));
        assert!(is_held(&target.join("debug/deps/shop-1073bef460a0dab7.exe"), &running));
        assert!(!is_held(&target.join("debug/shopkeeper.exe"), &running));
        assert!(!is_held(&temp.join("stock/target/debug/shop.exe"), &running));
        assert!(!is_held(&temp.join("shop.exe"), &temp.join("shop.exe")), "not in a target folder");
    }

    #[test]
    fn results_a_tool_writes_in_the_target_folder_move_with_it() {
        let temp = TempDir::new("held-results");
        let target = temp.join("target");
        write(target.join(TARGET_MARK), "");
        let own = OwnTarget::new("shop", &target.join("debug").join("shop.exe")).unwrap();
        assert_eq!(own.folder(), target.join(OWN_FOLDER));
        let junit = Path::new("nextest").join("default").join("junit.xml");
        assert_eq!(own.moved(target.join(&junit)), own.folder().join(&junit));
        assert_eq!(own.moved(temp.join("report.xml")), temp.join("report.xml"));
        if cfg!(windows) {
            let member = temp.join("shop").join("..").join("target").join(&junit);
            assert_eq!(own.moved(member), own.folder().join(&junit), "from a workspace's member");
        }
        assert!(OwnTarget::new("shop", &temp.join("shop.exe")).is_none());
    }
}
