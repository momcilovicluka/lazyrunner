use serde_json::json;

use super::*;
use crate::profile::{ProfileDirs, Project, change, import, trust};
use crate::profiletools::{Severity, checkout_problems, schema_errors};
use crate::testing::TempDir;

fn profile(services: Value) -> Value {
    json!({
        "schemaVersion": 1, "id": "shop", "name": "Shop", "detect": { "anyFile": ["shop.sln"] }, "watch": ["."],
        "apps": [{ "key": "web", "name": "Web", "type": "command", "run": "node web.js", "port": 6379,
                   "dependsOn": ["devservices"] }],
        "services": services
    })
}

fn validate(data: &Value) -> Vec<String> {
    crate::profile::check::validate(data, false)
}

fn loaded(temp: &TempDir, data: &Value) -> Project {
    let file = temp.join("profile.json");
    crate::config::write(&file, data).unwrap();
    let dirs = ProfileDirs { user: temp.join("profiles"), bundled: temp.join("bundled"), only: Some(file.clone()) };
    import(&file, &dirs).unwrap()
}

/// `project` as lazyrunner runs it, from its state folder.
fn placed(mut project: Project, own_dir: &Path) -> Project {
    place(&mut project.apps, own_dir);
    project
}

fn all() -> Vec<Service> {
    RECIPES.iter().map(|recipe| Service::parse(recipe.name).unwrap()).collect()
}

#[test]
fn the_services_are_one_compose_app_after_the_profiles_own() {
    let temp = TempDir::new("services-app");
    let project = loaded(&temp, &profile(json!(["seq", "redis:6380"])));
    let keys: Vec<&str> = project.apps.iter().map(|app| app.key.as_str()).collect();
    assert_eq!(keys, ["web", KEY]);
    let command = project.apps[1].command().unwrap();
    assert_eq!(command.run.join(" "), "docker compose --ansi never -f compose.yaml up seq redis");
    assert_eq!(command.ready, crate::profile::Ready::Services);
    let services = &command.compose.as_ref().unwrap().built_in;
    assert_eq!(services[0].said_ports(), ":5341 events · :5380 UI");
    assert_eq!(services[1].ports(), [6380]);
    assert_eq!(project.apps[1].env, [("COMPOSE_PROJECT_NAME".to_string(), "lazyrunner-shop".to_string())]);
}

#[test]
fn without_services_theres_no_app_and_no_file() {
    let temp = TempDir::new("services-none");
    for none in [json!([]), Value::Null] {
        let mut data = profile(none.clone());
        data["apps"][0].as_object_mut().unwrap().remove("dependsOn");
        if none.is_null() {
            data.as_object_mut().unwrap().remove(FIELD);
        }
        let project = placed(loaded(&temp, &data), &temp.join("state"));
        assert_eq!(project.apps.len(), 1, "{none}");
        write(&project.id, &project.apps, &temp.join("state")).unwrap();
        assert!(!temp.join("state").exists(), "{none}");
    }
}

#[test]
fn a_port_moves_the_services_others_by_as_much() {
    assert_eq!(Service::parse("azurite:11000").unwrap().ports(), [11000, 11001, 11002]);
    assert_eq!(Service::parse("seq:6341").unwrap().ports(), [6341, 6380]);
    for (entry, why) in [
        ("mongo", "isn't a service lazyrunner has: seq, azurite, aspire, sqlserver, redis or postgres"),
        ("redis:", "must end in a port number, e.g. redis:6380"),
        ("redis:0", "must end in a port number"),
        ("redis:70000", "must end in a port number"),
        ("azurite:65535", "leaves no room for its other ports"),
    ] {
        let said = Service::parse(entry).unwrap_err();
        assert!(said.contains(why), "{entry}: {said}");
    }
}

#[test]
fn what_is_wrong_with_the_services_is_said_and_the_schema_rejects_what_it_can() {
    for (services, why, in_schema) in [
        (json!("seq"), "services must be a list of services", true),
        (json!([5]), "services must be a list of services", true),
        (json!(["mongo"]), "services[0] 'mongo' isn't a service lazyrunner has", true),
        (json!(["redis:x"]), "services[0] 'redis:x' must end in a port number", true),
        (json!(["seq", "seq:6341"]), "services[1] 'seq' is listed twice", false),
        (json!(["postgres:6379", "redis"]), "services[1] 'redis' and 'postgres' both use port 6379", false),
    ] {
        let data = profile(services.clone());
        let said = validate(&data).join("\n");
        assert!(said.contains(why), "{services}: {said}");
        assert_eq!(!schema_errors(&data).is_empty(), in_schema, "{services}");
    }
    for recipe in &RECIPES {
        let data = profile(json!([format!("{}:20000", recipe.name)]));
        assert_eq!((validate(&data), schema_errors(&data)), (Vec::new(), Vec::new()), "{}", recipe.name);
    }
}

#[test]
fn an_app_of_the_profiles_cant_have_the_services_key() {
    let mut data = profile(json!(["seq"]));
    data["apps"][0] = json!({ "key": KEY, "name": "Mine", "type": "compose" });
    let said = validate(&data).join("\n");
    assert!(said.contains("devservices is the key of the profile's \"services\""), "{said}");
    data.as_object_mut().unwrap().remove(FIELD);
    assert!(validate(&data).is_empty(), "without services it's any other key");
}

#[test]
fn the_compose_file_publishes_on_this_computer_only_and_says_each_licence() {
    let yaml = compose_file("Shop", &all());
    assert!(yaml.contains("name: \"lazyrunner-shop\"\n"), "{yaml}");
    for recipe in &RECIPES {
        assert!(yaml.contains(&format!("  # Licence: {}\n  {}:\n", recipe.licence, recipe.name)), "{yaml}");
    }
    let published: Vec<&str> = yaml.lines().skip_while(|line| !line.contains("ports:")).collect();
    let ports = published.iter().filter(|line| line.contains("- \"") && !line.contains(":/")).copied();
    assert!(ports.clone().count() == 11 && ports.clone().all(|line| line.contains("\"127.0.0.1:")), "{yaml}");
    assert_eq!(yaml.matches("mem_limit").count(), 1, "Seq's alone: SQL Server's memory isn't capped");
    assert!(yaml.contains(r#"-P \"$$MSSQL_SA_PASSWORD\" -Q \"SELECT 1\""#), "the container's own variable: {yaml}");
}

#[test]
fn one_services_file_is_as_written_here() {
    let redis = [Service::parse("redis:6380").unwrap()];
    let expected = "\
# Made by lazyrunner from the profile's \"services\", and written again when that changes: edit it there.
name: \"lazyrunner-shop\"
services:
  # Licence: RSALv2, SSPLv1 or AGPLv3, as you choose
  redis:
    image: \"redis:8-alpine\"
    ports:
      - \"127.0.0.1:6380:6379\"
    volumes:
      - \"redis:/data\"
    healthcheck:
      test: [\"CMD-SHELL\", \"redis-cli ping | grep PONG\"]
      interval: 5s
      timeout: 5s
      retries: 5
      start_period: 60s
volumes:
  redis: {}
";
    assert_eq!(compose_file("shop", &redis), expected);
}

#[test]
fn the_file_is_written_where_the_app_runs_and_again_when_the_services_change() {
    let temp = TempDir::new("services-file");
    let own = temp.join("state");
    let write_for = |services: Value| {
        let project = placed(loaded(&temp, &profile(services)), &own);
        write(&project.id, &project.apps, &own).unwrap();
        let folder = temp.join("repo").join(&project.apps[1].command().unwrap().cwd);
        std::fs::read_to_string(folder.join(FILE)).unwrap()
    };
    assert!(write_for(json!(["redis"])).contains("127.0.0.1:6379:6379"));
    let changed = write_for(json!(["redis:6400", "aspire"]));
    assert!(changed.contains("127.0.0.1:6400:6379") && changed.contains("aspire:"), "{changed}");
    let replaced = std::fs::read_to_string(own.join(FOLDER).join(REPLACED)).unwrap();
    assert!(replaced.contains("127.0.0.1:6379:6379"), "what ran before can still be stopped: {replaced}");
    write_for(json!(["redis:6400", "aspire"]));
    assert_eq!(std::fs::read_to_string(own.join(FOLDER).join(REPLACED)).unwrap(), replaced, "nothing changed");
}

#[test]
fn a_branch_that_changes_another_app_doesnt_say_the_services_changed() {
    let temp = TempDir::new("services-change");
    let running = placed(loaded(&temp, &profile(json!(["redis"]))), &temp.join("state"));
    let active = ["web", KEY];
    let said = |services: Value| {
        let mut data = profile(services);
        data["apps"][0]["name"] = json!("Site");
        let now = loaded(&temp, &data);
        change::describe(&running, &active, Ok(Some(&now)), true).unwrap().text
    };
    let renamed = said(json!(["redis"]));
    assert!(renamed.contains("~ Site") && !renamed.contains("Dev services"), "{renamed}");
    let moved = said(json!(["redis:6400"]));
    assert!(moved.contains("~ Site, ~ Dev services"), "{moved}");
}

#[test]
fn trusting_a_profile_says_which_images_it_runs_and_whose_terms_it_accepts() {
    let temp = TempDir::new("services-trust");
    let project = loaded(&temp, &profile(json!(["seq", "redis"])));
    let line = trust::summary(&project).pop().unwrap();
    assert_eq!(line, "  Dev services: datalust/seq:2026, redis:8-alpine in containers, accepting the terms of seq");
}

#[test]
fn a_check_says_a_port_an_app_wants_too_and_asks_for_no_compose_file() {
    let temp = TempDir::new("services-check");
    crate::testing::write(temp.join("shop.sln"), "");
    let project = loaded(&temp, &profile(json!(["seq", "redis"])));
    let problems = checkout_problems(&project, &temp.join("."));
    let said = |text: &str| problems.iter().any(|problem| problem.message.contains(text));
    assert!(said("Web and Dev services both use port 6379"), "{problems:?}");
    assert!(!said("compose.yaml doesn't exist"), "{problems:?}");
    let terms = problems.iter().find(|problem| problem.message.contains("Seq's EULA")).unwrap();
    assert_eq!((terms.level, terms.at.as_str()), (Severity::Info, "services"));
}

#[test]
fn an_installed_seq_is_an_app_of_its_own_beside_the_containers() {
    let temp = TempDir::new("services-installed");
    let mut data = profile(json!(["redis:6400", "seq:installed"]));
    data["apps"][0]["dependsOn"] = json!([KEY, INSTALLED_KEY]);
    assert_eq!((validate(&data), schema_errors(&data)), (Vec::new(), Vec::new()));
    let project = loaded(&temp, &data);
    let keys: Vec<&str> = project.apps.iter().map(|app| app.key.as_str()).collect();
    assert_eq!(keys, ["web", KEY, INSTALLED_KEY]);
    assert!(is_installed(&project.apps[2]) && !is_theirs(&project.apps[2]) && !is_installed(&project.apps[1]));
    assert!(!file_of("shop", &project.apps[1]).unwrap().contains("seq"));
    assert_eq!(
        trust::summary(&project).pop().unwrap(),
        "  Seq: the Windows service of the Seq installed here, started when it isn't running"
    );

    data["services"] = json!(["seq:installed"]);
    data["apps"][0]["dependsOn"] = json!([INSTALLED_KEY]);
    assert!(validate(&data).is_empty());
    let alone = loaded(&temp, &data);
    assert_eq!(alone.apps.len(), 2, "no containers");
    assert!(alone.apps.iter().all(|app| file_of("shop", app).is_none()));
}

#[test]
fn an_installed_seq_is_listed_once_and_its_key_is_its_own() {
    for twice in [
        json!(["seq", "seq:installed"]),
        json!(["seq:installed", "seq:6341"]),
        json!(["seq:installed", "seq:installed"]),
    ] {
        let said = validate(&profile(twice.clone())).join("\n");
        assert!(said.contains("services[1] 'seq' is listed twice"), "{twice}: {said}");
    }
    let mut data = profile(json!(["seq:installed", "redis"]));
    data["apps"][0]["key"] = json!(INSTALLED_KEY);
    let said = validate(&data).join("\n");
    assert!(said.contains("seq is the key of the profile's \"services\""), "{said}");
    let said = validate(&profile(json!(["redis:installed"]))).join("\n");
    assert!(said.contains("must end in a port number"), "{said}");
}
