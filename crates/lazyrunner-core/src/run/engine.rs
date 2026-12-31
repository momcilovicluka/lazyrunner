//! What runs the containers of the compose apps: `docker` on PATH as it always was, else Podman, else a Docker inside
//! a WSL distro, run through `wsl`. Each is asked the same way, its own words around the same compose arguments; the
//! startup checklist says which one was found, whether it runs and what WSL may take of the memory. Nothing is
//! installed or started by lazyrunner: it says how.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use super::child::Spec;
use super::tools::{find_on_path, own_console};
use crate::profile::{COMPOSE_UP, Compose, DOCKER};

const PODMAN: &str = "podman";
const WSL: &str = "wsl";
const REG: &str = "reg";
/// How long an engine's answer may take, and WSL's first one: it may have to start the distro.
const TIMEOUT: Duration = Duration::from_secs(10);
const WSL_TIMEOUT: Duration = Duration::from_secs(45);
/// Podman says on every call which program its compose is: not with this.
const PODMAN_NOTICE: (&str, &str) = ("PODMAN_COMPOSE_WARNING_LOGS", "false");
/// The compose of Podman's that can't say how the services are doing.
const PODMAN_COMPOSE: &str = "podman-compose";
/// The variable that says which of the others WSL passes on to Linux, what separates their names, and the mark of one
/// that only goes from Windows to Linux.
const WSLENV: &str = "WSLENV";
const WSLENV_SEPARATOR: char = ':';
const TO_LINUX: &str = "/u";
/// Where Windows keeps the WSL distros, which one is the default, and their names.
const DISTROS_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss";
const DEFAULT_DISTRO: &str = "DefaultDistribution";
const DISTRO_NAME: &str = "DistributionName";
/// Distros that are another program's own: a container engine's machinery, not one to run `docker` in.
const OTHERS_DISTROS: [&str; 3] = [DOCKER_DESKTOP, "podman-", "rancher-desktop"];
const DOCKER_DESKTOP: &str = "docker-desktop";
/// The engine's own version; Podman has no server but where it runs in a machine.
const SERVER_VERSION: &str = "{{.Server.Version}}";
const CLIENT_VERSION: &str = "{{.Client.Version}}";
const COMPOSE_VERSION: [&str; 2] = ["compose", "version"];
const PATH: &str = "PATH";
/// Has `wsl` say what's wrong in UTF-8, not UTF-16.
const WSL_UTF8: (&str, &str) = ("WSL_UTF8", "1");
/// Where Linux sees Windows' drives.
const DRIVES: &str = "/mnt/";
const DENIED: &str = "permission denied";
/// WSL's settings in the user's folder, and the one that caps its memory.
const WSL_CONFIG: &str = ".wslconfig";
const WSL_SECTION: &str = "[wsl2]";
const WSL_MEMORY: &str = "memory";

/// The free ways to get an engine, when there's none.
pub const HOW_TO_GET: &str = if cfg!(windows) {
    "a free one: wsl --install Ubuntu, then in it sudo apt install docker.io docker-compose-v2 (README, Compose apps)"
} else {
    "install Docker Engine or Podman"
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Engine {
    /// `docker` on PATH: Docker Desktop's, or a client of an engine elsewhere.
    Docker,
    Podman,
    /// The `docker` inside this WSL distro.
    Wsl(String),
}

impl Engine {
    /// The one on PATH, if any: known at once.
    pub fn on_path() -> Option<Self> {
        Self::among(|program| find_on_path(program).is_some())
    }

    fn among(has: impl Fn(&str) -> bool) -> Option<Self> {
        [(DOCKER, Self::Docker), (PODMAN, Self::Podman)]
            .into_iter()
            .find(|(name, _)| has(name))
            .map(|(_, engine)| engine)
    }

    /// The engine to use, or that there's none. One that isn't on PATH is looked for in the WSL distros, which starts
    /// them: not on the screen's thread.
    pub fn find() -> Result<Self, String> {
        let in_wsl = || {
            let asks = |distro: &String| {
                let args = ["-d", distro, "--exec", "sh", "-c", "command -v docker"].map(OsString::from).to_vec();
                let spec = Spec { program: find_on_path(WSL)?, args, dir: PathBuf::from("."), env: Vec::new() };
                output(command(&spec), WSL_TIMEOUT).ok().filter(|output| output.status.success())
            };
            distros().into_iter().find(|distro| asks(distro).is_some()).map(Self::Wsl)
        };
        Self::on_path().or_else(in_wsl).ok_or_else(|| format!("no container engine found - {HOW_TO_GET}"))
    }

    /// Whether there may be one, without starting anything: on PATH, or a WSL distro it could be in.
    pub fn may_be_found() -> bool {
        Self::on_path().is_some() || !distros().is_empty()
    }

    /// The program's name in what's said of it.
    pub fn name(&self) -> &'static str {
        if *self == Self::Podman { PODMAN } else { DOCKER }
    }

    /// Compose's `verb` with `options` for the app's services.
    pub fn compose_args(&self, compose: &Compose, verb: &str, options: &[&str]) -> Vec<String> {
        match (self, &compose.file) {
            (Self::Wsl(_), Some(file)) => {
                Compose { file: Some(linux_path(file)), ..compose.clone() }.args(verb, options)
            }
            _ => compose.args(verb, options),
        }
    }

    /// What runs the engine with `args` in `dir`; `env` isn't passed on to Linux yet ([`Self::shared`]).
    fn spec(&self, dir: &Path, env: Vec<(OsString, OsString)>, args: &[String]) -> Result<Spec, String> {
        let program = if matches!(self, Self::Wsl(_)) { WSL } else { self.name() };
        let found = find_on_path(program).ok_or_else(|| format!("{program} was not found on PATH"))?;
        Ok(self.spec_of(found, dir, env, args))
    }

    fn spec_of(&self, program: PathBuf, dir: &Path, mut env: Vec<(OsString, OsString)>, args: &[String]) -> Spec {
        // WSL starts in the folder it's called from.
        let before: Vec<&str> = match self {
            Self::Wsl(distro) => vec!["-d", distro, "--exec", DOCKER],
            _ => Vec::new(),
        };
        if *self == Self::Podman {
            env.insert(0, (PODMAN_NOTICE.0.into(), PODMAN_NOTICE.1.into()));
        }
        let args = before.into_iter().map(OsString::from).chain(args.iter().map(OsString::from)).collect();
        Spec { program, args, dir: dir.to_path_buf(), env }
    }

    /// An app's `docker compose up` in `dir` with its variables, and the command line as its column says it.
    pub fn up(&self, dir: &Path, env: &[(String, String)], compose: &Compose) -> Result<(Spec, String), String> {
        let env = env.iter().map(|(name, value)| (name.into(), value.into())).collect();
        let args = self.compose_args(compose, COMPOSE_UP, &[]);
        let label = match self {
            Self::Wsl(distro) => format!("{WSL} -d {distro} --exec {DOCKER} {}", args.join(" ")),
            _ => format!("{} {}", self.name(), args.join(" ")),
        };
        Ok((self.spec(dir, env, &args)?, label))
    }

    /// `spec` with its variables passed on to Linux too, when that's where the engine is: WSL only passes those named
    /// in `WSLENV`.
    pub fn shared(&self, mut spec: Spec) -> Spec {
        if !matches!(self, Self::Wsl(_)) {
            return spec;
        }
        let own =
            spec.env.iter().rev().find(|(name, _)| name.eq_ignore_ascii_case(WSLENV)).map(|(_, value)| value.clone());
        let own = own.or_else(|| std::env::var_os(WSLENV)).unwrap_or_default().to_string_lossy().into_owned();
        spec.env.retain(|(name, _)| !name.eq_ignore_ascii_case(WSLENV));
        let mut names: Vec<String> =
            own.split(WSLENV_SEPARATOR).filter(|name| !name.is_empty()).map(str::to_string).collect();
        for (name, _) in &spec.env {
            let name = name.to_string_lossy();
            // Windows' PATH would hide Linux's own programs.
            if !name.eq_ignore_ascii_case(PATH) && !names.iter().any(|known| known.split('/').next() == Some(&*name)) {
                names.push(format!("{name}{TO_LINUX}"));
            }
        }
        if !names.is_empty() {
            spec.env.push((WSLENV.into(), names.join(&WSLENV_SEPARATOR.to_string()).into()));
        }
        spec.env.push((WSL_UTF8.0.into(), WSL_UTF8.1.into()));
        spec
    }

    /// The engine with `args` in `dir`, ready to start: `env` on top of lazyrunner's own.
    pub fn command(&self, dir: &Path, env: &[(String, String)], args: &[String]) -> Result<Command, String> {
        let env = env.iter().map(|(name, value)| (name.into(), value.into())).collect();
        Ok(command(&self.shared(self.spec(dir, env, args)?)))
    }

    /// What `command` of this engine printed, once it's done well.
    pub fn answer(&self, command: Command) -> Result<String, String> {
        answer(command, if matches!(self, Self::Wsl(_)) { WSL_TIMEOUT } else { TIMEOUT })
    }

    fn ask(&self, args: &[&str]) -> Result<String, String> {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        let said = self.answer(self.command(Path::new("."), &[], &args)?)?.trim().to_string();
        if said.is_empty() { Err("it said nothing".into()) } else { Ok(said) }
    }

    /// The engine's version as the checklist says it, or what keeps it from running the compose apps and what to do.
    pub fn state(&self) -> Result<String, String> {
        let version = if *self == Self::Podman && !cfg!(windows) { CLIENT_VERSION } else { SERVER_VERSION };
        let version = self.ask(&["version", "--format", version]).map_err(|error| self.not_running(&error))?;
        if *self == Self::Docker {
            let in_wsl = registered().iter().any(|distro| distro == DOCKER_DESKTOP);
            return Ok(if in_wsl {
                format!("engine {version} · {}", wsl_memory())
            } else {
                format!("engine {version}")
            });
        }
        let compose = self.ask(&COMPOSE_VERSION).map_err(|error| self.no_compose(&error))?;
        if compose.contains(PODMAN_COMPOSE) {
            return Err(self.no_compose("podman-compose can't say how the services are doing"));
        }
        let compose = compose.split_whitespace().last().unwrap_or_default().trim_start_matches('v');
        Ok(match self {
            Self::Wsl(distro) => format!("engine {version} in WSL ({distro}) · compose {compose} · {}", wsl_memory()),
            _ if cfg!(windows) => format!("{PODMAN} {version} · compose {compose} · {}", wsl_memory()),
            _ => format!("{PODMAN} {version} · compose {compose}"),
        })
    }

    fn not_running(&self, error: &str) -> String {
        match self {
            Self::Docker => {
                let start = if cfg!(windows) { "start Docker Desktop" } else { "start the Docker daemon" };
                format!("Docker isn't running - {start} ({error})")
            }
            Self::Podman => format!("Podman isn't running - podman machine start ({error})"),
            Self::Wsl(distro) if error.to_lowercase().contains(DENIED) => format!(
                "Docker in WSL ({distro}) isn't yours to use yet - in it: sudo usermod -aG docker $USER, then wsl --shutdown ({error})"
            ),
            Self::Wsl(distro) => {
                format!(
                    "Docker in WSL ({distro}) isn't running - wsl -d {distro} -u root service docker start ({error})"
                )
            }
        }
    }

    fn no_compose(&self, error: &str) -> String {
        match self {
            Self::Podman => {
                format!("Podman has no Docker Compose to run - winget install Docker.DockerCompose ({error})")
            }
            _ => format!("Docker in WSL has no Compose - in it: sudo apt install docker-compose-v2 ({error})"),
        }
    }
}

/// A path from the profile as Linux in WSL has it: one from the app's folder only needs its slashes.
fn linux_path(path: &str) -> String {
    let path = path.replace('\\', "/");
    match path.split_once(':') {
        Some((drive, rest)) if drive.len() == 1 => format!("{DRIVES}{}{rest}", drive.to_lowercase()),
        _ => path,
    }
}

/// `spec` as a process with a hidden console of its own: it goes on when lazyrunner's window closes.
fn command(spec: &Spec) -> Command {
    let mut command = Command::new(&spec.program);
    command.args(&spec.args).current_dir(&spec.dir).envs(spec.env.iter().map(|(name, value)| (name, value)));
    own_console(command.stdin(Stdio::null()));
    command
}

/// Runs `command` and waits for it, `wait` at most.
pub(super) fn output(mut command: Command, wait: Duration) -> Result<Output, String> {
    let child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|error| error.to_string())?;
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(child.wait_with_output());
    });
    match receiver.recv_timeout(wait) {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => Err(format!("no answer in {}s", wait.as_secs())),
    }
}

/// What `command` printed, once it's done well.
fn answer(command: Command, wait: Duration) -> Result<String, String> {
    let output = output(command, wait)?;
    if !output.status.success() {
        return Err(failure(&output));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The first line the engine wrote to stderr, or its exit code.
fn failure(output: &Output) -> String {
    let error = String::from_utf8_lossy(&output.stderr);
    error.lines().map(str::trim).find(|line| !line.is_empty()).map_or_else(
        || format!("exit code {}", output.status.code().map_or("-".into(), |code| code.to_string())),
        str::to_string,
    )
}

/// The WSL distros Docker could be in, the default one first.
fn distros() -> Vec<String> {
    let others = |name: &String| OTHERS_DISTROS.iter().any(|other| name.to_lowercase().starts_with(other));
    registered().into_iter().filter(|name| !others(name)).collect()
}

/// All of WSL's distros, as the registry has them: asking `wsl` could start it, or its installer where there's none.
fn registered() -> Vec<String> {
    let Some(program) = find_on_path(REG).filter(|_| cfg!(windows)) else { return Vec::new() };
    let mut query = Command::new(program);
    query.args(["query", DISTROS_KEY, "/s"]).stdin(Stdio::null());
    own_console(&mut query);
    answer(query, TIMEOUT).map(|listed| parse_distros(&listed)).unwrap_or_default()
}

/// The distros in what `reg query` lists - a key per distro, its values indented under it (`name    type    value`) -
/// the default one first.
fn parse_distros(listed: &str) -> Vec<String> {
    let value = |line: &str, name: &str| {
        let (_, rest) = line.trim().strip_prefix(name)?.split_once("REG_SZ")?;
        Some(rest.trim().to_string())
    };
    let default = listed.lines().find_map(|line| value(line, DEFAULT_DISTRO)).unwrap_or_default();
    let (mut key, mut found) = ("", Vec::new());
    for line in listed.lines() {
        if !line.starts_with(char::is_whitespace) {
            key = line.trim();
        }
        let Some(name) = value(line, DISTRO_NAME) else { continue };
        found.push((default.is_empty() || !key.ends_with(&default), name));
    }
    found.sort_by_key(|(after, _)| *after);
    found.into_iter().map(|(_, name)| name).collect()
}

/// What WSL may take of this computer's memory.
fn wsl_memory() -> String {
    let text = std::env::home_dir().and_then(|home| std::fs::read_to_string(home.join(WSL_CONFIG)).ok());
    text.as_deref().and_then(memory_cap).map_or_else(
        || format!("WSL may take half the memory ({WSL_MEMORY}=4GB under {WSL_SECTION} in ~\\{WSL_CONFIG} caps it)"),
        |cap| format!("WSL may take {cap}"),
    )
}

/// The memory a `.wslconfig` lets WSL have, when it says.
fn memory_cap(config: &str) -> Option<String> {
    let mut lines = config.lines().map(str::trim).skip_while(|line| !line.eq_ignore_ascii_case(WSL_SECTION)).skip(1);
    lines.by_ref().take_while(|line| !line.starts_with('[')).find_map(|line| {
        let (name, value) = line.split_once('=')?;
        let value = value.split('#').next().unwrap_or_default().trim();
        (name.trim().eq_ignore_ascii_case(WSL_MEMORY) && !value.is_empty()).then(|| value.to_string())
    })
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
