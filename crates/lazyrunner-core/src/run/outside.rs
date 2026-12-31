//! A process lazyrunner didn't start, holding an app's port (#52): whether it runs from this repo - its program or
//! its working folder in it - and what started it (Visual Studio, a terminal…), so it can be adopted instead of
//! killed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Programs that debug or run an app, by the name they run as (lowercase, no `.exe`): an IDE is named before a
/// terminal it may host.
const IDES: [(&str, &str); 6] = [
    ("devenv", "Visual Studio"),
    ("code", "VS Code"),
    ("code - insiders", "VS Code"),
    ("rider64", "Rider"),
    ("rider", "Rider"),
    ("cursor", "Cursor"),
];
const TERMINALS: [&str; 10] =
    ["windowsterminal", "pwsh", "powershell", "cmd", "bash", "zsh", "fish", "wezterm-gui", "alacritty", "conhost"];
pub const A_TERMINAL: &str = "a terminal";
/// How far up its parents what started it is looked for.
const MOST_PARENTS: usize = 8;

/// What is known of a process: its name, program and working folder, and its parents' names, nearest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub name: String,
    pub exe: Option<PathBuf>,
    pub cwd: Option<PathBuf>,
    pub parents: Vec<String>,
}

/// Of `pids`, those that run from `root`, each with what started it; blocking: one look at the process table, the
/// programs and folders of `pids` alone.
pub fn from_repo(root: &Path, pids: &[u32]) -> HashMap<u32, String> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
    if pids.is_empty() {
        return HashMap::new();
    }
    let mut system = crate::metrics::system();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let wanted: Vec<Pid> = pids.iter().map(|pid| Pid::from_u32(*pid)).collect();
    let kind = ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet).with_cwd(UpdateKind::OnlyIfNotSet);
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&wanted), false, kind);
    let name = |process: &sysinfo::Process| process.name().to_string_lossy().into_owned();
    pids.iter()
        .filter_map(|pid| {
            let process = system.process(Pid::from_u32(*pid))?;
            let mut parents = Vec::new();
            let mut up = process.parent();
            while let Some(parent) = up.and_then(|pid| system.process(pid)).filter(|_| parents.len() < MOST_PARENTS) {
                parents.push(name(parent));
                up = parent.parent();
            }
            let seen = Seen {
                name: name(process),
                exe: process.exe().map(Path::to_path_buf),
                cwd: process.cwd().map(Path::to_path_buf),
                parents,
            };
            runs_from(root, &seen).then(|| (*pid, host(&seen)))
        })
        .collect()
}

/// Whether its program or its working folder is in `root`.
pub fn runs_from(root: &Path, seen: &Seen) -> bool {
    let root = folder(root);
    let inside = |path: &PathBuf| {
        let path = folder(path);
        path == root || path.starts_with(&format!("{root}/"))
    };
    seen.exe.as_ref().is_some_and(inside) || seen.cwd.as_ref().is_some_and(inside)
}

/// What started it: the nearest IDE up its parents, else a terminal, else its own name.
pub fn host(seen: &Seen) -> String {
    let stems: Vec<String> = seen.parents.iter().map(|name| stem(name)).collect();
    let ide = stems.iter().find_map(|stem| IDES.iter().find(|(name, _)| name == stem).map(|(_, ide)| *ide));
    if let Some(ide) = ide {
        return ide.to_string();
    }
    if stems.iter().any(|stem| TERMINALS.contains(&stem.as_str())) {
        return A_TERMINAL.to_string();
    }
    seen.name.clone()
}

fn stem(name: &str) -> String {
    let lower = name.to_lowercase();
    lower.strip_suffix(".exe").map_or(lower.clone(), str::to_string)
}

/// A folder to compare: `/` for `\`, no trailing separator, and on Windows lowercase.
fn folder(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.trim_end_matches('/');
    if cfg!(windows) { text.to_lowercase() } else { text.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(name: &str, exe: Option<&str>, cwd: Option<&str>, parents: &[&str]) -> Seen {
        Seen {
            name: name.into(),
            exe: exe.map(PathBuf::from),
            cwd: cwd.map(PathBuf::from),
            parents: parents.iter().map(|parent| parent.to_string()).collect(),
        }
    }

    #[test]
    fn it_runs_from_the_repo_when_its_program_or_its_folder_is_in_it() {
        let root = Path::new("/work/shop");
        let api = seen("Orders.Api", Some("/work/shop/src/Orders/bin/Debug/Orders.Api"), None, &[]);
        assert!(runs_from(root, &api), "Visual Studio's apphost, built into the repo");
        assert!(runs_from(root, &seen("node", Some("/usr/bin/node"), Some("/work/shop/web"), &[])), "npm run dev");
        assert!(runs_from(root, &seen("dotnet", None, Some("/work/shop/"), &[])), "at the root, a trailing /");
        assert!(!runs_from(root, &seen("node", Some("/usr/bin/node"), Some("/work/shopfront"), &[])), "a sibling");
        assert!(!runs_from(root, &seen("node", None, None, &[])), "nothing readable");
    }

    #[test]
    fn what_started_it_is_the_nearest_ide_then_a_terminal_then_its_name() {
        let vs = seen("Orders.Api.exe", None, None, &["VsDebugConsole.exe", "devenv.exe", "explorer.exe"]);
        assert_eq!(host(&vs), "Visual Studio");
        let code = seen("dotnet.exe", None, None, &["pwsh.exe", "Code.exe"]);
        assert_eq!(host(&code), "VS Code", "an IDE's terminal is the IDE's");
        assert_eq!(host(&seen("node.exe", None, None, &["cmd.exe", "pwsh.exe", "WindowsTerminal.exe"])), A_TERMINAL);
        assert_eq!(host(&seen("dotnet.exe", None, None, &["services.exe"])), "dotnet.exe");
    }

    #[test]
    fn this_test_doesnt_run_from_an_empty_folder() {
        let temp = crate::testing::TempDir::new("outside");
        assert!(from_repo(temp.path(), &[std::process::id()]).is_empty());
        assert!(from_repo(temp.path(), &[]).is_empty());
    }
}
