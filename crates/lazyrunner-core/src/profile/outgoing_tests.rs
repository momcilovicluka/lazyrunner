use serde_json::json;

use super::super::check::validate;
use super::super::preset;
use super::*;
use crate::profiletools::schema_errors;

fn profile(fields: &Value) -> Value {
    let mut app = json!({ "key": "cart", "name": "Cart", "type": "command", "run": "serve" });
    app.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "detect": { "anyFile": ["shop.md"] }, "watch": ["."],
            "apps": [app] })
}

#[test]
fn an_apps_calls_and_database_are_checked_as_the_schema_does() {
    for good in [
        json!({ "calls": false, "database": false }),
        json!({ "calls": { "log": ["(?P<method>[A-Z]+) (?P<url>\\S+) (?P<status>\\d+)", "done (?P<status>\\d+)"] } }),
        json!({ "calls": { "turnOn": { "httpx": "logging.basicConfig(level=logging.INFO)" } } }),
        json!({ "database": { "drivers": ["psycopg", { "name": "django", "anyFileContains": { "settings.py": "postgres" } }],
                              "log": ["^SQL "], "turnOn": { "psycopg": "SQL_LOG=1" } } }),
    ] {
        let profile = profile(&good);
        assert_eq!(validate(&profile, true), Vec::<String>::new(), "{good}");
        assert_eq!(schema_errors(&profile), Vec::<String>::new(), "{good}");
    }
    for (bad, says) in [
        (json!({ "calls": true }), "calls must be false, or an object with \"log\" or \"turnOn\""),
        (json!({ "calls": ["(?P<url>x)"] }), "calls must be false, or an object"),
        (json!({ "calls": { "log": "x" } }), "calls.log must be a list"),
        (json!({ "calls": { "logs": [] } }), "did you mean log?"),
        (json!({ "calls": { "turnOn": ["httpx"] } }), "calls.turnOn must name libraries"),
        (json!({ "database": { "drivers": "psycopg" } }), "database.drivers must be a list of packages"),
        (json!({ "database": { "drivers": [{ "names": "django" }] } }), "database.drivers[0] must be a package's name"),
        (
            json!({ "database": { "drivers": [{ "name": "django", "anyFileContains": ["x"] }] } }),
            "anyFileContains must name files",
        ),
    ] {
        let profile = profile(&bad);
        let problems = validate(&profile, true);
        assert!(problems.iter().any(|problem| problem.contains(says)), "{bad}: {problems:?}");
        assert!(!schema_errors(&profile).is_empty(), "{bad}: the schema says so too");
    }
    for (bad, says) in [
        (json!({ "calls": { "log": ["("] } }), "calls.log[0] must be a regular expression"),
        (json!({ "calls": { "log": ["(?P<method>[A-Z]+)"] } }), "calls.log[0] needs a (?P<url>...)"),
        (json!({ "database": { "log": ["("] } }), "database.log[0] must be a regular expression"),
    ] {
        let problems = validate(&profile(&bad), true);
        assert!(problems.iter().any(|problem| problem.contains(says)), "{bad}: {problems:?}");
    }
}

#[test]
fn every_language_says_how_its_clients_log_and_what_its_drivers_are() {
    for preset in preset::bundled() {
        let id = text(field(&preset, "id"));
        let (calls, database) = (log(field(&preset, CALLS)), database(field(&preset, DATABASE)));
        for log in [&calls, &database.sql] {
            assert!(!log.lines.is_empty() && !log.turn_on.is_empty(), "{id}");
        }
        assert!(!database.drivers.is_empty(), "{id}");
        let mut problems = Vec::new();
        check(&preset, &id, &mut problems);
        assert_eq!(problems, Vec::<String>::new());
    }
}

#[test]
fn an_app_can_have_drivers_of_its_own_and_keep_its_languages_log() {
    let preset = json!({ "id": "x", "database": { "drivers": ["psycopg"], "log": ["^SQL "] } });
    let filled = preset::apply(&json!({ "database": { "drivers": ["shopdb"] } }), &preset, None);
    let database = database(field(&filled, DATABASE));
    assert_eq!(database.drivers, [Driver { name: "shopdb".into(), any_file_contains: Vec::new() }]);
    assert_eq!(database.sql.lines, ["^SQL "]);
}
