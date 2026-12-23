//! `compare` with `endpoints` (#118): every GET endpoint the apps served in this run, answered by this worktree's apps
//! and by another's. lazyrunner says which they are and where they go, and which aren't sent - the other methods'
//! endpoints, streams and files - and `lazyrunner mcp` sends them and says which differ.

use std::path::Path;
use std::time::Duration;

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::controller::compare::Elsewhere;
use serde_json::{Value, json};

use super::Answer;
use super::compare::one_of;
use super::replay::along;
use crate::screen::compare_all::endpoints;

/// Where every endpoint goes in both worktrees, and what's left out.
pub fn plan(controller: &mut Controller, args: &Value, client: &str) -> Answer {
    let refused = |why: String| ("refused", why);
    controller.read_instances(Duration::ZERO);
    let known = |other: &Elsewhere| (other.name.clone(), other.root.clone());
    let there = one_of(controller.comparable_worktrees().map_err(refused)?, args["with"].as_str(), known)?;
    let every = controller.every_endpoint(Path::new(&there.root), |_| Vec::new());
    if every.targets.is_empty() {
        let why = every.left_out.into_iter().next().map(|(_, why)| why);
        let none = "no GET endpoint to compare: they come from the requests the apps served in this run";
        return Err(refused(why.unwrap_or_else(|| none.into())));
    }
    let doing = format!("compare {} with {}{}", endpoints(every.targets.len()), there.name, along(args));
    controller.add_log(format!("▸ {client}: {doing}"), Hue::Magenta);
    let targets = every.targets.iter().map(|target| {
        let request = &target.request;
        json!({ "id": request.seq, "app": request.app, "path": request.path, "here": target.here, "there": target.there })
    });
    let others = every.others.iter();
    let others = others.map(|request| json!({ "id": request.seq, "method": request.method, "path": request.path }));
    let skipped = every.skipped.iter();
    let skipped = skipped.map(|(request, why)| json!({ "path": request.path, "why": why.said() }));
    Ok(json!({
        "doing": doing,
        "here": controller.worktree_name(&controller.root),
        "there": there.name,
        "shared_database": there.shared_database,
        "ignore": controller.project.compare_ignore.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "targets": targets.collect::<Vec<_>>(),
        "others": others.collect::<Vec<_>>(),
        "skipped": skipped.collect::<Vec<_>>(),
        "left_out": every.left_out.iter().map(|(app, why)| json!({ "app": app, "why": why })).collect::<Vec<_>>(),
    }))
}
