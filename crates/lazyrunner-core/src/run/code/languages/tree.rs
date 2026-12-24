//! The repo's own files, in one walk: not what's installed, vendored or built, nor another checkout inside the folder,
//! and never through a link, which can lead out of the repo.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

/// How deep under the root a file is looked for: a Java class is some ten folders under its module.
const DEPTH: usize = 24;
/// Installed packages and what a run left; so is any folder whose name starts with a dot (`.venv`, `.git`, `.gradle`).
const NEVER: [&str; 3] = ["node_modules", "__pycache__", "site-packages"];
const TARGET: &str = "target";
/// Whose build's output is a `target` beside them.
const BUILT_BY: [&str; 2] = [CARGO, "pom.xml"];
const VIRTUALENV: &str = "pyvenv.cfg";
/// What a build writes and what's vendored - unless it's in the sources, where it's a package's name (`src/bin`,
/// `internal/build`, `com/shop/vendor`).
const OUTPUT: [&str; 9] = [TARGET, "build", "out", "dist", "bin", "obj", "coverage", "vendor", "TestResults"];
/// A folder with one of these is a virtualenv, a conda environment or another checkout, whatever it's called.
const ELSEWHERE: [&str; 3] = [VIRTUALENV, "conda-meta", ".git"];
/// A folder with one of these is a project of its own: what's above it says nothing about its folders.
const PROJECT_FILES: [&str; 7] =
    ["Cargo.toml", "go.mod", "package.json", "pyproject.toml", "pom.xml", "build.gradle", "build.gradle.kts"];
const CARGO: &str = "Cargo.toml";
const GO_MOD: &str = "go.mod";
const PACKAGE: &str = "__init__.py";
const SOURCES: &str = "src";
/// Where a Go module keeps its packages.
const GO_SOURCES: [&str; 3] = ["cmd", "internal", "pkg"];
/// Under `src/<set>/`, a Java or Kotlin module's packages.
const JVM_SOURCES: [&str; 2] = ["java", "kotlin"];

struct Folder {
    path: PathBuf,
    depth: usize,
    /// In a Go module.
    in_go: bool,
    /// Under a source folder, where every folder is a package.
    in_sources: bool,
}

/// A folder's own names.
#[derive(Default)]
struct Entries {
    files: Vec<String>,
    folders: Vec<String>,
}

impl Entries {
    fn of(folder: &Path) -> Self {
        let mut found = Self::default();
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => found.folders.push(name),
                Ok(kind) if kind.is_file() => found.files.push(name),
                _ => {}
            }
        }
        found.files.sort_unstable();
        found.folders.sort_unstable();
        found
    }

    fn has(&self, name: &str) -> bool {
        self.files.iter().chain(&self.folders).any(|known| known == name)
    }
}

fn is_one_of(names: &[&str], name: &str) -> bool {
    names.iter().any(|known| known.eq_ignore_ascii_case(name))
}

fn is_named(path: Option<&Path>, name: &str) -> bool {
    path.and_then(Path::file_name).is_some_and(|own| own == name)
}

/// What Cargo or Maven built, or a virtualenv: folders with many files and no .NET project of the repo's.
pub fn is_built_or_installed(folder: &Path) -> bool {
    let is_beside = |name: &&str| folder.with_file_name(name).is_file();
    (is_named(Some(folder), TARGET) && BUILT_BY.iter().any(is_beside)) || folder.join(VIRTUALENV).is_file()
}

/// The files under the root whose name one of `wanted` takes, a folder's before its folders'.
pub fn files(root: &Path, wanted: &[fn(&str) -> bool]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut queue = VecDeque::from([Folder { path: root.into(), depth: 0, in_go: false, in_sources: false }]);
    while let Some(at) = queue.pop_front() {
        let entries = Entries::of(&at.path);
        if at.depth > 0 && ELSEWHERE.iter().any(|name| entries.has(name)) {
            continue;
        }
        let is_project = PROJECT_FILES.iter().any(|name| entries.has(name));
        let in_go = entries.has(GO_MOD) || (at.in_go && !is_project);
        let in_sources = at.in_sources && !is_project;
        for name in &entries.folders {
            let path = at.path.join(name);
            let is_package = || !name.eq_ignore_ascii_case("vendor") && path.join(PACKAGE).is_file();
            let is_output = is_one_of(&OUTPUT, name) && !in_sources && !is_package();
            if name.starts_with('.') || is_one_of(&NEVER, name) || is_output || at.depth >= DEPTH {
                continue;
            }
            let starts_sources = (in_go && GO_SOURCES.contains(&name.as_str()))
                || (name == SOURCES && entries.has(CARGO))
                || (JVM_SOURCES.contains(&name.as_str()) && is_named(at.path.parent(), SOURCES));
            let in_sources = in_sources || starts_sources;
            queue.push_back(Folder { path, depth: at.depth + 1, in_go, in_sources });
        }
        let own = entries.files.iter().filter(|name| wanted.iter().any(|wants| wants(name)));
        found.extend(own.map(|name| at.path.join(name)));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, write};

    fn found(root: &Path) -> Vec<String> {
        let mut files: Vec<String> = files(root, &[|name| name.ends_with(".x")])
            .iter()
            .map(|file| crate::run::code::relative(root, file))
            .collect();
        files.sort_unstable();
        files
    }

    #[test]
    fn what_is_installed_vendored_built_or_checked_out_inside_isnt_the_repos_own() {
        let temp = TempDir::new("code-tree");
        let root = temp.join("shop");
        let others = [
            ".venv/lib/a.x",
            "env/lib/a.x",
            "tools/site-packages/a.x",
            "web/node_modules/a.x",
            "orders/target/debug/a.x",
            "orders/vendor/a.x",
            "orders/build/a.x",
            "worktrees/old/a.x",
            "conda/lib/a.x",
        ];
        others.iter().for_each(|file| write(root.join(file), ""));
        write(root.join(".git/HEAD"), "");
        write(root.join("env/pyvenv.cfg"), "");
        write(root.join("conda/conda-meta/history"), "");
        write(root.join("worktrees/old/.git"), "gitdir: elsewhere");
        write(root.join("orders/a.x"), "");
        write(root.join("a.x"), "");
        assert_eq!(found(&root), ["a.x", "orders/a.x"]);
    }

    #[test]
    fn a_package_named_as_a_builds_folder_is_read_where_the_sources_are() {
        let temp = TempDir::new("code-tree-named");
        let root = temp.join("shop");
        for project in ["api/Cargo.toml", "stock/go.mod", "orders/pom.xml", "stock/internal/web/package.json"] {
            write(root.join(project), "");
        }
        write(root.join("mail/build/__init__.py"), "");
        let own = [
            "api/src/bin/a.x",
            "api/src/run/target/a.x",
            "mail/build/a.x",
            "orders/src/main/java/com/shop/vendor/a.x",
            "stock/internal/build/a.x",
        ];
        own.iter().for_each(|file| write(root.join(file), ""));
        for output in ["api/target/a.x", "orders/target/a.x", "stock/bin/a.x", "stock/internal/web/dist/a.x"] {
            write(root.join(output), "");
        }
        assert_eq!(found(&root), own);
    }
}
