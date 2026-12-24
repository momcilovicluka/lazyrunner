//! A Java app's packages between its two tools (#108): Gradle needs lazyrunner's script to list them, and osv-scanner
//! needs a file with them. Both are in a folder of lazyrunner's own that goes when the scan is done, so nothing is
//! written among the app's files.

use std::fmt::Write;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use anyhow::{Context, Result};

use super::audit::Package;

const SCRIPT: &str = include_str!("audit_packages.gradle");
const SCRIPT_FILE: &str = "packages.gradle";
/// osv-scanner takes a file for what its name says it is: this one has a package a line, and no format of a build's.
const LIST_FILE: &str = "gradle.lockfile";

/// The folder, for one scan.
pub struct Folder(PathBuf);

impl Folder {
    /// A new one: never one that's there already, whose files could be someone else's.
    pub fn new() -> Result<Self> {
        static MADE: AtomicU32 = AtomicU32::new(0);
        loop {
            let made = MADE.fetch_add(1, Ordering::Relaxed);
            let folder = std::env::temp_dir().join(format!("lazyrunner-audit-{}-{made}", std::process::id()));
            match std::fs::create_dir(&folder) {
                Ok(()) => return Ok(Self(folder)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error).with_context(|| format!("couldn't make {}", folder.display())),
            }
        }
    }

    /// The script that has Gradle list the packages.
    pub fn script(&self) -> Result<PathBuf> {
        self.file(SCRIPT_FILE, SCRIPT)
    }

    /// The file with `packages`.
    pub fn list(&self, packages: &[Package]) -> Result<PathBuf> {
        let mut lines = String::new();
        for package in packages {
            writeln!(lines, "{}:{}=runtimeClasspath", package.name, package.current)?;
        }
        self.file(LIST_FILE, &lines)
    }

    fn file(&self, name: &str, text: &str) -> Result<PathBuf> {
        let file = self.0.join(name);
        std::fs::write(&file, text).with_context(|| format!("couldn't write {}", file.display()))?;
        Ok(file)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `run` with the file of packages where it says `{packages}`.
pub fn with_list(run: &[String], place: &str, list: &Path) -> Vec<String> {
    run.iter().map(|word| word.replace(place, &list.display().to_string())).collect()
}
