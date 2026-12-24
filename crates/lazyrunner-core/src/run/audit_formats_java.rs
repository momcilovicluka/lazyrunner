//! What a Java app's audit tools print (#108). Maven's `dependency:tree` with `versions:display-dependency-updates`, and
//! Gradle with lazyrunner's own script (`audit_packages.gradle`), list every package the app runs with and the newest
//! version of those it asks for itself. `osv-scanner` then says which of the listed ones are vulnerable.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use anyhow::{Result, anyhow, bail};
use regex::Regex;
use serde_json::Value;

use super::super::audit::{Advisory, Package, Severity};
use super::super::cvss;
use super::super::version_order::above;
use super::{Advised, Listed, OSV_PAGE, behind, line, needed, page, said, texts, vulnerable};
use crate::json::{field, list, text};
use crate::output::strip_ansi;

/// What leads a line of lazyrunner's own script for Gradle.
const GRADLE_LINE: &str = "lazyrunner-package ";
const GRADLE_ROOT: &str = ":";
const MAVEN_WORKED: &str = "BUILD SUCCESS";
const MAVEN_WARNING: &str = "[WARNING] ";
/// Maven's file of a package's versions: a warning about it is a lookup that failed.
const MAVEN_VERSIONS: &str = "maven-metadata";
/// Maven says these of a package whose own dependencies it couldn't read: they aren't in the tree.
const MAVEN_POM: &str = "The POM for ";
/// How wide each level of the tree is: at the first are the packages a module asks for itself.
const MAVEN_LEVEL: usize = 3;
/// The scopes of what an app runs with; the others are its tests', or there without it.
const MAVEN_RUNS: [&str; 2] = ["compile", "runtime"];
/// How osv-scanner starts a line about a part of it that failed, and one about what it left out.
const OSV_FAILED: &str = "Error ";
const OSV_LEFT_OUT: &str = "Filtered ";

static MAVEN_ROOT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\[INFO\] [^\s:]+(?::[^\s:]+){3,4}$"));
static MAVEN_PACKAGE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"^\[INFO\] (?P<depth>(?:[|+\\ ][- ] )+)(?P<name>[^\s:]+:[^\s:]+):[^\s:]+(?::[^\s:]+)?:(?P<version>[^\s:]+):(?P<scope>[a-z]+)\b",
    )
});
static MAVEN_NEWER: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^\[INFO\]   (?P<name>[^\s:]+:[^\s:]+) \.*\s*(?:(?P<now>\S+) -> (?P<latest>\S+))?$"));
/// The end of a line that was too long for one.
static MAVEN_WRAPPED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^\[INFO\]\s+(?P<now>[^\s:]+) -> (?P<latest>[^\s:]+)$"));

fn pattern(regex: &str) -> Regex {
    Regex::new(regex).expect("a valid pattern")
}

/// The packages a build uses, each version once.
#[derive(Default)]
struct Used(BTreeMap<(String, String), Package>);

impl Used {
    fn add(&mut self, name: &str, current: &str, direct: bool) {
        let new = || Package { name: name.into(), current: current.into(), ..Package::default() };
        let package = self.0.entry((name.into(), current.into())).or_insert_with(new);
        package.direct |= direct;
    }

    /// Says the newest version of one the app asks for itself.
    fn newest(&mut self, name: &str, current: &str, latest: &str) {
        let known = self.0.get_mut(&(name.to_string(), current.to_string()));
        if let Some(package) = known.filter(|package| package.direct && above(latest, current)) {
            *package = behind(name.into(), current.into(), latest.into(), true);
        }
    }

    fn listed(self) -> Listed {
        self.0.into_values().collect::<Vec<_>>().into()
    }
}

/// The first of `what` with how many more there are; none when it's empty.
fn first_of(mut what: Vec<String>) -> Option<String> {
    what.dedup();
    let more = what.len().saturating_sub(1);
    let first = what.into_iter().next()?;
    Some(if more == 0 { first } else { format!("{first} (and {more} more)") })
}

/// `mvn dependency:tree versions:display-dependency-updates`: for each module its own line (`[INFO]
/// com.example:shop:jar:1.0`), a line per package under it (`[INFO] |  \- org.a:b:jar:1.0:compile`, the module's own at
/// the first level), and later one per newer version (`[INFO]   org.a:b ........ 1.0 -> 2.0`, on two lines when it's
/// long). A lookup that failed is only a warning.
pub(super) fn maven(out: &str) -> Result<Listed> {
    let plain = strip_ansi(out);
    let lines: Vec<&str> = plain.lines().map(str::trim_end).collect();
    if !lines.iter().any(|line| line.contains(MAVEN_WORKED)) || !lines.iter().any(|line| MAVEN_ROOT.is_match(line)) {
        bail!("it isn't a build of Maven's that lists its packages");
    }
    let mut used = Used::default();
    for package in lines.iter().filter_map(|line| MAVEN_PACKAGE.captures(line)) {
        if MAVEN_RUNS.contains(&&package["scope"]) {
            used.add(&package["name"], &package["version"], package["depth"].len() == MAVEN_LEVEL);
        }
    }
    let mut long: Option<String> = None;
    for line in &lines {
        if let Some(newer) = MAVEN_NEWER.captures(line) {
            long = newer.name("now").is_none().then(|| newer["name"].to_string());
            if let (Some(now), Some(latest)) = (newer.name("now"), newer.name("latest")) {
                used.newest(&newer["name"], now.as_str(), latest.as_str());
            }
        } else if let (Some(name), Some(newer)) = (long.take(), MAVEN_WRAPPED.captures(line)) {
            used.newest(&name, &newer["now"], &newer["latest"]);
        }
    }
    let warned = |about: &str| {
        let warnings = lines.iter().filter_map(|line| line.strip_prefix(MAVEN_WARNING));
        first_of(warnings.filter(|warning| warning.contains(about)).map(super::line).collect())
    };
    let broke_off = warned(MAVEN_POM).map(|why| format!("not all of its packages are known: {why}"));
    let gaps = warned(MAVEN_VERSIONS).map(|why| format!("not every newest version could be looked up: {why}"));
    Ok(Listed { gaps: gaps.into_iter().collect(), broke_off, ..used.listed() })
}

/// What lazyrunner's script for Gradle prints: a marked line of JSON per package and project (`{ "project", "name",
/// "version", "direct" }`), per newest version (`{ "project", "name", "latest" }`), per one it couldn't work out
/// (`unresolved`) or look up (`unasked`), and one when a project is done, with the configurations it read.
pub(super) fn gradle(out: &str) -> Result<Listed> {
    let marked = out.lines().filter_map(|line| line.trim().strip_prefix(GRADLE_LINE));
    let lines: Vec<Value> = marked
        .map(|line| serde_json::from_str(line).map_err(|error| anyhow!("a line of it isn't JSON ({error})")))
        .collect::<Result<_>>()?;
    let read = lines.iter().filter(|line| !field(line, "done").is_null()).collect::<Vec<_>>();
    if read.is_empty() {
        bail!("it doesn't list the build's packages");
    }
    if read.iter().all(|line| list(field(line, "done")).is_empty()) {
        bail!("none of the build's projects has a runtimeClasspath to list");
    }
    let mut used = Used::default();
    let mut asked: HashMap<(String, String), String> = HashMap::new();
    for line in lines.iter().filter(|line| !field(line, "version").is_null()) {
        let (name, version) = (said(line, "name")?, said(line, "version")?);
        let direct = field(line, "direct").as_bool() == Some(true);
        used.add(&name, &version, direct);
        if direct {
            asked.insert((text(field(line, "project")), name), version);
        }
    }
    for line in lines.iter().filter(|line| !field(line, "latest").is_null()) {
        let (name, latest) = (said(line, "name")?, said(line, "latest")?);
        if let Some(current) = asked.get(&(text(field(line, "project")), name.clone())) {
            used.newest(&name, current, &latest);
        }
    }
    let failed = |what: &str| {
        let failed = lines.iter().filter(|line| !field(line, what).is_null());
        let words = |line: &Value| {
            let project = text(field(line, "project"));
            // The build's own project is only a colon.
            let project = if project == GRADLE_ROOT { String::new() } else { format!(" in {project}") };
            super::line(&format!("{}{project}: {}", text(field(line, what)), text(field(line, "why"))))
        };
        first_of(failed.map(words).collect())
    };
    let broke_off = failed("unresolved").map(|why| format!("not all of its packages are known: {why}"));
    let gaps = failed("unasked").map(|why| format!("not every newest version could be looked up: {why}"));
    Ok(Listed { gaps: gaps.into_iter().collect(), broke_off, ..used.listed() })
}

/// `osv-scanner scan source --format json`: `{ "results": [{ "packages": [{ "package": { "name", "version" },
/// "vulnerabilities": [{ "id", "summary", "affected": [{ "package", "ranges": [{ "events": [{ "fixed" }] }] }] }],
/// "groups": [{ "ids", "max_severity" }] }] }] }`, only the packages with findings. A group is one vulnerability under
/// all its ids, `max_severity` its CVSS score. A part of the scan that failed is only said beside it.
pub(super) fn osv_scanner(report: &Value, said_beside: &str) -> Result<Listed> {
    let mut found: Advised = BTreeMap::new();
    for item in needed(report, "results")?.iter().flat_map(|result| list(field(result, "packages"))) {
        let entries = list(field(item, "vulnerabilities"));
        if entries.is_empty() {
            continue;
        }
        let package = field(item, "package");
        let name = said(package, "name")?;
        let known = found.entry((name.clone(), said(package, "version")?)).or_default();
        for group in needed(item, "groups")? {
            let ids = texts(field(group, "ids"));
            let entry = entries.iter().find(|entry| ids.contains(&text(field(entry, "id"))));
            let entry = entry.ok_or_else(|| anyhow!("a finding in {name} has no advisory"))?;
            let advisory = osv_advisory(entry, &text(field(group, "max_severity")))?;
            if !known.iter().any(|(other, _)| other.id == advisory.id) {
                known.push((advisory, fixed_in(entry, &name)));
            }
        }
    }
    let packages: Vec<Package> =
        found.into_iter().map(|((name, version), found)| vulnerable(name, version, found)).collect();
    let starting = |how: &str| {
        first_of(said_beside.lines().map(str::trim).filter(|line| line.starts_with(how)).map(line).collect())
    };
    let broke_off = starting(OSV_FAILED).map(|why| format!("osv-scanner didn't look at everything: {why}"));
    let gaps = starting(OSV_LEFT_OUT).map(|what| format!("osv-scanner left something out: {what}"));
    Ok(Listed { gaps: gaps.into_iter().collect(), broke_off, ..packages.into() })
}

fn osv_advisory(entry: &Value, score: &str) -> Result<Advisory> {
    let id = said(entry, "id")?;
    let titles = [field(entry, "summary"), field(entry, "details")].map(|said| line(&text(said)));
    let title = titles.into_iter().find(|title| !title.is_empty()).unwrap_or_default();
    let severity = score.parse().ok().map(cvss::rated).unwrap_or_else(|| said_severity(entry));
    Ok(Advisory { url: page(OSV_PAGE, &id, ""), id, title, severity, range: String::new() })
}

/// The word GitHub's advisories have for how bad it is, for one without a score.
fn said_severity(entry: &Value) -> Severity {
    let word = text(field(field(entry, "database_specific"), "severity")).to_lowercase();
    let word = if word == "medium" { "moderate" } else { word.as_str() };
    Severity::ALL.into_iter().find(|severity| severity.name() == word).unwrap_or(Severity::Unknown)
}

/// The versions of `name` an advisory says it's fixed in, one for each line of versions it's in.
fn fixed_in(entry: &Value, name: &str) -> Vec<String> {
    let affected = list(field(entry, "affected")).into_iter();
    let ranges = affected
        .filter(|affected| text(field(field(affected, "package"), "name")) == name)
        .flat_map(|affected| list(field(affected, "ranges")));
    let events = ranges.flat_map(|range| list(field(range, "events")));
    events.map(|event| line(&text(field(event, "fixed")))).filter(|version| !version.is_empty()).collect()
}

#[cfg(test)]
#[path = "audit_formats_java_tests.rs"]
mod tests;
