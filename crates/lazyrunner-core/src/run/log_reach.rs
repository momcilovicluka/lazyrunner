//! Which apps' structured logs reach lazyrunner (`"logs": "lazyrunner"`), and how: a .NET app's Serilog as to a Seq, or
//! what any app with OpenTelemetry's OTLP exporter exports. By the packages its own files name; what an app's own args
//! or env say of it wins.

use std::path::Path;

use super::tools::ServerCommand;
use super::watcher::Sources;
use super::{dependencies, otlp};
use crate::profile::{App, AppKind};

/// The variables that say where an app's OpenTelemetry logs alone go, and how: its spans and metrics stay where they are.
pub const LOGS_ENDPOINT: &str = "OTEL_EXPORTER_OTLP_LOGS_ENDPOINT";
pub const LOGS_PROTOCOL: &str = "OTEL_EXPORTER_OTLP_LOGS_PROTOCOL";
/// The packages that say a .NET app can send to Seq, and that it can export over OTLP.
pub const SINK_PACKAGE: &str = "Serilog.Sinks.Seq";
const EXPORTER_PACKAGE: &str = "OpenTelemetry.Exporter.OpenTelemetryProtocol";
/// Serilog's own way to export over OTLP.
const SERILOG_EXPORTER: &str = "Serilog.Sinks.OpenTelemetry";
/// The one .NET call that exports the logs where [`LOGS_ENDPOINT`] says: the others know a single address for all.
const BY_SIGNAL: &str = "UseOtlpExporter";
/// Those that say it of a Node app; of a Go or a Python one; of a Java one, by what reads the variables (its exporter
/// alone doesn't); of a Rust one. As [`dependencies::normal`] has them.
const NPM_EXPORTERS: [&str; 4] = [
    "@opentelemetry/exporter-logs-otlp-http",
    "@opentelemetry/exporter-logs-otlp-proto",
    "@opentelemetry/sdk-node",
    "@opentelemetry/auto-instrumentations-node",
];
const EXPORTERS: [&str; 5] = [
    "go.opentelemetry.io/otel/exporters/otlp/otlplog/otlploghttp",
    "go.opentelemetry.io/contrib/exporters/autoexport",
    "opentelemetry-exporter-otlp",
    "opentelemetry-exporter-otlp-proto-http",
    "opentelemetry-distro",
];
const JAVA_EXPORTERS: [&str; 2] = ["opentelemetry-spring-boot-starter", "opentelemetry-sdk-extension-autoconfigure"];
const JAVA_BUILDS: [&str; 3] = ["pom.xml", "build.gradle", "build.gradle.kts"];
const RUST_EXPORTER: &str = "opentelemetry-otlp";
/// What says that an exporter speaks gRPC: a crate's feature, a Python module.
const RUST_GRPC: &str = "grpc-tonic";
const PYTHON_GRPC: &str = "otlp.proto.grpc._log_exporter";
/// What starts a Seq setting's name in an app's args and env, any case.
const SEQ_PREFIXES: [&str; 2] = ["seq:", "seq__"];
/// What may start a command-line argument before its configuration key.
const ARG_MARKS: [char; 2] = ['-', '/'];

/// What removing an app's own export setting would bring.
const ONCE_EXPORTED: &str = "once that's removed they come to lazyrunner";

/// What removing an app's own Seq setting would bring.
const ONCE_REMOVED: &str = "once that's removed its structured logs reach lazyrunner and its requests come from them";

/// Whether, and why not, an app's structured events come to lazyrunner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    /// It references the sink and leaves Seq to lazyrunner.
    Sends,
    /// Its own args or env set Seq (`said`, as written; `off`: to nothing): that wins.
    Own { said: String, off: bool },
    /// It has OpenTelemetry's OTLP exporter: the logs it exports, if any, come to lazyrunner.
    Exports,
    /// It has the exporter, and its own env says where its logs go (`said`, the variable's name): that wins.
    OwnExport { said: String },
    /// Neither its project nor those it references reference Serilog.Sinks.Seq or the exporter.
    NoSink,
}

impl Reach {
    /// Whether they come to lazyrunner.
    pub fn is_received(&self) -> bool {
        matches!(self, Self::Sends | Self::Exports)
    }

    /// What it means for app `key`, in a line.
    pub fn said(&self, key: &str) -> String {
        match self {
            Self::Sends => format!("{key} sends its structured logs to lazyrunner"),
            Self::Own { said, off } => {
                let does = if *off { "keeps Seq off" } else { "sets Seq itself" };
                format!("{key} {does} ({said}); {ONCE_REMOVED}")
            }
            Self::Exports => format!("{key} sends the logs it exports with OpenTelemetry to lazyrunner"),
            Self::OwnExport { said } => {
                format!("{key} says itself where its OpenTelemetry logs go ({said}); {ONCE_EXPORTED}")
            }
            Self::NoSink => format!("{key}: neither {SINK_PACKAGE} nor {EXPORTER_PACKAGE} in its projects"),
        }
    }
}

/// How an app's events reach lazyrunner, by its profile's args and env; `None` for an app that isn't .NET's and can't
/// send any.
pub fn reach(root: &Path, app: &App) -> Option<Reach> {
    let args = if let AppKind::Dotnet { args, .. } = &app.kind { args.as_slice() } else { &[] };
    reach_with(root, app, args, &app.env)
}

/// As [`reach`], by what `command` starts the app with (the start sheet's overrides too).
pub fn reach_started(root: &Path, app: &App, command: &ServerCommand) -> Option<Reach> {
    let lossy = |text: &std::ffi::OsString| text.to_string_lossy().into_owned();
    let args: Vec<String> = command.spec.args.iter().map(lossy).collect();
    let env: Vec<(String, String)> = command.spec.env.iter().map(|(name, value)| (lossy(name), lossy(value))).collect();
    reach_with(root, app, &args, &env)
}

fn reach_with(root: &Path, app: &App, args: &[String], env: &[(String, String)]) -> Option<Reach> {
    let AppKind::Dotnet { project, .. } = &app.kind else {
        return has_exporter(root, app).then(|| exports(root, app, env));
    };
    let project = root.join(project);
    let by_seq = match references(&project, SINK_PACKAGE) {
        true => own_arg(args).or_else(|| own_env(env)).map_or(Reach::Sends, |(said, off)| Reach::Own { said, off }),
        false => Reach::NoSink,
    };
    // One way is enough: an app that sends to Seq as well as over OpenTelemetry would send each event twice.
    let has_exporter = || [EXPORTER_PACKAGE, SERILOG_EXPORTER].iter().any(|package| references(&project, package));
    let by_export = || has_exporter().then(|| exports(root, app, env));
    Some(if by_seq == Reach::Sends { by_seq } else { by_export().unwrap_or(by_seq) })
}

/// Whether a project, or one it references, references `package`.
fn references(project: &Path, package: &str) -> bool {
    let package = package.to_lowercase();
    crate::run::build::projects(project)
        .iter()
        .any(|file| std::fs::read_to_string(file).is_ok_and(|text| text.to_lowercase().contains(&package)))
}

/// How the logs of an app with the exporter go: where its env, its launch profile's or lazyrunner's own already says,
/// else here.
fn exports(root: &Path, app: &App, env: &[(String, String)]) -> Reach {
    let says = |name: &str| [otlp::ENDPOINT, LOGS_ENDPOINT].iter().any(|own| name.eq_ignore_ascii_case(own));
    let launched = crate::apptypes::launch_profile(root, app).map(|(_, _, profile)| profile);
    let launched = launched.as_ref().and_then(|profile| profile["environmentVariables"].as_object());
    let own = env.iter().map(|(name, _)| name).chain(launched.into_iter().flat_map(|set| set.keys()));
    let own = own.filter(|name| says(name)).map(String::clone).next();
    let around = || [otlp::ENDPOINT, LOGS_ENDPOINT].into_iter().find(|name| std::env::var_os(name).is_some());
    own.or_else(|| around().map(str::to_string)).map_or(Reach::Exports, |said| Reach::OwnExport { said })
}

/// Whether a .NET app that exports has one address for its logs, spans and metrics: then only that one, which the
/// `openTelemetry` setting points at lazyrunner, brings its logs here. So it is too for one that calls
/// [`BY_SIGNAL`] only when that address is set, as Aspire's template does.
pub fn has_one_address(root: &Path, app: &App) -> bool {
    let AppKind::Dotnet { project, .. } = &app.kind else { return false };
    let calls = |file: &Path| {
        file.extension().is_some_and(|extension| extension == "cs")
            && std::fs::read_to_string(file)
                .is_ok_and(|text| text.contains(BY_SIGNAL) && !text.contains(otlp::ENDPOINT))
    };
    !crate::run::build::projects(&root.join(project)).iter().filter_map(|file| file.parent()).any(|folder| {
        let mut found = false;
        crate::run::suites::walk_until(folder, Sources::enters, |file| {
            found = calls(file);
            found
        });
        found
    })
}

/// Whether an npm or a command app's own packages can export its logs over HTTP. One that only has the gRPC exporter
/// can't send them here: lazyrunner doesn't speak gRPC, and pointing it here would only lose them.
fn has_exporter(root: &Path, app: &App) -> bool {
    match &app.kind {
        AppKind::Dotnet { .. } => false,
        AppKind::Npm { dir, .. } => {
            let package = std::fs::read_to_string(root.join(dir).join("package.json")).unwrap_or_default();
            let package: serde_json::Value = serde_json::from_str(&package).unwrap_or_default();
            let has = |table: &str| NPM_EXPORTERS.iter().any(|name| !package[table][name].is_null());
            has("dependencies") || has("devDependencies")
        }
        // Compose passes its own environment on to no container.
        AppKind::Command(command) if command.compose.is_some() => false,
        AppKind::Command(_) if crate::profile::services::is_installed(app) => false,
        AppKind::Command(command) => {
            let folder = root.join(&command.cwd);
            let packages = dependencies::of(&folder, root);
            let has = |names: &[&str]| {
                packages.iter().any(|package| names.contains(&package.rsplit(':').next().unwrap_or(package)))
            };
            let is_java = JAVA_BUILDS.iter().any(|build| folder.join(build).is_file());
            let has_one = if is_java { has(&JAVA_EXPORTERS) } else { has(&EXPORTERS) && !imports_grpc(&folder) };
            has_one || (has(&[RUST_EXPORTER]) && !is_grpc_crate(&folder, root))
        }
    }
}

/// Whether a crate's OTLP exporter is built for gRPC, by its own Cargo.toml or its workspace's.
fn is_grpc_crate(folder: &Path, root: &Path) -> bool {
    let manifests =
        folder.ancestors().take_while(|above| above.starts_with(root)).map(|above| above.join("Cargo.toml"));
    manifests.filter_map(|file| dependencies::read(&file)).any(|text| text.contains(RUST_GRPC))
}

/// Whether a Python app's code takes the gRPC exporter by name.
fn imports_grpc(folder: &Path) -> bool {
    let mut found = false;
    crate::run::suites::walk_until(folder, Sources::enters, |file| {
        let is_python = file.extension().is_some_and(|extension| extension == "py");
        found = is_python && dependencies::read(file).is_some_and(|text| text.contains(PYTHON_GRPC));
        found
    });
    found
}

fn is_seq_key(name: &str) -> bool {
    let name = name.to_lowercase();
    SEQ_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

/// The first argument that sets a Seq key (`--Seq:ApiKey=`, `/Seq:ServerUrl http://...`), and whether to nothing.
fn own_arg(args: &[String]) -> Option<(String, bool)> {
    args.iter().enumerate().find_map(|(at, arg)| {
        let bare = arg.trim_start_matches(ARG_MARKS);
        let (name, value) = bare.split_once('=').map_or((bare, None), |(name, value)| (name, Some(value)));
        if !is_seq_key(name) {
            return None;
        }
        let value = value.map(str::to_string).or_else(|| args.get(at + 1).cloned()).unwrap_or_default();
        Some((arg.clone(), value.trim().is_empty()))
    })
}

/// The first variable that sets a Seq key (`Seq__ServerUrl`), as `name=value`, and whether to nothing.
fn own_env(env: &[(String, String)]) -> Option<(String, bool)> {
    let (name, value) = env.iter().find(|(name, _)| is_seq_key(name))?;
    Some((format!("{name}={value}"), value.trim().is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    fn dotnet(temp: &TempDir, package: &str, args: &[&str], env: &[(&str, &str)]) -> (std::path::PathBuf, App) {
        let root = temp.join("repo");
        let csproj = r#"<Project Sdk="Microsoft.NET.Sdk.Web"><ItemGroup><ProjectReference Include="..\Shared\Shared.csproj" /></ItemGroup></Project>"#;
        crate::testing::write(root.join("Web/Web.csproj"), csproj);
        let shared = format!(
            r#"<Project><ItemGroup><PackageReference Include="{package}" Version="8.0.0" /></ItemGroup></Project>"#
        );
        crate::testing::write(root.join("Shared/Shared.csproj"), &shared);
        let app = App {
            key: "web".into(),
            name: "Web".into(),
            icon: None,
            nerd_icon: None,
            kind: AppKind::Dotnet {
                project: crate::profile::native("Web/Web.csproj"),
                launch_profile: "Web".into(),
                swagger: None,
                args: args.iter().map(|arg| arg.to_string()).collect(),
            },
            tests: Vec::new(),
            migrations: None,
            env: env.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect(),
            depends_on: Vec::new(),
            wait_for: Vec::new(),
            health: crate::profile::Health::default(),
            restart_on_crash: false,
            log_file: None,
            enabled: true,
        };
        (root, app)
    }

    #[test]
    fn an_app_sends_when_a_project_it_builds_references_the_sink_and_its_own_seq_settings_win() {
        let temp = TempDir::new("seq-reach");
        let (root, app) = dotnet(&temp, SINK_PACKAGE, &[], &[]);
        assert_eq!(reach(&root, &app), Some(Reach::Sends));
        let (root, app) = dotnet(&temp, SINK_PACKAGE, &["--Seq:ApiKey="], &[]);
        let off = Reach::Own { said: "--Seq:ApiKey=".into(), off: true };
        assert_eq!(reach(&root, &app), Some(off.clone()));
        assert_eq!(
            off.said("web"),
            "web keeps Seq off (--Seq:ApiKey=); once that's removed its structured logs reach lazyrunner and its requests come from them"
        );
        let (root, app) = dotnet(&temp, SINK_PACKAGE, &["/seq:serverurl", "http://127.0.0.1:5341"], &[]);
        assert_eq!(reach(&root, &app), Some(Reach::Own { said: "/seq:serverurl".into(), off: false }));
        let (root, app) = dotnet(&temp, SINK_PACKAGE, &[], &[("SEQ__APIKEY", "")]);
        assert_eq!(reach(&root, &app), Some(Reach::Own { said: "SEQ__APIKEY=".into(), off: true }));
        let (root, app) = dotnet(&temp, "Serilog.Sinks.Console", &[], &[]);
        assert_eq!(reach(&root, &app), Some(Reach::NoSink));
        assert_eq!(
            Reach::NoSink.said("web"),
            "web: neither Serilog.Sinks.Seq nor OpenTelemetry.Exporter.OpenTelemetryProtocol in its projects"
        );
    }

    #[test]
    fn an_app_with_the_exporter_exports_its_logs_here_unless_seq_gets_them_or_its_own_env_says_where() {
        let temp = TempDir::new("export-reach");
        let (root, app) = dotnet(&temp, EXPORTER_PACKAGE, &["--Seq:ApiKey="], &[]);
        assert_eq!(reach(&root, &app), Some(Reach::Exports));
        let (root, app) = dotnet(&temp, EXPORTER_PACKAGE, &[], &[("OTEL_EXPORTER_OTLP_ENDPOINT", "http://x:4318")]);
        let own = reach(&root, &app).unwrap();
        assert_eq!(own, Reach::OwnExport { said: "OTEL_EXPORTER_OTLP_ENDPOINT".into() });
        assert!(!own.is_received() && own.said("web").contains("(OTEL_EXPORTER_OTLP_ENDPOINT)"));
        let (root, app) = dotnet(&temp, EXPORTER_PACKAGE, &[], &[("OTEL_EXPORTER_OTLP_TRACES_ENDPOINT", "http://x")]);
        assert_eq!(reach(&root, &app), Some(Reach::Exports), "its spans' own place is no matter");
        let settings =
            r#"{"profiles":{"Web":{"environmentVariables":{"OTEL_EXPORTER_OTLP_LOGS_ENDPOINT":"http://x"}}}}"#;
        crate::testing::write(root.join("Web/Properties/launchSettings.json"), settings);
        assert_eq!(reach(&root, &app), Some(Reach::OwnExport { said: LOGS_ENDPOINT.into() }), "its launch profile's");
        std::fs::remove_file(root.join("Web/Properties/launchSettings.json")).unwrap();
        assert!(has_one_address(&root, &app), "no code says otherwise");
        crate::testing::write(root.join("Shared/Telemetry.cs"), "services.AddOpenTelemetry().UseOtlpExporter();");
        assert!(!has_one_address(&root, &app));
        let aspire =
            r#"if (config["OTEL_EXPORTER_OTLP_ENDPOINT"] != null) services.AddOpenTelemetry().UseOtlpExporter();"#;
        crate::testing::write(root.join("Shared/Telemetry.cs"), aspire);
        assert!(has_one_address(&root, &app), "exported only when the one address is set");
        let both = format!(r#"{SINK_PACKAGE}" /><PackageReference Include="{EXPORTER_PACKAGE}"#);
        let (root, app) = dotnet(&temp, &both, &[], &[]);
        assert_eq!(reach(&root, &app), Some(Reach::Sends), "one way, not both");
        let (root, app) = dotnet(&temp, &both, &["--Seq:ApiKey="], &[]);
        assert_eq!(reach(&root, &app), Some(Reach::Exports));
    }

    #[test]
    fn every_languages_app_exports_when_its_own_packages_can_over_http() {
        let temp = TempDir::new("export-languages");
        let of = |name: &str, kind: &str, files: &[(&str, &str)]| {
            let root = temp.join(name);
            files.iter().for_each(|(file, text)| crate::testing::write(root.join("app").join(file), text));
            let app = match kind {
                "npm" => {
                    serde_json::json!({ "key": "a", "name": "A", "type": "npm", "dir": "app", "variants": [{ "label": "dev", "script": "start", "port": 4200 }] })
                }
                kind => serde_json::json!({ "key": "a", "name": "A", "type": kind, "cwd": "app", "run": "run" }),
            };
            let profile = serde_json::json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "watch": ["."],
                "apps": [app], "detect": { "anyFile": ["app"] } });
            let file = root.join("shop.json");
            crate::testing::write(&file, &profile.to_string());
            let dirs =
                crate::profile::ProfileDirs { user: root.join("user"), bundled: root.join("bundled"), only: None };
            reach(&root, &crate::profile::import(&file, &dirs).unwrap().apps[0])
        };
        let exports = Some(Reach::Exports);
        assert_eq!(
            of("npm", "npm", &[("package.json", r#"{"dependencies":{"@opentelemetry/sdk-node":"1"}}"#)]),
            exports
        );
        assert_eq!(
            of(
                "npm-grpc",
                "npm",
                &[("package.json", r#"{"dependencies":{"@opentelemetry/exporter-logs-otlp-grpc":"1"}}"#)]
            ),
            None
        );
        assert_eq!(of("npm-none", "npm", &[]), None);
        assert_eq!(
            of("py", "python", &[("requirements.txt", "opentelemetry-exporter-otlp-proto-http==1.30\n")]),
            exports
        );
        let grpc = "from opentelemetry.exporter.otlp.proto.grpc._log_exporter import OTLPLogExporter\n";
        assert_eq!(of("py-meta", "python", &[("requirements.txt", "opentelemetry-exporter-otlp\n")]), exports);
        assert_eq!(
            of("py-grpc", "python", &[("requirements.txt", "opentelemetry-exporter-otlp\n"), ("shop/log.py", grpc)]),
            None
        );
        assert_eq!(of("py-none", "python", &[("requirements.txt", "flask\n")]), None);
        let go = "module shop\n\nrequire (\n\tgo.opentelemetry.io/otel/exporters/otlp/otlplog/otlploghttp v0.9.0\n)\n";
        assert_eq!(of("go", "go", &[("go.mod", go)]), exports);
        assert_eq!(of("go-grpc", "go", &[("go.mod", &go.replace("otlploghttp", "otlploggrpc"))]), None);
        let cargo = "[package]\nname = \"shop\"\n\n[dependencies]\nopentelemetry-otlp = { version = \"0.30\" }\n";
        assert_eq!(of("rust", "rust", &[("Cargo.toml", cargo)]), exports);
        let tonic = cargo.replace("\"0.30\"", "\"0.30\", features = [\"grpc-tonic\"]");
        assert_eq!(of("rust-grpc", "rust", &[("Cargo.toml", &tonic)]), None);
        let gradle = "dependencies {\n    implementation 'io.opentelemetry:opentelemetry-exporter-otlp:1.45.0'\n}\n";
        assert_eq!(of("java-alone", "java", &[("build.gradle", gradle)]), None, "it doesn't read the variables itself");
        let starter = gradle.replace("opentelemetry-exporter-otlp", "opentelemetry-spring-boot-starter");
        assert_eq!(of("java", "java", &[("build.gradle", &starter)]), exports);
    }
}
