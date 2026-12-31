//! The built-in dev services (`"services": ["seq", "azurite"]`): what the apps lean on - a log server, a storage
//! emulator, a database - in containers lazyrunner knows how to run. They are one compose app after the profile's own,
//! with a compose file written in the checkout's state folder; without `"services"` there's no app and no file.
//! Each publishes its ports on this computer only, and keeps its data in a volume of the project's own.

use std::fmt::Write as _;
use std::io;
use std::path::Path;

use serde_json::Value;

use super::{App, AppKind, Command, Compose, Ready};
use crate::json::text;

/// The profile's field, and the key and name of the app its services are.
pub const FIELD: &str = "services";
pub const KEY: &str = "devservices";
pub const NAME: &str = "Dev services";
/// The entry for a Seq installed on this computer, instead of one in a container; the key and name of its own app.
pub const INSTALLED: &str = "seq:installed";
pub const INSTALLED_KEY: &str = "seq";
pub const INSTALLED_NAME: &str = "Seq";
const INSTALLED_RUN: [&str; 3] = ["seq", "service", "start"];
/// The compose file, and its folder in the checkout's state folder.
pub const FILE: &str = "compose.yaml";
/// The file as it was before the list last changed.
pub const REPLACED: &str = "compose.replaced.yaml";
pub const FOLDER: &str = "services";
/// The variable that names a compose project: it wins over the file's own name, and over one of the repo's `.env`.
const PROJECT_NAME: &str = "COMPOSE_PROJECT_NAME";
const NAME_PREFIX: &str = "lazyrunner-";
const LOCALHOST: &str = "127.0.0.1";
/// What separates a service's name from the port it's asked for on.
const PORT_SEPARATOR: char = ':';

/// A port a service listens on in its container, the one it has on this computer, and what it's for.
#[derive(Debug, PartialEq, Eq)]
struct Port {
    host: u16,
    container: u16,
    what: &'static str,
}

const fn port(host: u16, container: u16, what: &'static str) -> Port {
    Port { host, container, what }
}

/// How one service runs. `ports`: the one the apps connect to first. `check` is asked in the container whether it
/// answers: only where the image is known to have what asks.
#[derive(Debug, PartialEq, Eq)]
pub struct Recipe {
    pub name: &'static str,
    pub image: &'static str,
    ports: &'static [Port],
    env: &'static [(&'static str, &'static str)],
    command: &'static [&'static str],
    data: Option<&'static str>,
    memory: Option<&'static str>,
    check: Option<&'static str>,
    pub licence: &'static str,
    /// Its image only runs once its terms are accepted, which naming it does.
    pub accepts_terms: bool,
}

/// Seq has no password: it's only on this computer, and lazyrunner makes none up. SQL Server's memory isn't capped.
/// SQL Server isn't on 1433, where one that's installed is.
pub const RECIPES: [Recipe; 6] = [
    Recipe {
        name: "seq",
        image: "datalust/seq:2026",
        ports: &[port(5341, 5341, "events"), port(5380, 80, "UI")],
        env: &[("ACCEPT_EULA", "Y"), ("SEQ_FIRSTRUN_NOAUTHENTICATION", "True")],
        command: &[],
        data: Some("/data"),
        memory: Some("2g"),
        check: None,
        licence: "Seq's EULA (https://datalust.co/doc/eula-current.pdf); free for one person, a team needs a licence",
        accepts_terms: true,
    },
    Recipe {
        name: "azurite",
        image: "mcr.microsoft.com/azure-storage/azurite:3.38.0",
        ports: &[port(10000, 10000, "blobs"), port(10001, 10001, "queues"), port(10002, 10002, "tables")],
        env: &[],
        command: &[
            "azurite",
            "-l",
            "/data",
            "--blobHost",
            "0.0.0.0",
            "--queueHost",
            "0.0.0.0",
            "--tableHost",
            "0.0.0.0",
            "--skipApiVersionCheck",
        ],
        data: Some("/data"),
        memory: None,
        check: Some("nc -z 127.0.0.1 10000"),
        licence: "MIT",
        accepts_terms: false,
    },
    Recipe {
        name: "aspire",
        image: "mcr.microsoft.com/aspire/dashboard:17",
        ports: &[port(4317, 18889, "OTLP/gRPC"), port(4318, 18890, "OTLP/HTTP"), port(18888, 18888, "UI")],
        env: &[],
        command: &[],
        data: None,
        memory: None,
        check: None,
        licence: "MIT",
        accepts_terms: false,
    },
    Recipe {
        name: "sqlserver",
        image: "mcr.microsoft.com/mssql/server:2022-latest",
        ports: &[port(14330, 1433, "SQL")],
        env: &[
            ("ACCEPT_EULA", "Y"),
            ("MSSQL_PID", "Developer"),
            ("MSSQL_SA_PASSWORD", "${MSSQL_SA_PASSWORD:-Lazyrunner-dev-1}"),
        ],
        command: &[],
        data: Some("/var/opt/mssql"),
        memory: None,
        check: Some(r#"/opt/mssql-tools18/bin/sqlcmd -C -b -S localhost -U sa -P "$$MSSQL_SA_PASSWORD" -Q "SELECT 1""#),
        licence: "SQL Server's EULA (https://aka.ms/mcr/osslegalnotice); Developer edition, never for production",
        accepts_terms: true,
    },
    Recipe {
        name: "redis",
        image: "redis:8-alpine",
        ports: &[port(6379, 6379, "Redis")],
        env: &[],
        command: &[],
        data: Some("/data"),
        memory: None,
        check: Some("redis-cli ping | grep PONG"),
        licence: "RSALv2, SSPLv1 or AGPLv3, as you choose",
        accepts_terms: false,
    },
    Recipe {
        name: "postgres",
        image: "postgres:18-alpine",
        ports: &[port(5432, 5432, "SQL")],
        env: &[("POSTGRES_PASSWORD", "${POSTGRES_PASSWORD:-postgres}")],
        command: &[],
        data: Some("/var/lib/postgresql"),
        memory: None,
        check: Some("pg_isready -h 127.0.0.1 -U postgres"),
        licence: "PostgreSQL License",
        accepts_terms: false,
    },
];

/// A service the profile lists: how it runs, and the ports it has on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Service {
    pub recipe: &'static Recipe,
    ports: Vec<u16>,
}

impl Service {
    /// `redis`, or `redis:6380`: the port the apps connect to it on, its others moved by as much.
    fn parse(entry: &str) -> Result<Self, String> {
        let (name, wanted) = match entry.split_once(PORT_SEPARATOR) {
            Some((name, wanted)) => (name, Some(wanted)),
            None => (entry, None),
        };
        let Some(recipe) = RECIPES.iter().find(|recipe| recipe.name == name) else {
            let names: Vec<String> = RECIPES.iter().map(|recipe| recipe.name.to_string()).collect();
            return Err(format!("'{name}' isn't a service lazyrunner has: {}", super::check::one_of(&names)));
        };
        let first = i32::from(recipe.ports[0].host);
        let moved = match wanted.map(str::parse::<u16>) {
            None => 0,
            Some(Ok(wanted)) if wanted > 0 => i32::from(wanted) - first,
            Some(_) => return Err(format!("'{entry}' must end in a port number, e.g. {name}:{}", first + 1)),
        };
        let shifted = |port: &Port| u16::try_from(i32::from(port.host) + moved).ok().filter(|port| *port > 0);
        let ports: Option<Vec<u16>> = recipe.ports.iter().map(shifted).collect();
        let ports = ports.ok_or_else(|| {
            format!("'{entry}' leaves no room for its other ports, which move by as much: choose another port")
        })?;
        Ok(Self { recipe, ports })
    }

    pub fn ports(&self) -> &[u16] {
        &self.ports
    }

    /// Its ports and what each is for: `:5341 events · :5380 UI`.
    pub fn said_ports(&self) -> String {
        let each = self.ports.iter().zip(self.recipe.ports);
        each.map(|(port, of)| format!(":{port} {}", of.what)).collect::<Vec<_>>().join(" · ")
    }
}

/// The services a checked profile lists.
pub fn listed(services: &Value) -> Vec<Service> {
    let entries = services.as_array().into_iter().flatten();
    entries.filter_map(|entry| Service::parse(&text(entry)).ok()).collect()
}

/// The keys of the apps the listed services are.
pub(super) fn keys(services: &Value) -> Vec<&'static str> {
    let entries: Vec<String> = services.as_array().into_iter().flatten().map(text).collect();
    let installed = entries.iter().any(|entry| entry == INSTALLED).then_some(INSTALLED_KEY);
    let contained = entries.iter().any(|entry| entry != INSTALLED).then_some(KEY);
    contained.into_iter().chain(installed).collect()
}

/// `services`: names of [`RECIPES`] or [`INSTALLED`], each once, no two on one port.
pub(super) fn check(services: &Value, problems: &mut Vec<String>) {
    if services.is_null() {
        return;
    }
    if !super::check::texts(services) {
        problems.push(format!("{FIELD} must be a list of services, e.g. [\"seq\", \"redis:6380\"]"));
        return;
    }
    let mut known: Vec<Service> = Vec::new();
    let mut installed = false;
    for (index, entry) in services.as_array().into_iter().flatten().enumerate() {
        let entry = text(entry);
        if entry == INSTALLED {
            if installed || known.iter().any(|other| other.recipe.name == INSTALLED_KEY) {
                problems.push(format!("{FIELD}[{index}] '{INSTALLED_KEY}' is listed twice"));
            }
            installed = true;
            continue;
        }
        let service = match Service::parse(&entry) {
            Ok(service) => service,
            Err(why) => {
                problems.push(format!("{FIELD}[{index}] {why}"));
                continue;
            }
        };
        let name = service.recipe.name;
        let twice = known.iter().any(|other| other.recipe == service.recipe) || (installed && name == INSTALLED_KEY);
        if twice {
            problems.push(format!("{FIELD}[{index}] '{name}' is listed twice"));
        } else if let Some((port, other)) = known
            .iter()
            .find_map(|other| Some((other.ports.iter().find(|port| service.ports.contains(port))?, other.recipe.name)))
        {
            problems.push(format!("{FIELD}[{index}] '{name}' and '{other}' both use port {port}"));
        }
        known.push(service);
    }
}

/// The app the listed services are; `None` when there are none.
pub(super) fn app(project_id: &str, services: Vec<Service>) -> Option<App> {
    if services.is_empty() {
        return None;
    }
    let compose = Compose {
        file: Some(FILE.into()),
        services: services.iter().map(|service| service.recipe.name.to_string()).collect(),
        built_in: services,
    };
    let command = super::load::compose_command(compose, String::new());
    Some(an_app(KEY, NAME, command, project_env(project_id)))
}

/// The app of a Seq installed here, when the services list it.
pub(super) fn installed(services: &Value) -> Option<App> {
    services.as_array()?.iter().any(|entry| text(entry) == INSTALLED).then_some(())?;
    let command = Command {
        run: INSTALLED_RUN.map(String::from).to_vec(),
        ready: Ready::Installed,
        tools: Vec::new(),
        compose: None,
        ..super::load::compose_command(Compose::default(), String::new())
    };
    Some(an_app(INSTALLED_KEY, INSTALLED_NAME, command, Vec::new()))
}

/// Whether `app` is a Seq installed here.
pub fn is_installed(app: &App) -> bool {
    app.command().is_some_and(|command| command.ready == Ready::Installed)
}

fn an_app(key: &str, name: &str, command: Command, env: Vec<(String, String)>) -> App {
    App {
        key: key.into(),
        name: name.into(),
        icon: None,
        nerd_icon: None,
        kind: AppKind::Command(Box::new(command)),
        tests: Vec::new(),
        migrations: None,
        env,
        depends_on: Vec::new(),
        wait_for: Vec::new(),
        health: super::Health::default(),
        restart_on_crash: false,
        log_file: None,
        enabled: true,
    }
}

/// One compose project for all of a repo's checkouts: they share the services and their data.
fn project_name(project_id: &str) -> String {
    format!("{NAME_PREFIX}{}", project_id.to_lowercase())
}

fn built_in(app: &App) -> Option<&Compose> {
    app.command()?.compose.as_ref().filter(|compose| !compose.built_in.is_empty())
}

/// Has the services' app among `apps` run in its folder of the state folder `own_dir`, where [`write`] puts its file.
pub fn place(apps: &mut [App], own_dir: &Path) {
    let folder = own_dir.join(FOLDER).display().to_string();
    for app in apps.iter_mut().filter(|app| built_in(app).is_some()) {
        if let AppKind::Command(command) = &mut app.kind {
            command.cwd.clone_from(&folder);
        }
    }
}

/// Whether `app` is the built-in services'.
pub fn is_theirs(app: &App) -> bool {
    built_in(app).is_some()
}

/// Whether two apps run the same: the services' whatever folder they're in, which a profile just read doesn't say.
pub(super) fn runs_as(app: &App, other: &App) -> bool {
    match (built_in(app), built_in(other)) {
        (Some(services), Some(others)) => services == others,
        _ => app.kind == other.kind,
    }
}

/// What names the project's containers and volumes.
pub fn project_env(project_id: &str) -> Vec<(String, String)> {
    vec![(PROJECT_NAME.into(), project_name(project_id))]
}

/// The compose file of the services' app: `None` for another app.
pub fn file_of(project_id: &str, app: &App) -> Option<String> {
    built_in(app).map(|compose| compose_file(project_id, &compose.built_in))
}

/// Writes the services' compose file, when one of `apps` is theirs and the file doesn't say it already; the one it
/// takes the place of is kept as [`REPLACED`], to stop what still runs by it.
pub fn write(project_id: &str, apps: &[App], own_dir: &Path) -> io::Result<()> {
    let Some(wanted) = apps.iter().find_map(|app| file_of(project_id, app)) else { return Ok(()) };
    let folder = own_dir.join(FOLDER);
    let file = folder.join(FILE);
    match std::fs::read_to_string(&file) {
        Ok(there) if there == wanted => return Ok(()),
        Ok(there) => std::fs::write(folder.join(REPLACED), there)?,
        Err(_) => std::fs::create_dir_all(&folder)?,
    }
    std::fs::write(file, wanted)
}

/// A text as YAML has it in double quotes, which is as JSON does.
fn quoted(text: &str) -> String {
    Value::from(text).to_string()
}

fn compose_file(project_id: &str, services: &[Service]) -> String {
    let mut yaml = format!(
        "# Made by lazyrunner from the profile's \"{FIELD}\", and written again when that changes: edit it there.\nname: {}\nservices:\n",
        quoted(&project_name(project_id))
    );
    for service in services {
        add_service(&mut yaml, service);
    }
    let volumes: Vec<&str> =
        services.iter().filter(|service| service.recipe.data.is_some()).map(|service| service.recipe.name).collect();
    if !volumes.is_empty() {
        yaml.push_str("volumes:\n");
    }
    for name in volumes {
        let _ = writeln!(yaml, "  {name}: {{}}");
    }
    yaml
}

fn add_service(yaml: &mut String, service: &Service) {
    let Recipe { name, image, env, command, data, memory, check, licence, .. } = service.recipe;
    let _ = writeln!(yaml, "  # Licence: {licence}\n  {name}:\n    image: {}\n    ports:", quoted(image));
    for (host, port) in service.ports.iter().zip(service.recipe.ports) {
        let _ = writeln!(yaml, "      - {}", quoted(&format!("{LOCALHOST}:{host}:{}", port.container)));
    }
    if !env.is_empty() {
        yaml.push_str("    environment:\n");
    }
    for (variable, value) in *env {
        let _ = writeln!(yaml, "      {variable}: {}", quoted(value));
    }
    if !command.is_empty() {
        let words: Vec<String> = command.iter().map(|word| quoted(word)).collect();
        let _ = writeln!(yaml, "    command: [{}]", words.join(", "));
    }
    if let Some(memory) = memory {
        let _ = writeln!(yaml, "    mem_limit: {}", quoted(memory));
    }
    if let Some(data) = data {
        let _ = writeln!(yaml, "    volumes:\n      - {}", quoted(&format!("{name}:{data}")));
    }
    if let Some(check) = check {
        let _ = writeln!(
            yaml,
            "    healthcheck:\n      test: [\"CMD-SHELL\", {}]\n      interval: 5s\n      timeout: 5s\n      retries: 5\n      start_period: 60s",
            quoted(check)
        );
    }
}

#[cfg(test)]
#[path = "services_tests.rs"]
mod tests;
