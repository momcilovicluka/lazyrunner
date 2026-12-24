//! The scenes of the views a key opens - lint, jobs, worktrees, the flame chart, the audit, the ports, the log
//! levels, the settings and the keys - each seeded as its reads would have found the made-up shop.

use lazyrunner_core::run::Event;
use lazyrunner_core::run::audit::Severity;

use super::*;

/// The Lint view (I): checkout's findings, one of the web workspace's four projects. The projects are found on disk,
/// so the root is the sample repo while the view opens.
pub fn lint(demo: &mut Demo) {
    use lazyrunner_core::run::lint::{Finding, Level};
    let shown = std::mem::replace(&mut demo.controller.root, demo.temp.join("repo"));
    let workspace = demo.controller.root.join("web").join("shop");
    write(workspace.join("nx.json"), "{}");
    for name in LINT_PROJECTS {
        let project = json!({ "name": name, "targets": { "lint": { "executor": "@nx/eslint:lint" } } });
        write(workspace.join("libs").join(name).join("project.json"), &project.to_string());
    }
    demo.press(KeyCode::Char('I'));
    demo.controller.root = shown;
    let logged = demo.controller.log.len();
    for project in LINT_PROJECTS {
        let found = LINT_FINDINGS.iter().filter(|(of, ..)| *of == project);
        let findings = found.map(|&(_, file, (line, column), rule, message, fixable)| Finding {
            file: format!("web/shop/libs/{project}/src/{file}"),
            line,
            column,
            rule: Some(rule.into()),
            severity: if rule == WARNS { Level::Warning } else { Level::Error },
            message: message.into(),
            fixable,
            suppressed: false,
            seen: 0,
        });
        demo.controller.pretend_linted(project, findings.collect());
    }
    demo.controller.log.truncate(logged); // the runs' lines, logged at the real time
    for _ in 1..LINT_PROJECTS.len() {
        demo.press(KeyCode::Char('j')); // to the clean one: the others' counts keep their colours
    }
}

/// The findings of one project (I, then Enter).
pub fn findings(demo: &mut Demo) {
    lint(demo);
    for key in ['k', 'k'] {
        demo.press(KeyCode::Char(key));
    }
    demo.press(KeyCode::Enter);
}

/// The heatmap (H, then Tab three times): ten minutes of the APIs' endpoints, Orders slower since it was built again and
/// Billing failing until its alert, the cursor on a cell of that.
pub fn heatmap(demo: &mut Demo) {
    use lazyrunner_core::run::moments::Moment;
    let now = today(9, 41, 54);
    let ago = |seconds: i64| &now - jiff::SignedDuration::from_secs(seconds);
    demo.controller.moments.items.clear();
    for (kind, app, text, seconds) in HEATMAP_MOMENTS {
        let (at, seen) = (ago(seconds).timestamp(), demo.ui.started);
        demo.controller.moments.items.push_back(Moment { at, seen, kind, app: Some(app.into()), text: text.into() });
    }
    let mut served: Vec<(i64, &str, Finished)> = Vec::new();
    for (row, (app, method, path, usual, every)) in HEATMAP_ENDPOINTS.into_iter().enumerate() {
        for (at, seconds) in (row as i64 * 7..HEATMAP_SECONDS).step_by(every).enumerate() {
            let wave = 1.0 + ((at * 7 + row * 3) % 10) as f64 / 10.0;
            let slower = if app == "orders" && seconds < HEATMAP_REBUILT { 6.0 } else { 1.0 };
            let failing = app == "billing" && (60..160).contains(&seconds) && at % 2 == 0;
            let (status, ms) = if failing { (500, 1_400.0 * wave) } else { (200, usual * wave * slower) };
            let request =
                Finished { method: method.into(), path: path.into(), status, ms: Some(ms), ..Finished::default() };
            served.push((seconds, app, request));
        }
    }
    served.sort_by_key(|(seconds, ..)| std::cmp::Reverse(*seconds));
    for (seconds, app, request) in served {
        demo.controller.requests.add(app, request, ago(seconds));
    }
    demo.ui.heatmap.clock = Some((demo.ui.now, now.timestamp()));
    demo.press(KeyCode::Char('H'));
    for _ in 0..3 {
        demo.press(KeyCode::Tab);
    }
    demo.svg(SIZE); // the first frame says how many columns there's room for
    for _ in 0..HEATMAP_PICKED.0 {
        demo.press(KeyCode::Char('j'));
    }
    for _ in 0..HEATMAP_PICKED.1 {
        demo.press(KeyCode::Char('h'));
    }
}

/// The background jobs (Alt+j): Orders' recurring Hangfire jobs, their schedules and how their last runs went.
pub fn jobs(demo: &mut Demo) {
    use lazyrunner_core::run::jobs::{Counts, Found, Hosted, Job, Queue, Recurring, Server, Snapshot, State, Storage};
    let recurring = |&(id, cron, next_in, last_ago, state, last_ms): &RecurringRow| Recurring {
        id: id.into(),
        cron: cron.into(),
        next_in: Some(next_in),
        last_ago: Some(last_ago),
        last_job: Some("4180".into()),
        last_state: Some(state.into()),
        last_ms,
        ..Recurring::default()
    };
    let failed = |id: &str, name: &str, since, message: &str| Job {
        id: id.into(),
        state: State::Failed,
        name: name.into(),
        recurring: None,
        since: Some(since),
        due_in: None,
        exception: Some("System.InvalidOperationException".into()),
        message: Some(message.into()),
        server: None,
        reason: None,
    };
    let snapshot = Snapshot {
        recurring: RECURRING.iter().map(recurring).collect(),
        jobs: vec![
            failed("4191", "Payments.Retry", 258, "Payment 1042 has no provider"),
            failed("4187", "Mailer.SendReceipt", 1_900, "Order 1038 has no email"),
        ],
        queues: vec![Queue { name: "default".into(), enqueued: 3, fetched: 1 }],
        servers: vec![Server {
            id: "orders:8124".into(),
            workers: 20,
            queues: vec!["default".into()],
            heartbeat_ago: Some(4),
        }],
        counts: Counts { processing: 0, failed: 2, scheduled: 0, enqueued: 3 },
    };
    let dashboard = Some("/hangfire".to_string());
    let board = &mut demo.controller.jobs;
    board.hosted = Some(vec![Hosted { key: "orders".into(), storage: Storage::SqlServer, dashboard }]);
    board.found = Some(Found { server: "localhost".into(), database: "ShopLocal".into(), snapshot });
    (board.read_at, board.reading) = (Some(demo.ui.now), true); // a read under way: none is started
    demo.press_alt('j');
    demo.press(KeyCode::Char('j'));
}

/// The worktrees (Alt+w): this one, main, a fix ahead of its upstream with changes, and one far behind.
pub fn worktrees(demo: &mut Demo) {
    use lazyrunner_core::run::worktrees::{Details, News, Size, Worktree};
    demo.press_alt('w');
    let mut news = Vec::new();
    let mut listed = Vec::new();
    for (path, branch, dirty, ahead_behind, hours, megabytes) in WORKTREES {
        let head = "1a2b3c4d5e6f7a8b".to_string();
        listed.push(Worktree { path: path.into(), head, branch: Some(branch.into()), ..Worktree::default() });
        let details = Details { dirty: Some(dirty), ahead_behind: Some(ahead_behind), commit_age: Some(hours * 3600) };
        news.push(News::Details { path: path.into(), details });
        news.push(News::Size { path: path.into(), size: Size { bytes: megabytes << 20, complete: true } });
    }
    news.insert(0, News::Listed { worktrees: Some(listed), free: Some(DISK_FREE) });
    news.push(News::Done);
    let generation = demo.controller.worktrees.generation;
    for news in news {
        demo.controller.handle(Event::Worktrees { generation, news });
    }
    demo.press(KeyCode::Char('j'));
}

/// A capture of Orders' CPU as a flame chart (Alt+p): placing an order, its tax rules' regex the widest.
pub fn flame(demo: &mut Demo) {
    let frames: Vec<serde_json::Value> = FLAME_FRAMES.iter().map(|name| json!({ "name": name })).collect();
    let mut events = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut at = 0;
    for (stack, ms) in FLAME_STACKS {
        let same = open.iter().zip(stack).take_while(|(a, b)| a == b).count();
        events.extend(open.drain(same..).rev().map(|frame| json!({ "type": "C", "frame": frame, "at": at })));
        events.extend(stack[same..].iter().map(|frame| json!({ "type": "O", "frame": frame, "at": at })));
        open.extend(&stack[same..]);
        at += ms;
    }
    events.extend(open.into_iter().rev().map(|frame| json!({ "type": "C", "frame": frame, "at": at })));
    let text = json!({ "shared": { "frames": frames }, "profiles": [{ "type": "evented", "events": events }] });
    let taken = lazyrunner_core::time::rfc3339(&today(9, 40, 31));
    let capture = lazyrunner_core::run::profile::from_speedscope(&text.to_string(), "orders", &taken, 10);
    demo.controller.profiles.insert("orders".into(), vec![capture.expect("the made-up capture")]);
    demo.controller.last_profiled = Some(("orders".into(), demo.ui.now));
    demo.buffer(SIZE); // a capture just done opens on its own
}

/// The audit (A): Shop's packages, the vulnerable ones first, and what fixes each.
pub fn audit(demo: &mut Demo) {
    use lazyrunner_core::run::audit::{Advisory, Fix, Package};
    let package = |&(name, current, latest, severity, id): &AuditRow| {
        let major = current.split('.').next() != latest.split('.').next();
        let advisory = |severity| Advisory {
            id: id.into(),
            url: format!("https://github.com/advisories/{id}"),
            title: String::new(),
            severity,
            range: String::new(),
        };
        Package {
            name: name.into(),
            current: current.into(),
            wanted: Some(current.into()),
            latest: Some(latest.into()),
            direct: true,
            severity,
            advisories: severity.map(advisory).into_iter().collect(),
            fix: severity.map(|_| Fix { package: name.into(), version: latest.into(), major }),
            via: Vec::new(),
            projects: Vec::new(),
        }
    };
    let logged = demo.controller.log.len();
    for (key, packages) in AUDITED {
        let result = Ok(packages.iter().map(package).collect());
        demo.controller.handle(Event::Audit { key: key.into(), result });
    }
    demo.controller.log.truncate(logged);
    demo.press(KeyCode::Char('A'));
    demo.press(KeyCode::Char('l'));
}

/// The port map (P): every port the apps want, Billing's taken by a process from outside lazyrunner.
pub fn ports(demo: &mut Demo) {
    use lazyrunner_core::run::net::{Listening, Owner};
    demo.controller.reserved = || vec![(49_700, 49_799), (50_000, 50_059)];
    let billing = demo.index("billing");
    demo.controller.states[billing].status = Status::Stopped;
    let mut listening = Listening::default();
    listening.ports.insert(BILLING_PORT, Owner { pid: 4120, name: "node.exe".into() });
    listening.commands.insert(4120, "node mock-billing.mjs".into());
    for (at, (key, name)) in
        [("orders", "Orders.exe"), ("shop", "node.exe"), ("console", "node.exe")].into_iter().enumerate()
    {
        let port = demo.controller.port(key).expect("a port");
        listening.ports.insert(port, Owner { pid: 8_100 + at as u32, name: name.into() });
    }
    let logged = demo.controller.log.len();
    demo.controller.handle(Event::Listening(listening));
    demo.controller.log.truncate(logged);
    demo.press(KeyCode::Char('P'));
}

/// The APIs' runtimes as their counters say, a minute of them: a heap that fills and is collected, a calm pool.
pub fn runtimes(demo: &mut Demo) {
    use lazyrunner_core::run::runtime::{Counters, Reach};
    let second = |at: usize| Counters {
        gc_percent: 3.0,
        gen0: 4.0,
        gen1: 1.0,
        gen2: f64::from(u8::from(at.is_multiple_of(20))),
        heap_mb: 120.0 + (at % 20) as f64 * 3.0,
        allocated: 8_000_000.0,
        threads: 8.0,
        queue: 0.0,
        completed: 30.0,
        exceptions: 1.0,
        contentions: 0.0,
        working_set_mb: 310.0,
        interval: 1.0,
    };
    let minute: Vec<Counters> = (0..60).map(second).collect();
    for (key, pid) in [("orders", 8100), ("billing", 8101)] {
        demo.controller.pretend_runtime(key, Reach::Reading(pid), &minute);
    }
}

/// Orders' log levels (Alt+l): the default, EF Core's SQL and the rest, and how loud each is.
pub fn levels(demo: &mut Demo) {
    let orders = demo.index("orders");
    let at = demo.ui.now;
    for round in 0..LOUD[0].1 {
        for (category, _, said) in LOUD.iter().filter(|(_, lines, _)| round < *lines) {
            for line in [format!("info: {category}"), format!("      {said}")] {
                demo.controller.states[orders].output.push(&line, at);
            }
        }
    }
    demo.ui.focus = orders;
    demo.press_alt('l');
}

/// The settings (, then Tab): lazyrunner's own, its display fields open.
/// The profile is checked against the sample repo as they open; the status line keeps the made-up root.
pub fn settings(demo: &mut Demo) {
    let repo = demo.temp.join("repo");
    let profile = repo.join("sample.json");
    std::fs::copy(sample_profile(), &profile).expect("the made-up profile");
    demo.controller.project.path = profile;
    let shown = std::mem::replace(&mut demo.controller.root, repo);
    for code in [KeyCode::Char(','), KeyCode::Tab, KeyCode::Char('j'), KeyCode::Char('j'), KeyCode::Char('l')] {
        demo.press(code);
    }
    demo.controller.root = shown;
}

/// Every key (?), each group in its own colour.
pub fn keys(demo: &mut Demo) {
    demo.press(KeyCode::Char('?'));
}

/// How long ago the heatmap's first request came, and when Orders was built again.
const HEATMAP_SECONDS: i64 = 590;
const HEATMAP_REBUILT: i64 = 250;
/// The cursor: the row, and how many columns before the newest.
const HEATMAP_PICKED: (usize, usize) = (2, 10);
/// An endpoint's app, method and path, its usual time, and how many seconds pass between two of its requests.
const HEATMAP_ENDPOINTS: [(&str, &str, &str, f64, usize); 9] = [
    ("orders", "GET", "/api/orders", 24.0, 5),
    ("orders", "GET", "/api/orders/1042", 9.0, 7),
    ("billing", "GET", "/api/invoices/1042", 32.0, 9),
    ("orders", "POST", "/api/orders", 48.0, 17),
    ("billing", "GET", "/api/invoices", 70.0, 21),
    ("orders", "PUT", "/api/orders/1043/items", 40.0, 26),
    ("billing", "POST", "/api/invoices/1042/pay", 210.0, 43),
    ("orders", "GET", "/api/vouchers/SPRING", 6.0, 57),
    ("orders", "GET", "/health", 2.0, 30),
];
const HEATMAP_MOMENTS: [(lazyrunner_core::run::moments::Kind, &str, &str, i64); 4] = [
    (lazyrunner_core::run::moments::Kind::Started, "billing", "Billing started", 560),
    (lazyrunner_core::run::moments::Kind::Built, "orders", "Orders built in 6.2s", 256),
    (lazyrunner_core::run::moments::Kind::Restarted, "orders", "Orders started again", 250),
    (lazyrunner_core::run::moments::Kind::Alert, "billing", "Billing 5xx 50%, over its 5% target", 95),
];
const LINT_PROJECTS: [&str; 4] = ["cart", "checkout", "data", "ui"];
const WARNS: &str = "no-console";
const UNUSED_IMPORT: &str = "unused-imports/no-unused-imports";
const ANY: &str = "@typescript-eslint/no-explicit-any";
const ANY_SAYS: &str = "Unexpected any. Specify a different type.";
const CONSOLE_SAYS: &str = "Unexpected console statement.";

/// What ESLint found: the project, the file, where, the rule, what it says and whether --fix clears it.
type LintRow = (&'static str, &'static str, (u64, u64), &'static str, &'static str, bool);
const LINT_FINDINGS: [LintRow; 9] = [
    ("cart", "cart-page.ts", (4, 10), UNUSED_IMPORT, "'Coupon' is defined but never used.", true),
    ("checkout", "address-form.ts", (3, 10), UNUSED_IMPORT, "'Country' is defined but never used.", true),
    ("checkout", "address-form.ts", (57, 9), "prefer-const", "'postcode' is never reassigned. Use 'const'.", true),
    ("checkout", "payment.service.ts", (21, 5), WARNS, CONSOLE_SAYS, false),
    ("checkout", "payment.service.ts", (38, 28), ANY, ANY_SAYS, false),
    ("checkout", "payment.service.ts", (64, 15), "eqeqeq", "Expected '===' and instead saw '=='.", false),
    ("checkout", "summary.ts", (12, 7), "prefer-const", "'total' is never reassigned. Use 'const'.", true),
    ("checkout", "voucher.ts", (30, 3), WARNS, CONSOLE_SAYS, false),
    ("data", "orders.client.ts", (18, 22), ANY, ANY_SAYS, false),
];

/// A recurring job: its id and cron, the seconds to its next run and since its last, how that went and took (ms).
type RecurringRow = (&'static str, &'static str, i64, i64, &'static str, Option<u64>);
const RECURRING: [RecurringRow; 4] = [
    ("abandoned-carts", "*/15 * * * *", 312, 588, "Succeeded", Some(840)),
    ("nightly-stock-sync", "0 2 * * *", 59_400, 27_000, "Succeeded", Some(48_200)),
    ("payment-retries", "*/5 * * * *", 42, 258, "Failed", None),
    ("weekly-sales-report", "0 7 * * 1", 172_800, 432_000, "Succeeded", Some(6_100)),
];

const DISK_FREE: u64 = 120 << 30;
/// A worktree: its folder and branch, changed files, commits ahead and behind, its last commit's age (hours) and MB.
type WorktreeRow = (&'static str, &'static str, usize, (usize, usize), u64, u64);
const WORKTREES: [WorktreeRow; 4] = [
    ("/work/shop", "feature/checkout-v2", 4, (2, 0), 1, 3_400),
    ("/work/shop-main", "main", 0, (0, 0), 5, 3_100),
    ("/work/shop-fix-vat", "fix/vat-rounding", 1, (3, 1), 26, 2_900),
    ("/work/shop-reports", "feature/daily-reports", 0, (0, 14), 216, 1_200),
];

/// The capture's frames, and the stacks it saw (by frame) with how long each was on the CPU (ms).
const FLAME_FRAMES: [&str; 12] = [
    "Thread (1)",
    "Orders!Shop.Orders.Api.Program.Main()",
    "Orders!Shop.Orders.Api.OrdersController.Create(class CreateOrder)",
    "Orders!Shop.Orders.Checkout.Basket.Place(class Cart)",
    "Orders!Shop.Orders.Pricing.Quote.Total(class Cart)",
    "Orders!Shop.Orders.Pricing.TaxRules.Match(class Item)",
    "System.Text.RegularExpressions!System.Text.RegularExpressions.Regex.IsMatch(class System.String)",
    "Orders!Shop.Orders.Pricing.Vouchers.Apply(class Quote)",
    "Microsoft.EntityFrameworkCore!Microsoft.EntityFrameworkCore.DbContext.SaveChanges()",
    "Orders!Shop.Orders.Api.OrdersController.List(int32)",
    "System.Text.Json!System.Text.Json.JsonSerializer.Serialize(class System.Object)",
    "CPU_TIME",
];
const FLAME_STACKS: [(&[usize], u32); 8] = [
    (&[0, 1, 2, 3, 4, 5, 6, 11], 412),
    (&[0, 1, 2, 3, 4, 5, 11], 96),
    (&[0, 1, 2, 3, 4, 7, 11], 118),
    (&[0, 1, 2, 3, 4, 11], 41),
    (&[0, 1, 2, 3, 8, 11], 164),
    (&[0, 1, 2, 11], 22),
    (&[0, 1, 9, 10, 11], 131),
    (&[0, 1, 9, 11], 37),
];

/// A package of the audit: its name, its version and the latest, and how bad its advisory is, with its id.
type AuditRow = (&'static str, &'static str, &'static str, Option<Severity>, &'static str);
const AUDITED: [(&str, &[AuditRow]); 5] = [
    ("orders", &[("Example.Json", "13.0.3", "13.0.4", None, "")]),
    ("billing", &[]),
    (
        "shop",
        &[
            ("example-parser", "4.2.0", "4.2.3", Some(Severity::High), "GHSA-made-up00-0001"),
            ("example-fetch", "1.6.2", "2.0.1", Some(Severity::Moderate), "GHSA-made-up00-0002"),
            ("example-router", "6.28.0", "7.9.4", None, ""),
            ("example-forms", "7.53.1", "7.54.0", None, ""),
        ],
    ),
    ("docs", &[("example-bundler", "5.4.10", "7.1.9", None, "")]),
    ("console", &[]),
];

/// The categories Orders logs the most from, the loudest first: how often in the last minute, and what each says.
const LOUD: [(&str, usize, &str); 3] = [
    ("Microsoft.EntityFrameworkCore.Database.Command[20101]", 64, "Executed DbCommand (3ms)"),
    ("Microsoft.AspNetCore.Hosting.Diagnostics[1]", 36, "Request starting HTTP/1.1 GET /api/orders"),
    ("Shop.Orders.Api[0]", 18, "Listing orders, page 1"),
];
