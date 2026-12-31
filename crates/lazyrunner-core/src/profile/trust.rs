//! Trusting a repo's own profile. It says what lazyrunner runs, and a clone or a branch can bring one you haven't
//! seen, so it is used only once you trust it, and again after its file changes: the trust store keeps the hash you
//! trusted per file. Bundled profiles and your own come with lazyrunner or from you. A new worktree's profile, the
//! same file as one you trusted in another worktree of that repo, is trusted as it is (#36): nothing new runs.

use std::io::{self, Write};
use std::path::Path;

use serde_json::{Map, Value};

use super::{AppKind, Project, Source};
use crate::run::tools::git_common_dir;
use crate::run::worktrees::same_path;

fn store_key(project: &Project) -> String {
    project.path.display().to_string()
}

/// Whether the profile may run as it is: trusted with this hash, or - not in the store yet - [`carried_over`] from
/// another worktree of its repo, which records it.
pub fn is_trusted(project: &Project, store: &Path) -> bool {
    if project.source != Source::Repo {
        return true;
    }
    let trusted = read_store(store);
    if let Some(hash) = trusted.get(&store_key(project)) {
        return hash.as_str() == Some(project.file_hash.as_str());
    }
    let carried = carried_over(project, &trusted);
    if carried {
        let _ = approve(project, store);
    }
    carried
}

/// Whether the store trusts this same file (its hash) at another path whose checkout shares this one's git folder
/// (`git rev-parse --git-common-dir`): another worktree of the repo, so nothing new runs.
fn carried_over(project: &Project, trusted: &Map<String, Value>) -> bool {
    let hash = project.file_hash.as_str();
    let others: Vec<&String> =
        trusted.iter().filter(|(_, trusted)| trusted.as_str() == Some(hash)).map(|(path, _)| path).collect();
    if others.is_empty() {
        return false;
    }
    let Some(common) = project.path.parent().and_then(git_common_dir) else { return false };
    let checkout = |path: &&String| Path::new(path.as_str()).parent().and_then(git_common_dir);
    others.iter().filter_map(checkout).any(|other| same_path(&other, &common))
}

/// Trusts the profile as it is now. A store that's there but can't be read is left alone (an error), so the other
/// trusted files aren't forgotten.
pub fn approve(project: &Project, store: &Path) -> io::Result<()> {
    let (key, hash) = (store_key(project), Value::String(project.file_hash.clone()));
    let approved = crate::config::update(store, |trusted| {
        if trusted.is_null() {
            *trusted = Value::Object(Map::new());
        }
        let Value::Object(trusted) = trusted else {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the trust store must hold one JSON object"));
        };
        trusted.insert(key, hash);
        Ok(())
    });
    approved.map_err(io::Error::other)?
}

/// The trusted files and their hashes; a missing or broken store trusts nothing.
pub fn read_store(store: &Path) -> Map<String, Value> {
    match crate::json::read(store) {
        Some(Value::Object(trusted)) => trusted,
        _ => Map::new(),
    }
}

/// What a profile runs, one line per app, for the trust question.
pub fn summary(project: &Project) -> Vec<String> {
    project
        .apps
        .iter()
        .map(|app| match &app.kind {
            AppKind::Npm { dir, variants } => {
                let scripts: Vec<&str> = variants.iter().map(|variant| variant.script.as_str()).collect();
                format!("  {}: npm run {} in {dir}", app.name, scripts.join(" or "))
            }
            AppKind::Dotnet { project, launch_profile, .. } => {
                format!("  {}: dotnet build + run {project} (launch profile {launch_profile})", app.name)
            }
            AppKind::Command(command)
                if command.compose.as_ref().is_some_and(|compose| !compose.built_in.is_empty()) =>
            {
                services_summary(&app.name, command)
            }
            AppKind::Command(_) if super::services::is_installed(app) => {
                format!("  {}: the Windows service of the Seq installed here, started when it isn't running", app.name)
            }
            AppKind::Command(command) => {
                let place = if command.cwd.is_empty() { "the repo root".to_string() } else { command.cwd.clone() };
                let mut line = format!("  {}: {} in {place}", app.name, command.run.join(" "));
                for (what, words) in [("built with", &command.build), ("installed with", &command.install)] {
                    if !words.is_empty() {
                        line.push_str(&format!(", {what} {}", words.join(" ")));
                    }
                }
                let audited = command.audit.iter().flat_map(|audit| [&audit.vulnerable, &audit.outdated]).flatten();
                let audited: Vec<String> = audited.map(|tool| tool.run.join(" ")).collect();
                if !audited.is_empty() {
                    line.push_str(&format!(", audited with {}", audited.join(" and ")));
                }
                if let Some(migrations) = &command.migrations {
                    line.push_str(&format!(", migrated with {}", migrations.command.join(" ")));
                }
                line
            }
        })
        .collect()
}

/// The built-in services' line: the images they run, and those whose terms running them accepts.
fn services_summary(name: &str, command: &super::Command) -> String {
    let recipes: Vec<_> =
        command.compose.iter().flat_map(|compose| &compose.built_in).map(|service| service.recipe).collect();
    let images: Vec<&str> = recipes.iter().map(|recipe| recipe.image).collect();
    let terms: Vec<&str> = recipes.iter().filter(|recipe| recipe.accepts_terms).map(|recipe| recipe.name).collect();
    let accepting =
        if terms.is_empty() { String::new() } else { format!(", accepting the terms of {}", terms.join(" and ")) };
    format!("  {name}: {} in containers{accepting}", images.join(", "))
}

/// Asks before using a repo profile that isn't trusted yet, or changed since; `ask` shows the question and returns
/// the answer. True when it may run.
pub fn confirm(
    project: &Project,
    store: &Path,
    out: &mut dyn Write,
    ask: &mut dyn FnMut(&str) -> String,
) -> io::Result<bool> {
    if is_trusted(project, store) {
        return Ok(true);
    }
    let state = if read_store(store).contains_key(&store_key(project)) {
        "changed since you trusted it"
    } else {
        "is this repo's own profile for lazyrunner"
    };
    writeln!(out, "{} {state}. {} runs:", project.path.display(), project.name)?;
    for line in summary(project) {
        writeln!(out, "{line}")?;
    }
    let answer = ask("Trust it and run these? [y/N]");
    if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
        writeln!(out, "Not trusted - lazyrunner did not start.")?;
        return Ok(false);
    }
    approve(project, store)?;
    Ok(true)
}
