//! The scan of command apps with stand-ins for the tools: programs in the app's own folder that print what the real
//! ones do (the formats' own tests say where that's from).

use serde_json::{Value, json};

use super::super::audit::{self, Reach};
use super::*;
use crate::profile::{ProfileDirs, import};
use crate::testing::{Reply, TempDir, stand_in, write};

const VENV: &str = if cfg!(windows) { "app/.venv/Scripts" } else { "app/.venv/bin" };
const PIP_LIST: &str = r#"[{"name": "Flask", "version": "0.5", "latest_version": "3.0.0", "latest_filetype": "wheel"},
                           {"name": "click", "version": "8.0.0", "latest_version": "8.1.7", "latest_filetype": "wheel"}]"#;

fn pip_audit_report(vulns: Value) -> String {
    json!({ "dependencies": [{ "name": "flask", "version": "0.5", "vulns": vulns }], "fixes": [] }).to_string()
}

fn a_vuln() -> Value {
    json!([{ "id": "PYSEC-2019-179", "fix_versions": ["1.0"], "aliases": [], "description": "Memory." }])
}

/// An app of `language` in `app`, with `more` fields.
fn app(temp: &TempDir, language: &str, more: Value) -> App {
    let mut app = json!({ "key": "app", "name": "App", "type": language, "cwd": "app", "run": "serve" });
    for (name, value) in more.as_object().unwrap() {
        app[name] = value.clone();
    }
    let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "watch": ["."], "apps": [app],
                          "detect": { "anyFile": ["app"] } });
    let file = temp.join("shop.json");
    write(&file, &profile.to_string());
    std::fs::create_dir_all(temp.join("app")).unwrap();
    let dirs = ProfileDirs { user: temp.join("profiles"), bundled: temp.join("bundled"), only: None };
    import(&file, &dirs).unwrap().apps.remove(0)
}

fn answers<'a>(first: &'a str, out: &'a str, code: i32) -> Reply<'a> {
    Reply { first, out, said: "", code }
}

fn python(temp: &TempDir) -> App {
    app(temp, "python", json!({}))
}

fn names(found: &Found) -> Vec<&str> {
    found.packages.iter().map(|package| package.name.as_str()).collect()
}

fn ran(temp: &TempDir, file: &str) -> String {
    let said = std::fs::read_to_string(temp.join(file)).unwrap_or_default();
    said.replace('"', "").lines().map(str::trim).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_python_app_is_audited_in_its_own_environment_and_finding_something_isnt_failing() {
    let temp = TempDir::new("audit-python");
    let venv = temp.join(VENV);
    stand_in(&venv, "pip-audit", &[answers("-f", &pip_audit_report(a_vuln()), 1)]);
    stand_in(&venv, PYTHON, &[answers("-m", PIP_LIST, 0)]);
    let app = python(&temp);
    let found = scan(temp.path(), &app).unwrap();
    assert_eq!(names(&found), ["flask", "click"], "the two lists merge by name, however it's written");
    assert_eq!((found.error.as_ref(), found.gaps.len()), (None, 0));
    let flask = &found.packages[0];
    assert_eq!((flask.severity, flask.latest.as_deref()), (Some(Severity::Unknown), Some("3.0.0")));
    let fix = "python -m pip install -U flask==1.0";
    assert_eq!(audit::command(&app, flask).as_deref(), Some(fix), "the version that fixes it, not the newest");
    let env = std::fs::read_to_string(venv.join("pip-audit-f.env")).unwrap();
    let python = env.lines().find_map(|line| line.strip_prefix("PIPAPI_PYTHON_LOCATION=")).unwrap_or_default();
    assert!(python.contains(".venv"), "pip-audit looks at the app's Python: {python}");
}

#[test]
fn a_tool_that_isnt_there_is_said_with_how_to_get_it_and_whats_outdated_still_counts() {
    let temp = TempDir::new("audit-missing");
    stand_in(&temp.join(VENV), PYTHON, &[answers("-m", PIP_LIST, 0)]);
    let audit = |outdated: Value| {
        json!({ "audit": {
            "vulnerable": { "run": "no-such-audit -f json", "format": "pip-audit", "get": "pip install no-such-audit" },
            "outdated": outdated } })
    };
    let app = app(&temp, "python", audit(json!({ "run": "python -m pip list", "format": "pip-list" })));
    let missing = "no-such-audit isn't installed - to get it: pip install no-such-audit";
    assert_eq!(missing_tool(temp.path(), &app).as_deref(), Some(missing));
    let found = scan(temp.path(), &app).unwrap();
    assert_eq!(found.error, Some(Failure::missing(missing)));
    assert_eq!(names(&found), ["Flask", "click"]);
    let neither = super::tests::app(&temp, "python", audit(json!({ "run": "no-such-list", "format": "pip-list" })));
    assert_eq!(scan(temp.path(), &neither), Err(Failure::missing(missing)), "nothing was looked at");
}

#[test]
fn a_cargo_subcommand_that_isnt_there_is_missing_though_cargo_is() {
    let temp = TempDir::new("audit-cargo-missing");
    stand_in(&temp.join("app/bin"), "cargo", &[]);
    let vulnerable = json!({ "run": "cargo no-such --json", "format": "cargo-audit", "tool": "cargo-no-such",
                             "get": "cargo install cargo-no-such" });
    let app = app(&temp, "rust", json!({ "path": ["bin"], "audit": { "vulnerable": vulnerable } }));
    let missing = "cargo-no-such isn't installed - to get it: cargo install cargo-no-such";
    assert_eq!(scan(temp.path(), &app), Err(Failure::missing(missing)));
}

#[test]
fn a_tool_that_fails_or_prints_something_else_is_no_app_without_vulnerabilities() {
    let temp = TempDir::new("audit-fails");
    let venv = temp.join(VENV);
    let app = python(&temp);
    let failure = |out: &str, said: &str, code: i32| {
        stand_in(&venv, "pip-audit", &[Reply { first: "-f", out, said, code }]);
        stand_in(&venv, PYTHON, &[answers("-m", PIP_LIST, 0)]);
        let found = scan(temp.path(), &app).unwrap();
        assert!(found.packages.iter().all(|package| package.severity.is_none()));
        let error = found.error.expect("it's said");
        assert!(!error.missing, "it may work the next time");
        error.why
    };
    let offline = "ERROR:pip_audit._cli:Could not connect to PyPI's vulnerability feed";
    assert_eq!(failure("", offline, 1), format!("pip-audit -f failed: {offline}"));
    assert_eq!(failure("", "", 1), "pip-audit's output couldn't be read: it printed nothing");
    assert_eq!(failure("", "", 0), "pip-audit's output couldn't be read: it printed nothing");
    assert_eq!(
        failure("No known vulnerabilities found", "", 0).split(" (").next(),
        Some("pip-audit's output couldn't be read: it isn't JSON")
    );
    assert_eq!(failure("", "", 3), "pip-audit -f failed: it exited with 3 and said nothing");
}

#[test]
fn a_python_app_that_isnt_installed_yet_isnt_scanned_with_another_python() {
    let temp = TempDir::new("audit-no-venv");
    let said = json!({ "run": "python -m pip list", "format": "pip-list" });
    let app = app(&temp, "python", json!({ "audit": { "outdated": said } }));
    let failure = scan(temp.path(), &app).unwrap_err();
    // Without any Python on PATH that's what is missing first.
    if tools::find_on_path(PYTHON).is_some() {
        assert_eq!(failure.why, "its .venv isn't there yet - install the app first (i)");
    }
    assert!(failure.missing);
}

fn go_messages(reached: &str) -> String {
    let found = json!({ "module": "golang.org/x/text", "version": "v0.3.0", "package": "golang.org/x/text/language",
                        "function": "Parse" });
    let traces = match reached {
        "called" => json!([found, { "module": "example.com/shop", "function": "main" }]),
        _ => json!([{ "module": "golang.org/x/text", "version": "v0.3.0" }]),
    };
    let config = json!({ "config": { "protocol_version": "v1.0.0", "scan_level": "symbol" } });
    let finding = json!({ "finding": { "osv": "GO-2021-0113", "fixed_version": "v0.3.7", "trace": traces } });
    format!("{config}\n{finding}\n")
}

const GO_LIST: &str = r#"{"Path":"example.com/shop","Main":true}
{"Path":"golang.org/x/text","Version":"v0.3.0","Update":{"Path":"golang.org/x/text","Version":"v0.21.0"},"Indirect":true}
{"Path":"golang.org/x/net","Version":"v0.1.0","Update":{"Path":"golang.org/x/net","Version":"v0.30.0"},"Indirect":true}
{"Path":"golang.org/x/sync","Version":"v0.1.0","Update":{"Path":"golang.org/x/sync","Version":"v0.10.0"}}"#;

fn go(temp: &TempDir) -> App {
    app(temp, "go", json!({ "path": ["bin"] }))
}

#[test]
fn a_go_apps_findings_say_whats_called_and_its_fixes_run_one_after_another_and_tidy_once() {
    let temp = TempDir::new("audit-go");
    let bin = temp.join("app/bin");
    stand_in(&bin, "govulncheck", &[answers("-json", &go_messages("called"), 0)]);
    stand_in(&bin, "go", &[answers("list", GO_LIST, 0)]);
    let app = go(&temp);
    let found = scan(temp.path(), &app).unwrap();
    assert_eq!(names(&found), ["golang.org/x/text", "golang.org/x/sync"], "an indirect one only when it's vulnerable");
    let text = &found.packages[0];
    assert_eq!((text.told.reach, text.direct, text.told.unplaced), (Some(Reach::Called), false, false));
    assert_eq!(text.latest.as_deref(), Some("v0.21.0"));
    audit::install(temp.path(), &app, &found.packages).unwrap();
    assert_eq!(ran(&temp, "app/bin/goget.ran"), "get golang.org/x/text@v0.3.7\nget golang.org/x/sync@v0.10.0");
    assert_eq!(ran(&temp, "app/bin/gomod.ran"), "mod tidy");
}

#[test]
fn govulncheck_that_broke_off_after_some_findings_failed() {
    let temp = TempDir::new("audit-go-broke");
    let bin = temp.join("app/bin");
    let said = "govulncheck: loading packages:\nThere are errors with the provided package patterns:\n\n-: no required \
                module provides package golang.org/vuln";
    let broke = Reply { first: "-json", out: &go_messages("required"), said, code: 1 };
    stand_in(&bin, "govulncheck", &[broke]);
    stand_in(&bin, "go", &[Reply { first: "list", out: "", said: "go: no such host", code: 1 }]);
    let why = scan(temp.path(), &go(&temp)).unwrap_err().why;
    let expected = "govulncheck -json failed: There are errors with the provided package patterns: -: no required \
                    module provides package golang.org/vuln";
    assert_eq!(why, expected);
}

#[test]
fn a_fix_that_didnt_work_isnt_rounded_off() {
    let temp = TempDir::new("audit-go-fix-fails");
    let bin = temp.join("app/bin");
    stand_in(&bin, "govulncheck", &[answers("-json", &go_messages("called"), 0)]);
    let refuses = Reply { first: "get", out: "", said: "go: error: no matching versions", code: 1 };
    stand_in(&bin, "go", &[answers("list", GO_LIST, 0), refuses]);
    let app = go(&temp);
    let found = scan(temp.path(), &app).unwrap();
    let error = audit::install(temp.path(), &app, &found.packages[..1]).unwrap_err().to_string();
    assert!(error.contains("no matching versions"), "{error}");
    assert_eq!(ran(&temp, "app/bin/gomod.ran"), "");
}

#[test]
fn a_rust_app_is_audited_by_its_lock_file_or_says_it_has_none() {
    let temp = TempDir::new("audit-rust");
    let bin = temp.join("app/bin");
    let found = json!({ "advisory": { "id": "RUSTSEC-2020-0071", "title": "Potential segfault in the time crate",
                                      "cvss": "CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:H" },
                        "versions": { "patched": [">=0.2.23"] }, "package": { "name": "time", "version": "0.1.42" } });
    let report = json!({ "vulnerabilities": { "found": true, "count": 1, "list": [found] }, "warnings": {} });
    let outdated = Reply { first: "outdated", out: "", said: "error: failed to load source", code: 101 };
    stand_in(&bin, "cargo", &[answers("audit", &report.to_string(), 1), outdated]);
    stand_in(&bin, "cargo-audit", &[]);
    stand_in(&bin, "cargo-outdated", &[]);
    let app = app(&temp, "rust", json!({ "path": ["bin"] }));
    let why = scan(temp.path(), &app).unwrap_err().why;
    assert_eq!(why, "cargo-audit needs a Cargo.lock (cargo generate-lockfile makes it)");
    write(temp.join("Cargo.lock"), "");
    let found = scan(temp.path(), &app).unwrap();
    assert!(ran(&temp, "app/bin/cargoaudit.ran").contains("audit --json --file"), "the workspace's, above it");
    assert_eq!(found.packages[0].severity, Some(Severity::High), "7.5, as its vector says");
    assert_eq!(found.gaps, ["outdated packages aren't listed: cargo outdated failed: error: failed to load source"]);
    assert_eq!(
        audit::command(&app, &found.packages[0]).as_deref(),
        Some("cargo update -p time@0.1.42 --precise 0.2.23")
    );
}

#[test]
fn an_audit_with_one_half_says_the_other_wasnt_looked_at() {
    let temp = TempDir::new("audit-half");
    let half = json!({ "vulnerable": { "run": "govulncheck -json ./...", "format": "govulncheck" } });
    let app = app(&temp, "go", json!({ "path": ["bin"], "audit": half }));
    let clean = json!({ "config": { "protocol_version": "v1.0.0", "scan_level": "symbol" } }).to_string();
    stand_in(&temp.join("app/bin"), "govulncheck", &[answers("-json", &clean, 0)]);
    let found = scan(temp.path(), &app).unwrap();
    assert_eq!((found.packages.len(), found.error), (0, None));
    assert_eq!(found.gaps, ["its audit doesn't list outdated packages"]);
}

#[test]
fn what_went_wrong_is_the_line_that_says_so() {
    let traceback =
        "Traceback (most recent call last):\n  File \"x.py\", line 1\n    raise Error(x)\nrequests.Oops: no";
    assert_eq!(reason(traceback, Some(1)), "requests.Oops: no");
    assert_eq!(reason("warning: x\n\u{1b}[31merror\u{1b}[0m: no network\nhint", Some(1)), "error: no network");
    assert_eq!(reason("python: No module named pip\n", Some(1)), "python: No module named pip");
    assert_eq!(reason("", None), "it was stopped");
}
