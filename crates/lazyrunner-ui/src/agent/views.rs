//! What an agent reads of the screens that had no tool of their own: the durations (`D`), the timeline (`~`), an
//! app's start sheet (`x`, `e`), the startup checks, the marks (`'`), the changelog, the worktrees (`Alt+w`) and the
//! branches (its `Tab`).
//! Following, each opens its screen ([`crate::screen::follow`]).

use std::time::Instant;

use lazyrunner_core::changelog::{self, CHANGELOG, VERSION};
use lazyrunner_core::output::{Level, OutputLine, strip_ansi};
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::branches::{self, Branch};
use lazyrunner_core::run::health::{Breach, Metric};
use lazyrunner_core::run::pulls::Pull;
use lazyrunner_core::run::requests::{Request, Source};
use lazyrunner_core::run::{history, instances, worktrees};
use serde_json::{Value, json};

use super::Answer;

/// How long an agent's look at the branches reuses the pull requests `gh` last listed.
const PULLS_FRESH: std::time::Duration = std::time::Duration::from_secs(60);
use crate::screen::actions::Run;
use crate::screen::{Overlay, Ui};

/// The runs of each item the durations give.
const RUNS: usize = 10;
/// The timeline's lines: by default, and at most.
const TIMELINE_LINES: usize = 100;
const MOST_TIMELINE_LINES: usize = 500;
/// What `"format"` asks the timeline for its lines as objects.
const JSON_FORMAT: &str = "json";
/// The changelog's entries: by default, and at most.
const CHANGELOG_ENTRIES: usize = 3;
const MOST_CHANGELOG_ENTRIES: usize = 20;
/// What the worktrees' figures mean while they're still being read, and when they're missing.
const WORKTREES_HINT: &str = "reading: figures still coming in, ask again in a moment; ahead and behind are null \
                              without an upstream; size_complete false: at least size_bytes";
/// What the branches' figures mean, and how to act on one.
const BRANCHES_HINT: &str = "reading: still coming in, ask again in a moment; ahead and behind count against base,                              null when not counted; pull is null without an open one (pull_requests says why when                              there are none to read); to switch or open one, press_keys alt+w, tab, then j/k and                              enter (asks first), n or o";

fn tenths(seconds: f64) -> f64 {
    (seconds * 10.0).round() / 10.0
}

/// The durations (`D`): builds, starts, installs, test suites, lint and tasks, each with its last runs, its usual time and
/// how the last compares (`kind` narrows them: "build", "start", "test"...).
pub fn durations(controller: &Controller, args: &Value) -> Value {
    let wanted = args["kind"].as_str().map(str::to_lowercase);
    let kinds: Vec<Value> = controller
        .durations
        .grouped()
        .into_iter()
        .filter(|(kind, _)| wanted.as_ref().is_none_or(|wanted| kind.title().to_lowercase().contains(wanted.as_str())))
        .map(|(kind, items)| {
            let items: Vec<Value> = items
                .iter()
                .map(|item| {
                    let runs: Vec<Value> = item
                        .runs
                        .iter()
                        .rev()
                        .take(RUNS)
                        .map(|run| json!({ "at": run.at, "seconds": tenths(run.sec), "ok": run.ok }))
                        .collect();
                    let trend = history::trend(&item.runs);
                    json!({
                        "key": item.key,
                        "label": item.label,
                        "usual_seconds": controller.durations.usual(kind, &item.key).map(tenths),
                        "last_vs_usual": trend.and_then(|trend| trend.change).map(|change| (change * 100.0).round() / 100.0),
                        "runs": runs,
                    })
                })
                .collect();
            json!({ "kind": kind.title(), "items": items })
        })
        .collect();
    json!({ "kinds": kinds, "hint": "runs newest first; last_vs_usual +0.18 is 18% slower than usual" })
}

/// The worktrees (`Alt+w`, #36): each one's folder, branch, changed files, ahead/behind, last commit and size as last
/// read, the one lazyrunner runs marked `here`, and the free space on the repo's volume. A read is started when none
/// is under way; `reading` says the figures are still coming.
pub fn worktrees(controller: &mut Controller) -> Value {
    if !controller.worktrees.reading {
        controller.refresh_worktrees();
    }
    let root = controller.root.clone();
    let board = &controller.worktrees;
    let rows: Vec<Value> = board
        .entries
        .iter()
        .flatten()
        .map(|entry| {
            let (worktree, details) = (&entry.worktree, entry.details.unwrap_or_default());
            json!({
                "name": worktree.name(),
                "path": worktree.path.display().to_string(),
                "branch": worktree.branch,
                "head": worktree.head,
                "here": worktrees::same_path(&worktree.path, &root),
                "locked": worktree.locked,
                "folder_gone": worktree.prunable,
                "changed_files": details.dirty,
                "ahead": details.ahead_behind.map(|(ahead, _)| ahead),
                "behind": details.ahead_behind.map(|(_, behind)| behind),
                "last_commit_seconds_ago": details.commit_age,
                "size_bytes": entry.size.map(|size| size.bytes),
                "size_complete": entry.size.map(|size| size.complete),
            })
        })
        .collect();
    json!({
        "worktrees": rows,
        "free_bytes": board.free,
        "reading": board.reading,
        "hint": WORKTREES_HINT,
    })
}

/// The branches (`Alt+w` `Tab`, #36): each one's name, where it's checked out, how far it's ahead of and behind the
/// default branch, its upstream, its last commit and its open pull request with its checks. A read of each is started
/// when none is under way (the pull requests' at most once a minute); `reading` and `pulls_reading` say they're still
/// coming.
pub fn branches(controller: &mut Controller) -> Value {
    if !controller.branches.reading {
        controller.refresh_branches();
    }
    if !controller.branches.pulls_reading && !controller.branches.pulls_fresh(PULLS_FRESH) {
        controller.read_pulls();
    }
    let board = &controller.branches;
    let now = instances::now_secs();
    let rows: Vec<Value> = board.listing.as_ref().map_or_else(Vec::new, |listing| {
        let ordered = branches::ordered(listing, &controller.branch);
        ordered.iter().map(|branch| branch_row(controller, branch, now)).collect()
    });
    let listing = board.listing.as_ref();
    json!({
        "branches": rows,
        "base": listing.and_then(|listing| listing.base.clone()),
        "remote": listing.and_then(|listing| listing.remote.clone()),
        "pull_requests": board.pulls.word(),
        "reading": board.reading,
        "pulls_reading": board.pulls_reading,
        "hint": BRANCHES_HINT,
    })
}

/// A branch as an agent reads it.
fn branch_row(controller: &Controller, branch: &Branch, now: u64) -> Value {
    let checked_out = match controller.worktrees.checked_out(&branch.name).filter(|_| branch.remote.is_none()) {
        Some(entry) if worktrees::same_path(&entry.worktree.path, &controller.root) => Some("here".to_string()),
        Some(entry) => Some(entry.worktree.name()),
        None if branch.remote.is_none() && branch.name == controller.branch => Some("here".to_string()),
        None => None,
    };
    let upstream = branch.upstream.as_ref().map(|upstream| {
        json!({"name": upstream.name, "ahead": upstream.ahead, "behind": upstream.behind, "gone": upstream.gone})
    });
    json!({
        "name": branch.shown(),
        "remote": branch.remote,
        "checked_out": checked_out,
        "ahead": branch.base.map(|(ahead, _)| ahead),
        "behind": branch.base.map(|(_, behind)| behind),
        "upstream": upstream,
        "last_commit_seconds_ago": branch.committed.map(|at| now.saturating_sub(at)),
        "subject": branch.subject,
        "pull": controller.branches.pull(branch).map(pull_row),
    })
}

fn pull_row(pull: &Pull) -> Value {
    json!({
        "number": pull.number,
        "title": pull.title,
        "state": pull.state,
        "draft": pull.draft,
        "approved": pull.approved,
        "checks": pull.checks.word(),
        "url": pull.url,
    })
}

/// The timeline (`~`): every app's output in the order it came, each line after how long ago and its app; `app`,
/// `grep`, `errors_only` and `min_level` narrow it, `count` lines (the newest). With `"format": "json"`, the lines
/// as objects instead - `{"age_ms", "app", "level", "text"}`, without their colours and leaving out blank ones.
pub fn timeline(ui: &Ui, controller: &Controller, args: &Value) -> Answer {
    let only = match args["app"].as_str() {
        Some(_) => Some(super::app_index(controller, args)?),
        None => None,
    };
    let grep = args["grep"].as_str().map(str::to_lowercase);
    let errors_only = args["errors_only"].as_bool().unwrap_or(false);
    let least = match args["min_level"].as_str() {
        Some(name) => Some(
            super::watch::level_named(name)
                .ok_or_else(|| ("bad_args", "\"min_level\" is one of debug, info, warn, error".to_string()))?,
        ),
        None => None,
    };
    let objects = args["format"].as_str() == Some(JSON_FORMAT);
    let count = args["count"].as_u64().map_or(TIMELINE_LINES, |count| (count as usize).clamp(1, MOST_TIMELINE_LINES));
    let mut lines: Vec<(usize, &OutputLine)> = controller
        .states
        .iter()
        .enumerate()
        .filter(|(app, _)| only.is_none_or(|only| only == *app))
        .flat_map(|(app, state)| {
            (0..state.output.len()).filter_map(|at| state.output.at(at)).map(move |line| (app, line))
        })
        .filter(|(_, line)| !errors_only || line.severity() == Level::Error)
        .filter(|(_, line)| least.is_none_or(|least| line.severity() >= least))
        .filter(|(_, line)| grep.as_ref().is_none_or(|grep| line.text.to_lowercase().contains(grep.as_str())))
        .filter(|(_, line)| !objects || !strip_ansi(&line.text).trim().is_empty())
        .collect();
    lines.sort_by_key(|(_, line)| line.born);
    let first = lines.len().saturating_sub(count);
    let shown = &lines[first..];
    let age = |line: &OutputLine| ui.now.saturating_duration_since(line.born);
    if objects {
        let objects: Vec<Value> = shown
            .iter()
            .map(|(app, line)| {
                json!({
                    "age_ms": age(line).as_millis() as u64,
                    "app": controller.apps[*app].key,
                    "level": super::watch::level_name(line.severity()),
                    "text": strip_ansi(&line.text).trim_end(),
                })
            })
            .collect();
        return Ok(json!({ "matching": lines.len(), "shown": objects.len(), "lines": objects }));
    }
    let text: Vec<String> = shown
        .iter()
        .map(|(app, line)| format!("-{:.1}s {} | {}", age(line).as_secs_f64(), controller.apps[*app].key, line.text))
        .collect();
    Ok(json!({ "matching": lines.len(), "shown": text.len(), "text": text.join("\n") }))
}

/// An app's start sheet (`x`, `e`): what it's started with - its command line, its launch profile or its profile's
/// fields - and its environment with where each variable comes from, secrets masked. Without `app`, the focused one.
pub fn sheet(ui: &Ui, controller: &mut Controller, args: &Value) -> Answer {
    let app = match args["app"].as_str() {
        Some(_) => super::app_index(controller, args)?,
        None => ui.focus.min(controller.apps.len().saturating_sub(1)),
    };
    controller.know_database_apps();
    let text = crate::screen::sheet::copied(controller, app);
    Ok(json!({ "app": controller.apps[app].key, "text": text }))
}

/// The startup checks: the last checklist's results, or (`rerun`) the checks run again - the checklist opens and
/// fills in; call again for what they found.
pub fn checks(ui: &mut Ui, controller: &mut Controller, args: &Value) -> Value {
    let open = matches!(ui.overlay, Some(Overlay::Checklist(_)));
    if args["rerun"].as_bool() == Some(true) && !open {
        crate::screen::keys::run(ui, controller, &Run::Checklist);
    }
    let (items, ago) = match &ui.overlay {
        Some(Overlay::Checklist(list)) => (list.items.clone(), None),
        _ => match &ui.last_checks {
            Some((at, items)) => (items.clone(), Some(ui.now.saturating_duration_since(*at).as_secs())),
            None => (Vec::new(), None),
        },
    };
    let running = matches!(ui.overlay, Some(Overlay::Checklist(_)));
    let checks: Vec<Value> = items
        .iter()
        .map(|item| {
            let status = format!("{:?}", item.status).to_lowercase();
            json!({ "name": item.name, "status": status, "detail": item.detail })
        })
        .collect();
    let hint = match () {
        _ if running => "the checks run now: call again (without rerun) for what they found",
        _ if checks.is_empty() => "no checklist has run yet: rerun: true runs the checks",
        _ => "the last checklist's results: rerun: true runs them again",
    };
    json!({ "running": running, "seconds_ago": ago, "checks": checks, "hint": hint })
}

/// The marks (`'`): the lines the user marked in the columns, oldest first - what they want looked at - and the
/// bookmarks they keep across restarts (#84), each with its line number this run when it found its line.
pub fn marks(controller: &Controller) -> Value {
    let marks: Vec<Value> = crate::screen::marks::all(controller)
        .into_iter()
        .map(|(app, number)| {
            let text = controller.states[app].output.numbered(number, number).next().map(|line| line.text.clone());
            json!({ "app": controller.apps[app].key, "line": number, "text": text })
        })
        .collect();
    let bookmarks: Vec<Value> = controller
        .bookmarks()
        .iter()
        .map(|bookmark| {
            let line = controller.bookmark_line(&bookmark.id).map(|(_, number)| number);
            json!({ "name": bookmark.name, "app": bookmark.app, "note": bookmark.note, "text": bookmark.line, "line": line })
        })
        .collect();
    json!({ "marks": marks, "bookmarks": bookmarks })
}

/// An app's build as a map (#82): the running one, else its last - each project's state, its own time and usual,
/// and the critical path. Without `app`, the running build's, else the last one's.
pub fn build(ui: &Ui, controller: &Controller, args: &Value) -> Answer {
    let wanted = match args["app"].as_str() {
        Some(_) => Some(controller.apps[super::app_index(controller, args)?].key.clone()),
        None => controller.build_run_key(controller.apps.get(ui.focus).map(|app| app.key.as_str())),
    };
    let Some(run) = wanted.as_deref().and_then(|key| controller.build_run(key)) else {
        return Err(("not_found", "no build to show yet: a .NET, Rust or Java app's build makes one (build)".into()));
    };
    let critical = run.critical_path();
    let projects: Vec<Value> = (0..run.projects.len())
        .map(|at| {
            let project = &run.projects[at];
            let usual = controller
                .durations
                .usual(lazyrunner_core::run::history::Kind::Project, &format!("{}/{}", run.key, project.name));
            json!({
                "name": project.name,
                "state": run.state(at),
                "own_seconds": run.own_seconds(at).map(tenths),
                "done_at": project.done_at.map(tenths),
                "usual_seconds": usual.map(tenths),
                "critical": critical.contains(&at),
            })
        })
        .collect();
    let path: Vec<&str> = critical.iter().map(|&at| run.projects[at].name.as_str()).collect();
    Ok(json!({
        "key": run.key,
        "app": run.app,
        "at": run.at,
        "running": run.running(),
        "ok": run.ok,
        "seconds": run.seconds.map(tenths),
        "built": run.done(),
        "projects_count": run.projects.len(),
        "critical_path": path,
        "critical_seconds": run.critical_seconds().map(tenths),
        "projects": projects,
    }))
}

/// The changelog: what the newest versions changed (`count` of them), and the version that runs.
pub fn changelog(args: &Value) -> Value {
    let count =
        args["count"].as_u64().map_or(CHANGELOG_ENTRIES, |count| (count as usize).clamp(1, MOST_CHANGELOG_ENTRIES));
    let entries: Vec<Value> = changelog::entries(CHANGELOG, None, None)
        .into_iter()
        .take(count)
        .map(|entry| json!({ "version": entry.version, "date": entry.date, "lines": entry.lines }))
        .collect();
    json!({ "running": VERSION, "entries": entries })
}

/// A breach as an agent reads it: the app, what's over, by how much, for how long, and whether it's an alert yet.
fn breach(breach: &Breach) -> Value {
    json!({
        "app": breach.app,
        "metric": breach.metric.name(),
        "value": breach.metric.say(breach.value),
        "target": breach.metric.say(breach.target),
        "seconds": Instant::now().saturating_duration_since(breach.since).as_secs(),
        "alert": breach.alert(),
        "acknowledged": breach.acknowledged,
    })
}

/// The stack's alerts: breaches that lasted a minute, until the app recovers (get_status).
pub fn alerts(controller: &Controller) -> Value {
    Value::Array(controller.health.alerts().map(breach).collect())
}

/// The Health tab (#35): each app's readings against its targets, and its breaches; the alerts.
pub fn health(controller: &Controller) -> Value {
    let apps: Vec<Value> = (0..controller.apps.len())
        .map(|index| {
            let app = &controller.apps[index];
            let reading = |metric: Metric| match controller.reading(index, metric) {
                Some((value, target)) => {
                    let over = controller.judged(index, metric).is_some_and(|(value, target)| value > target);
                    json!({ "value": metric.say(value), "target": metric.say(target), "over": over })
                }
                None => Value::Null,
            };
            json!({
                "key": app.key,
                "name": app.name,
                "up": controller.states[index].is_up(),
                "p95": reading(Metric::P95),
                "errorRate": reading(Metric::Errors),
                "memory": reading(Metric::Memory),
                "cpu": reading(Metric::Cpu),
                "memoryGrowth": reading(Metric::Growth),
                "threadPool": reading(Metric::Starvation),
                "gc": reading(Metric::Gc),
                "heapGrowth": reading(Metric::Leak),
                "exceptions": reading(Metric::Exceptions),
                "runtime": runtime(controller, &app.key),
                "breaches": controller.health.of(&app.key).map(breach).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "apps": apps,
        "alerts": alerts(controller),
        "note": "A reading over its target for a minute is an alert until the app recovers; a on the Health tab \
                 acknowledges it. Targets come from the profile's health, else p95 1000 ms, 5% 5xx, 2048 MB, 90% CPU; \
                 a .NET app's runtime: a thread pool queue rising 5 s while threads climb, 20% GC for 30 s, a heap \
                 20% over its low of 10 minutes ago, 10 exceptions/s for 10 s.",
    })
}

/// A .NET app's runtime (#119) for get_status and the Health view: its latest second of counters, rates per second
/// and collections per minute; or why it can't be read. Null for an app that isn't .NET or isn't up.
pub fn runtime(controller: &Controller, key: &str) -> Value {
    let Some(runtime) = controller.runtime_of(key) else { return Value::Null };
    let Some(second) = runtime.latest() else { return json!({ "unavailable": runtime.reach.said() }) };
    let tenths = |value: f64| (value * 10.0).round() / 10.0;
    json!({
        "gc_percent": tenths(second.gc_percent),
        "gen0_per_min": tenths(second.per_minute(second.gen0)),
        "gen1_per_min": tenths(second.per_minute(second.gen1)),
        "gen2_per_min": tenths(second.per_minute(second.gen2)),
        "heap_mb": tenths(second.heap_mb),
        "alloc_mb_per_sec": tenths(second.allocated_mb_per_second()),
        "threads": second.threads,
        "queue": second.queue,
        "completed_per_sec": tenths(second.per_second(second.completed)),
        "exceptions_per_sec": tenths(second.exceptions_per_second()),
        "contentions_per_sec": tenths(second.per_second(second.contentions)),
        "working_set_mb": tenths(second.working_set_mb),
    })
}

/// The log lines of a request read from its app's events, for get_request: exactly its own (by RequestId), the newest
/// `most`; none for one read from its console.
pub(super) fn event_log(controller: &Controller, request: &Request, most: usize) -> Option<Value> {
    if request.source != Source::Events {
        return None;
    }
    let numbers = request.exact.as_ref()?;
    let output = &controller.state(&request.app)?.output;
    let kept: Vec<(u64, &OutputLine)> =
        numbers.iter().filter_map(|&number| Some((number, output.numbered(number, number).next()?))).collect();
    let lines: Vec<String> = kept
        .iter()
        .skip(kept.len().saturating_sub(most))
        .map(|(number, line)| format!("{number} {}", line.text))
        .collect();
    Some(json!({
        "known": true,
        "count": numbers.len(),
        "kept": kept.len(),
        "errors": kept.iter().filter(|(_, line)| crate::screen::copy::is_error(line)).count(),
        "possibly_mixed": false,
        "text": lines.join("\n"),
    }))
}

/// A request's waterfall (#38) for get_request: its spans in the order they started and its time in the app itself.
pub fn waterfall(fall: &lazyrunner_core::run::waterfall::Waterfall) -> Value {
    use lazyrunner_core::run::waterfall::Kind;
    let spans: Vec<Value> = fall
        .spans
        .iter()
        .map(|span| {
            let kind = match span.kind {
                Kind::Db => "db",
                Kind::Http => "http",
                Kind::Exception => "exception",
                Kind::Span => "span",
            };
            json!({
                "kind": kind,
                "start_ms": (span.start * 10.0).round() / 10.0,
                "ms": (span.ms * 10.0).round() / 10.0,
                "what": span.label,
                "line": span.line,
                "runs": if span.repeats.is_empty() { 1 } else { span.repeats.len() },
                "depth": span.depth,
                "critical": span.critical,
            })
        })
        .collect();
    json!({
        "ms": fall.ms,
        "in_the_app_ms": fall.unaccounted.round(),
        "source": if fall.exact { "opentelemetry" } else { "log" },
        "spans": spans,
        "note": "From the request's log lines and when each arrived: a database command ends at its line, a call \
                 runs from its start line to its end line; in_the_app_ms is the time no line accounts for.",
    })
}

/// A request against a baseline (get_request's baseline): row against row, and the digest.
pub fn compare(
    request: &lazyrunner_core::run::requests::Request,
    baseline: &lazyrunner_core::run::requests::Request,
) -> Value {
    let rows: Vec<Value> = lazyrunner_core::run::waterfall::compare(request, baseline)
        .iter()
        .map(|row| json!({ "what": row.what, "this": row.this, "baseline": row.baseline, "differs": row.differs() }))
        .collect();
    json!({
        "baseline": baseline.seq,
        "digest": lazyrunner_core::run::waterfall::digest(request, baseline),
        "rows": rows,
    })
}

/// An app's newest CPU capture (#83): its time on the CPU, the top frames by self time, the split by namespace, and
/// how each top frame changed since the capture before.
pub fn profile(controller: &Controller, key: &str) -> Answer {
    use lazyrunner_core::run::profile::short;
    let kept = controller.profiles_of(key);
    let Some(newest) = kept.last() else {
        let why = "no capture of it yet: profile_app samples it (then wait for profile_done)";
        return Err(("not_found", why.into()));
    };
    let before = kept.len().checked_sub(2).and_then(|at| kept.get(at));
    let changes = before.map(|before| newest.compare(before));
    let total = newest.total().max(f64::EPSILON);
    let top: Vec<Value> = newest
        .top(15)
        .iter()
        .map(|hot| {
            let change = changes.as_ref().map(|changes| changes.get(&hot.name).copied().unwrap_or(0.0).round());
            json!({
                "frame": hot.name,
                "short": short(&hot.name),
                "self_ms": hot.own.round(),
                "self_share": (hot.own / total * 1000.0).round() / 1000.0,
                "total_ms": hot.total.round(),
                "change_ms": change,
            })
        })
        .collect();
    let namespaces: Vec<Value> = newest
        .namespaces()
        .iter()
        .take(10)
        .map(|(space, ms)| json!({ "namespace": space, "self_ms": ms.round(), "share": (ms / total * 1000.0).round() / 1000.0 }))
        .collect();
    Ok(json!({
        "app": key,
        "at": newest.at,
        "seconds": newest.seconds,
        "cpu_ms": total.round(),
        "captures_kept": kept.len(),
        "top_frames": top,
        "namespaces": namespaces,
        "compared_with": before.map(|before| before.at.clone()),
        "note": "Sampled with dotnet-trace: each thread's time on the CPU, merged into one call tree. self_ms is time in the frame itself, total_ms in it and all it called; change_ms is against the capture before.",
    }))
}

/// The log receiver (`"logs": "lazyrunner"`): whether it's on, its port (none when it couldn't listen), and the events
/// each .NET app sent it, and each other app that sent any.
pub(crate) fn log_receiver(controller: &Controller) -> Value {
    if !controller.project.receive_logs && controller.logs.port.is_none() {
        return json!({ "on": false });
    }
    let count = |app: &lazyrunner_core::profile::App| controller.logs.events.received(&app.key);
    let sending = controller.apps.iter().filter(|app| app.is_dotnet() || count(app) > 0);
    let events: serde_json::Map<String, Value> = sending.map(|app| (app.key.clone(), json!(count(app)))).collect();
    json!({ "on": true, "port": controller.logs.port, "events": events })
}

#[cfg(test)]
mod tests {
    use lazyrunner_core::output::Hue;
    use lazyrunner_core::run::Event;
    use lazyrunner_core::run::log_events::parse;

    use super::*;

    #[tokio::test]
    async fn the_timeline_as_objects_has_no_colours_no_blank_lines_and_a_least_level() {
        let (_temp, mut controller) = super::super::testing::controller("timeline-json");
        let (mut ui, _) = Ui::new(&controller, None, Instant::now());
        let at = ui.now;
        ui.now = at + std::time::Duration::from_millis(1500);
        let output = &mut controller.states[0].output;
        output.push("\u{1b}[32minfo\u{1b}[0m: Now listening   ", at);
        output.push("\u{1b}[0m   ", at);
        output.push_hued("fail: Order 9 was not found", Some(Hue::Red), at);
        let answer = timeline(&ui, &controller, &json!({ "format": "json" })).unwrap();
        assert_eq!(answer["matching"], 2, "the blank line left out: {answer}");
        let lines = answer["lines"].as_array().unwrap();
        assert_eq!(
            lines[0],
            json!({ "age_ms": 1500, "app": "orders", "level": "info", "text": "info: Now listening" })
        );
        assert_eq!(lines[1]["level"], "error");
        let errors = timeline(&ui, &controller, &json!({ "format": "json", "min_level": "warn" })).unwrap();
        assert_eq!(errors["shown"], 1);
        assert!(timeline(&ui, &controller, &json!({ "min_level": "loud" })).is_err());
        let text = timeline(&ui, &controller, &json!({ "count": 1 })).unwrap();
        assert_eq!(text["text"], "-1.5s orders | fail: Order 9 was not found", "the text as before");
    }

    #[tokio::test]
    async fn the_log_receiver_says_its_port_and_each_dotnet_apps_events() {
        let (_temp, mut controller) = super::super::testing::controller("agent-log-receiver");
        assert_eq!(log_receiver(&controller), json!({ "on": false }));
        controller.logs.port = Some(47999);
        let batch =
            "{\"@t\":\"2026-12-15T09:30:01Z\",\"@mt\":\"Placed\"}\n{\"@t\":\"2026-12-15T09:30:02Z\",\"@mt\":\"Paid\"}";
        controller.handle(Event::LogEvents(parse(batch, "orders", 10)));
        let said = log_receiver(&controller);
        assert_eq!((said["on"].clone(), said["port"].clone()), (json!(true), json!(47999)));
        assert_eq!((said["events"]["orders"].clone(), said["events"]["billing"].clone()), (json!(2), json!(0)));
        assert!(said["events"].get("shop").is_none(), "an npm app sends none");
        controller.handle(Event::OtlpLogs(parse(batch, "shop", 10)));
        assert_eq!(log_receiver(&controller)["events"]["shop"], json!(2), "until it does");
    }
}
