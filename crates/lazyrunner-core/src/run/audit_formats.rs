//! What a command app's audit tools print (#93), read into the audit's packages: `pip-audit`, `uv audit`,
//! `govulncheck` and `cargo audit` for the vulnerable ones, `pip list` (uv's too), `go list` and `cargo outdated` for
//! the outdated; a Java app's are in [`java`]. Only what a tool says is taken over - no severity where it gives none -
//! and output that isn't the format's is an error, never an app without findings.

use std::collections::{BTreeMap, HashMap};

use anyhow::{Result, anyhow, bail};
use serde_json::{Deserializer, Value};

use super::audit::{Advisory, Fix, Package, Reach, Severity, Told, major};
use super::cvss;
use super::version_order::{above, order};
use crate::json::{field, list, text};

/// The most of an advisory's text that's kept.
const TITLE_CELLS: usize = 200;
/// The most vulnerable functions a package names as called.
const CALLS_SHOWN: usize = 5;
/// govulncheck's module for Go's own library: a newer Go fixes it, not a newer module.
const GO_LIBRARY: [&str; 2] = ["stdlib", "toolchain"];
/// The one version of its JSON govulncheck has had, and the depth at which it can say what isn't called.
const GO_PROTOCOL: &str = "v1.";
const GO_SYMBOLS: &str = "symbol";
/// What osv-scanner exits with when it said an error, whatever else it found.
const OSV_PARTLY: i32 = 127;
/// The kind of `cargo audit` warning that has no advisory.
const YANKED: &str = "yanked";

#[path = "audit_formats_java.rs"]
mod java;

/// A tool's output, by the name a profile's `"format"` gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    PipAudit,
    UvAudit,
    Govulncheck,
    CargoAudit,
    PipList,
    GoList,
    CargoOutdated,
    OsvScanner,
    Maven,
    Gradle,
}

/// Advisories, each with the versions it's fixed in, by their package's name and version.
type Advised = BTreeMap<(String, String), Vec<(Advisory, Vec<String>)>>;

/// What one tool found, what it says it left out, and why there may be more vulnerable packages than it could look at.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Listed {
    pub packages: Vec<Package>,
    pub gaps: Vec<String>,
    pub broke_off: Option<String>,
}

impl From<Vec<Package>> for Listed {
    fn from(packages: Vec<Package>) -> Self {
        Self { packages, ..Self::default() }
    }
}

impl Format {
    pub const ALL: [Self; 10] = [
        Self::PipAudit,
        Self::UvAudit,
        Self::Govulncheck,
        Self::CargoAudit,
        Self::PipList,
        Self::GoList,
        Self::CargoOutdated,
        Self::OsvScanner,
        Self::Maven,
        Self::Gradle,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::PipAudit => "pip-audit",
            Self::UvAudit => "uv-audit",
            Self::Govulncheck => "govulncheck",
            Self::CargoAudit => "cargo-audit",
            Self::PipList => "pip-list",
            Self::GoList => "go-list",
            Self::CargoOutdated => "cargo-outdated",
            Self::OsvScanner => "osv-scanner",
            Self::Maven => "maven",
            Self::Gradle => "gradle",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.name() == name)
    }

    /// Whether it lists vulnerable packages, not outdated ones.
    pub fn finds_vulnerable(self) -> bool {
        matches!(self, Self::PipAudit | Self::UvAudit | Self::Govulncheck | Self::CargoAudit | Self::OsvScanner)
    }

    /// Whether it lists every package the app uses, not only the outdated ones: another tool can look those up.
    pub fn lists_all(self) -> bool {
        matches!(self, Self::Maven | Self::Gradle)
    }

    /// Whether it reads what's installed in the app's environment (a `.venv`), not its lock or module file.
    pub fn reads_installed(self) -> bool {
        matches!(self, Self::PipAudit | Self::PipList)
    }

    /// Whether the tool finished with this exit code. pip-audit, uv and cargo audit exit with 1 when they find
    /// something; govulncheck's JSON says it with 0, so its 1 is a scan that broke off, whatever it printed before.
    /// osv-scanner exits with 1 too, and [`Self::partly`] says when it broke off.
    pub fn finished(self, code: Option<i32>) -> bool {
        let finds = matches!(self, Self::PipAudit | Self::UvAudit | Self::CargoAudit | Self::OsvScanner);
        code == Some(0) || (code == Some(1) && finds) || self.partly(code)
    }

    /// Whether this exit code says that a part of the scan failed; what the rest found is printed.
    pub fn partly(self, code: Option<i32>) -> bool {
        self == Self::OsvScanner && code == Some(OSV_PARTLY)
    }

    /// The packages in what the tool printed: `out` its output, `said` its error output.
    pub fn read(self, out: &str, said: &str) -> Result<Listed> {
        match self {
            Self::PipAudit => pip_audit(only(&values(out)?)?),
            Self::UvAudit => uv_audit(only(&values(out)?)?),
            Self::Govulncheck => govulncheck(&values(out)?),
            Self::CargoAudit => cargo_audit(only(&values(out)?)?),
            Self::PipList => pip_list(only(&values(out)?)?, said),
            Self::GoList => go_list(&values(out)?),
            Self::CargoOutdated => cargo_outdated(&values(out)?),
            Self::OsvScanner => java::osv_scanner(only(&values(out)?)?, said),
            Self::Maven => java::maven(out),
            Self::Gradle => java::gradle(out),
        }
    }
}

/// The JSON values a tool printed, one after another.
fn values(out: &str) -> Result<Vec<Value>> {
    let read: Result<Vec<Value>, _> = Deserializer::from_str(out).into_iter::<Value>().collect();
    let values = read.map_err(|error| anyhow!("it isn't JSON ({error})"))?;
    if values.is_empty() {
        bail!("it printed nothing");
    }
    Ok(values)
}

fn only(values: &[Value]) -> Result<&Value> {
    match values {
        [value] => Ok(value),
        _ => bail!("it printed {} JSON values, not one", values.len()),
    }
}

/// The list `name` of `value`, which the format always has.
fn needed<'a>(value: &'a Value, name: &str) -> Result<&'a Vec<Value>> {
    field(value, name).as_array().ok_or_else(|| anyhow!("it has no \"{name}\" list"))
}

/// A text the format always has.
fn said(value: &Value, name: &str) -> Result<String> {
    let said = text(field(value, name));
    if said.is_empty() { bail!("something in it has no \"{name}\"") } else { Ok(line(&said)) }
}

/// The first line of a tool's text that says something (not a Markdown heading), without control characters.
fn line(text: &str) -> String {
    let clean = |line: &str| line.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>();
    let first = text.lines().map(clean).find(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'));
    first.unwrap_or_default().trim().chars().take(TITLE_CELLS).collect()
}

/// Whether text from a tool can be part of an address: an advisory's id.
fn is_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// An advisory's page: `before` and `after` around its id; none for an id that isn't one.
fn page(before: &str, id: &str, after: &str) -> String {
    if is_id(id) { format!("{before}{id}{after}") } else { String::new() }
}

/// A package's fix for all its advisories: `choices` has each one's fixed versions - the lowest above `current` fixes
/// it, and the highest of those fixes them all. What none is known for is said.
fn fix_of(name: &str, current: &str, choices: &[(String, Vec<String>)]) -> (Option<Fix>, Option<String>) {
    let mut fixed: Option<&String> = None;
    let mut without: Vec<&str> = Vec::new();
    for (id, versions) in choices {
        match versions.iter().filter(|version| above(version, current)).min_by_key(|version| order(version)) {
            Some(version) if fixed.is_none_or(|known| above(version, known)) => fixed = Some(version),
            Some(_) => {}
            None => without.push(id),
        }
    }
    let fix = fixed.map(|version| Fix {
        package: name.to_string(),
        version: version.clone(),
        major: major(version) != major(current),
    });
    let note = (fix.is_some() && !without.is_empty())
        .then(|| format!("no fixed version is known yet for {}", without.join(", ")));
    (fix, note)
}

/// A vulnerable package whose tool gives no severity.
fn vulnerable(name: String, current: String, found: Vec<(Advisory, Vec<String>)>) -> Package {
    let choices: Vec<(String, Vec<String>)> =
        found.iter().map(|(advisory, versions)| (advisory.id.clone(), versions.clone())).collect();
    let (fix, note) = fix_of(&name, &current, &choices);
    let advisories: Vec<Advisory> = found.into_iter().map(|(advisory, _)| advisory).collect();
    let severity = advisories.iter().map(|advisory| advisory.severity).max();
    let told = Told { unplaced: true, note, ..Told::default() };
    Package { name, current, severity, advisories, fix, told, ..Package::default() }
}

const OSV_PAGE: &str = "https://osv.dev/vulnerability/";

fn texts(value: &Value) -> Vec<String> {
    list(value).into_iter().map(text).collect()
}

/// `pip-audit -f json`: `{ "dependencies": [{ "name", "version", "vulns": [{ "id", "fix_versions", "description" }] }] }`,
/// a dependency it couldn't look up with a `skip_reason` instead. It gives no severity.
fn pip_audit(report: &Value) -> Result<Listed> {
    let dependencies = needed(report, "dependencies")?;
    if dependencies.is_empty() {
        bail!("it found no installed packages to look at");
    }
    let (mut packages, mut skipped) = (Vec::new(), Vec::new());
    for dependency in dependencies {
        let name = said(dependency, "name")?;
        if !field(dependency, "skip_reason").is_null() {
            skipped.push(name);
            continue;
        }
        let found: Vec<(Advisory, Vec<String>)> = needed(dependency, "vulns")?
            .iter()
            .map(|vuln| {
                let id = said(vuln, "id")?;
                let (url, title) = (page(OSV_PAGE, &id, ""), line(&text(field(vuln, "description"))));
                let advisory = Advisory { id, url, title, severity: Severity::Unknown, range: String::new() };
                Ok((advisory, texts(field(vuln, "fix_versions"))))
            })
            .collect::<Result<_>>()?;
        if !found.is_empty() {
            packages.push(vulnerable(name, said(dependency, "version")?, found));
        }
    }
    let gaps = (!skipped.is_empty()).then(|| format!("not on PyPI, so not looked up: {}", skipped.join(", ")));
    Ok(Listed { gaps: gaps.into_iter().collect(), ..packages.into() })
}

/// `uv audit --output-format json`: `{ "vulnerabilities": [{ "dependency": { "name", "version" }, "display_id",
/// "summary", "link", "fix_versions" }], "adverse_statuses": [{ "name", "status", "reason" }] }`. It gives no severity.
fn uv_audit(report: &Value) -> Result<Listed> {
    let mut found: Advised = BTreeMap::new();
    for vulnerability in needed(report, "vulnerabilities")? {
        let dependency = field(vulnerability, "dependency");
        let id = said(vulnerability, "display_id")?;
        let title = [field(vulnerability, "summary"), field(vulnerability, "description")]
            .into_iter()
            .map(|said| line(&text(said)))
            .find(|title| !title.is_empty());
        let url = page(OSV_PAGE, &id, "");
        let advisory =
            Advisory { id, url, title: title.unwrap_or_default(), severity: Severity::Unknown, range: String::new() };
        let key = (said(dependency, "name")?, said(dependency, "version")?);
        found.entry(key).or_default().push((advisory, texts(field(vulnerability, "fix_versions"))));
    }
    let mut packages: Vec<Package> =
        found.into_iter().map(|((name, version), found)| vulnerable(name, version, found)).collect();
    for status in list(field(report, "adverse_statuses")) {
        let (name, reason) = (said(status, "name")?, line(&text(field(status, "reason"))));
        let why = if reason.is_empty() { String::new() } else { format!(": {reason}") };
        let note = format!("PyPI marks it {}{why}", said(status, "status")?);
        match packages.iter_mut().find(|package| package.name == name) {
            Some(package) => {
                package.told.note =
                    Some(package.told.note.take().map_or(note.clone(), |known| format!("{known}; {note}")))
            }
            None => packages.push(remark(name, String::new(), Vec::new(), Some(note))),
        }
    }
    Ok(packages.into())
}

/// A package a tool only informs about: unmaintained, yanked, archived.
fn remark(name: String, current: String, advisories: Vec<Advisory>, note: Option<String>) -> Package {
    let told = Told { unplaced: true, note, ..Told::default() };
    Package { name, current, severity: Some(Severity::Info), advisories, told, ..Package::default() }
}

/// One vulnerability of a Go module: how far the app's code gets to it, the version that fixes it, and the functions
/// it calls.
#[derive(Default)]
struct GoFinding {
    reach: Option<Reach>,
    fixed: Vec<String>,
    calls: Vec<String>,
}

/// `govulncheck -json`: messages one after another, each with one of `config` (the first), `progress`, `osv` (an
/// advisory of a module, affected or not) or `finding` - a vulnerability that applies, once for the module, once more
/// when its package is imported, and once per vulnerable function called, that function first in its `trace`. It gives
/// no severity.
fn govulncheck(messages: &[Value]) -> Result<Listed> {
    let config = messages.iter().map(|message| field(message, "config")).find(|config| !config.is_null());
    let config = config.ok_or_else(|| anyhow!("it has no \"config\""))?;
    let protocol = text(field(config, "protocol_version"));
    if !protocol.starts_with(GO_PROTOCOL) {
        bail!("its format is {protocol}, not {GO_PROTOCOL}x");
    }
    let knows_calls = text(field(config, "scan_level")) == GO_SYMBOLS;
    let entries: HashMap<String, &Value> = messages
        .iter()
        .map(|message| field(message, "osv"))
        .filter(|entry| !entry.is_null())
        .map(|entry| (text(field(entry, "id")), entry))
        .collect();
    let mut found: BTreeMap<(String, String), BTreeMap<String, GoFinding>> = BTreeMap::new();
    for finding in messages.iter().map(|message| field(message, "finding")).filter(|finding| !finding.is_null()) {
        let trace = needed(finding, "trace")?;
        let first = trace.first().ok_or_else(|| anyhow!("a finding has an empty \"trace\""))?;
        let module = (said(first, "module")?, line(&text(field(first, "version"))));
        let known = found.entry(module).or_default().entry(said(finding, "osv")?).or_default();
        known.reach = known.reach.max(Some(reach(first)));
        let fixed = line(&text(field(finding, "fixed_version")));
        if !fixed.is_empty() && !known.fixed.contains(&fixed) {
            known.fixed.push(fixed);
        }
        if let Some(call) = call(first, trace.last()).filter(|call| !known.calls.contains(call)) {
            known.calls.push(call);
        }
    }
    let packages: Vec<Package> = found
        .into_iter()
        .map(|((module, version), findings)| go_package(module, version, findings, &entries, knows_calls))
        .collect();
    Ok(packages.into())
}

/// How far a finding's first frame gets: a function called, its package imported, or only its module there.
fn reach(frame: &Value) -> Reach {
    match (field(frame, "function").is_null(), field(frame, "package").is_null()) {
        (false, _) => Reach::Called,
        (true, false) => Reach::Imported,
        (true, true) => Reach::Required,
    }
}

/// The vulnerable function a finding says is called, and where the app's code sets out to it:
/// `gjson.Result.Get from main.go:14`.
fn call(frame: &Value, from: Option<&Value>) -> Option<String> {
    let function = field(frame, "function").as_str()?;
    let package = text(field(frame, "package"));
    let parts = [package.rsplit('/').next().unwrap_or_default(), field(frame, "receiver").as_str().unwrap_or_default()];
    let name: Vec<&str> = parts.into_iter().chain([function]).filter(|part| !part.is_empty()).collect();
    let place = from.map(|from| field(from, "position")).filter(|position| !position.is_null());
    let place = place.map_or(String::new(), |position| {
        format!(" from {}:{}", text(field(position, "filename")), field(position, "line"))
    });
    Some(line(&format!("{}{place}", name.join("."))))
}

fn go_package(
    module: String,
    version: String,
    findings: BTreeMap<String, GoFinding>,
    entries: &HashMap<String, &Value>,
    knows_calls: bool,
) -> Package {
    let mut findings: Vec<(String, GoFinding)> = findings.into_iter().collect();
    findings.sort_by_key(|(_, finding)| std::cmp::Reverse(finding.reach));
    let reach = findings.iter().filter_map(|(_, finding)| finding.reach).max();
    let calls: Vec<String> =
        findings.iter().flat_map(|(_, finding)| finding.calls.iter().cloned()).take(CALLS_SHOWN).collect();
    let advisories = findings
        .into_iter()
        .map(|(id, finding)| {
            let entry = entries.get(&id).copied().unwrap_or(&Value::Null);
            let title = [field(entry, "summary"), field(entry, "details")].into_iter().map(|said| line(&text(said)));
            let title = title.into_iter().find(|title| !title.is_empty()).unwrap_or_default();
            let url = page("https://pkg.go.dev/vuln/", &id, "");
            (Advisory { id, url, title, severity: Severity::Unknown, range: String::new() }, finding.fixed)
        })
        .collect();
    let mut package = vulnerable(module, version, advisories);
    // Only a scan down to the functions can say that one isn't called.
    package.told.reach = reach.filter(|reach| knows_calls || *reach == Reach::Called);
    package.told.calls = calls;
    if GO_LIBRARY.contains(&package.name.as_str())
        && let Some(fix) = package.fix.take()
    {
        package.told.note =
            Some(format!("it's part of Go itself: Go {} fixes it", fix.version.trim_start_matches('v')));
    }
    package
}

/// `cargo audit --json`: `{ "vulnerabilities": { "list": [{ "advisory": { "id", "title", "cvss" }, "versions": {
/// "patched": [">=1.2.3"] }, "package": { "name", "version" } }] }, "warnings": { "unmaintained": [...] } }`. An
/// advisory's severity is its CVSS vector, when it has one.
fn cargo_audit(report: &Value) -> Result<Listed> {
    let mut found: Advised = BTreeMap::new();
    for vulnerability in needed(field(report, "vulnerabilities"), "list")? {
        let vector = text(field(field(vulnerability, "advisory"), "cvss"));
        let advisory = rust_advisory(vulnerability, "", cvss::severity(&vector).unwrap_or(Severity::Unknown))?;
        let patched = texts(field(field(vulnerability, "versions"), "patched"));
        let fixed = patched.iter().filter_map(|range| lowest(range)).collect();
        found.entry(crate_of(vulnerability)?).or_default().push((advisory, fixed));
    }
    let mut packages: Vec<Package> =
        found.into_iter().map(|((name, version), found)| vulnerable(name, version, found)).collect();
    for (kind, warnings) in field(report, "warnings").as_object().into_iter().flatten() {
        for warning in list(warnings) {
            add_warning(&mut packages, &line(kind), warning)?;
        }
    }
    Ok(packages.into())
}

fn crate_of(item: &Value) -> Result<(String, String)> {
    let package = field(item, "package");
    Ok((said(package, "name")?, said(package, "version")?))
}

/// An advisory of RustSec's; `kind` leads its title for one that only informs (`unmaintained: …`).
fn rust_advisory(item: &Value, kind: &str, severity: Severity) -> Result<Advisory> {
    let advisory = field(item, "advisory");
    let (id, title) = (said(advisory, "id")?, line(&text(field(advisory, "title"))));
    let title = if kind.is_empty() { title } else { format!("{kind}: {title}") };
    let url = page("https://rustsec.org/advisories/", &id, ".html");
    Ok(Advisory { id, url, title, severity, range: String::new() })
}

/// Adds what `cargo audit` only warns of - an unmaintained, unsound or yanked crate - as info, beside a crate's
/// vulnerabilities when it has some.
fn add_warning(packages: &mut Vec<Package>, kind: &str, warning: &Value) -> Result<()> {
    let (name, version) = crate_of(warning)?;
    let advisory = match field(warning, "advisory").is_null() {
        true => None,
        false => Some(rust_advisory(warning, kind, Severity::Info)?),
    };
    let what = if kind == YANKED { "this version was yanked from crates.io" } else { kind };
    let note = advisory.is_none().then(|| what.to_string());
    match packages.iter_mut().find(|package| package.name == name && package.current == version) {
        Some(package) => {
            package.advisories.extend(advisory);
            package.told.note = package.told.note.take().or(note);
        }
        None => packages.push(remark(name, version, advisory.into_iter().collect(), note)),
    }
    Ok(())
}

/// The lowest version in a Cargo requirement, whole: `>=0.2.23` is 0.2.23, `^1.2` is 1.2.0; none for one without a
/// lowest (`>1.0`, `<2`).
fn lowest(range: &str) -> Option<String> {
    let first = range.split(',').next()?.trim();
    let version = first.trim_start_matches(">=").trim_start_matches(['^', '~', '=']).trim();
    if !version.starts_with(|c: char| c.is_ascii_digit()) || version.contains('*') {
        return None;
    }
    let numbers = version.split(['-', '+']).next()?.split('.').count();
    Some(format!("{version}{}", ".0".repeat(3_usize.saturating_sub(numbers))))
}

/// An installed package that its index has a newer version of.
fn behind(name: String, current: String, latest: String, direct: bool) -> Package {
    let major = major(&latest) != major(&current);
    let fix = Some(Fix { package: name.clone(), version: latest.clone(), major });
    Package { name, current, latest: Some(latest), direct, fix, ..Package::default() }
}

/// What pip says each time a connection to the index breaks; at 0 it gives up on that package - silently: it's left
/// out of the list, and pip exits with 0.
const PIP_GAVE_UP: &str = "Retrying (Retry(total=0";

/// `pip list --outdated --format json` (and `uv pip list`'s): `[{ "name", "version", "latest_version" }]`. It doesn't
/// say which ones the app asks for itself.
fn pip_list(report: &Value, said_beside: &str) -> Result<Listed> {
    if said_beside.contains(PIP_GAVE_UP) {
        bail!("it couldn't reach the package index");
    }
    let items = report.as_array().ok_or_else(|| anyhow!("it isn't a list"))?;
    let packages: Vec<Package> = items
        .iter()
        .map(|item| {
            let mut package = behind(said(item, "name")?, said(item, "version")?, said(item, "latest_version")?, false);
            package.told.unplaced = true;
            Ok(package)
        })
        .collect::<Result<_>>()?;
    Ok(packages.into())
}

/// `go list -m -u -json all`: each module after another, `{ "Path", "Version", "Update": { "Version" }, "Indirect",
/// "Main", "Replace" }` - the app's own first. Every one is taken, for whether the app requires it itself; one replaced
/// by another (a fork, a folder) stays at what replaces it.
fn go_list(modules: &[Value]) -> Result<Listed> {
    let mut packages = Vec::new();
    for module in modules {
        let path = said(module, "Path")?;
        let failed = text(field(field(module, "Error"), "Err"));
        if !failed.is_empty() {
            bail!("{path}: {}", line(&failed));
        }
        let version = line(&text(field(module, "Version")));
        if field(module, "Main").as_bool() == Some(true) || version.is_empty() || !field(module, "Replace").is_null() {
            continue;
        }
        let direct = field(module, "Indirect").as_bool() != Some(true);
        let update = line(&text(field(field(module, "Update"), "Version")));
        packages.push(match update.is_empty() {
            true => Package { name: path, current: version, direct, ..Package::default() },
            false => behind(path, version, update, direct),
        });
    }
    Ok(packages.into())
}

/// What `cargo outdated` writes for a version that didn't change, and for a crate the newest versions don't need.
const CARGO_SAME: &str = "---";
const CARGO_REMOVED: &str = "Removed";

/// `cargo outdated --root-deps-only --format json`: `{ "crate_name", "dependencies": [{ "name", "project", "compat",
/// "latest" }], "workspace_dependencies": [...] }`, one after another in a workspace. `compat` is the newest that
/// Cargo.toml allows - what `cargo update` can install; past it, Cargo.toml has to ask for more.
fn cargo_outdated(reports: &[Value]) -> Result<Listed> {
    let mut packages: Vec<Package> = Vec::new();
    for report in reports {
        let shared = list(field(report, "workspace_dependencies"));
        for item in needed(report, "dependencies")?.iter().chain(shared) {
            let (name, current) = (said(item, "name")?, said(item, "project")?);
            let (allowed, latest) = (said(item, "compat")?, said(item, "latest")?);
            let known = packages.iter().any(|package| package.name == name && package.current == current);
            let is_version = |version: &String| *version != CARGO_SAME && *version != CARGO_REMOVED;
            let allowed = Some(allowed).filter(is_version);
            let Some(latest) = Some(latest).filter(is_version).or_else(|| allowed.clone()).filter(|_| !known) else {
                continue;
            };
            let mut package = behind(name, current, latest.clone(), true);
            if allowed.as_ref() != Some(&latest) {
                package.told.note = Some(format!("{latest} needs a newer requirement in Cargo.toml"));
                package.fix = allowed.clone().map(|version| Fix {
                    package: package.name.clone(),
                    major: major(&version) != major(&package.current),
                    version,
                });
            }
            package.wanted = allowed;
            packages.push(package);
        }
    }
    Ok(packages.into())
}

#[cfg(test)]
#[path = "audit_formats_tests.rs"]
mod tests;
