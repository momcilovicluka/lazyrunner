//! Many apps end to end (the PowerShell version's tests/sample.e2e.ps1): lazyrunner on the sample repo, two .NET
//! APIs and three npm apps (a dev server, a watch build an API serves, one with two variants), driven over the
//! control channel and drawn headless. U starts all five and every one must get ready; 5 focuses the fifth
//! column; S stops all but the app with includeInAll false; and nothing lazyrunner started survives it, whether
//! it quits or is killed. Needs dotnet, node, npm and git (skipped without them).

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use lazyrunner_core::run::net::Listening;
use lazyrunner_core::testing::{
    CONSOLE_PORT, ORDERS_PORT, SHOP_PORT, TempDir, has_tools, npm_app, sample_profile, sample_repo, write,
};
use serde_json::{Value, json};

const BIN: &str = env!("CARGO_BIN_EXE_lazyrunner");
const BILLING_PORT: u16 = lazyrunner_core::testing::BILLING_PORT;

struct Lazyrunner {
    child: Child,
    name: String,
    state: PathBuf,
}

impl Lazyrunner {
    fn start(temp: &TempDir, root: &Path, profile: &Path, config: Value, extra: &[&str]) -> Self {
        Self::start_as("", temp, root, profile, (config, extra))
    }

    /// Another lazyrunner beside the first in `temp`, on a channel of its own (`label` tells them apart).
    fn start_as(label: &str, temp: &TempDir, root: &Path, profile: &Path, (config, extra): (Value, &[&str])) -> Self {
        let state = temp.join("state");
        std::fs::create_dir_all(&state).unwrap();
        write(temp.join("config.json"), &config.to_string());
        let name = format!("e2e-{}-{}{label}", std::process::id(), temp.path().file_name().unwrap().to_string_lossy());
        let child = Command::new(BIN)
            .args(["run", "--root"])
            .arg(root)
            .args(["--headless", "170x45", "--ipc", &name])
            .args(extra)
            .env("LAZYRUNNER_STATE_DIR", &state)
            .env("LAZYRUNNER_CONFIG_PATH", temp.join("config.json"))
            .env("LAZYRUNNER_PROFILES_DIR", temp.join("profiles"))
            .env("LAZYRUNNER_PROFILE", profile)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("lazyrunner starts");
        let lazyrunner = Self { child, name, state };
        lazyrunner.wait_for("the control channel", Duration::from_secs(30), || {
            lazyrunner.ask(json!({ "state": true }))["ok"] == true
        });
        lazyrunner
    }

    fn ask(&self, request: Value) -> Value {
        let output = Command::new(BIN).args(["ctl", &self.name, &request.to_string()]).output().unwrap();
        serde_json::from_slice(&output.stdout).unwrap_or(json!({ "ok": false }))
    }

    fn press(&self, keys: &str) {
        assert_eq!(self.ask(json!({ "keys": keys }))["ok"], true, "keys '{keys}'");
    }

    fn frame(&self) -> String {
        self.ask(json!({ "dump": true }))["frame"].as_str().unwrap_or_default().to_string()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.state.join("lazyrunner.log")).unwrap_or_default()
    }

    /// The newest log line matching `part`, without its date and time.
    fn log_line(&self, part: &str) -> String {
        self.log()
            .lines()
            .rev()
            .find(|line| line.contains(part))
            .map(|line| line.splitn(3, ' ').nth(2).unwrap_or(line).to_string())
            .unwrap_or_default()
    }

    fn wait_for(&self, what: &str, timeout: Duration, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + timeout;
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}; log:\n{}", self.log());
            thread::sleep(Duration::from_millis(300));
        }
    }

    /// How it ended, once it has by itself (within `timeout`).
    fn exited(&mut self, what: &str, timeout: Duration) -> std::process::ExitStatus {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}; log:\n{}", self.log());
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn quit(mut self) {
        let _ = self.ask(json!({ "action": "quit" }));
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success(), "lazyrunner quits cleanly: {status}");
                return;
            }
            assert!(Instant::now() < deadline, "lazyrunner didn't quit");
            thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Drop for Lazyrunner {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// Waits until none of these ports is listening any more.
fn wait_free(ports: &[u16], why: &str) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let listening = Listening::now();
        let held: Vec<u16> = ports.iter().copied().filter(|port| listening.contains(*port)).collect();
        if held.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "{why}: still listening on {held:?}");
        thread::sleep(Duration::from_millis(300));
    }
}

fn skip_without(tools: &[&str]) -> bool {
    if has_tools(tools) {
        return false;
    }
    eprintln!("skipped: this test needs {}", tools.join(", "));
    true
}

#[test]
fn the_sample_repo_starts_gets_ready_and_stops() {
    if skip_without(&["dotnet", "node", "npm", "git"]) {
        return;
    }
    let temp = TempDir::new("sample");
    let repo = sample_repo(&temp.join("repo"));
    let config = json!({
        "autoStartOnOpen": false, "startupChecklist": false, "notifications": false,
        "projects": { "sample": { "apps": { "docs": { "includeInAll": false } } } }
    });
    let lazyrunner = Lazyrunner::start(&temp, &repo, &sample_profile(), config, &[]);

    // Five columns.
    let frame = lazyrunner.frame();
    let titles = frame
        .lines()
        .find(|line| ["Orders", "Billing", "Shop", "Docs", "Console"].iter().all(|name| line.contains(name)));
    assert!(titles.is_some(), "one title row with Orders, Billing, Shop, Docs, Console:\n{frame}");

    // U starts all five.
    lazyrunner.press("U");
    lazyrunner.wait_for("Ready in", Duration::from_secs(300), || lazyrunner.log().contains("Ready in"));
    let log = lazyrunner.log();
    for expected in [
        format!("● Orders is listening on :{ORDERS_PORT}"),
        format!("● Billing is listening on :{BILLING_PORT}"),
        format!("● Shop is listening on :{SHOP_PORT}"),
        format!("● Docs is built (served by Orders at http://localhost:{ORDERS_PORT})"),
        format!("● Console is listening on :{CONSOLE_PORT}"),
    ] {
        assert!(log.contains(&expected), "'{expected}' in the log:\n{log}");
    }
    let console = std::fs::read_to_string(lazyrunner.state.join("sample").join("logs").join("console.log")).unwrap();
    assert!(console.contains("npm run dev --verbose (live)"), "the variant's label in its column:\n{console}");

    // b on the running Orders: stopped first, a full build, and it stays stopped; u then starts it without one.
    lazyrunner.press("1 b");
    lazyrunner.wait_for("the build", Duration::from_secs(300), || lazyrunner.log().contains("Build done"));
    assert_eq!(lazyrunner.log_line("Stopping Orders"), "Stopping Orders first - a running app locks its build output");
    assert!(
        lazyrunner.log_line("✓ Orders built in").contains("projects"),
        "a real build:
{}",
        lazyrunner.log()
    );
    assert_eq!(lazyrunner.log_line("Build done"), "Build done - u starts it without building again");
    let status = || lazyrunner.ask(json!({ "state": true }))["state"]["apps"][0]["status"].clone();
    assert_eq!(status(), "stopped", "b leaves it stopped");
    wait_free(&[ORDERS_PORT], "b stops the running Orders");
    lazyrunner.press("u");
    lazyrunner.wait_for("Orders again", Duration::from_secs(120), || {
        lazyrunner.log().matches(&format!("● Orders is listening on :{ORDERS_PORT}")).count() == 2
    });
    assert!(lazyrunner.log_line("Orders unchanged").ends_with("skipped (b / B force a full build)"));

    // 5 focuses the fifth column.
    lazyrunner.press("5");
    let focused = lazyrunner.frame().split("▸ ").nth(1).map(|rest| rest.chars().skip(2).collect::<String>());
    assert!(focused.is_some_and(|rest| rest.starts_with("Console")), "the Console column has the focus marker");

    // S stops all but the app with includeInAll false.
    lazyrunner.press("S");
    lazyrunner.wait_for("kept running", Duration::from_secs(30), || lazyrunner.log().contains("kept running"));
    assert_eq!(lazyrunner.log_line("Stopped "), "Stopped Orders + Billing + Shop + Console.");
    assert!(lazyrunner.log_line("kept running").starts_with("Docs kept running"));
    wait_free(&[ORDERS_PORT, BILLING_PORT, SHOP_PORT, CONSOLE_PORT], "S stops the whole trees");

    lazyrunner.quit();
}

/// A small project of two dev servers, on ports of their own (below the ephemeral ranges) so it runs beside the
/// sample test.
fn two_servers(temp: &TempDir, ports: [u16; 2]) -> (PathBuf, PathBuf) {
    let repo = temp.join("repo");
    write(repo.join("Two.sln"), "");
    std::fs::create_dir_all(repo.join("services")).unwrap();
    for (dir, port) in ["one", "two"].iter().zip(ports) {
        npm_app(&repo.join(dir), &format!(r#"{{ "dev": "node serve.js {port}" }}"#));
    }
    let apps: Vec<Value> = ["one", "two"]
        .iter()
        .zip(ports)
        .map(|(dir, port)| json!({ "key": dir, "name": dir, "type": "npm", "dir": dir, "variants": [{ "script": "dev", "port": port }] }))
        .collect();
    let profile = temp.join("two.json");
    let data = json!({ "schemaVersion": 1, "id": "two", "name": "Two", "detect": { "anyFile": ["Two.sln"] }, "watch": ["services"], "apps": apps });
    write(&profile, &data.to_string());
    (repo, profile)
}

#[test]
fn a_click_on_a_column_title_focuses_it() {
    let temp = TempDir::new("click");
    let (repo, profile) = two_servers(&temp, [31395, 31396]);
    let lazyrunner = Lazyrunner::start(&temp, &repo, &profile, json!({ "startupChecklist": false }), &[]);
    let focus = || lazyrunner.ask(json!({ "state": true }))["state"]["focus"].as_u64();
    lazyrunner.wait_for("the first frame", Duration::from_secs(30), || lazyrunner.frame().contains("two"));
    assert_eq!(focus(), Some(0));
    // The second column starts after the first column's border on the title row.
    let title = lazyrunner.frame().lines().next().unwrap_or_default().to_string();
    let border = title.chars().position(|c| matches!(c, '┳' | '┬')).expect("two columns");
    let answer = lazyrunner.ask(json!({ "click": [border + 3, 0] }));
    assert_eq!(answer["target"], "Some(Title(1))", "{answer}");
    assert_eq!(focus(), Some(1));
    lazyrunner.quit();
}

/// `lazyrunner mcp` against a real lazyrunner: an agent's session starts an app, waits until it's ready and reads its
/// output, and lazyrunner's log says who did it. Every line the server writes must be protocol.
#[test]
fn an_agent_drives_lazyrunner_over_mcp() {
    if skip_without(&["node"]) {
        return;
    }
    let temp = TempDir::new("mcp");
    let (repo, profile) = two_servers(&temp, [31399, 31400]);
    let config = json!({ "startupChecklist": false, "autoStartOnOpen": false });
    let lazyrunner = Lazyrunner::start(&temp, &repo, &profile, config, &[]);
    let mut mcp = Command::new(BIN)
        .args(["mcp", "--ipc", &lazyrunner.name])
        .current_dir(&repo)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("lazyrunner mcp starts");
    let mut stdin = mcp.stdin.take().unwrap();
    let stdout = mcp.stdout.take().unwrap();
    let (lines, received) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let _ = lines.send(line);
        }
    });
    let mut call = move |id: u64, method: &str, params: Value| -> Value {
        writeln!(stdin, "{}", json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).unwrap();
        loop {
            let line = received.recv_timeout(Duration::from_secs(90)).expect("an answer");
            let message: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("not protocol: {line}"));
            if message["id"] == id {
                return message;
            }
        }
    };
    let text = |answer: &Value| answer["result"]["content"][0]["text"].as_str().unwrap_or_default().to_string();

    let hello =
        call(1, "initialize", json!({ "protocolVersion": "2025-06-18", "clientInfo": { "name": "e2e-agent" } }));
    assert_eq!(hello["result"]["serverInfo"]["name"], "lazyrunner");
    let tools = call(2, "tools/list", json!({}));
    let start = tools["result"]["tools"].as_array().unwrap().iter().find(|tool| tool["name"] == "start_apps").cloned();
    let app = start.unwrap()["inputSchema"]["properties"]["app"]["description"].clone();
    assert!(app.as_str().unwrap().contains(": one, two)"), "{app}");

    let started = call(3, "tools/call", json!({ "name": "start_apps", "arguments": { "app": "one" } }));
    assert_eq!(started["result"]["isError"], false, "{}", text(&started));
    let ready = call(4, "tools/call", json!({ "name": "wait", "arguments": { "for": "ready", "timeout_sec": 60 } }));
    let ready: Value = serde_json::from_str(&text(&ready)).unwrap();
    assert_eq!((ready["done"].clone(), ready["summary"].clone()), (json!(true), json!("up: one")), "{ready}");
    let logs = call(5, "tools/call", json!({ "name": "get_logs", "arguments": { "app": "one", "limit": 5 } }));
    let logs: Value = serde_json::from_str(&text(&logs)).unwrap();
    assert!(logs["text"].as_str().is_some_and(|text| !text.is_empty()), "{logs}");
    assert!(lazyrunner.log().contains("▸ e2e-agent · repo: start one"), "{}", lazyrunner.log());

    drop(call); // closes the server's stdin: it ends
    let deadline = Instant::now() + Duration::from_secs(10);
    while mcp.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = mcp.kill();
            panic!("lazyrunner mcp kept running after its input closed");
        }
        thread::sleep(Duration::from_millis(100));
    }
    lazyrunner.quit();
}

#[test]
fn l_hands_the_terminal_to_the_git_tool_and_comes_back() {
    if !cfg!(windows) {
        return;
    }
    let temp = TempDir::new("git-tool");
    let (repo, profile) = two_servers(&temp, [31387, 31388]);
    // A stand-in for lazygit that takes a couple of seconds.
    let config = json!({ "startupChecklist": false, "gitTool": "cmd /c ping -n 3 127.0.0.1" });
    let lazyrunner = Lazyrunner::start(&temp, &repo, &profile, config, &[]);
    let away = || lazyrunner.ask(json!({ "state": true }))["state"]["away"].clone();
    lazyrunner.wait_for("the first frame", Duration::from_secs(30), || lazyrunner.frame().contains("two"));
    lazyrunner.press("L");
    assert_eq!(away(), "cmd", "{}", lazyrunner.log());
    assert_eq!(lazyrunner.ask(json!({ "action": "quit" }))["ok"], true);
    thread::sleep(Duration::from_millis(500));
    assert_eq!(away(), "cmd", "a quit waits until the git tool is done");
    lazyrunner.wait_for("the git tool to quit", Duration::from_secs(30), || lazyrunner.log().contains("Back from cmd"));
    lazyrunner.quit();
}

#[test]
fn nothing_survives_when_lazyrunner_is_killed() {
    if skip_without(&["node", "npm"]) {
        return;
    }
    let temp = TempDir::new("killed");
    let ports = [31391, 31392];
    let (repo, profile) = two_servers(&temp, ports);
    let mut lazyrunner = Lazyrunner::start(&temp, &repo, &profile, json!({}), &["--start"]);
    lazyrunner.wait_for("both servers", Duration::from_secs(60), || {
        let listening = Listening::now();
        ports.iter().all(|port| listening.contains(*port))
    });
    lazyrunner.child.kill().unwrap(); // no goodbye: TerminateProcess / SIGKILL
    let _ = lazyrunner.child.wait();
    wait_free(&ports, "the servers died with lazyrunner");
}

#[test]
fn quitting_stops_everything() {
    if skip_without(&["node", "npm"]) {
        return;
    }
    let temp = TempDir::new("quit");
    let ports = [31393, 31394];
    let (repo, profile) = two_servers(&temp, ports);
    let lazyrunner = Lazyrunner::start(&temp, &repo, &profile, json!({}), &["--start"]);
    lazyrunner.wait_for("Ready in", Duration::from_secs(60), || lazyrunner.log().contains("Ready in"));
    lazyrunner.quit();
    wait_free(&ports, "q stops the whole trees");
}

#[test]
fn restarting_reuses_the_ports_without_a_false_conflict() {
    if skip_without(&["node", "npm"]) {
        return;
    }
    let temp = TempDir::new("restart");
    let ports = [31395, 31396];
    let (repo, profile) = two_servers(&temp, ports);
    let lazyrunner = Lazyrunner::start(&temp, &repo, &profile, json!({}), &["--start"]);
    lazyrunner.wait_for("Ready in", Duration::from_secs(60), || lazyrunner.log().contains("Ready in"));
    lazyrunner.press("R");
    lazyrunner.wait_for("ready again", Duration::from_secs(60), || lazyrunner.log().matches("Ready in").count() >= 2);
    let log = lazyrunner.log();
    assert!(!log.contains("already used by"), "the old servers' ports are not a conflict:\n{log}");
    assert!(log.contains("Restarting (requested from the panel)"), "as PowerShell says it when nothing is kept: {log}");
    lazyrunner.quit();
    wait_free(&ports, "q stops the whole trees");
}

/// The handover (Windows): reloading the profile (, then p) hands the running apps over to the next lazyrunner
/// instead of stopping them - the same processes keep serving on the same ports - and quitting that one stops them.
#[test]
fn reloading_hands_the_running_apps_over_without_restarting_them() {
    if !cfg!(windows) || skip_without(&["node", "npm"]) {
        return;
    }
    let temp = TempDir::new("handover");
    let ports = [31397, 31398];
    let (repo, profile) = two_servers(&temp, ports);
    let lazyrunner = Lazyrunner::start(&temp, &repo, &profile, json!({ "startupChecklist": false }), &["--start"]);
    lazyrunner.wait_for("Ready in", Duration::from_secs(60), || lazyrunner.log().contains("Ready in"));
    let pids = || -> Vec<Option<u64>> {
        let state = lazyrunner.ask(json!({ "state": true }))["state"].clone();
        state["apps"].as_array().map_or(Vec::new(), |apps| apps.iter().map(|app| app["pid"].as_u64()).collect())
    };
    let before = pids();
    assert!(before.len() == 2 && before.iter().all(Option::is_some), "both servers have a process: {before:?}");
    // Both starts are in the durations history (D), as the log said them.
    let history = std::fs::read_to_string(lazyrunner.state.join("two").join("history.json")).unwrap_or_default();
    let history: Value = serde_json::from_str(&history).unwrap_or_default();
    let starts: Vec<&str> = history
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["kind"] == "start")
        .filter_map(|item| item["key"].as_str())
        .collect();
    assert_eq!(starts.len(), 2, "both starts recorded: {history}");
    assert!(lazyrunner.log_line("is listening on").contains(" - up in "), "{}", lazyrunner.log());

    let handovers = || lazyrunner.log().lines().filter(|line| line.contains("Took over")).count();
    // Reload the project profile twice: lazyrunner reopens and hands both servers over each time (the second
    // handover passes on apps that were themselves taken over).
    for handover in 1..=2 {
        lazyrunner.press(", p");
        lazyrunner.wait_for("the next lazyrunner to take over", Duration::from_secs(60), || handovers() == handover);
        assert_eq!(pids(), before, "the same processes, not restarted (handover {handover})");
        let listening = Listening::now();
        assert!(ports.iter().all(|port| listening.contains(*port)), "both still serving (handover {handover})");
        let took_over = lazyrunner.log_line("Took over");
        assert!(took_over.ends_with("from the previous lazyrunner - they kept running"), "{took_over}");
    }

    lazyrunner.quit();
    wait_free(&ports, "quitting the next lazyrunner stops the apps it took over");
}

/// An agent's headless lazyrunner (#36, Windows): another lazyrunner takes it over with its apps running - the same
/// processes keep serving on the same ports, the headless one quits without stopping them - and quitting that one
/// stops them. `release` ends a headless one; one in a terminal refuses it.
#[test]
fn a_headless_lazyrunner_is_taken_over_with_its_apps_running_and_release_ends_one() {
    if !cfg!(windows) || skip_without(&["node", "npm"]) {
        return;
    }
    let temp = TempDir::new("headless");
    let ports = [31413, 31414];
    let (repo, profile) = two_servers(&temp, ports);
    let config = json!({ "startupChecklist": false });
    let mut agents = Lazyrunner::start(&temp, &repo, &profile, config.clone(), &["--start", "--lifetime", "detached"]);
    agents.wait_for("Ready in", Duration::from_secs(60), || agents.log().contains("Ready in"));
    let pids = |lazyrunner: &Lazyrunner| -> Vec<Option<u64>> {
        let state = lazyrunner.ask(json!({ "state": true }))["state"].clone();
        state["apps"].as_array().map_or(Vec::new(), |apps| apps.iter().map(|app| app["pid"].as_u64()).collect())
    };
    let before = pids(&agents);
    assert!(before.len() == 2 && before.iter().all(Option::is_some), "both servers have a process: {before:?}");
    let registry = std::fs::read_to_string(agents.state.join("instances.json")).unwrap_or_default();
    let registry: Value = serde_json::from_str(&registry).unwrap_or_default();
    let entry = &registry["instances"][0];
    assert_eq!((entry["headless"].clone(), entry["lifetime"].clone()), (json!(true), json!("detached")), "{registry}");

    let take_over = ["--take-over", agents.name.as_str()];
    let mine = Lazyrunner::start_as("-mine", &temp, &repo, &profile, (config, &take_over));
    assert!(agents.exited("the headless one to quit", Duration::from_secs(30)).success(), "it quit cleanly");
    assert_eq!(pids(&mine), before, "the same processes, not restarted");
    let listening = Listening::now();
    assert!(ports.iter().all(|port| listening.contains(*port)), "both still serving");
    assert!(mine.log_line("Took over the headless").contains("repo"), "{}", mine.log());
    let refused = mine.ask(json!({ "release": true }));
    assert_eq!((refused["ok"].clone(), refused["code"].clone()), (json!(false), json!("interactive")), "{refused}");
    mine.quit();
    wait_free(&ports, "quitting the lazyrunner that took them over stops them");

    let mut idle = Lazyrunner::start_as("-idle", &temp, &repo, &profile, (json!({}), &["--lifetime", "session"]));
    assert_eq!(idle.ask(json!({ "release": true }))["ok"], true);
    assert!(idle.exited("release to end it", Duration::from_secs(30)).success());
}

/// `watch` over the control channel: the apps' state first, each change as it comes - an app up within moments of
/// the port listening - and `bye` when lazyrunner quits; the connection ends there.
#[test]
fn a_watcher_sees_the_apps_come_up_and_lazyrunner_quit() {
    if skip_without(&["node", "npm"]) {
        return;
    }
    let temp = TempDir::new("watch");
    let ports = [31407, 31408];
    let (repo, profile) = two_servers(&temp, ports);
    let lazyrunner = Lazyrunner::start(&temp, &repo, &profile, json!({ "startupChecklist": false }), &[]);
    let (lines, events) = std::sync::mpsc::channel::<Value>();
    let name = lazyrunner.name.clone();
    let watching = thread::spawn(move || {
        let request = json!({ "agent": { "v": 1, "op": "watch", "args": { "events": ["app"] }, "client": "e2e" } });
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(lazyrunner_core::ipc::stream(&name, &request, |line| lines.send(line).is_ok())).unwrap();
    });
    let next = || events.recv_timeout(Duration::from_secs(60)).expect("a line from the watch");
    let answer = next();
    assert_eq!((answer["ok"].as_bool(), answer["streaming"].as_bool()), (Some(true), Some(true)), "{answer}");
    let state: Vec<Value> = (0..2).map(|_| next()).collect();
    assert!(state.iter().all(|app| app["type"] == "app" && app["status"] == "stopped"), "{state:?}");

    lazyrunner.press("U");
    let up = |key: &str| {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let event = next();
            if event["key"] == key && event["up"] == true {
                return event;
            }
            assert!(Instant::now() < deadline, "{key} never came up");
        }
    };
    assert_eq!(up("one")["port"], ports[0]);
    lazyrunner.quit();
    let rest: Vec<Value> = std::iter::from_fn(|| events.recv_timeout(Duration::from_secs(30)).ok()).collect();
    assert_eq!(rest.last().map(|event| event["type"].clone()), Some(json!("bye")), "{rest:?}");
    watching.join().unwrap();
}

/// `lazyrunner do` from a script: without an action it lists them, one that needs confirming is refused with its own
/// exit code and nothing happens, and with no lazyrunner open it says so with another.
#[test]
fn a_script_runs_an_action_with_lazyrunner_do() {
    let temp = TempDir::new("do");
    let (repo, profile) = two_servers(&temp, [31409, 31410]);
    let lazyrunner = Lazyrunner::start(&temp, &repo, &profile, json!({ "startupChecklist": false }), &[]);
    let run = |args: &[&str], ipc: &str| {
        let output = Command::new(BIN).arg("do").args(args).args(["--ipc", ipc]).current_dir(&repo).output().unwrap();
        (output.status.code(), String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let (listed, list) = run(&[], &lazyrunner.name);
    assert_eq!(listed, Some(0), "{list}");
    assert!(list.lines().any(|line| line.starts_with("run ")), "{list}");
    let confirm = Command::new(BIN).args(["do", "q", "--ipc", &lazyrunner.name]).current_dir(&repo).output().unwrap();
    let said = String::from_utf8_lossy(&confirm.stderr).into_owned();
    assert_eq!(confirm.status.code(), Some(4), "q needs confirming: {said}");
    assert!(lazyrunner.ask(json!({ "state": true }))["ok"] == true, "still open");
    let token = said.split("--confirm ").nth(1).unwrap_or_default().trim();
    assert_eq!(run(&["Q", "--confirm", token], &lazyrunner.name).0, Some(1), "not the action it was for");
    assert_eq!(run(&["run"], "e2e-nobody-listens").0, Some(3));
    lazyrunner.quit();
}
