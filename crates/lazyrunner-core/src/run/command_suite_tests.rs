//! Command apps' suites from a made-up shop's folders, and the lines pytest, `go test -json` and `cargo test` print.

use std::time::Duration;

use serde_json::{Value, json};

use super::*;
use crate::profile::{Found, ProfileDirs, REPO_PROFILE_FILE, Source, resolve};
use crate::run::suites::{Outcome, discover};
use crate::testing::{TempDir, write};

/// The apps of the repo's profile in `root`.
fn apps(root: &Path, apps: Value) -> Vec<App> {
    let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "watch": ["."], "apps": apps });
    let path = root.join(REPO_PROFILE_FILE);
    write(&path, &profile.to_string());
    let dirs = ProfileDirs { user: root.join("none"), bundled: root.join("none"), only: None };
    resolve(&Found { path, source: Source::Repo, root: Some(root.to_path_buf()) }, &dirs).unwrap().apps
}

fn app(key: &str, kind: &str, more: Value) -> Value {
    let mut app = json!({ "key": key, "name": key, "type": kind, "cwd": format!("services/{key}"), "run": "serve" });
    app.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    app
}

/// The tests of the one suite of an app like that.
pub(in crate::run) fn tests(root: &Path, more: Value) -> CommandTests {
    let found = suites(root, &apps(root, json!([app("cart", "command", more)])));
    found[0].runner.command().unwrap().clone()
}

#[test]
fn each_languages_tests_are_found_by_what_its_preset_looks_for_and_named_by_their_tool() {
    let temp = TempDir::new("command-suites");
    let root = temp.path();
    write(root.join("services/pricing/tests/test_quote.py"), "");
    write(root.join("services/cart/cart_test.go"), "");
    write(root.join("services/stock/src/lib.rs"), "#[cfg(test)]\nmod tests {}");
    write(root.join("services/seeds/src/bin/seed.rs"), "#[test]\nfn seeds() {}");
    // Only a package's, a build's: nobody's tests here.
    write(root.join("services/mail/.venv/Lib/site-packages/lib/test_lib.py"), "");
    write(root.join("services/tax/target/debug/build/gen.rs"), "#[test]");
    write(root.join("services/tax/src/main.rs"), "fn main() {}");
    let apps = apps(
        root,
        json!([
            app("pricing", "python", json!({})),
            app("cart", "go", json!({})),
            app("stock", "rust", json!({})),
            app("seeds", "rust", json!({})),
            app("mail", "python", json!({})),
            app("tax", "rust", json!({})),
            app("quiet", "rust", json!({ "tests": false })),
            app("told", "python", json!({ "tests": { "detect": {} } })),
        ]),
    );
    let found: Vec<(String, String, Option<String>)> =
        discover(root, &apps).into_iter().map(|suite| (suite.key, suite.runner.group(), suite.app)).collect();
    let suite = |key: &str, group: &str, app: &str| (key.to_string(), group.to_string(), Some(app.to_string()));
    assert_eq!(
        found,
        [
            suite("python:services/pricing", "Python · pytest", "pricing"),
            suite("go:services/cart", "Go · go test", "cart"),
            suite("rust:services/stock", "Rust · cargo test", "stock"),
            suite("rust:services/seeds", "Rust · cargo test", "seeds"),
            suite("python:services/told", "Python · pytest", "told"),
        ]
    );
}

#[test]
fn apps_of_one_folder_share_a_suite_unless_their_tests_differ() {
    let temp = TempDir::new("command-suites-shared");
    let root = temp.path();
    let own = |key: &str, run: &str| {
        let tests = json!({ "run": run, "format": "libtest" });
        app(key, "command", json!({ "cwd": "api", "tests": tests }))
    };
    let apps = apps(root, json!([own("web", "make test"), own("jobs", "make test"), own("slow", "make slow")]));
    let found: Vec<(String, String)> =
        suites(root, &apps).into_iter().map(|suite| (suite.key, suite.runner.group())).collect();
    let suite = |key: &str, group: &str| (key.to_string(), group.to_string());
    assert_eq!(found, [suite("command:api", "Command · make test"), suite("command:api:slow", "Command · make slow")]);
}

#[test]
fn a_java_apps_tests_are_found_in_any_module_and_named_by_its_build_tool() {
    let temp = TempDir::new("command-suites-java");
    let root = temp.path();
    write(root.join("services/cart/pom.xml"), "<project/>");
    write(root.join("services/cart/mvnw.cmd"), "");
    write(root.join("services/cart/core/src/test/java/com/shop/CartTest.java"), "");
    write(root.join("services/tax/build.gradle.kts"), "");
    write(root.join("services/tax/src/test/kotlin/TaxTest.kt"), "");
    write(root.join("services/mail/pom.xml"), "<project/>");
    write(root.join("services/mail/src/main/java/com/shop/Mail.java"), "");
    let apps = apps(root, json!(["cart", "tax", "mail"].map(|key| app(key, "java", json!({})))));
    let found: Vec<(String, String)> =
        suites(root, &apps).into_iter().map(|suite| (suite.key, suite.runner.group())).collect();
    let suite = |key: &str, group: &str| (key.to_string(), group.to_string());
    assert_eq!(
        found,
        [suite("java:services/cart", "Java · mvnw test"), suite("java:services/tax", "Java · gradle test")],
        "mail has none"
    );
}

/// The tests of a Java app built with what `file` is of.
fn java(temp: &TempDir, file: &str) -> CommandTests {
    write(temp.join("services/cart").join(file), "");
    let run = json!({ "type": "java", "tests": { "run": [PROGRAM, "test"], "detect": {} } });
    tests(temp.path(), run)
}

fn asked(tests: &CommandTests, name: &str) -> String {
    let spec = tests.spec(Path::new("unused.xml"), &[name.into()]).unwrap();
    spec.args.iter().map(|arg| arg.to_string_lossy()).collect::<Vec<_>>().join(" ")
}

#[test]
fn maven_and_gradle_are_each_asked_for_a_test_their_own_way() {
    let temp = TempDir::new("command-suites-java-asked");
    assert_eq!(
        asked(&java(&temp, "pom.xml"), "com.shop.CartTest$WhenEmpty.adds"),
        "test -Dtest=com.shop.CartTest$WhenEmpty#adds -Dsurefire.failIfNoSpecifiedTests=false"
    );
    let temp = TempDir::new("command-suites-java-asked-gradle");
    let gradle = java(&temp, "build.gradle");
    assert_eq!(asked(&gradle, "com.shop.CartTest.adds()"), "test --tests com.shop.CartTest.adds");
}

#[test]
fn every_modules_results_of_this_run_are_read_and_what_cut_it_short_is_said() {
    let temp = TempDir::new("command-suites-java-results");
    let tests = java(&temp, "pom.xml");
    let folder = temp.join("services/cart");
    let unused = temp.join("state.xml");
    write(folder.join("tax/target/surefire-reports/TEST-Old.xml"), PASSED);
    let before = tests.before(&unused);
    write(folder.join("core/target/surefire-reports/TEST-CartTest.xml"), PASSED);
    write(folder.join("core/target/surefire-reports/testng-results.xml"), "<testng-results/>");
    write(folder.join("web/target/failsafe-reports/TEST-WebIT.xml"), &PASSED.replace("CartTest", "WebIT"));
    let report = tests.read(&unused, &before, &[]).unwrap().unwrap();
    let mut names: Vec<&str> = report.tests.iter().map(|test| test.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!((names, &report.broke_off), (vec!["CartTest.adds", "WebIT.adds"], &None));
    let summary = ["[INFO] Reactor Summary for Shop 1.0:", "[INFO] Shop Web ......... SKIPPED"].map(String::from);
    let cut = tests.read(&unused, &before, &summary).unwrap().unwrap();
    assert_eq!(cut.broke_off.as_deref(), Some("Maven didn't get to Shop Web"));
}

#[test]
fn a_save_in_any_modules_code_is_of_a_java_apps_tests() {
    let temp = TempDir::new("command-suites-java-sources");
    let tests = java(&temp, "pom.xml");
    let folder = tests.folder();
    let has = |file: &str| tests.sources().has(&folder.join(file));
    for file in
        ["src/main/java/A.java", "core/src/test/kotlin/B.kt", "core/src/test/resources/cart.json", "core/pom.xml"]
    {
        assert!(has(file), "{file}");
    }
    assert!(!has("core/target/classes/src/A.class") && !has("README.md"));
}

/// A program that's there on every machine that runs these.
const PROGRAM: &str = if cfg!(windows) { "cmd" } else { "sh" };

#[test]
fn its_command_gets_the_results_file_the_picked_tests_and_only_the_tests_variables() {
    let temp = TempDir::new("command-suites-spec");
    let own = json!({ "env": { "DATABASE": "shop" }, "tests": {
        "run": [PROGRAM, "--out={results}", "{cwd}"], "format": "junit", "picked": "-k {tests}", "env": { "APP_ENV": "test" } } });
    write(temp.join("services/cart/tests/test_cart.py"), "");
    let tests = tests(temp.path(), own);
    let results = temp.join("state").join("cart.xml");
    let spec = tests.spec(&results, &["tests.test_cart.test_adds".into()]).unwrap();
    let folder = temp.path().join("services").join("cart");
    let args: Vec<String> = spec.args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
    let out = format!("--out={}", results.display());
    assert_eq!(args, [&out, &folder.display().to_string(), "-k", "tests/test_cart.py::test_adds"].map(String::from));
    assert_eq!(spec.env, [("APP_ENV".into(), "test".into())], "not the app's database");
    assert_eq!(tests.spec(&results, &[]).unwrap().args.len(), 2);
}

#[test]
fn a_run_it_cant_narrow_is_one_of_the_whole_suite_and_says_why() {
    let temp = TempDir::new("command-suites-whole");
    let names = ["shop.*".to_string()];
    let rust = |picked: Value| {
        let mut tests = json!({ "run": "cargo test", "format": "libtest" });
        tests.as_object_mut().unwrap().extend(picked.as_object().unwrap().clone());
        self::tests(temp.path(), json!({ "tests": tests })).runs_whole(&names)
    };
    assert_eq!(rust(json!({ "picked": "-- {tests}" })).as_deref(), Some("cargo test can't be asked for that by name"));
    assert!(rust(json!({})).unwrap().contains("doesn't say how to ask for some"));
}

const PASSED: &str = r#"<testsuite tests="1"><testcase classname="CartTest" name="adds" time="0.1"/></testsuite>"#;

#[test]
fn only_the_results_this_run_wrote_are_read() {
    let temp = TempDir::new("command-suites-stale");
    let own = json!({ "tests": { "run": "x", "format": "junit", "results": "target/reports" } });
    let tests = tests(temp.path(), own);
    let folder = temp.path().join("services/cart/target/reports");
    let unused = temp.join("state.xml");
    assert_eq!(tests.read(&unused, &tests.before(&unused), &[]), Ok(None), "no folder");
    write(folder.join("TEST-old.xml"), PASSED);
    let before = tests.before(&unused);
    assert_eq!(tests.read(&unused, &before, &[]), Ok(None), "an earlier run's");
    std::thread::sleep(Duration::from_millis(20));
    write(folder.join("TEST-new.xml"), &PASSED.replace("adds", "totals"));
    write(folder.join("notes.txt"), "not results");
    let names = |report: Report| report.tests.into_iter().map(|test| test.name).collect::<Vec<_>>();
    assert_eq!(names(tests.read(&unused, &before, &[]).unwrap().unwrap()), ["CartTest.totals"]);
    write(folder.join("TEST-old.xml"), PASSED);
    assert_eq!(tests.read(&unused, &before, &[]).unwrap().unwrap().tests.len(), 2, "written again");
}

fn test_line(shown: Option<&str>) -> Line {
    Line::Test { shown: shown.map(str::to_string) }
}

#[test]
fn a_test_that_finished_is_counted_and_shown_when_it_didnt_pass() {
    let rust = |text: &str| line(Format::Libtest, text);
    assert_eq!(rust("test cart::tests::adds ... ok"), test_line(None));
    let failed = "test cart::tests::totals - should panic ... FAILED";
    assert_eq!(rust(failed), test_line(Some(failed)));
    let ignored = "test cart::tests::stored ... ignored, needs the database";
    assert_eq!(rust(ignored), test_line(Some(ignored)));
    assert_eq!(rust("running 8 tests"), Line::Noise);
    let summary = "test result: ok. 1 passed; 0 failed";
    assert_eq!(rust(summary), Line::Said(summary.into()), "no test");

    let pytest = |text: &str| line(Format::Junit, text);
    assert_eq!(pytest("tests/test_cart.py::TestCart::test_adds PASSED      [ 25%]"), test_line(None));
    let failed = "[gw0] [ 50%] FAILED tests/test_cart.py::test_totals[a b]";
    assert_eq!(pytest(failed), test_line(Some(failed)), "several at once");
    let again = "FAILED tests/test_cart.py::test_totals - assert 3 == 2";
    assert_eq!(pytest(again), Line::Said(again.into()), "its summary says it a second time");
}

#[test]
fn a_go_event_is_shown_as_what_it_printed() {
    let go = |text: &str| line(Format::GoJson, text);
    assert_eq!(go(r#"{"Action":"pass","Package":"shop/cart","Test":"TestAdds","Elapsed":0.1}"#), test_line(None));
    assert_eq!(go(r#"{"Action":"pass","Package":"shop/cart","Elapsed":0.1}"#), Line::Noise, "a package, not a test");
    let output =
        r#"{"Action":"output","Package":"shop/cart","Test":"TestTotals","Output":"    cart_test.go:22: got 3\n"}"#;
    assert_eq!(go(output), Line::Said("    cart_test.go:22: got 3".into()));
    assert_eq!(go(r#"{"Action":"output","Package":"shop/cart","Output":"=== RUN   TestAdds\n"}"#), Line::Noise);
    assert_eq!(go("go: downloading"), Line::Said("go: downloading".into()));
    assert_eq!(readable(Format::GoJson, output).as_deref(), Some("    cart_test.go:22: got 3"));
    assert_eq!(readable(Format::GoJson, r#"{"Action":"start","Package":"shop/cart"}"#), None);
}

#[test]
fn what_it_printed_is_read_whatever_file_there_is() {
    let temp = TempDir::new("command-suites-printed");
    let tests = tests(temp.path(), json!({ "tests": { "run": "x", "format": "go-json" } }));
    let lines = [
        r#"{"Action":"run","Package":"shop/cart","Test":"TestAdds"}"#,
        r#"{"Action":"pass","Package":"shop/cart","Test":"TestAdds","Elapsed":0.1}"#,
        r#"{"Action":"pass","Package":"shop/cart","Elapsed":0.2}"#,
    ]
    .map(String::from);
    let report = tests.read(&temp.join("none"), &Before::new(), &lines).unwrap().unwrap();
    assert_eq!((report.tests.len(), report.tests[0].outcome), (1, Outcome::Passed));
    assert!(tests.read(&temp.join("none"), &Before::new(), &["go: not here".into()]).is_err());
}
