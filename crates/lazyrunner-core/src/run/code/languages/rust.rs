//! Rust's side of the code map: the crates of the workspace each app is in, with those they name by a path, linked by
//! those paths. Inside a crate its modules - a folder's files as one, but for those right in `src` - and its programs,
//! tests and examples; a `use` of the crate's own modules or of another crate here is a link. What only tests need is
//! none: a crate's tests may use what uses the crate.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::rust_uses::{BETWEEN, CRATE, SELF, SUPER, parse};
use super::{FileCache, Found, OfBuild, Project, Repo, Source, Use, cwd};
use crate::run::code::{Parsed, pattern, relative, same};
use crate::run::code_ts::normalize;
use crate::run::dependencies::{read as text_of, toml};

const MANIFEST: &str = "Cargo.toml";
const CODE: &str = ".rs";
const SOURCES: &str = "src";
const LIBRARY: &str = "lib";
const PROGRAM: &str = "main";
const MODULE: &str = "mod";
/// Where a crate's other programs are (`src/bin`).
const PROGRAMS: &str = "bin";
/// A crate's folders that aren't in the crate itself, and are only for working on it.
const BESIDE: [&str; 3] = ["tests", "benches", "examples"];
/// How a run names the crate or the program it's of.
const PACKAGE_WORDS: [&str; 2] = ["-p", "--package"];
const PROGRAM_WORD: &str = "--bin";
const MANIFEST_WORD: &str = "--manifest-path";

pub fn wants(name: &str) -> bool {
    name.ends_with(CODE) || name == MANIFEST
}

/// A crate another names: by which name its code uses it, where it is, and whether only its tests need it.
struct Dependency {
    name: String,
    folder: PathBuf,
    is_renamed: bool,
    is_for_tests: bool,
}

/// A `Cargo.toml`.
struct Manifest {
    folder: PathBuf,
    entries: Vec<toml::Entry>,
}

/// One text of an inline table: `path` of `{ path = "../core", features = ["x"] }`.
fn field(value: &str, name: &str) -> Option<String> {
    static FIELD: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r#"(?:[{,]\s*)(?P<name>[\w-]+)\s*=\s*(?:"(?P<text>[^"]*)"|'(?P<literal>[^']*)'|(?P<word>\w+))"#)
    });
    let found = FIELD.captures_iter(value).find(|found| &found["name"] == name)?;
    let text = found.name("text").or_else(|| found.name("literal")).or_else(|| found.name("word"))?;
    Some(text.as_str().to_string())
}

/// A dependency as its table has it, whichever way it's written: `core = { path = "../core" }`, `core.path = "…"` or
/// `[dependencies.core]`.
#[derive(Default)]
struct Written {
    path: Option<String>,
    package: Option<String>,
    is_workspaces: bool,
}

impl Manifest {
    fn read(file: &Path) -> Option<Self> {
        let folder = file.parent()?.to_path_buf();
        Some(Self { folder, entries: toml::entries(&text_of(file)?) })
    }

    fn text(&self, table: &str, key: &str) -> Option<&str> {
        let entry = self.entries.iter().find(|entry| entry.table == table && entry.key == key)?;
        toml::texts(&entry.value).next()
    }

    fn name(&self) -> Option<&str> {
        self.text("package", "name")
    }

    fn has(&self, table: &str) -> bool {
        self.entries.iter().any(|entry| entry.table == table || entry.table.starts_with(&format!("{table}.")))
    }

    /// The dependencies of a kind (`dependencies`, `dev-dependencies`), a target's too, by their names.
    fn written(&self, kind: &str) -> Vec<(String, Written)> {
        let mut found: Vec<(String, Written)> = Vec::new();
        let mut places: HashMap<String, usize> = HashMap::new();
        for entry in &self.entries {
            let table = match entry.table.strip_prefix("target.") {
                Some(target) => target.rfind(&format!(".{kind}")).map_or("", |at| &target[at + 1..]),
                None => &entry.table,
            };
            let Some(rest) = table.strip_prefix(kind) else { continue };
            let (name, key) = match rest.strip_prefix('.') {
                Some(name) => (name.trim_matches(['"', '\'']), Some(entry.key.as_str())),
                None if !rest.is_empty() => continue,
                None => match entry.key.split_once('.') {
                    Some((name, key)) => (name, Some(key)),
                    None => (entry.key.as_str(), None),
                },
            };
            let at = *places.entry(name.to_string()).or_insert_with(|| {
                found.push((name.to_string(), Written::default()));
                found.len() - 1
            });
            let own = |wanted: &str| match key {
                Some(key) if key == wanted => {
                    Some(toml::texts(&entry.value).next().unwrap_or(&entry.value).to_string())
                }
                Some(_) => None,
                None => field(&entry.value, wanted),
            };
            let known = &mut found[at].1;
            known.path = known.path.take().or_else(|| own("path"));
            known.package = known.package.take().or_else(|| own("package"));
            known.is_workspaces |= own("workspace").is_some_and(|value| value == "true");
        }
        found
    }

    /// The crates here it names, `workspace` being the one it's in.
    fn dependencies(&self, workspace: Option<&Manifest>) -> Vec<Dependency> {
        let shared: HashMap<String, Written> =
            workspace.map(|workspace| workspace.written("workspace.dependencies")).into_iter().flatten().collect();
        let mut found = Vec::new();
        for (kind, is_for_tests) in [("dependencies", false), ("build-dependencies", false), ("dev-dependencies", true)]
        {
            for (name, written) in self.written(kind) {
                let (from, written) = match (written.is_workspaces, workspace, shared.get(&name)) {
                    (true, Some(workspace), Some(shared)) => (&workspace.folder, shared),
                    (true, ..) => continue,
                    _ => (&self.folder, &written),
                };
                let Some(path) = &written.path else { continue };
                let folder = normalize(&from.join(path));
                found.push(Dependency { name, folder, is_renamed: written.package.is_some(), is_for_tests });
            }
        }
        found
    }
}

/// A workspace's `members` or `exclude` against a folder in it: `crates/*`.
fn is_among(patterns: &str, folder: &str) -> bool {
    toml::texts(patterns).any(|member| {
        let parts: Vec<String> = member
            .trim_start_matches("./")
            .trim_end_matches('/')
            .split('/')
            .map(|part| {
                if part == "**" {
                    ".*".into()
                } else {
                    regex::escape(part).replace(r"\*", "[^/]*").replace(r"\?", "[^/]")
                }
            })
            .collect();
        Regex::new(&format!("^{}$", parts.join("/"))).is_ok_and(|member| member.is_match(folder))
    })
}

/// The crates' manifests here by their folders, and those the map has.
struct Crates {
    manifests: Vec<Manifest>,
    by_folder: HashMap<String, usize>,
}

impl Crates {
    fn of(repo: &Repo) -> Self {
        let manifests: Vec<Manifest> = repo.named(MANIFEST).filter_map(|file| Manifest::read(file)).collect();
        let by_folder = manifests.iter().enumerate().map(|(at, manifest)| (same(&manifest.folder), at)).collect();
        Self { manifests, by_folder }
    }

    fn at(&self, folder: &Path) -> Option<usize> {
        self.by_folder.get(&same(folder)).copied()
    }

    /// The workspace a folder is in: the nearest one at or above it that has it.
    fn workspace(&self, folder: &Path) -> Option<usize> {
        let is_one = |at: &usize| self.manifests[*at].has("workspace");
        let at = folder.ancestors().filter_map(|above| self.at(above)).find(is_one)?;
        let excluded =
            self.manifests[at].entries.iter().find(|entry| entry.table == "workspace" && entry.key == "exclude");
        let inside = relative(&self.manifests[at].folder, folder);
        let mut above = inside.match_indices('/').map(|(end, _)| &inside[..end]).chain([inside.as_str()]);
        let is_out = excluded.is_some_and(|excluded| above.any(|folder| is_among(&excluded.value, folder)));
        (!is_out).then_some(at)
    }

    /// The crates of the workspace a folder is in, or the crate it's in.
    fn around(&self, folder: &Path) -> Vec<usize> {
        let nearest = folder.ancestors().find_map(|above| self.at(above));
        let Some(workspace) = self.workspace(folder) else {
            // Run from above every crate: all under it.
            let under = || (0..self.manifests.len()).filter(|&at| self.manifests[at].folder.starts_with(folder));
            return nearest.map_or_else(|| under().collect(), |nearest| vec![nearest]);
        };
        let root = &self.manifests[workspace];
        let members = root.entries.iter().find(|entry| entry.table == "workspace" && entry.key == "members");
        let is_member = |at: &usize| {
            let folder = &self.manifests[*at].folder;
            let is_listed = members.is_some_and(|members| is_among(&members.value, &relative(&root.folder, folder)));
            folder.starts_with(&root.folder)
                && self.workspace(folder) == Some(workspace)
                && (is_listed || *at == workspace)
        };
        let mut found: Vec<usize> = (0..self.manifests.len()).filter(is_member).collect();
        found.extend(nearest.filter(|nearest| !found.contains(nearest)));
        found
    }

    /// The crates around the apps.
    fn of_apps(&self, repo: &Repo) -> VecDeque<usize> {
        let folders = repo.apps.iter().filter_map(|app| cwd(repo.root, app));
        folders.flat_map(|folder| self.around(&folder)).collect()
    }

    /// The crates `cargo build` picks in a folder: a workspace's default members or all of them, else the one crate.
    fn picked(&self, folder: &Path) -> VecDeque<usize> {
        let Some(nearest) = folder.ancestors().find_map(|above| self.at(above)) else { return VecDeque::new() };
        let root = &self.manifests[nearest];
        let default = root.entries.iter().find(|entry| entry.table == "workspace" && entry.key == "default-members");
        match default {
            Some(default) => {
                let is_one =
                    |at: &usize| is_among(&default.value, &relative(&root.folder, &self.manifests[*at].folder));
                self.around(&root.folder).into_iter().filter(is_one).collect()
            }
            None if root.name().is_some() => VecDeque::from([nearest]),
            None => self.around(&root.folder).into(),
        }
    }

    /// The crates in `queue`, and those they name by a path, and so on; each with the crates it names.
    fn used(&self, mut queue: VecDeque<usize>) -> Vec<(usize, Vec<Dependency>)> {
        let mut seen: HashSet<usize> = HashSet::new();
        let mut found = Vec::new();
        while let Some(at) = queue.pop_front() {
            let manifest = &self.manifests[at];
            if manifest.name().is_none() || !seen.insert(at) {
                continue;
            }
            let workspace = self.workspace(&manifest.folder).map(|workspace| &self.manifests[workspace]);
            let named = manifest.dependencies(workspace);
            queue.extend(named.iter().filter_map(|named| self.at(&named.folder)));
            found.push((at, named));
        }
        found
    }
}

/// A crate's name as its code has it.
fn in_code(name: &str) -> String {
    name.replace('-', "_")
}

/// A crate on the map: where its own modules start, and the crates its code can use, by their names in it.
struct Crate {
    sources: PathBuf,
    name: String,
    modules: HashMap<String, String>,
    names: HashMap<String, (usize, bool)>,
}

/// A source file: its crate, its module there (none for a file beside the crate's own), its part.
struct Read {
    path: PathBuf,
    at: usize,
    module: Option<Vec<String>>,
    beside: Option<String>,
    is_test: bool,
    parsed: Parsed,
}

/// A file's module by where it is under `src`: `cart/rate.rs` and `cart/rate/mod.rs` are cart::rate, `lib.rs` the
/// crate itself. `Err` for one that's another program's or beside `src`: the folder it's in.
fn module(sources: &Path, folder: &Path, file: &Path) -> Result<Vec<String>, String> {
    let inside = |from: &Path| -> Vec<String> {
        relative(from, file).trim_end_matches(CODE).split('/').map(str::to_string).collect()
    };
    let first = inside(folder).swap_remove(0);
    if !file.starts_with(sources) || BESIDE.contains(&first.as_str()) {
        return Err(first);
    }
    let mut names = inside(sources);
    match names.as_slice() {
        [first, _, ..] if first == PROGRAMS => return Err(PROGRAMS.into()),
        [only] if only == LIBRARY || only == PROGRAM => return Ok(Vec::new()),
        [.., last] if last == MODULE => {
            names.pop();
        }
        _ => {}
    }
    Ok(names)
}

/// Modules a `#[path]` puts elsewhere than their file says, and those only the tests have, with all under them.
fn as_declared(files: &mut [Read]) {
    let by_path: HashMap<String, usize> = files.iter().enumerate().map(|(at, file)| (same(&file.path), at)).collect();
    let mut tests: HashSet<(usize, Vec<String>)> = HashSet::new();
    for at in 0..files.len() {
        let Some(module) = files[at].module.clone() else { continue };
        for declared in std::mem::take(&mut files[at].parsed.declared) {
            let own: Vec<String> = module.iter().cloned().chain([declared.name]).collect();
            if declared.is_test {
                tests.insert((files[at].at, own.clone()));
            }
            let folder = files[at].path.parent().unwrap_or(Path::new(""));
            let elsewhere = declared.path.map(|path| normalize(&folder.join(path)));
            if let Some(&other) = elsewhere.and_then(|path| by_path.get(&same(&path))) {
                files[other].module = Some(own);
            }
        }
    }
    for file in files {
        let module = file.module.as_deref().unwrap_or_default();
        file.is_test |= (1..=module.len()).any(|end| tests.contains(&(file.at, module[..end].to_vec())));
    }
}

/// The part a module is in: itself when it's right in the crate or has others in it, else the one around it.
fn part(module: &[String], around: &HashSet<Vec<String>>) -> String {
    let kept = if module.len() <= 1 || around.contains(module) { module } else { &module[..module.len() - 1] };
    kept.join(BETWEEN)
}

impl Crate {
    fn of(manifest: &Manifest) -> Self {
        let name = manifest.text(LIBRARY, "name").map(str::to_string);
        let start = manifest.text(LIBRARY, "path").map(|path| normalize(&manifest.folder.join(path)));
        let start = start.and_then(|path| path.parent().map(Path::to_path_buf));
        Self {
            sources: start.filter(|start| start.starts_with(&manifest.folder)).unwrap_or(manifest.folder.join(SOURCES)),
            name: name.unwrap_or_else(|| in_code(manifest.name().unwrap_or_default())),
            modules: HashMap::new(),
            names: HashMap::new(),
        }
    }

    /// The part of its own a path from the crate itself is in: the module it names, or the one that has what it names.
    fn own(&self, names: &[&str]) -> Option<&String> {
        (0..=names.len()).rev().find_map(|end| self.modules.get(&names[..end].join(BETWEEN)))
    }

    /// What a `use` of a file here names, when it's this crate's or another's here; `beside` files see only names.
    fn find(&self, file: &Read, import: &str) -> Option<Use> {
        let names: Vec<&str> = import.trim_start_matches(BETWEEN).split(BETWEEN).collect();
        let inside = |names: &[&str]| self.own(names).cloned().map(Use::Inside);
        let from = |module: &[String]| {
            let ups = names.iter().take_while(|name| **name == SUPER).count();
            let rest = &names[ups.max(usize::from(names[0] == SELF))..];
            let kept = &module[..module.len().checked_sub(ups)?];
            inside(&kept.iter().map(String::as_str).chain(rest.iter().copied()).collect::<Vec<_>>())
        };
        match (names[0], &file.module) {
            (CRATE, Some(_)) => inside(&names[1..]),
            (SELF | SUPER, Some(module)) => from(module),
            (CRATE | SELF | SUPER, None) => None,
            (first, module) => {
                let own_child = module.as_ref().filter(|_| !import.starts_with(BETWEEN)).and_then(|module| {
                    let child: Vec<&str> = module.iter().map(String::as_str).chain([first]).collect();
                    let is_module = self.modules.contains_key(&child.join(BETWEEN));
                    is_module.then(|| from(module))?
                });
                let other = || {
                    let (at, is_for_tests) = self.names.get(first)?;
                    (!is_for_tests || file.is_test).then_some(Use::Project(*at))
                };
                let whole = || (first == self.name).then(|| inside(&names[1..]))?;
                own_child.or_else(other).or_else(whole)
            }
        }
    }
}

/// The folder an app runs from: the crate its command names, else its own.
fn run_from(root: &Path, app: &crate::profile::App, crates: &Crates, used: &[usize]) -> Option<PathBuf> {
    let cwd = cwd(root, app)?;
    let words = &app.command()?.run;
    let after = |wanted: &[&str]| {
        words.iter().enumerate().find_map(|(at, word)| {
            let (name, value) = word.split_once('=').map_or((word.as_str(), None), |(name, value)| (name, Some(value)));
            wanted.contains(&name).then(|| value.or_else(|| words.get(at + 1).map(String::as_str)))?
        })
    };
    let folder = |at: &usize| crates.manifests[*at].folder.clone();
    let named = |name: &str| used.iter().find(|&&at| crates.manifests[at].name() == Some(name)).map(folder);
    let program = |name: &str| {
        let has = |at: &&usize| {
            let manifest = &crates.manifests[**at];
            let file = manifest.folder.join(SOURCES).join(PROGRAMS).join(name);
            let is_listed = manifest.entries.iter().any(|entry| {
                entry.table == PROGRAMS && entry.key == "name" && toml::texts(&entry.value).any(|own| own == name)
            });
            is_listed || file.is_dir() || file.with_extension("rs").is_file()
        };
        named(name).or_else(|| used.iter().find(has).map(folder))
    };
    let by_package = after(&PACKAGE_WORDS).and_then(named);
    let by_manifest =
        after(&[MANIFEST_WORD]).and_then(|file| normalize(&cwd.join(file)).parent().map(Path::to_path_buf));
    let by_manifest = by_manifest.filter(|folder| folder.starts_with(root));
    by_package.or(by_manifest).or_else(|| after(&[PROGRAM_WORD]).and_then(program)).or(Some(cwd))
}

pub fn read(repo: &Repo, cache: &mut FileCache) -> Found {
    let manifests = Crates::of(repo);
    let used = manifests.used(manifests.of_apps(repo));
    let places: HashMap<usize, usize> = used.iter().enumerate().map(|(place, (at, _))| (*at, place)).collect();
    let mut found = Found::default();
    let mut crates = Vec::new();
    for (at, _) in &used {
        let manifest = &manifests.manifests[*at];
        crates.push(Crate::of(manifest));
        found.projects.push(Project {
            folder: manifest.folder.clone(),
            file: manifest.folder.join(MANIFEST),
            name: manifest.name().unwrap_or_default().to_string(),
            runs: manifest.has(PROGRAMS),
            sources: Vec::new(),
        });
    }
    for (place, (_, named)) in used.iter().enumerate() {
        for named in named {
            let Some(&to) = manifests.at(&named.folder).and_then(|at| places.get(&at)) else { continue };
            let library = if named.is_renamed { in_code(&named.name) } else { crates[to].name.clone() };
            let known = crates[place].names.entry(library).or_insert((to, named.is_for_tests));
            known.1 &= named.is_for_tests;
            if !named.is_for_tests {
                found.references.insert((place, to));
            }
        }
    }
    let mut files = files(repo, &manifests, &places, &crates, cache);
    as_declared(&mut files);
    let parts = parts(&files, &mut crates);
    for (file, part) in files.into_iter().zip(parts) {
        let own = &crates[file.at];
        let uses: BTreeSet<Use> =
            file.parsed.imports.iter().filter_map(|(import, _)| own.find(&file, import)).collect();
        let project = &mut found.projects[file.at];
        let is_program = part.as_deref() == Some(PROGRAMS) || file.path == own.sources.join("main.rs");
        project.runs |= is_program;
        project.sources.push(Source { path: file.path, part, is_test: file.is_test, uses });
    }
    let used: Vec<usize> = used.iter().map(|(at, _)| *at).collect();
    let run_from = |app: &&crate::profile::App| Some((app.key.clone(), run_from(repo.root, app, &manifests, &used)?));
    found.run_from = repo.apps.iter().filter_map(run_from).collect();
    found
}

/// The folders `patterns` (a workspace's `members`) name under `folder`.
fn members(folder: &Path, patterns: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for pattern in toml::texts(patterns) {
        let mut folders = vec![folder.to_path_buf()];
        for name in pattern.split('/').filter(|name| !name.is_empty() && *name != ".") {
            let fits = |own: &Path| {
                own.file_name().is_some_and(|own| is_among(&format!("\"{name}\""), &own.to_string_lossy()))
            };
            folders = match name.contains(['*', '?']) {
                true => {
                    let inside = folders.iter().filter_map(|folder| std::fs::read_dir(folder).ok()).flatten().flatten();
                    inside.map(|entry| entry.path()).filter(|own| fits(own) && own.is_dir()).collect()
                }
                false => folders.into_iter().map(|folder| folder.join(name)).collect(),
            };
        }
        found.extend(folders);
    }
    found
}

/// The manifests a build in `folder` can read, without looking through the repo: those at and above it, their
/// workspaces' members, and the crates they name by a path.
fn manifests_of(root: &Path, folder: &Path) -> Vec<PathBuf> {
    let mut queue: VecDeque<PathBuf> =
        folder.ancestors().take_while(|above| above.starts_with(root)).map(Path::to_path_buf).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut found = Vec::new();
    while let Some(folder) = queue.pop_front() {
        let folder = normalize(&folder);
        let file = folder.join(MANIFEST);
        if !folder.starts_with(root) || !seen.insert(same(&folder)) {
            continue;
        }
        let Some(manifest) = Manifest::read(&file) else { continue };
        let listed = manifest.entries.iter().filter(|entry| entry.table == "workspace" && entry.key == "members");
        queue.extend(listed.flat_map(|entry| members(&folder, &entry.value)));
        for kind in ["dependencies", "build-dependencies", "workspace.dependencies"] {
            queue.extend(manifest.written(kind).into_iter().filter_map(|(_, named)| Some(folder.join(named.path?))));
        }
        found.push(file);
    }
    found
}

/// The crates a build in `folder` compiles, with the crates here each needs: what only their tests need isn't built.
pub fn built(root: &Path, folder: &Path, every: bool) -> OfBuild {
    let repo = Repo { root, files: manifests_of(root, folder), apps: Vec::new() };
    let crates = Crates::of(&repo);
    let picked = if every { crates.around(folder).into() } else { crates.picked(folder) };
    let named: HashMap<usize, Vec<usize>> = (crates.used(picked.clone()).into_iter())
        .map(|(at, named)| {
            let needed = named.iter().filter(|named| !named.is_for_tests);
            (at, needed.filter_map(|named| crates.at(&named.folder)).collect())
        })
        .collect();
    let picked = picked.into_iter().filter(|at| named.contains_key(at)).collect();
    let needs = |at: usize| -> Vec<usize> {
        named.get(&at).into_iter().flatten().filter(|at| named.contains_key(at)).copied().collect()
    };
    let all = super::with_needed(picked, &needs);
    let place = |at: usize| all.iter().position(|&own| own == at);
    let mut references = BTreeSet::new();
    for (from, &at) in all.iter().enumerate() {
        references.extend(needs(at).into_iter().filter_map(place).map(|to| (from, to)));
    }
    let project = |&at: &usize| {
        let manifest = &crates.manifests[at];
        let sources = manifest.folder.join(SOURCES);
        Project {
            folder: manifest.folder.clone(),
            file: manifest.folder.join(MANIFEST),
            name: manifest.name().unwrap_or_default().to_string(),
            runs: manifest.has(PROGRAMS) || sources.join("main.rs").is_file() || sources.join(PROGRAMS).is_dir(),
            sources: Vec::new(),
        }
    };
    let ids = all.iter().map(|&at| crates.manifests[at].name().unwrap_or_default().to_string()).collect();
    (all.iter().map(project).collect(), ids, references)
}

/// The part each file is in, and in `crates` which part a module is.
fn parts(files: &[Read], crates: &mut [Crate]) -> Vec<Option<String>> {
    let mut around: Vec<HashSet<Vec<String>>> = crates.iter().map(|_| HashSet::new()).collect();
    for file in files {
        let module = file.module.as_deref().unwrap_or_default();
        around[file.at].extend((1..module.len()).map(|end| module[..end].to_vec()));
    }
    let parts: Vec<Option<String>> = files.iter().map(|file| file_part(file, &around[file.at])).collect();
    for (file, part) in files.iter().zip(&parts) {
        let (Some(module), Some(part)) = (&file.module, part) else { continue };
        let known = crates[file.at].modules.entry(module.join(BETWEEN)).or_insert_with(|| part.clone());
        // The crate itself is its library, or its program when it has none.
        if part == LIBRARY {
            known.clone_from(part);
        }
    }
    parts
}

/// The name of the part a file is in: its module's, `lib` or `main` for the crate itself, else the folder beside.
fn file_part(file: &Read, around: &HashSet<Vec<String>>) -> Option<String> {
    let own = || file.path.file_stem().map(|stem| stem.to_string_lossy().into_owned());
    match &file.module {
        Some(module) if module.is_empty() => own(),
        Some(module) => Some(part(module, around)),
        None => file.beside.clone(),
    }
}

/// The source files of the crates the map has.
fn files(
    repo: &Repo,
    manifests: &Crates,
    places: &HashMap<usize, usize>,
    crates: &[Crate],
    cache: &mut FileCache,
) -> Vec<Read> {
    let mut found = Vec::new();
    for path in repo.files.iter().filter(|file| file.extension().is_some_and(|extension| extension == "rs")) {
        let Some(manifest) = path.ancestors().skip(1).find_map(|folder| manifests.at(folder)) else { continue };
        let Some(&at) = places.get(&manifest) else { continue };
        let (module, beside) = match module(&crates[at].sources, &manifests.manifests[manifest].folder, path) {
            Ok(module) => (Some(module), None),
            Err(beside) => (None, Some(beside)),
        };
        let is_test = beside.as_deref().is_some_and(|beside| BESIDE.contains(&beside));
        let parsed = cache.parsed(path, parse).unwrap_or_default();
        found.push(Read { path: path.clone(), at, module, beside, is_test, parsed });
    }
    found
}

#[cfg(test)]
#[path = "rust_tests.rs"]
mod tests;
