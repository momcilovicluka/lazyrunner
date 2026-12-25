//! The code map's Python, Go, Rust and Java (and Kotlin) side (#95), for each of them an app of the profile is written
//! in: its projects, the modules or packages inside them, and what uses what - by their imports and by the projects'
//! own files. Read by lines, no compiler: what can't be told is left out rather than guessed, and nothing outside the
//! root is read. What only a project's tests use is no link: they may use what uses them.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use super::{CodeMap, FileCache, Kind, Link, Part, Source as File, Stack, relative, same};
use crate::apptypes;
use crate::profile::App;
use crate::run::code_ts::normalize;

#[cfg(test)]
mod built_tests;
mod go;
mod java;
mod java_builds;
mod plain;
mod python;
mod rust;
mod rust_uses;
#[cfg(test)]
mod shop;
mod tree;

pub use tree::is_built_or_installed;

/// A project a build compiles, for the build map (#95), named as the code map names it.
pub struct Built {
    pub name: String,
    /// The file the code map knows it by.
    pub file: PathBuf,
    /// What the build's tool calls it: Maven's `group:artifact` (no group when it can't be told), Gradle's `:core`.
    pub id: String,
    /// The projects of this build it needs, by their places in it.
    pub references: Vec<usize>,
    /// It has a program too, which is built after what others use of it.
    pub has_program: bool,
}

/// What a build in a folder of the repo compiles, as its own files say.
pub enum Building {
    /// Cargo's own pick there; `every`: a command that may name others, so the whole workspace.
    Cargo {
        every: bool,
    },
    Maven,
    Gradle,
}

pub fn built(root: &Path, folder: &Path, by: &Building) -> Vec<Built> {
    let (root, folder) = (normalize(root), normalize(folder));
    if !folder.starts_with(&root) {
        return Vec::new();
    }
    let (projects, ids, references) = match by {
        Building::Cargo { every } => rust::built(&root, &folder, *every),
        Building::Maven => java::built_by_maven(&root, &folder),
        Building::Gradle => java::built_by_gradle(&root, &folder),
    };
    let names = names(&root, &projects);
    let built = projects.into_iter().zip(names).zip(ids).enumerate().map(|(at, ((project, name), id))| Built {
        name,
        file: project.file,
        id,
        references: references.iter().filter(|(from, _)| *from == at).map(|(_, to)| *to).collect(),
        has_program: project.runs,
    });
    built.collect()
}

/// A build's projects, what its tool calls each, and which needs which.
type OfBuild = (Vec<Project>, Vec<String>, BTreeSet<(usize, usize)>);

/// The places of `from` and all they need, nearest first.
fn with_needed(from: Vec<usize>, needs: &dyn Fn(usize) -> Vec<usize>) -> Vec<usize> {
    let mut found: Vec<usize> = Vec::new();
    let mut queue: std::collections::VecDeque<usize> = from.into();
    while let Some(at) = queue.pop_front() {
        if !found.contains(&at) {
            found.push(at);
            queue.extend(needs(at));
        }
    }
    found
}

/// A language's reader: the files it's about, and what they say.
struct Language {
    stack: Stack,
    /// What its projects are made of.
    inside: Kind,
    wants: fn(&str) -> bool,
    read: fn(&Repo, &mut FileCache) -> Found,
}

const LANGUAGES: [Language; 4] = [
    Language { stack: Stack::Python, inside: Kind::SourceModule, wants: python::wants, read: python::read },
    Language { stack: Stack::Go, inside: Kind::Package, wants: go::wants, read: go::read },
    Language { stack: Stack::Rust, inside: Kind::SourceModule, wants: rust::wants, read: rust::read },
    Language { stack: Stack::Java, inside: Kind::Package, wants: java::wants, read: java::read },
];

/// What a reader reads: the language's files under the root, and the apps written in it.
struct Repo<'a> {
    root: &'a Path,
    files: Vec<PathBuf>,
    apps: Vec<&'a App>,
}

impl Repo<'_> {
    fn named(&self, name: &str) -> impl Iterator<Item = &PathBuf> {
        self.files.iter().filter(move |file| file.file_name().is_some_and(|own| own == name))
    }
}

/// What a reader found.
#[derive(Default)]
struct Found {
    projects: Vec<Project>,
    /// Projects whose own files name another (`path = "../core"`).
    references: BTreeSet<(usize, usize)>,
    /// The folder each app is run from: the project there is its own.
    run_from: Vec<(String, PathBuf)>,
    /// The projects known to be an app's own.
    owned: Vec<(String, usize)>,
}

struct Project {
    folder: PathBuf,
    /// What `o` opens.
    file: PathBuf,
    name: String,
    runs: bool,
    sources: Vec<Source>,
}

struct Source {
    path: PathBuf,
    /// The module or package it's the code of; none for the project's own.
    part: Option<String>,
    is_test: bool,
    uses: BTreeSet<Use>,
}

/// What a source file uses: a part of its own project, or another project.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Use {
    Inside(String),
    Project(usize),
}

/// The folder an app runs in, when it's in the repo.
fn cwd(root: &Path, app: &App) -> Option<PathBuf> {
    let folder = normalize(&root.join(&app.command()?.cwd));
    folder.starts_with(root).then_some(folder)
}

/// The projects, parts and links of every language here an app is written in.
pub(super) fn add(root: &Path, apps: &[App], map: &mut CodeMap, cache: &mut FileCache) {
    let root = normalize(root);
    let written_in = |stack: Stack| -> Vec<&App> {
        apps.iter().filter(|app| apptypes::language(app).and_then(Stack::of) == Some(stack)).collect()
    };
    let used: Vec<(&Language, Vec<&App>)> = LANGUAGES
        .iter()
        .map(|language| (language, written_in(language.stack)))
        .filter(|(_, apps)| !apps.is_empty())
        .collect();
    if used.is_empty() {
        return;
    }
    let files = tree::files(&root, &used.iter().map(|(language, _)| language.wants).collect::<Vec<_>>());
    for (language, apps) in used {
        let wanted = |file: &&PathBuf| file.file_name().is_some_and(|name| (language.wants)(&name.to_string_lossy()));
        let repo = Repo { root: &root, files: files.iter().filter(wanted).cloned().collect(), apps };
        let found = (language.read)(&repo, cache);
        put(&root, language, found, map);
    }
}

/// The projects each app runs: the one at or above the folder it's run from, else those under it that no other app
/// has - of them the ones that run, when any does.
fn owned(found: &mut Found) -> Vec<(String, usize)> {
    let has_code = |project: &Project| !project.sources.is_empty();
    let at: HashMap<String, usize> = (found.projects.iter().enumerate())
        .filter(|(_, project)| has_code(project))
        .map(|(at, project)| (same(&project.folder), at))
        .collect();
    let mut owned = std::mem::take(&mut found.owned);
    let mut above = Vec::new();
    for (app, folder) in &found.run_from {
        match folder.ancestors().find_map(|folder| at.get(&same(folder))) {
            Some(&own) => {
                found.projects[own].runs = true;
                owned.push((app.clone(), own));
            }
            None => above.push((app.clone(), folder)),
        }
    }
    let taken: BTreeSet<usize> = owned.iter().map(|(_, project)| *project).collect();
    for (app, folder) in above {
        let free = |(at, project): &(usize, &Project)| {
            has_code(project) && !taken.contains(at) && project.folder.starts_with(folder)
        };
        let under: Vec<(usize, &Project)> = found.projects.iter().enumerate().filter(free).collect();
        let any_runs = under.iter().any(|(_, project)| project.runs);
        let own = under.iter().filter(|(_, project)| project.runs || !any_runs);
        owned.extend(own.map(|(at, _)| (app.clone(), *at)));
    }
    owned
}

/// The names the projects go by: two of the same name each by its folder from the root.
fn names(root: &Path, projects: &[Project]) -> Vec<String> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    projects.iter().for_each(|project| *seen.entry(&project.name).or_default() += 1);
    let named = |project: &Project| {
        let folder = (seen[project.name.as_str()] > 1).then(|| relative(root, &project.folder));
        folder.filter(|folder| !folder.is_empty()).unwrap_or_else(|| project.name.clone())
    };
    projects.iter().map(named).collect()
}

/// A project's parts by their names: how many files each has, whether all are tests, and what `o` opens - its only
/// file, else its folder.
struct Inner {
    files: usize,
    is_test: bool,
    path: PathBuf,
}

fn inner(project: &Project) -> BTreeMap<&str, Inner> {
    let mut parts: BTreeMap<&str, Inner> = BTreeMap::new();
    for source in &project.sources {
        let Some(name) = source.part.as_deref() else { continue };
        match parts.get_mut(name) {
            Some(part) => {
                let folder = |path: &Path| path.parent().unwrap_or(&project.folder).to_path_buf();
                let known = if part.files == 1 { folder(&part.path) } else { part.path.clone() };
                let own = folder(&source.path);
                let is_better = match (part.is_test, source.is_test) {
                    (true, false) => true,
                    (false, true) => false,
                    _ => own.starts_with(&known),
                };
                part.path = if is_better { own } else { known };
                part.files += 1;
                part.is_test &= source.is_test;
            }
            None => {
                parts.insert(name, Inner { files: 1, is_test: source.is_test, path: source.path.clone() });
            }
        }
    }
    parts
}

/// Whether all of a project's code is tests.
fn is_tests(project: &Project) -> bool {
    project.sources.iter().all(|source| source.is_test)
}

/// Puts what a reader found in the map; a project without a source file of its own has nothing to show.
fn put(root: &Path, language: &Language, mut found: Found, map: &mut CodeMap) {
    let owned = owned(&mut found);
    let names = names(root, &found.projects);
    let mut places: Vec<Option<usize>> = Vec::new();
    for (at, (project, name)) in found.projects.iter().zip(names).enumerate() {
        if project.sources.is_empty() {
            places.push(None);
            continue;
        }
        let mut owners = owned.iter().filter(|(_, own)| *own == at).map(|(app, _)| app.clone());
        let place = map.parts.len();
        map.parts.push(outer(root, language, project, name, owners.next()));
        map.shared.extend(owners.map(|app| (app, place)));
        places.push(Some(place));
    }
    let place = |project: usize| places.get(project).copied().flatten();
    let mut links: BTreeSet<(usize, usize)> =
        found.references.iter().filter_map(|&(from, to)| Some((place(from)?, place(to)?))).collect();
    for (at, project) in found.projects.iter().enumerate() {
        if let Some(own) = place(at) {
            put_inside(language, project, own, &places, map, &mut links);
        }
    }
    let links = links.into_iter().filter(|(from, to)| from != to);
    map.links.extend(links.map(|(from, to)| Link { from, to, lazy: false, implicit: false }));
}

/// A project as a part of the map.
fn outer(root: &Path, language: &Language, project: &Project, name: String, app: Option<String>) -> Part {
    Part {
        id: format!("{}:{}", language.stack.name().to_lowercase(), relative(root, &project.folder)),
        name,
        kind: match () {
            _ if is_tests(project) => Kind::Tests,
            _ if project.runs => Kind::App,
            _ => Kind::Library,
        },
        stack: language.stack,
        path: project.file.clone(),
        inside: None,
        app,
        framework: None,
        files: project.sources.len(),
        packages: 0,
        modules: 0,
        tags: Vec::new(),
    }
}

/// Puts a project's modules or packages in the map, its files, and to `links` what they use.
fn put_inside(
    language: &Language,
    project: &Project,
    own: usize,
    places: &[Option<usize>],
    map: &mut CodeMap,
    links: &mut BTreeSet<(usize, usize)>,
) {
    let inner = inner(project);
    let first = map.parts.len();
    let by_name: HashMap<&str, usize> = inner.keys().enumerate().map(|(at, name)| (*name, first + at)).collect();
    for (name, part) in &inner {
        let parent = map.parts[own].clone();
        map.parts.push(Part {
            id: format!("{}#{name}", parent.id),
            name: name.to_string(),
            kind: language.inside,
            path: part.path.clone(),
            inside: Some(parent.id.clone()),
            files: part.files,
            ..parent
        });
    }
    let is_tests = is_tests(project);
    for source in &project.sources {
        let part = source.part.as_deref();
        let from = part.and_then(|part| by_name.get(part).copied());
        map.files.push(File { path: source.path.clone(), part: from.unwrap_or(own) });
        // A test beside the code it tests is no use of that code's.
        if source.is_test && part.is_some_and(|part| !inner[part].is_test) {
            continue;
        }
        for used in &source.uses {
            let to = match used {
                Use::Inside(name) => by_name.get(name.as_str()).copied(),
                Use::Project(project) => places.get(*project).copied().flatten(),
            };
            let Some(to) = to else { continue };
            if matches!(used, Use::Project(_)) && (is_tests || !source.is_test) {
                links.insert((own, to));
            }
            links.extend(from.map(|from| (from, to)));
        }
    }
}
