//! Python's side of the code map: each folder with a `pyproject.toml` that names a project, and under the folder of an
//! app without one its packages (`__init__.py`), the rest of its files together. Inside a project its modules, a
//! folder's files as one but for those right in its top package. An import is a link when the module it names is
//! there: in the same project or folder, else a package only one other project has.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::plain::{Syntax, plain};
use super::{FileCache, Found, Project, Repo, Source, Use, cwd};
use crate::run::code::{Parsed, pattern, relative, same};
use crate::run::dependencies::{read as text_of, toml};

const PROJECT_FILE: &str = "pyproject.toml";
const PACKAGE: &str = "__init__";
const PACKAGE_FILE: &str = "__init__.py";
/// What makes a project one that runs: `python -m shop`, Django's.
const RUNS: [&str; 2] = ["__main__", "manage"];
const TESTS: [&str; 2] = ["tests", "test"];
const SOURCES: &str = "src";
/// Between a `from`'s module and a name it takes from it.
const NAMED: char = ':';

pub fn wants(name: &str) -> bool {
    name.ends_with(".py") || name == PROJECT_FILE
}

/// What a Python file says: each module it imports, and for `from a import b` each name with it (`a:b`), which is a
/// module of `a`'s or something in it.
fn parse(text: &str) -> Parsed {
    static IMPORT: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?m)(?:^|[;:])[ \t]*(?:from[ \t]*(?P<from>\.*[ \t]*[\w.]*)[ \t]*\bimport\b[ \t]*(?:\((?P<within>[^)]*)|(?P<names>[^\n;]+))|import[ \t]+(?P<modules>[^\n;]+))",
        )
    });
    let own = plain(text, Syntax::Python).replace("\\\r\n", "   ").replace("\\\n", "  ");
    let named = |list: &str| -> Vec<String> {
        list.split(',').filter_map(|item| item.split_whitespace().next()).map(str::to_string).collect()
    };
    let mut imports = BTreeSet::new();
    for found in IMPORT.captures_iter(&own) {
        if let Some(modules) = found.name("modules") {
            imports.extend(named(modules.as_str()));
            continue;
        }
        let from: String = found["from"].split_whitespace().collect();
        let names = found.name("within").or_else(|| found.name("names")).map_or("", |names| names.as_str());
        imports.extend(named(names).iter().map(|name| format!("{from}{NAMED}{name}")));
    }
    Parsed { imports: imports.into_iter().map(|import| (import, false)).collect(), ..Parsed::default() }
}

/// Where imports start from: a `pyproject.toml`'s folder, or an app's.
struct Home {
    folder: PathBuf,
    /// The project a `pyproject.toml` names; none for an app's folder without one.
    project: Option<Named>,
    /// The apps run here.
    apps: Vec<String>,
    /// Their commands' words, for the package one names: `payments` of `payments.main:app`.
    started: HashSet<String>,
    /// Its modules by their names, each its place among the [`Module`]s.
    modules: HashMap<String, usize>,
}

struct Named {
    name: String,
    has_scripts: bool,
}

/// The project a `pyproject.toml` names, else its folder's; none when it only sets up tools (a linter's).
fn named(file: &Path) -> Option<Named> {
    let entries = toml::entries(&text_of(file)?);
    let is_project = |table: &str| ["project", "tool.poetry"].contains(&table);
    let has = |table: &str| entries.iter().any(|entry| entry.table == table);
    if !entries.iter().any(|entry| is_project(&entry.table)) && !has("build-system") {
        return None;
    }
    let own = entries.iter().find(|entry| is_project(&entry.table) && entry.key == "name");
    let folder = || file.parent().map(folder_name).unwrap_or_default();
    let name = own.and_then(|entry| toml::texts(&entry.value).next().map(str::to_string)).unwrap_or_else(folder);
    Some(Named { name, has_scripts: has("project.scripts") || has("tool.poetry.scripts") })
}

fn folder_name(folder: &Path) -> String {
    folder.file_name().map_or(String::new(), |name| name.to_string_lossy().into_owned())
}

/// A file of a home's, and where it is among the modules.
struct Module<'a> {
    path: &'a PathBuf,
    home: usize,
    /// `["shop", "cart", "rate"]`; a package's own file has its package's.
    names: Vec<String>,
    is_package: bool,
    /// How many of its names lead to its top package; none when it's in no package.
    top: usize,
    project: usize,
}

impl Module<'_> {
    fn is_test(&self) -> bool {
        let last = self.names.last().map_or("", String::as_str);
        self.names.iter().any(|name| TESTS.contains(&name.as_str()))
            || last.starts_with("test_")
            || last.ends_with("_test")
            || last == "conftest"
    }

    /// The part it's in: itself when it's a package or right in the top one, else its folder. The tests are one.
    fn part(&self) -> String {
        let names = match self.names.as_slice() {
            [first, ..] if TESTS.contains(&first.as_str()) => &self.names[..1],
            names if self.is_package || names.len() <= self.top.max(1) + 1 => names,
            names => &names[..names.len() - 1],
        };
        names.join(".")
    }

    /// The package a relative import starts from: `dots` 1 its own, 2 the one around it.
    fn package(&self, dots: usize) -> Option<&[String]> {
        let own = self.names.len() - usize::from(!self.is_package);
        Some(&self.names[..(own + 1).checked_sub(dots)?])
    }
}

fn homes(repo: &Repo) -> Vec<Home> {
    let home = |folder: PathBuf, project| Home {
        folder,
        project,
        apps: Vec::new(),
        started: HashSet::new(),
        modules: HashMap::new(),
    };
    let mut homes: Vec<Home> = repo
        .named(PROJECT_FILE)
        .filter_map(|file| Some(home(file.parent()?.to_path_buf(), Some(named(file)?))))
        .collect();
    let projects = homes.len();
    for app in &repo.apps {
        let Some(folder) = cwd(repo.root, app) else { continue };
        if homes[..projects].iter().any(|home| folder.starts_with(&home.folder)) {
            continue;
        }
        let at = homes.iter().position(|home| home.folder == folder).unwrap_or_else(|| {
            homes.push(home(folder, None));
            homes.len() - 1
        });
        homes[at].apps.push(app.key.clone());
        let words = app.command().into_iter().flat_map(|command| &command.run);
        homes[at].started.extend(words.flat_map(|word| word.split(['.', ':', '/', '\\'])).map(str::to_string));
    }
    homes
}

/// Every Python file of a home's, as the module it is.
fn modules<'a>(repo: &'a Repo, homes: &[Home]) -> Vec<Module<'a>> {
    let packages: HashSet<PathBuf> =
        repo.named(PACKAGE_FILE).filter_map(|file| file.parent().map(Path::to_path_buf)).collect();
    let by_folder: HashMap<String, usize> =
        homes.iter().enumerate().map(|(at, home)| (same(&home.folder), at)).collect();
    let mut found = Vec::new();
    for path in repo.files.iter().filter(|file| file.extension().is_some_and(|extension| extension == "py")) {
        let Some(home) = path.ancestors().skip(1).find_map(|folder| by_folder.get(&same(folder)).copied()) else {
            continue;
        };
        let mut start = homes[home].folder.clone();
        let sources = start.join(SOURCES);
        if path.starts_with(&sources) && !packages.contains(&sources) {
            start = sources;
        }
        let inside = relative(&start, path);
        let mut names: Vec<String> = inside.trim_end_matches(".py").split('/').map(str::to_string).collect();
        let is_package = names.len() > 1 && names.last().is_some_and(|name| name == PACKAGE);
        if is_package {
            names.pop();
        }
        let mut folder = start;
        let top = names.iter().position(|name| {
            folder.push(name);
            packages.contains(&folder)
        });
        found.push(Module { path, home, names, is_package, top: top.map_or(0, |at| at + 1), project: 0 });
    }
    found
}

/// The projects: a home's whole, or without a `pyproject.toml` each top package of it and the files outside them.
fn projects(homes: &[Home], modules: &mut [Module], found: &mut Found) {
    let mut made: HashMap<(usize, Vec<String>), usize> = HashMap::new();
    for module in modules {
        let home = &homes[module.home];
        let package = if home.project.is_some() { Vec::new() } else { module.names[..module.top].to_vec() };
        let key = (module.home, package);
        if let Some(&project) = made.get(&key) {
            module.project = project;
            continue;
        }
        module.project = found.projects.len();
        found.owned.extend(home.apps.iter().map(|app| (app.clone(), module.project)));
        let project = match (&home.project, key.1.last()) {
            (Some(Named { name, has_scripts }), _) => {
                let file = home.folder.join(PROJECT_FILE);
                Project { folder: home.folder.clone(), file, name: name.clone(), runs: *has_scripts, sources: vec![] }
            }
            (None, Some(name)) => {
                let above = module.names.len() - module.top + usize::from(module.is_package);
                let folder = module.path.ancestors().nth(above).unwrap_or(&home.folder).to_path_buf();
                let runs = home.started.contains(name);
                Project { file: folder.join(PACKAGE_FILE), folder, name: name.clone(), runs, sources: vec![] }
            }
            (None, None) => {
                let folder = home.folder.clone();
                Project { file: folder.clone(), name: folder_name(&folder), folder, runs: true, sources: vec![] }
            }
        };
        found.projects.push(project);
        made.insert(key, module.project);
    }
}

/// Finds the module an import names.
struct Resolver<'a> {
    homes: &'a [Home],
    modules: &'a [Module<'a>],
    /// The packages a `pyproject.toml`'s project gives the others, by name; none for one that several have.
    shared: HashMap<String, Option<usize>>,
}

impl<'a> Resolver<'a> {
    fn new(homes: &'a [Home], modules: &'a [Module<'a>]) -> Self {
        let mut shared: HashMap<String, Option<usize>> = HashMap::new();
        for (at, module) in modules.iter().enumerate() {
            let is_given = homes[module.home].project.is_some() && (module.is_package || module.names.len() > 1);
            if is_given && !module.is_test() {
                shared.entry(module.names.join(".")).and_modify(|known| *known = None).or_insert(Some(at));
            }
        }
        Self { homes, modules, shared }
    }

    /// A module by its full name, as `from` would find it.
    fn module(&self, from: &Module, name: &str) -> Option<&'a Module<'a>> {
        let own = &self.homes[from.home].modules;
        let beside = || {
            // A script finds what's in its own folder.
            let folder = &from.names[..from.names.len() - 1];
            if from.top > 0 || folder.is_empty() {
                return None;
            }
            own.get(&format!("{}.{name}", folder.join(".")))
        };
        let at = own.get(name).or_else(beside).copied().or_else(|| self.shared.get(name).copied().flatten())?;
        self.modules.get(at)
    }

    fn import(&self, from: &Module, import: &str) -> Option<&'a Module<'a>> {
        let (module, name) = import.split_once(NAMED).unwrap_or((import, ""));
        let plain = module.trim_start_matches('.');
        let dots = module.len() - plain.len();
        let module = match dots {
            0 => plain.to_string(),
            _ => {
                let package = from.package(dots)?;
                let names = package.iter().map(String::as_str).chain(Some(plain).filter(|plain| !plain.is_empty()));
                names.collect::<Vec<_>>().join(".")
            }
        };
        let own = |name: &str| match dots {
            0 => self.module(from, name),
            _ => self.homes[from.home].modules.get(name).and_then(|&at| self.modules.get(at)),
        };
        let inner = if module.is_empty() { name.to_string() } else { format!("{module}.{name}") };
        Some(name).filter(|name| !name.is_empty()).and_then(|_| own(&inner)).or_else(|| own(&module))
    }
}

pub fn read(repo: &Repo, cache: &mut FileCache) -> Found {
    let mut homes = homes(repo);
    let mut found = Found::default();
    let mut modules = modules(repo, &homes);
    projects(&homes, &mut modules, &mut found);
    for (at, module) in modules.iter().enumerate() {
        homes[module.home].modules.entry(module.names.join(".")).or_insert(at);
    }
    let resolver = Resolver::new(&homes, &modules);
    for module in &modules {
        let parsed = cache.parsed(module.path, parse).unwrap_or_default();
        let used = parsed.imports.iter().filter_map(|(import, _)| resolver.import(module, import));
        let uses = used
            .map(|used| match used.project == module.project {
                true => Use::Inside(used.part()),
                false => Use::Project(used.project),
            })
            .collect();
        let project = &mut found.projects[module.project];
        project.runs |= module.names.last().is_some_and(|name| RUNS.contains(&name.as_str()));
        let (part, is_test) = (Some(module.part()), module.is_test());
        project.sources.push(Source { path: module.path.clone(), part, is_test, uses });
    }
    let run_from = repo.apps.iter().filter_map(|app| Some((app.key.clone(), cwd(repo.root, app)?)));
    found.run_from = run_from.filter(|(app, _)| !found.owned.iter().any(|(own, _)| own == app)).collect();
    found
}

#[cfg(test)]
#[path = "python_tests.rs"]
mod tests;
