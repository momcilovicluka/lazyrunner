//! This lazyrunner's slot (#36, [`crate::run::slots`]): on a linked worktree it leases one as it opens (the main
//! checkout is slot 0), and from then on every app's port is its moved one - what [`Controller::port`] says, so every
//! view, probe and conflict follows. Each app starts with what moves it ([`Controller::with_slot`]): its address or its
//! dev server's flags, the port map, and the overrides that move its config's calls to the others; a .NET app gets
//! lazyrunner's hosting startup, which moves its own calls and translates the origins its CORS sees. An app lazyrunner
//! can't move keeps its port and doesn't start here: the startup checklist says why.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::Controller;
use crate::apptypes::{self, ModeKind};
use crate::output::Hue;
use crate::profile::{App, AppKind};
use crate::run::port_map::{self, PortMap};
use crate::run::slots::{self, Slot};
use crate::run::tools::ServerCommand;

/// The files a .NET app's settings are in (`appsettings.json` first, then the others over it).
const SETTINGS_PREFIX: &str = "appsettings";
const SETTINGS_BASE: &str = "appsettings.json";
const JSON_EXTENSION: &str = ".json";
/// The `.env` files a dev server reads in development, the later ones over the earlier.
const ENV_FILES: [&str; 4] = [".env", ".env.local", ".env.development", ".env.development.local"];
/// An Angular app's environment files: TypeScript, read at build time - no variable overrides them.
const ENVIRONMENT_PREFIX: &str = "environment";
const ENVIRONMENT_EXTENSION: &str = ".ts";
const ENVIRONMENT_DEPTH: usize = 4;
/// Folders an environment file isn't in.
const NOT_SOURCE: [&str; 6] = ["node_modules", "dist", ".angular", ".git", ".nx", "coverage"];
/// The files whose code can fix a .NET app's address, and what says it does.
const STARTUP_FILES: [&str; 2] = ["Program.cs", "Startup.cs"];
static ADDRESS_IN_CODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\.UseUrls\s*\(|\.Listen(?:Localhost|AnyIP)?\s*\(\s*(?:\d|IPAddress)|\bapp\.Run(?:Async)?\s*\(\s*"https?://"#)
        .expect("a valid pattern")
});
/// The compose file a compose app names when it names none.
const COMPOSE_FILE: &str = "docker-compose.yml";

/// The slot this lazyrunner holds, or why it holds none; each app's ports and, in a slot, why one can't move.
#[derive(Debug, Default)]
pub(super) struct Slotted {
    slot: Slot,
    refused: Option<String>,
    /// Each app's own ports (a .NET app's every address's), as its profile and files say.
    own_ports: HashMap<String, Vec<u16>>,
    /// The apps whose port lazyrunner can't move, and why ("its port is fixed in Program.cs").
    fixed: HashMap<String, String>,
    /// The slots the worktrees hold, by number, with each one's folder.
    leases: Vec<(u16, String)>,
}

impl Controller {
    /// The slot this checkout runs in: its host and what its ports move by.
    pub fn slot(&self) -> Slot {
        self.slotted.slot
    }

    /// Why this worktree has no slot (every one is held): its apps don't start.
    pub fn slot_refusal(&self) -> Option<&str> {
        self.slotted.refused.as_deref()
    }

    /// The slot the worktree in `path` holds (none for the main checkout, or one that never ran here).
    pub fn slot_at(&self, path: &Path) -> Option<u16> {
        let wanted = crate::run::worktrees::normal(path);
        let held =
            self.slotted.leases.iter().find(|(_, folder)| crate::run::worktrees::normal(Path::new(folder)) == wanted);
        held.map(|(number, _)| *number)
    }

    /// Reads again which worktree holds which slot.
    pub(super) fn read_leases(&mut self) {
        self.slotted.leases = slots::held(&self.config_file.path);
    }

    /// The port an app's profile and files give it, before its slot moves it.
    pub fn base_port(&self, key: &str) -> Option<u16> {
        self.ports.get(key).copied().flatten()
    }

    /// In a slot, why app `key`'s port can't move ("its port is fixed in Program.cs"); it doesn't start there.
    pub fn fixed_port(&self, key: &str) -> Option<&str> {
        self.slot().moved().then(|| self.slotted.fixed.get(key).map(String::as_str)).flatten()
    }

    /// Whether app `key`'s ports move: in a slot, unless they can't.
    pub(super) fn moves(&self, key: &str) -> bool {
        self.slot().moved() && !self.slotted.fixed.contains_key(key)
    }

    /// `port` in a browser: on this slot's host, so its cookies are its own.
    pub fn browser_url(&self, port: u16) -> String {
        format!("http://{}:{port}", self.slot().host())
    }

    /// The moves of this slot: each app's ports, moved (none in the main checkout).
    pub fn port_moves(&self) -> PortMap {
        let mut moves: Vec<(u16, u16)> = Vec::new();
        for app in self.apps.iter().filter(|app| self.moves(&app.key)) {
            for &port in self.slotted.own_ports.get(&app.key).into_iter().flatten() {
                if let Some(to) = self.slot().shift(port).filter(|_| !moves.iter().any(|(from, _)| *from == port)) {
                    moves.push((port, to));
                }
            }
        }
        let pages = self
            .apps
            .iter()
            .filter(|app| matches!(app.kind, AppKind::Npm { .. }))
            .flat_map(|app| self.slotted.own_ports.get(&app.key).into_iter().flatten().copied())
            .collect();
        PortMap { host: self.slot().host(), moves, pages }
    }

    /// On a linked worktree, its slot: the one it leased, else the lowest free one, leased now. The main checkout is
    /// slot 0.
    pub(super) fn take_slot(&mut self) {
        self.slotted.slot = Slot::MAIN;
        self.slotted.refused = None;
        self.find_own_ports();
        if !self.in_linked_worktree() {
            return;
        }
        let ports: Vec<u16> = self
            .apps
            .iter()
            .filter(|app| !self.slotted.fixed.contains_key(&app.key))
            .flat_map(|app| self.slotted.own_ports.get(&app.key).cloned().unwrap_or_default())
            .collect();
        let (config, root) = (self.config.clone(), self.root.clone());
        let frees = |number: u16| {
            let offset = slots::offset(&config, &root, number);
            ports.iter().all(|port| port.checked_add(offset).is_some_and(slots::bindable))
        };
        let leased = slots::lease(&self.config_file.path, &root, slots::count(&config), frees);
        self.read_leases();
        match leased {
            Ok(number) => {
                let slot = Slot { number, offset: slots::offset(&config, &root, number) };
                self.slotted.slot = slot;
                let name = slot.name().unwrap_or_default();
                let said = format!("This worktree runs in {name}: http://{} · ports +{}", slot.host(), slot.offset);
                self.add_log(said, Hue::Cyan);
                self.want_slot_hooks();
            }
            Err(why) => {
                self.add_log(format!("✗ This worktree's apps can't start: {why}"), Hue::Red);
                self.slotted.refused = Some(why);
            }
        }
    }

    /// Each app's own ports and, on a linked worktree, whether lazyrunner can move them (as the profile, the launch
    /// profile or the script now say).
    pub(super) fn find_own_ports(&mut self) {
        let linked = self.in_linked_worktree();
        let mut own_ports = HashMap::new();
        let mut fixed = HashMap::new();
        for app in &self.apps {
            own_ports.insert(app.key.clone(), self.own_ports_of(app));
            if let Some(why) = self.fixed_reason(app).filter(|_| linked) {
                fixed.insert(app.key.clone(), why);
            }
        }
        (self.slotted.own_ports, self.slotted.fixed) = (own_ports, fixed);
    }

    /// An app's ports: a .NET app's every address's (http and https), else its one.
    fn own_ports_of(&self, app: &App) -> Vec<u16> {
        let urls = apptypes::launch_profile(&self.root, app).map(|(_, _, profile)| application_url(&profile));
        match urls.map(|urls| slots::url_ports(&urls)).filter(|ports| !ports.is_empty()) {
            Some(ports) => ports,
            None => self.base_port(&app.key).into_iter().collect(),
        }
    }

    /// Why lazyrunner can't move an app's port, if it can't.
    fn fixed_reason(&self, app: &App) -> Option<String> {
        self.base_port(&app.key)?;
        match &app.kind {
            AppKind::Dotnet { project, .. } => {
                let dir = self.root.join(project).parent().map(Path::to_path_buf)?;
                let file = STARTUP_FILES.iter().find(|file| {
                    std::fs::read_to_string(dir.join(file)).is_ok_and(|code| ADDRESS_IN_CODE.is_match(&code))
                })?;
                Some(format!("its port is fixed in {file}"))
            }
            AppKind::Npm { .. } => {
                let mode = self.mode(&app.key).filter(|mode| mode.kind == ModeKind::Serve)?;
                let script = apptypes::script_text(&self.root, app, &mode.script).unwrap_or_default();
                if slots::sets_own_port(&script) {
                    return Some(format!("its port is fixed in package.json (npm run {}: {script})", mode.script));
                }
                slots::dev_server(&script).is_none().then(|| {
                    format!(
                        "lazyrunner doesn't know how to move its dev server (package.json, npm run {}: {script})",
                        mode.script
                    )
                })
            }
            AppKind::Command(command) => match &command.compose {
                Some(compose) => {
                    Some(format!("its port is fixed in {}", compose.file.as_deref().unwrap_or(COMPOSE_FILE)))
                }
                None if !slots::takes_port(command, &app.env) => {
                    let profile = self.project.path.file_name().map(|name| name.to_string_lossy().into_owned());
                    let profile = profile.unwrap_or_default();
                    Some(format!("its port is fixed in {profile} (no {{port}} in its run or env)"))
                }
                None => None,
            },
        }
    }

    /// In a slot, the .NET apps need lazyrunner's hosting startup: built once, or taken as it's built already.
    fn want_slot_hooks(&mut self) {
        let wanted: Vec<(String, String)> = self
            .apps
            .iter()
            .filter(|app| self.moves(&app.key))
            .filter_map(|app| match &app.kind {
                AppKind::Dotnet { project, .. } => {
                    Some((app.key.clone(), crate::run::faults::target_framework(&self.root.join(project))))
                }
                _ => None,
            })
            .collect();
        for (key, framework) in wanted {
            self.want_hook(&key, &framework);
        }
    }

    /// The apps but those that can't move in this slot: they don't start, and the log says why. With no slot at all,
    /// none.
    pub(super) fn without_fixed_ports(&mut self, keys: Vec<String>) -> Vec<String> {
        if let Some(why) = self.slot_refusal().map(str::to_string) {
            self.add_log(format!("✗ Nothing starts in this worktree: {why}"), Hue::Red);
            return Vec::new();
        }
        let name = self.slot().name().unwrap_or_default();
        let mut starting = Vec::new();
        for key in keys {
            match self.fixed_port(&key).map(str::to_string) {
                Some(why) => {
                    let app = self.app_title(&key);
                    self.add_log(format!("✗ {app} doesn't start in {name}: it can't run twice - {why}"), Hue::Yellow);
                }
                None => starting.push(key),
            }
        }
        starting
    }

    /// `command` as app `key` starts in this slot: the port map; its moved address (a .NET app's `--urls`) or its dev
    /// server's flags; its profile env and config naming the other apps' ports moved (the start sheet's overrides
    /// still win). As it was in the main checkout.
    pub(super) fn with_slot(&self, key: &str, mut command: ServerCommand) -> ServerCommand {
        let Some(app) = self.app(key).filter(|_| self.slot().moved()) else { return command };
        let map = self.port_moves();
        if map.is_empty() {
            return command;
        }
        let moves = self.moves(key);
        for (_, value) in command.spec.env.iter_mut().filter(|_| moves) {
            if let Some(moved) = value.to_str().and_then(|text| map.rewrite(text)) {
                *value = moved.into();
            }
        }
        command.spec.env.push((OsString::from(port_map::ENV), OsString::from(map.env_value())));
        if !moves {
            return command;
        }
        let overrides = self.slot_overrides(app, &map);
        match &app.kind {
            AppKind::Dotnet { .. } => self.move_dotnet(app, &mut command, &overrides),
            AppKind::Npm { .. } => self.move_dev_server(app, &mut command, overrides),
            AppKind::Command(_) => {}
        }
        command
    }

    /// A .NET app on its moved addresses (`--urls`, which wins over its launch profile's), its config's overrides as
    /// `-e` before its own arguments.
    fn move_dotnet(&self, app: &App, command: &mut ServerCommand, overrides: &[(String, String)]) {
        let urls = apptypes::launch_profile(&self.root, app)
            .and_then(|(_, _, profile)| slots::dotnet_urls(&application_url(&profile), self.slot()));
        let at = command.spec.args.iter().position(|arg| arg == "--").unwrap_or(command.spec.args.len());
        let flags = overrides.iter().flat_map(|(name, value)| [OsString::from("-e"), format!("{name}={value}").into()]);
        command.spec.args.splice(at..at, flags);
        if let Some(urls) = urls {
            command.spec.args.extend([OsString::from("--urls"), OsString::from(&urls)]);
            command.label = format!("{} · --urls {urls}", command.label);
        }
    }

    /// A dev server on its moved port - its own flags after npm's `--`, or its variable - its `.env` files' overrides
    /// in its environment.
    fn move_dev_server(&self, app: &App, command: &mut ServerCommand, overrides: Vec<(String, String)>) {
        let script = command.script.as_deref().and_then(|script| apptypes::script_text(&self.root, app, script));
        let server = script.as_deref().and_then(slots::dev_server);
        if let (Some(server), Some(port)) = (server, self.port(&app.key)) {
            let (flags, vars) = slots::dev_server_moves(server, port);
            if !flags.is_empty() {
                command.label = format!("{} -- {}", command.label, flags.join(" "));
                command.spec.args.push("--".into());
                command.spec.args.extend(flags.into_iter().map(OsString::from));
            }
            command.spec.env.extend(vars.into_iter().map(|(name, value)| (name.into(), value.into())));
        }
        command.spec.env.extend(overrides.into_iter().map(|(name, value)| (name.into(), value.into())));
    }

    /// What app `key`'s config names of the other apps' ports, moved: a .NET app's settings by their key's path, an
    /// npm app's `.env` variables - not those the start sheet overrides already.
    pub fn slot_overrides(&self, app: &App, map: &PortMap) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = match &app.kind {
            AppKind::Dotnet { project, .. } => {
                let dir = self.root.join(project).parent().map(Path::to_path_buf).unwrap_or_default();
                settings_files(&dir)
                    .iter()
                    .filter_map(|file| read_settings(file))
                    .flat_map(|settings| port_map::dotnet_overrides(&settings, map))
                    .collect()
            }
            AppKind::Npm { dir, .. } => ENV_FILES
                .iter()
                .filter_map(|file| std::fs::read_to_string(self.root.join(dir).join(file)).ok())
                .flat_map(|text| port_map::env_file_overrides(&text, map))
                .collect(),
            AppKind::Command(_) => Vec::new(),
        };
        let mut merged: Vec<(String, String)> = Vec::new();
        for (name, value) in found.drain(..) {
            merged.retain(|(each, _)| !each.eq_ignore_ascii_case(&name));
            merged.push((name, value));
        }
        let own = self.env_overrides(&app.key);
        merged.retain(|(name, _)| !own.iter().any(|found| found.name.eq_ignore_ascii_case(name)));
        merged
    }

    /// What the startup checklist says about each app in this slot: one that can't run twice, a sign-in to register,
    /// an environment file no variable moves. Nothing in the main checkout.
    pub fn slot_notes(&self) -> Vec<(String, String)> {
        if !self.slot().moved() {
            return Vec::new();
        }
        let map = self.port_moves();
        let mut notes = Vec::new();
        for app in &self.apps {
            if let Some(why) = self.fixed_port(&app.key) {
                let note = format!("{} - {why}; it doesn't start here", crate::run::checks::SLOT_FIXED);
                notes.push((app.name.clone(), note));
                continue;
            }
            notes.extend(self.sign_in_notes(app).into_iter().map(|note| (app.name.clone(), note)));
            if let Some(note) = self.environment_note(app, &map) {
                notes.push((app.name.clone(), note));
            }
        }
        notes
    }

    /// A .NET app's OIDC sign-ins: the redirect each would need registered for this slot.
    fn sign_in_notes(&self, app: &App) -> Vec<String> {
        let AppKind::Dotnet { project, .. } = &app.kind else { return Vec::new() };
        let Some(port) = self.port(&app.key) else { return Vec::new() };
        let dir = self.root.join(project).parent().map(Path::to_path_buf).unwrap_or_default();
        let mut callbacks: Vec<String> = Vec::new();
        for callback in settings_files(&dir)
            .iter()
            .filter_map(|file| read_settings(file))
            .flat_map(|settings| port_map::oidc_callbacks(&settings))
        {
            if !callbacks.contains(&callback) {
                callbacks.push(callback);
            }
        }
        callbacks
            .into_iter()
            .map(|callback| {
                format!(
                    "its sign-in (OIDC) comes back to {}{callback}: register that redirect with the identity provider, \
                     or sign in on the main checkout - cookies are per host",
                    self.browser_url(port)
                )
            })
            .collect()
    }

    /// An npm app's `environment*.ts` naming the other apps' ports: no variable overrides it, so the browser's and
    /// Node's hooks move those calls as they go.
    fn environment_note(&self, app: &App, map: &PortMap) -> Option<String> {
        let AppKind::Npm { dir, .. } = &app.kind else { return None };
        let mut named: Vec<(String, Vec<u16>)> = Vec::new();
        environment_files(&self.root.join(dir), 0, &mut |path, text| {
            let ports = map.mentions(text);
            if !ports.is_empty() {
                let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                named.push((name, ports));
            }
        });
        let (file, ports) = named.into_iter().next()?;
        let ports: Vec<String> = ports.iter().map(|port| format!("localhost:{port}")).collect();
        Some(format!(
            "{file} names {} - no variable overrides it: the browser's and Node's hooks move those calls (not code that \
             reads it on the server another way)",
            ports.join(", ")
        ))
    }
}

/// A launch profile's `applicationUrl` (every address, `;` between them).
fn application_url(profile: &serde_json::Value) -> String {
    crate::json::text(crate::json::field(profile, "applicationUrl"))
}

/// A .NET app's settings files in `dir`: `appsettings.json`, then the others by name.
fn settings_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<String> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            let lower = name.to_lowercase();
            lower.starts_with(SETTINGS_PREFIX) && lower.ends_with(JSON_EXTENSION)
        })
        .collect();
    files.sort_by_key(|name| (!name.eq_ignore_ascii_case(SETTINGS_BASE), name.to_lowercase()));
    files.into_iter().map(|name| dir.join(name)).collect()
}

/// A settings file as JSON (comments and trailing commas allowed).
fn read_settings(file: &Path) -> Option<serde_json::Value> {
    let text = crate::json::read_text(file).ok()?;
    serde_json::from_str(&crate::run::secrets::strip_jsonc(&text)).ok()
}

/// Each `environment*.ts` under `dir`, with its text.
fn environment_files(dir: &Path, depth: usize, each: &mut dyn FnMut(&Path, &str)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().to_lowercase());
        if path.is_dir() {
            if depth < ENVIRONMENT_DEPTH && !NOT_SOURCE.iter().any(|skip| name.eq_ignore_ascii_case(skip)) {
                environment_files(&path, depth + 1, each);
            }
        } else if name.starts_with(ENVIRONMENT_PREFIX)
            && name.ends_with(ENVIRONMENT_EXTENSION)
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            each(&path, &text);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::Path;

    use serde_json::json;

    use super::super::tests::controller;
    use crate::run::port_map;
    use crate::run::slots::{self, PORT_STEP};
    use crate::testing::{BILLING_PORT, ORDERS_PORT, SHOP_PORT, TempDir, write};

    fn git(dir: &Path, args: &[&str]) {
        let done =
            std::process::Command::new("git").current_dir(dir).args(["-c", "core.autocrlf=false"]).args(args).output();
        assert!(done.is_ok_and(|done| done.status.success()), "git {args:?}");
    }

    fn env_of(command: &crate::run::tools::ServerCommand, name: &str) -> Option<String> {
        let name = OsString::from(name);
        command.spec.env.iter().find(|(each, _)| *each == name).map(|(_, value)| value.to_string_lossy().into_owned())
    }

    fn args_of(command: &crate::run::tools::ServerCommand) -> Vec<String> {
        command.spec.args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect()
    }

    #[tokio::test]
    async fn a_linked_worktree_takes_a_slot_and_its_apps_start_on_their_moved_ports() {
        let temp = TempDir::new("slot-moves");
        let (mut controller, _events) = controller(&temp, json!({}));
        let main = controller.root.clone();
        let orders_settings = main.join("services").join("Orders").join("appsettings.json");
        write(&orders_settings, &format!("{{ \"Billing\": {{ \"Url\": \"http://localhost:{BILLING_PORT}/\" }} }}"));
        git(&main, &["add", "-A"]);
        let who = ["-c", "user.name=tests", "-c", "user.email=tests@localhost", "-c", "commit.gpgsign=false"];
        git(&main, &[&who[..], &["commit", "-q", "-m", "settings"]].concat());
        let main_command = controller.server_command("orders").unwrap();
        assert_eq!((controller.slot().number, controller.port("orders")), (0, Some(ORDERS_PORT)));
        assert!(!args_of(&main_command).contains(&"--urls".to_string()), "the main checkout runs as it always did");
        assert_eq!(env_of(&main_command, port_map::ENV), None);

        let fix = temp.join("wt-fix");
        git(&main, &["worktree", "add", "-q", "-b", "fix", &fix.display().to_string()]);
        controller.set_root(&fix);
        assert_eq!(controller.slot().number, 1);
        assert_eq!(controller.port("orders"), Some(ORDERS_PORT + PORT_STEP));
        assert_eq!(controller.base_port("orders"), Some(ORDERS_PORT));
        assert_eq!(slots::held(&controller.config_file.path), vec![(1, crate::run::worktrees::normal(&fix))]);
        assert_eq!(controller.slot_at(&fix), Some(1));

        let command = controller.server_command("orders").unwrap();
        let args = args_of(&command);
        let urls = args.iter().position(|arg| arg == "--urls").map(|at| args[at + 1].clone());
        assert_eq!(urls, Some(format!("http://127.0.0.1:{}", ORDERS_PORT + PORT_STEP)));
        let map = env_of(&command, port_map::ENV).unwrap_or_default();
        assert!(map.contains(&format!("localhost:{BILLING_PORT}=wt1.localhost:{}", BILLING_PORT + PORT_STEP)), "{map}");
        let moved = format!("Billing__Url=http://127.0.0.1:{}/", BILLING_PORT + PORT_STEP);
        let before_own = args.iter().position(|arg| arg == "--").unwrap_or(args.len());
        assert!(
            args[..before_own].contains(&moved),
            "its config's call to the billing API moves onto 127.0.0.1: {args:?}"
        );
    }

    #[tokio::test]
    async fn an_app_whose_port_cant_move_doesnt_start_in_a_slot_and_the_checklist_says_why() {
        let temp = TempDir::new("slot-fixed");
        let (mut controller, _events) = controller(&temp, json!({}));
        let main = controller.root.clone();
        let fix = temp.join("wt-fixed");
        git(&main, &["worktree", "add", "-q", "-b", "fixed", &fix.display().to_string()]);
        controller.set_root(&fix);
        assert_eq!(controller.port("shop"), Some(SHOP_PORT), "its script names its port: it stays");
        let why = controller.fixed_port("shop").unwrap_or_default().to_string();
        assert!(why.contains("package.json"), "{why}");
        assert!(controller.without_fixed_ports(vec!["shop".into(), "orders".into()]) == vec!["orders".to_string()]);
        let notes = controller.slot_notes();
        assert!(notes.iter().any(|(app, note)| app == "Shop" && note.starts_with("can't run twice")), "{notes:?}");
        assert!(controller.log.back().is_some_and(|entry| entry.text.contains("can't run twice")));
    }

    #[tokio::test]
    async fn with_every_slot_held_a_worktree_gets_none_and_names_who_holds_them() {
        let temp = TempDir::new("slot-full");
        let (mut controller, _events) = controller(&temp, json!({ "worktreeSlots": 1 }));
        let main = controller.root.clone();
        let (first, second) = (temp.join("wt-first"), temp.join("wt-second"));
        for (folder, branch) in [(&first, "first"), (&second, "second")] {
            git(&main, &["worktree", "add", "-q", "-b", branch, &folder.display().to_string()]);
        }
        controller.set_root(&first);
        assert_eq!(controller.slot().number, 1);
        controller.set_root(&second);
        assert_eq!(controller.slot().number, 0);
        let why = controller.slot_refusal().unwrap_or_default().to_string();
        assert!(why.contains("wt1 by") && why.contains("wt-first"), "{why}");
        assert!(controller.without_fixed_ports(vec!["orders".into()]).is_empty(), "nothing starts");
        assert!(slots::release(&controller.config_file.path, &first).unwrap(), "Del frees it");
        controller.set_root(&second);
        assert_eq!(controller.slot().number, 1, "and the next worktree takes it");
    }
}
