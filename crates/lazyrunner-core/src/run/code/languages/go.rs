//! Go's side of the code map: each module (a folder with a `go.mod`, a `go.work`'s too), inside it its packages - its
//! folders - and an import is a link when a module here has that package. What only a `_test.go` imports is no link:
//! it may import what imports its package.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::plain::{Syntax, plain};
use super::{FileCache, Found, Project, Repo, Source, Use, cwd};
use crate::run::code::{Parsed, TOP_FOLDER, pattern, relative, same};
use crate::run::code_ts::normalize;
use crate::run::dependencies::read as text_of;

const MODULE_FILE: &str = "go.mod";
const CODE: &str = ".go";
const TESTS: &str = "_test.go";
/// The package of a program.
const PROGRAM: &str = "main";
/// Folders Go itself passes over, with those that start with a `_`.
const TEST_DATA: &str = "testdata";

pub fn wants(name: &str) -> bool {
    name.ends_with(CODE) || name == MODULE_FILE
}

/// What a Go file says: its package's name and its imports, which are before the rest of it.
fn parse(text: &str) -> Parsed {
    static PACKAGE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^\s*package\s+(?P<name>\w+)"));
    static IMPORT: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r#"(?m)(?:^|;)[ \t]*import\b\s*(?:\((?P<several>[^)]*)|(?P<one>(?:[\w.]+[ \t]*)?["`][^"`\n]*["`]))"#)
    });
    static PATH: LazyLock<Regex> = LazyLock::new(|| pattern(r#"["`](?P<path>[^"`\n]*)["`]"#));
    let own = plain(text, Syntax::Go);
    let mut imports = BTreeSet::new();
    for found in IMPORT.captures_iter(&own) {
        let Some(list) = found.name("several").or_else(|| found.name("one")) else { continue };
        for path in PATH.captures_iter(list.as_str()) {
            let Some(path) = path.name("path") else { continue };
            // The plain text has no strings, the file has them in the same place.
            imports.extend(text.get(list.start() + path.start()..list.start() + path.end()).map(str::to_string));
        }
    }
    Parsed {
        namespace: PACKAGE.captures(&own).map(|found| found["name"].to_string()),
        imports: imports.into_iter().map(|import| (import, false)).collect(),
        ..Parsed::default()
    }
}

/// The path a `go.mod` gives its module.
fn module_path(text: &str) -> Option<String> {
    static MODULE: LazyLock<Regex> = LazyLock::new(|| pattern(r#"(?m)^\s*module\s+["`]?(?P<path>[^\s"`]+)"#));
    MODULE.captures(text).map(|found| found["path"].to_string())
}

/// A module's name on the map: its path's last part, before a version (`shop.example/stock/v2` is stock).
fn short(path: &str) -> &str {
    let is_version = |part: &str| part.strip_prefix('v').is_some_and(|rest| rest.parse::<u32>().is_ok());
    path.rsplit('/').find(|part| !is_version(part)).unwrap_or(path)
}

/// A package's folder in its module, as an import has it.
fn package(module: &Path, folder: &Path) -> String {
    Some(relative(module, folder)).filter(|inside| !inside.is_empty()).unwrap_or_else(|| TOP_FOLDER.into())
}

/// The modules here by their paths, and which packages each has.
struct Modules {
    paths: HashMap<String, Vec<usize>>,
    packages: Vec<BTreeSet<String>>,
}

impl Modules {
    /// The module and package an import names: the longest module path it starts with, in the importing module when
    /// several have the same one.
    fn find(&self, from: usize, import: &str) -> Option<(usize, String)> {
        let ends = import.match_indices('/').map(|(at, _)| at).chain([import.len()]);
        let (end, modules) = ends.rev().find_map(|end| Some((end, self.paths.get(&import[..end])?)))?;
        let module = match modules.as_slice() {
            [only] => *only,
            several => *several.iter().find(|&&module| module == from)?,
        };
        let inside = import[end..].trim_start_matches('/');
        let package = if inside.is_empty() { TOP_FOLDER } else { inside };
        self.packages[module].contains(package).then(|| (module, package.to_string()))
    }
}

/// The folder an app runs from: the package its command names (`go run ./cmd/stock`), else its own.
fn run_from(root: &Path, app: &crate::profile::App) -> Option<PathBuf> {
    let cwd = cwd(root, app)?;
    let words = &app.command()?.run;
    let named = words.iter().filter(|word| word.starts_with("./") || word.starts_with("../"));
    let named = named.map(|word| normalize(&cwd.join(word)));
    Some(named.filter(|path| path.starts_with(root)).find(|path| path.exists()).unwrap_or(cwd))
}

pub fn read(repo: &Repo, cache: &mut FileCache) -> Found {
    let mut found = Found::default();
    let mut modules = Modules { paths: HashMap::new(), packages: Vec::new() };
    let mut by_folder: HashMap<String, usize> = HashMap::new();
    for file in repo.named(MODULE_FILE) {
        let Some((folder, path)) = file.parent().zip(text_of(file).as_deref().and_then(module_path)) else { continue };
        let at = found.projects.len();
        by_folder.insert(same(folder), at);
        let name = short(&path).to_string();
        modules.paths.entry(path).or_default().push(at);
        modules.packages.push(BTreeSet::new());
        let (folder, file) = (folder.to_path_buf(), file.clone());
        found.projects.push(Project { folder, file, name, runs: false, sources: Vec::new() });
    }
    let mut files = Vec::new();
    for file in repo.files.iter().filter(|file| file.extension().is_some_and(|extension| extension == "go")) {
        let Some(folder) = file.parent() else { continue };
        let Some(&at) = folder.ancestors().find_map(|above| by_folder.get(&same(above))) else { continue };
        let package = package(&found.projects[at].folder, folder);
        if package.split('/').any(|part| part == TEST_DATA || part.starts_with('_')) {
            continue;
        }
        let is_test = same(file).ends_with(TESTS);
        if !is_test {
            modules.packages[at].insert(package.clone());
        }
        files.push((file, at, package, is_test));
    }
    for (file, at, package, is_test) in files {
        let parsed = cache.parsed(file, parse).unwrap_or_default();
        let used = parsed.imports.iter().filter_map(|(import, _)| modules.find(at, import));
        let uses = used.map(|(module, package)| if module == at { Use::Inside(package) } else { Use::Project(module) });
        let (path, part, uses) = (file.clone(), Some(package), uses.collect());
        found.projects[at].runs |= !is_test && parsed.namespace.as_deref() == Some(PROGRAM);
        found.projects[at].sources.push(Source { path, part, is_test, uses });
    }
    found.run_from = repo.apps.iter().filter_map(|app| Some((app.key.clone(), run_from(repo.root, app)?))).collect();
    found
}

#[cfg(test)]
#[path = "go_tests.rs"]
mod tests;
