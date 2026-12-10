//! The repo's open pull requests (#36), through the GitHub CLI and nothing else: when `gh` is on PATH and `gh auth
//! status` says it's signed in, `gh pr list --json` from the repo's root, each command given a time it may take. Each
//! pull request's checks come down to one state - failing when any failed, pending while any runs, passing once all
//! passed, none without checks. Nothing `gh` prints about the sign-in is read or kept.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::run::tools;
use crate::run::worktree_steps::GH;

/// What `gh pr list` reads, and how many it lists at most.
const FIELDS: &str = "number,title,headRefName,state,isDraft,reviewDecision,statusCheckRollup,url";
const LIMIT: &str = "100";
/// How long `gh auth status` and `gh pr list` may take before they're stopped, and how often they're looked at.
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
const LIST_TIMEOUT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(25);
/// A review that approves it.
const APPROVED: &str = "APPROVED";
/// A check run that's over; what failed checks and statuses end as; a status still to come.
const COMPLETED: &str = "COMPLETED";
const FAILED: [&str; 6] = ["FAILURE", "TIMED_OUT", "CANCELLED", "ACTION_REQUIRED", "STARTUP_FAILURE", "ERROR"];
const WAITING: [&str; 2] = ["PENDING", "EXPECTED"];
/// What the tab says without pull requests.
const NOT_FOUND: &str = "gh not found";
const SIGNED_OUT: &str = "not signed in";

/// A pull request's checks, in one state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Checks {
    Passing,
    Failing,
    Pending,
    #[default]
    None,
}

impl Checks {
    /// As an agent reads it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Passing => "passing",
            Self::Failing => "failing",
            Self::Pending => "pending",
            Self::None => "none",
        }
    }
}

/// An open pull request: its number, title, head branch, state, whether it's a draft, whether a review approved it,
/// its checks and its page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pull {
    pub number: u32,
    pub title: String,
    pub head: String,
    pub state: String,
    pub draft: bool,
    pub approved: bool,
    pub checks: Checks,
    pub url: String,
}

/// The pull requests as `gh` gave them: not asked for yet, no `gh`, `gh` not signed in, `gh` failing (why), or read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Pulls {
    #[default]
    Unread,
    Missing,
    SignedOut,
    Failed(String),
    Read(Vec<Pull>),
}

impl Pulls {
    /// The open pull request whose head is `branch`.
    pub fn from(&self, branch: &str) -> Option<&Pull> {
        match self {
            Self::Read(pulls) => pulls.iter().find(|pull| pull.head == branch),
            _ => None,
        }
    }

    /// Why there are none to show, in a few words: `gh not found`, `not signed in`, `gh failed: …`.
    pub fn note(&self) -> Option<String> {
        match self {
            Self::Missing => Some(NOT_FOUND.into()),
            Self::SignedOut => Some(SIGNED_OUT.into()),
            Self::Failed(why) => Some(format!("gh failed: {why}")),
            _ => None,
        }
    }

    /// As an agent reads it: `read`, `not read`, `gh not found`, …
    pub fn word(&self) -> String {
        match self {
            Self::Unread => "not read".into(),
            Self::Read(_) => "read".into(),
            other => other.note().unwrap_or_default(),
        }
    }
}

/// A pull request's checks from its `statusCheckRollup`: check runs (`status`, `conclusion`) and statuses (`state`).
pub fn checks(rollup: &Value) -> Checks {
    let Some(all) = rollup.as_array().filter(|all| !all.is_empty()) else { return Checks::None };
    let word = |check: &Value, key: &str| check[key].as_str().unwrap_or_default().to_ascii_uppercase();
    let failed = |check: &Value| {
        let ended = if check.get("state").is_some() { word(check, "state") } else { word(check, "conclusion") };
        FAILED.contains(&ended.as_str())
    };
    let waiting = |check: &Value| match check.get("state") {
        Some(_) => WAITING.contains(&word(check, "state").as_str()),
        None => word(check, "status") != COMPLETED,
    };
    match () {
        _ if all.iter().any(failed) => Checks::Failing,
        _ if all.iter().any(waiting) => Checks::Pending,
        _ => Checks::Passing,
    }
}

/// `gh pr list --json`'s pull requests.
pub fn parse(text: &str) -> Result<Vec<Pull>, String> {
    let value: Value = serde_json::from_str(text).map_err(|error| format!("gh's answer isn't JSON: {error}"))?;
    let all = value.as_array().ok_or("gh's answer isn't a list")?;
    let text = |pull: &Value, key: &str| pull[key].as_str().unwrap_or_default().to_string();
    Ok(all
        .iter()
        .filter_map(|pull| {
            Some(Pull {
                number: u32::try_from(pull["number"].as_u64()?).ok()?,
                title: text(pull, "title"),
                head: text(pull, "headRefName"),
                state: text(pull, "state"),
                draft: pull["isDraft"].as_bool().unwrap_or(false),
                approved: pull["reviewDecision"].as_str() == Some(APPROVED),
                checks: checks(&pull["statusCheckRollup"]),
                url: text(pull, "url"),
            })
        })
        .collect())
}

/// `program` with `args` in `dir`, given `timeout`: what it printed, once it ended well. It's stopped past the time;
/// nothing it says on stderr is read.
pub fn run(program: &Path, args: &[&str], dir: &Path, timeout: Duration) -> Result<Vec<u8>, String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(dir)
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = tools::own_console(&mut command).spawn().map_err(|error| format!("didn't start: {error}"))?;
    let mut stdout = child.stdout.take().ok_or("no output")?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < timeout => std::thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("no answer within {} s", timeout.as_secs()));
            }
        }
    };
    let bytes = reader.join().unwrap_or_default();
    if status.success() { Ok(bytes) } else { Err(format!("it ended with {status}")) }
}

/// The open pull requests of the repo in `root`, as `gh` lists them; why not, when it can't.
pub fn read(root: &Path) -> Pulls {
    let Some(gh) = tools::find_on_path(GH) else { return Pulls::Missing };
    if run(&gh, &["auth", "status"], root, AUTH_TIMEOUT).is_err() {
        return Pulls::SignedOut;
    }
    let listed = run(&gh, &["pr", "list", "--json", FIELDS, "--limit", LIMIT], root, LIST_TIMEOUT);
    match listed.and_then(|bytes| parse(&String::from_utf8_lossy(&bytes))) {
        Ok(pulls) => Pulls::Read(pulls),
        Err(why) => Pulls::Failed(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// What `gh pr list --json` answers, by hand: a check run passing, a status failing, one running, a draft.
    fn sample() -> String {
        json!([
            {
                "number": 123, "title": "Faster login", "headRefName": "fix/login", "state": "OPEN", "isDraft": false,
                "reviewDecision": "APPROVED", "url": "https://github.com/owner/repo/pull/123",
                "statusCheckRollup": [
                    { "__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "SUCCESS" },
                    { "__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "SKIPPED" },
                    { "__typename": "StatusContext", "context": "ci", "state": "SUCCESS" }
                ]
            },
            {
                "number": 124, "title": "Cart", "headRefName": "feature/cart", "state": "OPEN", "isDraft": true,
                "reviewDecision": "REVIEW_REQUIRED", "url": "https://github.com/owner/repo/pull/124",
                "statusCheckRollup": [
                    { "__typename": "CheckRun", "name": "build", "status": "IN_PROGRESS", "conclusion": "" },
                    { "__typename": "StatusContext", "context": "ci", "state": "PENDING" }
                ]
            },
            {
                "number": 125, "title": "Broken", "headRefName": "broken", "state": "OPEN", "isDraft": false,
                "reviewDecision": null, "url": "https://github.com/owner/repo/pull/125",
                "statusCheckRollup": [
                    { "__typename": "CheckRun", "name": "build", "status": "IN_PROGRESS", "conclusion": "" },
                    { "__typename": "StatusContext", "context": "ci", "state": "ERROR" }
                ]
            },
            {
                "number": 126, "title": "Docs", "headRefName": "docs", "state": "OPEN", "isDraft": false,
                "reviewDecision": "", "url": "https://github.com/owner/repo/pull/126", "statusCheckRollup": []
            },
            { "title": "no number" }
        ])
        .to_string()
    }

    #[test]
    fn gh_s_pull_requests_read_with_their_checks_review_and_draft() {
        let pulls = parse(&sample()).unwrap();
        assert_eq!(pulls.len(), 4, "one without a number is left out");
        let checks: Vec<Checks> = pulls.iter().map(|pull| pull.checks).collect();
        assert_eq!(checks, [Checks::Passing, Checks::Pending, Checks::Failing, Checks::None]);
        assert!(pulls[0].approved && !pulls[0].draft && pulls[1].draft && !pulls[1].approved);
        assert_eq!(
            (pulls[0].head.as_str(), pulls[0].url.as_str()),
            ("fix/login", "https://github.com/owner/repo/pull/123")
        );
        let read = Pulls::Read(pulls);
        assert_eq!(read.from("feature/cart").map(|pull| pull.number), Some(124));
        assert!(read.from("main").is_none() && read.note().is_none());
    }

    #[test]
    fn without_gh_or_its_sign_in_the_tab_says_why_and_a_bad_answer_is_a_failure() {
        assert_eq!(Pulls::Missing.note().as_deref(), Some("gh not found"));
        assert_eq!(Pulls::SignedOut.note().as_deref(), Some("not signed in"));
        assert_eq!(Pulls::Unread.note(), None);
        assert_eq!((Pulls::Missing.word(), Pulls::Unread.word()), ("gh not found".into(), "not read".into()));
        assert!(parse("Welcome to GitHub CLI").unwrap_err().contains("isn't JSON"));
        assert!(parse("{}").is_err());
        assert_eq!(Pulls::Missing.from("main"), None);
    }

    #[test]
    fn a_command_given_a_time_answers_what_it_printed_or_why_not() {
        let Some(git) = tools::find_on_path("git") else { return };
        let here = std::env::temp_dir();
        let said = run(&git, &["--version"], &here, LIST_TIMEOUT).unwrap();
        assert!(String::from_utf8_lossy(&said).starts_with("git version"));
        assert!(run(&git, &["no-such-command"], &here, LIST_TIMEOUT).unwrap_err().contains("ended with"));
    }
}
