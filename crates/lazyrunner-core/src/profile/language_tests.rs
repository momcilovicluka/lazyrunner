//! A language as an app's type (#108): `"type": "python"`, `"go"`, `"rust"` or `"java"` is a command app with that
//! language's preset - loaded, checked and described as one, with everything it sets itself still winning.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::load::resolve;
use super::*;
use crate::apptypes;
use crate::profiletools::{SCHEMA, problems, schema_errors};
use crate::testing::{TempDir, write};

const LANGUAGES: [&str; 4] = [apptypes::PYTHON, apptypes::GO, apptypes::RUST, apptypes::JAVA];

fn dirs(temp: &TempDir) -> ProfileDirs {
    ProfileDirs { user: temp.join("profiles"), bundled: temp.join("bundled"), only: None }
}

/// The made-up shop with a service in each language, each where its preset knows how it runs.
fn shop(temp: &TempDir) -> PathBuf {
    let repo = temp.join("shop");
    write(repo.join("python/requirements.txt"), "");
    write(repo.join("python/main.py"), "");
    write(repo.join("go/go.mod"), "");
    write(repo.join("go/main.go"), "");
    write(repo.join("rust/Cargo.toml"), "");
    write(repo.join("rust/src/main.rs"), "");
    write(repo.join("java/pom.xml"), "<artifactId>spring-boot-maven-plugin</artifactId>");
    repo
}

fn profile(apps: &[Value]) -> Value {
    json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "watch": ["."], "apps": apps })
}

/// The repo's profile with these apps, as lazyrunner finds it.
fn found(repo: &Path, apps: &[Value]) -> Found {
    let path = repo.join(REPO_PROFILE_FILE);
    write(&path, &serde_json::to_string_pretty(&profile(apps)).unwrap());
    Found { path, source: Source::Repo, root: Some(repo.to_path_buf()) }
}

fn load(temp: &TempDir, repo: &Path, apps: &[Value]) -> Result<Project> {
    resolve(&found(repo, apps), &dirs(temp))
}

fn error(temp: &TempDir, repo: &Path, app: Value) -> String {
    load(temp, repo, &[app]).err().map(|error| error.to_string()).unwrap_or_else(|| "(loaded without an error)".into())
}

/// An app of a language's type in that language's folder.
fn typed(language: &str) -> Value {
    json!({ "key": language, "name": language, "type": language, "cwd": language, "port": 8000 })
}

/// The same app as a command app that names the language's preset.
fn as_command(app: &Value) -> Value {
    let mut command = app.clone();
    command["preset"] = command["type"].clone();
    command["type"] = json!(TYPE_COMMAND);
    command
}

fn with(mut app: Value, fields: &Value) -> Value {
    for (name, value) in fields.as_object().unwrap() {
        app[name] = value.clone();
    }
    app
}

#[test]
fn each_language_is_a_type_that_loads_as_the_command_app_with_its_preset() {
    let temp = TempDir::new("language-types");
    let repo = shop(&temp);
    for language in LANGUAGES {
        let short = load(&temp, &repo, &[typed(language)]).unwrap();
        let long = load(&temp, &repo, &[as_command(&typed(language))]).unwrap();
        assert_eq!(short.apps, long.apps, "{language}");
        assert_eq!(short.hash, long.hash, "{language}: a branch that only says it the other way changes nothing");
        let app = &short.apps[0];
        assert_eq!(apptypes::language(app), Some(language));
        let command = app.command().unwrap();
        assert!(!command.run.is_empty() && !command.errors.is_empty() && command.frames.is_some(), "{command:?}");
    }
}

#[test]
fn what_an_app_of_a_languages_type_sets_itself_wins_as_it_does_for_a_command_app() {
    let temp = TempDir::new("language-overrides");
    let repo = shop(&temp);
    let own = json!({ "run": "serve --port {port}", "build": "make", "install": "make deps", "setup": "make tools",
                      "installFrom": ["deps.txt"], "ready": { "http": "/health" }, "watch": ["app/**"],
                      "errors": ["^BAD"], "warnings": ["^HMM"], "frames": "(?P<file>\\S+)@(?P<line>\\d+)",
                      "path": ["bin"], "tools": ["make"], "env": { "APP_ENV": "dev" }, "nerdIcon": "x" });
    for language in LANGUAGES {
        let app = with(typed(language), &own);
        let project = load(&temp, &repo, std::slice::from_ref(&app)).unwrap();
        assert_eq!(project.apps, load(&temp, &repo, &[as_command(&app)]).unwrap().apps, "{language}");
        let command = project.apps[0].command().unwrap();
        assert_eq!(command.run, ["serve", "--port", "{port}"]);
        assert_eq!(
            (command.build.as_slice(), command.install.join(" ")),
            (&["make".to_string()][..], "make deps".into())
        );
        assert_eq!((&command.ready, command.port), (&Ready::Http("/health".into()), Some(8000)));
        assert_eq!(
            (command.watch.as_slice(), command.errors.as_slice()),
            (&["app/**".into()][..], &["^BAD".into()][..])
        );
        assert_eq!((command.path.as_slice(), command.tools.as_slice()), (&["bin".into()][..], &["make".into()][..]));
        assert!(project.apps[0].env.contains(&("APP_ENV".into(), "dev".into())));
    }
}

#[test]
fn each_language_knows_its_servers_access_lines_and_an_app_can_say_its_own_or_none() {
    let temp = TempDir::new("language-requests");
    let repo = shop(&temp);
    let requests = |app: Value| load(&temp, &repo, &[app]).unwrap().apps[0].command().unwrap().requests.clone();
    let own = "(?P<method>[A-Z]+) (?P<path>/.*) (?P<status>[0-9]+)";
    for language in LANGUAGES {
        assert!(!requests(typed(language)).is_empty(), "{language}");
        assert_eq!(requests(with(typed(language), &json!({ "requests": [own] }))), [own]);
        assert!(requests(with(typed(language), &json!({ "requests": [] }))).is_empty());
    }
}

#[test]
fn a_request_pattern_that_cant_say_a_request_is_told_what_it_needs() {
    let temp = TempDir::new("language-requests-wrong");
    let repo = shop(&temp);
    let said = |requests: Value| error(&temp, &repo, with(typed(apptypes::GO), &json!({ "requests": requests })));
    assert!(said(json!(["(?P<path>x) ("])).contains("requests[0] must be a regular expression"));
    let missing = said(json!(["(?P<method>x) (?P<path>x) (?P<status>x)", "(?P<path>x)"]));
    assert!(missing.contains("requests[1] needs (?P<method>...) and (?P<status>...)"), "{missing}");
    assert!(said(json!("GET")).contains("requests must be a list of regular expressions"));
}

#[test]
fn a_profiles_own_preset_of_a_languages_name_is_what_its_type_uses() {
    let temp = TempDir::new("language-own-preset");
    let repo = shop(&temp);
    let mut data = profile(&[typed(apptypes::GO)]);
    data["presets"] = json!({ "go": { "run": "air" } });
    let mut file = found(&repo, &[]);
    file.path = repo.join("own.json");
    write(&file.path, &data.to_string());
    let project = resolve(&file, &dirs(&temp)).unwrap();
    assert_eq!(project.apps[0].command().unwrap().run, ["air"]);
}

#[test]
fn a_languages_type_reads_in_any_case_as_the_other_types_do() {
    let temp = TempDir::new("language-case");
    let repo = shop(&temp);
    let shouted = with(typed(apptypes::PYTHON), &json!({ "type": "Python" }));
    assert_eq!(
        load(&temp, &repo, &[shouted]).unwrap().apps,
        load(&temp, &repo, &[typed(apptypes::PYTHON)]).unwrap().apps
    );
}

#[test]
fn an_app_of_a_languages_type_says_what_it_needs_and_that_a_preset_is_for_command_apps() {
    let temp = TempDir::new("language-problems");
    let repo = shop(&temp);
    let nowhere = error(&temp, &repo, with(typed(apptypes::RUST), &json!({ "cwd": "python" })));
    assert!(
        nowhere.contains("apps[0] (rust).run is required: the rust preset has no run for this folder"),
        "{nowhere}"
    );
    let typo = error(&temp, &repo, with(typed(apptypes::GO), &json!({ "biuld": "make" })));
    assert!(typo.contains("biuld is not a profile field - did you mean build?"), "{typo}");
    let both = with(typed(apptypes::PYTHON), &json!({ "preset": "go" }));
    let said = error(&temp, &repo, both.clone());
    assert!(
        said.contains("apps[0] (python).preset is only for a command app: type 'python' is a preset already"),
        "{said}"
    );
    assert!(!schema_errors(&profile(&[both])).is_empty(), "the schema says so too");
}

#[test]
fn an_unknown_type_is_told_every_type_there_is() {
    let temp = TempDir::new("language-unknown");
    let repo = shop(&temp);
    let said = error(&temp, &repo, with(typed(apptypes::GO), &json!({ "type": "ruby", "run": "ruby app.rb" })));
    let types = "'dotnet', 'npm', 'python', 'go', 'rust', 'java', 'command' or 'compose'";
    assert!(said.contains(&format!("apps[0] (go).type must be {types} (it is 'ruby')")), "{said}");
}

#[test]
fn profile_check_passes_a_languages_type_and_suggests_it_for_a_command_app_in_its_folder() {
    let temp = TempDir::new("language-check");
    let repo = shop(&temp);
    for language in LANGUAGES {
        let (project, said) = problems(&found(&repo, &[typed(language)]), &dirs(&temp));
        assert!(project.is_some() && !said.iter().any(|problem| problem.at == "schema"), "{language}: {said:?}");
        assert!(!said.iter().any(|problem| problem.message.contains("looks like")), "{language}: {said:?}");
        let plain = with(typed(language), &json!({ "type": TYPE_COMMAND, "run": "serve" }));
        let (_, said) = problems(&found(&repo, &[plain]), &dirs(&temp));
        let suggested = format!("\"type\": \"{language}\" fills in");
        assert!(said.iter().any(|problem| problem.message.contains(&suggested)), "{language}: {said:?}");
    }
}

#[test]
fn the_schema_has_a_type_for_each_of_lazyrunners_presets_and_the_command_apps_fields_for_it() {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    let properties = |def: &str| schema["$defs"][def]["properties"].as_object().unwrap().clone();
    let (mut language, mut command) = (properties("languageApp"), properties("commandApp"));
    assert_eq!(language.remove("type").unwrap()["enum"], json!(preset::languages()));
    assert_eq!(preset::languages(), LANGUAGES);
    // The rest is a command app's, but the preset its type names already, and a run its folder may give.
    for only in ["preset", "type", "run"] {
        command.remove(only);
    }
    assert!(language.remove("run").is_some() && !language.contains_key("preset"));
    assert_eq!(language, command, "a field a command app gains is a language's too");
}
