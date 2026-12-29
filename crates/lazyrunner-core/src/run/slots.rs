//! Slots (#36): each worktree's lazyrunner runs its apps on ports and a host of its own, so two worktrees' stacks
//! never clash. The main checkout is slot 0 - `localhost`, its apps' own ports. A linked worktree leases slot n (1 to
//! `worktreeSlots`) for good: host `wt<n>.localhost` (browsers send `*.localhost` to this machine, and cookies are kept
//! per host) and its apps' ports moved by n × [`PORT_STEP`], or by its own `portOffset`. The leases are kept in this
//! machine's settings (`worktreeLeases`, by the worktree's normalised folder); `Del` in the worktree list frees one. A
//! new lease is the lowest slot no other worktree holds whose moved ports are all free - tried by binding each one,
//! never by connecting.
//!
//! What moves an app: a .NET app's `--urls`, a dev server's own flags (Angular and Nx `--port --host`, Vite
//! `--port --strictPort --host`, Next `-p`, Create React App's `PORT`), a command app's `{port}` and `{host}`. An app
//! none of those moves keeps its port, and in a slot it doesn't start: it would clash.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::apptypes::url_port;
use crate::profile::{App, AppKind, Command, HOST_PLACEHOLDER, PORT_PLACEHOLDER, Ready};
use crate::run::worktrees::normal;

/// The settings: how many slots there are, the leases, and a worktree's own offset.
pub const SLOTS: &str = "worktreeSlots";
pub const SLOTS_DEFAULT: u16 = 3;
pub const LEASES: &str = "worktreeLeases";
pub const OFFSETS: &str = "portOffset";
/// What one slot moves the ports by.
pub const PORT_STEP: u16 = 100;
/// The main checkout's host, and the address a moved app listens on.
pub const MAIN_HOST: &str = "localhost";
pub const BIND_HOST: &str = "127.0.0.1";
/// What a slot is called: `wt1`.
const SLOT_PREFIX: &str = "wt";
/// A dev server's flags for its host, its port, and a port it may not trade for another.
const PORT_FLAG: &str = "--port";
const HOST_FLAG: &str = "--host";
const STRICT_PORT_FLAG: &str = "--strictPort";
const NEXT_PORT_FLAG: &str = "-p";
/// Create React App's port.
const PORT_VARIABLE: &str = "PORT";

/// A worktree's slot: its number (0 for the main checkout) and what its apps' ports move by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slot {
    pub number: u16,
    pub offset: u16,
}

impl Slot {
    pub const MAIN: Self = Self { number: 0, offset: 0 };

    /// Slot `number` with its usual offset.
    pub fn numbered(number: u16) -> Self {
        Self { number, offset: number.saturating_mul(PORT_STEP) }
    }

    /// Whether its apps move: every slot but the main checkout's.
    pub fn moved(self) -> bool {
        self.number > 0
    }

    /// Its host: `localhost`, or `wt<n>.localhost`.
    pub fn host(self) -> String {
        match self.name() {
            Some(name) => format!("{name}.{MAIN_HOST}"),
            None => MAIN_HOST.to_string(),
        }
    }

    /// Its name, `wt1`; none for the main checkout's.
    pub fn name(self) -> Option<String> {
        self.moved().then(|| format!("{SLOT_PREFIX}{}", self.number))
    }

    /// `port` moved into it; none past the last port.
    pub fn shift(self, port: u16) -> Option<u16> {
        port.checked_add(self.offset)
    }
}

/// How many slots this machine has (`worktreeSlots`, one at least).
pub fn count(config: &Value) -> u16 {
    config[SLOTS].as_u64().map_or(SLOTS_DEFAULT, |count| u16::try_from(count).unwrap_or(u16::MAX)).max(1)
}

/// What slot `number` moves `root`'s ports by: its own `portOffset`, else `number` steps.
pub fn offset(config: &Value, root: &Path, number: u16) -> u16 {
    let own = config[OFFSETS].as_object().and_then(|offsets| by_root(offsets, root)).and_then(Value::as_u64);
    own.and_then(|offset| u16::try_from(offset).ok()).unwrap_or_else(|| Slot::numbered(number).offset)
}

/// The value kept for `root` in a map by folder, whatever case or slashes its key was written with.
fn by_root<'a>(map: &'a Map<String, Value>, root: &Path) -> Option<&'a Value> {
    let wanted = normal(root);
    map.iter().find(|(folder, _)| normal(Path::new(folder)) == wanted).map(|(_, value)| value)
}

/// The slots held, by number, with the folder that holds each.
pub fn holders(config: &Value) -> Vec<(u16, String)> {
    let mut held: Vec<(u16, String)> = config[LEASES]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(folder, number)| Some((u16::try_from(number.as_u64()?).ok()?, folder.clone())))
        .collect();
    held.sort();
    held
}

/// The slots held as the settings file `config_file` says now.
pub fn held(config_file: &Path) -> Vec<(u16, String)> {
    crate::json::read(config_file).map(|saved| holders(&saved)).unwrap_or_default()
}

/// The slot `root` holds, else the lowest one no other worktree holds for which `frees` says its ports are free -
/// leased to `root` for good, in the settings file `config_file`. Leases of folders that are gone are dropped first.
/// When none is left: which worktrees hold them, and which slots' ports are taken.
pub fn lease(config_file: &Path, root: &Path, count: u16, frees: impl Fn(u16) -> bool) -> Result<u16, String> {
    let leased = crate::config::update(config_file, |saved| {
        if !saved.is_object() {
            *saved = json!({});
        }
        if !saved[LEASES].is_object() {
            saved[LEASES] = json!({});
        }
        let Some(leases) = saved[LEASES].as_object_mut() else { return Err(String::new()) };
        if let Some(number) = by_root(leases, root).and_then(Value::as_u64).and_then(|n| u16::try_from(n).ok()) {
            return Ok(number);
        }
        leases.retain(|folder, _| Path::new(folder).is_dir());
        let held: Vec<u16> = leases.values().filter_map(Value::as_u64).filter_map(|n| u16::try_from(n).ok()).collect();
        let open: Vec<u16> = (1..=count).filter(|number| !held.contains(number)).collect();
        match open.iter().copied().find(|number| frees(*number)) {
            Some(number) => {
                leases.insert(normal(root), json!(number));
                Ok(number)
            }
            None => Err(full(leases, &open)),
        }
    });
    leased.map_err(|error| error.to_string())?
}

/// What a worktree is told when no slot is left: the holders, and the slots whose ports are taken.
fn full(leases: &Map<String, Value>, open: &[u16]) -> String {
    let mut held: Vec<(u64, String)> =
        leases.iter().filter_map(|(folder, number)| Some((number.as_u64()?, folder_name(folder)))).collect();
    held.sort();
    let mut parts: Vec<String> =
        held.iter().map(|(number, folder)| format!("{SLOT_PREFIX}{number} by {folder}")).collect();
    parts.extend(open.iter().map(|number| format!("{SLOT_PREFIX}{number}'s ports are in use")));
    format!(
        "no worktree slot is free ({}) - Del in the worktree list (Alt+w) frees one, or raise {SLOTS}",
        parts.join(", ")
    )
}

fn folder_name(folder: &str) -> String {
    Path::new(folder).file_name().map_or_else(|| folder.to_string(), |name| name.to_string_lossy().into_owned())
}

/// Frees the slot `root` holds; whether it held one.
pub fn release(config_file: &Path, root: &Path) -> anyhow::Result<bool> {
    let wanted = normal(root);
    crate::config::update(config_file, |saved| {
        let Some(leases) = saved[LEASES].as_object_mut() else { return false };
        let before = leases.len();
        leases.retain(|folder, _| normal(Path::new(folder)) != wanted);
        before != leases.len()
    })
}

/// Whether nothing listens on `port` here: it can be bound on 127.0.0.1 (and is let go again at once).
pub fn bindable(port: u16) -> bool {
    std::net::TcpListener::bind((BIND_HOST, port)).is_ok()
}

/// A .NET app's addresses in `slot`: each of its launch profile's `applicationUrl`s (http and https, as it has them)
/// on 127.0.0.1, its port moved; none when one has no port that moves.
pub fn dotnet_urls(application_url: &str, slot: Slot) -> Option<String> {
    let urls: Option<Vec<String>> = application_url
        .split(';')
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(|url| {
            let (scheme, _) = url.split_once("://")?;
            Some(format!("{scheme}://{BIND_HOST}:{}", slot.shift(url_port(url)?)?))
        })
        .collect();
    urls.filter(|urls| !urls.is_empty()).map(|urls| urls.join(";"))
}

/// The ports of a .NET app's `applicationUrl`s.
pub fn url_ports(application_url: &str) -> Vec<u16> {
    application_url.split(';').map(str::trim).filter_map(url_port).collect()
}

/// A dev server lazyrunner knows how to move, by its npm script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DevServer {
    /// `ng serve`, and Nx's `nx serve` (its dev servers take the same flags).
    Angular,
    Vite,
    Next,
    CreateReactApp,
}

fn pattern(regex: &str) -> Regex {
    Regex::new(regex).expect("a valid pattern")
}

static ANGULAR: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\b(?:ng|nx)\s+(?:serve|s)\b|\bnx\s+run\s+\S+:serve\b|\bnx\s+run-many\b.*\bserve\b"));
static VITE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\bvite(?:\s+(?:dev|serve))?(?:\s|$)"));
static NEXT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\bnext(?:\s+(?:dev|start))?(?:\s|$)"));
static CREATE_REACT_APP: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\b(?:react-scripts|craco)\s+start\b"));
/// A script that sets its own port: a second one would clash with it (Angular's and Vite's flags take one each).
static OWN_PORT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)(?:--port|(?:^|\s)-p)[= ]?\d{2,5}\b|\bPORT\s*=\s*\d{2,5}\b"));

/// The dev server an npm script runs, when lazyrunner knows it.
pub fn dev_server(script: &str) -> Option<DevServer> {
    [
        (&*ANGULAR, DevServer::Angular),
        (&*VITE, DevServer::Vite),
        (&*NEXT, DevServer::Next),
        (&*CREATE_REACT_APP, DevServer::CreateReactApp),
    ]
    .into_iter()
    .find_map(|(regex, server)| regex.is_match(script).then_some(server))
}

/// Whether an npm script sets its dev server's port itself.
pub fn sets_own_port(script: &str) -> bool {
    OWN_PORT.is_match(script)
}

/// What moves `server` to `port`: the flags passed after npm's `--`, and the variables it's started with.
pub fn dev_server_moves(server: DevServer, port: u16) -> (Vec<String>, Vec<(String, String)>) {
    let port = port.to_string();
    let flags = |words: &[&str]| words.iter().map(|word| (*word).to_string()).collect();
    match server {
        DevServer::Angular => (flags(&[PORT_FLAG, &port, HOST_FLAG, BIND_HOST]), Vec::new()),
        DevServer::Vite => (flags(&[PORT_FLAG, &port, STRICT_PORT_FLAG, HOST_FLAG, BIND_HOST]), Vec::new()),
        DevServer::Next => (flags(&[NEXT_PORT_FLAG, &port]), Vec::new()),
        DevServer::CreateReactApp => (Vec::new(), vec![(PORT_VARIABLE.to_string(), port)]),
    }
}

/// A command app as it runs in `slot`: its port moved (and the port its `ready` waits for), `{host}` in its commands
/// and env the slot's host.
pub fn in_slot(app: &App, slot: Slot) -> App {
    let mut app = app.clone();
    let host = slot.host();
    let fill =
        |words: &mut Vec<String>| words.iter_mut().for_each(|word| *word = word.replace(HOST_PLACEHOLDER, &host));
    if let AppKind::Command(command) = &mut app.kind {
        command.port = command.port.and_then(|port| slot.shift(port)).or(command.port);
        if let Ready::Port(port) = command.ready {
            command.ready = Ready::Port(slot.shift(port).unwrap_or(port));
        }
        fill(&mut command.run);
        fill(&mut command.build);
        fill(&mut command.install);
    }
    for (_, value) in &mut app.env {
        *value = value.replace(HOST_PLACEHOLDER, &host);
    }
    app
}

/// Whether a command app's port is lazyrunner's to give: `{port}` is in its run or its env.
pub fn takes_port(command: &Command, env: &[(String, String)]) -> bool {
    command.run.iter().chain(env.iter().map(|(_, value)| value)).any(|text| text.contains(PORT_PLACEHOLDER))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn a_slot_has_a_host_a_name_and_moves_ports_by_its_offset() {
        assert_eq!((Slot::MAIN.host(), Slot::MAIN.name(), Slot::MAIN.moved()), ("localhost".into(), None, false));
        let one = Slot::numbered(1);
        assert_eq!((one.host(), one.name(), one.offset), ("wt1.localhost".into(), Some("wt1".into()), PORT_STEP));
        assert_eq!(one.shift(5000), Some(5100));
        assert_eq!(Slot { number: 2, offset: 250 }.shift(4200), Some(4450));
        assert_eq!(Slot::numbered(3).shift(u16::MAX - 1), None, "past the last port: it can't move");
        let config = json!({ "portOffset": { "C:\\Work\\Shop-Fix": 1000 }, "worktreeSlots": 5 });
        assert_eq!(offset(&config, Path::new("c:/work/shop-fix"), 1), if cfg!(windows) { 1000 } else { 100 });
        assert_eq!(offset(&config, Path::new("C:/work/other"), 2), 200);
        assert_eq!((count(&config), count(&json!({})), count(&json!({ "worktreeSlots": 0 }))), (5, 3, 1));
    }

    #[test]
    fn a_worktree_leases_the_lowest_free_slot_keeps_it_and_frees_it() {
        let temp = TempDir::new("slots-lease");
        let config = temp.join("config.json");
        let (shop, fix, other, third) = (temp.join("shop"), temp.join("fix"), temp.join("other"), temp.join("third"));
        for folder in [&shop, &fix, &other, &third] {
            std::fs::create_dir_all(folder).unwrap();
        }
        assert_eq!(lease(&config, &fix, 3, |_| true), Ok(1));
        assert_eq!(lease(&config, &other, 3, |number| number != 2), Ok(3), "slot 2's ports are taken");
        assert_eq!(lease(&config, &fix, 3, |_| false), Ok(1), "a lease is kept, whatever its ports");
        let refused = lease(&config, &third, 3, |number| number != 2).unwrap_err();
        assert!(refused.contains("wt1 by fix") && refused.contains("wt3 by other"), "{refused}");
        assert!(
            refused.contains("wt2's ports are in use") && refused.contains("Del in the worktree list"),
            "{refused}"
        );
        assert_eq!(release(&config, &fix).ok(), Some(true));
        assert_eq!(release(&config, &fix).ok(), Some(false), "freed already");
        assert_eq!(lease(&config, &third, 3, |_| true), Ok(1), "a freed slot is leased again");
        std::fs::remove_dir_all(&other).unwrap();
        assert_eq!(lease(&config, &shop, 3, |_| true), Ok(2));
        let saved = crate::json::read(&config).unwrap();
        assert!(holders(&saved).iter().all(|(_, folder)| !folder.ends_with("other")), "a gone folder's lease drops");
        assert_eq!(holders(&saved).len(), 2);
    }

    #[test]
    fn a_port_something_listens_on_cant_be_bound() {
        let held = std::net::TcpListener::bind((BIND_HOST, 0)).unwrap();
        let port = held.local_addr().unwrap().port();
        assert!(!bindable(port));
        drop(held);
        assert!(bindable(port), "let go again");
    }

    #[test]
    fn a_dotnet_apps_every_url_moves_onto_127_0_0_1_with_its_scheme() {
        let slot = Slot::numbered(1);
        assert_eq!(dotnet_urls("http://localhost:5000", slot).as_deref(), Some("http://127.0.0.1:5100"));
        assert_eq!(
            dotnet_urls("https://localhost:7001;http://localhost:5000", slot).as_deref(),
            Some("https://127.0.0.1:7101;http://127.0.0.1:5100")
        );
        assert_eq!(dotnet_urls("", slot), None);
        assert_eq!(url_ports("https://localhost:7001;http://localhost:5000"), [7001, 5000]);
    }

    #[test]
    fn a_dev_server_is_known_by_its_script_and_moved_by_its_own_flags() {
        assert_eq!(dev_server("ng serve"), Some(DevServer::Angular));
        assert_eq!(dev_server("nx serve"), Some(DevServer::Angular));
        assert_eq!(dev_server("nx run shop:serve --configuration=development"), Some(DevServer::Angular));
        assert_eq!(dev_server("vite"), Some(DevServer::Vite));
        assert_eq!(dev_server("vite dev --mode local"), Some(DevServer::Vite));
        assert_eq!(dev_server("vitest"), None);
        assert_eq!(dev_server("next dev"), Some(DevServer::Next));
        assert_eq!(dev_server("react-scripts start"), Some(DevServer::CreateReactApp));
        assert_eq!(dev_server("node server.js"), None);
        assert!(sets_own_port("ng serve --port 4200") && sets_own_port("next dev -p 3001"));
        assert!(sets_own_port("cross-env PORT=3000 react-scripts start") && !sets_own_port("ng serve"));
        let flags = |server| dev_server_moves(server, 4300);
        assert_eq!(flags(DevServer::Angular).0, ["--port", "4300", "--host", "127.0.0.1"]);
        assert_eq!(flags(DevServer::Vite).0, ["--port", "4300", "--strictPort", "--host", "127.0.0.1"]);
        assert_eq!(flags(DevServer::Next).0, ["-p", "4300"]);
        assert_eq!(flags(DevServer::CreateReactApp), (Vec::new(), vec![("PORT".into(), "4300".into())]));
    }

    #[test]
    fn a_command_app_in_a_slot_gets_its_moved_port_and_its_host() {
        let command = Command {
            run: vec![
                "uvicorn".into(),
                "main:app".into(),
                "--host".into(),
                "{host}".into(),
                "--port".into(),
                "{port}".into(),
            ],
            cwd: String::new(),
            port: Some(8000),
            build: Vec::new(),
            install: Vec::new(),
            setup: Vec::new(),
            install_from: Vec::new(),
            ready: Ready::Port(8000),
            watch: Vec::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
            frames: None,
            requests: Vec::new(),
            calls: Default::default(),
            database: Default::default(),
            audit: None,
            preset: None,
            path: Vec::new(),
            tools: Vec::new(),
            compose: None,
            migrations: None,
            tests: None,
        };
        let app = App {
            key: "pricing".into(),
            name: "Pricing".into(),
            icon: None,
            nerd_icon: None,
            kind: AppKind::Command(Box::new(command)),
            tests: Vec::new(),
            migrations: None,
            env: vec![("BASE_URL".into(), "http://{host}:{port}".into())],
            depends_on: Vec::new(),
            wait_for: Vec::new(),
            health: crate::profile::Health::default(),
            restart_on_crash: false,
            log_file: None,
            enabled: true,
        };
        let moved = in_slot(&app, Slot::numbered(2));
        let command = moved.command().unwrap();
        assert_eq!((command.port, &command.ready), (Some(8200), &Ready::Port(8200)));
        assert_eq!(command.run[3], "wt2.localhost");
        assert_eq!(moved.env[0].1, "http://wt2.localhost:{port}", "{{port}} is filled in as it starts");
        assert!(takes_port(command, &moved.env));
        assert_eq!(in_slot(&app, Slot::MAIN).command().unwrap().run[3], "localhost");
    }
}
