//! A suite compared between two worktrees end to end (#118): two real lazyrunners, each on a checkout of its own with
//! an npm app whose tests differ, one of them asked over `lazyrunner mcp`. Needs node and npm (skipped without them).

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use lazyrunner_core::testing::{TempDir, has_tools, npm_app, write};
use serde_json::{Value, json};

const BIN: &str = env!("CARGO_BIN_EXE_lazyrunner");
const LONG: Duration = Duration::from_secs(60);
/// The keys row while the screen follows an agent.
const FOLLOWING: &str = "F   your keys back";
/// Plays jest: writes the results in tests.json where it's told to, after the time a run takes - a long one with a
/// file `hold` there.
const JEST: &str = "const fs = require('fs');
const to = process.argv.find(arg => arg.startsWith('--outputFile=')).slice('--outputFile='.length);
const tests = JSON.parse(fs.readFileSync('tests.json', 'utf8'));
const results = Object.entries(tests).map(([fullName, [status, duration]]) => ({ fullName, status, duration,
  failureMessages: status === 'failed' ? ['Expected: 15\\nReceived: 12.5\\n    at cart.spec.ts:12:5'] : [] }));
const now = Date.now();
setTimeout(() => {
  fs.writeFileSync(to, JSON.stringify({ startTime: now, testResults: [{ name: 'cart.spec.ts', endTime: now + 1500,
    message: '', assertionResults: results }] }));
  process.exit(results.some(test => test.status === 'failed') ? 1 : 0);
}, fs.existsSync('hold') ? 120000 : 1500);
";

/// A checkout of the shop with these tests: each its status and time.
fn checkout(temp: &TempDir, name: &str, tests: Value) -> PathBuf {
    let root = temp.join(name);
    write(root.join("Shop.sln"), "");
    let web = root.join("web");
    npm_app(&web, r#"{ "dev": "node serve.js 31455", "test": "node jest.js" }"#);
    write(web.join("jest.js"), JEST);
    write(web.join("tests.json"), &tests.to_string());
    root
}

struct Lazyrunner {
    child: Child,
    channel: String,
}

impl Lazyrunner {
    fn start(temp: &TempDir, root: &Path) -> Self {
        let channel = format!("e2e-suites-{}-{}", std::process::id(), root.file_name().unwrap().to_string_lossy());
        let child = Command::new(BIN)
            .args(["run", "--root"])
            .arg(root)
            .args(["--headless", "130x40", "--ipc", &channel])
            .env("LAZYRUNNER_STATE_DIR", temp.join("state"))
            .env("LAZYRUNNER_CONFIG_PATH", temp.join("config.json"))
            .env("LAZYRUNNER_PROFILES_DIR", temp.join("profiles"))
            .env("LAZYRUNNER_PROFILE", temp.join("shop.json"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("lazyrunner starts");
        let lazyrunner = Self { child, channel };
        until("the control channel", || lazyrunner.ask(json!({ "state": true }))["ok"] == true);
        lazyrunner
    }

    fn ask(&self, request: Value) -> Value {
        let output = Command::new(BIN).args(["ctl", &self.channel, &request.to_string()]).output().unwrap();
        serde_json::from_slice(&output.stdout).unwrap_or_default()
    }

    fn frame(&self) -> String {
        self.ask(json!({ "dump": true }))["frame"].as_str().unwrap_or_default().to_string()
    }

    /// [`until`], saying what's on its screen when it takes too long.
    fn until(&self, what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + LONG;
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}:\n{}", self.frame());
            thread::sleep(Duration::from_millis(200));
        }
    }

    fn quit(mut self) {
        self.ask(json!({ "action": "quit" }));
        until("it to quit", || self.child.try_wait().unwrap().is_some());
    }
}

impl Drop for Lazyrunner {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + LONG;
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(200));
    }
}

/// `compare` as an agent calls it: again when a busy machine keeps lazyrunner from answering in time.
fn compare(lazyrunner: &Lazyrunner, root: &Path, arguments: &Value) -> Value {
    let mut text = String::new();
    until("an answer to compare", || {
        text = call(lazyrunner, root, arguments);
        !text.starts_with("not_answering") && !text.contains("\"running\":true")
    });
    serde_json::from_str(&text).unwrap_or_else(|_| panic!("refused: {text}"))
}

/// One `compare` over a session of `lazyrunner mcp` in `root`: the text it answers.
fn call(lazyrunner: &Lazyrunner, root: &Path, arguments: &Value) -> String {
    let mut mcp = Command::new(BIN)
        .args(["mcp", "--ipc", &lazyrunner.channel])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("lazyrunner mcp starts");
    let mut stdin = mcp.stdin.take().unwrap();
    let calls = [
        ("initialize", json!({ "protocolVersion": "2025-06-18", "clientInfo": { "name": "e2e-agent" } })),
        ("tools/call", json!({ "name": "compare", "arguments": arguments })),
    ];
    let lines = BufReader::new(mcp.stdout.take().unwrap()).lines().map_while(Result::ok);
    let mut answers = lines.map(|line| serde_json::from_str::<Value>(&line).unwrap());
    let mut answer = None;
    for (id, (method, params)) in calls.into_iter().enumerate() {
        writeln!(stdin, "{}", json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).unwrap();
        // One at a time, as clients do: the server answers side by side, so a call sent along would have no name yet.
        answer = answers.find(|answer| answer["id"] == id);
    }
    drop(stdin);
    let _ = mcp.wait();
    let answer = answer.expect("an answer")["result"]["content"][0]["text"].clone();
    answer.as_str().unwrap_or_default().to_string()
}

#[test]
fn a_suite_runs_in_both_worktrees_lazyrunners_and_what_differs_comes_back() {
    if !has_tools(&["node", "npm"]) {
        eprintln!("skipped: this test needs node and npm");
        return;
    }
    let temp = TempDir::new("compare-suites");
    write(temp.join("config.json"), r#"{ "startupChecklist": false, "autoStartOnOpen": false }"#);
    let app = json!({ "key": "web", "name": "Web", "type": "npm", "dir": "web",
        "variants": [{ "script": "dev", "port": 31455 }] });
    let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "detect": { "anyFile": ["Shop.sln"] },
        "watch": ["web"], "apps": [app] });
    write(temp.join("shop.json"), &profile.to_string());
    let mine = checkout(
        &temp,
        "shop-main",
        json!({ "cart totals": ["passed", 12], "cart rounds": ["passed", 4], "cart imports": ["passed", 300] }),
    );
    let fix = checkout(
        &temp,
        "shop-fix",
        json!({ "cart totals": ["failed", 14], "cart wraps gifts": ["passed", 5], "cart imports": ["passed", 900] }),
    );
    let (here, there) = (Lazyrunner::start(&temp, &mine), Lazyrunner::start(&temp, &fix));

    until("the suites to be found", || {
        let ready = here.ask(json!({ "agent": { "v": 1, "op": "tests", "args": {}, "client": "e2e-agent" } }));
        ready["result"]["suites"].is_array()
    });
    let answer = compare(&here, &mine, &json!({ "suite": "Web" }));
    assert_eq!((&answer["same"], &answer["here"]["passed"]), (&json!(false), &json!(3)), "{answer}");
    let flipped = &answer["flipped"][0];
    assert_eq!((&flipped["test"], &flipped["fails_in"]), (&json!("cart totals"), &json!("shop-fix")), "{answer}");
    assert_eq!(flipped["message"], "Expected: 15\nReceived: 12.5");
    assert_eq!(answer["only_in_one"].as_array().unwrap().len(), 2, "{answer}");
    assert_eq!(answer["slower"][0]["slower_in"], "shop-fix", "{answer}");
    here.until("the list on screen", || here.frame().contains("fails in shop-fix"));

    // Again, from the keys this time, and the other one quits midway. F takes the keys back from following the agent -
    // once more for each other one that called: a tool of the developer's may ask every lazyrunner open.
    write(fix.join("web").join("hold"), "");
    here.until("the keys back", || {
        let following = here.frame().contains(FOLLOWING);
        if following {
            here.ask(json!({ "keys": "F" }));
        }
        !following
    });
    assert_eq!(here.ask(json!({ "keys": "T C" }))["ok"], true);
    here.until("the run there", || there.frame().contains("testing"));
    there.quit();
    here.until("it to say so", || here.frame().contains("the lazyrunner in shop-fix"));
    here.quit();
}
