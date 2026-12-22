//! The errors a repo lives with for now (#125): ESLint's own `eslint-suppressions.json`, in the folder ESLint runs in,
//! which says how many errors of each rule each file may have. lazyrunner reads and writes it itself, as ESLint's
//! command line does (9.24 and later) - Nx's lint executor runs ESLint through its class, which knows nothing of the
//! file - so an Nx project, an app with an older ESLint and one with ESLint itself all get the same answer.
//!
//! `dotnet format` has no such file, so a .NET solution's are lazyrunner's own ([`OWN`]), kept in this checkout's state:
//! the same counts, by the files' paths from the repo.
//!
//! A file's errors of a rule are suppressed while there are no more of them than the file allows; one more, and all of
//! them count again, as ESLint can't tell which is new. Warnings are never suppressed.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::lint::{Finding, Level, relative};

pub const FILE: &str = "eslint-suppressions.json";
pub const OWN: &str = "lint-baseline.json";

/// What a lint run does to the suppressions once it has linted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Baseline {
    /// Every error there is now is suppressed.
    All,
    /// Those of these rules are.
    Rules(Vec<String>),
    /// Those that aren't there any more are dropped.
    Prune,
}

/// How a lint run goes: without Nx's cache, with ESLint's `--fix`, and what it does to the suppressions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct How {
    pub skip_cache: bool,
    pub fix: bool,
    pub baseline: Option<Baseline>,
}

impl How {
    /// Whether it changes files of the repo.
    pub fn writes(&self) -> bool {
        self.fix || self.baseline.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Allowed {
    count: usize,
}

/// The suppressions of one ESLint folder: by file (from that folder, with `/`), then by rule.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suppressions(BTreeMap<String, BTreeMap<String, Allowed>>);

/// A suppressions file's name, for what's said of it.
fn named(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// A finding's file as the suppressions of `folder` name it; `None` outside the folder.
fn key(root: &Path, folder: &Path, file: &str) -> Option<String> {
    let path = root.join(file).to_string_lossy().replace('\\', "/");
    let key = relative(folder, &path);
    (key != path).then_some(key)
}

/// How many errors of each rule each file has, suppressed or not.
fn errors(findings: &[Finding], root: &Path, folder: &Path) -> HashMap<(String, String), usize> {
    let mut counts = HashMap::new();
    for finding in findings.iter().filter(|finding| finding.severity == Level::Error) {
        let Some(place) = key(root, folder, &finding.file).zip(finding.rule.clone()) else { continue };
        *counts.entry(place).or_default() += 1;
    }
    counts
}

impl Suppressions {
    /// The suppressions `path` keeps: none without the file, an error when it can't be read.
    pub fn read(path: &Path) -> Result<Self, String> {
        let name = named(path);
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(format!("{name} couldn't be read: {error}")),
        };
        serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|error| format!("{name} couldn't be read: {error}"))
    }

    /// Kept in `path` as ESLint writes it: sorted, two spaces, no line at the end.
    pub fn write(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        std::fs::write(path, text).map_err(|error| format!("{} couldn't be written: {error}", named(path)))
    }

    /// Says of each finding whether it's suppressed.
    pub fn mark(&self, findings: &mut [Finding], root: &Path, folder: &Path) {
        let counts = if self.0.is_empty() { HashMap::new() } else { errors(findings, root, folder) };
        for finding in findings {
            let place = key(root, folder, &finding.file).zip(finding.rule.clone());
            finding.suppressed = finding.severity == Level::Error
                && place.is_some_and(|(file, rule)| {
                    let allowed = self.0.get(&file).and_then(|rules| rules.get(&rule));
                    allowed
                        .is_some_and(|allowed| counts.get(&(file, rule)).is_some_and(|count| *count <= allowed.count))
                });
        }
    }

    /// Allows the errors these findings have now - of `rules` alone when named.
    pub fn allow(&mut self, findings: &[Finding], rules: Option<&[String]>, root: &Path, folder: &Path) {
        for ((file, rule), count) in errors(findings, root, folder) {
            if rules.is_none_or(|rules| rules.contains(&rule)) {
                self.0.entry(file).or_default().insert(rule, Allowed { count });
            }
        }
    }

    /// Allows the linted files no more than they have now; how many errors fewer that is.
    pub fn trim(&mut self, findings: &[Finding], linted: &[String], root: &Path, folder: &Path) -> usize {
        let counts = errors(findings, root, folder);
        let mut dropped = 0;
        for file in linted.iter().filter_map(|file| key(root, folder, file)) {
            let Some(rules) = self.0.get_mut(&file) else { continue };
            rules.retain(|rule, allowed| {
                let left = counts.get(&(file.clone(), rule.clone())).copied().unwrap_or(0).min(allowed.count);
                dropped += allowed.count - left;
                allowed.count = left;
                left > 0
            });
        }
        self.0.retain(|_, rules| !rules.is_empty());
        dropped
    }

    /// Drops the files that aren't in `folder` any more; how many errors they were allowed.
    pub fn drop_gone(&mut self, folder: &Path) -> usize {
        let before = self.allowed();
        self.0.retain(|file, _| folder.join(file).exists());
        before - self.allowed()
    }

    /// The files it allows errors, from its folder.
    pub fn files(&self) -> impl Iterator<Item = &String> {
        self.0.keys()
    }

    /// The errors allowed in all.
    fn allowed(&self) -> usize {
        self.0.values().flat_map(BTreeMap::values).map(|allowed| allowed.count).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, write};

    fn finding(file: &str, rule: &str, severity: Level) -> Finding {
        Finding { file: format!("spa/{file}"), rule: Some(rule.into()), severity, ..Finding::default() }
    }

    fn suppressed(findings: &[Finding]) -> Vec<bool> {
        findings.iter().map(|finding| finding.suppressed).collect()
    }

    #[test]
    fn a_rules_errors_in_a_file_are_suppressed_until_there_is_one_more_than_allowed() {
        let temp = TempDir::new("lint-suppressed");
        let (root, folder) = (temp.path(), temp.path().join("spa"));
        write(folder.join(FILE), r#"{ "src/a.ts": { "no-var": { "count": 2 } } }"#);
        let kept = Suppressions::read(&folder.join(FILE)).unwrap();
        let var = finding("src/a.ts", "no-var", Level::Error);
        let warning = finding("src/a.ts", "no-var", Level::Warning);
        let mut findings = vec![var.clone(), var.clone(), warning, finding("src/b.ts", "no-var", Level::Error)];

        kept.mark(&mut findings, root, &folder);
        assert_eq!(suppressed(&findings), [true, true, false, false], "not a warning, nor another file's");

        findings.push(var);
        kept.mark(&mut findings, root, &folder);
        assert_eq!(suppressed(&findings), [false; 5], "all of them count again");
    }

    #[test]
    fn the_file_is_written_as_eslint_writes_it_and_trimmed_to_what_is_still_there() {
        let temp = TempDir::new("lint-baseline");
        let (root, folder) = (temp.path(), temp.path().join("spa"));
        write(folder.join("src/a.ts"), "");
        write(folder.join("src/clean.ts"), "");
        let var = finding("src/a.ts", "no-var", Level::Error);
        let findings = [var.clone(), var.clone(), finding("src/a.ts", "no-debugger", Level::Error)];
        let mut kept = Suppressions::default();

        kept.allow(&findings, Some(&["no-var".into()]), root, &folder);
        kept.write(&folder.join(FILE)).unwrap();
        let written = std::fs::read_to_string(folder.join(FILE)).unwrap();
        assert_eq!(written, "{\n  \"src/a.ts\": {\n    \"no-var\": {\n      \"count\": 2\n    }\n  }\n}");

        kept.allow(&[finding("src/clean.ts", "no-var", Level::Error)], None, root, &folder);
        kept.allow(&[finding("src/gone.ts", "no-var", Level::Error)], None, root, &folder);
        let linted = ["spa/src/a.ts".to_string(), "spa/src/clean.ts".to_string()];
        assert_eq!(kept.trim(&[var], &linted, root, &folder), 2, "one of a.ts's, and clean.ts's");
        assert_eq!(kept.drop_gone(&folder), 1);
        assert_eq!(serde_json::to_string(&kept).unwrap(), r#"{"src/a.ts":{"no-var":{"count":1}}}"#);
    }

    #[test]
    fn an_app_in_the_repos_own_folder_has_its_errors_suppressed_too() {
        let temp = TempDir::new("lint-baseline-root");
        let (root, folder) = (temp.path(), temp.path().join("."));
        let mut findings = vec![finding("src/a.ts", "no-var", Level::Error)];
        let mut kept = Suppressions::default();

        kept.allow(&findings, None, root, &folder);
        kept.mark(&mut findings, root, &folder);

        assert_eq!(serde_json::to_string(&kept).unwrap(), r#"{"spa/src/a.ts":{"no-var":{"count":1}}}"#);
        assert_eq!(suppressed(&findings), [true]);
    }

    #[test]
    fn a_file_that_does_not_parse_is_an_error_not_an_empty_baseline() {
        let temp = TempDir::new("lint-baseline-broken");
        write(temp.join(FILE), "{ oops");
        let read = |folder: &Path| Suppressions::read(&folder.join(FILE));
        assert!(read(temp.path()).unwrap_err().starts_with("eslint-suppressions.json couldn't be read"));
        assert_eq!(read(&temp.join("elsewhere")), Ok(Suppressions::default()));
    }
}
