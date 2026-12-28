//! A language as an app's type (#108): `"type": "python"`, `"go"`, `"rust"` or `"java"` is a command app with that
//! language's preset - loaded, checked and described as one, with everything it sets itself still winning.

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{Value, json};

use super::load::resolve;
use super::*;
use crate::apptypes;
use crate::output::Hue;
use crate::profiletools::{SCHEMA, problems, schema_errors};
use crate::run::app::AppState;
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

/// What the lines of a language's app are coloured, and how many errors they count as.
fn read(language: &str, lines: &[&str]) -> (Vec<Hue>, u64) {
    let temp = TempDir::new("language-lines");
    let repo = shop(&temp);
    let app = load(&temp, &repo, &[typed(language)]).unwrap().apps.remove(0);
    let mut state = AppState::new(language);
    for line in lines {
        state.receive(&app, line, Instant::now());
    }
    let mut hues: Vec<Hue> = state.output.newest_first(0).filter_map(|line| line.hue).collect();
    hues.reverse();
    (hues, state.errors)
}

#[test]
fn a_stack_counts_by_its_exception_not_by_the_words_in_its_frames() {
    let (red, gray) = (Hue::Red, Hue::Gray);
    let python = [
        ("ERROR:    Exception in ASGI application", red),
        ("Traceback (most recent call last):", gray),
        ("  File \"/app/.venv/starlette/middleware/errors.py\", line 164, in __call__", gray),
        ("    raise error", gray),
        ("  File \"/app/main.py\", line 50, in quote", gray),
        ("ValueError: a price of 0.00 can't be quoted", red),
        ("    error: indented, but of no stack", red),
    ];
    let java = [
        ("java.lang.IllegalStateException: no price rule", red),
        ("\tat com.shop.ErrorHandler.handle(ErrorHandler.java:42)", gray),
        ("[ERROR] Failed to execute goal", red),
    ];
    for (language, printed) in [(apptypes::PYTHON, &python[..]), (apptypes::JAVA, &java[..])] {
        let (lines, expected): (Vec<&str>, Vec<Hue>) = printed.iter().copied().unzip();
        let errors = expected.iter().filter(|&&hue| hue == red).count() as u64;
        assert_eq!(read(language, &lines), (expected, errors), "{language}");
    }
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

fn audit_of(temp: &TempDir, repo: &Path, app: Value) -> Option<Audit> {
    load(temp, repo, &[app]).unwrap().apps[0].command().unwrap().audit.clone()
}

/// What an audit's halves run, and what they print.
fn tools(audit: &Audit) -> [(String, &'static str); 2] {
    [&audit.vulnerable, &audit.outdated].map(|tool| {
        let tool = tool.as_ref().unwrap();
        (tool.run.join(" "), tool.format.name())
    })
}

#[test]
fn each_language_has_an_audit_that_says_how_to_get_its_tool_and_to_fix_what_it_finds() {
    let temp = TempDir::new("language-audit");
    let repo = shop(&temp);
    let audits = LANGUAGES.map(|language| (language, audit_of(&temp, &repo, typed(language))));
    for (language, audit) in audits {
        let audit = audit.unwrap();
        let formats = tools(&audit).map(|(_, format)| format);
        let expected = match language {
            apptypes::PYTHON => ["pip-audit", "pip-list"],
            apptypes::GO => ["govulncheck", "go-list"],
            apptypes::JAVA => ["osv-scanner", "maven"],
            _ => ["cargo-audit", "cargo-outdated"],
        };
        assert_eq!(formats, expected, "{language}");
        // No command changes a Java app's build files: its fix is said.
        let fixes = audit.fix.first().map(|command| command.join(" ")).or(audit.change);
        assert!(fixes.is_some_and(|fix| fix.contains(AUDIT_PACKAGE)), "{language}");
        let get = audit.vulnerable.unwrap().get;
        assert!(get.is_some_and(|get| get.contains("install")), "{language}: how to get it");
    }
}

#[test]
fn a_python_app_with_a_uv_lock_is_audited_by_uv_which_keeps_its_lock() {
    let temp = TempDir::new("language-audit-uv");
    let repo = shop(&temp);
    write(repo.join("python/uv.lock"), "");
    let audit = audit_of(&temp, &repo, typed(apptypes::PYTHON)).unwrap();
    let ran = tools(&audit);
    assert_eq!(ran[0], ("uv audit --frozen --output-format json".into(), "uv-audit"));
    assert_eq!(ran[1], ("uv pip list --outdated --format json".into(), "pip-list"));
    assert_eq!(audit.fix[1], ["uv", "sync"]);
}

#[test]
fn a_java_app_is_audited_by_its_own_build_tool_its_wrapper_first() {
    let temp = TempDir::new("language-audit-java");
    let repo = shop(&temp);
    let lists = |file: &str| {
        write(repo.join("java").join(file), "");
        let app = with(typed(apptypes::JAVA), &json!({ "run": "java -jar shop.jar" }));
        let project = load(&temp, &repo, &[app]).unwrap();
        let audit = project.apps[0].command().unwrap().audit.clone().unwrap();
        assert!(audit.looks_up_listed() && audit.fix.is_empty(), "{file}");
        let [vulnerable, (outdated, format)] = tools(&audit);
        assert_eq!(vulnerable.0, "osv-scanner scan source --format json --lockfile {packages}");
        (outdated.split(' ').next().unwrap().to_string(), format)
    };
    assert_eq!(lists("App.java"), ("mvn".into(), "maven"));
    assert_eq!(lists("mvnw"), ("./mvnw".into(), "maven"));
    std::fs::rename(repo.join("java"), repo.join("maven")).unwrap();
    assert_eq!(lists("build.gradle.kts"), ("gradle".into(), "gradle"));
    assert_eq!(lists("gradlew"), ("./gradlew".into(), "gradle"));
}

#[test]
fn a_java_app_with_its_builds_wrapper_needs_no_maven_or_gradle_installed() {
    let temp = TempDir::new("language-java-wrapper");
    let repo = shop(&temp);
    let java = || with(typed(apptypes::JAVA), &json!({ "run": "java -jar shop.jar" }));
    let folder = repo.join("java");
    let needs = || load(&temp, &repo, &[java()]).unwrap().apps[0].command().unwrap().tools.clone();
    for (build, tool, wrapper) in [("pom.xml", "mvn", "mvnw"), ("build.gradle", "gradle", "gradlew")] {
        write(folder.join(build), "");
        assert_eq!(needs(), ["java", tool]);
        write(folder.join(wrapper), "");
        assert_eq!(needs(), ["java"], "{wrapper} fetches its own");
        std::fs::remove_file(folder.join(build)).unwrap();
        std::fs::remove_file(folder.join(wrapper)).unwrap();
    }
}

#[test]
fn an_apps_own_audit_wins_over_its_presets_and_false_is_none() {
    let temp = TempDir::new("language-audit-own");
    let repo = shop(&temp);
    let own = json!({ "outdated": { "run": ["make", "outdated"], "format": "go-list" } });
    for language in LANGUAGES {
        let audit = audit_of(&temp, &repo, with(typed(language), &json!({ "audit": own }))).unwrap();
        assert_eq!((audit.vulnerable, audit.fix), (None, Vec::<Vec<String>>::new()), "whole, not merged");
        assert_eq!(audit.outdated.unwrap().run, ["make", "outdated"]);
        assert_eq!(audit_of(&temp, &repo, with(typed(language), &json!({ "audit": false }))), None);
        let app = with(typed(language), &json!({ "audit": own }));
        assert_eq!(schema_errors(&profile(&[app])), Vec::<String>::new());
    }
    assert_eq!(schema_errors(&profile(&[with(typed(apptypes::GO), &json!({ "audit": false }))])), Vec::<String>::new());
}

#[test]
fn an_audit_that_cant_work_is_told_what_it_needs() {
    let temp = TempDir::new("language-audit-wrong");
    let repo = shop(&temp);
    let app = |audit: &Value| with(typed(apptypes::GO), &json!({ "audit": audit }));
    let tool = json!({ "run": "govulncheck -json ./...", "format": "govulncheck" });
    for (audit, expected) in [
        (json!(true), "audit must be an object"),
        (json!({}), "audit needs vulnerable or outdated"),
        (json!({ "vulnerable": "govulncheck" }), "audit.vulnerable must be an object"),
        (json!({ "vulnerable": { "run": "", "format": "govulncheck" } }), "audit.vulnerable.run must be a command"),
        (
            json!({ "vulnerable": { "run": "x", "format": "go-list" } }),
            "audit.vulnerable.format must be 'pip-audit', 'uv-audit', 'govulncheck', 'cargo-audit' or 'osv-scanner'",
        ),
        (
            json!({ "outdated": { "run": "x" } }),
            "audit.outdated.format must be 'pip-list', 'go-list', 'cargo-outdated', 'maven' or 'gradle'",
        ),
        (
            json!({ "vulnerable": { "run": "osv {packages}", "format": "osv-scanner" } }),
            "audit.vulnerable.run says {packages}, the packages that outdated lists: that one's format must be 'maven' or \
             'gradle'",
        ),
        (json!({ "vulnerable": tool, "change": "edit it" }), "audit.change must be text that says {package}"),
        (json!({ "vulnerable": tool, "fix": "go get" }), "audit.fix must be a list of commands"),
        (json!({ "vulnerable": tool, "fix": ["go mod tidy"] }), "audit.fix must say {package}"),
        (json!({ "vulnerable": tool, "fixes": [] }), "fixes is not a profile field - did you mean fix?"),
    ] {
        let said = error(&temp, &repo, app(&audit));
        assert!(said.contains(expected), "{audit}: {said}");
    }
}

#[test]
fn the_trust_question_says_what_an_audit_runs() {
    let temp = TempDir::new("language-audit-trust");
    let repo = shop(&temp);
    let said = trust::summary(&load(&temp, &repo, &[typed(apptypes::GO)]).unwrap()).join("\n");
    let expected = "audited with govulncheck -json ./... and go list -mod=readonly -m -u -json all";
    assert!(said.contains(expected), "{said}");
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
