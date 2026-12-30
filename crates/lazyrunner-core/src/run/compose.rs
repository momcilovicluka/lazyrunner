//! Docker Compose (#56): a compose app's services as `docker compose ps` reports them, whether they're up, and
//! stopping them when the app stops - its `docker compose up` only attaches to them.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::engine::Engine;
use crate::json::{field, list, text};
use crate::profile::{COMPOSE_CONFIG, COMPOSE_PS, COMPOSE_STOP, Compose};

const PS_OPTIONS: [&str; 3] = ["--all", "--format", "json"];
const CONFIG_OPTIONS: [&str; 2] = ["--format", "json"];
/// The most ports one published range (`8000-8010`) counts for.
const MOST_IN_RANGE: u16 = 64;
/// Docker's own processes, and Podman's: what holds a published port while a container runs - never killed for a port.
const DOCKER_PROCESSES: [&str; 9] =
    ["docker", "com.docker", "wslrelay", "vpnkit", "rootlesskit", "podman", "gvproxy", "win-sshproxy", "rootlessport"];

/// Whether a process holding a port is Docker's own (its backend, its proxy).
pub fn is_docker_process(name: &str) -> bool {
    let name = name.to_lowercase();
    DOCKER_PROCESSES.iter().any(|docker| name.starts_with(docker))
}

/// The ports `docker compose config --format json` says the services publish (`"published": "5432"`, a range, a
/// number), in order, once each.
pub fn parse_config_ports(output: &str) -> Vec<u16> {
    let Ok(config) = serde_json::from_str::<Value>(output) else { return Vec::new() };
    let services = field(&config, "services").as_object().cloned().unwrap_or_default();
    let mut ports: Vec<u16> = services
        .values()
        .flat_map(|service| list(field(service, "ports")).into_iter().cloned().collect::<Vec<_>>())
        .flat_map(|port| {
            let published = match field(&port, "published") {
                Value::Number(number) => number.to_string(),
                other => text(other),
            };
            let (from, to) = published.split_once('-').unwrap_or((&published, &published));
            match (from.trim().parse::<u16>(), to.trim().parse::<u16>()) {
                (Ok(from), Ok(to)) if from > 0 && from <= to => {
                    (from..=to.min(from.saturating_add(MOST_IN_RANGE))).collect()
                }
                _ => Vec::new(),
            }
        })
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

/// What a compose app's compose file says of its services: the ports they publish, and whether one of them is a Seq.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub ports: Vec<u16>,
    pub has_seq: bool,
}

/// `docker compose config --format json`'s answer.
pub fn parse_config(output: &str) -> Config {
    let config = serde_json::from_str::<Value>(output).unwrap_or_default();
    let services = field(&config, "services").as_object();
    let has_seq =
        services.into_iter().flat_map(|all| all.values()).any(|service| is_seq(&text(field(service, "image"))));
    Config { ports: parse_config_ports(output), has_seq }
}

/// An app's compose as it's asked and stopped: what runs it, the folder, the variables it gets.
pub struct Asked {
    pub engine: Engine,
    pub dir: PathBuf,
    pub compose: Compose,
    pub env: Vec<(String, String)>,
}

impl Asked {
    fn command(&self, verb: &str, options: &[&str]) -> Result<Command, String> {
        self.engine.command(&self.dir, &self.env, &self.engine.compose_args(&self.compose, verb, options))
    }

    /// What the app's compose file says of its services.
    pub fn config(&self) -> Result<Config, String> {
        Ok(parse_config(&self.engine.answer(self.command(COMPOSE_CONFIG, &CONFIG_OPTIONS)?)?))
    }

    /// The app's services now.
    pub fn ps(&self) -> Result<Vec<Service>, String> {
        Ok(parse(&self.engine.answer(self.command(COMPOSE_PS, &PS_OPTIONS)?)?))
    }

    /// Starts stopping the app's services; it goes on after lazyrunner quits.
    pub fn stop(&self) -> Result<Child, String> {
        let mut command = self.command(COMPOSE_STOP, &[])?;
        command.stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|error| error.to_string())
    }
}

/// The addresses a port is published on that localhost reaches: this computer's own, or every one.
const LOCAL_ADDRESSES: [&str; 6] = ["", "0.0.0.0", "::", "127.0.0.1", "::1", "localhost"];
const RUNNING: &str = "running";
const CREATED: &str = "created";
const EXITED: &str = "exited";
const HEALTHY: &str = "healthy";
const UNHEALTHY: &str = "unhealthy";

/// How a service is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Running, and healthy when it has a healthcheck.
    Up,
    #[default]
    /// Created, or running while its healthcheck hasn't passed yet.
    Starting,
    /// Unhealthy, restarting, or exited with an error.
    Down,
    /// Exited fine: a one-off service (migrations, a seed) that did its job.
    Done,
}

/// A compose service: its name, how it's doing (and Docker's words for it), the ports it publishes, its image, and
/// each port inside its container that's reached at localhost, with the port it's reached on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    pub state: State,
    pub detail: String,
    pub ports: Vec<u16>,
    pub image: String,
    pub local: Vec<(u16, u16)>,
}

impl Service {
    /// The port of this computer the container's port `inside` is reached on.
    pub fn local_port(&self, inside: u16) -> Option<u16> {
        self.local.iter().find(|(container, _)| *container == inside).map(|(_, here)| *here)
    }
}

/// Seq's image, whatever registry it comes from.
const SEQ_IMAGE: &str = "datalust/seq";

/// Whether an image is Seq's (`datalust/seq:2026`, `registry.local:5000/datalust/seq@sha256:1`), not one of the tools
/// around it (`datalust/seq-input-gelf`).
pub fn is_seq(image: &str) -> bool {
    let image = image.to_lowercase();
    let name = image.split('@').next().unwrap_or_default();
    let tag = name.rfind(':').filter(|at| !name[*at..].contains('/'));
    let name = &name[..tag.unwrap_or(name.len())];
    name == SEQ_IMAGE || name.strip_suffix(SEQ_IMAGE).is_some_and(|registry| registry.ends_with('/'))
}

/// Images of a database: a service running one is the database the stack map draws.
const DATABASE_IMAGES: [&str; 10] = [
    "postgres",
    "postgis",
    "timescale",
    "mysql",
    "mariadb",
    "mssql",
    "sql-server",
    "azure-sql-edge",
    "mongo",
    "cockroach",
];

/// Whether an image is a database's (`postgres:16`, `mcr.microsoft.com/mssql/server:2022-latest`).
pub fn is_database(image: &str) -> bool {
    let image = image.to_lowercase();
    let name = image.split(['@', ':']).next().unwrap_or_default();
    DATABASE_IMAGES.iter().any(|database| name.split('/').any(|part| part.starts_with(database)))
}

/// `docker compose ps --format json`'s services: a JSON object per line (Compose 2.21 on), or one JSON array.
pub fn parse(output: &str) -> Vec<Service> {
    let output = output.trim();
    let items: Vec<Value> = if output.starts_with('[') {
        serde_json::from_str::<Value>(output).map(|all| list(&all).into_iter().cloned().collect()).unwrap_or_default()
    } else {
        output.lines().filter_map(|line| serde_json::from_str(line.trim()).ok()).collect()
    };
    let mut services: Vec<Service> = items.iter().map(service).collect();
    services.sort_by(|a, b| a.name.cmp(&b.name));
    services
}

fn service(item: &Value) -> Service {
    let state = text(field(item, "State")).to_lowercase();
    let health = text(field(item, "Health")).to_lowercase();
    let code = field(item, "ExitCode").as_i64().unwrap_or_default();
    let name = [text(field(item, "Service")), text(field(item, "Name"))]
        .into_iter()
        .find(|name| !name.is_empty())
        .unwrap_or_default();
    let how = match (state.as_str(), health.as_str()) {
        (RUNNING, "" | HEALTHY) => State::Up,
        (RUNNING, UNHEALTHY) => State::Down,
        (RUNNING | CREATED, _) => State::Starting,
        (EXITED, _) if code == 0 => State::Done,
        _ => State::Down,
    };
    let detail = match () {
        _ if state == EXITED => format!("{state} ({code})"),
        _ if health.is_empty() => state,
        _ => format!("{state} ({health})"),
    };
    let port = |publisher: &Value, name: &str| {
        field(publisher, name).as_u64().and_then(|port| u16::try_from(port).ok()).filter(|port| *port != 0)
    };
    let publishers = list(field(item, "Publishers"));
    let mut ports: Vec<u16> = publishers.iter().filter_map(|publisher| port(publisher, "PublishedPort")).collect();
    let local = publishers
        .iter()
        .filter(|publisher| LOCAL_ADDRESSES.contains(&text(field(publisher, "URL")).as_str()))
        .filter_map(|publisher| Some((port(publisher, "TargetPort")?, port(publisher, "PublishedPort")?)))
        .collect();
    ports.sort_unstable();
    ports.dedup();
    Service { name, state: how, detail, ports, image: text(field(item, "Image")), local }
}

/// Compose's prefix on a service's line: `db-1  | `, the service's name and its replica.
static PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z0-9][A-Za-z0-9_.-]*?)(?:-\d+)?\s+\| ?").expect("a valid pattern"));

/// A line `docker compose up` printed for a service: the service, and what it said.
pub fn split_line(text: &str) -> Option<(&str, &str)> {
    let found = PREFIX.captures(text)?;
    let whole = found.get(0)?;
    Some((found.get(1)?.as_str(), &text[whole.end()..]))
}

/// Up: there are services, and each is up or did its job.
pub fn is_up(services: &[Service]) -> bool {
    !services.is_empty() && services.iter().all(|service| matches!(service.state, State::Up | State::Done))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINES: &str = r#"{"Name":"shop-db-1","Service":"db","Image":"postgres:16","State":"running","Health":"healthy","ExitCode":0,"Publishers":[{"URL":"0.0.0.0","TargetPort":5432,"PublishedPort":5432,"Protocol":"tcp"},{"URL":"::","TargetPort":5432,"PublishedPort":5432,"Protocol":"tcp"}]}
{"Name":"shop-cache-1","Service":"cache","State":"running","Health":"starting","ExitCode":0,"Publishers":[{"URL":"","TargetPort":6379,"PublishedPort":0,"Protocol":"tcp"}]}
{"Name":"shop-migrate-1","Service":"migrate","State":"exited","Health":"","ExitCode":0,"Publishers":null}
"#;

    #[test]
    fn ps_lines_give_each_service_how_it_does_and_its_ports() {
        let services = parse(LINES);
        let names: Vec<&str> = services.iter().map(|service| service.name.as_str()).collect();
        assert_eq!(names, ["cache", "db", "migrate"], "by name");
        assert_eq!((services[1].state, services[1].detail.as_str()), (State::Up, "running (healthy)"));
        assert_eq!((services[1].ports.as_slice(), services[1].image.as_str()), ([5432].as_slice(), "postgres:16"));
        assert_eq!((services[0].state, services[0].ports.len()), (State::Starting, 0), "unpublished");
        assert_eq!((services[2].state, services[2].detail.as_str()), (State::Done, "exited (0)"));
        assert!(!is_up(&services), "the cache isn't healthy yet");
        assert!(is_up(&services[1..]), "a one-off that did its job counts");
    }

    #[test]
    fn the_config_says_which_ports_the_services_publish() {
        let config = r#"{"name":"shop","services":{
            "db":{"image":"postgres:16","ports":[{"mode":"ingress","target":5432,"published":"5432","protocol":"tcp"}]},
            "web":{"ports":[{"target":80,"published":8080},{"target":81,"published":"9000-9002"},{"target":82}]},
            "worker":{}}}"#;
        assert_eq!(parse_config_ports(config), [5432, 8080, 9000, 9001, 9002]);
        assert!(parse_config_ports("not json").is_empty());
        assert!(!parse_config(config).has_seq);
        let with_seq =
            r#"{"services":{"logs":{"image":"datalust/seq:2026","ports":[{"target":80,"published":"8081"}]}}}"#;
        assert_eq!(parse_config(with_seq), Config { ports: vec![8081], has_seq: true });
        assert_eq!(parse_config("not json"), Config::default());
        assert!(is_docker_process("com.docker.backend.exe") && is_docker_process("wslrelay.exe"));
        assert!(!is_docker_process("postgres.exe"));
    }

    #[test]
    fn a_services_line_is_split_from_composes_prefix() {
        assert_eq!(split_line("db-1     | listening on 5432"), Some(("db", "listening on 5432")));
        assert_eq!(split_line("my-queue-2 |ready"), Some(("my-queue", "ready")));
        assert_eq!(split_line("custom_name  | x | y"), Some(("custom_name", "x | y")));
        assert_eq!(split_line("Attaching to cache-1, db-1"), None);
        assert_eq!(split_line("db-1 exited with code 0"), None);
    }

    #[test]
    fn a_database_image_is_known_by_its_name() {
        for image in ["postgres:16", "mcr.microsoft.com/mssql/server:2022-latest", "bitnami/mariadb", "mongo@sha256:1"]
        {
            assert!(is_database(image), "{image}");
        }
        for image in ["redis:7", "nginx", "rabbitmq:3-management", "mcr.microsoft.com/azure-storage/azurite"] {
            assert!(!is_database(image), "{image}");
        }
    }

    #[test]
    fn seqs_page_is_where_its_container_is_reached_on_this_computer() {
        for image in ["datalust/seq", "datalust/seq:2026", "docker.io/datalust/seq@sha256:1", "reg:5000/datalust/seq"] {
            assert!(is_seq(image), "{image}");
        }
        for image in ["", "seq", "datalust/seq-input-gelf:3", "notdatalust/seq", "datalust/seqcli:2026"] {
            assert!(!is_seq(image), "{image}");
        }
        let of = |address: &str| {
            let line = format!(
                r#"{{"Service":"seq","Image":"datalust/seq:2026","State":"running","Publishers":[{{"URL":"{address}","TargetPort":5341,"PublishedPort":5341}},{{"URL":"{address}","TargetPort":80,"PublishedPort":5381}}]}}"#
            );
            parse(&line)[0].local_port(80)
        };
        assert_eq!((of("127.0.0.1"), of("0.0.0.0"), of("::")), (Some(5381), Some(5381), Some(5381)));
        assert_eq!(of("192.168.1.20"), None, "localhost doesn't reach it there");
    }

    #[test]
    fn an_older_compose_answers_with_an_array_and_failures_are_down() {
        let array = r#"[{"Name":"a-web-1","Service":"web","State":"exited","ExitCode":1},
            {"Name":"a-api-1","Service":"api","State":"running","Health":"unhealthy"},
            {"Name":"a-q-1","Service":"q","State":"restarting"},
            {"Name":"a-w-1","Service":"w","State":"created"}]"#;
        let services = parse(array);
        let states: Vec<State> = services.iter().map(|service| service.state).collect();
        assert_eq!(states, [State::Down, State::Down, State::Starting, State::Down], "api, q, w, web");
        assert_eq!(services[3].detail, "exited (1)");
        assert!(parse("").is_empty() && !is_up(&[]), "nothing running isn't up");
    }

    #[test]
    fn compose_commands_name_the_file_and_the_services() {
        let compose = Compose {
            file: Some("ops/compose.yaml".into()),
            services: vec!["db".into(), "cache".into()],
            ..Compose::default()
        };
        assert_eq!(
            compose.args(COMPOSE_PS, &PS_OPTIONS).join(" "),
            "compose --ansi never -f ops/compose.yaml ps --all --format json db cache"
        );
        let all = Compose::default();
        assert_eq!(all.args(COMPOSE_STOP, &[]).join(" "), "compose --ansi never stop");
    }
}
