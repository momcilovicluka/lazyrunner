//! Which lazyrunner an agent's call goes to (#36), found again on every call: the one whose checkout holds the
//! agent's folder (`wt`, else where the server started). With none, when the folder is in a project lazyrunner has a
//! trusted profile for and no older lazyrunner answers on the old channel, the agent gets a headless lazyrunner of its
//! own: an open interactive lazyrunner starts it when one will (it lives on its own), else this server does - out of
//! the agent's job when Windows lets it (it lives on its own too), else ending with the agent's session. The call
//! waits for it to open. An untrusted profile isn't run for an agent: the user opens lazyrunner there once first.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lazyrunner_core::ipc;
use lazyrunner_core::paths::Paths;
use lazyrunner_core::profile::{self, trust};
use lazyrunner_core::run::headless::{self, SPAWN_REQUEST};
use lazyrunner_core::run::instances;
use serde_json::json;

use super::NoneHere;

/// How long a call waits for the headless lazyrunner it started to open, and how often it looks.
const SPAWN_WAIT: Duration = Duration::from_secs(30);
const SPAWN_POLL: Duration = Duration::from_millis(200);
/// How long an open lazyrunner has to answer whether it's there, or that it started one.
const PING_WAIT: Duration = Duration::from_secs(3);
/// What marks a git checkout's folder (a folder in a linked worktree, a file).
const GIT: &str = ".git";

/// Where a call for a folder goes.
#[derive(Debug, PartialEq)]
pub(super) enum Reach {
    /// The lazyrunner on this channel holds the folder.
    Channel(String),
    /// None does; the folder's project has a trusted profile: a headless lazyrunner starts in this checkout.
    Spawn(PathBuf),
    /// None does, and the profile of the folder's project isn't trusted yet.
    NeedsTrust(PathBuf),
    /// The folder isn't in a project lazyrunner knows: as before, the only one open, else none.
    Elsewhere,
}

/// A refusal said as it is (`needs_trust: …`).
#[derive(Debug)]
pub(super) struct Said(pub String);

impl std::fmt::Display for Said {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.0)
    }
}

impl std::error::Error for Said {}

fn said(text: String) -> io::Error {
    io::Error::other(Said(text))
}

/// Where a call for `folder` goes, as the registry and the profiles say now. A checkout of its own inside the one a
/// lazyrunner runs (a Claude Code worktree in `.claude/worktrees`) gets its own too: that lazyrunner's builds and
/// tests wouldn't see its edits.
pub(super) fn plan(paths: &Paths, folder: &Path) -> Reach {
    let open = instances::read(&paths.state_dir);
    let found = profile::find_project_profile(folder, &paths.profiles).ok().flatten();
    let project = found.and_then(|found| profile::resolve(&found, &paths.profiles).ok());
    let root = project.as_ref().and_then(|project| project.root.clone().filter(|_| project.path.exists()));
    if let Some(there) = instances::holding(&open, folder)
        && !root.as_deref().is_some_and(|root| nested(there, root))
    {
        return Reach::Channel(there.channel.clone());
    }
    let (Some(project), Some(root)) = (project, root) else { return Reach::Elsewhere };
    match trust::is_trusted(&project, &paths.trust_store()) {
        true => Reach::Spawn(root),
        false => Reach::NeedsTrust(root),
    }
}

/// Whether `root` is a git checkout of its own inside the one `there` runs.
fn nested(there: &instances::Instance, root: &Path) -> bool {
    !there.runs(root) && there.holds(root) && root.join(GIT).exists()
}

/// The channel of the lazyrunner for `folder`, starting a headless one when it gets one (`spawning`: one start at a
/// time for this server's calls; none: an ask that doesn't start one, such as the tool list's).
pub(super) async fn channel(
    paths: &Paths,
    folder: &Path,
    spawning: Option<&tokio::sync::Mutex<()>>,
) -> io::Result<String> {
    match (plan(paths, folder), spawning) {
        (Reach::Channel(name), _) => Ok(name),
        (Reach::Elsewhere, _) | (_, None) => crate::start::channel_for(paths, folder)
            .map_err(|none| io::Error::new(io::ErrorKind::NotFound, NoneHere(none))),
        (Reach::NeedsTrust(root), _) => Err(said(format!(
            "needs_trust: ask the user to open lazyrunner in {} once and trust its profile",
            root.display()
        ))),
        (Reach::Spawn(root), Some(spawning)) => {
            let legacy = instances::legacy_channel(&paths.state_dir);
            if instances::read(&paths.state_dir).is_empty() && answers(&legacy).await {
                return Ok(legacy);
            }
            let _one = spawning.lock().await;
            if let Some(there) = instances::holding(&instances::read(&paths.state_dir), folder) {
                return Ok(there.channel.clone());
            }
            spawn_and_wait(paths, &root).await
        }
    }
}

/// Whether a lazyrunner answers on `channel`.
async fn answers(channel: &str) -> bool {
    let asked = tokio::time::timeout(PING_WAIT, ipc::request(channel, &json!({ "state": true }))).await;
    asked.is_ok_and(|answer| answer.is_ok_and(|answer| answer["ok"] == true))
}

/// Starts a headless lazyrunner in `root` and waits for it to open; its channel.
async fn spawn_and_wait(paths: &Paths, root: &Path) -> io::Result<String> {
    let mut started = None;
    if !asked_an_open_one(paths, root).await {
        let exe = std::env::current_exe()?;
        let (_, child) = headless::spawn(&exe, root)?;
        started = Some(child);
    }
    let deadline = Instant::now() + SPAWN_WAIT;
    loop {
        if let Some(there) = instances::read(&paths.state_dir).into_iter().find(|there| there.runs(root)) {
            return Ok(there.channel);
        }
        if let Some(status) = started.as_mut().and_then(|child| child.try_wait().ok().flatten()) {
            return Err(said(format!(
                "not_running: the headless lazyrunner for {} quit as it started ({status}) - ask the user to open \
                 lazyrunner there",
                root.display()
            )));
        }
        if Instant::now() >= deadline {
            return Err(said(format!(
                "not_running: a headless lazyrunner for {} didn't open in {} s - try again, or ask the user to open \
                 lazyrunner there",
                root.display(),
                SPAWN_WAIT.as_secs()
            )));
        }
        tokio::time::sleep(SPAWN_POLL).await;
    }
}

/// Asks the open interactive lazyrunners, in turn, to start one for `root`; whether one did.
async fn asked_an_open_one(paths: &Paths, root: &Path) -> bool {
    let request = json!({ SPAWN_REQUEST: root.display().to_string() });
    for open in instances::read(&paths.state_dir).into_iter().filter(|open| !open.headless) {
        let asked = tokio::time::timeout(PING_WAIT, ipc::request(&open.channel, &request)).await;
        if asked.is_ok_and(|answer| answer.is_ok_and(|answer| answer["ok"] == true)) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use lazyrunner_core::profile::{ProfileDirs, REPO_PROFILE_FILE};
    use lazyrunner_core::testing::{TempDir, headless_lazyrunner, write};

    use super::*;

    #[tokio::test]
    async fn a_folder_without_a_lazyrunner_gets_a_headless_one_when_its_profile_is_trusted() {
        let temp = TempDir::new("mcp-reach");
        let profiles = ProfileDirs { user: temp.join("profiles"), bundled: temp.join("bundled"), only: None };
        let paths = Paths { config_file: temp.join("config.json"), state_dir: temp.join("state"), profiles };
        let (shop, other) = (temp.join("shop-fix"), temp.join("other"));
        let app = json!({ "key": "web", "name": "Web", "type": "npm", "dir": "web", "variants": [{ "script": "dev", "port": 31411 }] });
        let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "watch": ["web"], "apps": [app] });
        write(shop.join(REPO_PROFILE_FILE), &profile.to_string());
        write(other.join("README.md"), "nothing\n");
        let found = profile::find_project_profile(&shop, &paths.profiles).unwrap().unwrap();
        let project = profile::resolve(&found, &paths.profiles).unwrap();
        assert_eq!(plan(&paths, &shop.join("web")), Reach::NeedsTrust(shop.clone()), "not trusted: the user first");
        trust::approve(&project, &paths.trust_store()).unwrap();
        assert_eq!(plan(&paths, &shop.join("web")), Reach::Spawn(shop.clone()), "trusted: a headless one starts");
        let listing = channel(&paths, &shop, None).await.unwrap();
        assert_eq!(listing, instances::legacy_channel(&paths.state_dir), "but not for an ask that starts none");
        assert_eq!(plan(&paths, &other), Reach::Elsewhere, "no project: as before");
        let channel = headless_lazyrunner(&paths.state_dir, &shop.display().to_string(), std::process::id());
        assert_eq!(plan(&paths, &shop.join("web")), Reach::Channel(channel.clone()), "open now: that one");
        let nested = shop.join(".claude").join("worktrees").join("tidy");
        write(nested.join(REPO_PROFILE_FILE), &profile.to_string());
        assert_eq!(plan(&paths, &nested), Reach::Channel(channel), "a folder with a profile, not a checkout: that one");
        write(nested.join(GIT), "gitdir: elsewhere\n");
        let found = profile::find_project_profile(&nested, &paths.profiles).unwrap().unwrap();
        trust::approve(&profile::resolve(&found, &paths.profiles).unwrap(), &paths.trust_store()).unwrap();
        assert_eq!(plan(&paths, &nested.join("web")), Reach::Spawn(nested), "a checkout inside it: its own");
    }
}
