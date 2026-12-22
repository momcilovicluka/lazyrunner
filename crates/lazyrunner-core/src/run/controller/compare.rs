//! Where a request can be compared (#118): the project's other worktrees whose lazyrunner runs the same app now, and the
//! URLs both get it at.

use std::path::PathBuf;

use super::Controller;
use crate::run::instances;
use crate::run::requests::{self, Request};
use crate::run::worktrees;

/// Another worktree that runs the app: its checkout, what it's called, the app's port there, and the database both use
/// when it's one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct There {
    pub root: PathBuf,
    pub name: String,
    pub port: u16,
    pub shared_database: Option<String>,
}

const UP: &str = "up";

impl Controller {
    /// The other worktrees that answer for `app` now, as last read; why none does otherwise.
    pub fn comparable(&self, app: &str) -> Result<Vec<There>, String> {
        let name = self.app(app).map_or(app, |app| app.name.as_str());
        let elsewhere = |root: &str| !worktrees::same_path(&PathBuf::from(root), &self.root);
        let others: Vec<_> = self
            .other_instances()
            .iter()
            .filter(|other| other.project == self.project.id && elsewhere(&other.root))
            .collect();
        if others.is_empty() {
            return Err("no other worktree has a lazyrunner open: open one there first (Alt+w lists them)".into());
        }
        let sharing = self.sharing();
        let found: Vec<There> = others
            .iter()
            .filter_map(|other| {
                let theirs = other.apps.iter().find(|theirs| theirs.key == app && theirs.state == UP)?;
                let root = PathBuf::from(&other.root);
                let shared = sharing.iter().find(|sharer| worktrees::same_path(&sharer.root, &root));
                Some(There {
                    port: theirs.port?,
                    name: self.worktree_name(&root),
                    shared_database: shared.map(|sharer| sharer.database.clone()),
                    root,
                })
            })
            .collect();
        if found.is_empty() {
            let states: Vec<String> = others
                .iter()
                .map(|other| {
                    let state = other.apps.iter().find(|theirs| theirs.key == app).map(|theirs| theirs.state.as_str());
                    let state = state.unwrap_or(instances::STOPPED);
                    format!("{} in {}", state, self.worktree_name(&PathBuf::from(&other.root)))
                })
                .collect();
            return Err(format!("{name} is {} - start it there first", states.join(", ")));
        }
        Ok(found)
    }

    /// Where `request` goes in this worktree and in `there`, by the other lazyrunners as last read: `there` may have
    /// closed, or moved its app to another port, since it was picked.
    pub fn compare_urls(&self, request: &Request, there: &There) -> Result<(String, String), String> {
        let name = self.app(&request.app).map_or(request.app.as_str(), |app| app.name.as_str());
        if !self.is_running(&request.app) {
            return Err(format!("{name} isn't running here - start it to compare"));
        }
        let own = self.port(&request.app).ok_or_else(|| format!("{name}'s port here isn't known"))?;
        let now = self.comparable(&request.app)?.into_iter().find(|now| worktrees::same_path(&now.root, &there.root));
        let port = now.ok_or_else(|| format!("{name} no longer runs in {}", there.name))?.port;
        if port == own {
            return Err(format!("{name} has the same port, {own}, here and in {}: it would get both", there.name));
        }
        let here = requests::local_url(request, Some(own)).unwrap_or_default();
        let scheme = here.split("://").next().unwrap_or("http");
        Ok((here.clone(), format!("{scheme}://localhost:{port}{}", request.path)))
    }
}
