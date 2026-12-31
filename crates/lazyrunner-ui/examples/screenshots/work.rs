//! The scenes of what you do with a running stack - its structured events, a request compared with another worktree or
//! sent in a burst, the last build over the code map, an agent at work - and a Python app's tests and migrations.

use std::io::{BufRead, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};

use lazyrunner_core::run::build_map::BuildRun;
use lazyrunner_core::run::burst_figures::{Latency, bucket};
use lazyrunner_core::run::burst_summary::{Load, Summary};
use lazyrunner_core::run::requests::Request;

use super::*;

/// The events (V): what the apps logged while they served one order, newest first, the failed one with its properties
/// and its exception.
pub fn events(demo: &mut Demo) {
    let start = today(9, 41, 2);
    demo.controller.logs.port = Some(EVENTS_PORT);
    for (app, ms, level, template, properties) in EVENTS {
        let at = (&start + jiff::SignedDuration::from_millis(ms)).timestamp().to_string();
        let mut event = json!({ "@t": at, "@mt": template, "@l": level });
        for (name, value) in properties {
            event[*name] = serde_json::from_str(value).unwrap_or_else(|_| json!(value));
        }
        if level == "Error" {
            event["@x"] = json!(EVENT_EXCEPTION);
        }
        for event in lazyrunner_core::run::log_events::parse(&event.to_string(), app, 1) {
            demo.controller.logs.events.add(event);
        }
    }
    demo.press(KeyCode::Char('V'));
    while events_shown(demo) < EVENTS.len() {
        demo.press(KeyCode::Char('a')); // from the focused app round to every one
    }
    for _ in 0..EVENTS_PICKED {
        demo.press(KeyCode::Char('j'));
    }
    demo.press(KeyCode::Enter);
}

/// How many events the screen lists, as its header says.
fn events_shown(demo: &mut Demo) -> usize {
    let text: String = demo.buffer(SIZE).content().iter().map(|cell| cell.symbol()).collect();
    let before = text.split(" shown").next().unwrap_or_default();
    before.rsplit(' ').next().and_then(|count| count.parse().ok()).expect("a count of events")
}

/// The request of `path` in H, picked, and the requests' view it's opened from.
fn picked(demo: &mut Demo, path: &str) -> Request {
    served(demo, today(9, 40, 0));
    demo.press(KeyCode::Char('H'));
    let newest_first = demo.controller.requests.items.iter().rev();
    let (at, request) = newest_first.enumerate().find(|(_, request)| request.path == path).expect("the request");
    let request = request.clone();
    for _ in 0..at {
        demo.press(KeyCode::Char('j'));
    }
    request
}

/// A request compared with main's (C): the same order asked of both worktrees, what differs in the answers.
pub fn compare(demo: &mut Demo) {
    use lazyrunner_core::run::compare::{Asked, Comparison, Reply};
    use lazyrunner_core::run::compare_path::Pattern;
    use lazyrunner_core::run::compare_rules::Rules;
    use lazyrunner_core::run::controller::compare::There;
    use lazyrunner_ui::screen::compare::{Answers, Stage, View};
    let request = picked(demo, "/api/orders/1042");
    let reply = |ms, body: serde_json::Value| Reply {
        status: 200,
        ms,
        headers: Vec::new(),
        body: body.to_string().into_bytes(),
        cut: false,
    };
    let here = json!({ "id": 1042, "currency": "EUR", "total": 118.8, "vat": 19.8, "version": 7, "voucher": "SPRING",
        "lines": [{ "id": 1, "sku": "MUG-01", "qty": 2, "price": 12.5 }, { "id": 2, "sku": "TEE-07", "qty": 3, "price": 24.6 }],
        "shipping": { "method": "standard", "days": 3 } });
    let there = json!({ "id": 1042, "currency": "EUR", "total": 118.79, "vat": 19.79, "version": 9,
        "lines": [{ "id": 1, "sku": "MUG-01", "qty": 2, "price": 12.5 }, { "id": 2, "sku": "TEE-07", "qty": 3, "price": 24.597 }],
        "shipping": { "method": "standard", "days": 5 } });
    let rules = Rules { ignore: vec![Pattern::parse("$.version").expect("a path")], ..Rules::default() };
    let answers = Answers::of(Comparison::of(reply(9.4, here), reply(31.2, there), &rules));
    let main = There {
        root: "/work/shop-main".into(),
        name: "shop-main".into(),
        port: MAIN_PORT,
        shared_database: Some("ShopLocal".into()),
    };
    let asked = Asked { method: request.method.clone(), ..Asked::default() };
    let back = demo.ui.overlay.take().map(Box::new);
    let app = "Orders".to_string();
    let stage = Stage::Done(Box::new(answers), demo.ui.now);
    let view = View { request, app, others: vec![main], there: 0, asked, stage, raw: false, index: 0, top: 0, back };
    demo.ui.overlay = Some(Overlay::Compare(Box::new(view)));
}

/// A burst of a request (b), over: how its answers' times spread, and that it's faster than the burst before.
///
/// It's really sent, to a server of this example's own; the figures are then the made-up ones.
pub fn burst(demo: &mut Demo) {
    use lazyrunner_ui::screen::burst::{Over, compared, poll};
    picked(demo, "/api/orders/1042");
    let logged = demo.controller.log.len();
    lazyrunner_core::testing::on_port(&mut demo.controller, "orders", answering());
    for key in [KeyCode::Char('b'), KeyCode::Enter] {
        demo.press(key);
    }
    while demo.ui.burst.running() {
        std::thread::sleep(Duration::from_millis(5));
        poll(&mut demo.ui, &mut demo.controller);
    }
    lazyrunner_core::testing::on_port(&mut demo.controller, "orders", ORDERS_PORT);
    demo.controller.log.truncate(logged);
    let at = demo.ui.now;
    let run = demo.ui.burst.run.as_mut().expect("the burst");
    let mut summary = run.over.take().expect("its end").summary;
    (summary.elapsed_ms, summary.rate) = (1_640.0, 121.9);
    summary.latency = Some(Latency { avg: 71.0, p50: 62.0, p95: 148.0, p99: 236.0, max: 291.0 });
    summary.load = Some(Load { cpu: 31.0, cpu_max: 58.0, memory: 236.0, memory_max: 251.0 });
    let slower = |by: f64, minutes: i64, load: Load| Summary {
        at: summary.at - minutes * 60_000,
        load: Some(load),
        rate: summary.rate / by,
        latency: summary.latency.map(|own| Latency {
            avg: own.avg * by,
            p50: own.p50 * by,
            p95: own.p95 * by,
            p99: own.p99 * by,
            max: own.max * by,
        }),
        ..summary.clone()
    };
    run.figures.elapsed = Duration::from_millis(1_640);
    (run.figures.rate, run.figures.latency) = (summary.rate, summary.latency);
    run.figures.histogram.iter_mut().for_each(|bar| bar.count = 0);
    for (ms, count) in BURST_SPREAD {
        run.figures.histogram[bucket(ms)].count += count;
    }
    let against = compared(&summary, Some(&slower(1.74, 48, BASELINE_LOAD)), Some(&slower(1.21, 6, LAST_LOAD)));
    run.over = Some(Over { summary, against, at, marked: false });
}

/// The port of a server that answers whatever it's asked with 200.
fn answering() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let answer = |stream: TcpStream| {
        let mut stream = BufReader::new(stream);
        let mut line = String::new();
        while stream.read_line(&mut line).is_ok_and(|read| read > 0) {
            if line == "\r\n" && stream.get_mut().write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").is_err()
            {
                return;
            }
            line.clear();
        }
    };
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || answer(stream));
        }
    });
    port
}

/// The last build over the code map (Alt+b): Orders' projects, how long each took and the path the build waited for.
pub fn build(demo: &mut Demo) {
    let mut run = orders_build(demo);
    run.finish(BUILD_SECONDS, true);
    demo.controller.build_runs.insert("orders".into(), run);
    demo.press_alt('b');
}

/// Orders' build, every project of it done, and the code map it's drawn over.
pub fn orders_build(demo: &mut Demo) -> BuildRun {
    use lazyrunner_core::run::build_map::{ProjectRun, Tool};
    use lazyrunner_core::run::code::{CodeMap, Kind as Part, Link};
    let [app, library, ..] = <[_; 14]>::try_from(code_parts()).expect("the shop's parts");
    let parts = BUILT.iter().map(|(name, ..)| {
        let of = if *name == BUILT[0].0 { &app } else { &library };
        let (id, path) = (format!("dotnet:services/{name}/{name}.csproj"), built_path(name));
        let kind = if *name == BUILT[0].0 { Part::App } else { Part::Library };
        lazyrunner_core::run::code::Part { id, name: (*name).into(), kind, path, files: 9 + name.len(), ..of.clone() }
    });
    let links = BUILT
        .iter()
        .enumerate()
        .flat_map(|(from, (_, uses, _))| uses.iter().map(move |&to| Link { from, to, lazy: false, implicit: false }));
    demo.controller.set_code_map(CodeMap { parts: parts.collect(), links: links.collect(), ..CodeMap::default() });
    let project = |&(name, references, done_at): &(&str, &[usize], f64)| ProjectRun {
        name: name.into(),
        path: built_path(name),
        references: references.to_vec(),
        done_at: Some(done_at),
        ..ProjectRun::default()
    };
    BuildRun::of("orders", "Orders", Tool::Dotnet, BUILT.iter().map(project).collect())
}

fn built_path(name: &str) -> PathBuf {
    PathBuf::from(format!("/work/shop/services/{name}/{name}.csproj"))
}

/// An agent at work: lazyrunner follows it to the failed request it reads, a chip in the panel for it and for a second
/// agent, and what they did in the log.
pub fn agent(demo: &mut Demo) {
    served(demo, today(9, 40, 0));
    let failed = demo.controller.requests.items.iter().find(|request| request.status == 500).map(|request| request.seq);
    let logged = demo.controller.log.len();
    demo.controller.config["followAgent"] = json!(true);
    let calls = [
        ("claude-code", "status", json!({})),
        ("claude-code", "requests", json!({ "errors_only": true })),
        ("codex", "tests", json!({})),
        ("claude-code", "request", json!({ "id": failed })),
    ];
    for (client, op, args) in calls {
        let request = json!({ "v": lazyrunner_ui::agent::PROTOCOL, "op": op, "args": args, "client": client });
        lazyrunner_ui::agent::handle(&mut demo.ui, &mut demo.controller, &request);
    }
    for entry in demo.controller.log.iter_mut().skip(logged) {
        entry.time = "09:41:52".into(); // not the real time
    }
}

// ---------------------------------------------------------------- a Python app

/// Pricing, a Python app of the profile's: what its folder's files say fills in the rest.
fn pricing(demo: &mut Demo) -> lazyrunner_core::profile::App {
    let folder = demo.temp.join("python");
    write(folder.join("services/pricing/tests/test_quotes.py"), "");
    let app = json!({ "key": "pricing", "name": "Pricing", "type": "python", "cwd": "services/pricing",
        "run": "uvicorn pricing.api:app --port {port}", "port": 8000 });
    let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "watch": ["."],
        "detect": { "anyFile": ["Shop.sln"] }, "apps": [app] });
    write(folder.join("shop.json"), &profile.to_string());
    let dirs = ProfileDirs { user: folder.join("none"), bundled: folder.join("none"), only: None };
    let app = import(&folder.join("shop.json"), &dirs).expect("Pricing's profile").apps.remove(0);
    let console = demo.index("console");
    // The column of Console's becomes Pricing's: its key too, for its suite and its migrations.
    demo.controller.apps[console] = app.clone();
    demo.controller.states[console].key = app.key.clone();
    app
}

/// The tests view (T) on a Python app's suite, pytest's: a failed test with its traceback, beside the .NET suites.
pub fn python_tests(demo: &mut Demo) {
    use lazyrunner_core::run::command_suite::CommandTests;
    let app = pricing(demo);
    let root = demo.temp.join("python");
    let tests = CommandTests::of(&root, &app).expect("pytest's");
    let mut suite = Suite::new(tests.key(), app.name.clone(), Runner::Command(Box::new(tests)));
    suite.app = Some(app.key);
    suite.set_tests(
        PYTESTS
            .map(|(name, outcome, ms, message, stack)| TestResult {
                name: name.into(),
                outcome,
                ms,
                message: message.into(),
                stack: stack.into(),
            })
            .to_vec(),
    );
    (suite.status, suite.last_run, suite.seconds) = (SuiteStatus::Failed, Some(today(9, 39, 14)), PYTEST_SECONDS);
    tests_view(demo, Some(suite));
    for _ in 0..PYTEST_PICKED {
        demo.press(KeyCode::Char('j'));
    }
}

/// The migrations view (M) on a Python app's Alembic: its revisions, one waiting, beside Orders' DbContexts.
pub fn python_migrations(demo: &mut Demo) {
    use lazyrunner_core::run::migration_tools::{Set, Tool, read};
    pricing(demo);
    migrations(demo);
    let history: String = ALEMBIC
        .iter()
        .map(|(id, parent, name)| {
            let file = format!("db/versions/{id}_{}.py", name.replace(' ', "_"));
            format!("Rev: {id}\nParent: {parent}\nPath: {file}\n\n    {name}\n\n    Revision ID: {id}\n\n")
        })
        .collect();
    let answers = ["alembic 1.14.0", &history, ALEMBIC_CURRENT].map(|text| text.lines().map(String::from).collect());
    let listed = read(Tool::Alembic, &answers).expect("Alembic's history");
    let database = "Pricing's database".to_string();
    let set =
        Set { tool: Tool::Alembic, command: vec!["alembic".into()], database: database.clone(), links: listed.links };
    let mut context = Context::of_tool("pricing", "alembic", "/work/shop/services/pricing".into(), set);
    (context.items, context.status) = (listed.items, MigrationStatus::Ok);
    (context.checked_at, context.db) = (Some(today(9, 41, 7)), database);
    let contexts = demo.controller.contexts.as_mut().expect("Orders' contexts");
    contexts.push(context);
    demo.ui.overlay = Some(Overlay::Migrations { index: 2, picking: None });
}

// ---------------------------------------------------------------- the scenes' data

const EVENTS_PORT: u16 = 47_290;
const MAIN_PORT: u16 = 47_211;
/// The failed charge, from the newest down.
const EVENTS_PICKED: usize = 3;
/// An event: its app, when (ms in), its level, its template and its properties, each value as JSON or as text.
type EventRow = (&'static str, i64, &'static str, &'static str, &'static [(&'static str, &'static str)]);
const EVENTS: [EventRow; 14] = [
    (
        "orders",
        0,
        "Information",
        "Listed {Count} orders in {Elapsed} ms",
        &[("Count", "25"), ("Elapsed", "11"), ("RequestId", "0HN7:21"), ("@tr", "a1")],
    ),
    (
        "billing",
        420,
        "Information",
        "Invoice {InvoiceId} sent to {Email}",
        &[("InvoiceId", "1041"), ("Email", "ada@example.com"), ("RequestId", "0HN8:07"), ("@tr", "a2")],
    ),
    (
        "orders",
        1_130,
        "Debug",
        "Cache hit for {CacheKey}",
        &[("CacheKey", "vouchers:SPRING"), ("RequestId", "0HN7:22"), ("@tr", "a3")],
    ),
    (
        "orders",
        2_040,
        "Information",
        "Placing order {OrderId} for {Customer}",
        &[
            ("OrderId", "1042"),
            ("Customer", "C-318"),
            ("RequestId", "0HN7:23"),
            ("@tr", "a4"),
            ("SourceContext", "Shop.Orders.Checkout"),
        ],
    ),
    (
        "orders",
        2_061,
        "Information",
        "Priced {Lines} lines, total {Total} {Currency}",
        &[
            ("OrderId", "1042"),
            ("Lines", "2"),
            ("Total", "118.8"),
            ("Currency", "EUR"),
            ("RequestId", "0HN7:23"),
            ("@tr", "a4"),
        ],
    ),
    (
        "billing",
        2_094,
        "Information",
        "Charging order {OrderId}: {Total} {Currency}",
        &[("OrderId", "1042"), ("Total", "118.8"), ("Currency", "EUR"), ("RequestId", "0HN8:08"), ("@tr", "a4")],
    ),
    (
        "billing",
        2_911,
        "Warning",
        "Payment provider answered after {Elapsed} ms",
        &[
            ("Elapsed", "812"),
            ("Provider", "example-pay"),
            ("OrderId", "1042"),
            ("RequestId", "0HN8:08"),
            ("@tr", "a4"),
        ],
    ),
    (
        "billing",
        2_930,
        "Information",
        "Retry {Attempt} of {Attempts}",
        &[("Attempt", "1"), ("Attempts", "3"), ("OrderId", "1042"), ("RequestId", "0HN8:08"), ("@tr", "a4")],
    ),
    (
        "billing",
        3_702,
        "Warning",
        "Payment provider answered after {Elapsed} ms",
        &[
            ("Elapsed", "768"),
            ("Provider", "example-pay"),
            ("OrderId", "1042"),
            ("RequestId", "0HN8:08"),
            ("@tr", "a4"),
        ],
    ),
    (
        "billing",
        3_718,
        "Information",
        "Released the hold on {Total} {Currency}",
        &[("Total", "118.8"), ("Currency", "EUR"), ("OrderId", "1042"), ("RequestId", "0HN8:08"), ("@tr", "a4")],
    ),
    (
        "billing",
        3_725,
        "Error",
        "Charge for order {OrderId} failed: {Reason}",
        &[
            ("OrderId", "1042"),
            ("Reason", "no currency on invoice"),
            ("InvoiceId", "1042"),
            ("Provider", "example-pay"),
            ("Attempts", "3"),
            ("RequestId", "0HN8:08"),
            ("RequestPath", "/api/invoices"),
            ("@tr", "a4"),
            ("SourceContext", "Shop.Billing.Invoices"),
        ],
    ),
    (
        "orders",
        3_741,
        "Warning",
        "Order {OrderId} is waiting for its payment",
        &[("OrderId", "1042"), ("RequestId", "0HN7:23"), ("@tr", "a4")],
    ),
    (
        "orders",
        4_600,
        "Information",
        "Listed {Count} orders in {Elapsed} ms",
        &[("Count", "25"), ("Elapsed", "9"), ("RequestId", "0HN7:24"), ("@tr", "a5")],
    ),
    (
        "billing",
        5_210,
        "Information",
        "Invoice {InvoiceId} sent to {Email}",
        &[("InvoiceId", "1043"), ("Email", "lin@example.com"), ("RequestId", "0HN8:09"), ("@tr", "a6")],
    ),
];
const EVENT_EXCEPTION: &str = "System.InvalidOperationException: Invoice 1042 has no currency.\n   \
    at Shop.Billing.Invoices.InvoiceTotals.Sum(Invoice invoice) in /work/shop/services/Billing.Core/Invoices/InvoiceTotals.cs:line 31\n   \
    at Shop.Billing.Payments.Charge(Order order) in /work/shop/services/Billing.Core/Payments/Payments.cs:line 58\n   \
    at Shop.Billing.Api.InvoicesController.Create(CreateInvoice invoice) in /work/shop/services/Billing.Api/InvoicesController.cs:line 27";

const BASELINE_LOAD: Load = Load { cpu: 46.0, cpu_max: 71.0, memory: 262.0, memory_max: 288.0 };
const LAST_LOAD: Load = Load { cpu: 38.0, cpu_max: 64.0, memory: 241.0, memory_max: 259.0 };
/// How many of the burst's 200 answers took about how long (ms).
const BURST_SPREAD: [(f64, usize); 9] =
    [(12.0, 4), (18.0, 9), (25.0, 21), (40.0, 45), (62.0, 55), (90.0, 40), (140.0, 17), (180.0, 5), (260.0, 4)];

/// A project of Orders' build: its name, what it references (by place) and when it was done (seconds).
pub const BUILT: [(&str, &[usize], f64); 7] = [
    ("Orders.Api", &[1, 2, 3], 9.4),
    ("Orders.Data", &[4], 7.9),
    ("Orders.Checkout", &[4, 5], 6.2),
    ("Billing.Client", &[5], 3.4),
    ("Orders.Core", &[6], 4.8),
    ("Shared.Contracts", &[6], 2.9),
    ("Shared.Kernel", &[], 2.1),
];
const BUILD_SECONDS: f64 = 9.6;

/// Pricing's tests: a test's name, how it went, how long it took, and what it said when it failed.
type PytestRow = (&'static str, Outcome, f64, &'static str, &'static str);
const PYTEST_SECONDS: f64 = 1.7;
/// The rows down to the failed test.
const PYTEST_PICKED: usize = 4;
const PYTESTS: [PytestRow; 5] = [
    ("tests/test_quotes.py::test_quotes_a_basket", Outcome::Passed, 14.0, "", ""),
    (
        "tests/test_quotes.py::test_rounds_vat[EUR]",
        Outcome::Failed,
        9.0,
        "AssertionError: assert Decimal('19.79') == Decimal('19.80')",
        "File \"/work/shop/services/pricing/tests/test_quotes.py\", line 27, in test_rounds_vat\n  File \"/work/shop/services/pricing/pricing/vat.py\", line 14, in rounded",
    ),
    ("tests/test_quotes.py::test_rounds_vat[SEK]", Outcome::Passed, 3.0, "", ""),
    ("tests/test_rules.py::test_applies_the_voucher", Outcome::Passed, 6.0, "", ""),
    ("tests/test_rules.py::test_refuses_an_expired_voucher", Outcome::Skipped, 0.0, "", ""),
];

/// Alembic's revisions, the newest first as its history has them: the id, what it comes after and its name.
const ALEMBIC: [(&str, &str, &str); 5] = [
    ("c41d09be77a2 (head)", "7e2f5a18c0d3", "add currency to rules"),
    ("7e2f5a18c0d3", "5b1e8c0d7f22", "add voucher limits"),
    ("5b1e8c0d7f22", "2c9a4417e6b8", "add quotes"),
    ("2c9a4417e6b8", "1a2b3c4d5e6f", "add price rules"),
    ("1a2b3c4d5e6f", "<base>", "init"),
];
const ALEMBIC_CURRENT: &str = "7e2f5a18c0d3";
