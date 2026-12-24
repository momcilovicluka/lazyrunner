//! What Maven and osv-scanner print is as their own sources word it (maven-dependency-tree's `toNodeString`, the
//! versions plugin's `DependencyUpdatesLoggingHelper`, osv-scanner's `osv_results.go`), what Gradle prints is a real
//! run of lazyrunner's script with Gradle 9.8.

use serde_json::json;

use super::super::Format;
use super::*;

fn read(format: Format, out: &str) -> Listed {
    format.read(out, "").unwrap()
}

fn problem(format: Format, out: &str) -> String {
    format.read(out, "").expect_err("it can't be read").to_string()
}

/// Each package as `name current -> latest`, with a `*` for one the app asks for itself.
fn shown(listed: &Listed) -> Vec<String> {
    let latest = |package: &Package| package.latest.as_ref().map_or(String::new(), |latest| format!(" -> {latest}"));
    let own = |package: &Package| if package.direct { "*" } else { "" };
    let line = |package: &Package| format!("{} {}{}{}", package.name, package.current, latest(package), own(package));
    listed.packages.iter().map(line).collect()
}

const MAVEN: &str = r"[INFO] Scanning for projects...
[INFO] Reactor Build Order:
[INFO] shop                                                               [pom]
[INFO] core                                                               [jar]
[INFO] --- dependency:3.8.1:tree (default-cli) @ shop ---
[INFO] com.example:shop:pom:1.0-SNAPSHOT
[INFO] --- dependency:3.8.1:tree (default-cli) @ core ---
[INFO] com.example:core:jar:1.0-SNAPSHOT
[INFO] +- org.shop:cart:jar:1.0.0:compile
[INFO] |  +- org.shop:money:jar:1.1:compile
[INFO] |  \- org.shop:native:jar:linux-x86_64:4.0.Final:runtime (optional)
[INFO] +- org.shop:a-package-with-quite-a-long-name-of-its-own:jar:2.0.0:runtime
[INFO] +- org.shop:lombok:jar:1.18.0:provided
[INFO] \- org.shop:checks:jar:5.0.0:test
[INFO]    \- org.shop:checks-api:jar:5.0.0:test
[INFO] --- versions:2.21.0:display-dependency-updates (default-cli) @ core ---
[INFO] The following dependencies in Dependencies have newer versions:
[INFO]   org.shop:a-package-with-quite-a-long-name-of-its-own ...
[INFO]                                                          2.0.0 -> 2.1.0
[INFO]   org.shop:cart ......................................... 1.0.0 -> 2.0.0
[INFO]   org.shop:checks ....................................... 5.0.0 -> 6.0.0
[INFO] 
[INFO] BUILD SUCCESS
";

#[test]
fn maven_lists_what_the_app_runs_with_and_the_newest_of_its_own() {
    let listed = read(Format::Maven, MAVEN);
    let expected = [
        "org.shop:a-package-with-quite-a-long-name-of-its-own 2.0.0 -> 2.1.0*",
        "org.shop:cart 1.0.0 -> 2.0.0*",
        "org.shop:money 1.1",
        "org.shop:native 4.0.Final",
    ];
    assert_eq!(shown(&listed), expected, "not its tests', nor what's only there to compile");
    assert_eq!((listed.broke_off, listed.gaps.len()), (None, 0));
    let windows = MAVEN.replace('\n', "\r\n").replace("[INFO]", "[\u{1b}[1;34mINFO\u{1b}[m]");
    assert_eq!(shown(&read(Format::Maven, &windows)), expected, "in colour, with Windows' line ends");
}

#[test]
fn what_maven_couldnt_look_up_is_said_and_only_a_build_that_worked_is_read() {
    let central = "from/to central (https://repo.example.com): connect timed out";
    let lookup = format!("[WARNING] Could not transfer metadata org.shop:cart/maven-metadata.xml {central}\n");
    let listed = read(Format::Maven, &format!("{lookup}{MAVEN}"));
    assert!(listed.gaps[0].starts_with("not every newest version could be looked up: Could not transfer"));
    assert_eq!(listed.broke_off, None, "every package is known all the same");
    let gone = "[WARNING] The POM for org.shop:cart:jar:1.0.0 is missing, no dependency information available\n";
    let listed = read(Format::Maven, &format!("{gone}{MAVEN}"));
    assert!(listed.broke_off.unwrap().contains("The POM for org.shop:cart:jar:1.0.0 is missing"));
    let unread = "it isn't a build of Maven's that lists its packages";
    assert_eq!(problem(Format::Maven, ""), unread);
    assert_eq!(problem(Format::Maven, "[INFO] BUILD SUCCESS"), unread, "nothing was listed");
    assert_eq!(problem(Format::Maven, &MAVEN.replace("SUCCESS", "FAILURE")), unread);
}

const GRADLE: &str = r#"A line the build prints itself
lazyrunner-package {"project":":","name":"org.shop:bom","version":"1.0","direct":true}
lazyrunner-package {"project":":","name":"org.shop:cart","version":"1.0.0","direct":true}
lazyrunner-package {"project":":","name":"org.shop:money","version":"1.1","direct":false}
lazyrunner-package {"project":":core","name":"org.shop:stock","version":"4.0.Final","direct":true}
lazyrunner-package {"project":":core","name":"org.shop:cart","version":"1.2.0","direct":false}
lazyrunner-package {"project":":","name":"org.shop:bom","latest":"1.0"}
lazyrunner-package {"project":":core","name":"org.shop:stock","latest":"4.0.Final"}
lazyrunner-package {"project":":","name":"org.shop:cart","latest":"2.0.0"}
lazyrunner-package {"project":":","done":["runtimeClasspath"]}
lazyrunner-package {"project":":core","done":["runtimeClasspath"]}
"#;

#[test]
fn gradle_lists_each_projects_packages_and_the_newest_of_its_own() {
    let listed = read(Format::Gradle, GRADLE);
    let expected = [
        "org.shop:bom 1.0*",
        "org.shop:cart 1.0.0 -> 2.0.0*",
        "org.shop:cart 1.2.0",
        "org.shop:money 1.1",
        "org.shop:stock 4.0.Final*",
    ];
    assert_eq!(shown(&listed), expected);
    assert_eq!((listed.broke_off, listed.gaps.len()), (None, 0));
}

#[test]
fn what_gradle_couldnt_work_out_is_said_and_no_list_is_no_clean_app() {
    let gone = |what: &str, name: &str| {
        let why = format!("Could not find {name}.");
        let project = if what == "unresolved" { ":" } else { ":core" };
        format!("lazyrunner-package {}\n", json!({ "project": project, what: name, "why": why }))
    };
    let two = [gone("unresolved", "org.shop:gone:1.0"), gone("unresolved", "org.shop:lost:1.0")].concat();
    let listed = read(Format::Gradle, &format!("{two}{GRADLE}"));
    let why = "not all of its packages are known: org.shop:gone:1.0: Could not find org.shop:gone:1.0. (and 1 more)";
    assert_eq!((listed.broke_off.as_deref(), listed.packages.len()), (Some(why), 5));
    let listed = read(Format::Gradle, &format!("{}{GRADLE}", gone("unasked", "org.shop:cart")));
    assert_eq!(listed.broke_off, None);
    assert!(listed.gaps[0].starts_with("not every newest version could be looked up: org.shop:cart in :core: "));
    assert_eq!(problem(Format::Gradle, "hello"), "it doesn't list the build's packages");
    let none = r#"lazyrunner-package {"project":":","done":[]}"#;
    assert_eq!(problem(Format::Gradle, none), "none of the build's projects has a runtimeClasspath to list");
    assert!(problem(Format::Gradle, "lazyrunner-package {\"proj").starts_with("a line of it isn't JSON"));
}

fn advisory(id: &str, fixed: &[&str]) -> Value {
    let events: Vec<Value> =
        fixed.iter().map(|fixed| json!({ "events": [{ "introduced": "0" }, { "fixed": fixed }] })).collect();
    json!({ "id": id, "summary": format!("What {id} is"), "database_specific": { "severity": "MODERATE" }, "affected": [
        { "package": { "ecosystem": "Maven", "name": "org.shop:cart" }, "ranges": events },
        { "package": { "ecosystem": "Maven", "name": "org.shop:other" }, "ranges": [{ "events": [{ "fixed": "9.9" }] }] },
    ] })
}

fn osv(vulnerabilities: Value, groups: Value) -> String {
    let package = json!({ "name": "org.shop:cart", "version": "1.0.0", "ecosystem": "Maven" });
    let packages = json!([{ "package": package, "vulnerabilities": vulnerabilities, "groups": groups }]);
    json!({ "results": [{ "source": { "path": "/tmp/gradle.lockfile", "type": "lockfile" }, "packages": packages }],
            "experimental_config": {} })
    .to_string()
}

#[test]
fn osv_scanners_findings_have_a_severity_and_the_version_that_fixes_them_all() {
    let found =
        json!([advisory("GHSA-aaaa", &["1.0.5", "2.0.1"]), advisory("GHSA-bbbb", &["1.2.0"]), advisory("OSV-1", &[])]);
    let groups = json!([{ "ids": ["GHSA-aaaa", "CVE-1"], "max_severity": "9.8" }, { "ids": ["GHSA-bbbb"], "max_severity": "" },
                        { "ids": ["OSV-1"], "max_severity": "3.1" }]);
    let listed = read(Format::OsvScanner, &osv(found, groups));
    let cart = &listed.packages[0];
    assert_eq!((listed.packages.len(), cart.name.as_str(), cart.current.as_str()), (1, "org.shop:cart", "1.0.0"));
    let severities: Vec<Severity> = cart.advisories.iter().map(|advisory| advisory.severity).collect();
    assert_eq!(severities, [Severity::Critical, Severity::Moderate, Severity::Low], "the score, else the word");
    assert_eq!(cart.severity, Some(Severity::Critical));
    assert_eq!(cart.advisories[0].url, "https://osv.dev/vulnerability/GHSA-aaaa");
    assert_eq!(cart.fix.as_ref().map(|fix| (fix.version.as_str(), fix.major)), Some(("1.2.0", false)));
    assert_eq!(cart.told.note.as_deref(), Some("no fixed version is known yet for OSV-1"));
}

#[test]
fn an_advisory_that_doesnt_say_how_bad_it_is_is_unknown() {
    let found = json!([{ "id": "GHSA-cccc" }]);
    let listed = read(Format::OsvScanner, &osv(found.clone(), json!([{ "ids": ["GHSA-cccc"], "max_severity": "" }])));
    assert_eq!(listed.packages[0].severity, Some(Severity::Unknown));
    assert!(problem(Format::OsvScanner, &osv(found, json!([{ "ids": ["GHSA-dddd"] }]))).contains("has no advisory"));
}

#[test]
fn what_osv_scanner_only_says_beside_its_report_counts_too() {
    let clean = r#"{ "results": [], "experimental_config": {} }"#;
    assert_eq!(read(Format::OsvScanner, clean), Listed::default(), "nothing found");
    let said = "Scanned /tmp/gradle.lockfile file and found 3 packages\nFiltered 2 vulnerabilities from output\n\
                Error running vulnmatch/osvdev enricher: no such host";
    let listed = Format::OsvScanner.read(clean, said).unwrap();
    let broke = "osv-scanner didn't look at everything: Error running vulnmatch/osvdev enricher: no such host";
    assert_eq!(listed.broke_off.as_deref(), Some(broke));
    assert_eq!(listed.gaps, ["osv-scanner left something out: Filtered 2 vulnerabilities from output"]);
    assert_eq!(problem(Format::OsvScanner, "{}"), "it has no \"results\" list");
    let codes = [Some(0), Some(1), Some(127), Some(128), Some(129), None];
    assert_eq!(codes.map(|code| Format::OsvScanner.finished(code)), [true, true, true, false, false, false]);
}
