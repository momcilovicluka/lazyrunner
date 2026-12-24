//! The packages a `pyproject.toml` and a `Cargo.toml` name: their entries one after another, an array's lines
//! together - as much of TOML as a dependency takes.

use std::sync::LazyLock;

use regex::Regex;

use super::{pattern, requirement};

/// A `key = value` and the table it's in; an array's value is all its lines.
pub struct Entry {
    pub table: String,
    pub key: String,
    pub value: String,
}

const QUOTES: [char; 2] = ['"', '\''];

/// A line without its comment, and how many more arrays it opens than it closes, neither counted inside quotes.
fn bare(line: &str) -> (&str, i32) {
    let (mut quote, mut open) = (None, 0);
    for (at, c) in line.char_indices() {
        match (quote, c) {
            (Some(within), _) if within == c => quote = None,
            (None, '#') => return (&line[..at], open),
            (None, '[') => open += 1,
            (None, ']') => open -= 1,
            (None, _) if QUOTES.contains(&c) => quote = Some(c),
            _ => {}
        }
    }
    (line, open)
}

pub fn entries(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let (mut table, mut open) = (String::new(), 0);
    let mut long_text: Option<&str> = None;
    for line in text.lines() {
        if let Some(end) = long_text {
            long_text = long_text.filter(|_| !line.contains(end));
            continue;
        }
        let (said, opened) = bare(line);
        let said = said.trim();
        if open > 0 {
            open += opened;
            if let Some(entry) = entries.last_mut() {
                entry.value.push('\n');
                entry.value.push_str(said);
            }
            continue;
        }
        if said.starts_with('[') {
            table = said.trim_matches(|c: char| c == '[' || c == ']' || c.is_whitespace()).to_string();
            continue;
        }
        let Some((key, value)) = said.split_once('=') else { continue };
        long_text = ["\"\"\"", "'''"].into_iter().find(|quotes| line.matches(quotes).count() == 1);
        open = opened.max(0);
        let key = key.trim().trim_matches(QUOTES).to_string();
        entries.push(Entry { table: table.clone(), key, value: value.trim().to_string() });
    }
    entries
}

/// The texts in a value: `["fastapi>=0.110", "psycopg[binary]"]`.
pub fn texts(value: &str) -> impl Iterator<Item = &str> {
    static TEXT: LazyLock<Regex> = LazyLock::new(|| pattern(r#""([^"\n]*)"|'([^'\n]*)'"#));
    TEXT.captures_iter(value).filter_map(|found| found.get(1).or_else(|| found.get(2))).map(|text| text.as_str())
}

/// Extras that are for working on the project, not for running it.
const FOR_TESTS: [&str; 4] = ["test", "tests", "testing", "dev"];

/// The packages a `pyproject.toml` names: its project's, its extras' and Poetry's.
pub fn python(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for entry in entries(text) {
        match entry.table.as_str() {
            "project" if entry.key == "dependencies" => names.extend(texts(&entry.value).filter_map(requirement)),
            "project.optional-dependencies" if FOR_TESTS.contains(&entry.key.as_str()) => {}
            "project.optional-dependencies" => names.extend(texts(&entry.value).filter_map(requirement)),
            "tool.poetry.dependencies" => names.push(entry.key),
            _ => {}
        }
    }
    names
}

/// The crates a `Cargo.toml` names, by the name they have on crates.io. A workspace's own list counts where there's no
/// package beside it: an app run from there can use any of them.
pub fn cargo(text: &str) -> Vec<String> {
    static TABLE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^(?P<workspace>workspace\.)?(?:target\..+\.)?dependencies(?:\.(?P<name>[^.]+))?$"));
    static PACKAGE: LazyLock<Regex> = LazyLock::new(|| pattern(r#"\bpackage\s*=\s*"(?P<name>[^"]+)""#));
    let entries = entries(text);
    let is_package = entries.iter().any(|entry| entry.table == "package");
    let mut names = Vec::new();
    for entry in &entries {
        let Some(table) = TABLE.captures(&entry.table) else { continue };
        if table.name("workspace").is_some() && is_package {
            continue;
        }
        match table.name("name") {
            Some(_) if entry.key == "package" => names.extend(texts(&entry.value).map(str::to_string)),
            Some(name) => names.push(name.as_str().trim_matches(QUOTES).to_string()),
            None => {
                let renamed = PACKAGE.captures(&entry.value).map(|found| found["name"].to_string());
                let key = entry.key.split('.').next().unwrap_or_default();
                names.push(renamed.unwrap_or_else(|| key.to_string()));
            }
        }
    }
    names
}

/// A version catalog's tables a Gradle build names its libraries by.
#[derive(Default)]
pub struct Tables {
    /// Each library's alias, and its artifact.
    pub libraries: Vec<(String, String)>,
    /// Each bundle's alias, and its libraries' aliases.
    pub bundles: Vec<(String, Vec<String>)>,
}

pub fn catalog(text: &str) -> Tables {
    static NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r#"\bname\s*=\s*"(?P<name>[^"]+)""#));
    static MODULE: LazyLock<Regex> = LazyLock::new(|| pattern(r#"["'][\w.-]+:(?P<name>[\w.-]+)"#));
    let mut tables = Tables::default();
    for entry in entries(text) {
        match entry.table.as_str() {
            "libraries" => {
                let found = NAME.captures(&entry.value).or_else(|| MODULE.captures(&entry.value));
                tables.libraries.extend(found.map(|found| (entry.key, found["name"].to_string())));
            }
            "bundles" => tables.bundles.push((entry.key, texts(&entry.value).map(str::to_string).collect())),
            _ => {}
        }
    }
    tables
}
