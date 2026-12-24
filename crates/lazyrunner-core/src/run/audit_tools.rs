//! A command app's scan (#93): runs the tools its `"audit"` names in the app's folder, as its own commands run, and
//! merges what they print ([`super::audit_formats`]). A tool that isn't there, fails or prints something else is said
//! with the reason - an app is only without findings when its tool said so. They ask the package registries, so a scan
//! runs only when it's asked for.

use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use super::audit::{Failure, Found, Package, Severity, both, gently, sorted};
use super::audit_formats::{Format, Listed};
use super::audit_listed::{Folder, with_list};
use super::tools;
use crate::output::strip_ansi;
use crate::profile::{AUDIT_PACKAGES, App, Audit, AuditTool, Command};

/// The variable pip-audit takes the Python to look at from: without it, one installed on its own (pipx, or for the
/// whole machine) looks at itself, and finds nothing of the app's.
const PIP_AUDIT_PYTHON: &str = "PIPAPI_PYTHON_LOCATION";
const PYTHON: &str = "python";
const CARGO_LOCK: &str = "Cargo.lock";
const CARGO_LOCK_OPTIONS: [&str; 2] = ["--file", "-f"];
/// How Gradle takes a script of someone else's to run before the project's.
const GRADLE_SCRIPT_OPTION: &str = "--init-script";
/// What marks a line as the one that says what went wrong, and an unhandled Python exception, whose last line does.
const ERROR_WORDS: [&str; 3] = ["error", "fatal", "failed"];
const TRACEBACK: &str = "Traceback (most recent call last)";
/// Gradle's line before the one that says why, and how Maven starts that one: other lines have those words too.
const GRADLE_WHY: &str = "* What went wrong:";
const GRADLE_WHERE: &str = "* Where:";
const MAVEN_WHY: &str = "[ERROR] ";
/// The most of a failure's text that's kept.
const REASON_CELLS: usize = 300;

/// Scans `app` with its audit's tools: side by side, or one after the other when one looks up what the other listed.
pub fn scan(root: &Path, app: &App) -> Result<Found, Failure> {
    let Some((command, audit)) = app.command().and_then(|command| Some((command, command.audit.as_ref()?))) else {
        return Err(Failure::missing("it has no \"audit\" in its profile"));
    };
    let list = |tool: &Option<AuditTool>| tool.as_ref().map(|tool| run(root, app, command, tool));
    if let Some(tool) = audit.vulnerable.as_ref().filter(|_| audit.looks_up_listed()) {
        let listed = list(&audit.outdated).unwrap_or_else(|| Err("nothing lists its packages".into()));
        let vulnerable = look_up(root, app, command, tool, &listed);
        return combine(audit, Some(vulnerable), Some(listed));
    }
    let (vulnerable, outdated) = both(|| list(&audit.vulnerable), || list(&audit.outdated));
    combine(audit, vulnerable, outdated)
}

/// Runs the tool that looks up the packages the other one `listed`. Without any there's nothing to look up.
fn look_up(
    root: &Path,
    app: &App,
    command: &Command,
    tool: &AuditTool,
    listed: &Result<Listed, Failure>,
) -> Result<Listed, Failure> {
    let packages = match listed {
        Ok(listed) => &listed.packages,
        Err(failure) => return Err(failure.clone()),
    };
    if packages.is_empty() {
        return Ok(Listed::default());
    }
    let folder = Folder::new()?;
    let list = folder.list(packages)?;
    run(root, app, command, &AuditTool { run: with_list(&tool.run, AUDIT_PACKAGES, &list), ..tool.clone() })
}

/// Why `app`'s vulnerable packages can't be looked for as things are: the tool isn't installed. It only looks for the
/// program, and runs nothing.
pub fn missing_tool(root: &Path, app: &App) -> Option<String> {
    let command = app.command()?;
    let audit = command.audit.as_ref()?;
    let lists = audit.outdated.as_ref().filter(|_| audit.looks_up_listed());
    [audit.vulnerable.as_ref(), lists].into_iter().flatten().find_map(|tool| missing(root, command, tool))
}

/// What both halves say together. Only the vulnerable ones' failure fails the scan (what's outdated still counts), and
/// so does one that only got to some of the packages; the rest that wasn't looked at are its gaps.
fn combine(
    audit: &Audit,
    vulnerable: Option<Result<Listed, Failure>>,
    outdated: Option<Result<Listed, Failure>>,
) -> Result<Found, Failure> {
    let mut gaps = Vec::new();
    let behind = match outdated {
        None => {
            gaps.push("its audit doesn't list outdated packages".to_string());
            None
        }
        Some(Ok(listed)) => Some(listed),
        Some(Err(failure)) if audit.vulnerable.is_none() => return Err(failure),
        Some(Err(failure)) => {
            gaps.push(format!("outdated packages aren't listed: {}", failure.why));
            None
        }
    };
    let (found, error) = match vulnerable {
        None => {
            gaps.push("its audit doesn't look for vulnerable packages".into());
            (Listed::default(), None)
        }
        Some(Ok(listed)) => (listed, None),
        Some(Err(failure)) if behind.is_none() => return Err(failure),
        Some(Err(failure)) => (Listed::default(), Some(failure)),
    };
    let behind = behind.unwrap_or_default();
    let error = error.or_else(|| Some(found.broke_off.or(behind.broke_off)?.into()));
    let gaps = found.gaps.into_iter().chain(behind.gaps).chain(gaps).collect();
    Ok(Found { packages: sorted(merge(found.packages, behind.packages)), error, gaps })
}

/// A package's name as its registry compares them: PyPI takes `Flask_Login` and `flask-login` for the same.
fn same_name(name: &str) -> String {
    name.to_lowercase().replace(['_', '.'], "-")
}

/// The vulnerable packages with what the other list knows of them - its newest version, whether the app asks for it
/// itself - then the outdated ones the app asks for itself, or may.
fn merge(mut found: Vec<Package>, behind: Vec<Package>) -> Vec<Package> {
    for other in behind {
        let same = |package: &&mut Package| {
            same_name(&package.name) == same_name(&other.name)
                && (package.current == other.current || package.current.is_empty())
        };
        match found.iter_mut().find(same) {
            Some(package) => {
                (package.latest, package.wanted) = (other.latest, other.wanted);
                package.current = other.current;
                if !other.told.unplaced {
                    (package.direct, package.told.unplaced) = (other.direct, false);
                }
                // Only a remark (unmaintained, yanked): a newer version is all there is to install.
                if package.severity == Some(Severity::Info) && package.fix.is_none() {
                    package.fix = other.fix;
                }
            }
            None if other.outdated() && (other.direct || other.told.unplaced) => found.push(other),
            None => {}
        }
    }
    found
}

/// Runs one tool, and reads what it printed.
fn run(root: &Path, app: &App, command: &Command, tool: &AuditTool) -> Result<Listed, Failure> {
    if let Some(why) = missing(root, command, tool).or_else(|| not_ready(root, command, tool)) {
        return Err(Failure::missing(why));
    }
    let done = output(root, app, command, tool).map_err(|error| failed(tool, &format!("{error:#}")))?;
    let (printed, said) = (String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    let code = done.status.code();
    if !tool.format.finished(code) {
        // Maven says what went wrong in its output.
        let told = if said.trim().is_empty() && tool.format.lists_all() { &printed } else { &said };
        return Err(failed(tool, &reason(told, code)));
    }
    let mut listed = tool.format.read(&printed, &said).map_err(|error| {
        // One that exits with 1 both when it finds something and when it can't go on: what it said tells why.
        match said.trim().is_empty() || !printed.trim().is_empty() {
            true => Failure::from(format!("{}'s output couldn't be read: {error}", name(tool))),
            false => failed(tool, &reason(&said, code)),
        }
    })?;
    if tool.format.partly(code) && listed.broke_off.is_none() {
        listed.broke_off = Some(failed(tool, &reason(&said, code)).why);
    }
    Ok(listed)
}

/// The tool, in messages: the program it's about.
fn name(tool: &AuditTool) -> &str {
    tool.program.as_deref().or(tool.run.first().map(String::as_str)).unwrap_or_default()
}

fn failed(tool: &AuditTool, why: &str) -> Failure {
    format!("{} failed: {why}", tool.run.iter().take(2).cloned().collect::<Vec<_>>().join(" ")).into()
}

/// The tool's program when it isn't there, and how to get it.
fn missing(root: &Path, command: &Command, tool: &AuditTool) -> Option<String> {
    let (dir, folders) = tools::command_folders(root, command);
    let first = tool.run.first()?;
    let gone = [Some(first), tool.program.as_ref()]
        .into_iter()
        .flatten()
        .find(|program| tools::program_path(&dir, &folders, program).is_none())?;
    let get = tool.get.as_ref().filter(|_| tool.program.is_none() || Some(gone) == tool.program.as_ref());
    let get = get.map_or(String::new(), |get| format!(" - to get it: {get}"));
    Some(format!("{gone} isn't installed{get}"))
}

/// What the app needs first: its own environment, for a tool that lists what's installed in it (another Python's
/// packages would be listed without it), or its lock file.
fn not_ready(root: &Path, command: &Command, tool: &AuditTool) -> Option<String> {
    if tool.format.reads_installed() && tools::lacks_own_folders(root, command) {
        let own = tools::own_folders(command).into_iter().next().and_then(|folder| folder.split('/').next());
        return Some(format!("its {} isn't there yet - install the app first (i)", own.unwrap_or("environment")));
    }
    let locked = tool.format != Format::CargoAudit || names_lock(tool) || cargo_lock(root, command).is_some();
    (!locked).then(|| format!("{} needs a {CARGO_LOCK} (cargo generate-lockfile makes it)", name(tool)))
}

/// Whether the command says itself which lock file it's about.
fn names_lock(tool: &AuditTool) -> bool {
    tool.run.iter().any(|word| CARGO_LOCK_OPTIONS.contains(&word.as_str()))
}

/// The lock file of the app's crate: in its folder, or its workspace's above it.
fn cargo_lock(root: &Path, command: &Command) -> Option<PathBuf> {
    let dir = root.join(&command.cwd);
    let above = dir.ancestors().take_while(|folder| folder.starts_with(root));
    above.map(|folder| folder.join(CARGO_LOCK)).find(|lock| lock.is_file())
}

fn output(root: &Path, app: &App, command: &Command, tool: &AuditTool) -> anyhow::Result<Output> {
    let spec = tools::command_spec(root, app, &tool.run)?;
    let mut running = std::process::Command::new(spec.program);
    running.args(spec.args).current_dir(spec.dir);
    // It has to be there for as long as the tool runs.
    let folder = (tool.format == Format::Gradle).then(Folder::new).transpose()?;
    match tool.format {
        // Without the file, cargo audit makes a lock file itself.
        Format::CargoAudit if !names_lock(tool) => {
            running.arg(CARGO_LOCK_OPTIONS[0]).args(cargo_lock(root, command));
        }
        Format::PipAudit => {
            let (dir, folders) = tools::command_folders(root, command);
            running.envs(tools::program_path(&dir, &folders, PYTHON).map(|python| (PIP_AUDIT_PYTHON, python)));
        }
        _ => {}
    }
    if let Some(folder) = &folder {
        running.arg(GRADLE_SCRIPT_OPTION).arg(folder.script()?);
    }
    // The app's own variables last: they win.
    running.envs(spec.env).stdin(Stdio::null());
    Ok(gently(running).output()?)
}

/// What a tool that failed said went wrong, in a line.
pub(super) fn reason(said: &str, code: Option<i32>) -> String {
    let plain = strip_ansi(said);
    let lines: Vec<&str> = plain.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let is_error = |line: &&str| {
        let line = line.to_lowercase();
        ERROR_WORDS.iter().any(|word| line.contains(word))
    };
    let raised = lines.iter().any(|line| line.starts_with(TRACEBACK));
    let under =
        |heading: &str| lines.iter().position(|line| *line == heading).map(|at| at + 1).filter(|at| *at < lines.len());
    let built = under(GRADLE_WHY).or_else(|| lines.iter().position(|line| line.starts_with(MAVEN_WHY)));
    let first = if raised { None } else { built.or_else(|| lines.iter().position(is_error)) };
    let Some(at) = first.or(lines.len().checked_sub(1)) else {
        return code.map_or("it was stopped".into(), |code| format!("it exited with {code} and said nothing"));
    };
    // "There are errors with the package patterns:" - the line after says which.
    let next = lines.get(at + 1).filter(|_| lines[at].ends_with(':')).copied().unwrap_or_default();
    let place = under(GRADLE_WHERE).map_or(String::new(), |at| format!("({})", lines[at]));
    let line = format!("{} {next}{place}", lines[at].trim_start_matches(MAVEN_WHY));
    line.trim().chars().filter(|c| !c.is_control()).take(REASON_CELLS).collect()
}

#[cfg(test)]
#[path = "audit_tools_tests.rs"]
mod tests;
