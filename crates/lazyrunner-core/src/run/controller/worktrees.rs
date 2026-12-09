//! The repo's worktrees in the controller (#36): read in the background when asked, each step's news folded into
//! the board as it comes ([`crate::run::worktrees::Board::apply`]); a new one made step by step in the background
//! ([`crate::run::worktree_steps`]), and one removed - git's reason kept when only `--force` would do it.

use std::path::{Path, PathBuf};

use super::Controller;
use crate::output::Hue;
use crate::profile::AppKind;
use crate::run::checks::Status;
use crate::run::worktree_steps::{self, Creation, DEFAULT_FILES, Install, News, Plan, Wanted};
use crate::run::{Event, worktrees};

/// The setting of the least free space a new worktree leaves, in GB.
pub const DISK_FLOOR: &str = "diskFloorGb";
/// What an install the new worktree can't run from here says.
const RUN_IT_THERE: &str = "run it there: i installs it once lazyrunner is in the new worktree";

impl Controller {
    /// Reads the worktrees again in the background; what an earlier read still says is dropped.
    pub fn refresh_worktrees(&mut self) {
        self.read_leases();
        self.worktrees.generation += 1;
        self.worktrees.reading = true;
        let (root, events, generation) = (self.root.clone(), self.events.clone(), self.worktrees.generation);
        std::thread::spawn(move || {
            worktrees::read(&root, |news| {
                let _ = events.send(Event::Worktrees { generation, news });
            });
        });
    }

    /// Whether lazyrunner runs a linked worktree rather than the repo's main checkout.
    pub fn in_linked_worktree(&self) -> bool {
        self.git_dir.as_deref().is_some_and(worktrees::linked)
    }

    /// `diskFloorGb` in bytes: below this much free on the repo's volume, no new worktree.
    pub fn disk_floor(&self) -> u64 {
        worktrees::floor_bytes(self.config[DISK_FLOOR].as_u64().unwrap_or(worktrees::DISK_FLOOR_GB))
    }

    /// The profile's `worktreeFiles`, else lazyrunner's.
    pub fn worktree_files(&self) -> Vec<String> {
        let defaults = || DEFAULT_FILES.map(str::to_string).to_vec();
        self.project.worktree_files.clone().unwrap_or_else(defaults)
    }

    /// A new worktree in `folder` on `wanted`'s branch, made from the checkout lazyrunner runs (its changes brought
    /// along when `bring`), step by step in the background; its job.
    pub fn create_worktree(&mut self, wanted: Wanted, folder: PathBuf, bring: bool) -> u64 {
        let job = self.new_worktree.as_ref().map_or(1, |creation| creation.job + 1);
        let installs = self.installs_in(&folder);
        let plan = Plan {
            source: self.root.clone(),
            folder,
            wanted,
            bring,
            files: self.worktree_files(),
            installs,
            pull_branch: worktree_steps::pull_branch,
        };
        self.new_worktree = Some(Creation::new(job, &plan));
        self.add_log(format!("Making a worktree in {}…", plan.folder.display()), Hue::Cyan);
        let events = self.events.clone();
        std::thread::spawn(move || {
            worktree_steps::run(&plan, &|news| {
                let _ = events.send(Event::NewWorktree { job, news });
            });
        });
        job
    }

    /// What the apps need before they start in a worktree in `folder`: npm ci once per npm folder, dotnet restore of
    /// each .NET app's project; a command app's install is one to run there.
    fn installs_in(&self, folder: &Path) -> Vec<Install> {
        let mut installs = Vec::new();
        let mut folders: Vec<&String> = Vec::new();
        for app in &self.apps {
            let install = match &app.kind {
                AppKind::Npm { dir, .. } if !folders.contains(&dir) => {
                    folders.push(dir);
                    let what = format!("npm ci · {}", app.name);
                    match self.commands.npm_ci(&folder.join(dir)) {
                        Ok(spec) => Install::Run { what, spec },
                        Err(error) => Install::There { what, why: error.to_string() },
                    }
                }
                AppKind::Dotnet { project, .. } => {
                    let what = format!("dotnet restore · {}", app.name);
                    Install::Run { what, spec: self.commands.restore(folder, project) }
                }
                AppKind::Command(command) if !command.install.is_empty() => {
                    let what = format!("{} · {}", command.install.join(" "), app.name);
                    Install::There { what, why: RUN_IT_THERE.into() }
                }
                _ => continue,
            };
            installs.push(install);
        }
        installs
    }

    /// A new worktree's news; once it's over, what came of it is said and the worktrees are read again.
    pub(super) fn new_worktree_news(&mut self, job: u64, news: News) {
        let now = (self.now)();
        let Some(creation) = self.new_worktree.as_mut().filter(|creation| creation.job == job) else { return };
        let over = matches!(news, News::Ended { .. });
        creation.apply(news, now);
        if !over {
            return;
        }
        let folder = creation.folder.display().to_string();
        let failed = creation.rows.iter().find(|row| row.status == Status::Fail);
        let (said, hue) = match (creation.ended, failed) {
            (Some(true), None) => (format!("✓ The worktree in {folder} is ready"), Hue::Green),
            (Some(true), Some(row)) => (
                format!("✗ {}: {} - the worktree stays in {folder} (Del in Alt+w removes it)", row.what, row.detail),
                Hue::Red,
            ),
            (_, failed) => {
                let why = failed.map_or_else(String::new, |row| format!(": {}", row.detail));
                (format!("✗ No worktree was made{why}"), Hue::Red)
            }
        };
        self.add_log(said, hue);
        self.refresh_worktrees();
    }

    /// Removes the worktree in `path` in the background (`force`: with `--force`, after a second yes).
    pub fn remove_worktree(&mut self, path: PathBuf, force: bool) {
        if let Some(removing) = &self.removing_worktree {
            let said = format!("{} is still being removed - one at a time", removing.display());
            self.add_log(said, Hue::Gray);
            return;
        }
        self.removing_worktree = Some(path.clone());
        self.worktree_refusal = None;
        let how = if force { " (--force)" } else { "" };
        self.add_log(format!("Removing the worktree in {}{how}…", path.display()), Hue::Cyan);
        let (root, events) = (self.root.clone(), self.events.clone());
        std::thread::spawn(move || {
            let result = worktree_steps::remove(&root, &path, force);
            let _ = events.send(Event::WorktreeRemoved { path, force, result });
        });
    }

    /// A removal ended: said, the worktrees read again; git's reason kept when `--force` would do it.
    pub(super) fn worktree_removed(&mut self, path: PathBuf, force: bool, result: Result<(), String>) {
        self.removing_worktree = None;
        let shown = path.display().to_string();
        match result {
            Ok(()) => {
                let freed = crate::run::slots::release(&self.config_file.path, &path).unwrap_or(false);
                self.read_leases();
                let slot = if freed { " and freed its slot" } else { "" };
                self.add_log(format!("✓ Removed the worktree in {shown}, its folder with it{slot}"), Hue::Green);
                self.copy_left_behind(&path);
            }
            Err(why) if !force && worktree_steps::needs_force(&why) => {
                self.add_log(format!("git won't remove {shown}: {why}"), Hue::Yellow);
                self.worktree_refusal = Some((path, why));
            }
            Err(why) => self.add_log(format!("✗ {shown} wasn't removed: {why}"), Hue::Red),
        }
        self.refresh_worktrees();
    }
}
