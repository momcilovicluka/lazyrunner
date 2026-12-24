//! Starting a headless lazyrunner for an agent (#36): `lazyrunner run --root <dir> --headless <size> --lifetime
//! <lifetime>`, with no terminal, nothing inherited and nothing to wait for. Out of the caller's Windows job where
//! that job allows it (`detached`: it lives on its own); else a plain start that ends with the caller's session
//! (`session`).

use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use crate::run::instances::Lifetime;

/// The size a headless lazyrunner draws its screen at (in memory, for `get_screen`).
pub const SIZE: &str = "160x45";
/// The command line's flag for its lifetime.
pub const LIFETIME_FLAG: &str = "--lifetime";
/// The control request that asks an open interactive lazyrunner to start one, for a checkout.
pub const SPAWN_REQUEST: &str = "spawn_headless";
/// The control request that asks a headless lazyrunner to stop its apps and quit (`lazyrunner release`).
pub const RELEASE_REQUEST: &str = "release";

#[cfg(windows)]
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
/// A hidden console of its own, which what it starts shares. Without any (`DETACHED_PROCESS`) Windows opens a new
/// terminal window for each git it runs, over whatever the user is typing in.
#[cfg(windows)]
const AWAY: u32 = super::tools::CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP;

/// The command that runs `root` headless as `lifetime`, from the lazyrunner binary `exe`.
pub fn command(exe: &Path, root: &Path, lifetime: Lifetime) -> Command {
    let mut command = Command::new(exe);
    command
        .arg("run")
        .arg("--root")
        .arg(root)
        .args(["--headless", SIZE, LIFETIME_FLAG, lifetime.name()])
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// Starts `root` headless, detached, and out of the caller's job when it may leave it; the lifetime it got, and its
/// process (dropping it leaves it running).
pub fn spawn(exe: &Path, root: &Path) -> io::Result<(Lifetime, Child)> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let away = command(exe, root, Lifetime::Detached).creation_flags(AWAY | CREATE_BREAKAWAY_FROM_JOB).spawn();
        if let Ok(child) = away {
            return Ok((Lifetime::Detached, child));
        }
        command(exe, root, Lifetime::Session).creation_flags(AWAY).spawn().map(|child| (Lifetime::Session, child))
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command(exe, root, Lifetime::Detached).process_group(0).spawn().map(|child| (Lifetime::Detached, child))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_runs_the_checkout_headless_with_its_lifetime_and_nothing_inherited() {
        let command = command(Path::new("lazyrunner"), Path::new("C:/work/shop-fix"), Lifetime::Session);
        let args: Vec<String> = command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
        assert_eq!(args, ["run", "--root", "C:/work/shop-fix", "--headless", SIZE, LIFETIME_FLAG, "session"]);
        assert_eq!(command.get_current_dir(), Some(Path::new("C:/work/shop-fix")));
    }

    #[cfg(windows)]
    #[test]
    fn what_a_headless_one_starts_has_a_console_to_share_so_no_window_opens_for_it() {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        // `CON` can only be written to by a program with a console.
        let has_console = |flags: u32| {
            let mut asked = Command::new("cmd");
            asked.args(["/d", "/c", "echo x>CON"]).creation_flags(flags);
            asked.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().success()
        };
        assert!(!has_console(DETACHED_PROCESS), "the test can tell");
        assert!(has_console(AWAY));
    }
}
