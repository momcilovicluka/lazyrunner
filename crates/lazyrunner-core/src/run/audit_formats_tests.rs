//! The tools' output as their own sources and tests have it, shortened: pip-audit's `_format/json.py`, uv's audit
//! snapshots, govulncheck's `source_call_json.ct`, RustSec's `report.rs`, pip's `format_for_json`, Go's
//! `modinfo.ModulePublic` and cargo-outdated's `CrateMetadata`.

use serde_json::json;

use super::*;

fn read(format: Format, out: &str) -> Listed {
    format.read(out, "").unwrap()
}

fn problem(format: Format, out: &str) -> String {
    format.read(out, "").expect_err("it can't be read").to_string()
}

fn fix(package: &Package) -> Option<(&str, bool)> {
    package.fix.as_ref().map(|fix| (fix.version.as_str(), fix.major))
}

#[test]
fn pip_audits_findings_have_no_severity_and_the_version_that_fixes_them_all() {
    let vuln = |id: &str, fixed: &[&str], description: &str| json!({ "id": id, "fix_versions": fixed, "aliases": ["CVE-2024-0001"], "description": description });
    let report = json!({ "dependencies": [
        { "name": "flask", "version": "0.5", "vulns": [
            vuln("PYSEC-2019-179", &["1.0"], "### Impact\n\nUnexpected memory\u{7} usage.\nMore."),
            vuln("PYSEC-2018-66", &["0.12.3"], "Denial of service."),
        ] },
        { "name": "stuck", "version": "1.0", "vulns": [vuln("GHSA-aaaa-bbbb-cccc", &[], "")] },
        { "name": "clean", "version": "2.0", "vulns": [] },
        { "name": "shop", "skip_reason": "Dependency not found on PyPI and could not be audited: shop (0.1.0)" },
    ], "fixes": [] });
    let Listed { packages, gaps, .. } = read(Format::PipAudit, &report.to_string());
    let names: Vec<&str> = packages.iter().map(|package| package.name.as_str()).collect();
    assert_eq!(names, ["flask", "stuck"]);
    assert_eq!((packages[0].severity, fix(&packages[0])), (Some(Severity::Unknown), Some(("1.0", true))));
    assert_eq!(packages[0].advisories[0].title, "Unexpected memory  usage.", "its first line, not its heading");
    assert_eq!(packages[0].advisories[0].url, "https://osv.dev/vulnerability/PYSEC-2019-179");
    assert_eq!(fix(&packages[1]), None, "no fixed version is known");
    assert!(packages[0].told.unplaced, "it doesn't say whether the app asks for it");
    assert_eq!(gaps, ["not on PyPI, so not looked up: shop"]);
}

#[test]
fn uv_audits_findings_merge_by_package_and_an_archived_project_is_info() {
    let found = |id: &str, fixed: &[&str]| {
        json!({ "dependency": { "name": "iniconfig", "version": "2.0.0" }, "id": id, "display_id": id, "aliases": [],
                "summary": "A test vulnerability in iniconfig", "description": null,
                "link": "https://example.com/advisory", "fix_versions": fixed, "published": null, "modified": null })
    };
    let report = json!({
        "schema": { "version": "preview" },
        "summary": { "audited_packages": 2, "vulnerabilities": 2, "adverse_statuses": 2 },
        "vulnerabilities": [found("PYSEC-2023-0001", &["2.1.0"]), found("PYSEC-2023-0002", &[])],
        "adverse_statuses": [{ "name": "iniconfig", "status": "archived", "reason": null },
                             { "name": "old", "status": "deprecated", "reason": "use new" }],
    });
    let packages = read(Format::UvAudit, &report.to_string()).packages;
    assert_eq!((packages[0].advisories.len(), fix(&packages[0])), (2, Some(("2.1.0", false))));
    let note = packages[0].told.note.as_deref().unwrap();
    assert_eq!(note, "no fixed version is known yet for PYSEC-2023-0002; PyPI marks it archived");
    assert_eq!(packages[0].advisories[0].title, "A test vulnerability in iniconfig");
    assert_eq!((packages[1].severity, fix(&packages[1])), (Some(Severity::Info), None));
    assert_eq!(packages[1].told.note.as_deref(), Some("PyPI marks it deprecated: use new"));
}

/// govulncheck's stream: a module whose function the app calls, one it only imports, one only required, and Go's own.
fn go_stream(scan_level: &str) -> String {
    let osv = |id: &str, details: &str| json!({ "osv": { "schema_version": "1.3.1", "id": id, "details": details } });
    let finding = |id: &str, fixed: &str, trace: Value| json!({ "finding": { "osv": id, "fixed_version": fixed, "trace": trace } });
    let gjson = json!({ "module": "github.com/tidwall/gjson", "version": "v1.6.5" });
    let called = json!([
        { "module": "github.com/tidwall/gjson", "version": "v1.6.5", "package": "github.com/tidwall/gjson",
          "function": "Get", "receiver": "Result", "position": { "filename": "gjson.go", "line": 296, "column": 17 } },
        { "module": "example.com/shop", "package": "example.com/shop", "function": "main",
          "position": { "filename": "main.go", "offset": 204, "line": 14, "column": 20 } },
    ]);
    let text = json!({ "module": "golang.org/x/text", "version": "v0.3.0", "package": "golang.org/x/text/language" });
    [
        json!({ "config": { "protocol_version": "v1.0.0", "scanner_name": "govulncheck", "scan_level": scan_level } }),
        json!({ "progress": { "message": "Fetching vulnerabilities from the database..." } }),
        osv("GO-2021-0113", "An incorrectly formatted language tag can cause Parse to panic."),
        osv("GO-2020-0001", "One that doesn't apply."),
        finding("GO-2021-0113", "v0.3.7", json!([{ "module": "golang.org/x/text", "version": "v0.3.0" }])),
        finding("GO-2021-0113", "v0.3.7", json!([text])),
        finding("GO-2021-0054", "v1.6.6", json!([gjson])),
        finding("GO-2021-0265", "v1.9.3", json!([gjson])),
        finding("GO-2021-0265", "v1.9.3", called),
        osv("GO-2021-0265", "A maliciously crafted path can cause Get to consume excessive CPU."),
        finding("GO-2022-0969", "v1.18.6", json!([{ "module": "stdlib", "version": "v1.18.0" }])),
        finding("GO-2022-0001", "", json!([{ "module": "example.com/dep", "version": "v0.1.0" }])),
    ]
    .iter()
    .map(|message| serde_json::to_string_pretty(message).unwrap() + "\n")
    .collect()
}

#[test]
fn govulnchecks_findings_say_what_the_code_calls_and_that_ranks_first() {
    let packages = super::super::audit::sorted(read(Format::Govulncheck, &go_stream("symbol")).packages);
    let ranked: Vec<(&str, Option<Reach>)> =
        packages.iter().map(|package| (package.name.as_str(), package.told.reach)).collect();
    assert_eq!(ranked[0], ("github.com/tidwall/gjson", Some(Reach::Called)));
    assert_eq!(ranked[1], ("golang.org/x/text", Some(Reach::Imported)));
    assert!(ranked[2..].iter().all(|(_, reach)| *reach == Some(Reach::Required)), "{ranked:?}");
    let gjson = &packages[0];
    assert_eq!(gjson.told.calls, ["gjson.Result.Get from main.go:14"]);
    let ids: Vec<&str> = gjson.advisories.iter().map(|advisory| advisory.id.as_str()).collect();
    assert_eq!(ids, ["GO-2021-0265", "GO-2021-0054"], "the called one first");
    assert_eq!((gjson.severity, fix(gjson)), (Some(Severity::Unknown), Some(("v1.9.3", false))));
    assert_eq!(gjson.advisories[0].title, "A maliciously crafted path can cause Get to consume excessive CPU.");
    assert_eq!(gjson.advisories[0].url, "https://pkg.go.dev/vuln/GO-2021-0265");
    assert!(!gjson.not_called() && packages[1].not_called());
    let go = packages.iter().find(|package| package.name == "stdlib").unwrap();
    assert_eq!((fix(go), go.told.note.as_deref()), (None, Some("it's part of Go itself: Go 1.18.6 fixes it")));
}

#[test]
fn a_govulncheck_scan_that_didnt_look_for_calls_doesnt_say_whats_called() {
    let packages = read(Format::Govulncheck, &go_stream("package")).packages;
    let text = packages.iter().find(|package| package.name == "golang.org/x/text").unwrap();
    assert_eq!(text.told.reach, None);
}

fn rust_report(vulnerabilities: Value, warnings: Value) -> String {
    let count = vulnerabilities.as_array().map_or(0, Vec::len);
    json!({ "database": { "advisory-count": 700, "last-commit": null, "last-updated": null },
            "lockfile": { "dependency-count": 12 },
            "settings": { "target_arch": [], "target_os": [], "severity": null, "ignore": [] },
            "vulnerabilities": { "found": count > 0, "count": count, "list": vulnerabilities },
            "warnings": warnings })
    .to_string()
}

fn rust_item(id: &str, title: &str, cvss: Value, patched: &[&str], package: (&str, &str)) -> Value {
    json!({ "advisory": { "id": id, "package": package.0, "title": title, "description": "", "date": "2020-11-18",
                          "aliases": [], "cvss": cvss, "informational": null },
            "versions": { "patched": patched, "unaffected": [] }, "affected": null,
            "package": { "name": package.0, "version": package.1, "source": null, "checksum": null } })
}

#[test]
fn cargo_audits_severity_is_its_advisorys_vector_and_its_warnings_are_info() {
    let vector = json!("CVSS:3.1/AV:L/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:H");
    let time = rust_item(
        "RUSTSEC-2020-0071",
        "Potential segfault in the time crate",
        vector,
        &[">=0.2.23"],
        ("time", "0.1.42"),
    );
    let two =
        rust_item("RUSTSEC-2021-0001", "Two lines of fixes", Value::Null, &["^0.9.8", ">=0.10.2"], ("two", "0.9.1"));
    let never = rust_item("RUSTSEC-2022-0001", "Never patched", json!("CVSS:4.0/AV:N"), &[], ("never", "1.0.0"));
    let mut warned = rust_item("RUSTSEC-2023-0001", "gone is unmaintained", Value::Null, &[], ("gone", "0.3.0"));
    warned["kind"] = json!("unmaintained");
    let yanked = json!({ "kind": "yanked", "package": { "name": "pulled", "version": "1.1.0" }, "advisory": null });
    let warnings = json!({ "unmaintained": [warned], "yanked": [yanked] });
    let packages = read(Format::CargoAudit, &rust_report(json!([time, two, never]), warnings)).packages;
    let of = |name: &str| packages.iter().find(|package| package.name == name).unwrap();
    assert_eq!((of("time").severity, fix(of("time"))), (Some(Severity::Moderate), Some(("0.2.23", false))));
    assert_eq!(of("time").advisories[0].url, "https://rustsec.org/advisories/RUSTSEC-2020-0071.html");
    assert_eq!((of("two").severity, fix(of("two"))), (Some(Severity::Unknown), Some(("0.9.8", false))), "no vector");
    assert_eq!((of("never").severity, fix(of("never"))), (Some(Severity::Unknown), None), "one it can't read");
    assert_eq!(of("gone").severity, Some(Severity::Info));
    assert_eq!(of("gone").advisories[0].title, "unmaintained: gone is unmaintained");
    assert_eq!(of("pulled").told.note.as_deref(), Some("this version was yanked from crates.io"));
}

#[test]
fn a_cargo_requirements_lowest_version_is_whole() {
    let read: Vec<Option<String>> = [">=0.7.1, <0.8.0", "^1.2", "=2", "~1.0.3", ">1.0", "<2", "*", "1.0.0-beta.2"]
        .iter()
        .map(|range| lowest(range))
        .collect();
    let read: Vec<Option<&str>> = read.iter().map(Option::as_deref).collect();
    let none = None;
    assert_eq!(
        read,
        [Some("0.7.1"), Some("1.2.0"), Some("2.0.0"), Some("1.0.3"), none, none, none, Some("1.0.0-beta.2")]
    );
}

#[test]
fn pips_list_is_what_is_behind_and_an_index_it_couldnt_reach_is_no_empty_list() {
    // As pip 23.0.1 printed it.
    let out = r#"[{"name": "pip", "version": "23.0.1", "latest_version": "26.3.1", "latest_filetype": "wheel"}]"#;
    let packages = read(Format::PipList, out).packages;
    assert_eq!((packages[0].latest.as_deref(), fix(&packages[0])), (Some("26.3.1"), Some(("26.3.1", true))));
    assert!(packages[0].outdated() && packages[0].told.unplaced);
    assert_eq!(read(Format::PipList, "[]").packages, []);
    // pip 23.0.1 without its index: `[]`, exit code 0, and this beside it.
    let said = "WARNING: Retrying (Retry(total=0, connect=None, read=None, redirect=None, status=None)) after \
                connection broken by 'NewConnectionError(...)': /simple/pip/";
    let error = Format::PipList.read("[]", said).unwrap_err().to_string();
    assert_eq!(error, "it couldn't reach the package index");
}

#[test]
fn gos_modules_are_read_with_which_ones_the_app_requires_itself() {
    let modules = [
        json!({ "Path": "example.com/shop", "Main": true, "Dir": "/shop", "GoVersion": "1.23" }),
        json!({ "Path": "golang.org/x/text", "Version": "v0.3.0", "Update": { "Path": "golang.org/x/text",
                "Version": "v0.21.0", "Time": "2024-12-04T00:00:00Z" } }),
        json!({ "Path": "github.com/tidwall/match", "Version": "v1.0.3", "Indirect": true }),
        json!({ "Path": "example.com/forked", "Version": "v1.0.0", "Replace": { "Path": "../forked" },
                "Update": { "Path": "example.com/forked", "Version": "v1.1.0" } }),
    ];
    let out: String = modules.iter().map(|module| serde_json::to_string_pretty(module).unwrap() + "\n").collect();
    let packages = read(Format::GoList, &out).packages;
    let shown: Vec<(&str, bool, Option<&str>)> =
        packages.iter().map(|package| (package.name.as_str(), package.direct, package.latest.as_deref())).collect();
    assert_eq!(shown, [("golang.org/x/text", true, Some("v0.21.0")), ("github.com/tidwall/match", false, None)]);
    let failed = json!({ "Path": "golang.org/x/text", "Version": "v0.3.0", "Error": { "Err": "dial tcp: no host" } });
    assert_eq!(problem(Format::GoList, &failed.to_string()), "golang.org/x/text: dial tcp: no host");
}

#[test]
fn cargo_outdateds_fix_is_what_cargo_toml_allows() {
    let item = |name: &str, compat: &str, latest: &str| json!({ "name": name, "project": "1.0.0", "compat": compat, "latest": latest, "kind": "Normal", "platform": null });
    let first = json!({ "crate_name": "shop", "dependencies": [
        item("within", "1.4.0", "1.4.0"), item("both", "1.2.0", "2.0.0"), item("past", "---", "3.0.0"),
        item("gone", "---", "Removed"),
    ] });
    let second = json!({ "crate_name": "tools", "dependencies": [item("within", "1.4.0", "1.4.0")],
                         "workspace_dependencies": [item("shared", "1.0.1", "1.0.1")] });
    let packages = read(Format::CargoOutdated, &format!("{first}\n{second}\n")).packages;
    let shown: Vec<_> =
        packages.iter().map(|package| (package.name.as_str(), package.latest.as_deref(), fix(package))).collect();
    assert_eq!(
        shown,
        [
            ("within", Some("1.4.0"), Some(("1.4.0", false))),
            ("both", Some("2.0.0"), Some(("1.2.0", false))),
            ("past", Some("3.0.0"), None),
            ("shared", Some("1.0.1"), Some(("1.0.1", false))),
        ]
    );
    assert_eq!(packages[2].told.note.as_deref(), Some("3.0.0 needs a newer requirement in Cargo.toml"));
}

#[test]
fn output_that_isnt_the_formats_is_an_error_not_an_app_without_findings() {
    for format in Format::ALL {
        for out in ["", "\n", "Traceback", "{", "{}", r#"{"error":"x"}"#, "3", r#"[{"name":"x"}]"#] {
            assert!(format.read(out, "").is_err(), "{} read {out:?}", format.name());
        }
    }
    assert_eq!(problem(Format::PipAudit, r#"{"dependencies":[]}"#), "it found no installed packages to look at");
    let newer = json!({ "config": { "protocol_version": "v2.0.0" } }).to_string();
    assert_eq!(problem(Format::Govulncheck, &newer), "its format is v2.0.0, not v1.x");
    assert_eq!(problem(Format::CargoAudit, r#"{"vulnerabilities":{}}"#), "it has no \"list\" list");
}

#[test]
fn an_exit_code_of_1_is_findings_for_those_that_exit_so_and_a_failure_for_the_rest() {
    let on_one: Vec<&str> =
        Format::ALL.into_iter().filter(|format| format.finished(Some(1))).map(Format::name).collect();
    assert_eq!(on_one, ["pip-audit", "uv-audit", "cargo-audit", "osv-scanner"]);
    assert!(Format::ALL.into_iter().all(|format| format.finished(Some(0)) && !format.finished(Some(2))));
    assert!(Format::ALL.into_iter().all(|format| !format.finished(None)), "killed");
}

#[test]
fn an_id_that_isnt_one_makes_no_address() {
    assert_eq!(page(OSV_PAGE, "x/../y?z", ""), "");
    assert_eq!(page(OSV_PAGE, "GHSA-aaaa-bbbb-cccc", ""), "https://osv.dev/vulnerability/GHSA-aaaa-bbbb-cccc");
}
