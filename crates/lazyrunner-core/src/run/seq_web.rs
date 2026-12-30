//! Seq's web page: its address on this computer, and the filter that shows one request or one app on it, in Seq's own
//! filter language. The page takes a filter as `#/events?filter=`, as Seq's own apps link to it.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::openapi::encode;
use super::requests::Request;
use crate::json::{field_ci, read_text, text};
use crate::profile::{App, AppKind};

/// The port Seq's page and API have inside its container; its other one, 5341, only takes events in.
pub const CONTAINER_PORT: u16 = 80;
/// Where Seq says whether it's in service: 200, or 503 while it isn't.
pub const HEALTH: &str = "/health";
const EVENTS: &str = "/#/events";
/// A filter longer than this isn't sent: a browser or Seq may cut the address off, and half a filter is a wrong one.
const LONGEST: usize = 2000;

/// The properties ASP.NET Core and Serilog's request logging send, and Seq's own name for an event's trace.
const REQUEST_ID: &str = "RequestId";
const REQUEST_PATH: &str = "RequestPath";
const TRACE_ID: &str = "@TraceId";
/// The logger an event came from, which every .NET app's events have; and the app's name, which only an app that
/// adds it sends.
const SOURCE_CONTEXT: &str = "SourceContext";
const APPLICATION: &str = "Application";
/// Where an app's settings add a property to each event: `Serilog:Properties:Application`.
const PROPERTY_PATH: [&str; 3] = ["Serilog", "Properties", APPLICATION];
/// What separates a setting's parts in a variable's name.
const IN_VARIABLE: &str = "__";
/// The variables that say which `appsettings.<name>.json` an app reads over its `appsettings.json`.
const ENVIRONMENTS: [&str; 2] = ["ASPNETCORE_ENVIRONMENT", "DOTNET_ENVIRONMENT"];

/// Seq's address on this computer.
pub fn address(port: u16) -> String {
    format!("http://localhost:{port}")
}

/// Seq's events page, with only the events `filter` lets through; `None` for a filter too long to send.
pub fn events_page(port: u16, filter: Option<&str>) -> Option<String> {
    let page = format!("{}{EVENTS}", address(port));
    match filter {
        None => Some(page),
        Some(filter) if filter.len() > LONGEST => None,
        Some(filter) => Some(format!("{page}?filter={}", encode(filter))),
    }
}

/// A text as Seq's filters have it: in single quotes, one inside it doubled.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

fn equals(property: &str, value: &str) -> String {
    format!("{property} = {}", quoted(value))
}

/// The events of one request: by its RequestId, else its trace, else all to its path.
pub fn of_request(request: &Request) -> String {
    let known = |value: &Option<String>| value.clone().filter(|value| !value.is_empty());
    if let Some(id) = known(&request.request_id) {
        return equals(REQUEST_ID, &id);
    }
    if let Some(trace) = known(&request.trace) {
        return equals(TRACE_ID, &trace);
    }
    equals(REQUEST_PATH, request.path.split('?').next().unwrap_or_default())
}

/// The events of one .NET app: by the `Application` its settings add to them, else by its own loggers. `None` for
/// another app: nothing says what its events are called.
pub fn of_app(root: &Path, app: &App) -> Option<String> {
    let AppKind::Dotnet { project, .. } = &app.kind else { return None };
    if let Some(name) = application(root, app, project) {
        return Some(equals(APPLICATION, &name));
    }
    let namespace = root_namespace(&root.join(project))?;
    let under = quoted(&format!("{namespace}."));
    Some(format!("{} or StartsWith({SOURCE_CONTEXT}, {under})", equals(SOURCE_CONTEXT, &namespace)))
}

/// The `Application` property an app's settings add to its events: its variables' over its settings files'.
fn application(root: &Path, app: &App, project: &str) -> Option<String> {
    let launched = crate::apptypes::launch_profile(root, app).map(|(_, _, profile)| profile);
    let launched = launched.as_ref().and_then(|profile| profile["environmentVariables"].as_object());
    let variable = |name: &str| {
        let own = app.env.iter().find(|(own, _)| own.eq_ignore_ascii_case(name)).map(|(_, value)| value.clone());
        own.or_else(|| {
            let set = launched?.iter().find(|(own, _)| own.eq_ignore_ascii_case(name))?;
            Some(text(set.1))
        })
    };
    let folder = root.join(project).parent()?.to_path_buf();
    let environment = ENVIRONMENTS.iter().find_map(|name| variable(name));
    let over = environment.map(|name| format!("appsettings.{name}.json"));
    let files = over.into_iter().chain(["appsettings.json".to_string()]);
    variable(&PROPERTY_PATH.join(IN_VARIABLE))
        .or_else(|| files.into_iter().find_map(|file| property(&folder.join(file))))
        .filter(|name| !name.trim().is_empty())
}

/// The property as a settings file has it (comments allowed).
fn property(file: &Path) -> Option<String> {
    let settings: Value = serde_json::from_str(&super::secrets::strip_jsonc(&read_text(file).ok()?)).ok()?;
    let found = PROPERTY_PATH.iter().try_fold(&settings, |at, part| field_ci(at, part))?;
    found.as_str().map(str::to_string)
}

/// What a project's own loggers' names start with: its `RootNamespace`, else its file's name, as MSBuild has it.
fn root_namespace(project: &Path) -> Option<String> {
    static SAID: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"<RootNamespace>\s*([\w.]+)\s*</RootNamespace>").expect("a valid pattern"));
    let said = read_text(project).ok().and_then(|text| Some(SAID.captures(&text)?[1].to_string()));
    said.or_else(|| Some(project.file_stem()?.to_str()?.replace(' ', "_")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, write};

    fn request(id: Option<&str>, trace: Option<&str>, path: &str) -> Request {
        let mut requests = crate::run::requests::Requests::default();
        let finished = crate::run::requests::Finished {
            method: "GET".into(),
            path: path.into(),
            status: 200,
            request_id: id.map(str::to_string),
            trace: trace.map(str::to_string),
            ..Default::default()
        };
        requests.merge("orders", finished, jiff::ZonedDateTime::now());
        requests.items.back().unwrap().clone()
    }

    #[test]
    fn a_request_is_found_by_its_id_then_its_trace_then_its_path() {
        let found = |id, trace| of_request(&request(id, trace, "/api/orders/7?expand=lines"));
        assert_eq!(found(Some("0HN7:00000002"), Some("4bf9")), "RequestId = '0HN7:00000002'");
        assert_eq!(found(None, Some("4bf9")), "@TraceId = '4bf9'");
        assert_eq!(found(Some(""), None), "RequestPath = '/api/orders/7'", "Seq has the path without its query");
    }

    #[test]
    fn what_a_request_brings_stays_a_text_in_the_filter_and_in_the_address() {
        let filter = of_request(&request(None, None, "/x' or 1 = 1 or '&filter=#/<b>%27\"ž"));
        assert_eq!(filter, "RequestPath = '/x'' or 1 = 1 or ''&filter=#/<b>%27\"ž'");
        let page = events_page(5380, Some(&filter)).unwrap();
        let (before, value) = page.split_once("?filter=").unwrap();
        assert_eq!(before, "http://localhost:5380/#/events");
        assert!(value.chars().all(|c| c.is_ascii_alphanumeric() || "-_.~%".contains(c)), "{value}");
        assert!(value.starts_with("RequestPath%20%3D%20%27%2Fx%27%27%20or"), "{value}");
        assert!(value.contains("%2527") && value.ends_with("%C5%BE%27"), "a % is a %, and the last quote is there");
        assert_eq!(events_page(5380, None).unwrap(), "http://localhost:5380/#/events");
        assert_eq!(events_page(5380, Some(&"x".repeat(LONGEST + 1))), None, "never half a filter");
    }

    fn app(temp: &TempDir, app: &Value) -> App {
        let profile = serde_json::json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "watch": ["."],
            "apps": [app], "detect": { "anyFile": ["src"] } });
        let file = temp.join("shop.json");
        write(&file, &profile.to_string());
        let dirs = crate::profile::ProfileDirs { user: temp.join("user"), bundled: temp.join("bundled"), only: None };
        crate::profile::import(&file, &dirs).unwrap().apps.remove(0)
    }

    fn dotnet(temp: &TempDir, csproj: &str, env: &[(&str, &str)]) -> App {
        write(temp.join("src/Shop.Orders/Shop.Orders.csproj"), csproj);
        let env: serde_json::Map<String, Value> =
            env.iter().map(|(name, value)| (name.to_string(), Value::from(*value))).collect();
        app(
            temp,
            &serde_json::json!({
                "key": "orders", "name": "Orders", "type": "dotnet", "project": "src/Shop.Orders/Shop.Orders.csproj",
                "launchProfile": "Orders", "env": env
            }),
        )
    }

    #[test]
    fn a_dotnet_app_is_found_by_its_own_loggers_unless_its_settings_name_it() {
        let temp = TempDir::new("seq-web-app");
        let root = temp.path();
        let app = dotnet(&temp, "<Project />", &[]);
        let loggers = "SourceContext = 'Shop.Orders' or StartsWith(SourceContext, 'Shop.Orders.')";
        assert_eq!(of_app(root, &app).as_deref(), Some(loggers));
        let named = dotnet(&temp, "<Project><RootNamespace>Orders</RootNamespace></Project>", &[]);
        assert!(of_app(root, &named).unwrap().starts_with("SourceContext = 'Orders' or"));

        let folder = temp.join("src/Shop.Orders");
        let base =
            "{ // what every event says\n \"Serilog\": { \"Properties\": { \"Application\": \"Jo's orders\" } } }";
        write(folder.join("appsettings.json"), base);
        assert_eq!(of_app(root, &app).as_deref(), Some("Application = 'Jo''s orders'"));
        write(folder.join("appsettings.Test.json"), r#"{"serilog":{"properties":{"application":"Orders (test)"}}}"#);
        let launch = r#"{"profiles":{"Orders":{"environmentVariables":{"ASPNETCORE_ENVIRONMENT":"Test"}}}}"#;
        write(folder.join("Properties/launchSettings.json"), launch);
        assert_eq!(of_app(root, &app).as_deref(), Some("Application = 'Orders (test)'"));
        let own = dotnet(&temp, "<Project />", &[("Serilog__Properties__Application", "Mine")]);
        assert_eq!(of_app(root, &own).as_deref(), Some("Application = 'Mine'"));
    }

    #[test]
    fn nothing_says_what_another_apps_events_are_called() {
        let temp = TempDir::new("seq-web-other");
        let web =
            app(&temp, &serde_json::json!({ "key": "web", "name": "Web", "type": "command", "run": "node web.js" }));
        assert_eq!(of_app(temp.path(), &web), None);
    }
}
