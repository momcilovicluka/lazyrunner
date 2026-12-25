//! A for apps in other languages (#93): findings of unknown severity, what a Go app calls, a tool that's missing or
//! failed, and the apps that have no audit - in the view, the header's chip and an agent's answer.

use lazyrunner_core::profile::{AppKind, Audit, AuditTool, Command, Ready};
use lazyrunner_core::run::Event;
use lazyrunner_core::run::audit::{Advisory, Failure, Fix, Found, Package, Reach, Severity, Told};
use lazyrunner_core::run::audit_formats::Format;
use serde_json::json;

use super::{Screen, agent, screen};

const WIDE: (u16, u16) = (190, 40);
const MISSING: &str = "govulncheck isn't installed - to get it: go install golang.org/x/vuln/cmd/govulncheck@latest";

fn service(audit: Option<Audit>) -> AppKind {
    AppKind::Command(Box::new(Command {
        run: vec!["serve".into()],
        cwd: String::new(),
        port: None,
        build: Vec::new(),
        install: Vec::new(),
        ready: Ready::Started,
        watch: Vec::new(),
        errors: Vec::new(),
        warnings: Vec::new(),
        frames: None,
        requests: Vec::new(),
        calls: Default::default(),
        database: Default::default(),
        tests: None,
        audit,
        preset: None,
        path: Vec::new(),
        tools: Vec::new(),
        compose: None,
        migrations: None,
        setup: Vec::new(),
        install_from: Vec::new(),
    }))
}

fn go_audit() -> Audit {
    let words = |line: &str| line.split(' ').map(String::from).collect::<Vec<_>>();
    let tool = |run: &str, format: Format| Some(AuditTool { run: words(run), format, program: None, get: None });
    Audit {
        vulnerable: tool("govulncheck -json ./...", Format::Govulncheck),
        outdated: tool("go list -m -u -json all", Format::GoList),
        fix: vec![words("go get {package}@{version}"), words("go mod tidy")],
        change: None,
    }
}

/// The sample with its first app a Go service, and its second a script without an audit.
fn languages(label: &str) -> Screen {
    let mut screen = screen(label, json!({}));
    screen.controller.apps[0].kind = service(Some(go_audit()));
    screen.controller.apps[1].kind = service(None);
    screen
}

fn found(name: &str, reach: Reach, calls: &[&str]) -> Package {
    let id = format!("GO-2021-{}", name.len());
    let advisory = Advisory {
        url: format!("https://pkg.go.dev/vuln/{id}"),
        id,
        title: "A crafted path can use up the CPU.".into(),
        severity: Severity::Unknown,
        range: String::new(),
    };
    Package {
        name: name.into(),
        current: "v1.6.5".into(),
        severity: Some(Severity::Unknown),
        advisories: vec![advisory],
        fix: Some(Fix { package: name.into(), version: "v1.9.3".into(), major: false }),
        told: Told {
            reach: Some(reach),
            calls: calls.iter().map(|call| call.to_string()).collect(),
            ..Told::default()
        },
        ..Package::default()
    }
}

fn land(screen: &mut Screen, result: Result<Found, Failure>) {
    let key = screen.controller.apps[0].key.clone();
    screen.controller.handle(Event::Audit { key, result });
}

#[tokio::test]
async fn a_go_apps_findings_say_whats_called_and_their_severity_is_unknown() {
    let mut screen = languages("audit-go");
    screen.frame();
    let called = found("example.com/json", Reach::Called, &["json.Get from main.go:14"]);
    land(&mut screen, Ok(vec![called, found("example.com/text", Reach::Required, &[])].into()));
    let frame = screen.frame();
    assert!(frame.contains("2 new findings · 2 of unknown severity"), "the chip: {frame}");
    screen.press("A");
    screen.press("l");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("2 unknown severity") && frame.contains("▕UNKNOWN▏"), "{frame}");
    assert!(frame.contains("called") && frame.contains("not called"), "{frame}");
    assert!(frame.contains("· json.Get from main.go:14"), "where from: {frame}");
    assert!(frame.contains("no severity - see the advisory"), "{frame}");
    screen.press("i");
    let asked = screen.render(WIDE.0, WIDE.1);
    assert!(asked.contains("y installs · n doesn't - go get example.com/json@v1.9.3 && go mod tidy"), "{asked}");
    assert!(screen.controller.audit_installing().is_none(), "nothing runs before a yes");
    screen.press("n");
}

#[tokio::test]
async fn a_java_apps_fix_is_what_to_change_by_hand() {
    let mut screen = languages("audit-java");
    let words = |line: &str| line.split(' ').map(String::from).collect::<Vec<_>>();
    let tool = |run: &str, format: Format| Some(AuditTool { run: words(run), format, program: None, get: None });
    screen.controller.apps[0].kind = service(Some(Audit {
        vulnerable: tool("osv-scanner scan source --lockfile {packages}", Format::OsvScanner),
        outdated: tool("gradle -q lazyrunnerPackages", Format::Gradle),
        fix: Vec::new(),
        change: Some("set {package} to {version} in the build file".into()),
    }));
    let bad = Package { told: Told::default(), ..found("org.shop:cart", Reach::Called, &[]) };
    let fix = Some(Fix { package: "org.shop:old".into(), version: "v2.0.0".into(), major: true });
    let old = Package { name: "org.shop:old".into(), current: "v1.0.0".into(), direct: true, ..Package::default() };
    let old = Package { latest: Some("v2.0.0".into()), fix, ..old };
    land(&mut screen, Ok(vec![bad, old].into()));
    screen.press("A");
    screen.press("l");
    let frame = screen.render(WIDE.0, WIDE.1);
    let shown = |frame: &str| frame.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(shown(&frame).contains("FIX") && shown(&frame).contains("no command installs it"), "{frame}");
    screen.press("i");
    let said = screen.controller.log.back().unwrap().text.clone();
    assert_eq!(said, "org.shop:cart: no command installs it: set org.shop:cart to v1.9.3 in the build file");
    assert!(!screen.render(WIDE.0, WIDE.1).contains("y installs"), "nothing to say yes to");
    screen.press("j");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("TO UPDATE IT"), "an outdated one's too: {frame}");
    let answer = agent(&mut screen, "audit", json!({}), None)["result"].clone();
    let packages = &answer["apps"][0]["packages"];
    assert_eq!(packages[1]["byHand"], "set org.shop:old to v2.0.0 in the build file", "{answer}");
    assert!(packages[1]["fix"].is_null());
}

#[tokio::test]
async fn an_app_without_an_audit_is_left_out_and_named() {
    let mut screen = languages("audit-left-out");
    let left = screen.controller.apps[1].name.clone();
    screen.press("A");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains(&format!("not here: {left}")), "{frame}");
    assert!(frame.contains("govulncheck -json ./... / go list -m -u -json all"), "what would scan it: {frame}");
    for app in &mut screen.controller.apps {
        app.kind = service(None);
    }
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("No app here can be audited"), "{frame}");
}

#[tokio::test]
async fn a_missing_tool_says_how_to_get_it_and_the_view_never_says_nothing_is_vulnerable() {
    let mut screen = languages("audit-missing-tool");
    let old = Package { latest: Some("v2.0.0".into()), direct: true, severity: None, ..Package::default() };
    let old = Package { name: "example.com/old".into(), current: "v1.0.0".into(), ..old };
    let half = Found { packages: vec![old], error: Some(Failure::missing(MISSING)), gaps: Vec::new() };
    land(&mut screen, Ok(half));
    screen.press("A");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("✗ couldn't scan: govulncheck isn't installed"), "{frame}");
    assert!(frame.contains("cmd/govulncheck@latest"), "how to get it, whole: {frame}");
    assert!(frame.contains("example.com/old") && frame.contains("outdated only"), "what could be listed: {frame}");
    assert!(!frame.contains("nothing vulnerable ") || frame.contains("not everything was looked at"), "{frame}");
    assert!(!frame.contains("✓ nothing vulnerable"), "{frame}");
    screen.press("v");
    let only = screen.render(WIDE.0, WIDE.1);
    assert!(!only.contains("✓ nothing vulnerable"), "with only the vulnerable shown: {only}");
}

#[tokio::test]
async fn what_a_scan_didnt_look_at_is_said_and_isnt_up_to_date() {
    let mut screen = languages("audit-gap");
    let gaps = vec!["its audit doesn't list outdated packages".to_string()];
    land(&mut screen, Ok(Found { gaps, ..Found::default() }));
    screen.press("A");
    let frame = screen.render(WIDE.0, WIDE.1);
    assert!(frame.contains("! its audit doesn't list outdated packages"), "{frame}");
    assert!(frame.contains("not all checked") && !frame.contains("up to date"), "{frame}");
}

#[tokio::test]
async fn an_agent_reads_whats_called_what_failed_and_which_apps_have_no_audit() {
    let mut screen = languages("audit-agent");
    let packages = vec![found("example.com/json", Reach::Called, &["json.Get from main.go:14"])];
    land(&mut screen, Ok(packages.into()));
    let left = screen.controller.apps[1].key.clone();
    let answer = agent(&mut screen, "audit", json!({}), None)["result"].clone();
    assert_eq!(answer["withoutAudit"], json!([left]));
    let app = &answer["apps"][0];
    assert_eq!(app["summary"], "1 of unknown severity");
    let package = &app["packages"][0];
    assert_eq!((&package["severity"], &package["called"]), (&json!("unknown"), &json!(true)));
    assert_eq!(package["calls"], json!(["json.Get from main.go:14"]));
    assert_eq!(package["fix"], "go get example.com/json@v1.9.3 && go mod tidy");
    land(&mut screen, Err(Failure::missing(MISSING)));
    let app = agent(&mut screen, "audit", json!({}), None)["result"]["apps"][0].clone();
    assert_eq!(app["error"], MISSING);
    assert_eq!(app["summary"], "couldn't be scanned · known: 1 of unknown severity");
}
