//! What a lint run covers when it isn't everything (#125): the projects that own some files, and the files changed
//! since a base - the default branch unless one is named - with the working tree's uncommitted changes unless a head
//! is named. A file lints in the deepest project folder it's in, of those that read files like it - a .NET one in the
//! solution that has its project; one with none is left out.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::lint::Target;
use super::tools::git;

const HEAD: &str = "HEAD";
/// Git names a file with letters like `ž` as it is, not in octal.
const AS_NAMED: [&str; 2] = ["-c", "core.quotepath=off"];

/// A file as the repo names it: from `root`, with `/` - from an absolute path, or one from the root already.
pub fn from_root(root: &Path, file: &str) -> String {
    let path = Path::new(file);
    let relative = if path.is_absolute() { path.strip_prefix(root).unwrap_or(path) } else { path };
    relative.to_string_lossy().replace('\\', "/").trim_start_matches("./").to_string()
}

/// The files, each under the target whose folder it's deepest in (by key), and those no target owns or reads.
pub fn owners(root: &Path, targets: &[Target], files: &[String]) -> (BTreeMap<String, Vec<String>>, Vec<String>) {
    let mut owned: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut left = Vec::new();
    for file in files {
        let file = from_root(root, file);
        let path = root.join(&file);
        let owner = targets
            .iter()
            .filter(|target| target.reads(&file))
            .filter_map(|target| Some((target.holds(&path)?, target)))
            .max_by_key(|(depth, _)| *depth);
        match owner {
            Some((_, target)) => {
                let files = owned.entry(target.key.clone()).or_default();
                if !files.contains(&file) {
                    files.push(file);
                }
            }
            None => left.push(file),
        }
    }
    (owned, left)
}

/// The default branch to compare with: the remote's (`origin/main`), else a local `main` or `master`.
pub fn default_base(root: &Path) -> Option<String> {
    let remote = super::branches::upstream_remote(root);
    super::branches::default_branch(root, remote.as_deref()).map(|(shown, _)| shown)
}

/// The files changed between `base` and `head` (from where they branched), from `root` with `/` - and, without a
/// head, those changed in the working tree too; deleted ones left out.
pub fn changed(root: &Path, base: &str, head: Option<&str>) -> Result<Vec<String>, String> {
    let prefix = git(root, &["rev-parse", "--show-prefix"]).ok_or("the repo isn't in git")?;
    let range = format!("{base}...{}", head.unwrap_or(HEAD));
    let committed = named(root, &["diff", "--name-only", "--diff-filter=d", &range, "--", "."])
        .ok_or_else(|| format!("git can't compare {range} - is {base} a branch or commit here?"))?;
    let mut changed: BTreeSet<String> = committed.lines().filter_map(|line| under(line, &prefix)).collect();
    if head.is_none() {
        changed.extend(uncommitted(root).unwrap_or_default());
    }
    Ok(changed.into_iter().filter(|file| root.join(file).is_file()).collect())
}

/// Whether a file (from `root`) changed since `seen` (Unix seconds), or is gone.
pub fn changed_since(root: &Path, file: &str, seen: i64) -> bool {
    let modified = std::fs::metadata(root.join(file)).and_then(|file| file.modified()).ok();
    let modified = modified.and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
    modified.is_none_or(|at| i64::try_from(at.as_secs()).unwrap_or(i64::MAX) > seen)
}

/// The files with uncommitted changes, new ones too, from `root` with `/`; deleted ones left out. `None` outside git.
pub fn uncommitted(root: &Path) -> Option<Vec<String>> {
    let prefix = git(root, &["rev-parse", "--show-prefix"])?;
    let status = named(root, &["--no-optional-locks", "status", "--porcelain=v1", "-uall", "--", "."])?;
    let lines = status.lines().filter(|line| !line.starts_with(" D") && !line.starts_with("D "));
    let paths = lines.filter_map(|line| line.get(3..)).map(|path| path.rsplit(" -> ").next().unwrap_or(path));
    Some(paths.filter_map(|path| under(path, &prefix)).collect())
}

/// What git says, the files in it [`AS_NAMED`].
fn named(root: &Path, args: &[&str]) -> Option<String> {
    git(root, &[&AS_NAMED, args].concat())
}

/// A path git gave from the repo's top, from the folder lazyrunner runs in - `None` outside it.
fn under(path: &str, prefix: &str) -> Option<String> {
    let path = path.trim().trim_matches('"').replace('\\', "/");
    path.strip_prefix(prefix).filter(|path| !path.is_empty()).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::run::lint::Linter;
    use crate::testing::{TempDir, write};

    fn target(key: &str, dir: PathBuf) -> Target {
        Target {
            key: key.into(),
            name: key.into(),
            app: "shop".into(),
            linter: Linter::Eslint { dir },
            env: Vec::new(),
        }
    }

    #[test]
    fn a_file_lints_in_the_deepest_project_it_is_in_and_one_eslint_does_not_read_is_left_out() {
        let root = PathBuf::from("/repo");
        let targets = [target("shop", root.join("web/shop")), target("portal", root.join("web/shop/apps/portal"))];
        let files = [
            "web/shop/apps/portal/src/a.ts".to_string(),
            "web/shop/libs/b.tsx".to_string(),
            "web/shop/apps/portal/src/a.ts".to_string(),
            "web/shop/README.md".to_string(),
            "api/Program.cs".to_string(),
        ];

        let (owned, left) = owners(&root, &targets, &files);

        assert_eq!(owned["portal"], ["web/shop/apps/portal/src/a.ts"], "once, in the deepest");
        assert_eq!(owned["shop"], ["web/shop/libs/b.tsx"]);
        assert_eq!(left, ["web/shop/README.md", "api/Program.cs"]);
    }

    #[test]
    fn a_dotnet_file_lints_in_the_solution_that_has_its_project_wherever_that_is() {
        let root = PathBuf::from("/repo");
        let solution = |key: &str, path: &str, folders: &[&str]| Target {
            linter: Linter::Dotnet {
                solution: root.join(path),
                apps: Vec::new(),
                folders: folders.iter().map(|folder| format!("/repo/{folder}")).collect(),
            },
            ..target(key, PathBuf::new())
        };
        let targets = [
            solution("shop", "build/Shop.sln", &["src/orders", "tools/gen"]),
            solution("tools", "tools/Tools.slnx", &["tools/other"]),
        ];
        let files =
            ["src/Orders/Foo.cs", "tools/Gen/Gen.cs", "tools/Other/A.cs", "src/OrdersOld/B.cs"].map(String::from);

        let (owned, left) = owners(&root, &targets, &files);

        assert_eq!(owned["shop"], ["src/Orders/Foo.cs", "tools/Gen/Gen.cs"], "outside its folder, and in another's");
        assert_eq!(owned["tools"], ["tools/Other/A.cs"]);
        assert_eq!(left, ["src/OrdersOld/B.cs"], "in no solution's project");
    }

    #[test]
    fn the_changes_since_a_base_count_what_is_committed_and_what_is_not_but_not_what_is_deleted() {
        let dir = TempDir::new("lint-changed");
        let root = dir.path();
        let run = |args: &[&str]| {
            let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
            all.extend(args);
            assert!(git(root, &all).is_some(), "git {args:?}");
        };
        run(&["init", "-q", "-b", "main"]);
        write(root.join("a.ts"), "1");
        write(root.join("gone.ts"), "1");
        run(&["add", "."]);
        run(&["commit", "-q", "-m", "one"]);
        run(&["checkout", "-q", "-b", "feature"]);
        write(root.join("b.ts"), "1");
        run(&["add", "."]);
        run(&["commit", "-q", "-m", "two"]);
        write(root.join("a.ts"), "2");
        write(root.join("new.ts"), "1");
        write(root.join("šifra 1.ts"), "1");
        std::fs::remove_file(root.join("gone.ts")).unwrap();

        assert_eq!(changed(root, "main", None).unwrap(), ["a.ts", "b.ts", "new.ts", "šifra 1.ts"]);
        assert_eq!(changed(root, "main", Some("HEAD")).unwrap(), ["b.ts"], "a head: only what's committed");
        assert!(changed(root, "nope", None).unwrap_err().contains("is nope a branch"));
    }
}
