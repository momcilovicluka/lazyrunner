//! `lazyrunner mcp`: an MCP server on stdin and stdout (JSON-RPC 2.0, one message per line) for an agent such as
//! Claude Code. It keeps nothing of its own: each tool asks the open lazyrunner over its control channel
//! (lazyrunner_ui::agent), so what the agent does happens in the lazyrunner the user watches. stdout carries only the
//! protocol. Every tool takes `wt`, the agent's folder when it works elsewhere than where the server started (a
//! worktree): the call goes to the lazyrunner of that folder, which may be a headless one started for it (`reach`).
//! With several agents in one worktree, each one's test results and waits are its own (1.158.0): `get_test_results`
//! asks for the caller's run, and `wait` for `build_done` or `tests_done` waits for the caller's build or test run
//! when it started one - queued at the machine's run gate first, perhaps.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use lazyrunner_core::changelog::VERSION;
use lazyrunner_core::ipc;
use lazyrunner_core::paths::Paths;
use lazyrunner_core::run::health::Metric;
use lazyrunner_core::run::instances;
use lazyrunner_ui::agent::{AGENT_LABEL, PROTOCOL};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc::{self, UnboundedSender};
use tokio::task::{AbortHandle, JoinSet};

use crate::profile_cli::install_dir;

mod burst;
mod compare;
mod compare_all;
mod compare_suites;
mod next;
mod query;
mod reach;
mod replay;
mod tools;

tokio::task_local! {
    /// The `wt` of the call being answered: the folder it's for, when not where the server started.
    static WT: Option<String>;
}

/// The MCP versions this server speaks, newest first; a client asking for another gets the newest.
const MCP_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// How long lazyrunner has to answer one request (its UI paused by a selection in its window doesn't answer).
const ASK_TIMEOUT: Duration = Duration::from_secs(10);
const WAIT_POLL: Duration = Duration::from_millis(500);
/// The envelope's field of wait's polls, and `get_test_results`' run when none is asked for: the caller's own.
const POLL: &str = "poll";
/// The envelope's field that, false, asks the screen not to follow a request.
const FOLLOW: &str = "follow";
const MINE: &str = "mine";
const WAIT_DEFAULT_SECS: u64 = 120;
const WAIT_MAX_SECS: u64 = 600;
/// What a tool answers at most; more is cut, with a note to ask for less.
const MAX_ANSWER_CHARS: usize = 60_000;
const WAITS: [&str; 11] = [
    "ready",
    "build_done",
    "tests_done",
    "lint_done",
    "migrations_checked",
    "task_done",
    "profile_done",
    "pull_done",
    "request",
    "error",
    RUNTIME_ALERT,
];
/// wait's condition for a .NET app's runtime alert (#119): thread pool starvation, time in GC, a heap that only
/// grows, exceptions.
const RUNTIME_ALERT: &str = "runtime_alert";
const NOT_OPEN: &str = "not_running: lazyrunner isn't open - ask the user to open it in the project's folder (run \
                        lazyrunner in a terminal there), then try again.";
/// Before and after the folders: lazyrunners are open, but none for the agent's folder.
const NOT_OPEN_HERE: &str = "not_running: ";
const OPEN_IT_HERE: &str = " - ask the user to open lazyrunner in a terminal in this folder, then try again.";
const ELEVATED: &str = "elevated: lazyrunner runs as Administrator and this agent doesn't, and Windows doesn't let a \
                        program that isn't elevated drive one that is - ask the user to quit lazyrunner (q) and open \
                        it again in a terminal that isn't \"Run as administrator\"";
const NOT_ANSWERING: &str = "not_answering: lazyrunner didn't answer in 10 s - it may be paused (a selection in its \
                             window); ask the user to look at it";
const INSTRUCTIONS: &str = "lazyrunner runs this project's apps (.NET APIs, npm frontends, and any command - a \
Python, Go or Rust service, a script) in a terminal the user watches, and builds, tests and checks migrations for \
them. While it's open, use its tools instead of running dotnet, npm or the apps' own commands yourself: what you do \
shows in its log. Start every turn with get_status - the user may have changed things \
since. Use wait instead of calling get_status in a loop. Keep get_logs small with since, grep or errors_only; after \
a failed build or a crash, get_errors has the error with its stack. For a slow or failing endpoint, get_requests \
(errors_only, sort slowest, endpoints) and get_request show what the app logged and queried while serving it. Tell \
the user before stopping or restarting apps \
they may be using. With restartOnCodeChange on (get_status settings), your own edits rebuild the running APIs by \
themselves a moment after the last save: wait for build_done instead of calling build. list_actions names \
everything else lazyrunner can do: run_action runs one by its key, press_keys presses keys for what no tool covers - \
reach for them and get_screen only when no dedicated tool does it, and ask the user before anything that needs \
confirm. The user follows your work on lazyrunner's screen - it goes to the view each call is about, as if they \
pressed its keys - so do things through lazyrunner's tools rather than by hand: database (op add) and \
switch_database rather than editing secrets.json, apply_migrations rather than dotnet ef, run_action or press_keys \
for the rest. Working in a git worktree or a folder other than where this server started? Pass `wt` with your \
folder.";
/// Names the agent in lazyrunner's log beside its client and worktree (`claude-code · fix-login · reviewer`).
const AGENT_ENV: &str = "LAZYRUNNER_AGENT";

/// How the server reaches the lazyrunner of a folder (the tests use a fake).
pub trait Channel: Send + Sync + 'static {
    /// Asks the lazyrunner of `folder` (none: where the server started).
    fn ask(&self, folder: Option<String>, body: Value) -> impl Future<Output = io::Result<Value>> + Send;
}

/// The control channel of the lazyrunner for the call's folder (#36), found again on every call - it may have
/// opened, closed or switched worktrees since, or be started for a tool call (`reach`; the tool list doesn't start
/// one); or a channel named on the command line.
enum ControlChannel {
    Found { paths: Box<Paths>, folder: PathBuf, spawning: tokio::sync::Mutex<()> },
    Named(String),
}

impl ControlChannel {
    async fn name(&self, folder: Option<String>) -> io::Result<String> {
        match self {
            Self::Named(name) => Ok(name.clone()),
            Self::Found { paths, folder: here, spawning } => {
                let folder = folder.map_or_else(|| here.clone(), PathBuf::from);
                let in_a_call = WT.try_with(|_| ()).is_ok();
                reach::channel(paths, &folder, in_a_call.then_some(spawning)).await
            }
        }
    }
}

/// Lazyrunners are open, but none for the agent's folder: which are.
#[derive(Debug)]
struct NoneHere(String);

impl std::fmt::Display for NoneHere {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.0)
    }
}

impl std::error::Error for NoneHere {}

impl Channel for ControlChannel {
    async fn ask(&self, folder: Option<String>, body: Value) -> io::Result<Value> {
        let name = self.name(folder).await?;
        match tokio::time::timeout(ASK_TIMEOUT, ipc::request(&name, &body)).await {
            Ok(answer) => answer,
            Err(_) => Err(io::Error::new(io::ErrorKind::TimedOut, "no answer")),
        }
    }
}

/// Who a request to the open lazyrunner is for.
#[derive(Clone, Copy)]
enum Asker {
    /// The agent, calling a tool: follow mode follows it.
    Agent,
    /// A wait asking again and again: it isn't followed and doesn't fill the agent's call history.
    Poll,
    /// This server itself, before the agent did anything: it isn't followed (#128).
    Server,
}

pub struct Server<C> {
    channel: C,
    /// The agent's folder (where the client started this server): actions elsewhere are refused.
    repo: Option<String>,
    /// The client's name, from `initialize`: the log names it.
    client: Mutex<String>,
    /// The agent's own name ([`AGENT_ENV`]), when it has one: the log names it too.
    label: Option<String>,
}

/// `lazyrunner mcp` (`ipc`: another control channel, for the tests).
pub fn run(ipc: Option<String>) -> Result<()> {
    let here = std::env::current_dir().ok();
    let channel = match (ipc, &here) {
        (Some(name), _) => ControlChannel::Named(name),
        (None, Some(folder)) => ControlChannel::Found {
            paths: Box::new(Paths::from_env(&install_dir())),
            folder: folder.clone(),
            spawning: tokio::sync::Mutex::new(()),
        },
        (None, None) => ControlChannel::Named(instances::legacy_channel(&Paths::from_env(&install_dir()).state_dir)),
    };
    let repo = here.map(|dir| dir.display().to_string());
    let mut server = Server::new(channel, repo);
    server.label = std::env::var(AGENT_ENV).ok().filter(|label| !label.trim().is_empty());
    let server = Arc::new(server);
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(serve(server))
}

/// Answers each message from stdin as it comes (a long wait doesn't hold up the others), one writer for stdout. A
/// cancelled request stops; once stdin closes (the client is gone), whatever still runs stops and the server ends.
async fn serve<C: Channel>(server: Arc<Server<C>>) -> Result<()> {
    let (out, mut outgoing) = mpsc::unbounded_channel::<Value>();
    let writer = tokio::spawn(async move {
        let mut stdout = tokio::io::stdout();
        while let Some(message) = outgoing.recv().await {
            let line = format!("{message}\n");
            if stdout.write_all(line.as_bytes()).await.is_err() || stdout.flush().await.is_err() {
                break;
            }
        }
    });
    let running: Arc<Mutex<HashMap<String, AbortHandle>>> = Arc::default();
    let mut tasks = JoinSet::new();
    let mut input = BufReader::new(tokio::io::stdin());
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        if input.read_until(b'\n', &mut bytes).await? == 0 {
            break;
        }
        // Bytes that aren't UTF-8 make a line that isn't JSON: it gets an error, not the end of the server.
        let line = String::from_utf8_lossy(&bytes).trim().to_string();
        if line.is_empty() {
            continue;
        }
        let message = serde_json::from_str::<Value>(&line).unwrap_or(Value::Null);
        if message["method"] == "notifications/cancelled" {
            let request = message["params"]["requestId"].to_string();
            if let Some(task) = running.lock().ok().and_then(|mut running| running.remove(&request)) {
                task.abort();
            }
            continue;
        }
        let id = message.get("id").map(Value::to_string);
        let (server, out, done) = (server.clone(), out.clone(), running.clone());
        let finished = id.clone();
        // Held while the task is registered, so a quick one can't finish before it is.
        let mut registry = running.lock().ok();
        let task = tasks.spawn(async move {
            if let Some(answer) = server.respond(&line, &out).await {
                let _ = out.send(answer);
            }
            if let (Some(id), Ok(mut running)) = (finished, done.lock()) {
                running.remove(&id);
            }
        });
        if let (Some(id), Some(registry)) = (id, registry.as_mut()) {
            registry.insert(id, task);
        }
        drop(registry);
        while tasks.try_join_next().is_some() {}
    }
    tasks.abort_all();
    while tasks.join_next().await.is_some() {}
    drop(out);
    let _ = writer.await;
    Ok(())
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// A tool's answer: text, an error when `failed`; cut when it is too long.
fn tool_result(text: String, failed: bool) -> Value {
    let text = match text.char_indices().nth(MAX_ANSWER_CHARS) {
        Some((cut, _)) => format!(
            "{}\n… cut at {MAX_ANSWER_CHARS} characters - ask for less (since, limit, grep, a suite)",
            &text[..cut]
        ),
        None => text,
    };
    json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
}

/// Why lazyrunner couldn't be asked: not open, not answering, run as Administrator while this isn't (Windows keeps
/// a program that isn't elevated from driving one that is), or the channel failing (it may be closing).
fn unreachable(error: &io::Error) -> String {
    match error.kind() {
        _ if error.get_ref().is_some_and(|inner| inner.is::<reach::Said>()) => error.to_string(),
        io::ErrorKind::NotFound if error.get_ref().is_some_and(|inner| inner.is::<NoneHere>()) => {
            format!("{NOT_OPEN_HERE}{error}{OPEN_IT_HERE}")
        }
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => NOT_OPEN.into(),
        io::ErrorKind::TimedOut => NOT_ANSWERING.into(),
        io::ErrorKind::PermissionDenied => ELEVATED.into(),
        _ => format!("channel_error: lazyrunner's control channel failed ({error}) - it may be closing; try again"),
    }
}

impl<C: Channel> Server<C> {
    pub fn new(channel: C, repo: Option<String>) -> Self {
        Self { channel, repo, client: Mutex::new("agent".into()), label: None }
    }

    /// The folder of the call being answered: its `wt` (against where the server started, when relative), else
    /// where the server started.
    fn folder(&self) -> Option<String> {
        let wt = WT.try_with(Clone::clone).ok().flatten();
        match (wt, &self.repo) {
            (Some(wt), Some(repo)) => Some(Path::new(repo).join(wt).display().to_string()),
            (Some(wt), None) => Some(wt),
            (None, repo) => repo.clone(),
        }
    }

    /// The answer to one message; none for a notification or a response.
    pub async fn respond(&self, line: &str, out: &UnboundedSender<Value>) -> Option<Value> {
        let message: Value = match serde_json::from_str(line) {
            Ok(message) => message,
            Err(error) => return Some(rpc_error(Value::Null, -32700, &format!("not JSON: {error}"))),
        };
        let id = message.get("id").cloned()?;
        let Some(method) = message["method"].as_str() else {
            let is_response = message.get("result").is_some() || message.get("error").is_some();
            return (!is_response).then(|| rpc_error(id, -32600, "not a request: it has no method"));
        };
        let params = &message["params"];
        let result = match method {
            "initialize" => self.initialize(params),
            "ping" => json!({}),
            "tools/list" => json!({ "tools": self.tools().await }),
            "tools/call" => match self.call(params, out).await {
                Some(result) => result,
                None => {
                    let name = params["name"].as_str().unwrap_or_default();
                    return Some(rpc_error(id, -32602, &format!("no tool '{name}'")));
                }
            },
            method => return Some(rpc_error(id, -32601, &format!("no method '{method}'"))),
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    fn initialize(&self, params: &Value) -> Value {
        if let Some(name) = params["clientInfo"]["name"].as_str().filter(|name| !name.is_empty())
            && let Ok(mut client) = self.client.lock()
        {
            *client = name.to_string();
        }
        let asked = params["protocolVersion"].as_str().unwrap_or_default();
        let version = MCP_VERSIONS.iter().find(|version| **version == asked).unwrap_or(&MCP_VERSIONS[0]);
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "lazyrunner", "version": VERSION },
            "instructions": INSTRUCTIONS,
        })
    }

    /// Asks the open lazyrunner; its refusal (or its absence) is the error.
    async fn agent(&self, op: &str, args: Value) -> Result<Value, String> {
        self.ask_agent(op, args, Asker::Agent).await
    }

    /// The agent request `op`, for `asker`.
    async fn ask_agent(&self, op: &str, args: Value, asker: Asker) -> Result<Value, String> {
        let client = self.client.lock().map(|client| client.clone()).unwrap_or_default();
        let folder = self.folder();
        let mut body = json!({ "agent": { "v": PROTOCOL, "op": op, "args": args, "client": client, "repo": folder } });
        if let Some(label) = &self.label {
            body["agent"][AGENT_LABEL] = json!(label);
        }
        match asker {
            Asker::Agent => {}
            Asker::Poll => body["agent"][POLL] = json!(true),
            Asker::Server => body["agent"][FOLLOW] = json!(false),
        }
        let answer = self.channel.ask(folder, body).await.map_err(|error| unreachable(&error))?;
        if answer["ok"] == true {
            return Ok(answer["result"].clone());
        }
        let why = answer["error"].as_str().unwrap_or("lazyrunner refused");
        let why = format!("{why}{}", answered_by(&answer["instance"]));
        match answer["code"].as_str() {
            Some(code) => Err(format!("{code}: {why}")),
            // Older than the agent channel: it doesn't know the request at all.
            None if why == "unknown request" => Err("protocol_mismatch: the open lazyrunner is older than \
                                                     lazyrunner mcp - ask the user to restart it (q, then lazyrunner)"
                .into()),
            None => Err(format!("refused: {why}")),
        }
    }

    async fn tools(&self) -> Vec<Value> {
        // The apps in the description, not as an enum: it would be stale once lazyrunner opens another project.
        // A client lists the tools as it connects: that alone doesn't take the user's keys (#128).
        let keys: Vec<String> = match self.ask_agent("status", json!({}), Asker::Server).await {
            Ok(status) => status["apps"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|app| app["key"].as_str())
                .map(String::from)
                .collect(),
            Err(_) => Vec::new(),
        };
        let apps = if keys.is_empty() { String::new() } else { format!(": {}", keys.join(", ")) };
        tools::list(&apps)
    }

    /// A tool's result, asked of the lazyrunner of its `wt`; none for a tool this server doesn't have.
    async fn call(&self, params: &Value, out: &UnboundedSender<Value>) -> Option<Value> {
        let mut args = params.get("arguments").cloned().filter(Value::is_object).unwrap_or_else(|| json!({}));
        let wt = args.as_object_mut().and_then(|args| args.remove(tools::WT));
        let wt = wt.as_ref().and_then(Value::as_str).map(str::trim).filter(|wt| !wt.is_empty()).map(String::from);
        WT.scope(wt, self.answer(params, args, out)).await
    }

    async fn answer(&self, params: &Value, args: Value, out: &UnboundedSender<Value>) -> Option<Value> {
        let outcome = match params["name"].as_str().unwrap_or_default() {
            "get_status" => self.agent("status", json!({})).await,
            "get_logs" => self.agent("logs", args).await,
            "get_errors" => self.agent("errors", args).await,
            "get_events" => self.agent("events", args).await,
            "get_requests" => self.agent("requests", args).await,
            "get_request" if !args["id"].is_u64() => Err("bad_args: which request? (an id from get_requests)".into()),
            "get_request" => self.agent("request", args).await,
            "compare" if args["suite"].is_string() => {
                self.compare_suites(&args, &params["_meta"]["progressToken"], out).await
            }
            "compare" if args["endpoints"] == true => self.compare_all(args).await,
            "replay_request" | "compare" | "burst" if !args["id"].is_u64() => {
                Err("bad_args: which request? (an id from get_requests)".into())
            }
            "replay_request" => self.replay(args).await,
            "compare" => self.compare(args).await,
            "burst" => self.burst(args).await,
            "get_screen" => self.screen().await,
            "start_apps" => self.agent("start", args).await,
            "stop_apps" => self.agent("stop", args).await,
            "restart_apps" => self.agent("restart", args).await,
            "build" => self.agent("build", args).await,
            "wait" => self.wait(&args, &params["_meta"]["progressToken"], out).await,
            "list_tests" => self.agent("tests", json!({})).await,
            "get_test_results" => {
                let mut args = args;
                if args["run"].is_null() {
                    args["run"] = json!(MINE);
                }
                self.agent("tests", args).await
            }
            "run_tests" => self.agent("run_tests", args).await,
            "profile_app" => self.agent("profile", args).await,
            "get_profile" => self.agent("profile_view", args).await,
            "stop_tests" => self.agent("stop_tests", json!({})).await,
            "run_lint" => self.agent("run_lint", args).await,
            "get_lint_results" => self.agent("lint", args).await,
            "stop_lint" => self.agent("stop_lint", json!({})).await,
            "get_migrations" => self.agent("migrations", json!({})).await,
            "get_view" => self.view(args).await,
            "database" => self.database(args).await,
            "query_database" if !args["sql"].is_string() => Err("bad_args: \"sql\" is the SELECT to run".into()),
            "query_database" => self.query(args).await,
            "get_stack" => self.agent("stack", json!({})).await,
            "get_health" => self.agent("health", json!({})).await,
            "get_dependencies" => self.agent("dependencies", args).await,
            "get_timeline" => self.agent("timeline", args).await,
            "get_start_sheet" => self.agent("sheet", args).await,
            "get_marks" => self.agent("marks", json!({})).await,
            "get_build" => self.agent("build_map", args).await,
            "check_migrations" => self.agent("check_migrations", args).await,
            "list_actions" => self.agent("actions", json!({})).await,
            "press_keys" => self.pressed(args).await,
            name @ ("run_action" | "switch_database" | "install_packages" | "apply_migrations" | "kill_port_holder"
            | "set_setting" | "run_task" | "open_in_editor" | "save_point" | "rewind" | "database_changes"
            | "drop_database" | "set_log_level") => self.agent(name, args).await,
            name => match tools::renamed(name) {
                Some(now) => Err(now),
                None => return None,
            },
        };
        Some(match outcome {
            Ok(Value::String(text)) => tool_result(text, false),
            // Compact: the indentation of pretty JSON is tokens the agent pays for and doesn't need.
            Ok(value) => tool_result(serde_json::to_string(&value).unwrap_or_default(), false),
            Err(why) => tool_result(why, true),
        })
    }

    /// get_view: the view `view` names, asked with the other arguments.
    async fn view(&self, mut args: Value) -> Result<Value, String> {
        let view = args.as_object_mut().and_then(|args| args.remove("view"));
        match view.as_ref().and_then(Value::as_str).filter(|view| tools::VIEWS.contains(view)) {
            Some(view) => self.agent(view, args).await,
            None => Err(format!("bad_args: \"view\" is one of {}", tools::VIEWS.join(", "))),
        }
    }

    /// database: the op `op` names, asked with the other arguments.
    async fn database(&self, mut args: Value) -> Result<Value, String> {
        let op = args.as_object_mut().and_then(|args| args.remove("op"));
        let wanted = op.as_ref().and_then(Value::as_str);
        match tools::DATABASE_OPS.iter().find(|(op, _)| Some(*op) == wanted) {
            Some((_, agent_op)) => self.agent(agent_op, args).await,
            None => {
                let ops: Vec<&str> = tools::DATABASE_OPS.iter().map(|(op, _)| *op).collect();
                Err(format!("bad_args: \"op\" is one of {}", ops.join(", ")))
            }
        }
    }

    /// press_keys, and the screen the keys left.
    async fn pressed(&self, args: Value) -> Result<Value, String> {
        let mut answer = self.agent("press_keys", args).await?;
        if let Ok(Value::String(frame)) = self.screen().await {
            answer["screen"] = json!(frame);
        }
        Ok(answer)
    }

    /// The frame the open lazyrunner draws next.
    async fn screen(&self) -> Result<Value, String> {
        let asked = self.channel.ask(self.folder(), json!({ "dump": true })).await;
        let answer = asked.map_err(|error| unreachable(&error))?;
        answer["frame"].as_str().map(|frame| Value::String(frame.to_string())).ok_or_else(|| {
            format!("lazyrunner couldn't show its screen: {}", answer["error"].as_str().unwrap_or("no frame"))
        })
    }

    /// Asks for the status until the condition holds or the time is up (a poll lazyrunner didn't answer counts as
    /// not done yet); tells a client that asked for progress what it waits for, every poll.
    async fn wait(&self, args: &Value, progress: &Value, out: &UnboundedSender<Value>) -> Result<Value, String> {
        let condition = args["for"].as_str().filter(|condition| WAITS.contains(condition));
        let Some(condition) = condition else {
            return Err(format!("bad_args: \"for\" is one of {}", WAITS.join(", ")));
        };
        let limit = args["timeout_sec"].as_u64().unwrap_or(WAIT_DEFAULT_SECS).clamp(1, WAIT_MAX_SECS);
        if let Some(next) = next::NEXT.iter().find(|(name, ..)| *name == condition) {
            return self.next(*next, args, limit, progress, out).await;
        }
        let started = Instant::now();
        let mut built = HashSet::new();
        let mut polls = 0u64;
        let mut mine = None;
        loop {
            let status = match self.ask_agent("status", json!({}), Asker::Poll).await {
                Ok(status) => Some(status),
                Err(why) if why == NOT_ANSWERING => None,
                Err(why) => return Err(why),
            };
            let waited = started.elapsed().as_secs();
            if let Some(status) = &status {
                built.extend(building_keys(status));
                if polls == 0 {
                    mine = own_run(condition, status);
                }
                let summary = match &mine {
                    Some(run) => own_done(run, status, &built),
                    None if condition == RUNTIME_ALERT => runtime_alert(status, args["app"].as_str()),
                    None => done(condition, status, &built),
                };
                if let Some(summary) = summary {
                    return Ok(json!({ "done": true, "waited_sec": waited, "summary": summary, "status": status }));
                }
            }
            if waited >= limit {
                let doing = status.as_ref().map_or("not answering".to_string(), busy);
                let summary = format!("still {doing} after {waited}s - call wait again, or look at get_status");
                return Ok(json!({ "done": false, "waited_sec": waited, "summary": summary, "status": status }));
            }
            polls += 1;
            let message = status.as_ref().map_or("lazyrunner isn't answering".to_string(), busy);
            self::progress(out, progress, polls, &message);
            tokio::time::sleep(WAIT_POLL).await;
        }
    }
}

/// Who answered a refusal (#36): the lazyrunner of which worktree, its checkout, branch, and whether it's headless.
fn answered_by(instance: &Value) -> String {
    let Some(worktree) = instance["worktree"].as_str() else { return String::new() };
    let mut said = format!(" (answered by the lazyrunner of {worktree} - {}", instance["root"].as_str().unwrap_or("?"));
    if let Some(branch) = instance["branch"].as_str() {
        said.push_str(&format!(", branch {branch}"));
    }
    if instance["headless"] == true {
        said.push_str(&format!(", headless, {}", instance["lifetime"].as_str().unwrap_or("detached")));
    }
    said.push(')');
    said
}

/// Tells a client that asked for progress (`token`) what a wait waits for.
fn progress(out: &UnboundedSender<Value>, token: &Value, polls: u64, message: &str) {
    if !token.is_null() {
        let params = json!({ "progressToken": token, "progress": polls, "message": message });
        let _ = out.send(json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": params }));
    }
}

fn names(status: &Value, keep: impl Fn(&Value) -> bool) -> Vec<&str> {
    status["apps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|app| keep(app))
        .filter_map(|app| app["name"].as_str())
        .collect()
}

/// The apps that build, or wait to, in this status.
fn building_keys(status: &Value) -> Vec<String> {
    let busy = &status["busy"];
    let queued = busy["build_queue"].as_array().into_iter().flatten();
    std::iter::once(&busy["build"]).chain(queued).filter_map(Value::as_str).map(String::from).collect()
}

/// A build runs or waits, or a rebuild after code changes is about to start.
fn building(status: &Value) -> bool {
    !building_keys(status).is_empty() || status["busy"]["rebuild_pending"] == true
}

/// The caller's own build, test or lint run that `build_done`, `tests_done` or `lint_done` waits for: its part of the status and its id,
/// while it runs or waits at the run gate.
fn own_run(condition: &str, status: &Value) -> Option<(&'static str, u64)> {
    let part = match condition {
        "build_done" => "build",
        "tests_done" => "tests",
        "lint_done" => "lint",
        _ => return None,
    };
    let run = &status["mine"][part];
    (run["over"] == false).then(|| run["run"].as_u64().map(|id| (part, id))).flatten()
}

/// How the caller's own run ended, once it has: the usual summary, and how its run went.
fn own_done((part, id): &(&'static str, u64), status: &Value, built: &HashSet<String>) -> Option<String> {
    let run = &status["mine"][*part];
    let over = run["run"].as_u64() != Some(*id) || run["over"] == true;
    if !over {
        return None;
    }
    let state = run["state"].as_str().unwrap_or("over");
    let usual = match *part {
        "build" => build_summary(status, built),
        "lint" => lint_summary(status),
        _ => {
            let tests = &status["tests"];
            format!("tests: {} passed, {} failed, {} skipped", tests["passed"], tests["failed"], tests["skipped"])
        }
    };
    Some(format!("your {part} run {id} {state} - {usual}"))
}

/// The open runtime alerts in `status`, of `app` when one is named, as wait says them; none while there's none.
fn runtime_alert(status: &Value, app: Option<&str>) -> Option<String> {
    let runtime =
        |alert: &&Value| Metric::ALL.iter().any(|metric| metric.runtime() && alert["metric"] == metric.name());
    let said: Vec<String> = status["alerts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(runtime)
        .filter(|alert| alert["acknowledged"] != true && app.is_none_or(|app| alert["app"] == app))
        .map(|alert| {
            let field = |name: &str| alert[name].as_str().unwrap_or_default().to_string();
            format!("{}: {} {} (target {})", field("app"), field("metric"), field("value"), field("target"))
        })
        .collect();
    (!said.is_empty()).then(|| format!("{} - get_health has the counters", said.join("; ")))
}

/// How the wait ended, when the condition holds; `built`: the apps seen building while waiting.
fn done(condition: &str, status: &Value, built: &HashSet<String>) -> Option<String> {
    let busy = &status["busy"];
    match condition {
        "build_done" if !building(status) => Some(build_summary(status, built)),
        "ready"
            if !building(status)
                && busy["npm"].is_null()
                && busy["getting_ready"].as_array().is_none_or(Vec::is_empty) =>
        {
            let up = names(status, |app| app["up"] == true);
            let down = names(status, |app| app["status"] == "exited" || app["status"] == "error");
            let mut summary =
                if up.is_empty() { "nothing is up".to_string() } else { format!("up: {}", up.join(", ")) };
            if !down.is_empty() {
                summary.push_str(&format!("; stopped with an error: {} (get_errors)", down.join(", ")));
            }
            Some(summary)
        }
        "tests_done" if busy["tests"] != true => {
            let tests = &status["tests"];
            Some(format!("tests: {} passed, {} failed, {} skipped", tests["passed"], tests["failed"], tests["skipped"]))
        }
        "lint_done" if busy["lint"] != true => Some(lint_summary(status)),
        "migrations_checked" if busy["migrations"] != true => Some("migrations checked (get_migrations)".into()),
        "profile_done" if busy["profiling"] != true => Some("the capture is done (get_profile)".into()),
        "pull_done" if busy["pull"] != true => Some("the pull is done (database op files says how it went)".into()),
        "task_done"
            if status["tasks"].as_array().is_none_or(|tasks| tasks.iter().all(|task| task["running"] != true)) =>
        {
            Some(task_summary(status))
        }
        _ => None,
    }
}

/// What the lint results found, for wait's lint_done.
fn lint_summary(status: &Value) -> String {
    let lint = &status["lint"];
    if lint.is_null() {
        return "nothing has linted".into();
    }
    let counted = |part: &str, what: &str| match lint[part].as_u64().unwrap_or(0) {
        0 => String::new(),
        count => format!(", {count} {what}"),
    };
    let stuck = counted("failed", "failed") + &counted("setup_errors", "can't lint");
    let errors = match lint["suppressed"].as_u64().unwrap_or(0) {
        0 => format!("{} errors", lint["errors"]),
        suppressed => format!("{} new errors, {suppressed} suppressed", lint["new"]),
    };
    format!("lint: {errors}, {} warnings, {} fixable{stuck} (get_lint_results)", lint["warnings"], lint["fixable"])
}

/// How the tasks' last runs went, for wait's task_done.
fn task_summary(status: &Value) -> String {
    let ran = status["tasks"].as_array().into_iter().flatten().filter(|task| !task["last"].is_null());
    let said: Vec<String> = ran
        .map(|task| {
            let (name, last) = (task["name"].as_str().unwrap_or_default(), &task["last"]);
            match last["ok"].as_bool() {
                Some(true) => format!("{name}: done in {} s", last["seconds"]),
                _ => format!("{name}: failed - {}", last["error"].as_str().unwrap_or("?")),
            }
        })
        .collect();
    if said.is_empty() { "no task has run".into() } else { said.join("; ") }
}

/// The builds that ran while waiting, and how they went; failures from before are said as such.
fn build_summary(status: &Value, built: &HashSet<String>) -> String {
    let apps: Vec<&Value> = status["apps"].as_array().into_iter().flatten().collect();
    let failed = |app: &&Value| {
        app["build_errors"]
            .as_u64()
            .map(|errors| format!("{} ({errors} errors)", app["name"].as_str().unwrap_or_default()))
    };
    let ran = |app: &&&Value| app["key"].as_str().is_some_and(|key| built.contains(key));
    let failures: Vec<String> = apps.iter().filter(ran).filter_map(failed).collect();
    let fine: Vec<&str> = apps
        .iter()
        .filter(ran)
        .filter(|app| app["build_errors"].is_null())
        .filter_map(|app| app["name"].as_str())
        .collect();
    let earlier: Vec<String> = apps.iter().filter(|app| !ran(app)).filter_map(failed).collect();
    let mut said = Vec::new();
    if built.is_empty() {
        said.push("no build ran while waiting".to_string());
    }
    if !fine.is_empty() {
        said.push(format!("built: {}", fine.join(", ")));
    }
    if !failures.is_empty() {
        said.push(format!("failed: {} (get_errors)", failures.join(", ")));
    }
    if !earlier.is_empty() {
        said.push(format!("still failing from an earlier build: {}", earlier.join(", ")));
    }
    said.join("; ")
}

/// What lazyrunner is busy with, for progress and a wait that timed out.
fn busy(status: &Value) -> String {
    let busy = &status["busy"];
    let queued: Vec<&str> =
        ["build", "tests", "lint"].iter().filter_map(|part| status["mine"][*part]["queued"].as_str()).collect();
    if !queued.is_empty() {
        return format!("your run is {}", queued.join(", "));
    }
    let name = |key: &Value| {
        let key = key.as_str().unwrap_or_default();
        names(status, |app| app["key"] == key).first().map_or(key.to_string(), |name| name.to_string())
    };
    let mut doing = Vec::new();
    if !busy["build"].is_null() {
        doing.push(format!("building {}", name(&busy["build"])));
    } else if busy["rebuild_pending"] == true {
        doing.push("about to rebuild after code changes".to_string());
    }
    if !busy["npm"].is_null() {
        doing.push(format!("installing {}'s packages", name(&busy["npm"])));
    }
    let waiting: Vec<String> = busy["getting_ready"].as_array().into_iter().flatten().map(name).collect();
    if !waiting.is_empty() {
        doing.push(format!("waiting for {} to answer", waiting.join(", ")));
    }
    if busy["tests"] == true {
        doing.push("running tests".into());
    }
    if busy["lint"] == true {
        doing.push("linting".into());
    }
    if busy["migrations"] == true {
        doing.push("checking migrations".into());
    }
    if doing.is_empty() { "busy".into() } else { doing.join(", ") }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    type Answer = Box<dyn Fn(&Value, usize) -> io::Result<Value> + Send + Sync>;

    /// A lazyrunner that answers with `answer` (the request, the number of the call) and records what it was asked.
    struct Fake {
        answer: Answer,
        asked: Mutex<Vec<Value>>,
        calls: AtomicUsize,
    }

    impl Channel for Fake {
        fn ask(&self, _folder: Option<String>, body: Value) -> impl Future<Output = io::Result<Value>> + Send {
            let call = self.calls.fetch_add(1, Ordering::SeqCst);
            let answer = (self.answer)(&body, call);
            self.asked.lock().unwrap().push(body);
            async move { answer }
        }
    }

    #[tokio::test]
    async fn each_call_finds_the_lazyrunner_open_for_the_agents_folder_or_says_which_are_open() {
        use lazyrunner_core::testing::{TempDir, other_lazyrunner};
        let temp = TempDir::new("mcp-resolve");
        let profiles = lazyrunner_core::profile::ProfileDirs {
            user: temp.join("profiles"),
            bundled: temp.join("bundled"),
            only: None,
        };
        let paths = Paths { config_file: temp.join("config.json"), state_dir: temp.join("state"), profiles };
        let spawning = tokio::sync::Mutex::new(());
        let channel = ControlChannel::Found { paths: Box::new(paths.clone()), folder: "C:/work/shop".into(), spawning };
        let found = |folder: &str| channel.name(Some(folder.into()));
        assert_eq!(channel.name(None).await.unwrap(), instances::legacy_channel(&paths.state_dir), "none registered");
        let shop = other_lazyrunner(&paths.state_dir, ("C:/work/shop", "shop", VERSION), &[]);
        assert_eq!(found("C:/work/elsewhere").await.unwrap(), shop.channel, "the only one open");
        let mut fix = shop.clone();
        (fix.root, fix.pid, fix.channel) = ("C:/work/shop-fix".into(), std::process::id(), "ctl-fix".into());
        instances::register(&paths.state_dir, fix).unwrap();
        assert_eq!(found("C:/work/shop-fix/web").await.unwrap(), "ctl-fix", "its wt");
        assert_eq!(channel.name(None).await.unwrap(), shop.channel, "where the server started");
        let none = found("C:/work/other").await.unwrap_err();
        let said = unreachable(&none);
        assert!(said.starts_with("not_running: No lazyrunner is open for C:/work/other"), "{said}");
        assert!(said.contains("C:/work/shop-fix") && said.ends_with(OPEN_IT_HERE), "{said}");
    }

    fn server(answer: impl Fn(&Value, usize) -> io::Result<Value> + Send + Sync + 'static) -> Server<Fake> {
        let fake = Fake { answer: Box::new(answer), asked: Mutex::new(Vec::new()), calls: AtomicUsize::new(0) };
        Server::new(fake, Some("C:/work/shop".into()))
    }

    fn status(build: Option<&str>, orders_errors: Option<u64>) -> Value {
        json!({
            "apps": [
                { "key": "orders", "name": "Orders", "up": build.is_none(), "status": "running", "build_errors": orders_errors },
                { "key": "shop", "name": "Shop", "up": false, "status": "stopped", "build_errors": null },
            ],
            "busy": { "build": build, "build_queue": [], "rebuild_pending": false, "getting_ready": [], "npm": null,
                      "tests": false, "migrations": false },
            "tests": { "passed": 3, "failed": 0, "skipped": 1 },
        })
    }

    fn open(result: Value) -> io::Result<Value> {
        Ok(json!({ "ok": true, "result": result }))
    }

    async fn ask(server: &Server<Fake>, message: Value) -> (Option<Value>, Vec<Value>) {
        let (out, mut sent) = mpsc::unbounded_channel();
        let answer = server.respond(&message.to_string(), &out).await;
        drop(out);
        let mut notes = Vec::new();
        while let Some(note) = sent.recv().await {
            notes.push(note);
        }
        (answer, notes)
    }

    fn text(answer: &Value) -> String {
        answer["result"]["content"][0]["text"].as_str().unwrap_or_default().to_string()
    }

    fn call(id: u64, name: &str, arguments: Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } })
    }

    #[tokio::test]
    async fn wait_for_tests_done_waits_for_the_callers_own_run_and_its_polls_say_so() {
        let tests = server(|_, call| {
            let mut answer = status(None, None);
            answer["busy"]["tests"] = json!(call == 0);
            let (state, over, queued) = match call {
                0 => ("queued", false, json!("queued behind shop (you): tests: Cart")),
                1 => ("running", false, Value::Null),
                _ => ("failed", true, Value::Null),
            };
            answer["mine"] =
                json!({ "build": null, "tests": { "run": 4, "state": state, "over": over, "queued": queued } });
            open(answer)
        });
        let wait = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "wait", "arguments": { "for": "tests_done" }, "_meta": { "progressToken": "t" } } });
        let (answer, notes) = ask(&tests, wait).await;
        let answer: Value = serde_json::from_str(&text(&answer.unwrap())).unwrap();
        assert_eq!(answer["summary"], "your tests run 4 failed - tests: 3 passed, 0 failed, 1 skipped");
        assert_eq!(notes[0]["params"]["message"], "your run is queued behind shop (you): tests: Cart");
        assert_eq!(notes.len(), 2, "not done while its own run ran, though no other tests did");
        let polled = tests.channel.asked.lock().unwrap().iter().all(|body| body["agent"][POLL] == true);
        assert!(polled, "wait's polls say they are");

        let results = server(|_, _| open(json!({ "suites": [] })));
        let (answer, _) = ask(&results, call(2, "get_test_results", json!({}))).await;
        assert!(answer.is_some());
        let asked = results.channel.asked.lock().unwrap();
        assert_eq!(asked[0]["agent"]["args"]["run"], MINE, "the caller's own run unless it asks for another");
        assert_eq!(asked[0]["agent"]["op"], "tests");
    }

    #[tokio::test]
    async fn initialize_picks_a_version_both_speak_and_names_the_client_in_what_it_asks() {
        let server = server(|_, _| open(status(None, None)));
        let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-03-26", "clientInfo": { "name": "claude-code" } } });
        let (answer, _) = ask(&server, hello).await;
        let result = &answer.unwrap()["result"];
        assert_eq!(result["protocolVersion"], "2025-03-26");
        assert_eq!(result["serverInfo"]["name"], "lazyrunner");
        assert!(result["instructions"].as_str().unwrap().contains("get_status"));
        let future =
            json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize", "params": { "protocolVersion": "2099-01-01" } });
        assert_eq!(ask(&server, future).await.0.unwrap()["result"]["protocolVersion"], MCP_VERSIONS[0]);

        let (answer, _) = ask(&server, call(3, "get_status", json!({}))).await;
        let answer = answer.unwrap();
        assert_eq!(answer["result"]["isError"], false);
        assert!(text(&answer).contains("\"orders\""));
        let asked = server.channel.asked.lock().unwrap().last().cloned().unwrap();
        assert_eq!(asked["agent"]["op"], "status");
        assert_eq!(asked["agent"]["v"], PROTOCOL);
        assert_eq!(asked["agent"]["client"], "claude-code");
        assert_eq!(asked["agent"]["repo"], "C:/work/shop");
    }

    /// A client lists the tools as it connects, before its agent does anything (#128).
    #[tokio::test]
    async fn listing_the_tools_asks_not_to_be_followed_and_a_call_does_not() {
        let server = server(|_, _| open(status(None, None)));
        let last = || server.channel.asked.lock().unwrap().last().cloned().unwrap()["agent"].clone();
        ask(&server, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })).await;
        assert_eq!((&last()["op"], &last()["follow"]), (&json!("status"), &json!(false)));
        ask(&server, call(2, "get_status", json!({}))).await;
        assert_eq!((&last()["op"], &last()["follow"]), (&json!("status"), &Value::Null));
    }

    #[tokio::test]
    async fn notifications_and_responses_get_no_answer_and_bad_messages_get_errors() {
        let server = server(|_, _| open(json!({})));
        let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert_eq!(ask(&server, note).await.0, None);
        let response = json!({ "jsonrpc": "2.0", "id": 9, "result": {} });
        assert_eq!(ask(&server, response).await.0, None, "a client's answer to nothing we asked");
        let ping = json!({ "jsonrpc": "2.0", "id": "p", "method": "ping" });
        assert_eq!(ask(&server, ping).await.0.unwrap()["result"], json!({}));
        let unknown = json!({ "jsonrpc": "2.0", "id": 7, "method": "resources/list" });
        assert_eq!(ask(&server, unknown).await.0.unwrap()["error"]["code"], -32601);
        let no_method = json!({ "jsonrpc": "2.0", "id": 8 });
        assert_eq!(ask(&server, no_method).await.0.unwrap()["error"]["code"], -32600);
        assert_eq!(ask(&server, call(10, "fly", json!({}))).await.0.unwrap()["error"]["code"], -32602);
        let (out, _sent) = mpsc::unbounded_channel();
        assert_eq!(server.respond("{nope", &out).await.unwrap()["error"]["code"], -32700);
    }

    #[tokio::test]
    async fn the_tools_name_the_apps_and_each_way_of_not_getting_an_answer_says_what_it_is() {
        let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let (answer, _) = ask(&server(|_, _| open(status(None, None))), list.clone()).await;
        let tools = answer.unwrap()["result"]["tools"].as_array().unwrap().clone();
        let tool = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap().clone();
        let app = &tool("start_apps")["inputSchema"]["properties"]["app"];
        assert!(app["enum"].is_null() && app["description"].as_str().unwrap().contains(": orders, shop)"), "{app}");
        assert_eq!(tool("get_logs")["annotations"]["readOnlyHint"], true);
        assert_eq!(tool("get_request")["annotations"]["readOnlyHint"], true);
        assert_eq!(tool("get_request")["inputSchema"]["required"], json!(["id"]));
        let replay = tool("replay_request")["annotations"].clone();
        assert_eq!(replay, json!({ "readOnlyHint": false, "openWorldHint": false, "destructiveHint": true }));
        assert_eq!(tool("build")["annotations"]["readOnlyHint"], false);

        let with = |kind: io::ErrorKind| server(move |_, _| Err(io::Error::new(kind, "no")));
        let closed = with(io::ErrorKind::NotFound);
        let (answer, _) = ask(&closed, list).await;
        assert!(answer.unwrap()["result"]["tools"].as_array().is_some_and(|tools| tools.len() == 51));
        let status_call = call(2, "get_status", json!({}));
        let answer = ask(&closed, status_call.clone()).await.0.unwrap();
        assert_eq!(answer["result"]["isError"], true);
        assert!(text(&answer).starts_with("not_running: lazyrunner isn't open"));
        let paused = text(&ask(&with(io::ErrorKind::TimedOut), status_call.clone()).await.0.unwrap());
        assert!(paused.starts_with("not_answering:"), "{paused}");
        let broken = text(&ask(&with(io::ErrorKind::UnexpectedEof), status_call.clone()).await.0.unwrap());
        assert!(broken.starts_with("channel_error:"), "{broken}");
        let elevated = text(&ask(&with(io::ErrorKind::PermissionDenied), status_call.clone()).await.0.unwrap());
        assert!(elevated.starts_with("elevated: lazyrunner runs as Administrator"), "{elevated}");

        let refusing = server(|_, _| Ok(json!({ "ok": false, "code": "busy", "error": "Orders is building" })));
        assert_eq!(text(&ask(&refusing, status_call.clone()).await.0.unwrap()), "busy: Orders is building");
        let older = server(|_, _| Ok(json!({ "ok": false, "error": "unknown request" })));
        assert!(text(&ask(&older, status_call.clone()).await.0.unwrap()).starts_with("protocol_mismatch:"));
        let closing = server(|_, _| Ok(json!({ "ok": false, "error": "lazyrunner is closing" })));
        assert_eq!(text(&ask(&closing, status_call).await.0.unwrap()), "refused: lazyrunner is closing");
    }

    #[tokio::test]
    async fn wt_sends_a_call_to_the_lazyrunner_of_that_folder_and_a_refusal_says_which_answered() {
        let mut server = server(|body, _| match body["agent"]["op"].as_str() {
            Some("build") => Ok(json!({ "ok": false, "code": "busy", "error": "Orders is building", "instance": {
                "worktree": "shop-fix", "root": "C:/work/shop-fix", "branch": "fix", "headless": true,
                "lifetime": "session" } })),
            _ => open(json!({ "ok": true })),
        });
        server.label = Some("reviewer".into());
        let asked =
            |server: &Server<Fake>| server.channel.asked.lock().unwrap().last().cloned().unwrap()["agent"].clone();
        ask(&server, call(1, "start_apps", json!({ "app": "orders", "wt": "C:/work/shop-fix" }))).await;
        let agent = asked(&server);
        assert_eq!(
            (agent["repo"].clone(), agent["args"].clone()),
            (json!("C:/work/shop-fix"), json!({ "app": "orders" }))
        );
        assert_eq!(agent[AGENT_LABEL], "reviewer", "LAZYRUNNER_AGENT names the agent");
        ask(&server, call(2, "start_apps", json!({ "wt": "../shop-fix" }))).await;
        let relative = asked(&server)["repo"].as_str().unwrap_or_default().replace('\\', "/");
        assert_eq!(relative, "C:/work/shop/../shop-fix", "against where the server started");
        ask(&server, call(3, "get_status", json!({}))).await;
        assert_eq!(asked(&server)["repo"], "C:/work/shop", "no wt: where the server started");
        let refused = text(&ask(&server, call(4, "build", json!({ "wt": "C:/work/shop-fix" }))).await.0.unwrap());
        let by = " (answered by the lazyrunner of shop-fix - C:/work/shop-fix, branch fix, headless, session)";
        assert_eq!(refused, format!("busy: Orders is building{by}"));
    }

    #[test]
    fn a_refusal_said_by_the_server_itself_goes_to_the_agent_as_it_is() {
        let said = "needs_trust: ask the user to open lazyrunner in C:/work/shop-fix once and trust its profile";
        assert_eq!(unreachable(&io::Error::other(reach::Said(said.into()))), said);
    }

    #[tokio::test]
    async fn get_view_and_database_ask_for_their_op_and_a_merged_tool_says_what_it_is_now() {
        let server = server(|_, _| open(json!({ "kinds": [] })));
        let asked = || server.channel.asked.lock().unwrap().last().cloned().unwrap()["agent"].clone();
        let answer =
            ask(&server, call(1, "get_view", json!({ "view": "durations", "kind": "build" }))).await.0.unwrap();
        assert_eq!(answer["result"]["isError"], false);
        assert_eq!((asked()["op"].clone(), asked()["args"].clone()), (json!("durations"), json!({ "kind": "build" })));
        ask(&server, call(2, "database", json!({ "op": "copy", "database": "Shop", "name": "Shop_2" }))).await;
        assert_eq!(asked()["op"], "copy_database");
        assert_eq!(asked()["args"], json!({ "database": "Shop", "name": "Shop_2" }));
        ask(&server, call(3, "database", json!({ "op": "files" }))).await;
        assert_eq!(asked()["op"], "database_files");
        ask(&server, call(32, "get_view", json!({ "view": "settings" }))).await;
        assert_eq!(asked()["op"], "settings", "every setting and profile field (#115)");
        let setting = json!({ "setting": "keepPulled", "value": 3, "scope": "profile" });
        ask(&server, call(33, "set_setting", setting.clone())).await;
        assert_eq!((asked()["op"].clone(), asked()["args"].clone()), (json!("set_setting"), setting));
        ask(&server, call(30, "database", json!({ "op": "pull", "source": "qa", "confirm": true }))).await;
        assert_eq!(
            (asked()["op"].clone(), asked()["args"].clone()),
            (json!("pull_database"), json!({ "source": "qa", "confirm": true }))
        );
        ask(&server, call(31, "database", json!({ "op": "sync", "apply": "both", "confirm": true }))).await;
        assert_eq!(
            (asked()["op"].clone(), asked()["args"].clone()),
            (json!("sync_databases"), json!({ "apply": "both", "confirm": true }))
        );

        let calls = server.channel.calls.load(Ordering::SeqCst);
        let wrong = text(&ask(&server, call(4, "get_view", json!({ "view": "weather" }))).await.0.unwrap());
        assert!(wrong.starts_with("bad_args: \"view\" is one of changelog, durations"), "{wrong}");
        let wrong = text(&ask(&server, call(5, "database", json!({}))).await.0.unwrap());
        assert!(wrong.starts_with("bad_args: \"op\" is one of add, copy"), "{wrong}");
        let old = ask(&server, call(6, "get_ports", json!({}))).await.0.unwrap();
        assert_eq!(old["result"]["isError"], true);
        assert_eq!(text(&old), "renamed: get_ports is now get_view with view \"ports\" - call that instead");
        let old = text(&ask(&server, call(7, "add_database", json!({ "name": "Shop_2" }))).await.0.unwrap());
        assert_eq!(old, "renamed: add_database is now database with op \"add\" - call that instead");
        assert_eq!(server.channel.calls.load(Ordering::SeqCst), calls, "none of them reached lazyrunner");
    }

    #[tokio::test]
    async fn replay_request_sends_the_request_from_here_and_answers_with_the_one_the_app_logged() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (told, heard) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let (mut asked, mut chunk) = (Vec::new(), [0; 1024]);
            while !String::from_utf8_lossy(&asked).ends_with("{\"qty\":2}") {
                match stream.read(&mut chunk) {
                    Ok(read) if read > 0 => asked.extend_from_slice(&chunk[..read]),
                    _ => break,
                }
            }
            let _ = stream.write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n");
            let _ = told.send(String::from_utf8_lossy(&asked).to_string());
        });
        let url = format!("http://127.0.0.1:{port}/api/orders");
        let replaying = server(move |body, _| match body["agent"]["op"].as_str() {
            Some("replay") => open(json!({ "method": "POST", "url": url, "since": 40,
                "content_type": "application/json", "recorded_body": "9" })),
            _ => open(json!({ "id": 41, "status": 201, "ms": 12.5,
                "compare": { "baseline": 7, "digest": "1 row differs", "differs": [] } })),
        });
        let arguments = json!({ "id": 7, "confirm": true, "body": "{\"qty\":2}",
            "headers": { "Authorization": "Bearer abc", "X-Tenant": "shop" } });
        let answer = ask(&replaying, call(1, "replay_request", arguments)).await.0.unwrap();
        assert_eq!(answer["result"]["isError"], false, "{answer}");
        let said = text(&answer);
        let answer: Value = serde_json::from_str(&said).unwrap();
        assert_eq!((answer["id"].clone(), answer["status"].clone()), (json!(41), json!(201)));
        assert_eq!(answer["compare"]["digest"], "1 row differs");
        assert_eq!(answer["sent"]["headers"]["Authorization"], "***");
        assert_eq!(answer["sent"]["headers"]["Content-Type"], "application/json", "the type it was logged with");
        assert_eq!(answer["sent"]["body_bytes"], 9);
        assert!(!said.contains("Bearer") && answer["note"].is_null(), "{said}");
        let sent = heard.recv_timeout(Duration::from_secs(5)).unwrap().to_lowercase();
        assert!(sent.starts_with("post /api/orders http/1.1") && sent.contains("authorization: bearer abc"), "{sent}");
        assert!(sent.contains("x-tenant: shop") && sent.ends_with("{\"qty\":2}"), "{sent}");
        let asked = replaying.channel.asked.lock().unwrap().clone();
        assert_eq!(asked[0]["agent"]["args"]["headers"], json!(["Authorization", "X-Tenant"]));
        assert!(!asked.iter().any(|body| body.to_string().contains("Bearer")), "no secret reaches lazyrunner");

        let asking =
            server(|_, _| Ok(json!({ "ok": false, "code": "needs_confirm", "error": "sending POST /x again" })));
        let refused = text(&ask(&asking, call(2, "replay_request", json!({ "id": 7 }))).await.0.unwrap());
        assert_eq!(refused, "needs_confirm: sending POST /x again");
        let elsewhere = server(|_, _| open(json!({ "method": "GET", "url": "http://example.test/", "since": 1 })));
        let refused = text(&ask(&elsewhere, call(3, "replay_request", json!({ "id": 7 }))).await.0.unwrap());
        assert!(refused.starts_with("not_sent: GET http://example.test/ - "), "{refused}");
        let missing = text(&ask(&elsewhere, call(4, "replay_request", json!({}))).await.0.unwrap());
        assert!(missing.starts_with("bad_args: which request?"), "{missing}");
    }

    #[tokio::test]
    async fn compare_sends_the_request_to_both_worktrees_and_answers_with_what_differs() {
        use std::io::{Read, Write};
        let serve = |body: &'static str| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://127.0.0.1:{}/api/orders/7", listener.local_addr().unwrap().port());
            let heard = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut asked = [0; 2048];
                let read = stream.read(&mut asked).unwrap();
                let length = body.len();
                stream
                    .write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n{body}").as_bytes())
                    .unwrap();
                String::from_utf8_lossy(&asked[..read]).to_lowercase()
            });
            (url, heard)
        };
        let (here, first) = serve(r#"{"total":12,"etag":"a","token":"s1"}"#);
        let (there, second) = serve(r#"{"total":15,"etag":"b","token":"s2"}"#);
        let comparing = server(move |_, _| {
            open(json!({ "method": "GET", "here": { "worktree": "fix-login", "url": here },
                "there": { "worktree": "main", "url": there }, "shared_database": "Shop", "ignore": ["$.etag"],
                "content_type": "", "recorded_body": "" }))
        });
        let arguments = json!({ "id": 7, "with": "main", "headers": { "Authorization": "Bearer abc" } });
        let said = text(&ask(&comparing, call(1, "compare", arguments)).await.0.unwrap());
        let answer: Value = serde_json::from_str(&said).unwrap();
        assert_eq!(
            (answer["same"].clone(), answer["count"].clone(), answer["ignored"].clone()),
            (json!(false), json!(2), json!(1))
        );
        let total = json!({ "at": "$.total", "change": "changed", "here": "12", "there": "15" });
        assert_eq!(answer["differences"][0], total);
        assert_eq!(answer["differences"][1]["here"], "***", "a secret's value isn't said");
        assert_eq!(
            (answer["here"]["worktree"].as_str(), answer["there"]["status"].as_u64()),
            (Some("fix-login"), Some(200))
        );
        assert_eq!(answer["shared_database"], "Shop");
        assert!(answer["note"].is_null() && !said.contains("Bearer"), "{said}");
        for heard in [first, second] {
            assert!(heard.join().unwrap().contains("authorization: bearer abc"), "both got the header");
        }
        let asked = comparing.channel.asked.lock().unwrap().clone();
        assert_eq!(asked[0]["agent"]["args"]["with"], "main");
        assert!(!asked.iter().any(|body| body.to_string().contains("Bearer")), "no secret reaches lazyrunner");
        let missing = text(&ask(&comparing, call(2, "compare", json!({}))).await.0.unwrap());
        assert!(missing.starts_with("bad_args: which request?"), "{missing}");
    }

    #[tokio::test]
    async fn compare_with_endpoints_lists_those_that_differ_and_names_what_isnt_sent() {
        use std::io::{Read, Write};
        let serve = |total: u32| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            std::thread::spawn(move || {
                for mut stream in listener.incoming().flatten() {
                    let mut asked = [0; 2048];
                    let read = stream.read(&mut asked).unwrap_or(0);
                    let orders = String::from_utf8_lossy(&asked[..read]).contains("/api/orders");
                    let body = if orders { format!("{{\"total\":{total}}}") } else { "[]".to_string() };
                    let head =
                        format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    let _ = stream.write_all((head + &body).as_bytes());
                }
            });
            port
        };
        let (here, there) = (serve(12), serve(15));
        let comparing = server(move |_, _| {
            let target = |id: u64, path: &str| {
                json!({ "id": id, "app": "orders", "path": path,
                    "here": format!("http://127.0.0.1:{here}{path}"), "there": format!("http://127.0.0.1:{there}{path}") })
            };
            open(json!({ "here": "fix-login", "there": "main", "shared_database": "Shop", "ignore": [],
                "targets": [target(3, "/api/products"), target(7, "/api/orders/7")],
                "others": [{ "id": 9, "method": "POST", "path": "/api/orders" }], "skipped": [], "left_out": [] }))
        });
        let arguments = json!({ "endpoints": true, "headers": { "Authorization": "Bearer abc" } });
        let said = text(&ask(&comparing, call(1, "compare", arguments)).await.0.unwrap());
        let answer: Value = serde_json::from_str(&said).unwrap();
        assert_eq!(answer["compared"], 2, "{said}");
        let differs = &answer["endpoints"][0];
        assert_eq!((&differs["id"], &differs["verdict"]), (&json!(7), &json!("differs")), "{said}");
        assert_eq!((&differs["differences"], &differs["first"]), (&json!(1), &json!("$.total")), "{said}");
        // The products are the same in both; on a busy machine one server may have taken long enough to be said slower.
        let listed = answer["endpoints"].as_array().unwrap();
        assert_eq!(answer["same"].as_u64().unwrap() as usize + listed.len(), 2, "{said}");
        let slower = |verdict: &Value| verdict.as_str().is_some_and(|verdict| verdict.starts_with("slower_"));
        assert!(listed[1..].iter().all(|other| other["id"] == 3 && slower(&other["verdict"])), "{said}");
        assert_eq!(answer["not_sent"]["requests"][0]["method"], "POST");
        let asked = comparing.channel.asked.lock().unwrap().clone();
        assert_eq!(asked[0]["agent"]["args"]["endpoints"], true);
        assert!(!asked.iter().any(|body| body.to_string().contains("Bearer")), "no secret reaches lazyrunner");
        let both = call(2, "compare", json!({ "endpoints": true, "id": 7 }));
        let refused = text(&ask(&comparing, both).await.0.unwrap());
        assert!(refused.starts_with("bad_args: either"), "{refused}");
    }

    #[tokio::test]
    async fn compare_with_a_suite_asks_until_both_runs_are_over() {
        let comparing = server(|body, call| match (body["agent"]["op"].as_str(), call) {
            (Some("compare"), _) => open(json!({ "id": 3, "doing": "compares Cart with main" })),
            (_, 1) => open(json!({ "running": true, "doing": "fix-login: testing · main: 3/40 tests" })),
            _ => open(json!({ "suite": "dotnet:cart", "same": true, "flipped": [] })),
        });
        let asking = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "compare",
            "arguments": { "suite": "Cart", "with": "main" }, "_meta": { "progressToken": "t" } } });
        let (answer, notes) = ask(&comparing, asking).await;
        let answer: Value = serde_json::from_str(&text(&answer.unwrap())).unwrap();
        assert_eq!(answer["same"], true, "{answer}");
        assert_eq!(notes[0]["params"]["message"], "fix-login: testing · main: 3/40 tests");
        let asked = comparing.channel.asked.lock().unwrap().clone();
        assert_eq!(asked[0]["agent"]["args"], json!({ "suite": "Cart", "with": "main" }));
        assert_eq!((&asked[1]["agent"]["args"]["id"], &asked[1]["agent"][POLL]), (&json!(3), &json!(true)));
        for (field, value) in [("id", json!(7)), ("endpoints", json!(true)), ("body", json!("{}"))] {
            let both = call(2, "compare", json!({ "suite": "Cart", field: value }));
            let refused = text(&ask(&comparing, both).await.0.unwrap());
            assert!(refused.starts_with("bad_args: a suite"), "{refused}");
        }
    }

    #[tokio::test]
    async fn burst_sends_the_request_many_times_and_lazyrunner_compares_it() {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/api/orders/7", listener.local_addr().unwrap().port());
        let signed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let heard = Arc::clone(&signed);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let heard = Arc::clone(&heard);
                std::thread::spawn(move || {
                    let mut stream = BufReader::new(stream);
                    let mut line = String::new();
                    while stream.read_line(&mut line).is_ok_and(|read| read > 0) {
                        if line.to_lowercase().starts_with("authorization: bearer abc") {
                            heard.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        }
                        if line == "\r\n" {
                            stream.get_mut().write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").unwrap();
                        }
                        line.clear();
                    }
                });
            }
        });
        let bursting = server(move |body, _| match body["agent"]["op"].as_str() {
            Some("burst") => open(json!({ "app": "orders", "method": "GET", "path": "/api/orders/7", "url": url,
                "settings": { "length": { "requests": 20 }, "concurrency": 4, "ramp_up": 0.0 },
                "there": { "worktree": "main", "url": url }, "content_type": "", "recorded_body": "52" })),
            _ => open(json!({ "compared": [{ "with": "main", "verdict": "same" }] })),
        });
        let arguments =
            json!({ "id": 7, "requests": 20, "with": "main", "headers": { "Authorization": "Bearer abc" } });
        let said = text(&ask(&bursting, call(1, "burst", arguments)).await.0.unwrap());
        let answer: Value = serde_json::from_str(&said).unwrap();
        assert_eq!((answer["answered"].as_u64(), answer["errors"].as_u64()), (Some(20), Some(0)), "{said}");
        assert!(answer["ms"]["p95"].is_number() && answer["there"]["answered"] == 20, "{said}");
        assert_eq!(answer["compared"][0]["with"], "main");
        assert!(answer["note"].as_str().unwrap().contains("its 52-byte body isn't recorded"), "{said}");
        assert_eq!(signed.load(std::sync::atomic::Ordering::SeqCst), 40, "each of both got the header");
        let asked = bursting.channel.asked.lock().unwrap().clone();
        assert_eq!(asked[0]["agent"]["args"]["requests"], 20);
        assert_eq!(asked.last().unwrap()["agent"]["args"]["summary"]["done"], 20);
        assert!(!asked.iter().any(|body| body.to_string().contains("Bearer")), "no secret reaches lazyrunner");
    }

    #[tokio::test]
    async fn query_database_starts_the_query_and_asks_for_its_answer_until_its_there() {
        let querying = server(|body, call| match (body["agent"]["op"].as_str(), call) {
            (Some("query_database"), _) => {
                open(json!({ "id": 7, "database": "Shop @ localhost", "doing": "queries Shop" }))
            }
            (_, 1) => open(json!({ "running": true })),
            _ => open(json!({ "columns": ["Id"], "rows": [[1]], "count": 1, "more": false, "ms": 12 })),
        });
        let arguments = json!({ "sql": "SELECT Id FROM Orders", "max_rows": 5 });
        let answer = ask(&querying, call(1, "query_database", arguments)).await.0.unwrap();
        assert_eq!(answer["result"]["isError"], false, "{answer}");
        assert_eq!(
            text(&answer),
            r#"{"database":"Shop @ localhost","columns":["Id"],"rows":[[1]],"count":1,"more":false,"ms":12}"#
        );
        let asked = querying.channel.asked.lock().unwrap().clone();
        assert_eq!(asked[0]["agent"]["args"], json!({ "sql": "SELECT Id FROM Orders", "max_rows": 5 }));
        assert_eq!(
            (asked.len(), asked[2]["agent"]["op"].clone(), asked[2]["agent"]["args"].clone()),
            (3, json!("query_result"), json!({ "id": 7 }))
        );

        let failing = server(|body, _| match body["agent"]["op"].as_str() {
            Some("query_database") => open(json!({ "id": 8, "database": "Shop @ localhost" })),
            _ => Ok(json!({ "ok": false, "code": "sql_error", "error": "Invalid object name 'Nope'." })),
        });
        let failed = ask(&failing, call(2, "query_database", json!({ "sql": "SELECT * FROM Nope" }))).await.0.unwrap();
        assert_eq!(
            (text(&failed), failed["result"]["isError"].clone()),
            ("sql_error: Invalid object name 'Nope'.".to_string(), json!(true))
        );
        let missing = text(&ask(&failing, call(3, "query_database", json!({}))).await.0.unwrap());
        assert!(missing.starts_with("bad_args: \"sql\""), "{missing}");
    }

    #[tokio::test]
    async fn wait_asks_until_the_build_is_done_and_says_what_was_built_with_progress_meanwhile() {
        // Orders builds for two polls and fails; Shop failed earlier and wasn't built since.
        let building = server(|_, call| {
            let mut answer = status(if call < 2 { Some("orders") } else { None }, (call >= 2).then_some(3));
            answer["apps"][1]["build_errors"] = json!(1);
            open(answer)
        });
        let wait = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "wait", "arguments": { "for": "build_done" }, "_meta": { "progressToken": "t1" } } });
        let (answer, notes) = ask(&building, wait).await;
        let answer: Value = serde_json::from_str(&text(&answer.unwrap())).unwrap();
        assert_eq!(answer["done"], true);
        assert_eq!(
            answer["summary"],
            "failed: Orders (3 errors) (get_errors); still failing from an earlier build: Shop (1 errors)"
        );
        let progress: Vec<&Value> = notes.iter().map(|note| &note["params"]["progress"]).collect();
        assert_eq!(progress, [&json!(1), &json!(2)], "increasing, once per poll that wasn't done");
        assert_eq!(notes[0]["params"]["message"], "building Orders");

        let nothing = server(|_, _| open(status(None, None)));
        let answer = ask(&nothing, call(2, "wait", json!({ "for": "build_done" }))).await.0.unwrap();
        let answer: Value = serde_json::from_str(&text(&answer)).unwrap();
        assert_eq!(answer["summary"], "no build ran while waiting");

        let stuck = server(|_, _| open(status(Some("orders"), None)));
        let answer = ask(&stuck, call(3, "wait", json!({ "for": "build_done", "timeout_sec": 1 }))).await.0.unwrap();
        let answer: Value = serde_json::from_str(&text(&answer)).unwrap();
        assert_eq!(answer["done"], false);
        assert!(answer["summary"].as_str().unwrap().starts_with("still building Orders after 1s"));
        assert!(
            text(&ask(&stuck, call(4, "wait", json!({ "for": "lunch" }))).await.0.unwrap()).starts_with("bad_args:")
        );
    }

    #[tokio::test]
    async fn wait_for_a_request_starts_from_now_and_answers_the_first_that_came_with_progress_meanwhile() {
        let waiting = server(|body, call| match call {
            0 => open(json!({ "next": 4, "doing": "waits for the next request to /api/orders" })),
            1 => open(json!({ "next": 4, "request": null })),
            _ if body["agent"]["op"] == "next_request" => open(json!({ "next": 6, "more": 1,
                "request": { "id": 5, "app": "orders", "method": "POST", "path": "/api/orders", "status": 500, "ms": 48.0 } })),
            _ => open(json!({})),
        });
        let arguments = json!({ "for": "request", "path": "/api/orders", "errors_only": true, "timeout_sec": 30 });
        let wait = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "wait", "arguments": arguments, "_meta": { "progressToken": "t1" } } });
        let (answer, notes) = ask(&waiting, wait).await;
        let answer: Value = serde_json::from_str(&text(&answer.unwrap())).unwrap();
        assert_eq!((answer["done"].clone(), answer["request"]["id"].clone()), (json!(true), json!(5)), "{answer}");
        assert_eq!(
            answer["summary"],
            "POST /api/orders answered 500 in 48.0 ms (orders) - get_request with id 5 has it in full; 1 more came \
             after it"
        );
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0]["params"]["message"], "waiting for the next request to /api/orders");
        let asked: Vec<Value> =
            waiting.channel.asked.lock().unwrap().iter().map(|body| body["agent"].clone()).collect();
        assert_eq!(asked[0]["args"], json!({ "path": "/api/orders", "errors_only": true }), "from now, narrowed");
        assert_eq!(asked[1]["args"], json!({ "path": "/api/orders", "errors_only": true, "since": 4 }));
        assert!(asked.iter().all(|asked| asked["op"] == "next_request"), "{asked:?}");
    }

    #[tokio::test]
    async fn wait_for_an_error_says_so_when_none_came_in_time_and_a_refusal_ends_it() {
        let quiet = server(|_, call| match call {
            0 => open(json!({ "next": { "orders": 12 }, "doing": "waits for the next error in Orders" })),
            _ => open(json!({ "next": { "orders": 14 }, "error": null })),
        });
        let arguments = json!({ "for": "error", "app": "orders", "timeout_sec": 1 });
        let answer = ask(&quiet, call(1, "wait", arguments)).await.0.unwrap();
        let answer: Value = serde_json::from_str(&text(&answer)).unwrap();
        assert_eq!(answer["done"], false);
        assert_eq!(answer["summary"], "no error came in 1s - call wait again");
        let asked = quiet.channel.asked.lock().unwrap().clone();
        assert_eq!(asked[0]["agent"]["args"], json!({ "app": "orders" }));
        assert_eq!(asked[1]["agent"]["args"], json!({ "app": "orders", "since": { "orders": 12 } }));

        let unknown = server(|_, _| Ok(json!({ "ok": false, "code": "bad_args", "error": "no app 'nope' here" })));
        let refused = ask(&unknown, call(2, "wait", json!({ "for": "error", "app": "nope" }))).await.0.unwrap();
        assert_eq!(
            (text(&refused), refused["result"]["isError"].clone()),
            ("bad_args: no app 'nope' here".into(), json!(true))
        );
    }

    #[test]
    fn ready_waits_for_npm_installs_and_rebuilds_after_code_changes() {
        let mut installing = status(None, None);
        installing["busy"]["npm"] = json!("shop");
        assert_eq!(done("ready", &installing, &HashSet::new()), None);
        assert_eq!(busy(&installing), "installing Shop's packages");
        let mut saved = status(None, None);
        saved["busy"]["rebuild_pending"] = json!(true);
        assert_eq!(done("ready", &saved, &HashSet::new()), None);
        assert_eq!(done("build_done", &saved, &HashSet::new()), None);
        assert_eq!(done("ready", &status(None, None), &HashSet::new()).unwrap(), "up: Orders");
    }

    #[test]
    fn a_long_answer_is_cut_with_a_note() {
        let long = "é".repeat(MAX_ANSWER_CHARS + 10);
        let cut = tool_result(long, false)["content"][0]["text"].as_str().unwrap().to_string();
        assert!(cut.ends_with("ask for less (since, limit, grep, a suite)"));
        assert_eq!(cut.chars().filter(|c| *c == 'é').count(), MAX_ANSWER_CHARS);
    }
}

#[cfg(test)]
mod task_wait {
    use std::collections::HashSet;

    use serde_json::json;

    use super::{done, own_done, runtime_alert};

    #[test]
    fn runtime_alert_waits_for_an_open_runtime_alert_of_the_app_named() {
        let alert = |app: &str, metric: &str, acknowledged: bool| json!({ "app": app, "metric": metric, "value": "40 queued", "target": "0 queued", "acknowledged": acknowledged });
        let quiet = json!({ "alerts": [alert("orders", "p95", false), alert("orders", "thread pool", true)] });
        assert_eq!(runtime_alert(&quiet, None), None, "a p95 alert and an acknowledged one");
        let starving = json!({ "alerts": [alert("orders", "thread pool", false)] });
        assert_eq!(runtime_alert(&starving, Some("basket")), None, "another app's");
        let said = runtime_alert(&starving, Some("orders")).unwrap();
        assert_eq!(said, "orders: thread pool 40 queued (target 0 queued) - get_health has the counters");
    }

    #[test]
    fn pull_done_waits_for_the_pull() {
        let pulling = json!({ "busy": { "pull": true } });
        assert_eq!(done("pull_done", &pulling, &HashSet::new()), None);
        let said = done("pull_done", &json!({ "busy": { "pull": false } }), &HashSet::new()).unwrap();
        assert!(said.starts_with("the pull is done"), "{said}");
    }

    #[test]
    fn lint_done_waits_for_the_lint_run_then_says_what_it_found() {
        let linting = json!({ "busy": { "lint": true }, "lint": null });
        assert_eq!(done("lint_done", &linting, &HashSet::new()), None);
        let found = json!({ "busy": { "lint": false }, "lint": { "errors": 3, "warnings": 1, "fixable": 2, "setup_errors": 1 } });
        let said = done("lint_done", &found, &HashSet::new()).unwrap();
        assert_eq!(said, "lint: 3 errors, 1 warnings, 2 fixable, 1 can't lint (get_lint_results)");
        let crashed =
            json!({ "busy": { "lint": false }, "lint": { "errors": 0, "warnings": 0, "fixable": 0, "failed": 2 } });
        let said = done("lint_done", &crashed, &HashSet::new()).unwrap();
        assert_eq!(said, "lint: 0 errors, 0 warnings, 0 fixable, 2 failed (get_lint_results)");
        let mine = json!({ "mine": { "lint": { "run": 4, "state": "failed", "over": true } }, "lint": found["lint"] });
        let said = own_done(&("lint", 4), &mine, &HashSet::new()).unwrap();
        assert!(said.starts_with("your lint run 4 failed - lint: 3 errors"), "{said}");
    }

    #[test]
    fn task_done_waits_for_every_running_task_then_says_how_they_went() {
        let running = json!({ "busy": {}, "tasks": [{ "name": "Seed", "running": true, "last": null }] });
        assert_eq!(done("task_done", &running, &HashSet::new()), None);
        let finished = json!({ "busy": {}, "tasks": [
            { "name": "Seed", "running": false, "last": { "ok": true, "seconds": 11.8, "error": null } },
            { "name": "Client", "running": false, "last": { "ok": false, "seconds": 2.0, "error": "no npm" } },
            { "name": "Unused", "running": false, "last": null }
        ] });
        let said = done("task_done", &finished, &HashSet::new()).unwrap();
        assert_eq!(said, "Seed: done in 11.8 s; Client: failed - no npm");
    }
}
