//! What lints (#125) and the command that runs it: an Nx workspace's projects with a `lint` target through their
//! executor, an npm app through ESLint itself - and what the profile's `"lint"` says instead: an app left out, run with
//! a command or variables of its own, and folders that aren't apps.

use std::ffi::OsString;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};

use super::child::Spec;
use super::lint::{SetupError, SetupKind, from};
use super::lint_baseline::How;
use super::tools;
use crate::profile::{App, AppKind, LintEntry, LintSettings};

/// Where a run writes ESLint's JSON, from the workspace's folder - Nx's executor joins it to the workspace root, so it
/// can't be absolute - in node_modules, which git and the watchers leave alone.
const OUTPUT_DIR: &str = "node_modules/.cache/lazyrunner/lint";
const TARGET: &str = "lint";
/// The files ESLint reads, by extension.
const LINTED: [&str; 10] = ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts", "vue", "html"];
const MODULES: &str = "node_modules";
const JSON: &str = "json";
const FLAT_CONFIGS: [&str; 6] = [
    "eslint.config.js",
    "eslint.config.mjs",
    "eslint.config.cjs",
    "eslint.config.ts",
    "eslint.config.mts",
    "eslint.config.cts",
];
const LEGACY_CONFIGS: [&str; 6] =
    [".eslintrc.json", ".eslintrc.js", ".eslintrc.cjs", ".eslintrc.yaml", ".eslintrc.yml", ".eslintrc"];
/// From this major version on, ESLint reads only flat config unless [`LEGACY_ENV`] says otherwise.
const FLAT_ONLY_FROM: u64 = 9;
/// The version ESLint's bulk suppressions came in.
const SUPPRESSES_FROM: (u64, u64) = (9, 24);
pub const LEGACY_ENV: &str = "ESLINT_USE_FLAT_CONFIG";
/// The lint executors whose package went away, and the one to use now.
const MOVED: [(&str, &str); 2] = [("@nx/linter", "@nx/eslint:lint"), ("@nrwl/linter", "@nx/eslint:lint")];
/// Nx's own executors' package: nx itself.
const NX_OWN: &str = "nx";
/// What lints a target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Linter {
    /// An Nx project's lint target, through its executor; `dir` is the project's folder.
    Nx { workspace: PathBuf, project: String, dir: PathBuf, executor: String },
    /// ESLint itself in an npm app's folder, or one the profile names.
    Eslint { dir: PathBuf },
    /// The profile's own command, in its folder.
    Command { dir: PathBuf, run: Vec<String> },
    /// `dotnet format` on a solution, or a project in none, with the .NET apps in it and the folders of its projects,
    /// as [`super::audit::project_key`] writes a path ([`super::lint_dotnet`]).
    Dotnet { solution: PathBuf, apps: Vec<String>, folders: Vec<String> },
}

/// Something that lints: an Nx project (`nx:<workspace>:<project>`, as its test suite is keyed), an npm app
/// (`eslint:<folder>`), a .NET solution (`dotnet:<its path>`) or what the profile's `"lint"` says (`lint:<key>`); the
/// app it belongs to - empty for a folder that isn't one's, and a solution with many - and its variables from the
/// profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub key: String,
    pub name: String,
    pub app: String,
    pub linter: Linter,
    pub env: Vec<(String, String)>,
}

impl Target {
    /// The folder it runs in.
    pub fn workspace(&self) -> &Path {
        match &self.linter {
            Linter::Nx { workspace, .. } => workspace,
            Linter::Eslint { dir } | Linter::Command { dir, .. } => dir,
            Linter::Dotnet { solution, .. } => solution.parent().unwrap_or(solution),
        }
    }

    /// Whether it lints an app: its own, or one of its solution's.
    pub fn lints(&self, app: &str) -> bool {
        match &self.linter {
            Linter::Dotnet { apps, .. } => apps.iter().any(|own| own == app),
            _ => self.app == app,
        }
    }

    pub fn dotnet(&self) -> bool {
        matches!(self.linter, Linter::Dotnet { .. })
    }

    /// Whether it lints files like this one, by extension.
    pub fn reads(&self, file: &str) -> bool {
        let read: &[&str] = if self.dotnet() { &super::lint_dotnet::READS } else { &LINTED };
        let extension = Path::new(file).extension().and_then(|extension| extension.to_str());
        extension.is_some_and(|extension| read.iter().any(|read| read.eq_ignore_ascii_case(extension)))
    }

    /// Its own folder: an Nx project's, or the app's.
    pub fn dir(&self) -> &Path {
        match &self.linter {
            Linter::Nx { dir, .. } | Linter::Eslint { dir } | Linter::Command { dir, .. } => dir,
            Linter::Dotnet { .. } => self.workspace(),
        }
    }

    /// How deep in it a file is (the longer the folder that holds it, the deeper), if it lints that file: in its folder,
    /// or, for a solution, in one of its projects' - wherever those are.
    pub fn holds(&self, path: &Path) -> Option<usize> {
        match &self.linter {
            Linter::Dotnet { folders, .. } => {
                let path = super::audit::project_key(path);
                let inside =
                    |folder: &&String| path.strip_prefix(folder.as_str()).is_some_and(|in_it| in_it.starts_with('/'));
                folders.iter().filter(inside).map(String::len).max()
            }
            _ => path.starts_with(self.dir()).then(|| self.dir().as_os_str().len()),
        }
    }

    /// Where its run writes its JSON, from [`Self::workspace`].
    pub fn output(&self) -> String {
        let safe: String =
            self.name.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect();
        format!("{OUTPUT_DIR}/{safe}.json")
    }

    /// That file: beside the packages it runs with, which may be a parent folder's - in the temp folder without any, and
    /// for .NET, apart from another checkout's.
    pub fn output_file(&self) -> PathBuf {
        let folder = match &self.linter {
            Linter::Nx { workspace, .. } => workspace.clone(),
            Linter::Eslint { dir } | Linter::Command { dir, .. } => dir
                .ancestors()
                .find(|folder| folder.join(MODULES).is_dir())
                .map_or_else(|| temp_folder(dir), Path::to_path_buf),
            Linter::Dotnet { solution, .. } => temp_folder(solution),
        };
        folder.join(self.output())
    }

    /// Whether it runs with [`LEGACY_ENV`]`=false`: its folder needs it, and the profile doesn't say otherwise. Nx's
    /// executor sees to that itself.
    pub fn legacy(&self) -> bool {
        !matches!(self.linter, Linter::Nx { .. } | Linter::Dotnet { .. })
            && !self.env.iter().any(|(name, _)| name.eq_ignore_ascii_case(LEGACY_ENV))
            && needs_legacy_mode(self.workspace())
    }

    /// Whether it lints some files on their own when asked: a command of the profile's always lints all of its own.
    pub fn takes_files(&self) -> bool {
        !matches!(self.linter, Linter::Command { .. })
    }

    /// Whether a run like this is one for it: any that only lints; a fix when it's a linter's that lazyrunner knows, and
    /// the suppressions when that's ESLint - dotnet format has none.
    pub fn takes(&self, how: &How) -> bool {
        !how.writes() || self.structured() && (how.baseline.is_none() || !self.dotnet())
    }

    /// Whether its run writes JSON lazyrunner reads: dotnet format's, or ESLint's - ESLint itself, an ESLint executor (not a command an Nx target runs), or a
    /// command of the profile's that asks for it (`--format json`).
    pub fn structured(&self) -> bool {
        match &self.linter {
            Linter::Nx { executor, .. } => {
                let (package, name) = executor.split_once(':').unwrap_or((executor, ""));
                package != NX_OWN && (package.contains("eslint") || package.contains("linter")) && name.contains("lint")
            }
            Linter::Eslint { .. } | Linter::Dotnet { .. } => true,
            Linter::Command { run, .. } => asks_for_json(run),
        }
    }
}

/// A folder of the temp folder's for what runs in `place`.
fn temp_folder(place: &Path) -> PathBuf {
    let mut hasher = std::hash::DefaultHasher::new();
    place.hash(&mut hasher);
    std::env::temp_dir().join(format!("lazyrunner-lint-{:016x}", hasher.finish()))
}

/// Whether a command asks for ESLint's JSON: `--format json`, `-f json` or `--format=json`.
fn asks_for_json(run: &[String]) -> bool {
    let named = |word: &String| matches!(word.as_str(), "--format" | "-f");
    run.windows(2).any(|pair| named(&pair[0]) && pair[1] == JSON) || run.iter().any(|word| word == "--format=json")
}

/// What lints: each app's targets - an npm app's as found (an Nx workspace's projects with a `lint` target, else the
/// app itself when it uses ESLint) unless the profile says otherwise - then the .NET apps' solutions and the profile's
/// own folders.
pub fn discover(root: &Path, apps: &[App], settings: &LintSettings) -> Vec<Target> {
    let mut targets: Vec<Target> = Vec::new();
    for app in apps {
        let own = settings.apps.get(&app.key);
        if own.is_some_and(|own| own.off) {
            continue;
        }
        let found = match (own.filter(|own| !own.run.is_empty()), &app.kind) {
            (Some(own), _) => vec![named(root, app_folder(app), own, &app.name, &app.key)],
            (None, AppKind::Npm { dir, .. }) => npm_targets(&root.join(dir), app),
            (None, _) => Vec::new(),
        };
        for mut target in found {
            if !targets.iter().any(|known| known.key == target.key) {
                target.env = own.map(|own| own.env.clone()).unwrap_or_default();
                targets.push(target);
            }
        }
    }
    targets.extend(super::lint_dotnet::targets(root, apps, settings));
    targets.extend(settings.folders.iter().map(|entry| named(root, &entry.dir, entry, &entry.key, "")));
    targets
}

/// The folder an app's own lint command runs in: the app's.
fn app_folder(app: &App) -> &str {
    match &app.kind {
        AppKind::Npm { dir, .. } => dir,
        AppKind::Command(command) => &command.cwd,
        AppKind::Dotnet { project, .. } => project.rfind(['/', '\\']).map_or("", |end| &project[..end]),
    }
}

/// What the profile says lints in a folder: its command, or ESLint itself without one.
fn named(root: &Path, dir: &str, entry: &LintEntry, name: &str, app: &str) -> Target {
    let dir = root.join(dir);
    let linter =
        if entry.run.is_empty() { Linter::Eslint { dir } } else { Linter::Command { dir, run: entry.run.clone() } };
    let key = format!("lint:{}", if app.is_empty() { &entry.key } else { app });
    Target { key, name: name.to_string(), app: app.to_string(), linter, env: entry.env.clone() }
}

/// An npm app's targets, as found in its folder.
fn npm_targets(folder: &Path, app: &App) -> Vec<Target> {
    if folder.join("nx.json").is_file() {
        return nx_targets(folder, &app.key);
    }
    if !uses_eslint(folder) {
        return Vec::new();
    }
    vec![Target {
        key: format!("eslint:{}", folder.display()),
        name: app.name.clone(),
        app: app.key.clone(),
        linter: Linter::Eslint { dir: folder.to_path_buf() },
        env: Vec::new(),
    }]
}

/// An Nx workspace's projects with a `lint` target, and the executor each runs (a target with a command runs
/// `nx:run-commands`).
fn nx_targets(workspace: &Path, app: &str) -> Vec<Target> {
    let mut found = Vec::new();
    super::suites::walk(workspace, |path| {
        if path.file_name().is_some_and(|name| name == "project.json") {
            found.extend(path.parent().map(Path::to_path_buf));
        }
    });
    let mut targets: Vec<Target> = found
        .into_iter()
        .filter_map(|dir| {
            let project = crate::json::read(&dir.join("project.json"))?;
            let name = project["name"].as_str()?.to_string();
            let lint = project["targets"].get(TARGET)?;
            let executor = match lint["executor"].as_str() {
                Some(executor) => executor.to_string(),
                None if lint["command"].is_string() || lint["options"]["command"].is_string() => {
                    format!("{NX_OWN}:run-commands")
                }
                None => return None,
            };
            let key = format!("nx:{}:{name}", workspace.display());
            let linter = Linter::Nx { workspace: workspace.to_path_buf(), project: name.clone(), dir, executor };
            Some(Target { key, name, app: app.to_string(), linter, env: Vec::new() })
        })
        .collect();
    targets.sort_by(|a, b| a.name.cmp(&b.name));
    targets
}

/// An npm app that lints with ESLint: it depends on it, or has its config.
fn uses_eslint(folder: &Path) -> bool {
    let depends = crate::json::read(&folder.join("package.json")).is_some_and(|package| {
        ["dependencies", "devDependencies"].iter().any(|deps| package[deps].get("eslint").is_some())
    });
    depends || FLAT_CONFIGS.iter().chain(&LEGACY_CONFIGS).any(|config| folder.join(config).is_file())
}

/// ESLint's package as a folder's scripts find it: in its node_modules, or a parent's.
fn eslint_package(folder: &Path) -> Option<PathBuf> {
    let mut packages = folder.ancestors().map(|folder| folder.join(MODULES).join("eslint"));
    packages.find(|package| package.join("package.json").is_file())
}

/// The installed ESLint's version, major and minor.
pub(super) fn eslint_version(workspace: &Path) -> Option<(u64, u64)> {
    let manifest = crate::json::read(&eslint_package(workspace)?.join("package.json"))?;
    let mut parts = manifest["version"].as_str()?.split('.').map(str::parse);
    Some((parts.next()?.ok()?, parts.next()?.ok()?))
}

/// Whether the installed ESLint's command line reads its suppressions file; one that can't be told is taken to.
pub fn reads_suppressions(workspace: &Path) -> bool {
    eslint_version(workspace).is_none_or(|version| version >= SUPPRESSES_FROM)
}

/// ESLint's command line for a folder, where its package.json's `bin` says.
fn eslint_script(workspace: &Path) -> Option<PathBuf> {
    let package = eslint_package(workspace)?;
    let manifest = crate::json::read(&package.join("package.json"))?;
    let bin = manifest["bin"].as_str().or_else(|| manifest["bin"]["eslint"].as_str()).unwrap_or("bin/eslint.js");
    Some(package.join(bin)).filter(|script| script.is_file())
}

/// ESLint 9 or later in a folder whose config - its own, or the nearest parent's - is a legacy one (`.eslintrc.*`):
/// ESLint run directly needs [`LEGACY_ENV`]`=false` to read it (Nx's executor sees to that itself).
pub fn needs_legacy_mode(workspace: &Path) -> bool {
    let has = |folder: &Path, configs: &[&str]| configs.iter().any(|config| folder.join(config).is_file());
    let nearest = workspace.ancestors().find(|folder| has(folder, &FLAT_CONFIGS) || has(folder, &LEGACY_CONFIGS));
    nearest.is_some_and(|folder| !has(folder, &FLAT_CONFIGS))
        && eslint_version(workspace).is_some_and(|(major, _)| major >= FLAT_ONLY_FROM)
}

/// What runs a target: `nx run <project>:lint` with ESLint's JSON written to [`Target::output`] (`--skip-nx-cache` when
/// asked, and always with `--fix`, which a replayed run wouldn't do), or ESLint itself on the app's folder - on `files`
/// alone when there are some - or the profile's command, told where to write when it asks for ESLint's JSON - or
/// `dotnet format`, which only checks unless it's to fix. The profile's variables win over lazyrunner's.
pub fn command(target: &Target, how: &How, files: &[PathBuf]) -> Result<Spec> {
    let mut spec = linter_command(target, how, files)?;
    if target.legacy() {
        spec.env.push((LEGACY_ENV.into(), "false".into()));
    }
    spec.env.retain(|(name, _)| !target.env.iter().any(|(own, _)| name.eq_ignore_ascii_case(own)));
    spec.env.extend(target.env.iter().map(|(name, value)| (name.into(), value.into())));
    Ok(spec)
}

fn linter_command(target: &Target, how: &How, files: &[PathBuf]) -> Result<Spec> {
    let node = || tools::find_on_path("node").ok_or_else(|| anyhow!("node was not found on PATH - install Node.js"));
    match &target.linter {
        Linter::Nx { workspace, project, .. } => {
            let Some(nx) = tools::nx_script(workspace) else {
                bail!("{} has no Nx in node_modules", workspace.display())
            };
            let mut args: Vec<OsString> = vec![nx.into_os_string(), "run".into(), format!("{project}:{TARGET}").into()];
            if how.skip_cache || how.fix {
                args.push("--skip-nx-cache".into());
            }
            if how.fix {
                args.push("--fix".into());
            }
            if target.structured() {
                args.extend(["--format=json".into(), format!("--outputFile={}", target.output()).into()]);
            }
            let patterns = files.iter().map(|file| format!("--lintFilePatterns={}", from(workspace, file)).into());
            args.extend(patterns);
            // Without its daemon: it would live in this run's process tree and go when the run ends.
            let env = vec![("NX_DAEMON".into(), "false".into())];
            Ok(Spec { program: node()?, args, dir: workspace.clone(), env })
        }
        Linter::Eslint { dir } => {
            let Some(eslint) = eslint_script(dir) else { bail!("{} has no ESLint in node_modules", dir.display()) };
            let mut args: Vec<OsString> = vec![eslint.into_os_string()];
            match files {
                [] => args.push(".".into()),
                files => args.extend(files.iter().map(|file| from(dir, file).into())),
            }
            if how.fix {
                args.push("--fix".into());
            }
            args.extend(["--format", "json", "--output-file"].map(OsString::from));
            args.push(target.output_file().into());
            Ok(Spec { program: node()?, args, dir: dir.clone(), env: Vec::new() })
        }
        Linter::Command { dir, run } => {
            let mut run = run.clone();
            if target.structured() {
                run.extend(how.fix.then(|| "--fix".to_string()));
                run.extend(["--output-file".to_string(), target.output_file().display().to_string()]);
            }
            tools::command_in(dir.clone(), &run)
        }
        Linter::Dotnet { solution, .. } => {
            let Some(program) = tools::find_on_path("dotnet") else { bail!("dotnet was not found on PATH") };
            let mut args: Vec<OsString> = vec!["format".into(), solution.into()];
            if !how.fix {
                args.push("--verify-no-changes".into());
            }
            args.extend(["--report".into(), target.output_file().into()]);
            if !files.is_empty() {
                args.push("--include".into());
                args.extend(files.iter().map(|file| from(target.workspace(), file).into()));
            }
            // Its report's words are read, and its build nodes would outlive the run.
            let env = [("DOTNET_CLI_UI_LANGUAGE", "en"), ("MSBUILDDISABLENODEREUSE", "1")];
            let env = env.map(|(name, value)| (name.into(), value.into())).to_vec();
            Ok(Spec { program, args, dir: target.workspace().to_path_buf(), env })
        }
    }
}

/// What keeps a target from linting before it runs: no such folder, no node_modules, no Nx or ESLint in them, or an
/// executor that isn't installed.
pub fn setup_problem(target: &Target) -> Option<SetupError> {
    let workspace = target.workspace();
    if !workspace.is_dir() {
        let message = format!("{} isn't there", workspace.display());
        let hint = "fix the folder in the profile".to_string();
        return Some(SetupError::new(SetupKind::FolderMissing, message, hint));
    }
    if matches!(target.linter, Linter::Command { .. } | Linter::Dotnet { .. }) {
        return None;
    }
    let install = || "install_packages installs them".to_string();
    if !workspace.join(MODULES).exists() && eslint_package(workspace).is_none() {
        let message = format!("{} has no node_modules", workspace.display());
        return Some(SetupError::new(SetupKind::PackagesMissing, message, install()));
    }
    match &target.linter {
        Linter::Nx { executor, .. } => {
            if tools::nx_script(workspace).is_none() {
                let message = format!("{} has no Nx in node_modules", workspace.display());
                return Some(SetupError::new(SetupKind::PackagesMissing, message, install()));
            }
            executor_problem(workspace, executor)
        }
        Linter::Eslint { dir } => eslint_script(dir).is_none().then(|| {
            let message = format!("{} has no ESLint in node_modules", dir.display());
            SetupError::new(SetupKind::PackagesMissing, message, install())
        }),
        Linter::Command { .. } | Linter::Dotnet { .. } => None,
    }
}

/// An executor whose package isn't in node_modules.
pub(super) fn executor_problem(workspace: &Path, executor: &str) -> Option<SetupError> {
    let package = executor.split(':').next().filter(|package| !package.is_empty())?;
    let folder = package.split('/').fold(workspace.join(MODULES), |folder, part| folder.join(part));
    if package == NX_OWN || folder.join("package.json").is_file() {
        return None;
    }
    let hint = match MOVED.iter().find(|(old, _)| *old == package) {
        Some((_, now)) => format!("use \"{now}\" as its lint target's executor - {package} is gone"),
        None => format!("install {package}, or give its lint target an executor that's installed"),
    };
    Some(SetupError::new(
        SetupKind::ExecutorMissing,
        format!("{executor} can't be resolved: {package} isn't installed"),
        hint,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, write};

    fn entry(key: &str, dir: &str, run: &[&str]) -> LintEntry {
        let run = run.iter().map(|word| word.to_string()).collect();
        LintEntry { key: key.into(), dir: dir.into(), run, ..LintEntry::default() }
    }

    fn folders(root: &Path, folders: Vec<LintEntry>) -> Vec<Target> {
        discover(root, &[], &LintSettings { folders, ..LintSettings::default() })
    }

    /// ESLint as far as lazyrunner looks, in a folder's node_modules.
    fn eslint_in(folder: &Path) {
        let package = folder.join("node_modules/eslint");
        write(package.join("package.json"), r#"{ "version": "9.39.2", "bin": { "eslint": "bin/eslint.js" } }"#);
        write(package.join("bin/eslint.js"), "");
    }

    #[test]
    fn a_folder_that_is_no_app_lints_with_a_parents_eslint_and_its_config() {
        let temp = TempDir::new("lint-folder");
        let root = temp.path();
        eslint_in(root);
        write(root.join(".eslintrc.json"), "{}");
        write(root.join("tests/e2e/a.ts"), "");

        let targets = folders(root, vec![entry("e2e", "tests/e2e", &[]), entry("gone", "tests/gone", &[])]);

        let e2e = &targets[0];
        assert_eq!((e2e.key.as_str(), e2e.name.as_str(), e2e.app.as_str()), ("lint:e2e", "e2e", ""));
        assert_eq!(setup_problem(e2e), None, "the parent's packages do");
        assert_eq!(e2e.output_file(), root.join("node_modules/.cache/lazyrunner/lint/e2e.json"));
        assert!(needs_legacy_mode(e2e.workspace()), "the parent's .eslintrc.json");
        let gone = setup_problem(&targets[1]).unwrap();
        assert_eq!(gone.kind, SetupKind::FolderMissing);
    }

    #[test]
    fn a_command_that_asks_for_eslints_json_is_told_where_to_write_it_and_any_other_runs_as_it_is() {
        let temp = TempDir::new("lint-command");
        let root = temp.path();
        std::fs::create_dir_all(root.join("tests")).unwrap();
        let json = entry("json", "tests", &["git", "lint", "--format", "json"]);
        let env = vec![("CI".to_string(), "true".to_string())];
        let targets = folders(root, vec![LintEntry { env, ..json }, entry("plain", "tests", &["git", "lint"])]);
        let args = |target: &Target, how: &How| {
            let spec = command(target, how, &[]).unwrap();
            assert_eq!(spec.dir, root.join("tests"));
            spec.args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect::<Vec<_>>()
        };

        let output = targets[0].output_file().display().to_string();
        let fix = How { fix: true, ..How::default() };
        assert_eq!(args(&targets[0], &How::default()), ["lint", "--format", "json", "--output-file", &output]);
        assert_eq!(args(&targets[0], &fix)[3..], ["--fix", "--output-file", &output]);
        assert_eq!(command(&targets[0], &fix, &[]).unwrap().env, [("CI".into(), "true".into())]);
        assert_eq!(args(&targets[1], &How::default()), ["lint"]);
        assert!(targets[0].structured() && !targets[1].structured());
        assert!(!targets[0].takes_files());
    }

    #[test]
    fn dotnet_format_checks_a_solution_or_some_files_of_it_and_changes_them_only_to_fix() {
        if tools::find_on_path("dotnet").is_none() {
            return;
        }
        let solution = Path::new("/repo/api/Shop.slnx").to_path_buf();
        let linter = Linter::Dotnet { solution: solution.clone(), apps: vec!["orders".into()], folders: Vec::new() };
        let target =
            Target { key: "dotnet:shop".into(), name: "Shop".into(), app: "orders".into(), linter, env: Vec::new() };
        let args = |how: &How, files: &[PathBuf]| {
            let args = command(&target, how, files).unwrap().args;
            args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect::<Vec<_>>()
        };
        let report = target.output_file().display().to_string();
        let (fix, all) = (How { fix: true, ..How::default() }, solution.display().to_string());

        assert_eq!(args(&How::default(), &[]), ["format", &all, "--verify-no-changes", "--report", &report]);
        let some = args(&fix, &[PathBuf::from("/repo/api/Orders/P.cs")]);
        assert_eq!(some, ["format", &all, "--report", &report, "--include", "Orders/P.cs"]);
        let outside = args(&How::default(), &[PathBuf::from("/repo/src/Api/P.cs")]);
        assert_eq!(outside.last().map(String::as_str), Some("../src/Api/P.cs"), "dotnet format skips an absolute one");
        assert!(target.reads("a/P.CS") && !target.reads("a/p.ts"));
        let suppress = How { baseline: Some(super::super::lint_baseline::Baseline::All), ..How::default() };
        assert!(target.takes(&fix) && !target.takes(&suppress), "dotnet format has no suppressions");
    }

    #[test]
    fn the_profiles_variables_win_over_lazyrunners() {
        if tools::find_on_path("node").is_none() {
            return;
        }
        let temp = TempDir::new("lint-env");
        eslint_in(temp.path());
        write(temp.join(".eslintrc.json"), "{}");
        let own = |value: &str| LintEntry { env: vec![(LEGACY_ENV.into(), value.into())], ..entry("own", "", &[]) };
        let targets = folders(temp.path(), vec![entry("found", "", &[]), own("true")]);

        let env = |target: &Target| command(target, &How::default(), &[]).unwrap().env;

        assert_eq!(env(&targets[0]), [(LEGACY_ENV.into(), "false".into())]);
        assert_eq!(env(&targets[1]), [(LEGACY_ENV.into(), "true".into())]);
        let command = folders(temp.path(), vec![entry("command", "", &["git", "lint"])]);
        assert_eq!(env(&command[0]), [(LEGACY_ENV.into(), "false".into())], "a command of the profile's too");
    }
}
