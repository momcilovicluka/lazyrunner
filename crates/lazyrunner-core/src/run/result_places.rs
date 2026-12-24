//! Where a tool that chooses the place itself leaves a run's results (#91, #108): a file, a folder of them, or the
//! same folder of every module of a build (`**/target/surefire-reports`, `**/build/test-results/*`).

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use super::command_suite::RESULTS_EXTENSION;
use super::suites::walk_until;
use super::tools;
use super::watcher::{Sources, glob_pattern};

/// At a place's start: in the app's folder, and in every module's.
const EVERY_MODULE: &str = "**";
/// Any name, or any part of one.
const ANY: char = '*';
/// The folder of a module's code, which holds no module.
const CODE: &str = "src";

/// The results files at `place`, from `folder`: a file as it is, there or not, and a folder's own `.xml` files whose
/// names start with `prefix`.
pub fn files(folder: &Path, place: &str, prefix: &str) -> Vec<PathBuf> {
    if !place.contains(ANY) {
        return in_place(folder.join(place), prefix);
    }
    let parts: Vec<&str> = place.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
    let (starts, rest) = match parts.split_first() {
        Some((&EVERY_MODULE, rest)) => (modules(folder), rest),
        _ => (vec![folder.to_path_buf()], parts.as_slice()),
    };
    let places = rest.iter().fold(starts, |places, part| places.iter().flat_map(|place| named(place, part)).collect());
    places.into_iter().filter(|place| place.exists()).flat_map(|place| in_place(place, prefix)).collect()
}

/// `place` itself when it's no folder, else its results files.
pub fn in_place(place: PathBuf, prefix: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(&place) else { return vec![place] };
    let is_results = |path: &PathBuf| {
        let named = path.file_name().is_some_and(|name| name.to_string_lossy().starts_with(prefix));
        named && path.is_file() && path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case(RESULTS_EXTENSION))
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).filter(is_results).collect();
    files.sort();
    files
}

/// What `place` has of that name.
fn named(place: &Path, name: &str) -> Vec<PathBuf> {
    if !name.contains(ANY) {
        return vec![place.join(name)];
    }
    let (Some(pattern), Ok(entries)) = (glob_pattern(name), std::fs::read_dir(place)) else { return Vec::new() };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| pattern.is_match(&entry.file_name().to_string_lossy()))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

/// The folders under `folder` that can be a module's, itself first: not a module's code, build output or packages.
fn modules(folder: &Path) -> Vec<PathBuf> {
    let found = RefCell::new(vec![folder.to_path_buf()]);
    let entered = |inside: &Path| {
        let name = inside.file_name().unwrap_or_default().to_string_lossy();
        let module =
            Sources::enters(inside) && name != CODE && !name.starts_with('.') && !tools::another_checkout(inside);
        if module {
            found.borrow_mut().push(inside.to_path_buf());
        }
        module
    };
    walk_until(folder, entered, |_| false);
    found.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, write};

    fn found(temp: &TempDir, place: &str, prefix: &str) -> Vec<String> {
        let relative = |path: PathBuf| path.strip_prefix(temp.path()).unwrap().to_string_lossy().replace('\\', "/");
        files(temp.path(), place, prefix).into_iter().map(relative).collect()
    }

    #[test]
    fn a_file_or_a_folder_is_that_one() {
        let temp = TempDir::new("result-places");
        assert_eq!(found(&temp, "out/junit.xml", ""), ["out/junit.xml"], "not there yet");
        write(temp.join("out/b.xml"), "");
        write(temp.join("out/a.XML"), "");
        write(temp.join("out/notes.txt"), "");
        write(temp.join("out/more/c.xml"), "");
        assert_eq!(found(&temp, "out", ""), ["out/a.XML", "out/b.xml"]);
        assert_eq!(found(&temp, "out/b.xml", ""), ["out/b.xml"]);
    }

    #[test]
    fn every_modules_folder_is_looked_in_and_no_other() {
        let temp = TempDir::new("result-places-modules");
        for file in [
            "target/surefire-reports/TEST-A.xml",
            "target/surefire-reports/testng-results.xml",
            "cart/target/surefire-reports/TEST-B.xml",
            "services/tax/target/surefire-reports/TEST-C.xml",
            "cart/src/test/resources/target/surefire-reports/TEST-D.xml",
            "node_modules/x/target/surefire-reports/TEST-E.xml",
            ".cache/target/surefire-reports/TEST-F.xml",
            "cart/target/classes/target/surefire-reports/TEST-G.xml",
        ] {
            write(temp.join(file), "");
        }
        assert_eq!(
            found(&temp, "**/target/surefire-reports", "TEST-"),
            [
                "target/surefire-reports/TEST-A.xml",
                "cart/target/surefire-reports/TEST-B.xml",
                "services/tax/target/surefire-reports/TEST-C.xml",
            ]
        );
        assert!(found(&temp, "**/target/failsafe-reports", "TEST-").is_empty());
    }

    #[test]
    fn a_folder_for_each_of_gradles_test_tasks_is_found_by_any_name() {
        let temp = TempDir::new("result-places-tasks");
        write(temp.join("cart/build/test-results/test/TEST-A.xml"), "");
        write(temp.join("cart/build/test-results/test/binary/results.bin"), "");
        write(temp.join("cart/build/test-results/integrationTest/TEST-B.xml"), "");
        assert_eq!(
            found(&temp, "**/build/test-results/*", "TEST-"),
            ["cart/build/test-results/integrationTest/TEST-B.xml", "cart/build/test-results/test/TEST-A.xml"]
        );
    }
}
