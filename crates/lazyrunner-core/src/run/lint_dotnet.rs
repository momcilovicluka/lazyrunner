//! Lint for .NET (#125): `dotnet format --verify-no-changes` on each solution with a .NET app's project - or on the
//! project itself, in no solution - that has an `.editorconfig` to go by. Its JSON report says what it would change:
//! formatting, and the code style and analyzer rules the `.editorconfig` turns on. The check fails on any of them, so
//! each counts as an error here, whatever its severity there.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::Result;
use regex::Regex;
use serde_json::Value;

use super::audit::{project_key, solution_projects, solutions};
use super::lint::{Finding, Level, Parsed, relative};
use super::lint_target::{Linter, Target};
use crate::json::text as string;
use crate::profile::{App, AppKind, LintSettings};

const CONFIG: &str = ".editorconfig";
/// What dotnet format formats: never without a fix, unlike an analyzer's finding.
const FORMATTING: [&str; 5] = ["WHITESPACE", "FINALNEWLINE", "ENDOFLINE", "CHARSET", "IMPORTS"];
/// The SDK's code style rules, which come with a fix.
const STYLE: &str = "IDE";
/// Why its findings aren't suppressed.
pub const NO_SUPPRESSIONS: &str = "dotnet format keeps no suppressions - the .editorconfig says which rules count";
/// What it prints when a project didn't load well: it skips one it can't load, and goes on.
pub const LOAD_WARNING: &str = "Warnings were encountered while loading the workspace";
pub const LOAD_NOTE: &str =
    "dotnet format met warnings loading it, so a project it couldn't load wasn't checked - build it to see why";
/// What it exits with: nothing to change (or all of it fixed), and something to.
pub const EXITS: [i32; 2] = [0, 2];
/// The files it reads.
pub const READS: [&str; 2] = ["cs", "vb"];

/// The solutions (or projects) that hold the .NET apps whose lint the profile leaves to lazyrunner, each once with its
/// apps and their variables.
pub fn targets(root: &Path, apps: &[App], settings: &LintSettings) -> Vec<Target> {
    let left = |app: &&App| settings.apps.get(&app.key).is_none_or(|own| !own.off && own.run.is_empty());
    let projects: Vec<(&App, PathBuf)> = apps
        .iter()
        .filter(left)
        .filter_map(|app| match &app.kind {
            AppKind::Dotnet { project, .. } => Some((app, super::build::normalize(&root.join(project)))),
            AppKind::Npm { .. } | AppKind::Command(_) => None,
        })
        .filter(|(_, project)| has_config(root, project))
        .collect();
    if projects.is_empty() {
        return Vec::new();
    }
    let solutions: Vec<_> = solutions(root).into_iter().map(|path| (solution_projects(&path), path)).collect();
    let mut found: Vec<Target> = Vec::new();
    for (app, project) in projects {
        let key = project_key(&project);
        let holds = solutions.iter().find(|(projects, _)| projects.contains(&key));
        let own = HashSet::from([key]);
        let folders = holds.map_or(&own, |(projects, _)| projects);
        let mut folders: Vec<String> =
            folders.iter().filter_map(|project| Some(project.rsplit_once('/')?.0.to_string())).collect();
        folders.sort();
        let solution = holds.map_or(project, |(_, solution)| solution.clone());
        let env = settings.apps.get(&app.key).map(|own| own.env.clone()).unwrap_or_default();
        let key = format!("dotnet:{}", solution.display());
        if let Some(known) = found.iter_mut().find(|known| known.key == key) {
            known.env.extend(env);
            if let Linter::Dotnet { apps, .. } = &mut known.linter {
                apps.push(app.key.clone());
            }
            known.app.clear();
            continue;
        }
        let name = solution.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let linter = Linter::Dotnet { solution, apps: vec![app.key.clone()], folders };
        found.push(Target { key, name, app: app.key.clone(), linter, env });
    }
    apart(root, found)
}

/// Solutions with the same name, named with their folder: `api/Shop`.
fn apart(root: &Path, found: Vec<Target>) -> Vec<Target> {
    let names: Vec<String> = found.iter().map(|target| target.name.clone()).collect();
    let shared = |name: &str| names.iter().filter(|other| *other == name).count() > 1;
    let full = |target: &Target| match &target.linter {
        Linter::Dotnet { solution, .. } => relative(root, &solution.with_extension("").to_string_lossy()),
        _ => target.name.clone(),
    };
    found
        .into_iter()
        .map(|target| Target { name: if shared(&target.name) { full(&target) } else { target.name.clone() }, ..target })
        .collect()
}

/// Whether a project has an `.editorconfig`: beside it, or in a folder above it in the repo.
fn has_config(root: &Path, project: &Path) -> bool {
    project.ancestors().skip(1).take_while(|folder| folder.starts_with(root)).any(|dir| dir.join(CONFIG).is_file())
}

/// Reads dotnet format's report, paths from the repo's folder with forward slashes: what it would change - or did,
/// without `--verify-no-changes` - each once, though a project with many target frameworks reports it for each.
pub fn parse(text: &str, root: &Path) -> Result<Parsed> {
    static SEVERITY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?:error|warning|info|hidden) \S+: ").expect("a valid pattern"));
    let documents: Vec<Value> = serde_json::from_str(text.trim_start_matches('\u{feff}').trim())?;
    let mut findings: Vec<Finding> = Vec::new();
    for document in &documents {
        let file = relative(root, &string(&document["FilePath"]));
        for change in document["FileChanges"].as_array().into_iter().flatten() {
            let rule = string(&change["DiagnosticId"]);
            findings.push(Finding {
                file: file.clone(),
                line: change["LineNumber"].as_u64().unwrap_or(0),
                column: change["CharNumber"].as_u64().unwrap_or(0),
                severity: Level::Error,
                message: SEVERITY.replace(&string(&change["FormatDescription"]), "").into_owned(),
                fixable: FORMATTING.contains(&rule.as_str()) || rule.starts_with(STYLE),
                rule: Some(rule),
                ..Finding::default()
            });
        }
    }
    let place = |finding: &Finding| (finding.file.clone(), finding.line, finding.column, finding.rule.clone());
    findings.sort_by_key(place);
    findings.dedup();
    let mut files: Vec<&str> = findings.iter().map(|finding| finding.file.as_str()).collect();
    files.dedup();
    Ok(Parsed { files: files.len(), findings, ..Parsed::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{Health, LintEntry};
    use crate::testing::{TempDir, write};

    fn app(key: &str, project: &str) -> App {
        let kind =
            AppKind::Dotnet { project: project.into(), launch_profile: String::new(), swagger: None, args: Vec::new() };
        App {
            key: key.into(),
            name: key.into(),
            icon: None,
            nerd_icon: None,
            kind,
            tests: Vec::new(),
            migrations: None,
            env: Vec::new(),
            depends_on: Vec::new(),
            health: Health::default(),
            restart_on_crash: false,
            log_file: None,
            enabled: true,
        }
    }

    #[test]
    fn a_solution_lints_once_for_its_apps_and_only_with_an_editorconfig() {
        let temp = TempDir::new("lint-dotnet");
        let root = temp.path();
        let solution =
            r#"<Solution><Project Path="Orders/Orders.csproj" /><Project Path="Billing/Billing.csproj" /></Solution>"#;
        write(root.join("api/Shop.slnx"), solution);
        write(root.join("api/.editorconfig"), "");
        write(root.join("tools/Alone/.editorconfig"), "");
        let apps = [
            app("orders", "api/Orders/Orders.csproj"),
            app("billing", "api/Billing/Billing.csproj"),
            app("alone", "tools/Alone/Alone.csproj"),
            app("bare", "tools/Bare/Bare.csproj"),
        ];

        let found = targets(root, &apps, &LintSettings::default());

        let said: Vec<(&str, &str)> = found.iter().map(|target| (target.name.as_str(), target.app.as_str())).collect();
        assert_eq!(said, [("Shop", ""), ("Alone", "alone")], "bare has no .editorconfig");
        assert!(found[0].lints("orders") && found[0].lints("billing") && !found[0].lints("alone"));
        assert!(found[1].lints("alone"));
        assert!(
            found[0].holds(&root.join("api/Orders/a.cs")).is_some() && found[0].holds(&root.join("api/b.cs")).is_none()
        );
        assert!(found[1].holds(&root.join("tools/Alone/In/a.cs")).is_some());

        let off = LintEntry { off: true, ..LintEntry::default() };
        let env = LintEntry { env: vec![("CI".into(), "1".into())], ..LintEntry::default() };
        let own = [("orders".to_string(), off.clone()), ("billing".into(), env), ("alone".into(), off)].into();
        let found = targets(root, &apps, &LintSettings { apps: own, folders: Vec::new() });
        assert_eq!(found.len(), 1, "alone's is off");
        assert_eq!((found[0].app.as_str(), found[0].env.len()), ("billing", 1));
    }

    #[test]
    fn solutions_with_one_name_are_told_apart_by_their_folder() {
        let temp = TempDir::new("lint-dotnet-names");
        let root = temp.path();
        write(root.join(".editorconfig"), "");
        for folder in ["api", "tools"] {
            let solution = r#"<Solution><Project Path="App/App.csproj" /></Solution>"#;
            write(root.join(folder).join("Shop.slnx"), solution);
        }
        let apps = [app("api", "api/App/App.csproj"), app("tools", "tools/App/App.csproj")];

        let found = targets(root, &apps, &LintSettings::default());

        let names: Vec<&str> = found.iter().map(|target| target.name.as_str()).collect();
        assert_eq!(names, ["api/Shop", "tools/Shop"]);
    }

    #[test]
    fn a_report_becomes_findings_each_once_and_all_of_them_errors() {
        let report = r#"[
            { "FileName": "P.cs", "FilePath": "C:\\repo\\api\\P.cs", "FileChanges": [
                { "LineNumber": 5, "CharNumber": 4, "DiagnosticId": "WHITESPACE", "FormatDescription": "Fix whitespace formatting. Insert '\\s'." } ] },
            { "FileName": "P.cs", "FilePath": "C:\\repo\\api\\P.cs", "FileChanges": [
                { "LineNumber": 3, "CharNumber": 1, "DiagnosticId": "CA1051", "FormatDescription": "warning CA1051: Do not declare visible instance fields" } ] },
            { "FileName": "P.cs", "FilePath": "C:\\repo\\api\\P.cs", "FileChanges": [
                { "LineNumber": 3, "CharNumber": 1, "DiagnosticId": "CA1051", "FormatDescription": "warning CA1051: Do not declare visible instance fields" } ] }
        ]"#;

        let parsed = parse(report, Path::new("C:/repo")).unwrap();

        assert_eq!((parsed.files, parsed.findings.len()), (1, 2), "one per framework is one");
        let [analyzer, space] = parsed.findings.as_slice() else { panic!("two") };
        assert_eq!((analyzer.file.as_str(), analyzer.line, analyzer.fixable), ("api/P.cs", 3, false));
        assert_eq!(analyzer.message, "Do not declare visible instance fields");
        assert_eq!((analyzer.severity, space.severity), (Level::Error, Level::Error));
        assert!(space.fixable);
        assert_eq!(parse("[]", Path::new("C:/repo")).unwrap(), Parsed::default());
    }
}
