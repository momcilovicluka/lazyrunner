//! For tests only (the `test-support` feature): the sample profile, a sample repo for it, and temporary folders.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

pub mod other_side;

/// tests/fixtures/sample.json: five apps, two .NET APIs and three npm apps (a dev server, a watch build an API
/// serves, and one with two variants).
pub fn sample_profile() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/sample.json")
}

pub const ORDERS_PORT: u16 = 47201;
pub const BILLING_PORT: u16 = 47202;
pub const SHOP_PORT: u16 = 47301;
pub const CONSOLE_PORT: u16 = 47303;

/// A test run of the suites `keys` that ended just now, as if `by` ran it (none: you): their results as they are now
/// are kept as its; its id.
pub fn ended_test_run(controller: &mut crate::run::Controller, by: Option<&str>, keys: &[&str]) -> u64 {
    let keys: Vec<String> = keys.iter().map(|key| (*key).to_string()).collect();
    controller.end_test_run(by.map(str::to_string), &keys)
}

/// App `key` as if it listened on `port`: a test's own server answers for it.
pub fn on_port(controller: &mut crate::run::Controller, key: &str, port: u16) {
    controller.ports.insert(key.to_string(), Some(port));
}

/// App `key` peaked at `mb` of memory in its last run, as Health sampled it.
pub fn peaked(controller: &mut crate::run::Controller, key: &str, mb: f32) {
    controller.note_memory(key, std::time::Instant::now(), mb);
}

/// App `key`'s last run took `mb` of memory, a sample every two seconds from its start; the one going on is `age` old.
pub fn ran_before(controller: &mut crate::run::Controller, key: &str, mb: &[f32], age: std::time::Duration) {
    controller.pretend_last_run(key, mb, age);
}

/// A folder of its own under the temp folder, removed when dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(label: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("lazyrunner-tests-{}-{label}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a temp folder");
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn join(&self, part: impl AsRef<Path>) -> PathBuf {
        self.0.join(part)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The pid of a process that runs and is older than this test: this one's parent.
pub fn older_process() -> u32 {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate};
    let mut system = crate::metrics::system();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    system.process(Pid::from_u32(std::process::id())).and_then(sysinfo::Process::parent).map_or(0, |pid| pid.as_u32())
}

/// Another lazyrunner open in the registry of `state_dir` (as far as the registry can tell: its process is
/// [`older_process`]), running `root` of `project` on `version`, its apps `(key, state, port)`.
pub fn other_lazyrunner(
    state_dir: &Path,
    (root, project, version): (&str, &str, &str),
    apps: &[(&str, &str, u16)],
) -> crate::run::instances::Instance {
    use crate::run::instances::{self, Instance, InstanceApp};
    let apps = apps
        .iter()
        .map(|(key, state, port)| InstanceApp {
            key: key.to_string(),
            state: state.to_string(),
            pid: None,
            port: Some(*port),
        })
        .collect();
    let instance = Instance {
        root: root.into(),
        project: project.into(),
        pid: older_process(),
        channel: instances::channel(state_dir, Path::new(root)),
        version: version.into(),
        started: instances::now_secs(),
        apps,
        ..Instance::default()
    };
    instances::register(state_dir, instance.clone()).expect("the registry");
    instance
}

/// A headless lazyrunner started for an agent, open in the registry of `state_dir` as process `pid` (one that runs:
/// this one, or [`older_process`]), running `root`; its channel.
pub fn headless_lazyrunner(state_dir: &Path, root: &str, pid: u32) -> String {
    use crate::run::instances::{self, Instance, Lifetime};
    let instance = Instance {
        root: root.into(),
        project: "sample".into(),
        pid,
        channel: instances::channel(state_dir, Path::new(root)),
        started: instances::now_secs(),
        headless: true,
        lifetime: Lifetime::Detached,
        ..Instance::default()
    };
    instances::register(state_dir, instance.clone()).expect("the registry");
    instance.channel
}

/// Writes a file, making its folders.
pub fn write(path: impl AsRef<Path>, content: &str) {
    let path = path.as_ref();
    std::fs::create_dir_all(path.parent().expect("a file in a folder")).expect("its folder");
    std::fs::write(path, content).expect("the file");
}

/// What a stand-in program does when its first argument is `first`: prints `out`, says `said` beside it, exits with
/// `code`.
pub struct Reply<'a> {
    pub first: &'a str,
    pub out: &'a str,
    pub said: &'a str,
    pub code: i32,
}

/// A program that isn't installed, made up in `folder`: it answers as `replies` say, and writes its arguments to
/// `<program><first argument>.ran` and its environment to `.env` beside it.
pub fn stand_in(folder: &Path, program: &str, replies: &[Reply]) {
    for (at, reply) in replies.iter().enumerate() {
        write(folder.join(format!("{program}{at}.out")), reply.out);
        write(folder.join(format!("{program}{at}.err")), reply.said);
    }
    if cfg!(windows) {
        let head = format!("@echo off\r\necho %*>>\"%~dp0{program}%~1.ran\"\r\nset>\"%~dp0{program}%~1.env\"\r\n");
        let answer = |(at, Reply { first, code, .. }): (usize, &Reply)| {
            let file = format!("\"%~dp0{program}{at}");
            format!("if \"%~1\"==\"{first}\" (type {file}.out\" & type {file}.err\" 1>&2 & exit /b {code})\r\n")
        };
        let answers: String = replies.iter().enumerate().map(answer).collect();
        write(folder.join(format!("{program}.cmd")), &format!("{head}{answers}"));
        return;
    }
    let head =
        format!("#!/bin/sh\nhere=$(dirname \"$0\")/{program}\necho \"$@\" >> \"$here$1.ran\"\nenv > \"$here$1.env\"\n");
    let answer = |(at, Reply { first, code, .. }): (usize, &Reply)| {
        format!("[ \"$1\" = \"{first}\" ] && {{ cat \"$here{at}.out\"; cat \"$here{at}.err\" >&2; exit {code}; }}\n")
    };
    let answers: String = replies.iter().enumerate().map(answer).collect();
    let file = folder.join(program);
    write(&file, &format!("{head}{answers}exit 0\n"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).expect("a program");
    }
}

/// The sample repo that tests/fixtures/sample.json is the profile of (as the powershell branch's New-SampleRepo.ps1 made
/// it): two tiny ASP.NET APIs (real dotnet build and run), and three npm apps without packages: a dev server, a
/// watch build that an API serves, and one with two variants. A git repo with one commit.
pub fn sample_repo(path: &Path) -> PathBuf {
    write(path.join("Sample.sln"), "Microsoft Visual Studio Solution File, Format Version 12.00\n");
    let framework = dotnet_framework();
    for (name, port) in [("Orders", ORDERS_PORT), ("Billing", BILLING_PORT)] {
        let dir = path.join("services").join(name);
        let project = format!(
            "<Project Sdk=\"Microsoft.NET.Sdk.Web\">\n  <PropertyGroup>\n    <TargetFramework>{framework}</TargetFramework>\n    <ImplicitUsings>enable</ImplicitUsings>\n    <Nullable>enable</Nullable>\n  </PropertyGroup>\n</Project>\n"
        );
        write(dir.join(format!("{name}.csproj")), &project);
        let program = format!(
            "var builder = WebApplication.CreateBuilder(args);\nvar app = builder.Build();\napp.MapGet(\"/\", () => \"{name}\");\napp.MapGet(\"/swagger/index.html\", () => Results.Content(\"<html>{name} swagger</html>\", \"text/html\"));\napp.Run();\n"
        );
        write(dir.join("Program.cs"), &program);
        let settings = format!(
            "{{\n  \"profiles\": {{\n    \"{name}\": {{\n      \"commandName\": \"Project\",\n      \"applicationUrl\": \"http://localhost:{port}\",\n      \"environmentVariables\": {{ \"ASPNETCORE_ENVIRONMENT\": \"Development\" }}\n    }}\n  }}\n}}\n"
        );
        write(dir.join("Properties").join("launchSettings.json"), &settings);
    }
    npm_app(&path.join("web").join("shop"), &format!(r#"{{ "dev": "node serve.js {SHOP_PORT}" }}"#));
    npm_app(&path.join("web").join("docs"), r#"{ "watch": "node watch.js" }"#);
    // No dev:mock, so its second variant runs.
    npm_app(&path.join("web").join("console"), &format!(r#"{{ "dev": "node serve.js {CONSOLE_PORT}" }}"#));
    write(path.join(".gitignore"), "bin/\nobj/\ndist/\nnode_modules/\n");
    let git = |args: &[&str]| {
        let _ = std::process::Command::new("git")
            .args(["-c", "commit.gpgsign=false", "-c", "user.name=tests", "-c", "user.email=tests@localhost"])
            .args(args)
            .current_dir(path)
            .output();
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "sample"]);
    path.to_path_buf()
}

/// An npm app: package.json with these scripts, node_modules (lazyrunner won't start one without; these need no
/// packages) and the two fake tools the scripts run.
pub fn npm_app(dir: &Path, scripts: &str) {
    let name = dir.file_name().map_or(String::new(), |name| name.to_string_lossy().into_owned());
    write(
        dir.join("package.json"),
        &format!("{{ \"name\": \"{name}\", \"private\": true, \"scripts\": {scripts} }}\n"),
    );
    write(dir.join("node_modules").join(".fake"), "");
    write(
        dir.join("serve.js"),
        "// A dev server: listens on the port it is given, like vite or ng serve.\nconst port = Number(process.argv[2]);\nrequire('http').createServer((req, res) => res.end('ok')).listen(port, () => console.log(`Local: http://localhost:${port}/`));\n",
    );
    write(
        dir.join("watch.js"),
        "// A watch build that never ends: writes dist/index.html, then keeps watching.\nconst fs = require('fs'), path = require('path');\nconsole.log('Building...');\nsetTimeout(() => {\n  fs.mkdirSync(path.join(__dirname, 'dist'), { recursive: true });\n  fs.writeFileSync(path.join(__dirname, 'dist', 'index.html'), '<html>built</html>');\n  console.log('Build complete. Watching for file changes...');\n}, 1000);\nsetInterval(() => {}, 1 << 30);\n",
    );
}

/// The target framework of the installed .NET SDK ("net10.0"), so the sample APIs build on it.
pub fn dotnet_framework() -> String {
    let version = std::process::Command::new("dotnet")
        .arg("--version")
        .output()
        .ok()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .unwrap_or_default();
    let major = version.split('.').next().and_then(|major| major.parse::<u32>().ok()).unwrap_or(9);
    format!("net{major}.0")
}

/// Whether the tools the sample repo's apps need are installed (the end-to-end tests skip without them).
pub fn has_tools(tools: &[&str]) -> bool {
    tools.iter().all(|tool| crate::run::tools::find_on_path(tool).is_some())
}

/// A clock tests move by hand: set a controller's `now` to `clock::now`, then `clock::advance`. Per thread (each
/// test runs on its own).
pub mod clock {
    #![allow(
        clippy::missing_const_for_thread_local,
        reason = "clippy 1.99 flags `thread_local!` blocks whose statics are already `const { .. }` or can't be"
    )]

    use std::cell::Cell;
    use std::time::{Duration, Instant};

    thread_local! {
        static START: Instant = Instant::now();
        static AHEAD: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    }

    pub fn now() -> Instant {
        START.with(|start| *start) + AHEAD.with(Cell::get)
    }

    pub fn advance(by: Duration) {
        AHEAD.with(|ahead| ahead.set(ahead.get() + by));
    }
}

/// A program that runs until it's killed (30 s at most), as an app beside another.
pub fn long_running() -> std::process::Child {
    let (program, args) = if cfg!(windows) { ("ping", vec!["-n", "30", "127.0.0.1"]) } else { ("sleep", vec!["30"]) };
    std::process::Command::new(program).args(args).stdout(std::process::Stdio::null()).spawn().expect("a program")
}
