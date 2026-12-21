//! Lint for an agent (#125): `run_lint` lints an app's projects, some of them, or every app that lints, and
//! `get_lint_results` answers what the last runs found - a summary per project with the setup errors and the rules'
//! tallies, or, filtered, the findings a page at a time. The tallies count every finding the filters keep; only the
//! findings are paged.

use std::collections::BTreeMap;

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::audit::age;
use lazyrunner_core::run::lint::{self, Finding, Level, LintResult, SetupError, Status, Target};
use serde_json::{Value, json};

use super::{Answer, CLIENT_CHARS, Refusal, app_index, clean};

const NOTHING_LINTS: &str = "no app lints: an npm app lints when it's an Nx workspace with projects that have a lint \
                             target, or uses ESLint";
/// Findings answered at once unless `limit` says otherwise, and at most.
const PAGE: usize = 200;
const MAX_PAGE: usize = 1_000;
const GROUPS: [&str; 3] = ["rule", "file", "project"];
const NOT_RUN: &str = "not_run";

/// The targets `app` (a key or name; every app without it or with "all") and `project` (a name or key, or a list of
/// them) pick.
fn picked(controller: &mut Controller, args: &Value) -> Result<Vec<Target>, Refusal> {
    let targets = controller.find_lint_targets().to_vec();
    if targets.is_empty() {
        return Err(("not_found", NOTHING_LINTS.into()));
    }
    let in_app: Vec<Target> = match args["app"].as_str().filter(|app| !app.eq_ignore_ascii_case("all")) {
        Some(_) => {
            let key = controller.apps[app_index(controller, args)?].key.clone();
            let own: Vec<Target> = targets.into_iter().filter(|target| target.app == key).collect();
            if own.is_empty() {
                return Err(("not_found", format!("{key} doesn't lint - {NOTHING_LINTS}")));
            }
            own
        }
        None => targets,
    };
    let wanted: Vec<&str> = match &args["project"] {
        Value::String(one) => vec![one.as_str()],
        Value::Array(many) => many.iter().filter_map(Value::as_str).collect(),
        Value::Null => return Ok(in_app),
        _ => return Err(("bad_args", "\"project\" is a project's name or key, or a list of them".into())),
    };
    wanted
        .into_iter()
        .map(|wanted| {
            let named = |target: &&Target| target.key == wanted || target.name.eq_ignore_ascii_case(wanted);
            in_app.iter().find(named).cloned().ok_or_else(|| {
                let names: Vec<&str> = in_app.iter().map(|target| target.name.as_str()).collect();
                let wanted = clean(wanted, CLIENT_CHARS);
                ("bad_args", format!("no lint project '{wanted}' - these lint: {}", names.join(", ")))
            })
        })
        .collect()
}

/// run_lint: lints the targets picked, without Nx's cache with `skip_cache`.
pub fn run(controller: &mut Controller, args: &Value) -> Result<String, Refusal> {
    if controller.lint_active() {
        return Err(("busy", "lint is running - wait for lint_done, or stop_lint".into()));
    }
    let targets = picked(controller, args)?;
    let keys: Vec<String> = targets.iter().map(|target| target.key.clone()).collect();
    controller.run_lint(&keys, args["skip_cache"].as_bool().unwrap_or(false));
    let names: Vec<&str> = targets.iter().map(|target| target.name.as_str()).collect();
    Ok(match names.as_slice() {
        [one] => format!("lint {one}"),
        many => format!("lint {} projects", many.len()),
    })
}

/// The lint part of the status: what the last results found, while there are some.
pub fn status(controller: &Controller) -> Value {
    let results = controller.lint_results();
    if results.is_empty() && !controller.lint_active() {
        return Value::Null;
    }
    let sum = |count: &dyn Fn(&LintResult) -> usize| results.values().map(count).sum::<usize>();
    let last = results.values().map(|result| result.at).max();
    json!({
        "errors": sum(&|result| result.count(Level::Error)),
        "warnings": sum(&|result| result.count(Level::Warning)),
        "fixable": sum(&LintResult::fixable),
        "setup_errors": results.values().filter(|result| result.status == Status::SetupError).count(),
        "run": controller.lint_run_id(),
        "last_run": last.map(age),
    })
}

/// get_lint_results: the last results of the targets picked, by project, or their findings filtered (`file`, `rule`,
/// `errors_only`, `fixable`) a page at a time, or grouped (`group_by`).
pub fn results(controller: &mut Controller, args: &Value) -> Answer {
    let group = args["group_by"].as_str();
    if group.is_some_and(|group| !GROUPS.contains(&group)) {
        return Err(("bad_args", format!("\"group_by\" is one of {}", GROUPS.join(", "))));
    }
    let targets = picked(controller, args)?;
    let results = controller.lint_results();
    let file = args["file"].as_str().map(|file| file.replace('\\', "/").to_lowercase());
    let rule = args["rule"].as_str();
    let (errors_only, fixable_only) = (args["errors_only"] == true, args["fixable"] == true);
    let keep = |finding: &Finding| {
        file.as_ref().is_none_or(|file| finding.file.to_lowercase().contains(file.as_str()))
            && rule.is_none_or(|rule| finding.rule_name().eq_ignore_ascii_case(rule))
            && (!errors_only || finding.severity == Level::Error)
            && (!fixable_only || finding.fixable)
    };
    let ran: Vec<(&Target, &LintResult)> =
        targets.iter().filter_map(|target| results.get(&target.key).map(|result| (target, result))).collect();
    let kept: Vec<(&Target, &Finding)> = ran
        .iter()
        .flat_map(|(target, result)| {
            result.findings.iter().filter(|finding| keep(finding)).map(move |finding| (*target, finding))
        })
        .collect();
    let count = |level: Level| kept.iter().filter(|(_, finding)| finding.severity == level).count();
    let mut answer = json!({
        "run": controller.lint_run_id(),
        "running": controller.lint_active(),
        "summary": {
            "errors": count(Level::Error),
            "warnings": count(Level::Warning),
            "fixable": kept.iter().filter(|(_, finding)| finding.fixable).count(),
            "projects": targets.len(),
            "files": ran.iter().map(|(_, result)| result.files).sum::<usize>(),
            "setup_errors": ran.iter().filter(|(_, result)| result.status == Status::SetupError).count(),
        },
        "by_rule": lint::by_rule(kept.iter().map(|(target, finding)| (target.key.as_str(), *finding))),
        "setup_errors": setup_errors(&ran),
    });
    let filtered = !args["project"].is_null() || file.is_some() || rule.is_some() || errors_only || fixable_only;
    match group {
        Some("rule") => {}
        Some("file") => answer["by_file"] = by_file(&kept),
        Some(_) => answer["projects"] = projects(controller, &targets),
        None if filtered => page(&mut answer, &kept, args),
        None => answer["projects"] = projects(controller, &targets),
    }
    if ran.is_empty() && !controller.lint_active() {
        answer["note"] = json!("nothing has linted yet - run_lint lints");
    }
    Ok(answer)
}

/// Each target: its status, what it found, when it last linted, how long it took, and how it was run.
fn projects(controller: &Controller, targets: &[Target]) -> Value {
    let results = controller.lint_results();
    let running = controller.lint_running();
    let said: Vec<Value> = targets
        .iter()
        .map(|target| {
            let result = results.get(&target.key);
            let status = match result {
                _ if running == Some(target.key.as_str()) => "running",
                Some(result) => result.status.name(),
                None => NOT_RUN,
            };
            let mut entry = json!({ "key": target.key, "name": target.name, "app": target.app, "status": status });
            if let Some(result) = result {
                entry["errors"] = json!(result.count(Level::Error));
                entry["warnings"] = json!(result.count(Level::Warning));
                entry["fixable"] = json!(result.fixable());
                entry["files"] = json!(result.files);
                entry["linted"] = json!(age(result.at));
                entry["seconds"] = json!((result.seconds * 10.0).round() / 10.0);
                if !result.notes.is_empty() {
                    entry["notes"] = json!(result.notes);
                }
                if !result.output.is_empty() {
                    entry["output"] = json!(result.output);
                }
            }
            entry
        })
        .collect();
    json!(said)
}

/// The setup errors of these results, each once with the projects it kept from linting.
fn setup_errors(ran: &[(&Target, &LintResult)]) -> Value {
    let mut merged: Vec<(&SetupError, Vec<&str>)> = Vec::new();
    for (target, result) in ran {
        for error in &result.setup_errors {
            match merged.iter_mut().find(|(known, _)| known.kind == error.kind && known.message == error.message) {
                Some((_, projects)) => projects.push(&target.name),
                None => merged.push((error, vec![&target.name])),
            }
        }
    }
    let said: Vec<Value> = merged
        .into_iter()
        .map(|(error, projects)| {
            json!({
                "kind": error.kind.name(),
                "message": error.message,
                "hint": error.hint,
                "line": error.line,
                "file": error.file,
                "projects": projects,
            })
        })
        .collect();
    json!(said)
}

/// The files with findings, the most first: each its errors, warnings and how many `--fix` clears.
fn by_file(kept: &[(&Target, &Finding)]) -> Value {
    let mut files: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new();
    for (_, finding) in kept {
        let counts = files.entry(finding.file.as_str()).or_default();
        match finding.severity {
            Level::Error => counts.0 += 1,
            Level::Warning => counts.1 += 1,
        }
        counts.2 += usize::from(finding.fixable);
    }
    let mut files: Vec<(&str, (usize, usize, usize))> = files.into_iter().collect();
    files.sort_by(|a, b| (b.1.0 + b.1.1).cmp(&(a.1.0 + a.1.1)).then_with(|| a.0.cmp(b.0)));
    let said: Vec<Value> = files
        .into_iter()
        .map(|(file, (errors, warnings, fixable))| {
            json!({ "file": file, "errors": errors, "warnings": warnings, "fixable": fixable })
        })
        .collect();
    json!(said)
}

/// The findings kept, a page of them (`limit`, `offset`): errors first, then by file and line.
fn page(answer: &mut Value, kept: &[(&Target, &Finding)], args: &Value) {
    let limit =
        args["limit"].as_u64().map_or(PAGE, |limit| usize::try_from(limit).unwrap_or(MAX_PAGE)).clamp(1, MAX_PAGE);
    let offset = args["offset"].as_u64().map_or(0, |offset| usize::try_from(offset).unwrap_or(usize::MAX));
    let mut sorted = kept.to_vec();
    sorted.sort_by(|(_, a), (_, b)| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| (a.line, a.column).cmp(&(b.line, b.column)))
    });
    let shown: Vec<Value> = sorted
        .iter()
        .skip(offset)
        .take(limit)
        .map(|(target, finding)| {
            json!({
                "project": target.name,
                "file": finding.file,
                "line": finding.line,
                "column": finding.column,
                "rule": finding.rule,
                "severity": finding.severity.name(),
                "message": finding.message,
                "fixable": finding.fixable,
            })
        })
        .collect();
    let next = offset.saturating_add(limit);
    answer["findings"] = json!(shown);
    answer["truncated"] = json!(next < sorted.len());
    if next < sorted.len() {
        answer["next_offset"] = json!(next);
    }
}
