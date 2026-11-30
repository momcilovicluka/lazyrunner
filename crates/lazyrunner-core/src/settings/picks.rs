//! What the repo already knows a field's answer to (#115), as `lazyrunner profile init` finds it: a .NET app's
//! `project` among the solution's .csproj files, its `launchProfile` among that project's launchSettings.json
//! profiles, an npm variant's `script` among package.json's scripts, an app key among the profile's apps; a path
//! completed with Tab and checked as it's typed. And a pasted connection string's password split off for the
//! credential store, so it never lands in a field.

use std::path::Path;

use serde_json::Value;

use super::fields::Kind;
use super::{Step, get};
use crate::json::{field, keys, text};
use crate::profile::pasted;
use crate::run::credentials::Password;

const CSPROJ: &str = ".csproj";
const LAUNCH_SETTINGS: [&str; 2] = ["Properties", "launchSettings.json"];
const PACKAGE_JSON: &str = "package.json";
/// The fields whose answers the repo knows.
const PROJECT: &str = "project";
const LAUNCH_PROFILE: &str = "launchProfile";
const SCRIPT: &str = "script";
const DIR: &str = "dir";
const APPS: &str = "apps";
const KEY: &str = "key";
/// The most completions a path offers.
const COMPLETIONS_MOST: usize = 12;

/// The values the repo offers for the field at `path` of the profile `profile` (an empty list: none).
pub fn for_field(root: &Path, profile: &Value, path: &[Step], kind: &Kind) -> Vec<String> {
    let Some(Step::Key(name)) = path.last() else { return app_keys(profile, kind) };
    let app = match path {
        [Step::Key(apps), Step::Index(_), ..] if apps == APPS => get(profile, &path[..2]),
        _ => None,
    };
    match (name.as_str(), app) {
        (PROJECT, Some(_)) if path.len() == 3 => projects(root),
        (LAUNCH_PROFILE, Some(app)) => launch_profiles(root, &text(field(app, PROJECT))),
        (SCRIPT, Some(app)) => scripts(root, &text(field(app, DIR))),
        _ => app_keys(profile, kind),
    }
}

fn app_keys(profile: &Value, kind: &Kind) -> Vec<String> {
    if !matches!(kind, Kind::Text { app_key: true, .. } | Kind::Words { app_key: true, .. }) {
        return Vec::new();
    }
    crate::json::list(field(profile, APPS)).into_iter().map(|app| text(field(app, KEY))).collect()
}

/// The runnable .NET projects in the repo (not the test projects), as paths from its root.
pub fn projects(root: &Path) -> Vec<String> {
    let files = crate::profiletools::init::scaffold_files(root);
    files
        .iter()
        .filter(|file| file.to_string_lossy().to_lowercase().ends_with(CSPROJ))
        .filter(|file| !crate::apptypes::is_test_project(&crate::json::read_text(file).unwrap_or_default()))
        .filter_map(|file| file.strip_prefix(root).ok())
        .map(|file| file.to_string_lossy().replace('\\', "/"))
        .collect()
}

/// The profiles in a project's launchSettings.json.
pub fn launch_profiles(root: &Path, project: &str) -> Vec<String> {
    let folder = root.join(project).parent().map(Path::to_path_buf).unwrap_or_else(|| root.to_path_buf());
    let settings = crate::json::read(&LAUNCH_SETTINGS.iter().fold(folder, |path, part| path.join(part)));
    settings
        .map(|settings| keys(field(&settings, "profiles")).into_iter().map(String::from).collect())
        .unwrap_or_default()
}

/// The scripts in an npm app's package.json.
pub fn scripts(root: &Path, dir: &str) -> Vec<String> {
    let package = crate::json::read(&root.join(dir).join(PACKAGE_JSON));
    package.map(|package| keys(field(&package, "scripts")).into_iter().map(String::from).collect()).unwrap_or_default()
}

/// Whether a path from the repo root is there.
pub fn exists(root: &Path, typed: &str) -> bool {
    !typed.trim().is_empty() && root.join(typed.trim()).exists()
}

/// The paths a typed path can go on to (folders end with `/`), and their longest common start.
pub fn complete(root: &Path, typed: &str) -> (Vec<String>, String) {
    let typed = typed.replace('\\', "/");
    let (folder, start) = typed.rsplit_once('/').map_or(("", typed.as_str()), |(folder, start)| (folder, start));
    let Ok(entries) = std::fs::read_dir(root.join(folder)) else { return (Vec::new(), typed.clone()) };
    let mut found: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let starts = name.to_lowercase().starts_with(&start.to_lowercase()) && !name.starts_with('.');
            let slash = if entry.path().is_dir() { "/" } else { "" };
            let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
            starts.then(|| format!("{prefix}{name}{slash}"))
        })
        .collect();
    found.sort();
    found.truncate(COMPLETIONS_MOST);
    let common = found.iter().skip(1).fold(found.first().cloned().unwrap_or_else(|| typed.clone()), |common, path| {
        common.chars().zip(path.chars()).take_while(|(a, b)| a.eq_ignore_ascii_case(b)).map(|(a, _)| a).collect()
    });
    let common = if common.len() < typed.len() { typed.clone() } else { common };
    (found, common)
}

/// A pasted value split: the connection string's parts a source's fields hold, and the password (for the store).
#[derive(Debug, PartialEq, Eq)]
pub struct Split {
    pub rest: String,
    pub password: Password,
    pub pasted: pasted::Pasted,
}

/// A value that holds a password (a connection string with `Password=`), split: the password for the credential
/// store, the rest for the field. `None` when it holds none.
pub fn split_secret(value: &str) -> Option<Split> {
    if !pasted::looks_like(value) {
        return None;
    }
    let read = pasted::read(value);
    let password = read.password.clone()?;
    let rest: Vec<&str> = value
        .split(';')
        .filter(|part| {
            let key = part.split('=').next().unwrap_or_default().trim().to_lowercase();
            !part.trim().is_empty() && key != "password" && key != "pwd"
        })
        .collect();
    Some(Split { rest: rest.join(";"), password, pasted: read })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::parse_path;
    use crate::testing::{TempDir, sample_profile, sample_repo};

    #[test]
    fn the_repo_offers_its_projects_launch_profiles_scripts_and_app_keys() {
        let temp = TempDir::new("settings-picks");
        let root = sample_repo(&temp.join("repo"));
        let profile: Value = serde_json::from_str(&std::fs::read_to_string(sample_profile()).unwrap()).unwrap();
        let text_kind = Kind::Text { path: true, command: false, app_key: false, pattern: None, least: 1, most: None };
        let projects = for_field(&root, &profile, &parse_path("apps[0].project"), &text_kind);
        assert!(projects.iter().any(|project| project.ends_with("Orders/Orders.csproj")), "{projects:?}");
        let launch = for_field(&root, &profile, &parse_path("apps[0].launchProfile"), &text_kind);
        assert!(!launch.is_empty(), "the project's launch profiles");
        let npm = profile["apps"].as_array().unwrap().iter().position(|app| app["type"] == "npm").unwrap();
        let scripts = for_field(&root, &profile, &parse_path(&format!("apps[{npm}].variants[0].script")), &text_kind);
        assert!(!scripts.is_empty(), "package.json's scripts");
        let keys = Kind::Words { path: false, app_key: true };
        assert!(for_field(&root, &profile, &parse_path("apps[0].dependsOn"), &keys).contains(&"orders".to_string()));
        let (found, common) = complete(&root, "serv");
        assert_eq!((found, common.as_str()), (vec!["services/".to_string()], "services/"));
        assert!(exists(&root, "services/Orders") && !exists(&root, "services/Nope"));
    }

    #[test]
    fn a_pasted_password_is_split_off_and_never_kept_with_the_rest() {
        let split = split_secret("Server=qa-sql.example.com;Database=Shop;User ID=reader;Password=s3cret;Encrypt=True")
            .expect("it holds a password");
        assert_eq!(split.password.expose(), "s3cret");
        assert_eq!(split.rest, "Server=qa-sql.example.com;Database=Shop;User ID=reader;Encrypt=True");
        assert_eq!(split.pasted.server.as_deref(), Some("qa-sql.example.com"));
        assert!(split_secret("Server=x;Database=y").is_none(), "no password, nothing to split");
        assert!(split_secret("just text").is_none());
    }
}
