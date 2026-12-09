//! lazyrunner, the Rust version: `lazyrunner [start]` runs the project here, `stop` / `restart` tell an open one,
//! `do` runs one of its actions, `release` ends an agent's headless one, `update` / `version` keep it current, and
//! `profile check|init` look after project profiles.

mod do_cli;
mod hook_cli;
mod mcp;
mod profile_cli;
mod start;
mod update_cli;

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use lazyrunner_core::ipc;
use lazyrunner_core::run::instances::Lifetime;

#[derive(Parser)]
#[command(name = "lazyrunner", version, about = "Runs your project's apps side by side in one terminal")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// Start afresh: don't resume the session lazyrunner kept when it last closed.
    #[arg(long, global = true)]
    fresh: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Open lazyrunner on the project here and start everything (plain `lazyrunner` starts unless auto-start is off).
    Start,
    /// Stop everything in the open lazyrunner.
    Stop,
    /// Restart everything in the open lazyrunner (rebuilding what changed).
    Restart,
    /// End the headless lazyrunner an agent got for a folder: it stops its apps and quits. Exits 0 when done, 1
    /// refused (a lazyrunner in a terminal is closed there), 3 when none is open for the folder.
    Release {
        /// The folder (default: this one).
        dir: Option<PathBuf>,
    },
    /// Install a newer lazyrunner if there is one (also when auto-update is off).
    Update,
    /// This lazyrunner's version, where its updates come from, and what's new in it.
    Version,
    /// What changed after a version (the updated binary prints it for the one that installed it).
    #[command(name = "__changelog", hide = true)]
    Changelog {
        #[arg(long)]
        after: String,
    },
    /// Run the project in a folder without asking (the tests use it; the profile must be trusted already).
    #[command(hide = true)]
    Run {
        #[arg(long)]
        root: PathBuf,
        /// Draw into memory at this size (e.g. 160x45) instead of the terminal.
        #[arg(long, value_name = "WIDTHxHEIGHT")]
        headless: Option<String>,
        #[arg(long)]
        ipc: Option<String>,
        /// Start everything right away.
        #[arg(long)]
        start: bool,
        /// Take over the running apps another lazyrunner handed over (the file it wrote).
        #[arg(long)]
        handover: Option<PathBuf>,
        /// The handle values it passed on (closed if the file can't be read).
        #[arg(long, value_delimiter = ',')]
        handover_handles: Vec<u64>,
        /// Something the lazyrunner that opened this one had to say: shown first in the log.
        #[arg(long = "note")]
        notes: Vec<String>,
        /// Started headless for an agent (#36): detached, or ending with the agent's session.
        #[arg(long, value_parser = parse_lifetime)]
        lifetime: Option<Lifetime>,
        /// Take over the headless lazyrunner listening on this control channel, its apps running (#36).
        #[arg(long, value_name = "CHANNEL")]
        take_over: Option<String>,
    },
    /// Kills what lazyrunner started when lazyrunner itself dies (Linux, macOS).
    #[command(name = "__guard", hide = true)]
    Guard,
    /// Check a project profile, or propose one for a checkout (projects/README.md describes profiles).
    Profile {
        /// check: its fields, the schema, and the checkout it is for. init: a .lazyrunner.json for a checkout.
        action: Option<String>,
        /// check: the profile file (default: the one that applies here). init: the checkout (default: this repo).
        path: Option<PathBuf>,
        /// check: print the result as JSON.
        #[arg(long)]
        json: bool,
        /// init: write .lazyrunner.json instead of printing it.
        #[arg(long)]
        save: bool,
    },
    /// Open the settings editor (, then Tab) on a field: a setting's key (frameRate) or a profile field's path, as
    /// profile check names it (apps[0].launchProfile). In the open lazyrunner if there is one, else lazyrunner opens.
    Settings {
        /// The field; without it, the editor's first page.
        field: Option<String>,
    },
    /// Your hooks ("hooks" in the settings): test runs the ones that wait for an event, as if it happened.
    Hook {
        /// test
        action: String,
        /// app.up, app.crashed, build.passed, build.failed, tests.green, tests.red, migrations.applied or
        /// update.installed.
        event: String,
        /// The app's key, for an app.* or build.* event.
        #[arg(long)]
        app: Option<String>,
    },
    /// Run one of the open lazyrunner's actions (run, a palette key or id); without one, list them. Exits 0 when done,
    /// 1 refused, 3 when no lazyrunner is open, 4 when it needs confirming first.
    Do {
        /// The action: its key or id, as the list names it.
        action: Option<String>,
        /// The app it acts on, for one that acts on the focused app.
        #[arg(long)]
        app: Option<String>,
        /// The token a refusal that needs confirming gave.
        #[arg(long, value_name = "TOKEN")]
        confirm: Option<String>,
        /// Print lazyrunner's answer as JSON.
        #[arg(long)]
        json: bool,
        /// Another lazyrunner's control channel (the tests use it).
        #[arg(long, hide = true)]
        ipc: Option<String>,
    },
    /// Sends a control request to a running lazyrunner and prints the answer (the tests use it).
    #[command(hide = true)]
    Ctl { name: String, request: String },
    /// An MCP server on stdin and stdout for an agent such as Claude Code: it reads and drives the open lazyrunner
    /// (claude mcp add --scope user lazyrunner -- lazyrunner mcp).
    Mcp {
        /// Another lazyrunner's control channel (the tests use it).
        #[arg(long, hide = true)]
        ipc: Option<String>,
    },
}

fn main() {
    // The binary as it starts: an update replaces the file at this path, and reopening runs that one.
    let _ = lazyrunner_core::update::exe();
    if let Err(error) = run_cli() {
        eprintln!("{error:#}");
        std::process::exit(1);
    }
}

fn run_cli() -> Result<()> {
    let cli = Cli::parse_from(profile_cli::powershell_flags(std::env::args_os()));
    match cli.command {
        Some(Command::Profile { action, path, json, save }) => {
            std::process::exit(profile_cli::run(action.as_deref(), path.as_deref(), json, save))
        }
        Some(Command::Ctl { name, request }) => {
            let body = serde_json::from_str(&request).context("the request must be JSON")?;
            let answer = runtime()?.block_on(ipc::request(&name, &body)).context("no lazyrunner answered")?;
            println!("{answer}");
            Ok(())
        }
        Some(Command::Mcp { ipc }) => mcp::run(ipc),
        Some(Command::Do { action, app, confirm, json, ipc }) => {
            do_cli::run(&do_cli::Asked { action, app, confirm, json, ipc })
        }
        Some(Command::Hook { action, event, app }) => hook_cli::run(&action, &event, app.as_deref()),
        Some(Command::Start) => start::start(true, cli.fresh),
        Some(Command::Settings { field }) => start::settings(field, cli.fresh),
        None => start::start(false, cli.fresh),
        Some(Command::Update) => update_cli::update(),
        Some(Command::Version) => update_cli::version(),
        Some(Command::Changelog { after }) => update_cli::changelog_after(&after),
        Some(Command::Stop) => start::send("stop"),
        Some(Command::Restart) => start::send("restart"),
        Some(Command::Release { dir }) => start::release(dir),
        Some(Command::Run { root, headless, ipc, start, handover, handover_handles, notes, lifetime, take_over }) => {
            let size = headless.as_deref().map(parse_size).transpose()?;
            let lifetime = lifetime.unwrap_or_default();
            let opening =
                start::Opening { start_now: start, fresh: cli.fresh, setting: None, lifetime, pull: take_over };
            start::run_root(&root, size, ipc, opening, handover.map(|file| (file, handover_handles)), notes)
        }
        Some(Command::Guard) => {
            lazyrunner_core::run::child::run_guard();
            Ok(())
        }
    }
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread().enable_all().build()?)
}

fn parse_size(size: &str) -> Result<(u16, u16)> {
    let parse = || -> Option<(u16, u16)> {
        let (width, height) = size.split_once(['x', 'X'])?;
        Some((width.parse().ok()?, height.parse().ok()?))
    };
    match parse() {
        Some((width, height)) if width > 0 && height > 0 => Ok((width, height)),
        _ => bail!("--headless wants WIDTHxHEIGHT, like 160x45 (got '{size}')"),
    }
}

fn parse_lifetime(word: &str) -> Result<Lifetime, String> {
    Lifetime::named(word).ok_or_else(|| format!("--lifetime wants interactive, detached or session (got '{word}')"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_as_width_by_height() {
        assert_eq!(parse_size("160x45").unwrap(), (160, 45));
        assert!(parse_size("160").is_err());
        assert!(parse_size("0x10").is_err());
    }

    #[test]
    fn the_command_line_is_consistent() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
