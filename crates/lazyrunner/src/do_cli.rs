//! `lazyrunner do <action>`: one of the open lazyrunner's actions, as `run_action` runs it for an agent - for a
//! script, a shortcut or a button. Without an action it lists them. The exit code says how it went: [`DONE`],
//! [`REFUSED`], [`NOT_RUNNING`] or [`NEEDS_CONFIRM`].

use std::time::Duration;

use anyhow::Result;
use lazyrunner_core::ipc;
use lazyrunner_core::paths::Paths;
use lazyrunner_ui::agent::PROTOCOL;
use serde_json::{Value, json};

use crate::profile_cli::install_dir;

pub const DONE: i32 = 0;
pub const REFUSED: i32 = 1;
pub const NOT_RUNNING: i32 = 3;
pub const NEEDS_CONFIRM: i32 = 4;
const CLIENT: &str = "lazyrunner do";
const NEEDS_CONFIRM_CODE: &str = "needs_confirm";
const NOT_RUNNING_TEXT: &str = "lazyrunner is not running.";
/// How long the open lazyrunner may take to answer.
const ASK_TIMEOUT: Duration = Duration::from_secs(15);

/// What `lazyrunner do` was asked.
pub struct Asked {
    pub action: Option<String>,
    pub app: Option<String>,
    pub confirm: Option<String>,
    pub json: bool,
    /// Another lazyrunner's control channel (the tests use it).
    pub ipc: Option<String>,
}

pub fn run(asked: &Asked) -> Result<()> {
    let name = match asked.ipc.clone().map_or_else(|| crate::start::channel_here(&Paths::from_env(&install_dir())), Ok)
    {
        Ok(name) => name,
        Err(none) => {
            match asked.json {
                true => println!("{}", json!({ "ok": false, "code": "not_running", "error": none })),
                false => eprintln!("{none}"),
            }
            std::process::exit(NOT_RUNNING);
        }
    };
    let repo = std::env::current_dir().ok().map(|dir| dir.display().to_string());
    let body = request(asked, repo.as_deref());
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let answer = runtime.block_on(async {
        tokio::time::timeout(ASK_TIMEOUT, ipc::request(&name, &body)).await.ok().and_then(Result::ok)
    });
    let (text, code) = outcome(answer.as_ref());
    match (asked.json, &answer) {
        (true, Some(answer)) => println!("{answer}"),
        (true, None) => println!("{}", json!({ "ok": false, "code": "not_running", "error": NOT_RUNNING_TEXT })),
        (false, _) if code == DONE => println!("{text}"),
        (false, _) => eprintln!("{text}"),
    }
    std::process::exit(code)
}

/// The agent request for `asked`: the actions listed, or one run.
fn request(asked: &Asked, repo: Option<&str>) -> Value {
    let (op, args) = match &asked.action {
        None => ("actions", json!({})),
        Some(key) => {
            let mut args = json!({ "key": key });
            if let Some(app) = &asked.app {
                args["app"] = json!(app);
            }
            if let Some(token) = &asked.confirm {
                args["confirm"] = json!(token);
            }
            ("run_action", args)
        }
    };
    json!({ "agent": { "v": PROTOCOL, "op": op, "args": args, "client": CLIENT, "repo": repo } })
}

/// What to print for lazyrunner's `answer` (none: nothing answered), and the exit code.
fn outcome(answer: Option<&Value>) -> (String, i32) {
    let Some(answer) = answer else { return (NOT_RUNNING_TEXT.into(), NOT_RUNNING) };
    let result = &answer["result"];
    if answer["ok"] == true {
        let text = result["actions"]
            .as_array()
            .map_or_else(|| result["doing"].as_str().unwrap_or_default().to_string(), |actions| listing(actions));
        return (text, DONE);
    }
    let why = answer["error"].as_str().unwrap_or("lazyrunner refused").to_string();
    match (answer["code"].as_str(), answer["token"].as_str()) {
        (Some(NEEDS_CONFIRM_CODE), Some(token)) => {
            let prompt = answer["prompt"].as_str().unwrap_or(&why);
            (format!("{prompt}: needs confirming - again within a minute with --confirm {token}"), NEEDS_CONFIRM)
        }
        (Some(NEEDS_CONFIRM_CODE), None) => (why, NEEDS_CONFIRM),
        _ => (why, REFUSED),
    }
}

/// One action a line: what `do` takes (its key, else its id), then its label.
fn listing(actions: &[Value]) -> String {
    let named: Vec<(&str, &str)> = actions
        .iter()
        .filter_map(|action| {
            let key = action["key"].as_str().filter(|key| !key.is_empty()).or(action["id"].as_str())?;
            Some((key, action["label"].as_str().unwrap_or_default()))
        })
        .collect();
    let width = named.iter().map(|(key, _)| key.chars().count()).max().unwrap_or_default();
    named.iter().map(|(key, label)| format!("{key:<width$}  {label}")).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(action: Option<&str>, confirm: Option<&str>) -> Asked {
        Asked {
            action: action.map(str::to_string),
            app: Some("orders".into()),
            confirm: confirm.map(str::to_string),
            json: false,
            ipc: None,
        }
    }

    #[test]
    fn an_action_is_run_as_an_agent_runs_it_and_none_lists_them() {
        let run = request(&asked(Some("q"), Some("k7")), Some("C:/work/shop"));
        assert_eq!(run["agent"]["op"], "run_action");
        assert_eq!(run["agent"]["args"], json!({ "key": "q", "app": "orders", "confirm": "k7" }));
        assert_eq!((run["agent"]["client"].clone(), run["agent"]["v"].clone()), (json!(CLIENT), json!(PROTOCOL)));
        assert_eq!(run["agent"]["repo"], "C:/work/shop");
        assert_eq!(request(&asked(None, None), None)["agent"]["op"], "actions");
    }

    #[test]
    fn the_exit_code_says_done_refused_not_running_or_needs_confirm() {
        let done = json!({ "ok": true, "result": { "accepted": true, "doing": "restart every app (run)" } });
        assert_eq!(outcome(Some(&done)), ("restart every app (run)".into(), DONE));
        let confirm = json!({ "ok": false, "code": "needs_confirm", "error": "Quit can't be undone" });
        assert_eq!(outcome(Some(&confirm)).1, NEEDS_CONFIRM);
        let token = json!({ "ok": false, "code": "needs_confirm", "error": "-", "token": "a1b2c3", "prompt": "Quit" });
        let said = "Quit: needs confirming - again within a minute with --confirm a1b2c3";
        assert_eq!(outcome(Some(&token)), (said.into(), NEEDS_CONFIRM));
        let busy = json!({ "ok": false, "code": "busy", "error": "Orders is building" });
        assert_eq!(outcome(Some(&busy)), ("Orders is building".into(), REFUSED));
        assert_eq!(outcome(None), (NOT_RUNNING_TEXT.into(), NOT_RUNNING));
    }

    #[test]
    fn the_list_names_each_action_by_its_key_else_its_id() {
        let listed = json!({ "ok": true, "result": { "actions": [
            { "id": "quit", "key": "q", "label": "Quit" },
            { "id": "run", "key": "", "label": "Run the apps" },
        ] } });
        assert_eq!(outcome(Some(&listed)).0, "q    Quit\nrun  Run the apps");
    }
}
