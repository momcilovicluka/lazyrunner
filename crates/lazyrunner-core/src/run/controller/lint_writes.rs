//! What a lint run changes in the repo (#125, [`crate::run::lint_baseline`]): the files ESLint's `--fix` rewrites and
//! the suppressions it writes or trims once a target has linted - and, before any of it, what a yes means.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::Controller;
use crate::output::Hue;
use crate::run::lint::{self, Finding, Level, LintResult, Linter, Status, Target};
use crate::run::lint_baseline::{Baseline, FILE, How, Suppressions};
use crate::run::lint_scope;

/// The files with uncommitted changes a fix's yes names, at most.
const NAMED: usize = 5;

impl Controller {
    /// Says of every result's findings which are suppressed, by what the suppressions say now.
    pub(super) fn mark_lint(&mut self) {
        for target in self.lint.targets.clone() {
            if let Some(result) = self.lint.results.remove(&target.key) {
                let marked = self.marked(&target, result);
                self.lint.results.insert(target.key, marked);
            }
        }
    }

    /// A result with its suppressed findings marked, and the status the rest make.
    pub(super) fn marked(&self, target: &Target, mut result: LintResult) -> LintResult {
        if result.findings.is_empty() || result.status == Status::Cancelled {
            return result;
        }
        let kept = Suppressions::read(target.workspace()).unwrap_or_default();
        kept.mark(&mut result.findings, &self.root, target.workspace());
        result.judged()
    }

    /// The files with findings that changed since they were linted, or are gone.
    pub fn stale_lint_files(&self) -> BTreeSet<String> {
        let findings = self.lint.results.values().flat_map(|result| &result.findings);
        let seen: BTreeMap<&str, i64> =
            findings.filter(|finding| finding.seen > 0).map(|finding| (finding.file.as_str(), finding.seen)).collect();
        seen.into_iter()
            .filter(|(file, seen)| lint_scope::changed_since(&self.root, file, *seen))
            .map(|(file, _)| file.to_string())
            .collect()
    }

    /// What the run does to the suppressions once `target` has linted these files: writes or trims them - or, when it
    /// wasn't asked to, notes how many aren't needed any more.
    pub(super) fn lint_suppress(&mut self, target: &Target, result: &mut LintResult, linted: &[String]) {
        let folder = target.workspace().to_path_buf();
        let mut kept = match Suppressions::read(&folder) {
            Ok(kept) => kept,
            Err(error) => {
                self.add_log(format!("✗ Lint: {} - {error}", target.name), Hue::Red);
                result.notes.push(error);
                return;
            }
        };
        kept.mark(&mut result.findings, &self.root, &folder);
        let before = kept.clone();
        let place = self.suppressions_file(&folder);
        let said = match &self.lint.how.baseline {
            None => {
                let unused = kept.trim(&result.findings, linted, &self.root, &folder);
                if unused > 0 {
                    result.notes.push(format!("{} no longer needed - prune them", plural(unused, "suppression")));
                }
                return;
            }
            Some(Baseline::Prune) => {
                let dropped = kept.trim(&result.findings, linted, &self.root, &folder) + kept.drop_gone(&folder);
                format!("{} dropped from {place}", plural(dropped, "suppression"))
            }
            Some(baseline) => {
                let already = result.suppressed();
                kept.allow(&result.findings, rules(baseline), &self.root, &folder);
                kept.mark(&mut result.findings, &self.root, &folder);
                let new = result.suppressed().saturating_sub(already);
                format!("{} suppressed in {place}", plural(new, "error"))
            }
        };
        let written = if kept == before { Ok(()) } else { kept.write(&folder) };
        let (said, hue) = match written {
            Ok(()) => (said, Hue::Cyan),
            Err(error) => (error, Hue::Red),
        };
        self.add_log(format!("▸ Lint: {} - {said}", target.name), hue);
        result.notes.push(said);
    }

    /// A folder's suppressions file, from the repo.
    fn suppressions_file(&self, folder: &Path) -> String {
        lint_scope::from_root(&self.root, &folder.join(FILE).to_string_lossy())
    }

    /// What a run that writes does, a line each, for the yes before it: what it changes in these targets (or these
    /// files of theirs), how much of it by their last results, and what to know first.
    pub fn lint_consequences(
        &self,
        keys: &[String],
        files: Option<&BTreeMap<String, Vec<String>>>,
        how: &How,
    ) -> Vec<String> {
        let targets: Vec<&Target> = keys.iter().filter_map(|key| self.lint_target(key)).collect();
        let what = match targets.as_slice() {
            [one] => one.name.clone(),
            many => plural(many.len(), "project"),
        };
        let covered = |target: &Target, file: &str| {
            files.is_none_or(|files| files.get(&target.key).is_some_and(|files| files.iter().any(|own| own == file)))
        };
        let found: Vec<&Finding> = targets
            .iter()
            .filter_map(|target| self.lint.results.get(&target.key).map(|result| (target, result)))
            .flat_map(|(target, result)| result.findings.iter().filter(|finding| covered(target, &finding.file)))
            .collect();
        let unknown = targets.iter().any(|target| !self.lint.results.contains_key(&target.key));
        let known = if unknown { ", not counting projects that haven't linted" } else { "" };
        let mut lines = Vec::new();
        if how.fix {
            let fixable: Vec<&&Finding> = found.iter().filter(|finding| finding.fixable).collect();
            let count = fixable.len();
            let fixer = match targets.iter().filter(|target| target.dotnet()).count() {
                0 => "ESLint's --fix rewrites",
                dotnet if dotnet == targets.len() => "dotnet format rewrites",
                _ => "ESLint's --fix and dotnet format rewrite",
            };
            lines.push(format!("Fix {what}: {fixer} its files ({count} fixable by the last run{known})."));
            let touched: BTreeSet<&str> = fixable.iter().map(|finding| finding.file.as_str()).collect();
            let edited = self.lint_uncommitted(&targets, files, |target, file| {
                touched.contains(file) || !self.lint.results.contains_key(&target.key)
            });
            if !edited.is_empty() {
                let named = edited.iter().take(NAMED).cloned().collect::<Vec<_>>().join(", ");
                let more = edited.len().saturating_sub(NAMED);
                let more = if more == 0 { String::new() } else { format!(" and {more} more") };
                lines.push(format!("Uncommitted changes in files it may rewrite: {named}{more}."));
            }
            lines.push("What watches those files - a dev server, restart on code change - rebuilds.".into());
        }
        let folders: BTreeSet<&Path> = targets.iter().map(|target| target.workspace()).collect();
        let places: Vec<String> = folders.iter().map(|folder| self.suppressions_file(folder)).collect();
        let places = places.join(", ");
        match &how.baseline {
            None => return lines,
            Some(Baseline::Prune) => {
                lines.push(format!("Prune {what}: the suppressions it no longer needs leave {places}."));
            }
            Some(baseline) => {
                let rules = rules(baseline);
                let count = found.iter().filter(|finding| taken(finding, rules) && !finding.suppressed).count();
                let of = rules.map_or_else(String::new, |rules| format!(" of {}", rules.join(", ")));
                let count = plural(count, "more error");
                lines.push(format!(
                    "Suppress {what}: the errors{of} there are now go into {places} ({count} by the last run{known})."
                ));
            }
        }
        lines.extend(unread(&targets));
        lines
    }

    /// These targets' files with uncommitted changes, those `keep` lets through.
    fn lint_uncommitted(
        &self,
        targets: &[&Target],
        files: Option<&BTreeMap<String, Vec<String>>>,
        keep: impl Fn(&Target, &str) -> bool,
    ) -> Vec<String> {
        let edited = lint_scope::uncommitted(&self.root).unwrap_or_default();
        let (owned, _) = lint_scope::owners(&self.root, &self.lint.targets, &edited);
        targets
            .iter()
            .filter_map(|target| owned.get(&target.key).map(|own| (target, own)))
            .flat_map(|(target, own)| own.iter().map(move |file| (target, file)))
            .filter(|(target, file)| {
                let asked = files.is_none_or(|files| files.get(&target.key).is_some_and(|files| files.contains(file)));
                asked && keep(target, file)
            })
            .map(|(_, file)| file.clone())
            .collect()
    }
}

/// The rules a baseline names; `None` for all.
fn rules(baseline: &Baseline) -> Option<&[String]> {
    match baseline {
        Baseline::Rules(rules) => Some(rules),
        Baseline::All | Baseline::Prune => None,
    }
}

/// Whether suppressing these rules (all without any) takes in a finding.
fn taken(finding: &Finding, rules: Option<&[String]>) -> bool {
    finding.severity == Level::Error
        && finding.rule.as_ref().is_some_and(|rule| rules.is_none_or(|rules| rules.contains(rule)))
}

/// Who doesn't read the suppressions: Nx's lint executor, and an ESLint before they came.
fn unread(targets: &[&Target]) -> Vec<String> {
    let mut said = Vec::new();
    if targets.iter().any(|target| matches!(target.linter, Linter::Nx { .. })) {
        said.push(
            "Nx's lint executor doesn't read that file (as of 22.7): a CI gate has to run ESLint itself, from the same \
             folder."
                .into(),
        );
    }
    if targets.iter().any(|target| !lint::reads_suppressions(target.workspace())) {
        said.push("The ESLint installed doesn't read it either (9.24 and later do) - only lazyrunner will.".into());
    }
    said
}

pub(super) fn plural(count: usize, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}
