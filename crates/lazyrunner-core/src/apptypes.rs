//! App types: the one place that knows what a dotnet, an npm or a command app is. Everything else asks about a
//! trait (`app.traits().builds`) or calls a function here, so a new type is a new entry plus its commands. A language
//! (`"type": "python"`) is no entry here: it's a command app with its preset ([`crate::profile::preset`]), and
//! [`language`] says which.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::json::{self, field, field_ci, has_key_ci, keys, truthy};
use crate::profile::{App, AppKind, Command, Ready, TYPE_COMMAND, TYPE_COMPOSE, TYPE_DOTNET, TYPE_NPM, Variant, join};
use crate::profiletools::{Problem, Severity};

/// What a type of app does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Traits {
    /// Its type in the profile (`"type"`).
    pub name: &'static str,
    /// Built before it starts (dotnet build, a command app's build), one build at a time, skipped when nothing
    /// changed.
    pub builds: bool,
    /// Reads the user secrets: restarts when the database is switched.
    pub uses_secrets: bool,
    /// Its log has one line per request (the req/s sparkline): a .NET app's, a command app's with `requests`.
    pub counts_requests: bool,
    /// Indented lines continue the previous log entry.
    pub indented_logs: bool,
    /// Has packages to install: npm ci with its package-lock.json, a command app's install.
    pub installs: bool,
    /// Runs one of the profile's variants, picked by which script package.json has.
    pub variants: bool,
    /// Rebuilds by itself, so a branch change or code change doesn't restart it.
    pub watches_own_files: bool,
    /// Red and yellow lines count as errors and warnings (no log levels).
    pub colors_errors: bool,
    /// What the frontend settings ("frontend", "stopFrontendOnStop") apply to.
    pub frontend: bool,
    /// Shown while it starts.
    pub start_verb: &'static str,
}

const DOTNET: Traits = Traits {
    name: TYPE_DOTNET,
    builds: true,
    uses_secrets: true,
    counts_requests: true,
    indented_logs: true,
    installs: false,
    variants: false,
    watches_own_files: false,
    colors_errors: false,
    frontend: false,
    start_verb: "starting",
};
const NPM: Traits = Traits {
    name: TYPE_NPM,
    builds: false,
    uses_secrets: false,
    counts_requests: false,
    indented_logs: false,
    installs: true,
    variants: true,
    watches_own_files: true,
    colors_errors: true,
    frontend: true,
    start_verb: "compiling",
};
/// A command app builds when it has a build, installs when it has an install, and counts its requests when it says
/// how it logs one.
const COMMAND: Traits = Traits {
    name: TYPE_COMMAND,
    builds: false,
    uses_secrets: false,
    counts_requests: false,
    indented_logs: false,
    installs: false,
    variants: false,
    watches_own_files: false,
    colors_errors: true,
    frontend: false,
    start_verb: "starting",
};

impl App {
    pub fn traits(&self) -> Traits {
        match &self.kind {
            AppKind::Dotnet { .. } => DOTNET,
            AppKind::Npm { .. } => NPM,
            AppKind::Command(command) => Traits {
                name: if command.compose.is_some() { TYPE_COMPOSE } else { TYPE_COMMAND },
                builds: !command.build.is_empty(),
                installs: !command.install.is_empty(),
                counts_requests: !command.requests.is_empty(),
                ..COMMAND
            },
        }
    }

    pub fn is_dotnet(&self) -> bool {
        matches!(self.kind, AppKind::Dotnet { .. })
    }

    pub fn command(&self) -> Option<&Command> {
        match &self.kind {
            AppKind::Command(command) => Some(command),
            _ => None,
        }
    }
}

/// The languages lazyrunner knows a command app by.
pub const PYTHON: &str = "python";
pub const GO: &str = "go";
pub const RUST: &str = "rust";
pub const NODE: &str = "node";
pub const JAVA: &str = "java";
/// The programs that say what a command app is written in.
const LANGUAGE_PROGRAMS: [(&str, &[&str]); 5] = [
    (JAVA, &["java", "mvn", "mvnw", "gradle", "gradlew"]),
    (
        PYTHON,
        &[
            "python",
            "python3",
            "py",
            "uv",
            "uvicorn",
            "gunicorn",
            "hypercorn",
            "flask",
            "fastapi",
            "poetry",
            "django-admin",
        ],
    ),
    (GO, &["go", "air"]),
    (RUST, &["cargo"]),
    (NODE, &["node", "npm", "npx", "pnpm", "yarn", "bun", "tsx", "nodemon"]),
];

/// What a command app is written in: its preset's language, else its program's (`.venv/Scripts/python.exe`).
pub fn language(app: &App) -> Option<&'static str> {
    let command = app.command().filter(|command| command.compose.is_none())?;
    let known = |name: &str| {
        LANGUAGE_PROGRAMS.iter().map(|(language, _)| *language).find(|language| language.eq_ignore_ascii_case(name))
    };
    if let Some(language) = command.preset.as_deref().and_then(known) {
        return Some(language);
    }
    let program = command.run.first().and_then(|program| Path::new(program).file_stem())?;
    let program = program.to_string_lossy().to_lowercase();
    LANGUAGE_PROGRAMS.iter().find(|(_, programs)| programs.contains(&program.as_str())).map(|(language, _)| *language)
}

/// A command app's port: its own, else the one `ready` waits for.
pub fn command_port(command: &Command) -> Option<u16> {
    command.port.or(match command.ready {
        Ready::Port(port) => Some(port),
        _ => None,
    })
}

/// An app's own settings on this machine that override its profile's (#115).
const ENABLED: &str = "enabled";
const LAUNCH_PROFILE: &str = "launchProfile";
const RESTART: &str = "restart";

pub(crate) fn app_setting<'a>(config: &'a Value, key: &str, setting: &str) -> &'a Value {
    field_ci(field(config, "apps"), key).map_or(&Value::Null, |app| field(app, setting))
}

/// Whether `key` is one of `apps` (keys are compared ignoring case, as people type them).
fn has_app(apps: &[App], key: &str) -> bool {
    apps.iter().any(|app| app.key.eq_ignore_ascii_case(key))
}

/// The column's level filter (`f`): `"apps": { "<key>": { "filter": "errors" } }`; all lines without one.
pub fn level_filter(config: &Value, key: &str) -> crate::output::LevelFilter {
    crate::output::LevelFilter::from_key(app_setting(config, key, "filter").as_str().unwrap_or_default())
}

/// How the column shows its output (`v`): `"columnViews": { "<key>": "parsed" }`, else `"columnView"` - the view a
/// column starts with until `v` picks one for it - else raw.
pub fn column_view(config: &Value, key: &str) -> crate::output::ColumnView {
    let read = |value: &Value| value.as_str().and_then(crate::output::ColumnView::from_key);
    let own = field_ci(field(config, "columnViews"), key).and_then(read);
    own.or_else(|| read(field(config, "columnView"))).unwrap_or_default()
}

/// Whether the app runs on this machine: `"apps": { "<key>": { "enabled": false } }` turns one off (and `true` one
/// the profile leaves out), the profile's `"enabled": false` leaves one out, and `"frontend": false` every frontend.
pub fn is_enabled(config: &Value, app: &App) -> bool {
    let setting = app_setting(config, &app.key, ENABLED);
    if !setting.is_null() {
        return truthy(setting);
    }
    if !app.enabled {
        return false;
    }
    if app.traits().frontend {
        return truthy(field(config, "frontend"));
    }
    true
}

/// The app as this machine runs it: its own launch profile (`"apps": { "<key>": { "launchProfile": … } }`) and
/// restart (`"restart"`) over the profile's (#115).
pub fn with_own_settings(config: &Value, app: &App) -> App {
    let mut app = app.clone();
    if let (AppKind::Dotnet { launch_profile, .. }, Some(own)) =
        (&mut app.kind, app_setting(config, &app.key, LAUNCH_PROFILE).as_str().filter(|own| !own.is_empty()))
    {
        *launch_profile = own.to_string();
    }
    if let Some(restart) = app_setting(config, &app.key, RESTART).as_str() {
        app.restart_on_crash = restart == crate::profile::RESTART_ON_CRASH;
    }
    app
}

/// Whether Stop all / Restart all include the app: `"apps": { "<key>": { "includeInAll": false } }`, else the
/// frontend setting for frontends (stopFrontendOnStop), else yes.
pub fn in_stop_all(config: &Value, app: &App) -> bool {
    let setting = app_setting(config, &app.key, "includeInAll");
    if !setting.is_null() {
        return truthy(setting);
    }
    if app.traits().frontend {
        return crate::config::Toggle::StopFrontendOnStop.read(config);
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeKind {
    Serve,
    Build,
}

/// How an npm app runs on this checkout: the variant that applies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mode {
    pub kind: ModeKind,
    pub script: String,
    pub port: Option<u16>,
    pub label: String,
    pub served_by: Option<String>,
    pub ready_file: Option<String>,
}

static SCRIPT_PORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)--port[= ](\d+)").expect("a valid pattern"));

fn package_path(dir: &str) -> String {
    join(dir, "package.json")
}

fn scripts_of(package: &Value) -> Value {
    let scripts = field(package, "scripts");
    if truthy(scripts) { scripts.clone() } else { Value::Object(Default::default()) }
}

fn selector(variant: &Variant) -> &str {
    variant.when.as_deref().unwrap_or(&variant.script)
}

/// The variant this checkout runs: the first whose `when` script is in its package.json (one without `when` needs
/// just its own script there), skipping a watch build whose server isn't among `active`. A dev server's port comes
/// from `--port` in its script when it has one.
pub fn mode(root: &Path, app: &App, active: &[App]) -> Option<Mode> {
    let AppKind::Npm { dir, variants } = &app.kind else { return None };
    let package = json::read(&root.join(package_path(dir)))?;
    let scripts = scripts_of(&package);
    for variant in variants {
        if !has_key_ci(&scripts, selector(variant)) {
            continue;
        }
        if variant.served_by.as_ref().is_some_and(|server| !has_app(active, server)) {
            continue;
        }
        let port = variant.port.map(|port| {
            let script = field_ci(&scripts, &variant.script).map(json::text).unwrap_or_default();
            SCRIPT_PORT.captures(&script).and_then(|found| found[1].parse().ok()).unwrap_or(port)
        });
        return Some(Mode {
            kind: if variant.port.is_some() { ModeKind::Serve } else { ModeKind::Build },
            script: variant.script.clone(),
            port,
            label: variant.label.clone(),
            served_by: variant.served_by.clone(),
            ready_file: variant.ready_file.clone(),
        });
    }
    None
}

/// What an npm app's `script` runs, as its package.json says on this checkout.
pub fn script_text(root: &Path, app: &App, script: &str) -> Option<String> {
    let AppKind::Npm { dir, .. } = &app.kind else { return None };
    let package = json::read(&root.join(package_path(dir)))?;
    field_ci(&scripts_of(&package), script).map(json::text)
}

/// Why an app has no variant on this checkout, for the log.
pub fn no_mode_reason(root: &Path, app: &App, active: &[App]) -> String {
    let AppKind::Npm { dir, variants } = &app.kind else { return String::new() };
    let package = package_path(dir);
    if !root.join(&package).exists() {
        return format!("{package} is missing");
    }
    let scripts: Vec<&str> = variants.iter().map(selector).collect();
    let what = match scripts.as_slice() {
        [one] => format!("has no {one}"),
        [a, b] => format!("has neither {a} nor {b}"),
        _ => format!("has none of {}", scripts.join(", ")),
    };
    let off = variants.iter().find(|variant| variant.served_by.as_ref().is_some_and(|server| !has_app(active, server)));
    let served = off.map_or(String::new(), |variant| {
        let server = variant.served_by.as_deref().unwrap_or_default();
        format!(", or {server}, which would serve {}, is turned off in lazyrunner.config.json", variant.script)
    });
    format!("{package} {what}{served}")
}

/// The launch settings file of a dotnet project, relative to the repo root.
fn launch_settings_path(project: &str) -> String {
    let dir = Path::new(project).parent().map_or(String::new(), |dir| dir.display().to_string());
    join(&join(&dir, "Properties"), "launchSettings.json")
}

/// A .NET app's launch profile: its launchSettings.json, its name there, and what it sets.
pub fn launch_profile(root: &Path, app: &App) -> Option<(PathBuf, String, Value)> {
    let AppKind::Dotnet { project, launch_profile, .. } = &app.kind else { return None };
    let file = root.join(launch_settings_path(project));
    let settings = json::read(&file)?;
    let profiles = field(&settings, "profiles").as_object()?;
    let (name, profile) = profiles.iter().find(|(name, _)| name.eq_ignore_ascii_case(launch_profile))?;
    Some((file, name.clone(), profile.clone()))
}

/// A .NET app's launch profiles `dotnet run` can run (`"commandName": "Project"`), with their first URL.
pub fn launch_profiles(root: &Path, app: &App) -> Vec<(String, Option<String>)> {
    let AppKind::Dotnet { project, .. } = &app.kind else { return Vec::new() };
    let Some(settings) = json::read(&root.join(launch_settings_path(project))) else { return Vec::new() };
    let Some(profiles) = field(&settings, "profiles").as_object() else { return Vec::new() };
    profiles
        .iter()
        .filter(|(_, profile)| {
            let command = json::text(field(profile, "commandName"));
            command.is_empty() || command.eq_ignore_ascii_case("project")
        })
        .map(|(name, profile)| {
            let url = field(profile, "applicationUrl").as_str().map(|urls| urls.split(';').next().unwrap_or_default());
            (name.clone(), url.map(str::to_string))
        })
        .collect()
}

/// An npm app's variants whose script its package.json has in this checkout.
pub fn available_variants(root: &Path, app: &App) -> Vec<Variant> {
    let AppKind::Npm { dir, variants } = &app.kind else { return Vec::new() };
    let Some(package) = json::read(&root.join(package_path(dir))) else { return Vec::new() };
    let scripts = scripts_of(&package);
    variants.iter().filter(|variant| has_key_ci(&scripts, &variant.script)).cloned().collect()
}

/// The port an app listens on in this checkout.
pub fn port(root: &Path, app: &App, active: &[App]) -> Option<u16> {
    match &app.kind {
        AppKind::Npm { .. } => mode(root, app, active)?.port,
        AppKind::Command(command) => command_port(command),
        AppKind::Dotnet { project, launch_profile, .. } => {
            let settings = json::read(&root.join(launch_settings_path(project)))?;
            let profile = field_ci(field(&settings, "profiles"), launch_profile)?;
            let url = json::text(field(profile, "applicationUrl"));
            url_port(url.split(';').next().unwrap_or_default())
        }
    }
}

/// The front-end framework an npm app is written with, by the packages its package.json depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Framework {
    Angular,
    React,
    Vue,
}

pub fn framework(root: &Path, app: &App) -> Option<Framework> {
    let AppKind::Npm { dir, .. } = &app.kind else { return None };
    let package = json::read(&root.join(package_path(dir)))?;
    let depends =
        |name: &str| ["dependencies", "devDependencies"].iter().any(|at| has_key_ci(field(&package, at), name));
    [("@angular/core", Framework::Angular), ("react", Framework::React), ("vue", Framework::Vue)]
        .into_iter()
        .find_map(|(name, framework)| depends(name).then_some(framework))
}

/// The port of a URL, or its scheme's default (http 80, https 443).
pub fn url_port(url: &str) -> Option<u16> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let explicit = match host_port.rsplit_once(':') {
        Some((host, port)) if !host.ends_with(']') || host.starts_with('[') => port.parse().ok(),
        _ => None,
    };
    explicit.or(match scheme.to_ascii_lowercase().as_str() {
        "http" => Some(80),
        "https" => Some(443),
        _ => None,
    })
}

static TEST_SDK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)Microsoft\.NET\.Test\.Sdk").expect("a valid pattern"));

/// Whether a .csproj is a test project (it references Microsoft.NET.Test.Sdk).
pub fn is_test_project(text: &str) -> bool {
    TEST_SDK.is_match(text)
}

/// What `lazyrunner profile check` finds about an app in a checkout, each problem naming its field.
pub fn setup_problems(root: &Path, app: &App, at: &str, active: &[App]) -> Vec<Problem> {
    let mut problems = Vec::new();
    match &app.kind {
        AppKind::Dotnet { project, launch_profile, .. } => {
            let Ok(text) = json::read_text(&root.join(project)) else {
                problems.push(Problem::new(
                    Severity::Error,
                    format!("{at}.project"),
                    format!("{project} doesn't exist"),
                ));
                return problems;
            };
            if is_test_project(&text) {
                let message = format!(
                    "{project} is a test project (it references Microsoft.NET.Test.Sdk) - lazyrunner runs apps, not tests"
                );
                problems.push(Problem::new(Severity::Warning, format!("{at}.project"), message));
            }
            let settings_file = launch_settings_path(project);
            let at = format!("{at}.launchProfile");
            let Some(settings) = json::read(&root.join(&settings_file)) else {
                let message = format!(
                    "there is no {settings_file}, so lazyrunner can't run it with a launch profile or tell its port"
                );
                problems.push(Problem::new(Severity::Error, at, message));
                return problems;
            };
            let names = keys(field(&settings, "profiles"));
            if !names.iter().any(|name| name.eq_ignore_ascii_case(launch_profile)) {
                let message = format!("'{launch_profile}' is not in {settings_file} (it has: {})", names.join(", "));
                problems.push(Problem::new(Severity::Error, at, message));
                return problems;
            }
            if port(root, app, active).is_none() {
                let message = format!(
                    "'{launch_profile}' in {settings_file} has no applicationUrl, so lazyrunner can't tell its port"
                );
                problems.push(Problem::new(Severity::Error, at, message));
            }
        }
        AppKind::Npm { dir, variants } => {
            let package = package_path(dir);
            let Some(data) = json::read(&root.join(&package)) else {
                problems.push(Problem::new(Severity::Error, format!("{at}.dir"), format!("there is no {package}")));
                return problems;
            };
            let scripts = scripts_of(&data);
            for (index, variant) in variants.iter().enumerate() {
                if let Some(when) = variant.when.as_deref().filter(|when| !has_key_ci(&scripts, when)) {
                    let message = format!(
                        "{package} has no {when} on this branch, so this variant doesn't apply here (it will where it has)"
                    );
                    problems.push(Problem::new(Severity::Info, format!("{at}.variants[{index}]"), message));
                } else if !has_key_ci(&scripts, &variant.script) {
                    let message = format!("{package} has no script '{}'", variant.script);
                    problems.push(Problem::new(Severity::Error, format!("{at}.variants[{index}].script"), message));
                }
            }
            if mode(root, app, active).is_none() {
                let message = format!(
                    "no variant applies on this branch, so lazyrunner skips it ({})",
                    no_mode_reason(root, app, active)
                );
                problems.push(Problem::new(Severity::Warning, at, message));
            }
            if !crate::run::tools::has_packages(&root.join(dir)) {
                let message = format!(
                    "{} is missing: install the packages first (i in lazyrunner runs npm ci)",
                    join(dir, "node_modules")
                );
                problems.push(Problem::new(Severity::Info, at, message));
            }
        }
        AppKind::Command(command) => command_problems(root, command, at, &mut problems),
    }
    problems
}

/// A command app: its folder is there, each of its programs can be found, and a preset is suggested when its folder
/// looks like one's.
fn command_problems(root: &Path, command: &Command, at: &str, problems: &mut Vec<Problem>) {
    if command.ready == Ready::Installed {
        let missing = crate::run::installed_seq::find().err();
        problems.extend(missing.map(|why| Problem::new(Severity::Warning, at.to_string(), why)));
        return;
    }
    let (dir, folders) = crate::run::tools::command_folders(root, command);
    if !dir.is_dir() {
        let message = format!("{} doesn't exist", command.cwd);
        problems.push(Problem::new(Severity::Error, format!("{at}.cwd"), message));
        return;
    }
    if let Some(compose) = &command.compose {
        compose_problems(&dir, compose, at, problems);
        return;
    }
    for (name, words) in [("run", &command.run), ("build", &command.build), ("install", &command.install)] {
        let Some(program) = words.first() else { continue };
        if crate::run::tools::program_path(&dir, &folders, program).is_none() {
            let hint = missing_path(command, &folders);
            let message =
                format!("{program} was not found on PATH or in its folder - install it, or name it by its path{hint}");
            problems.push(Problem::new(Severity::Warning, format!("{at}.{name}"), message));
        }
    }
    if command.preset.is_none()
        && let Some(preset) = crate::profile::preset::looks_like(&dir)
    {
        let (id, name) = (json::text(field(&preset, "id")), json::text(field(&preset, "name")));
        let message = format!(
            "it looks like a {name} project: \"type\": \"{id}\" fills in its install, its errors and stack frames, and what counts as its code"
        );
        problems.push(Problem::new(Severity::Info, at.to_string(), message));
    }
}

/// A compose app: something here can run its containers, and its compose file is there.
fn compose_problems(dir: &Path, compose: &crate::profile::Compose, at: &str, problems: &mut Vec<Problem>) {
    if !crate::run::engine::Engine::may_be_found() {
        let message = format!("no container engine found - {}", crate::run::engine::HOW_TO_GET);
        problems.push(Problem::new(Severity::Warning, at.to_string(), message));
    }
    if !compose.built_in.is_empty() {
        // lazyrunner writes their file when it opens.
        problems.extend(compose.built_in.iter().filter(|service| service.recipe.accepts_terms).map(|service| {
            let recipe = service.recipe;
            Problem::new(Severity::Info, at, format!("running {} accepts {}", recipe.name, recipe.licence))
        }));
        return;
    }
    match &compose.file {
        Some(file) if !dir.join(file).is_file() => {
            problems.push(Problem::new(Severity::Error, format!("{at}.file"), format!("{file} doesn't exist")));
        }
        None if !crate::profile::COMPOSE_FILES.iter().any(|file| dir.join(file).is_file()) => {
            let files = crate::profile::COMPOSE_FILES.join(", ");
            let message = format!("{} has no compose file ({files})", dir.display());
            problems.push(Problem::new(Severity::Error, at.to_string(), message));
        }
        _ => {}
    }
}

/// When none of a command app's `path` folders is there yet: which, and that installing makes it.
pub fn missing_path(command: &Command, folders: &[PathBuf]) -> String {
    let own: Vec<&str> = crate::run::tools::own_folders(command).into_iter().map(String::as_str).collect();
    if own.is_empty() || !folders.is_empty() {
        return String::new();
    }
    format!(" ({} isn't there yet - i installs it)", own.join(" or "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_columns_view_is_its_own_else_the_default_else_raw() {
        use crate::output::ColumnView;
        let config =
            serde_json::json!({ "columnView": "parsed", "columnViews": { "Orders": "raw", "web": "nonsense" } });
        assert_eq!(column_view(&config, "orders"), ColumnView::Raw, "its own, whatever its case");
        assert_eq!(column_view(&config, "billing"), ColumnView::Parsed, "the default for a new column");
        assert_eq!(column_view(&serde_json::json!({}), "orders"), ColumnView::Raw);
        assert_eq!(column_view(&config, "web"), ColumnView::Parsed, "one that doesn't read: the default");
    }

    #[test]
    fn a_command_apps_language_is_its_presets_else_its_programs() {
        let app = |preset: Option<&str>, run: &str| {
            let command = Command {
                run: vec![run.to_string()],
                cwd: String::new(),
                port: None,
                build: Vec::new(),
                install: Vec::new(),
                setup: Vec::new(),
                install_from: Vec::new(),
                ready: Ready::Started,
                watch: Vec::new(),
                errors: Vec::new(),
                warnings: Vec::new(),
                frames: None,
                requests: Vec::new(),
                calls: Default::default(),
                database: Default::default(),
                audit: None,
                preset: preset.map(str::to_string),
                path: Vec::new(),
                tools: Vec::new(),
                compose: None,
                migrations: None,
                tests: None,
            };
            App {
                key: "a".into(),
                name: "A".into(),
                icon: None,
                nerd_icon: None,
                kind: AppKind::Command(Box::new(command)),
                tests: Vec::new(),
                migrations: None,
                env: Vec::new(),
                depends_on: Vec::new(),
                wait_for: Vec::new(),
                health: crate::profile::Health::default(),
                restart_on_crash: false,
                log_file: None,
                enabled: true,
            }
        };
        assert_eq!(language(&app(Some("python"), "./serve.ps1")), Some(PYTHON), "its preset's");
        assert_eq!(language(&app(None, ".venv/Scripts/python.exe")), Some(PYTHON));
        assert_eq!(language(&app(None, "go")), Some(GO));
        assert_eq!(language(&app(None, "cargo")), Some(RUST));
        assert_eq!(language(&app(Some("ruby"), "npx")), Some(NODE), "an unknown preset: by its program");
        assert_eq!(language(&app(None, "azurite")), None);
        assert_eq!(language(&app(None, "./mvnw")), Some(JAVA), "a wrapper");
        assert_eq!(language(&app(Some("java"), "./gradlew")), Some(JAVA));
    }

    #[test]
    fn a_url_gives_its_port_or_the_schemes_default() {
        assert_eq!(url_port("http://localhost:47201"), Some(47201));
        assert_eq!(url_port("https://localhost:7001/swagger"), Some(7001));
        assert_eq!(url_port("http://localhost"), Some(80));
        assert_eq!(url_port("https://example.test/a"), Some(443));
        assert_eq!(url_port("http://[::1]:5000"), Some(5000));
        assert_eq!(url_port("localhost:5000"), None);
    }

    #[test]
    fn an_npm_apps_framework_is_what_its_package_json_depends_on() {
        let temp = crate::testing::TempDir::new("framework");
        let app = |dir: &str| App {
            key: dir.into(),
            name: dir.into(),
            icon: None,
            nerd_icon: None,
            kind: AppKind::Npm { dir: dir.into(), variants: Vec::new() },
            tests: Vec::new(),
            migrations: None,
            env: Vec::new(),
            depends_on: Vec::new(),
            wait_for: Vec::new(),
            health: crate::profile::Health::default(),
            restart_on_crash: false,
            log_file: None,
            enabled: true,
        };
        let write = |dir: &str, package: &str| {
            std::fs::create_dir_all(temp.join(dir)).unwrap();
            std::fs::write(temp.join(dir).join("package.json"), package).unwrap();
        };
        write("spa", r#"{ "dependencies": { "@angular/core": "^20.0.0", "rxjs": "^7.8.0" } }"#);
        write("shop", r#"{ "devDependencies": { "react": "^19.0.0" } }"#);
        write("api", r#"{ "dependencies": { "express": "^5.0.0" } }"#);
        assert_eq!(framework(temp.path(), &app("spa")), Some(Framework::Angular));
        assert_eq!(framework(temp.path(), &app("shop")), Some(Framework::React));
        assert_eq!(framework(temp.path(), &app("api")), None);
        assert_eq!(framework(temp.path(), &app("missing")), None);
    }
}
