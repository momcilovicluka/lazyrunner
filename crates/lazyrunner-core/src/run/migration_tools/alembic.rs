//! Alembic: `history --verbose` for the revisions, from their files alone, and `current` for the ones the database is
//! at. `current` makes no `alembic_version` table from 1.4.3 on, so its version is asked first and an older one isn't
//! asked further. With `revision_environment` on even `history` runs env.py the way that makes it, so that's refused.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::{Link, Listed, Migration, Target, is_plain};

pub const QUESTIONS: [&[&str]; 3] = [&["--version"], &["history", "--verbose"], &["current"]];
/// The questions' places.
pub const VERSION: usize = 0;
const HISTORY: usize = 1;
const CURRENT: usize = 2;
/// The first version whose `current` leaves the database as it is.
const FIRST: (u32, u32, u32) = (1, 4, 3);
/// What Alembic puts before why it stopped.
pub const FAILED: &str = "FAILED: ";
/// What stands for no revision, or for one that isn't named: as an id they'd move the database somewhere else.
const RESERVED: [&str; 4] = ["base", "head", "heads", "current"];
/// What env.py logs for each database it opens.
const OPENED: &str = "Context impl ";
/// Its settings when nothing names another file, and the variable that can.
const SETTINGS: [&str; 2] = ["alembic.ini", "pyproject.toml"];
const SETTINGS_VARIABLE: &str = "ALEMBIC_CONFIG";

pub fn refusal(command: &[String], folder: &Path, env: &[(String, String)]) -> Option<String> {
    static ENVIRONMENT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?mi)^\s*revision_environment\s*[=:]\s*[\x22']?(?:true|yes|on|1|t|y)\b").expect("a valid pattern")
    });
    static DATABASES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^[ \t]*databases[ \t]*[=:][ \t]*\S").expect("a valid pattern"));
    settings(command, env).iter().find_map(|name| {
        let text = std::fs::read_to_string(folder.join(name)).ok()?;
        if ENVIRONMENT.is_match(&text) {
            return Some(format!(
                "{name} has revision_environment on: with it Alembic writes to the database when it's only asked for \
                 its history, so lazyrunner doesn't ask"
            ));
        }
        (!name.ends_with(".toml") && DATABASES.is_match(&text))
            .then(|| format!("{name} names several databases, and Alembic tells of them as one - ask alembic itself"))
    })
}

/// The files with its settings: the ones its command names (`-c`, `--config`), the app's variable, else the usual ones.
fn settings(command: &[String], env: &[(String, String)]) -> Vec<String> {
    let next = command.iter().skip(1).cloned().map(Some).chain([None]);
    let named: Vec<String> = command
        .iter()
        .zip(next)
        .filter_map(|(word, next)| match word.as_str() {
            "-c" | "--config" => next,
            word => word.strip_prefix("--config=").or_else(|| word.strip_prefix("-c")).map(String::from),
        })
        .collect();
    if !named.is_empty() {
        return named;
    }
    let variable = env.iter().find(|(name, _)| name == SETTINGS_VARIABLE).map(|(_, file)| vec![file.clone()]);
    variable.unwrap_or_else(|| SETTINGS.map(String::from).to_vec())
}

/// Whether this version can be asked where the database is.
pub fn check_version(lines: &[String], code: Option<i32>) -> Result<(), String> {
    static VERSION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\S+ ((\d+)\.(\d+)(?:\.(\d+))?\S*)$").expect("a valid pattern"));
    let (major, minor, patch) = FIRST;
    let too_old = |found: &str| {
        format!(
            "Alembic {major}.{minor}.{patch} or later is needed{found}: an older one writes to the database when it's \
             only asked where it is"
        )
    };
    if code != Some(0) {
        // Before 1.4.3 there was no --version: it says how it's used.
        let usage = lines.iter().any(|line| line.starts_with("usage: "));
        return if usage { Err(too_old("")) } else { Ok(()) };
    }
    let Some(found) = lines.iter().find_map(|line| VERSION.captures(line.trim())) else {
        return Err("Alembic didn't say its version, so lazyrunner doesn't ask it more".into());
    };
    let number = |at: usize| found.get(at).and_then(|part| part.as_str().parse::<u32>().ok()).unwrap_or(0);
    if (number(2), number(3), number(4)) < FIRST { Err(too_old(&format!(" (this is {})", &found[1]))) } else { Ok(()) }
}

/// A revision as `history --verbose` tells of it.
#[derive(Default)]
struct Revision {
    id: String,
    parents: Vec<String>,
    depends: Vec<String>,
    labels: Vec<String>,
    file: Option<PathBuf>,
    name: String,
}

pub fn read(answers: &[Vec<String>]) -> Result<Listed, String> {
    let answer = |at: usize| answers.get(at).map(Vec::as_slice).unwrap_or_default();
    let mut revisions = revisions(answer(HISTORY))?;
    if revisions.is_empty() {
        return Err("alembic history lists no revisions".into());
    }
    revisions.reverse(); // the newest came first
    let at = current(answer(CURRENT), &revisions)?;
    let labels: HashMap<String, String> = revisions
        .iter()
        .flat_map(|revision| revision.labels.iter().map(|label| (label.clone(), revision.id.clone())))
        .collect();
    let links: HashMap<String, Link> =
        revisions.iter().map(|revision| (revision.id.clone(), link(revision, &labels))).collect();
    let applied = applied(at, &links);
    let items = revisions
        .into_iter()
        .map(|revision| Migration {
            applied: Some(applied.contains(&revision.id)),
            name: if revision.name.is_empty() { revision.id.clone() } else { revision.name },
            id: revision.id,
        })
        .collect();
    Ok(Listed { items, links })
}

fn link(revision: &Revision, labels: &HashMap<String, String>) -> Link {
    let depends = revision.depends.iter().map(|id| labels.get(id).unwrap_or(id).clone());
    Link {
        after: revision.parents.iter().cloned().chain(depends).collect(),
        follows: revision.parents.clone(),
        file: revision.file.clone(),
    }
}

/// The revisions the database is at, and every one before them.
fn applied(at: Vec<String>, links: &HashMap<String, Link>) -> HashSet<String> {
    let (mut applied, mut open) = (HashSet::new(), at);
    while let Some(id) = open.pop() {
        if applied.insert(id.clone()) {
            open.extend(links.get(&id).into_iter().flat_map(|link| link.after.iter().cloned()));
        }
    }
    applied
}

fn revisions(lines: &[String]) -> Result<Vec<Revision>, String> {
    static REVISION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^Rev: (.+?)(?: \((?:head|branchpoint|mergepoint|current)\))*$").expect("a valid pattern")
    });
    let ids = |text: &str| text.split(", ").map(str::trim).filter(|id| *id != "<base>").map(String::from).collect();
    let mut found: Vec<Revision> = Vec::new();
    for line in lines.iter().map(|line| line.trim_end()) {
        if line.starts_with("Rev:") {
            let id = REVISION.captures(line).map(|found| found[1].to_string());
            let id = id.ok_or_else(|| format!("alembic history has a line that can't be read: {line}"))?;
            found.push(Revision { id, ..Revision::default() });
            continue;
        }
        let Some(revision) = found.last_mut() else { continue };
        if let Some(parents) = line.strip_prefix("Parent: ").or_else(|| line.strip_prefix("Merges: ")) {
            revision.parents = ids(parents);
        } else if let Some(depends) = line.strip_prefix("Also depends on: ") {
            revision.depends = ids(depends);
        } else if let Some(labels) = line.strip_prefix("Branch names: ") {
            revision.labels = ids(labels);
        } else if let Some(file) = line.strip_prefix("Path: ") {
            revision.file = Some(PathBuf::from(file));
        } else if let Some(said) = line.strip_prefix("    ").filter(|_| revision.name.is_empty()) {
            revision.name = said.trim().to_string();
        }
    }
    Ok(found)
}

/// The revisions `current` prints, among what env.py prints and logs.
fn current(lines: &[String], revisions: &[Revision]) -> Result<Vec<String>, String> {
    static AT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\S+)(?: \([a-z ]+\))*$").expect("a valid pattern"));
    if lines.iter().filter(|line| line.contains(OPENED)).count() > 1 {
        return Err("env.py opens several databases, and Alembic tells of them as one - ask alembic itself".into());
    }
    let known: HashSet<&str> = revisions.iter().map(|revision| revision.id.as_str()).collect();
    let at = lines.iter().filter_map(|line| Some(AT.captures(line.trim())?.get(1)?.as_str()));
    Ok(at.filter(|id| known.contains(id)).map(String::from).collect())
}

pub fn moving(target: Option<Target>) -> Result<Vec<String>, String> {
    let Some(Target { id, back }) = target else { return Ok(vec!["upgrade".into(), "heads".into()]) };
    if !is_plain(id) || id.contains('-') || RESERVED.contains(&id) {
        return Err(format!("{id} can't be given to alembic as a revision safely"));
    }
    let way = if back { "downgrade" } else { "upgrade" };
    Ok(vec![way.into(), id.into()])
}
