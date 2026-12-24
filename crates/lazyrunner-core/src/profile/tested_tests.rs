use serde_json::{Value, json};

use super::super::check::validate;
use super::super::load::resolve;
use super::super::{Found, ProfileDirs, Project, REPO_PROFILE_FILE, Source, preset};
use super::*;
use crate::profiletools::schema_errors;
use crate::testing::{TempDir, write};

fn dirs(temp: &TempDir) -> ProfileDirs {
    ProfileDirs { user: temp.join("profiles"), bundled: temp.join("bundled"), only: None }
}

fn profile(app: Value) -> Value {
    json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "watch": ["."], "apps": [app] })
}

fn app(fields: &Value) -> Value {
    let mut app = json!({ "key": "cart", "name": "Cart", "type": "command", "run": "serve" });
    app.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    app
}

fn load(temp: &TempDir, data: &Value) -> anyhow::Result<Project> {
    let repo = temp.join("shop");
    write(repo.join(REPO_PROFILE_FILE), &data.to_string());
    resolve(&Found { path: repo.join(REPO_PROFILE_FILE), source: Source::Repo, root: Some(repo) }, &dirs(temp))
}

fn tests_of(temp: &TempDir, fields: &Value) -> Option<Tests> {
    load(temp, &profile(app(fields))).unwrap().apps[0].command().unwrap().tests.clone()
}

#[test]
fn python_go_and_rust_know_how_their_tests_run() {
    let temp = TempDir::new("tested-presets");
    let tests = |language: &str| tests_of(&temp, &json!({ "type": language }));
    let python = tests("python").unwrap();
    assert_eq!(
        (python.format, python.run.join(" ").as_str()),
        (Format::Junit, "python -m pytest -v --junitxml={results}")
    );
    assert!(python.env.contains(&("VIRTUAL_ENV".into(), "{cwd}/.venv".into())));
    let go = tests("go").unwrap();
    assert_eq!((go.format, go.picked), (Format::GoJson, vec!["-run".to_string(), "{tests}".into()]));
    let rust = tests("rust").unwrap();
    assert_eq!((rust.format, rust.picked), (Format::Libtest, vec!["--".to_string(), "{tests}".into()]));
    assert_eq!(tests("java"), None, "a folder without a build of Maven's or Gradle's");
    assert_eq!(tests_of(&temp, &json!({})), None, "a command app without a preset says how, or has none");
}

/// A Java app's tests in a folder with these files.
fn java_tests(files: &[&str]) -> Tests {
    let temp = TempDir::new("tested-java");
    files.iter().for_each(|file| write(temp.join("shop").join(file), ""));
    tests_of(&temp, &json!({ "type": "java" })).unwrap()
}

#[test]
fn a_java_apps_tests_run_with_what_its_folder_builds_with_its_wrapper_first() {
    let run = |files: &[&str]| java_tests(files).run.join(" ");
    const MAVEN: &str = "test -B -fae";
    const GRADLE: &str = "cleanTest test --no-build-cache --continue";
    assert_eq!(run(&["pom.xml"]), format!("mvn {MAVEN}"));
    assert_eq!(run(&["pom.xml", "mvnw"]), format!("./mvnw {MAVEN}"));
    assert_eq!(run(&["build.gradle.kts"]), format!("gradle {GRADLE}"));
    assert_eq!(run(&["build.gradle", "gradlew.bat"]), format!("./gradlew {GRADLE}"));
    let both = java_tests(&["pom.xml", "mvnw", "build.gradle", "gradlew"]);
    assert_eq!((both.format, both.run[0].as_str()), (Format::Surefire, "./mvnw"));
    assert_eq!(both.results, java_tests(&["pom.xml"]).results, "one tool's, not some of each");
}

#[test]
fn a_java_app_whose_own_run_is_told_where_to_write_its_results_doesnt_keep_mavens_place() {
    let own = |tests: Value| {
        let temp = TempDir::new("tested-java-own");
        write(temp.join("shop/pom.xml"), "");
        tests_of(&temp, &json!({ "type": "java", "tests": tests })).unwrap()
    };
    let told = own(json!({ "run": "java -jar console.jar --reports-dir={results}", "format": "junit" }));
    assert!(told.results.is_empty(), "{:?}", told.results);
    let verify = own(json!({ "run": "mvn verify" }));
    assert_eq!((verify.format, verify.results), (Format::Surefire, java_tests(&["pom.xml"]).results));
}

#[test]
fn an_apps_own_fields_win_one_by_one_and_false_leaves_its_tests_out() {
    let temp = TempDir::new("tested-merge");
    let own =
        json!({ "type": "python", "tests": { "run": "tox -- --junitxml={results}", "env": { "APP_ENV": "test" } } });
    let tests = tests_of(&temp, &own).unwrap();
    assert_eq!(tests.run[0], "tox");
    assert_eq!((tests.format, tests.picked.as_slice()), (Format::Junit, &["{tests}".to_string()][..]), "its preset's");
    let names: Vec<&str> = tests.env.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["VIRTUAL_ENV", "PYTHONUNBUFFERED", "APP_ENV"]);
    assert_eq!(tests_of(&temp, &json!({ "type": "python", "tests": false })), None);
    let everywhere = json!({ "type": "python", "tests": { "detect": {} } });
    assert!(tests_of(&temp, &everywhere).unwrap().any_file.is_empty(), "it has tests wherever they are");
}

#[test]
fn an_options_tests_go_over_the_presets_and_under_the_apps() {
    let python = json!({ "id": "x", "tests": { "run": "a", "format": "junit", "results": "x.xml" },
        "options": [{ "tests": { "run": "b" } }, { "tests": { "run": "c", "picked": "{tests}" } }] });
    let filled = preset::apply(&json!({ "tests": { "results": "y.xml" } }), &python, None);
    let expected = json!({ "run": "b", "format": "junit", "picked": "{tests}", "results": "y.xml" });
    assert_eq!(filled["tests"], expected);
    assert!(preset::apply(&json!({}), &json!({ "id": "x" }), None).get("tests").is_none());
}

#[test]
fn a_profile_that_says_nothing_of_its_tests_access_lines_and_calls_keeps_the_hash_it_had() {
    let temp = TempDir::new("tested-hash");
    // Each hash is from the version before presets knew any tests or access lines.
    for (language, hash) in [
        ("python", "11CB4BC6812EFC2537A3F77B63D6DA3714EFDBBE7BB29CCDCDB5E92575B2C33B"),
        ("go", "A2DDDFD01A30E3DE7756860A1E44B39BEA99A8B8341BA593FA0765C42B819DAE"),
        ("rust", "0CBB96A422FEF3AFB26A2C166EED0FB7E1EFCD674A8B1C5DCD5313857C22AD53"),
    ] {
        let project = load(&temp, &profile(app(&json!({ "type": language })))).unwrap();
        assert_eq!(project.hash, hash, "{language}");
        let own = json!({ "type": language, "tests": { "env": { "APP_ENV": "test" } } });
        assert_ne!(load(&temp, &profile(app(&own))).unwrap().hash, hash, "{language}: its own variable is a change");
        let own = json!({ "type": language, "requests": [] });
        assert_ne!(load(&temp, &profile(app(&own))).unwrap().hash, hash, "{language}: its own access lines are one");
        for field in ["calls", "database"] {
            let own = json!({ "type": language, field: false });
            assert_ne!(load(&temp, &profile(app(&own))).unwrap().hash, hash, "{language}: and so is its own {field}");
        }
    }
}

#[test]
fn what_an_option_of_a_preset_knows_of_tests_and_packages_changes_no_hash_either() {
    // As above, in folders an option is for; a wrapper's is from when it stopped asking for its tool on PATH.
    for (language, files, hash) in [
        ("python", vec!["uv.lock"], "BE99A068BB12D2FD9D82C8959E86AF717BCE67AAB19D0E23219E48A951539ED4"),
        ("java", vec!["pom.xml"], "B573B4F236676BFD230A0B6F89248328FA57AFDBA1F27126C04865A31AAE3803"),
        ("java", vec!["pom.xml", "mvnw"], "EC01336D207EF1B35702249ED22C087974250EC134720C27B8D4C2A0A64F4262"),
        ("java", vec!["build.gradle", "gradlew"], "BDDE196182072FFF9A42C6A06B2DF7540AC3C70627D5F471AE25A6893C614B7A"),
    ] {
        let temp = TempDir::new("tested-hash-options");
        files.iter().for_each(|file| write(temp.join("shop").join(file), ""));
        let project = load(&temp, &profile(app(&json!({ "type": language })))).unwrap();
        assert_eq!(project.hash, hash, "{language}, {files:?}");
        let own = json!({ "type": language, "tests": { "env": { "APP_ENV": "test" } } });
        assert_ne!(load(&temp, &profile(app(&own))).unwrap().hash, hash, "{language}: its own variable is a change");
    }
}

#[test]
fn what_is_wrong_with_an_apps_tests_is_said_with_what_to_write() {
    let problems = |tests: Value| {
        let data = profile(app(&json!({ "tests": tests })));
        (validate(&data, true).join("\n"), !schema_errors(&data).is_empty())
    };
    let (said, schema) = problems(json!({ "run": "x {results}", "format": "junit" }));
    assert!(said.is_empty() && !schema, "{said}");
    let modules = json!({ "run": "mvn verify", "format": "surefire", "results": ["**/target/failsafe-reports"] });
    assert_eq!(problems(modules), (String::new(), false));
    assert_eq!(problems(json!(false)), (String::new(), false));
    for (tests, wanted, in_schema) in [
        (json!(["Cart.Tests"]), "tests must be false, or an object", true),
        (json!({ "format": "junit" }), "tests.run must be a command", false),
        (
            json!({ "run": "x {results}" }),
            "tests.format must be 'junit', 'go-json', 'libtest', 'surefire' or 'gradle'",
            false,
        ),
        (json!({ "run": "x", "format": "trx" }), "(it is 'trx')", true),
        (json!({ "run": "x", "format": "junit" }), "doesn't say where the results are", false),
        (json!({ "run": "x {results}", "format": "junit", "results": "out" }), "only one says where they are", false),
        (json!({ "run": "x", "format": "libtest", "results": "out" }), "is read from what run prints", false),
        (json!({ "run": "x", "format": "libtest", "picked": "-- some" }), "text with {tests}", false),
        (json!({ "run": "x", "format": "libtest", "detect": { "anyFile": "a" } }), "anyFile must be a list", true),
        (
            json!({ "run": "x", "format": "libtest", "detect": { "anyFileContains": { "a": 1 } } }),
            "a text of each",
            true,
        ),
        (json!({ "run": "x", "format": "libtest", "env": { "A": 1 } }), "env must name text values", true),
        (json!({ "run": "x", "formt": "libtest" }), "did you mean format?", true),
        (json!({ "run": "x", "format": "junit", "results": "C:/out" }), "relative to the repo root", true),
        (json!({ "run": "x", "format": "gradle", "results": ["out", "C:/out"] }), "relative to the repo root", true),
        (json!({ "run": "x", "format": "surefire", "results": [] }), "names no file or folder", true),
        (json!({ "run": "x", "format": "surefire" }), "doesn't say where the results are", false),
    ] {
        let (said, schema) = problems(tests.clone());
        assert!(said.contains(wanted), "{tests}: {said}");
        assert_eq!(schema, in_schema, "{tests}: {said}");
    }
}

#[test]
fn a_presets_tests_are_checked_as_far_as_they_go() {
    let mut data = profile(app(&json!({})));
    data["presets"] =
        json!({ "ruby": { "tests": { "picked": "{tests}" }, "options": [{ "tests": { "format": "x" } }] } });
    let said = validate(&data, true).join("\n");
    assert!(said.contains("presets.ruby.options[0].tests.format must be"), "{said}");
    assert_eq!(said.lines().count(), 1, "the rest can come from elsewhere: {said}");
}
