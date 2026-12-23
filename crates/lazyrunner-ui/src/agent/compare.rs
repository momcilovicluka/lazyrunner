//! `compare` (#118): a request from get_requests sent to this worktree's app and to the same app in another worktree's
//! lazyrunner. lazyrunner says where both go - asking the user first when it changes data, and saying when both write
//! to one database - and `lazyrunner mcp` sends them and compares the answers, so the headers and body it's given
//! never reach the screen or the log.

use std::path::{Path, PathBuf};
use std::time::Duration;

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::controller::compare::There;
use lazyrunner_core::run::requests::REPLAYABLE;
use lazyrunner_core::run::worktrees::same_path;
use serde_json::{Value, json};

use super::drive::{confirm_first, confirmed};
use super::replay::{along, find};
use super::{Answer, CLIENT_CHARS, Refusal, clean};

/// The worktree `with` names (its name or its folder); without it the only one there is.
pub(super) fn picked(others: Vec<There>, with: Option<&str>) -> Result<There, Refusal> {
    one_of(others, with, |other| (other.name.clone(), other.root.clone()))
}

/// The one of `others` that `with` names, each `known` by its name and folder; without it the only one there is.
pub(super) fn one_of<T>(
    others: Vec<T>,
    with: Option<&str>,
    known: impl Fn(&T) -> (String, PathBuf),
) -> Result<T, Refusal> {
    let names = others.iter().map(|other| known(other).0).collect::<Vec<_>>().join(", ");
    let Some(with) = with else {
        let mut others = others.into_iter();
        return match (others.next(), others.next()) {
            (Some(only), None) => Ok(only),
            _ => Err(("bad_args", format!("with which worktree? (\"with\": one of {names})"))),
        };
    };
    let named = |other: &T| {
        let (name, root) = known(other);
        name.eq_ignore_ascii_case(with) || same_path(&root, Path::new(with))
    };
    let found = others.into_iter().find(named);
    found
        .ok_or_else(|| ("not_found", format!("no worktree \"{}\" to compare with: {names}", clean(with, CLIENT_CHARS))))
}

/// Where the request goes in both worktrees, and what of the answers to leave out.
pub fn plan(controller: &mut Controller, args: &Value, client: &str) -> Answer {
    let request = find(controller, args)?;
    let refused = |why: String| ("refused", why);
    controller.read_instances(Duration::ZERO);
    let there = picked(controller.comparable(&request.app).map_err(refused)?, args["with"].as_str())?;
    let (here_url, there_url) = controller.compare_urls(&request, &there).map_err(refused)?;
    let (method, path) = (request.method.as_str(), request.path.as_str());
    let here = controller.worktree_name(&controller.root);
    if !REPLAYABLE.contains(&method) && !confirmed(args) {
        let both = there.shared_database.as_ref().map_or_else(String::new, |database| {
            format!("; both write to {database} - the second call sees the first one's data")
        });
        let doing =
            format!("sending {method} {path} in {here} and in {} (each repeats what it changed{both})", there.name);
        return Err(confirm_first(&doing));
    }
    let doing = format!("compare {method} {path} with {}{}", there.name, along(args));
    controller.add_log(format!("▸ {client}: {doing}"), Hue::Magenta);
    Ok(json!({
        "doing": doing,
        "method": method,
        "here": { "worktree": here, "url": here_url },
        "there": { "worktree": there.name, "url": there_url },
        "shared_database": there.shared_database,
        "ignore": controller.project.compare_ignore.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "content_type": request.sent_content,
        "recorded_body": request.sent_length,
    }))
}
