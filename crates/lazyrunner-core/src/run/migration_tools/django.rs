//! Django: `manage.py showmigrations --plan`, every app's migrations in the order they're applied, with what each one
//! needs (`--verbosity 2`). It reads the `django_migrations` table when there is one and never makes it. The whole
//! project is one set, its own apps' and those of the packages it uses, since they depend on each other.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use super::{Link, Listed, Migration, Target, is_plain};

pub const QUESTIONS: [&[&str]; 1] = [&["showmigrations", "--plan", "--verbosity", "2"]];
/// What it prints when there are none.
const NONE: &str = "(no migrations)";
/// What stands for before an app's first migration.
const ZERO: &str = "zero";

pub fn read(answers: &[Vec<String>]) -> Result<Listed, String> {
    static ROW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\[(?P<applied>[X ])\]  (?P<app>\w+)\.(?P<name>\S+)(?: \.\.\. \((?P<after>.*)\))?$")
            .expect("a valid pattern")
    });
    let lines = answers.first().map(Vec::as_slice).unwrap_or_default();
    let mut listed = Listed { items: Vec::new(), links: HashMap::new() };
    for line in lines.iter().map(|line| line.trim_end()) {
        if !(line.starts_with("[X]") || line.starts_with("[ ]")) {
            continue; // what the project's own code prints
        }
        let row = ROW.captures(line).ok_or_else(|| format!("showmigrations has a line that can't be read: {line}"))?;
        let after: Vec<String> =
            row.name("after").into_iter().flat_map(|after| after.as_str().split(", ")).map(String::from).collect();
        let app = format!("{}.", &row["app"]);
        let id = format!("{app}{}", &row["name"]);
        let follows = after.iter().filter(|needed| needed.starts_with(&app)).cloned().collect();
        listed.links.insert(id.clone(), Link { after, follows, file: None });
        listed.items.push(Migration { name: id.clone(), id, applied: Some(&row["applied"] == "X") });
    }
    if !listed.items.is_empty() {
        return Ok(listed);
    }
    let none = lines.iter().any(|line| line.trim() == NONE);
    Err(if none { "Django's apps have no migrations" } else { "showmigrations printed no list" }.into())
}

/// `migrate <app> <name>` goes either way: the one Django finds out from where the database is.
pub fn moving(target: Option<Target>) -> Result<Vec<String>, String> {
    let mut words: Vec<String> = vec!["migrate".into(), "--noinput".into()];
    let Some(Target { id, .. }) = target else { return Ok(words) };
    let named = id.split_once('.').filter(|(app, name)| is_plain(app) && is_plain(name) && *name != ZERO);
    let (app, name) = named.ok_or_else(|| format!("{id} can't be given to manage.py as a migration safely"))?;
    words.extend([app.into(), name.into()]);
    Ok(words)
}
