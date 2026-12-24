//! The packages an app's own dependency files name (#94), for whether it uses a database: `pyproject.toml` and
//! `requirements.txt`, `go.mod`, `Cargo.toml`, and a Java app's `pom.xml`, `build.gradle`, `build.gradle.kts` and
//! Gradle's version catalog. What only its tests or its build need is left out, and so is what another package brings
//! (`// indirect`). They're read as text, a line or a block at a time: a file that isn't what it should be names fewer.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

pub(super) mod gradle;
mod maven;
pub(super) mod toml;

/// The biggest dependency file read, and how many files one app's can be (its requirements include others).
const MOST_BYTES: u64 = 2 * 1024 * 1024;
const MOST_FILES: usize = 20;

fn pattern(regex: &str) -> Regex {
    Regex::new(regex).expect("a valid pattern")
}

/// A package's name as it's compared: any case, `_` and `-` the same (as pip and cargo have them).
pub fn normal(name: &str) -> String {
    name.trim().to_lowercase().replace('_', "-")
}

pub(super) fn read(path: &Path) -> Option<String> {
    let small = std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() <= MOST_BYTES);
    small.then(|| std::fs::read(path).ok()).flatten().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The packages the dependency files in `folder` name, as [`normal`] has them; `root` is the repo's, where a Gradle
/// build's catalog can be.
pub fn of(folder: &Path, root: &Path) -> BTreeSet<String> {
    let mut names = requirements(folder);
    let mut add = |file: &str, read_names: &dyn Fn(&str) -> Vec<String>| {
        names.extend(read(&folder.join(file)).map(|text| read_names(&text)).unwrap_or_default());
    };
    add("pyproject.toml", &toml::python);
    add("Cargo.toml", &toml::cargo);
    add("go.mod", &go);
    add("pom.xml", &maven::names);
    for build in ["build.gradle", "build.gradle.kts"] {
        add(build, &|text| gradle::names(text, &|| gradle::catalog(folder, root)));
    }
    names.iter().map(|name| normal(name)).filter(|name| !name.is_empty()).collect()
}

/// A requirement's package: `psycopg[binary]>=3.1; python_version > "3.9"` is psycopg.
fn requirement(text: &str) -> Option<String> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*(?P<name>[A-Za-z0-9][\w.-]*)"));
    NAME.captures(text).map(|found| found["name"].to_string())
}

/// The packages of `requirements.txt`, and of the files it includes (`-r base.txt`).
fn requirements(folder: &Path) -> Vec<String> {
    static INCLUDES: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*(?:-r|--requirement)[\s=]+(?P<file>\S+)"));
    let mut files: Vec<PathBuf> = vec![folder.join("requirements.txt")];
    let mut names = Vec::new();
    let mut at = 0;
    while let Some(file) = files.get(at).cloned() {
        at += 1;
        for line in read(&file).unwrap_or_default().lines() {
            if let Some(found) = INCLUDES.captures(line) {
                // Only a file beside or near this one: opening the map asks no other drive or computer for one.
                let included = file.with_file_name(&found["file"]);
                let is_near = !Path::new(&found["file"]).has_root();
                if is_near && files.len() < MOST_FILES && !files.contains(&included) {
                    files.push(included);
                }
                continue;
            }
            names.extend(requirement(line));
        }
    }
    names
}

/// The modules `go.mod` requires itself.
fn go(text: &str) -> Vec<String> {
    static REQUIRED: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^\s*(?:require\s+)?(?P<module>[\w-]+\.[\w.-]+/\S+)\s+v\d"));
    text.lines()
        .filter(|line| !line.contains("// indirect"))
        .filter_map(|line| REQUIRED.captures(line).map(|found| found["module"].to_string()))
        .collect()
}

#[cfg(test)]
#[path = "dependencies_tests.rs"]
mod tests;
