//! Java's and Kotlin's side of the code map: each Maven or Gradle module with sources, inside it its packages. Modules
//! are linked by the dependencies they have on each other, and by imports of a package another module here has; an
//! import of a package several have is the one's whose class it is, or that the module depends on, else it's left out.
//! What only the tests of a module use is no link.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::java_builds::{self, Artifact, Named};
use super::plain::{Syntax, plain};
use super::{FileCache, Found, OfBuild, Project, Repo, Source, Use, cwd};
use crate::run::code::{Parsed, pattern, relative, same};
use crate::run::code_ts::normalize;
use crate::run::dependencies::read as text_of;

const POM: &str = "pom.xml";
const BUILDS: [&str; 2] = ["build.gradle", "build.gradle.kts"];
const SETTINGS: [&str; 2] = ["settings.gradle", "settings.gradle.kts"];
const JAVA: &str = "java";
const KOTLIN: &str = "kt";
const SOURCES: &str = "src";
const TEST: &str = "test";
const TESTS: &str = "tests";
const STATIC: &str = "static ";
/// How a run names its module and the folder it's from.
const MAVEN_MODULE: [&str; 2] = ["-pl", "--projects"];
const FOLDERS: [&str; 4] = ["-f", "--file", "-p", "--project-dir"];

pub fn wants(name: &str) -> bool {
    let extension = Path::new(name).extension();
    let is_code = extension.is_some_and(|extension| extension == JAVA || extension == KOTLIN);
    is_code || name == POM || BUILDS.contains(&name) || SETTINGS.contains(&name)
}

/// What a source file says: its package, its imports (`static ` before one of a class's own), and whether it has a
/// `main`.
fn parse(text: &str, syntax: Syntax) -> Parsed {
    static PACKAGE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^\s*package\s+(?P<name>[\w.`]+)"));
    static IMPORT: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?m)(?:^|;)[ \t]*import\s+(?P<static>static\s+)?(?P<name>[\w.`]+(?:\.\*)?)"));
    static MAIN: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"\bstatic\s+(?:final\s+)?void\s+main\s*\(|(?m)^(?:suspend\s+)?fun\s+main\s*\("));
    let own = plain(text, syntax);
    let name = |found: &regex::Captures| found["name"].replace('`', "");
    let imports: BTreeSet<String> = IMPORT
        .captures_iter(&own)
        .map(|found| format!("{}{}", if found.name("static").is_some() { STATIC } else { "" }, name(&found)))
        .collect();
    Parsed {
        namespace: PACKAGE.captures(&own).map(|found| name(&found)),
        imports: imports.into_iter().map(|import| (import, false)).collect(),
        modules: usize::from(MAIN.is_match(&own)),
        ..Parsed::default()
    }
}

fn java(text: &str) -> Parsed {
    parse(text, Syntax::Java)
}

fn kotlin(text: &str) -> Parsed {
    parse(text, Syntax::Kotlin)
}

/// A module: its folder, and what its own files name.
struct Module {
    folder: PathBuf,
    file: PathBuf,
    artifact: Option<Artifact>,
    needs: Vec<Named>,
}

/// A Gradle build: its modules' folders by their paths (`shop:orders`), and their paths as `projects.` has them.
struct Build {
    folder: PathBuf,
    name: Option<String>,
    modules: HashMap<String, PathBuf>,
    accessors: HashMap<String, String>,
}

fn builds(repo: &Repo) -> Vec<Build> {
    let files = SETTINGS.iter().flat_map(|name| repo.named(name));
    files
        .filter_map(|file| {
            let folder = file.parent()?.to_path_buf();
            let settings = java_builds::settings(&text_of(file)?);
            let places = settings.modules.iter().map(|(path, place)| {
                let place = place.clone().unwrap_or_else(|| path.replace(':', "/"));
                (path.clone(), normalize(&folder.join(place)))
            });
            let modules = places.filter(|(_, folder)| folder.starts_with(repo.root)).collect();
            let accessors =
                settings.modules.iter().map(|(path, _)| (java_builds::accessor(path), path.clone())).collect();
            Some(Build { folder, name: settings.name, modules, accessors })
        })
        .collect()
}

/// Every module: a folder with a `pom.xml` or a Gradle build script, or one a Gradle build's settings name - not one
/// in another's `src`, which is a test's.
fn modules(repo: &Repo, builds: &[Build]) -> Vec<Module> {
    let mut found: BTreeMap<String, Module> = BTreeMap::new();
    let files = [POM].iter().chain(&BUILDS).flat_map(|name| repo.named(name));
    for file in files {
        let (Some(folder), Some(text)) = (file.parent(), text_of(file)) else { continue };
        if relative(repo.root, folder).split('/').any(|part| part == SOURCES) {
            continue;
        }
        let is_maven = file.ends_with(POM);
        let (artifact, needs) = if is_maven {
            (java_builds::artifact(&text), java_builds::maven(&text))
        } else {
            (None, java_builds::gradle(&text))
        };
        let module = found.entry(same(folder)).or_insert_with(|| Module {
            folder: folder.to_path_buf(),
            file: file.clone(),
            artifact: None,
            needs: Vec::new(),
        });
        module.artifact = module.artifact.take().or(artifact);
        module.needs.extend(needs);
    }
    for folder in builds.iter().flat_map(|build| build.modules.values()) {
        found.entry(same(folder)).or_insert_with(|| Module {
            folder: folder.clone(),
            file: folder.clone(),
            artifact: None,
            needs: Vec::new(),
        });
    }
    found.into_values().collect()
}

/// The modules by their folders, by their artifacts, and by their places in their Gradle builds.
struct Index<'a> {
    modules: &'a [Module],
    builds: &'a [Build],
    by_folder: HashMap<String, usize>,
    by_artifact: HashMap<&'a str, Vec<usize>>,
}

impl<'a> Index<'a> {
    fn new(modules: &'a [Module], builds: &'a [Build]) -> Self {
        let by_folder = modules.iter().enumerate().map(|(at, module)| (same(&module.folder), at)).collect();
        let mut by_artifact: HashMap<&str, Vec<usize>> = HashMap::new();
        for (at, module) in modules.iter().enumerate() {
            if let Some(artifact) = &module.artifact {
                by_artifact.entry(&artifact.name).or_default().push(at);
            }
        }
        Self { modules, builds, by_folder, by_artifact }
    }

    fn at(&self, folder: &Path) -> Option<usize> {
        self.by_folder.get(&same(folder)).copied()
    }

    /// The Gradle build a folder is in: the nearest one's settings.
    fn build(&self, folder: &Path) -> Option<&'a Build> {
        let around = self.builds.iter().filter(|build| folder.starts_with(&build.folder));
        around.max_by_key(|build| build.folder.components().count())
    }

    /// A module of a Gradle build, by its path.
    fn gradle(&self, build: &Build, path: &str) -> Option<usize> {
        let path = path.trim_matches(':');
        let known = build.modules.get(path).cloned();
        self.at(&known.unwrap_or_else(|| build.folder.join(path.replace(':', "/"))))
    }

    /// The module a dependency of `from` is; none when it's a library, or can't be told.
    fn find(&self, from: usize, needs: &Named) -> Option<usize> {
        match needs {
            Named::Artifact { artifact, .. } => {
                let is_it = |at: &&usize| {
                    let own = self.modules[**at].artifact.as_ref().and_then(|own| own.group.as_deref());
                    let is_told = |group: &&str| !group.contains("${");
                    let (own, wanted) = (own.filter(is_told), artifact.group.as_deref().filter(is_told));
                    own.zip(wanted).is_none_or(|(own, wanted)| own == wanted)
                };
                let mut found = self.by_artifact.get(artifact.name.as_str())?.iter().filter(is_it);
                found.next().filter(|_| found.next().is_none()).copied()
            }
            Named::Path { path, .. } => self.gradle(self.build(&self.modules[from].folder)?, path),
            Named::Accessor { name, .. } => {
                let build = self.build(&self.modules[from].folder)?;
                self.gradle(build, build.accessors.get(name)?)
            }
        }
    }
}

/// Which modules have a package, and which files are in it.
#[derive(Default)]
struct Packages {
    modules: HashMap<String, BTreeSet<usize>>,
    classes: HashSet<(usize, String, String)>,
}

impl Packages {
    /// The module and package an import is of: the package before the class it names - before a function too in
    /// Kotlin, which has them outside classes.
    fn find(&self, from: usize, needs: &BTreeSet<usize>, import: &str) -> Option<(usize, String)> {
        let is_static = import.starts_with(STATIC);
        let names: Vec<&str> = import.trim_start_matches(STATIC).split('.').collect();
        let is_class = |name: &str| name.starts_with(char::is_uppercase);
        let is_package = |end: &usize| match names[*end..] {
            [] => false,
            [_] => !is_static,
            [first, ..] => is_class(first),
        };
        let end = (1..names.len())
            .rev()
            .filter(is_package)
            .find(|&end| self.modules.contains_key(&names[..end].join(".")))?;
        let package = names[..end].join(".");
        let has = &self.modules[&package];
        let one = |found: Vec<usize>| if let [only] = found.as_slice() { Some(*only) } else { None };
        let has_class = |at: &&usize| self.classes.contains(&(**at, package.clone(), names[end].to_string()));
        let by_class = || one(has.iter().filter(has_class).copied().collect());
        let in_reach = || one(has.iter().filter(|at| **at == from || needs.contains(at)).copied().collect());
        let module = one(has.iter().copied().collect()).or_else(by_class).or_else(in_reach)?;
        Some((module, package))
    }
}

/// Whether a file under a module is its tests': `src/test/…`, `src/integrationTest/…`, `test/…`.
fn is_test(inside: &str) -> bool {
    let mut parts = inside.split('/');
    match parts.next() {
        Some(SOURCES) => {
            let set = parts.next().unwrap_or_default().to_lowercase();
            parts.next().is_some() && (set.starts_with(TEST) || set.ends_with(TEST) || set.ends_with(TESTS))
        }
        first => first.is_some_and(|first| [TEST, TESTS].contains(&first)),
    }
}

/// The folder an app runs from: the module its command names (`-pl orders`, `:orders:bootRun`), else its own.
fn run_from(root: &Path, app: &crate::profile::App, index: &Index) -> Option<PathBuf> {
    let cwd = cwd(root, app)?;
    let words = &app.command()?.run;
    let after = |wanted: &[&str]| {
        let at = words.iter().position(|word| wanted.contains(&word.as_str()))?;
        words.get(at + 1).map(String::as_str)
    };
    let folder = after(&FOLDERS).map(|folder| normalize(&cwd.join(folder)));
    let folder = folder.map(|path| {
        if path.ends_with(POM) { path.parent().map_or_else(|| path.clone(), Path::to_path_buf) } else { path }
    });
    let folder = folder.filter(|folder| folder.starts_with(root)).unwrap_or(cwd);
    let module = |at: usize| index.modules[at].folder.clone();
    let maven = after(&MAVEN_MODULE).and_then(|list| list.split(',').next()).and_then(|name| {
        let by_name = || index.by_artifact.get(name.rsplit(':').next()?).and_then(|found| found.first().copied());
        index.at(&normalize(&folder.join(name))).or_else(by_name)
    });
    let gradle = || {
        let build = index.build(&folder)?;
        let tasks = words.iter().filter_map(|word| word.rsplit_once(':')).map(|(path, _)| path);
        tasks.filter(|path| !path.trim_matches(':').is_empty()).find_map(|path| index.gradle(build, path))
    };
    Some(maven.or_else(gradle).map_or(folder, module))
}

/// The modules' source files, each with its module.
fn files(repo: &Repo, index: &Index, cache: &mut FileCache) -> Vec<(PathBuf, usize, bool, Parsed)> {
    let mut found = Vec::new();
    for path in &repo.files {
        let read = match path.extension().and_then(|extension| extension.to_str()) {
            Some(JAVA) => java,
            Some(KOTLIN) => kotlin,
            _ => continue,
        };
        let Some(at) = path.ancestors().skip(1).find_map(|folder| index.at(folder)) else { continue };
        let is_test = is_test(&relative(&index.modules[at].folder, path));
        found.push((path.clone(), at, is_test, cache.parsed(path, read).unwrap_or_default()));
    }
    found
}

/// The name a module goes by: its artifact's, its build's, else its folder's.
fn name(module: &Module, builds: &[Build]) -> String {
    let build = builds.iter().find(|build| build.folder == module.folder).and_then(|build| build.name.clone());
    let folder = || module.folder.file_name().map_or(String::new(), |name| name.to_string_lossy().into_owned());
    module.artifact.as_ref().map(|artifact| artifact.name.clone()).or(build).unwrap_or_else(folder)
}

/// The modules it depends on, but for its tests.
fn needed(index: &Index, at: usize) -> BTreeSet<usize> {
    let known = |named: &&Named| !named.is_for_tests();
    index.modules[at].needs.iter().filter(known).filter_map(|named| index.find(at, named)).collect()
}

/// The modules in `from` with sources of their own, and those they depend on, called what `id` calls each.
fn built(index: &Index, from: Vec<usize>, id: &dyn Fn(usize) -> String) -> OfBuild {
    let has_sources = |at: &usize| index.modules[*at].folder.join(SOURCES).is_dir();
    let needs = |at: usize| needed(index, at).into_iter().filter(has_sources).collect::<Vec<_>>();
    let all = super::with_needed(from.into_iter().filter(has_sources).collect(), &needs);
    let place = |at: usize| all.iter().position(|&own| own == at);
    let mut references = BTreeSet::new();
    for (from, &at) in all.iter().enumerate() {
        references.extend(needs(at).into_iter().filter_map(place).map(|to| (from, to)));
    }
    let project = |&at: &usize| {
        let module = &index.modules[at];
        let name = name(module, index.builds);
        Project { folder: module.folder.clone(), file: module.file.clone(), name, runs: false, sources: Vec::new() }
    };
    (all.iter().map(project).collect(), all.iter().map(|&at| id(at)).collect(), references)
}

/// The modules a Maven build in `folder` compiles: its own and those it lists, by their `group:artifact`.
pub fn built_by_maven(root: &Path, folder: &Path) -> OfBuild {
    let mut queue = VecDeque::from([folder.join(POM)]);
    let mut files: Vec<PathBuf> = Vec::new();
    while let Some(file) = queue.pop_front() {
        let file = normalize(&file);
        let file = if file.is_dir() { file.join(POM) } else { file };
        if !file.starts_with(root) || files.contains(&file) {
            continue;
        }
        let (Some(text), Some(folder)) = (text_of(&file), file.parent()) else { continue };
        queue.extend(java_builds::maven_modules(&text).iter().map(|module| folder.join(module)));
        files.push(file);
    }
    let repo = Repo { root, files, apps: Vec::new() };
    let modules = modules(&repo, &[]);
    let id = |at: usize| {
        let artifact = modules[at].artifact.as_ref();
        let group = artifact.and_then(|artifact| artifact.group.clone()).filter(|group| !group.contains("${"));
        format!("{}:{}", group.unwrap_or_default(), artifact.map_or("", |artifact| &artifact.name))
    };
    built(&Index::new(&modules, &[]), (0..modules.len()).collect(), &id)
}

/// The modules a Gradle build in `folder` compiles: those in it and all they depend on, by their paths (`:core`).
pub fn built_by_gradle(root: &Path, folder: &Path) -> OfBuild {
    let above = folder.ancestors().take_while(|above| above.starts_with(root));
    let of = |folder: &Path, names: &[&str]| -> Vec<PathBuf> {
        names.iter().map(|name| folder.join(name)).filter(|file| file.is_file()).collect()
    };
    let mut files = above.map(|above| of(above, &SETTINGS)).find(|files| !files.is_empty()).unwrap_or_default();
    let builds = builds(&Repo { root, files: files.clone(), apps: Vec::new() });
    let of_modules = builds.iter().flat_map(|build| build.modules.values().chain([&build.folder]));
    files.extend(
        of_modules.chain([&folder.to_path_buf()]).flat_map(|folder| of(folder, &[&[POM][..], &BUILDS].concat())),
    );
    files.sort_unstable();
    files.dedup();
    let repo = Repo { root, files, apps: Vec::new() };
    let modules = modules(&repo, &builds);
    let id = |at: usize| {
        let folder = &modules[at].folder;
        let mut paths = builds.iter().flat_map(|build| &build.modules);
        paths.find(|(_, own)| same(own) == same(folder)).map_or(":".into(), |(path, _)| format!(":{path}"))
    };
    let from = (0..modules.len()).filter(|&at| modules[at].folder.starts_with(folder)).collect();
    built(&Index::new(&modules, &builds), from, &id)
}

pub fn read(repo: &Repo, cache: &mut FileCache) -> Found {
    let builds = builds(repo);
    let modules = modules(repo, &builds);
    let index = Index::new(&modules, &builds);
    let mut found = Found::default();
    let mut needs: Vec<BTreeSet<usize>> = Vec::new();
    for (at, module) in modules.iter().enumerate() {
        let own = needed(&index, at);
        found.references.extend(own.iter().map(|&to| (at, to)));
        needs.push(own);
        let name = name(module, &builds);
        let (folder, file) = (module.folder.clone(), module.file.clone());
        found.projects.push(Project { folder, file, name, runs: false, sources: Vec::new() });
    }
    let files = files(repo, &index, cache);
    let mut packages = Packages::default();
    for (path, at, is_test, parsed) in &files {
        let (Some(package), false) = (&parsed.namespace, is_test) else { continue };
        packages.modules.entry(package.clone()).or_default().insert(*at);
        let class = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        packages.classes.insert((*at, package.clone(), class));
    }
    for (path, at, is_test, parsed) in files {
        let used = parsed.imports.iter().filter_map(|(import, _)| packages.find(at, &needs[at], import));
        let uses = used
            .map(|(module, package)| if module == at { Use::Inside(package) } else { Use::Project(module) })
            .collect();
        found.projects[at].runs |= parsed.modules > 0 && !is_test;
        found.projects[at].sources.push(Source { path, part: parsed.namespace, is_test, uses });
    }
    let run_from = |app: &&crate::profile::App| Some((app.key.clone(), run_from(repo.root, app, &index)?));
    found.run_from = repo.apps.iter().filter_map(run_from).collect();
    found
}

#[cfg(test)]
#[path = "java_tests.rs"]
mod tests;
