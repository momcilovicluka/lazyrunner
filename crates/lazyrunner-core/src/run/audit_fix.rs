//! What installs a command app's fixes (#93): its `"audit"`'s `"fix"` commands with a package's name and versions
//! filled in. Those come from outside - a registry, an advisory - so they're only ever arguments of their own words,
//! and one that doesn't look like a name or a version makes no command.

use std::sync::LazyLock;

use regex::Regex;

use super::audit::Package;
use crate::profile::{AUDIT_CURRENT, AUDIT_PACKAGE, AUDIT_VERSION, Audit};

/// A package's name: a word, or a Go module's path (`golang.org/x/text`).
static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_][A-Za-z0-9._~/-]*$").expect("a valid pattern"));
static VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._+-]*$").expect("a valid pattern"));
const PLACES: [&str; 3] = [AUDIT_PACKAGE, AUDIT_VERSION, AUDIT_CURRENT];
/// What would lead out of a folder, were a name ever taken for a path.
const UP: &str = "..";

/// A command of the fix that names no package: it runs once, after all the others (`go mod tidy`).
pub fn is_last(command: &[String]) -> bool {
    !command.iter().any(|word| PLACES.iter().any(|place| word.contains(place)))
}

/// What to change by hand to get `package`'s fix, for an app whose audit has no command for it.
pub fn by_hand(audit: &Audit, package: &Package) -> Option<String> {
    let (change, fix) = (audit.change.as_ref()?, package.fix.as_ref().filter(|fix| !fix.version.is_empty())?);
    Some(change.replace(AUDIT_PACKAGE, &fix.package).replace(AUDIT_VERSION, &fix.version))
}

/// The commands that install the fixes of `packages`, one after another: each package's own, then those that run once.
/// None for a package no fixed version is known for.
pub fn commands(audit: &Audit, packages: &[Package]) -> Vec<Vec<String>> {
    let mut each: Vec<Vec<String>> = Vec::new();
    for command in packages.iter().flat_map(|package| of_package(audit, package)) {
        if !each.contains(&command) {
            each.push(command);
        }
    }
    if !each.is_empty() {
        each.extend(audit.fix.iter().filter(|command| is_last(command)).cloned());
    }
    each
}

fn of_package(audit: &Audit, package: &Package) -> Vec<Vec<String>> {
    let Some(fix) = &package.fix else { return Vec::new() };
    let values = [fix.package.as_str(), fix.version.as_str(), package.current.as_str()];
    let sound = NAME.is_match(values[0]) && !values[0].contains(UP) && VERSION.is_match(values[1]);
    let fill =
        |word: &String| PLACES.iter().zip(values).fold(word.clone(), |word, (place, value)| word.replace(place, value));
    let needs_current = |command: &[String]| command.iter().any(|word| word.contains(AUDIT_CURRENT));
    audit
        .fix
        .iter()
        .filter(|command| sound && !is_last(command))
        .filter(|command| !needs_current(command) || VERSION.is_match(values[2]))
        .map(|command| command.iter().map(fill).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::audit::Fix;
    use super::*;

    fn audit(fix: &[&str]) -> Audit {
        Audit {
            vulnerable: None,
            outdated: None,
            change: None,
            fix: fix.iter().map(|line| crate::profile::load::split(line)).collect(),
        }
    }

    fn package(name: &str, current: &str, fixed: &str) -> Package {
        let fix = Some(Fix { package: name.into(), version: fixed.into(), major: false });
        Package { name: name.into(), current: current.into(), fix, ..Package::default() }
    }

    fn read(audit: &Audit, packages: &[Package]) -> Vec<String> {
        commands(audit, packages).iter().map(|command| command.join(" ")).collect()
    }

    #[test]
    fn each_packages_command_is_filled_in_and_one_without_a_package_runs_once_at_the_end() {
        let go = audit(&["go get {package}@{version}", "go mod tidy"]);
        let two = [package("golang.org/x/text", "v0.3.0", "v0.3.7"), package("example.com/b/v2", "v2.0.0", "v2.1.0")];
        let expected = ["go get golang.org/x/text@v0.3.7", "go get example.com/b/v2@v2.1.0", "go mod tidy"];
        assert_eq!(read(&go, &two), expected);
        assert_eq!(read(&go, &[two[0].clone(), two[0].clone()]).len(), 2, "each once");
        let rust = audit(&["cargo update -p {package}@{current} --precise {version}"]);
        assert_eq!(
            read(&rust, &[package("time", "0.1.42", "0.2.23")]),
            ["cargo update -p time@0.1.42 --precise 0.2.23"]
        );
        let none = Package { fix: None, ..two[0].clone() };
        assert!(read(&go, &[none]).is_empty(), "nothing to fix: nothing to tidy either");
    }

    #[test]
    fn a_name_or_version_that_isnt_one_makes_no_command() {
        let pip = audit(&["python -m pip install -U {package}=={version}"]);
        assert_eq!(read(&pip, &[package("Flask_Login", "0.1", "1.0.post1+local")]).len(), 1);
        for name in
            ["", "-r", "--index-url=x", "a b", "a;b", "a&calc", "a\"b", "../x", "a/../b", "a%PATH%", "a\nb", "{cwd}"]
        {
            assert!(read(&pip, &[package(name, "1.0", "1.1")]).is_empty(), "{name:?}");
        }
        for version in ["", "-1", "1.0 --pre", "1.0|x", "$(x)", ">=1.0", "{port}"] {
            assert!(read(&pip, &[package("flask", "1.0", version)]).is_empty(), "{version:?}");
        }
        let rust = audit(&["cargo update -p {package}@{current} --precise {version}"]);
        assert!(read(&rust, &[package("time", "", "0.2.23")]).is_empty(), "its version now isn't known");
    }
}
