//! Lint for an agent (#125): `run_lint` lints an app's projects, some of them, or every app that lints, and
//! `get_lint_results` answers what the last runs found - a summary per project with the setup errors and the rules'
//! tallies, or, filtered, the findings a page at a time. The tallies count every finding the filters keep; only the
//! findings are paged. A run that changes the repo - `fix`, `suppress`, `prune_suppressions` - asks first.

use std::collections::{BTreeMap, BTreeSet};

use lazyrunner_core::run::Controller;
use lazyrunner_core::run::audit::age;
use lazyrunner_core::run::lint::{self, Finding, Level, LintResult, Linter, SetupError, Status, Target};
use lazyrunner_core::run::lint_baseline::{Baseline, How};
use lazyrunner_core::run::lint_scope;
use serde_json::{Value, json};

use super::drive::confirmed;
use super::{ASK_THEM, Answer, CLIENT_CHARS, NEEDS_CONFIRM, Refusal, app_index, clean};

const NOTHING_LINTS: &str = "no app lints: an npm app lints when it's an Nx or Angular workspace with projects that \
                             have a lint target, or uses ESLint, a .NET app with an .editorconfig - or the profile's \"lint\" says what \
                             does";
const OWN_COMMAND: &str = "its lint target runs a command of its own - not ESLint's to fix";
/// Findings answered at once unless `limit` says otherwise, and at most.
const PAGE: usize = 200;
const MAX_PAGE: usize = 1_000;
const GROUPS: [&str; 3] = ["rule", "file", "project"];
const NOT_RUN: &str = "not_run";
/// `suppress` with every rule.
const ALL: &str = "all";
/// The files left out of a run that its answer names, and how long each may be.
const NAMED_FILES: usize = 10;
const PATH_CHARS: usize = 260;
/// The files a fix changed that its project names.
const FIXED_FILES: usize = 200;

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
            let own: Vec<Target> = targets.into_iter().filter(|target| target.lints(&key)).collect();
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

/// How run_lint goes: `skip_cache`, `fix`, and `suppress` ("all", a rule or a list) or `prune_suppressions`.
fn how(args: &Value) -> Result<How, Refusal> {
    let on = |name: &str| args[name].as_bool().unwrap_or(false);
    let suppress = match &args["suppress"] {
        Value::Null | Value::Bool(false) => None,
        Value::String(all) if all.eq_ignore_ascii_case(ALL) => Some(Baseline::All),
        Value::String(rule) => Some(Baseline::Rules(vec![rule.clone()])),
        Value::Array(rules) if !rules.is_empty() && rules.iter().all(Value::is_string) => {
            Some(Baseline::Rules(rules.iter().filter_map(Value::as_str).map(str::to_string).collect()))
        }
        _ => return Err(("bad_args", "\"suppress\" is \"all\", or a list of rules".into())),
    };
    if suppress.is_some() && on("prune_suppressions") {
        return Err(("bad_args", "suppress or prune_suppressions, not both in one run".into()));
    }
    let baseline = suppress.or_else(|| on("prune_suppressions").then_some(Baseline::Prune));
    Ok(How { skip_cache: on("skip_cache"), fix: on("fix"), baseline })
}

/// A run that writes is asked about first: what it changes in these targets, or these files of theirs.
fn asked(
    controller: &Controller,
    keys: &[String],
    files: Option<&BTreeMap<String, Vec<String>>>,
    how: &How,
    args: &Value,
) -> Result<(), Refusal> {
    if !how.writes() || confirmed(args) {
        return Ok(());
    }
    let does = controller.lint_consequences(keys, files, how).join(" ");
    Err((NEEDS_CONFIRM, format!("{does}{ASK_THEM} \"confirm\": true (or the token this answer gives)")))
}

/// run_lint: lints the targets picked - with `fix`, `suppress` or `prune_suppressions`, those whose findings
/// lazyrunner reads.
pub fn run(controller: &mut Controller, args: &Value) -> Result<String, Refusal> {
    if controller.lint_active() {
        return Err(("busy", "lint is running - wait for lint_done, or stop_lint".into()));
    }
    let how = how(args)?;
    let mut targets = picked(controller, args)?;
    if how.writes() {
        targets.retain(|target| target.takes(&how));
        if targets.is_empty() {
            return Err(("nothing_to_do", OWN_COMMAND.into()));
        }
    }
    if let Some(files) = files(args)? {
        return run_files(controller, &targets, &files, how, args);
    }
    let keys: Vec<String> = targets.iter().map(|target| target.key.clone()).collect();
    if args["affected"].as_bool().unwrap_or(false) {
        return run_affected(controller, &keys, args, how);
    }
    asked(controller, &keys, None, &how, args)?;
    let doing = doing(&how);
    controller.run_lint(&keys, how);
    let names: Vec<&str> = targets.iter().map(|target| target.name.as_str()).collect();
    Ok(match names.as_slice() {
        [one] => format!("{doing} {one}"),
        many => format!("{doing} {} projects", many.len()),
    })
}

/// What a run does, as its answer begins.
fn doing(how: &How) -> &'static str {
    match (&how.baseline, how.fix) {
        (None, false) => "lint",
        (None, true) => "lint --fix",
        (Some(Baseline::Prune), _) => "lint and prune the suppressions of",
        (Some(_), _) => "lint and suppress the errors of",
    }
}

/// `files`: a path or a list, from the repo or absolute.
fn files(args: &Value) -> Result<Option<Vec<String>>, Refusal> {
    match &args["files"] {
        Value::Null => Ok(None),
        Value::String(one) => Ok(Some(vec![one.clone()])),
        Value::Array(many) => Ok(Some(many.iter().filter_map(Value::as_str).map(str::to_string).collect())),
        _ => Err(("bad_args", "\"files\" is a path, or a list of them".into())),
    }
}

/// Refuses a fix of more of a .NET solution's files than one `dotnet format` takes: the rest would be fixed too.
fn fits(controller: &Controller, files: &BTreeMap<String, Vec<String>>, how: &How) -> Result<(), Refusal> {
    let long = if how.fix { controller.lint_too_many(files) } else { Vec::new() };
    let Some(target) = long.first().and_then(|key| controller.lint_target(key)) else { return Ok(()) };
    let count = files.get(&target.key).map_or(0, Vec::len);
    let why = format!("{count} files of {} are too many for one dotnet format", target.name);
    Err(("bad_args", format!("{why} - name fewer files, or fix the whole project")))
}

/// run_lint with `files`: those files alone, in the projects (of those picked) they're in.
fn run_files(
    controller: &mut Controller,
    targets: &[Target],
    files: &[String],
    how: How,
    args: &Value,
) -> Result<String, Refusal> {
    let (there, gone): (Vec<String>, Vec<String>) = files
        .iter()
        .cloned()
        .partition(|file| controller.root.join(lint_scope::from_root(&controller.root, file)).is_file());
    let (mut owned, mut left) = lint_scope::owners(&controller.root, targets, &there);
    for target in targets.iter().filter(|target| !target.takes_files()) {
        let whole = owned.remove(&target.key).unwrap_or_default();
        left.extend(whole.iter().map(|file| format!("{file} ({}'s own command lints its whole folder)", target.name)));
    }
    left.extend(gone.iter().map(|file| format!("{file} (not found)")));
    let named: Vec<String> = left.iter().take(NAMED_FILES).map(|file| clean(file, PATH_CHARS)).collect();
    let more = left.len().saturating_sub(NAMED_FILES);
    let left = if more == 0 { named.join(", ") } else { format!("{} and {more} more", named.join(", ")) };
    if owned.is_empty() {
        return Err(("nothing_to_do", format!("none of these is a file a project that lints reads: {left}")));
    }
    fits(controller, &owned, &how)?;
    let count: usize = owned.values().map(Vec::len).sum();
    let projects = owned.len();
    let keys: Vec<String> = owned.keys().cloned().collect();
    asked(controller, &keys, Some(&owned), &how, args)?;
    let doing = doing(&how);
    controller.run_lint_files(owned, how);
    let files = if count == 1 { "1 file".to_string() } else { format!("{count} files") };
    let projects = if projects == 1 { "1 project".to_string() } else { format!("{projects} projects") };
    let skipped = if left.is_empty() { String::new() } else { format!(" (left out: {left})") };
    Ok(format!("{doing} {files} in {projects}{skipped}"))
}

/// run_lint with `affected`: the projects (of those picked) with a file changed since `base`, up to `head`.
fn run_affected(controller: &mut Controller, keys: &[String], args: &Value, how: How) -> Result<String, Refusal> {
    let changes = controller
        .lint_changes(args["base"].as_str(), args["head"].as_str())
        .map_err(|error| ("bad_args", clean(&error, CLIENT_CHARS)))?;
    let affected: Vec<String> = changes.keys.iter().filter(|key| keys.contains(key)).cloned().collect();
    let base = clean(&changes.base, CLIENT_CHARS);
    if affected.is_empty() {
        return Err(("nothing_to_do", format!("no file a project lints changed since {base}")));
    }
    let narrowed = changes.narrowed.iter().filter(|(key, _)| affected.contains(key));
    fits(controller, &narrowed.map(|(key, files)| (key.clone(), files.clone())).collect(), &how)?;
    asked(controller, &affected, None, &how, args)?;
    let doing = doing(&how);
    controller.run_lint_changes(&affected, &changes, how);
    let projects = if affected.len() == 1 { "1 project".to_string() } else { format!("{} projects", affected.len()) };
    Ok(format!("{doing} {projects} changed since {base} ({} changed files)", changes.files.len()))
}

/// The lint part of the status: what the last results found, while there are some.
pub fn status(controller: &Controller) -> Value {
    let results = controller.lint_results();
    if results.is_empty() && !controller.lint_active() {
        return Value::Null;
    }
    // A result whose target is gone - left out by the profile, linted another way now - doesn't count.
    let known = |key: &str| controller.lint_targets().is_empty() || controller.lint_target(key).is_some();
    let kept: Vec<&LintResult> = results.iter().filter(|(key, _)| known(key)).map(|(_, result)| result).collect();
    let sum = |count: &dyn Fn(&LintResult) -> usize| kept.iter().map(|result| count(result)).sum::<usize>();
    let last = kept.iter().map(|result| result.at).max();
    let (new, suppressed) = (sum(&|result| result.count(Level::Error)), sum(&LintResult::suppressed));
    json!({
        "errors": new + suppressed,
        "new": new,
        "suppressed": suppressed,
        "warnings": sum(&|result| result.count(Level::Warning)),
        "fixable": sum(&LintResult::fixable),
        "failed": kept.iter().filter(|result| result.broke().is_some()).count(),
        "setup_errors": kept.iter().filter(|result| result.status == Status::SetupError).count(),
        "run": controller.lint_run_id(),
        "last_run": last.map(age),
    })
}

/// get_lint_results: the last results of the targets picked, by project, or their findings filtered (`file`, `rule`,
/// `errors_only`, `new_only`, `fixable`) a page at a time, or grouped (`group_by`).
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
    let new_only = args["new_only"] == true;
    let keep = |finding: &Finding| {
        file.as_ref().is_none_or(|file| finding.file.to_lowercase().contains(file.as_str()))
            && rule.is_none_or(|rule| finding.rule_name().eq_ignore_ascii_case(rule))
            && (!errors_only || finding.severity == Level::Error)
            && (!fixable_only || finding.fixable)
            && (!new_only || !finding.suppressed)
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
    let suppressed = kept.iter().filter(|(_, finding)| finding.suppressed).count();
    let mut answer = json!({
        "run": controller.lint_run_id(),
        "running": controller.lint_active(),
        "summary": {
            "errors": count(Level::Error),
            "new": count(Level::Error) - suppressed,
            "suppressed": suppressed,
            "warnings": count(Level::Warning),
            "fixable": kept.iter().filter(|(_, finding)| finding.fixable).count(),
            "projects": targets.len(),
            "files": ran.iter().map(|(_, result)| result.files).sum::<usize>(),
            "failed": ran.iter().filter(|(_, result)| result.broke().is_some()).count(),
            "setup_errors": ran.iter().filter(|(_, result)| result.status == Status::SetupError).count(),
        },
        "by_rule": lint::by_rule(kept.iter().map(|(target, finding)| (target.key.as_str(), *finding))),
        "setup_errors": setup_errors(&ran),
    });
    let narrowed = file.is_some() || rule.is_some() || errors_only || fixable_only || new_only;
    let filtered = !args["project"].is_null() || narrowed;
    match group {
        Some("rule") => {}
        Some("file") => answer["by_file"] = by_file(&kept),
        Some(_) => answer["projects"] = projects(controller, &targets),
        None if filtered => page(&mut answer, &kept, &controller.stale_lint_files(), args),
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
            let app = (!target.app.is_empty()).then_some(&target.app);
            let mut entry = json!({ "key": target.key, "name": target.name, "app": app, "status": status });
            if let (None, Linter::Dotnet { apps, .. }) = (app, &target.linter) {
                entry["apps"] = json!(apps);
            }
            if let Some(result) = result {
                entry["errors"] = json!(result.count(Level::Error) + result.suppressed());
                entry["new"] = json!(result.count(Level::Error));
                entry["suppressed"] = json!(result.suppressed());
                entry["warnings"] = json!(result.count(Level::Warning));
                entry["fixable"] = json!(result.fixable());
                entry["files"] = json!(result.files);
                entry["linted"] = json!(age(result.at));
                entry["seconds"] = json!((result.seconds * 10.0).round() / 10.0);
                if !result.fixed.is_empty() {
                    let named: Vec<String> = result.fixed.iter().take(FIXED_FILES).cloned().collect();
                    entry["fixed"] = json!({ "count": result.fixed.len(), "files": named });
                }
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
    let each = |(target, result): &(&'_ Target, &'_ LintResult)| (target.name.clone(), result.setup_errors.clone());
    let kept: Vec<(String, Vec<SetupError>)> = ran.iter().map(each).collect();
    let errors = kept.iter().flat_map(|(name, errors)| errors.iter().map(move |error| (name.as_str(), error)));
    let said: Vec<Value> = lint::merged(errors)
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

/// The findings kept, a page of them (`limit`, `offset`): errors first, then by file and line. `stale`: the files that
/// changed since they were linted.
fn page(answer: &mut Value, kept: &[(&Target, &Finding)], stale: &BTreeSet<String>, args: &Value) {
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
                "suppressed": finding.suppressed,
                "stale": stale.contains(&finding.file),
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
