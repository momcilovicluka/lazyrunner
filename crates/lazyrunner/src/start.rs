//! `lazyrunner [start]`, `stop`, `restart`, `release`, and the hidden `run` (tests, and the headless lazyrunner an
//! agent gets) and `__guard`: finding the project, the trust question, talking to a lazyrunner that is already open,
//! taking a headless one over, and running the project's UI.

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use lazyrunner_core::config::ConfigFile;
use lazyrunner_core::ipc;
use lazyrunner_core::json;
use lazyrunner_core::paths::Paths;
use lazyrunner_core::profile::{self, Project, REPO_PROFILE_FILE, trust};
use lazyrunner_core::run::child::Guard;
use lazyrunner_core::run::controller::Passed;
use lazyrunner_core::run::headless::{self, RELEASE_REQUEST};
use lazyrunner_core::run::instances::{self, Instance, Lifetime};
use lazyrunner_core::run::tools::git_common_dir;
use lazyrunner_core::run::worktrees::same_path;
use lazyrunner_ui::project_run::{FIELD, Finished, ProjectOptions, ProjectRun, SETTINGS_ACTION, run_project};
use lazyrunner_ui::screen::Exit;
use lazyrunner_ui::terminal::Surface;
use lazyrunner_ui::theme::ColorMode;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use serde_json::json;

use crate::do_cli::{DONE, NOT_RUNNING, REFUSED};
use crate::profile_cli::install_dir;

/// The control channel of the lazyrunner open for `folder` (#36): the one whose checkout is the deepest that holds
/// it, else the only one open (it says itself when the folder isn't its own). With none registered, the channel an
/// older lazyrunner listens on, if one is still open. Else what to say: none open for the folder, and which are.
pub(crate) fn channel_for(paths: &Paths, folder: &Path) -> Result<String, String> {
    let open = instances::read(&paths.state_dir);
    if open.is_empty() {
        return Ok(instances::legacy_channel(&paths.state_dir));
    }
    instances::resolve(open, folder).map(|found| found.channel).map_err(|open| instances::none_for(folder, &open))
}

/// The control channel for the folder lazyrunner was started in.
pub(crate) fn channel_here(paths: &Paths) -> Result<String, String> {
    let here = std::env::current_dir().map_err(|error| error.to_string())?;
    channel_for(paths, &here)
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread().enable_all().build()?)
}

/// Asks the lazyrunner on `channel` to do `action` (on `root`: another worktree switches, another project reopens);
/// false when it doesn't answer.
fn send_to(channel: &str, action: &str, root: Option<&Path>) -> bool {
    let Ok(runtime) = runtime() else { return false };
    let mut request = json!({ "action": action });
    if let Some(root) = root {
        request["root"] = json!(root.display().to_string());
    }
    runtime.block_on(ipc::request(channel, &request)).is_ok_and(|answer| answer["ok"] == true)
}

/// Whether a lazyrunner is open on this machine: one in the registry, or an older one answering on its channel.
pub fn is_open(paths: &Paths) -> bool {
    if !instances::read(&paths.state_dir).is_empty() {
        return true;
    }
    let Ok(runtime) = runtime() else { return false };
    runtime
        .block_on(ipc::request(&instances::legacy_channel(&paths.state_dir), &json!({ "state": true })))
        .is_ok_and(|answer| answer["ok"] == true)
}

/// `lazyrunner stop` and `lazyrunner restart`: to the lazyrunner open for this folder.
pub fn send(action: &str) -> Result<()> {
    let paths = Paths::from_env(&install_dir());
    match channel_here(&paths) {
        Ok(channel) if send_to(&channel, action, None) => {
            println!("lazyrunner is open in another terminal - sent it '{action}'.")
        }
        Ok(_) => println!("{}", instances::NOT_RUNNING),
        Err(none) => println!("{none}"),
    }
    Ok(())
}

/// Where `lazyrunner start` in a checkout goes (#36).
#[derive(Debug, PartialEq)]
enum Goes {
    /// To the lazyrunner on this channel, which starts (or reopens on) the checkout.
    Send(String),
    /// A new lazyrunner opens here and takes over the headless one on this channel, which runs this checkout.
    TakeOver(String),
    /// A new lazyrunner opens here.
    Open,
}

/// Where `lazyrunner start` in `root` goes (#36): to the lazyrunner that runs this checkout already (a headless one is
/// taken over); to a new one beside those that run other worktrees of its repo; to the only one open when it runs
/// another project (it reopens on this one, as before).
fn start_goes_to(paths: &Paths, root: &Path) -> Goes {
    let open = instances::read(&paths.state_dir);
    if open.is_empty() {
        return Goes::Send(instances::legacy_channel(&paths.state_dir));
    }
    match open.iter().find(|instance| instance.runs(root)) {
        Some(running) if running.headless => return Goes::TakeOver(running.channel.clone()),
        Some(running) => return Goes::Send(running.channel.clone()),
        None => {}
    }
    let repo = git_common_dir(root);
    let same_repo = |instance: &&Instance| {
        repo.as_deref()
            .is_some_and(|repo| git_common_dir(Path::new(&instance.root)).is_some_and(|other| same_path(&other, repo)))
    };
    match open.as_slice() {
        [only] if !same_repo(&only) => Goes::Send(only.channel.clone()),
        _ => Goes::Open,
    }
}

/// The project this folder belongs to, else the configured repoRoot's.
fn find_project(paths: &Paths) -> Result<Project> {
    let here = std::env::current_dir()?;
    let dirs = &paths.profiles;
    let (_, warnings) = profile::known_profiles(dirs).unwrap_or_default();
    for warning in warnings {
        eprintln!("Skipped a profile: {warning}");
    }
    if let Some(found) = profile::find_project_profile(&here, dirs)? {
        return profile::resolve(&found, dirs);
    }
    let config = ConfigFile::new(&paths.config_file).load(None);
    let fallback = json::text(json::field(&config, "repoRoot"));
    if !fallback.is_empty()
        && Path::new(&fallback).is_dir()
        && let Some(found) = profile::find_project_profile(Path::new(&fallback), dirs)?
    {
        return profile::resolve(&found, dirs);
    }
    if io::stdin().is_terminal() && io::stdout().is_terminal() {
        let root = lazyrunner_core::profiletools::init_root(None, &here)?;
        return Ok(Project::unprofiled(&root));
    }
    let place = if fallback.is_empty() {
        "and no repoRoot is configured".to_string()
    } else {
        format!("and repoRoot '{fallback}' (in {}) isn't one either", paths.config_file.display())
    };
    bail!(
        "lazyrunner: no project here - neither this folder nor a parent has a {REPO_PROFILE_FILE} or the marker file of a known profile, {place}. Add a {REPO_PROFILE_FILE} (projects/README.md; lazyrunner profile init writes a start)."
    )
}

/// How lazyrunner opens: whether it starts the apps, and whether it leaves the session kept when it last closed
/// (`--fresh`, #85).
#[derive(Clone, Debug)]
pub struct Opening {
    pub start_now: bool,
    pub fresh: bool,
    /// `lazyrunner settings [field]`: the settings editor opens on it (#115).
    pub setting: Option<String>,
    /// How long it lives: interactive, or headless for an agent (#36).
    pub lifetime: Lifetime,
    /// The channel of the headless lazyrunner of this checkout, taken over as it opens (#36).
    pub pull: Option<String>,
}

/// What a control request names its action by.
const ACTION: &str = "action";

/// `lazyrunner settings [field]` (#115): the open lazyrunner shows the field in its settings editor, else lazyrunner
/// opens on the project here with the editor on it.
pub fn settings(field: Option<String>, fresh: bool) -> Result<()> {
    let paths = Paths::from_env(&install_dir());
    let field = field.unwrap_or_default();
    let request = json!({ ACTION: SETTINGS_ACTION, FIELD: field });
    let sent = channel_here(&paths).is_ok_and(|channel| {
        runtime()
            .map(|runtime| runtime.block_on(ipc::request(&channel, &request)).is_ok_and(|answer| answer["ok"] == true))
            .unwrap_or(false)
    });
    if sent {
        println!(
            "lazyrunner is open in another terminal - its settings editor shows {}.",
            if field.is_empty() { "the settings" } else { &field }
        );
        return Ok(());
    }
    open(false, fresh, Some(field))
}

/// `lazyrunner` and `lazyrunner start`: opens the project here (or tells the open lazyrunner to start it).
pub fn start(explicit: bool, fresh: bool) -> Result<()> {
    open(explicit, fresh, None)
}

fn open(explicit: bool, fresh: bool, setting: Option<String>) -> Result<()> {
    let paths = Paths::from_env(&install_dir());
    let project = find_project(&paths)?;
    let profiled = project.path.exists();
    if profiled && !confirm_trust(&project, &paths)? {
        std::process::exit(1);
    }
    let root = project.root.clone().unwrap_or_else(|| PathBuf::from("."));
    let goes = if setting.is_none() { start_goes_to(&paths, &root) } else { Goes::Open };
    if let Goes::Send(channel) = &goes
        && send_to(channel, "start", project.root.as_deref())
    {
        println!("lazyrunner is open in another terminal - sent it 'start'.");
        return Ok(());
    }
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        bail!("lazyrunner: needs an interactive terminal (input or output is redirected).");
    }
    let config = ConfigFile::new(&paths.config_file).load(Some(&project.id));
    let start_now = profiled && (explicit || lazyrunner_core::config::Toggle::AutoStartOnOpen.read(&config));
    let pull = match goes {
        Goes::TakeOver(channel) => Some(channel),
        _ => None,
    };
    run(project, paths, None, Opening { start_now, fresh, setting, lifetime: Lifetime::Interactive, pull })
}

/// `lazyrunner release [<dir>]` (#36): the headless lazyrunner of the folder stops its apps and quits. One in a
/// terminal isn't closed from here: it says which. Exits 0 when released, 1 refused, 3 when none is open there.
pub fn release(dir: Option<PathBuf>) -> Result<()> {
    let paths = Paths::from_env(&install_dir());
    let folder = match dir {
        Some(dir) => dir,
        None => std::env::current_dir()?,
    };
    let folder = std::path::absolute(&folder).unwrap_or(folder);
    let open = instances::read(&paths.state_dir);
    let Some(there) = instances::holding(&open, &folder) else {
        eprintln!("No lazyrunner is open for {}.", folder.display());
        std::process::exit(NOT_RUNNING);
    };
    if !there.headless {
        eprintln!(
            "The lazyrunner in {} runs in a terminal - close it in its terminal (PID {}).",
            there.root, there.pid
        );
        std::process::exit(REFUSED);
    }
    let answer = runtime()?.block_on(ipc::request(&there.channel, &json!({ RELEASE_REQUEST: true })));
    match answer {
        Ok(answer) if answer["ok"] == true => {
            println!("Released the headless lazyrunner of {} - it stops its apps and quits.", there.root);
            std::process::exit(DONE)
        }
        Ok(answer) => {
            eprintln!("{}", answer["error"].as_str().unwrap_or("it refused"));
            std::process::exit(REFUSED)
        }
        Err(_) => {
            eprintln!("The headless lazyrunner of {} didn't answer - it may have just quit.", there.root);
            std::process::exit(NOT_RUNNING)
        }
    }
}

/// The trust question on the terminal (answered already when the profile is trusted as it is).
fn confirm_trust(project: &Project, paths: &Paths) -> Result<bool> {
    let mut ask = |prompt: &str| -> String {
        print!("{prompt} ");
        let _ = io::stdout().flush();
        let mut answer = String::new();
        let _ = io::stdin().lock().read_line(&mut answer);
        answer
    };
    Ok(trust::confirm(project, &paths.trust_store(), &mut io::stdout(), &mut ask)?)
}

/// The project lazyrunner reopens on (`interactive`: the trust question may be asked; else it has to be trusted).
fn reopen_project(root: &Path, paths: &Paths, interactive: bool) -> Result<Option<Project>> {
    let found = profile::find_project_profile(root, &paths.profiles)?
        .ok_or_else(|| anyhow!("lazyrunner: {} is not a project (no profile matches it).", root.display()))?;
    let project = profile::resolve(&found, &paths.profiles)?;
    let trusted =
        if interactive { confirm_trust(&project, paths)? } else { trust::is_trusted(&project, &paths.trust_store()) };
    Ok(trusted.then_some(project))
}

/// The hidden `lazyrunner run --root <dir>` the tests use, and an agent's headless lazyrunner (#36, `--lifetime`):
/// no trust question (an untrusted repo profile is an error), optionally headless. An agent's quits at once when a
/// lazyrunner runs the checkout already (two agents asked at the same time).
pub fn run_root(
    root: &Path,
    headless: Option<(u16, u16)>,
    ipc: Option<String>,
    opening: Opening,
    handover: Option<(PathBuf, Vec<u64>)>,
    notes: Vec<String>,
) -> Result<()> {
    let paths = Paths::from_env(&install_dir());
    let found = profile::find_project_profile(root, &paths.profiles)?
        .ok_or_else(|| anyhow!("lazyrunner: {} is not a project (no profile matches it).", root.display()))?;
    let project = profile::resolve(&found, &paths.profiles)?;
    if !trust::is_trusted(&project, &paths.trust_store()) {
        bail!("lazyrunner: {} isn't trusted yet - run lazyrunner in that repo to review it.", project.path.display());
    }
    let runs_already = instances::read(&paths.state_dir).iter().any(|instance| instance.runs(root));
    if opening.lifetime != Lifetime::Interactive && runs_already {
        return Ok(());
    }
    run_with(project, paths, headless, ipc, opening, handover, notes)
}

fn run(project: Project, paths: Paths, ipc: Option<String>, opening: Opening) -> Result<()> {
    run_with(project, paths, None, ipc, opening, None, Vec::new())
}

/// Runs the project, and again each time it asks to be reopened (another project, or its profile reloaded).
fn run_with(
    project: Project,
    paths: Paths,
    headless: Option<(u16, u16)>,
    ipc: Option<String>,
    opening: Opening,
    handover: Option<(PathBuf, Vec<u64>)>,
    notes: Vec<String>,
) -> Result<()> {
    let (mut project, mut opening, mut notes, mut handover) = (project, opening, notes, handover);
    let binary = Binary::now();
    loop {
        let finished =
            run_once(project.clone(), paths.clone(), headless, ipc.clone(), opening.clone(), notes, handover.take());
        // A reopen resumes the session this one kept as it closed, doesn't open the settings again, and has nothing
        // to take over.
        opening.fresh = false;
        opening.setting = None;
        opening.pull = None;
        let Finished { exit, handover: passed, notes: carried } = finished.inspect_err(|_| {
            // A reopen may have left the last frame on screen: the error shows on the shell's screen.
            let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::terminal::LeaveAlternateScreen);
        })?;
        match exit {
            Exit::Quit => return Ok(()),
            Exit::Reopen { root, start } => {
                opening.start_now = start;
                notes = carried;
                if let Some(passed) = passed {
                    // The next lazyrunner (the new binary after an update, or this one again) takes the running
                    // apps over. Only comes back when it couldn't be started: the apps stopped, so they start again.
                    let error = binary.run_next(
                        &root,
                        start,
                        Some(passed),
                        &notes,
                        (headless, opening.lifetime),
                        ipc.as_deref(),
                    );
                    notes.push(format!("✗ Couldn't start the next lazyrunner ({error:#}) - the apps start again."));
                    opening.start_now = true;
                } else if binary.replaced() {
                    // Only comes back when the new binary couldn't be started: this one carries on.
                    let error =
                        binary.run_next(&root, start, None, &notes, (headless, opening.lifetime), ipc.as_deref());
                    notes.push(format!("✗ Couldn't open the new lazyrunner ({error:#}) - this one carries on."));
                }
                match reopen_project(&root, &paths, headless.is_none()) {
                    Ok(Some(next)) => project = next,
                    Ok(None) => notes.push(format!("{} isn't trusted - kept {}.", root.display(), project.name)),
                    Err(error) => {
                        notes.push(format!("✗ Couldn't reopen {}: {error:#} - kept {}.", root.display(), project.name))
                    }
                }
            }
        }
    }
}

/// This lazyrunner's binary as it started, to tell when an update replaced it (here, or by `lazyrunner update`).
struct Binary {
    path: Option<PathBuf>,
    modified: Option<std::time::SystemTime>,
}

impl Binary {
    fn now() -> Self {
        let path = lazyrunner_core::update::exe();
        let modified = path.as_deref().and_then(|path| std::fs::metadata(path).and_then(|meta| meta.modified()).ok());
        Self { path, modified }
    }

    fn replaced(&self) -> bool {
        let now = self.path.as_deref().and_then(|path| std::fs::metadata(path).and_then(|meta| meta.modified()).ok());
        lazyrunner_core::update::installed().is_some() || (now.is_some() && now != self.modified)
    }

    /// Opens `root` in the next lazyrunner - the new binary after an update, or this one taking the running apps
    /// over - in this terminal (on Unix in this very process; on Windows a process that inherits the handed-over
    /// apps' handles, and this one exits with it). Returns only when it couldn't be started.
    fn run_next(
        &self,
        root: &Path,
        start: bool,
        handover: Option<Passed>,
        notes: &[String],
        (headless, lifetime): (Option<(u16, u16)>, Lifetime),
        ipc: Option<&str>,
    ) -> anyhow::Error {
        let Some(path) = self.path.as_deref() else { return anyhow!("can't find lazyrunner's own path") };
        let mut command = std::process::Command::new(path);
        command.arg("run").arg("--root").arg(root);
        if start {
            command.arg("--start");
        }
        for note in notes {
            command.arg("--note").arg(note);
        }
        if let Some(passed) = &handover {
            command.arg("--handover").arg(&passed.file);
            let values: Vec<String> = passed.handles.iter().map(u64::to_string).collect();
            command.arg("--handover-handles").arg(values.join(","));
        }
        if let Some((width, height)) = headless {
            command.arg("--headless").arg(format!("{width}x{height}"));
        }
        if lifetime != Lifetime::Interactive {
            command.arg(headless::LIFETIME_FLAG).arg(lifetime.name());
        }
        if let Some(ipc) = ipc {
            command.arg("--ipc").arg(ipc);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            drop(handover);
            command.exec().into()
        }
        #[cfg(not(unix))]
        {
            match command.spawn() {
                Ok(mut next) => {
                    drop(handover); // it inherited its own copies of the apps' handles; these are this process's
                    match next.wait() {
                        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
                        Err(error) => error.into(),
                    }
                }
                Err(error) => {
                    if let Some(passed) = &handover {
                        let _ = std::fs::remove_file(&passed.file); // nobody will read it
                    }
                    error.into()
                }
            }
        }
    }
}

fn run_once(
    project: Project,
    paths: Paths,
    headless: Option<(u16, u16)>,
    ipc: Option<String>,
    opening: Opening,
    notes: Vec<String>,
    handover: Option<(PathBuf, Vec<u64>)>,
) -> Result<Finished> {
    let root = project.root.clone().unwrap_or_else(|| PathBuf::from("."));
    let exe = std::env::current_exe().context("can't find lazyrunner's own path")?;
    let guard = match Guard::start(&exe) {
        Ok(guard) => Some(Arc::new(guard)),
        Err(error) => {
            eprintln!(
                "lazyrunner: the guard didn't start ({error}) - if lazyrunner crashes, its apps may keep running"
            );
            None
        }
    };
    let options = ProjectOptions {
        ipc: ipc.into_iter().collect(),
        frame_dump: std::env::var_os("LAZYRUNNER_FRAME_DUMP").map(PathBuf::from),
        colors: ColorMode::detect(),
        headless: headless.is_some(),
        start_now: opening.start_now,
        fresh: opening.fresh,
        setting: opening.setting,
        notes,
        handover_handles: handover.as_ref().map(|(_, handles)| handles.clone()).unwrap_or_default(),
        handover: handover.map(|(file, _)| file),
        lifetime: opening.lifetime,
        pull: opening.pull,
    };
    let run = ProjectRun { project, root, paths, guard };
    let runtime = runtime()?;
    let result = match headless {
        Some((width, height)) => {
            let mut terminal = Terminal::new(TestBackend::new(width, height))?;
            lazyrunner_ui::panics::keep_off_screen();
            runtime.block_on(run_project(&mut terminal as &mut dyn Surface, run, options))
        }
        None => {
            // A lazyrunner that reopened left its last frame on the alternate screen: out of it first, so this one
            // gets a fresh one of the window's size (entering it while in it gives Windows' console a stale one).
            let _ = ratatui::crossterm::execute!(io::stdout(), ratatui::crossterm::terminal::LeaveAlternateScreen);
            let mut terminal = ratatui::try_init().context("this needs a terminal")?;
            lazyrunner_ui::panics::keep_off_screen(); // after ratatui's hook, which it keeps for this thread
            let result = runtime.block_on(run_project(&mut terminal as &mut dyn Surface, run, options));
            if result.as_ref().is_ok_and(|finished| matches!(finished.exit, Exit::Reopen { .. })) {
                // The next lazyrunner takes the screen over: the shell's screen doesn't flash in between.
                let _ = ratatui::crossterm::terminal::disable_raw_mode();
            } else {
                ratatui::restore();
            }
            result
        }
    };
    runtime.shutdown_timeout(std::time::Duration::from_millis(500));
    result
}

#[cfg(test)]
mod tests {
    use lazyrunner_core::profile::ProfileDirs;
    use lazyrunner_core::testing::{TempDir, headless_lazyrunner, other_lazyrunner, write};

    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let done = std::process::Command::new("git")
            .current_dir(dir)
            .args(["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"])
            .args(args)
            .output();
        assert!(done.is_ok_and(|done| done.status.success()), "git {args:?}");
    }

    fn repo(dir: &Path) {
        write(dir.join("README.md"), "sample\n");
        git(dir, &["init", "-q"]);
        git(dir, &["add", "."]);
        git(dir, &["-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "-m", "first"]);
    }

    #[test]
    fn a_start_goes_to_the_lazyrunner_of_its_checkout_and_beside_the_one_of_another_worktree() {
        let temp = TempDir::new("start-goes-to");
        let profiles = ProfileDirs { user: temp.join("profiles"), bundled: temp.join("bundled"), only: None };
        let paths = Paths { config_file: temp.join("config.json"), state_dir: temp.join("state"), profiles };
        let (main, fix, other) = (temp.join("shop"), temp.join("shop-fix"), temp.join("other"));
        repo(&main);
        repo(&other);
        git(&main, &["worktree", "add", "-q", "-b", "fix", &fix.display().to_string()]);
        let legacy = instances::legacy_channel(&paths.state_dir);
        assert_eq!(start_goes_to(&paths, &fix), Goes::Send(legacy), "none registered: an older one, if one is open");
        let open = other_lazyrunner(&paths.state_dir, (&main.display().to_string(), "shop", "1.155.0"), &[]);
        assert_eq!(start_goes_to(&paths, &main), Goes::Send(open.channel.clone()), "its own checkout: told to start");
        assert_eq!(start_goes_to(&paths, &fix), Goes::Open, "another worktree's: a new one opens beside it");
        assert_eq!(start_goes_to(&paths, &other), Goes::Send(open.channel), "another project, the only one: as before");
    }

    #[test]
    fn a_start_in_a_checkout_a_headless_lazyrunner_runs_takes_it_over() {
        let temp = TempDir::new("start-takes-over");
        let profiles = ProfileDirs { user: temp.join("profiles"), bundled: temp.join("bundled"), only: None };
        let paths = Paths { config_file: temp.join("config.json"), state_dir: temp.join("state"), profiles };
        let (main, fix) = (temp.join("shop"), temp.join("shop-fix"));
        repo(&main);
        git(&main, &["worktree", "add", "-q", "-b", "fix", &fix.display().to_string()]);
        let mine = other_lazyrunner(&paths.state_dir, (&main.display().to_string(), "shop", "1.156.0"), &[]);
        let agents = headless_lazyrunner(&paths.state_dir, &fix.display().to_string(), std::process::id());
        assert_eq!(start_goes_to(&paths, &fix), Goes::TakeOver(agents), "the agent's: taken over");
        assert_eq!(start_goes_to(&paths, &main), Goes::Send(mine.channel), "an interactive one: told to start");
    }
}
