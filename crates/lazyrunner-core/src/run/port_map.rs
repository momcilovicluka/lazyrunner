//! The port map (#36): in a slot every app's port moves ([`crate::run::slots`]), and the calls between the apps follow
//! it. Every app of the slot gets the same map, `LAZYRUNNER_PORT_MAP=localhost:5000=wt1.localhost:5100,...`, which four
//! layers read:
//! 1. config - a .NET app's `appsettings*.json` and an npm app's `.env*` naming another app's `localhost:<port>` get an
//!    environment override with the moved one - a .NET setting naming an API on 127.0.0.1, which works with or
//!    without the hooks (`Services__Orders__BaseUrl=http://127.0.0.1:5100`), one naming a page and every `.env*` one on
//!    the slot's host, which a browser follows (`http://wt1.localhost:4300`); an npm app's
//!    `environment*.ts` can't be overridden, so it's only named, for the layers below;
//! 2. a .NET app's own calls - lazyrunner's hosting startup rewrites every `IHttpClientFactory` client's requests;
//! 3. Node - the call hook rewrites http, https and fetch (a dev server's proxy, server-side rendering);
//! 4. the browser - the script the call hook puts in a dev server's pages rewrites fetch, XHR, WebSocket and
//!    EventSource, so a page calling `http://localhost:5000` calls `http://wt1.localhost:5100`.
//!
//! The servers' layers send a moved call to 127.0.0.1 on its moved port (Node and .NET don't resolve `*.localhost`).
//! A CORS list in config is left as it is: the hosting startup turns a moved page's `Origin` back into the main
//! checkout's before the app's CORS reads it. This module is the config layer's scan - pure functions of the files'
//! text - and the OIDC sign-in a slot would need registered.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

/// The variable every app of a slot gets the map in.
pub const ENV: &str = "LAZYRUNNER_PORT_MAP";
/// A config key with one of these in its path is a CORS list: the hosting startup translates origins for it.
const CORS_WORDS: [&str; 2] = ["cors", "origin"];
/// Kestrel's own section: an address it listens on is moved onto 127.0.0.1, which it can bind.
const KESTREL: &str = "Kestrel";
/// What joins a .NET config key's path in an environment variable's name.
const SEPARATOR: &str = "__";
/// Where OIDC's sign-in comes back when the app doesn't say (`CallbackPath`).
pub const OIDC_CALLBACK: &str = "/signin-oidc";
/// The keys that say a section configures an OIDC sign-in: an authority (or Entra's instance) and a client id.
const OIDC_AUTHORITY: [&str; 2] = ["Authority", "Instance"];
const OIDC_CLIENT: &str = "ClientId";
const OIDC_CALLBACK_KEY: &str = "CallbackPath";

/// A port on this machine in a value: `localhost:5000`, `127.0.0.1:5000`, `[::1]:5000`.
static LOCAL_PORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\blocalhost|\b127\.0\.0\.1|\[::1\]):(?P<port>\d{2,5})\b").expect("a valid pattern")
});
/// A line of an `.env` file: its name and its value.
static ENV_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:export\s+)?(?P<name>[A-Za-z_][A-Za-z0-9_]*)\s*=\s*(?P<value>.*?)\s*$").expect("a valid pattern")
});

/// A slot's moves: its host, and each app port's moved one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PortMap {
    pub host: String,
    pub moves: Vec<(u16, u16)>,
    /// The ports a browser opens (the frontends'): a setting naming one keeps the slot's host.
    pub pages: Vec<u16>,
}

impl PortMap {
    /// Whether nothing moves.
    pub fn is_empty(&self) -> bool {
        self.moves.is_empty()
    }

    /// The map as the apps get it: `localhost:5000=wt1.localhost:5100,...`.
    pub fn env_value(&self) -> String {
        let pairs: Vec<String> =
            self.moves.iter().map(|(from, to)| format!("localhost:{from}={}:{to}", self.host)).collect();
        pairs.join(",")
    }

    /// Where `port` moved, when it's an app's.
    pub fn to(&self, port: u16) -> Option<u16> {
        self.moves.iter().find(|(from, _)| *from == port).map(|(_, to)| *to)
    }

    /// `text` with each app port on this machine it names moved to the slot's host and port; none when it names none.
    pub fn rewrite(&self, text: &str) -> Option<String> {
        self.rewrite_onto(text, &self.host)
    }

    /// `text` with each app port it names moved onto `host`.
    fn rewrite_onto(&self, text: &str, host: &str) -> Option<String> {
        self.rewrite_by(text, |_| host)
    }

    /// `text` with each app port it names moved onto the host `host_for` picks for that port.
    fn rewrite_by<'a>(&'a self, text: &str, host_for: impl Fn(u16) -> &'a str) -> Option<String> {
        let mut moved = false;
        let rewritten = LOCAL_PORT.replace_all(text, |found: &regex::Captures| {
            let port = found["port"].parse().ok();
            match port.and_then(|port| self.to(port).map(|to| (port, to))) {
                Some((from, to)) => {
                    moved = true;
                    format!("{}:{to}", host_for(from))
                }
                None => found[0].to_string(),
            }
        });
        moved.then(|| rewritten.into_owned())
    }

    /// The app ports `text` names that move, in the order it names them.
    pub fn mentions(&self, text: &str) -> Vec<u16> {
        let mut found: Vec<u16> = Vec::new();
        for port in LOCAL_PORT.captures_iter(text).filter_map(|found| found["port"].parse().ok()) {
            if self.to(port).is_some() && !found.contains(&port) {
                found.push(port);
            }
        }
        found
    }
}

/// The environment overrides that move a .NET app's settings (one `appsettings*.json`): each string naming an app port,
/// by its key's path joined with `__`. A CORS list is left as it is; an address in Kestrel's section, or one naming an
/// API (a server-side call), moves onto 127.0.0.1; one naming a page keeps the slot's host, for the browser.
pub fn dotnet_overrides(settings: &Value, map: &PortMap) -> Vec<(String, String)> {
    let mut found = Vec::new();
    walk(settings, &mut Vec::new(), &mut |path, text| {
        let joined = path.join(SEPARATOR);
        let lower = joined.to_lowercase();
        if CORS_WORDS.iter().any(|word| lower.contains(word)) {
            return;
        }
        let kestrel = path.first().is_some_and(|first| first.eq_ignore_ascii_case(KESTREL));
        let host_for = |port: u16| {
            if !kestrel && map.pages.contains(&port) { map.host.as_str() } else { crate::run::slots::BIND_HOST }
        };
        if let Some(moved) = map.rewrite_by(text, host_for) {
            found.push((joined, moved));
        }
    });
    found
}

/// Each string in `value` with its key's path.
fn walk(value: &Value, path: &mut Vec<String>, each: &mut dyn FnMut(&[String], &str)) {
    match value {
        Value::String(text) => each(path, text),
        Value::Object(map) => {
            for (key, inner) in map {
                path.push(key.clone());
                walk(inner, path, each);
                path.pop();
            }
        }
        Value::Array(items) => {
            for (index, inner) in items.iter().enumerate() {
                path.push(index.to_string());
                walk(inner, path, each);
                path.pop();
            }
        }
        _ => {}
    }
}

/// The environment overrides that move an npm app's `.env` file: each variable whose value names an app port. A
/// variable set when the dev server starts wins over its `.env` files (Vite, Create React App, Next).
pub fn env_file_overrides(text: &str, map: &PortMap) -> Vec<(String, String)> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| ENV_LINE.captures(line))
        .filter_map(|found| {
            let value = unquoted(&found["value"]);
            Some((found["name"].to_string(), map.rewrite(value)?))
        })
        .collect()
}

/// A value without the quotes around it.
fn unquoted(value: &str) -> &str {
    ['"', '\''].iter().find_map(|quote| value.strip_prefix(*quote)?.strip_suffix(*quote)).unwrap_or(value)
}

/// Where each OIDC sign-in a .NET app's settings configure comes back: its `CallbackPath`, else `/signin-oidc`.
pub fn oidc_callbacks(settings: &Value) -> Vec<String> {
    let mut found = Vec::new();
    sections(settings, &mut |section| {
        let has =
            |key: &str| crate::json::field_ci(section, key).is_some_and(|value| !crate::json::text(value).is_empty());
        if OIDC_AUTHORITY.iter().any(|key| has(key)) && has(OIDC_CLIENT) {
            let callback = crate::json::field_ci(section, OIDC_CALLBACK_KEY).map(crate::json::text);
            let callback = callback.filter(|path| path.starts_with('/')).unwrap_or_else(|| OIDC_CALLBACK.to_string());
            if !found.contains(&callback) {
                found.push(callback);
            }
        }
    });
    found
}

/// Each object in `value`, outermost first.
fn sections(value: &Value, each: &mut dyn FnMut(&Value)) {
    match value {
        Value::Object(map) => {
            each(value);
            map.values().for_each(|inner| sections(inner, each));
        }
        Value::Array(items) => items.iter().for_each(|inner| sections(inner, each)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn slot_one() -> PortMap {
        PortMap {
            host: "wt1.localhost".into(),
            moves: vec![(5000, 5100), (5002, 5102), (4200, 4300)],
            pages: vec![4200],
        }
    }

    #[test]
    fn the_map_goes_to_the_apps_as_one_variable_and_rewrites_what_names_an_apps_port() {
        let map = slot_one();
        assert_eq!(
            map.env_value(),
            "localhost:5000=wt1.localhost:5100,localhost:5002=wt1.localhost:5102,localhost:4200=wt1.localhost:4300"
        );
        assert_eq!(map.rewrite("http://localhost:5000/api").as_deref(), Some("http://wt1.localhost:5100/api"));
        assert_eq!(map.rewrite("http://127.0.0.1:5002").as_deref(), Some("http://wt1.localhost:5102"));
        assert_eq!(map.rewrite("http://[::1]:4200/x").as_deref(), Some("http://wt1.localhost:4300/x"));
        assert_eq!(map.rewrite("http://localhost:9999"), None, "no app's port");
        assert_eq!(map.rewrite("Server=localhost,1433;Database=Shop"), None);
        assert_eq!(map.mentions("a localhost:5000 b 127.0.0.1:5000 c localhost:4200"), [5000, 4200]);
    }

    #[test]
    fn a_dotnet_apps_settings_get_overrides_by_path_but_cors_lists_stay() {
        let settings = json!({
            "Services": { "Orders": { "BaseUrl": "http://localhost:5000" }, "Mail": "http://localhost:8025" },
            "Cors": { "Origins": ["http://localhost:4200"] },
            "AllowedOrigins": "http://localhost:4200",
            "Frontend": { "Links": ["http://localhost:4200/orders", "https://example.test"] },
            "Kestrel": { "Endpoints": { "Http": { "Url": "http://localhost:5002" } } },
            "ConnectionStrings": { "Shop": "Server=localhost;Database=Shop" },
            "Retries": 3
        });
        let overrides = dotnet_overrides(&settings, &slot_one());
        assert_eq!(
            overrides,
            [
                ("Services__Orders__BaseUrl".to_string(), "http://127.0.0.1:5100".to_string()),
                ("Frontend__Links__0".into(), "http://wt1.localhost:4300/orders".into()),
                ("Kestrel__Endpoints__Http__Url".into(), "http://127.0.0.1:5102".into()),
            ]
        );
    }

    #[test]
    fn an_env_files_variables_naming_an_apps_port_are_overridden() {
        let text = "# the API\nVITE_API_URL=\"http://localhost:5000/api\"\nexport NEXT_PUBLIC_WS='ws://localhost:5002'\n\
                    PORT=4200\nOTHER=http://example.test\n#OLD=http://localhost:5000\n";
        assert_eq!(
            env_file_overrides(text, &slot_one()),
            [
                ("VITE_API_URL".to_string(), "http://wt1.localhost:5100/api".to_string()),
                ("NEXT_PUBLIC_WS".into(), "ws://wt1.localhost:5102".into()),
            ]
        );
    }

    #[test]
    fn an_oidc_sign_in_is_found_with_its_callback() {
        let settings = json!({
            "AzureAd": { "Instance": "https://login.microsoftonline.com/", "TenantId": "x", "ClientId": "y" },
            "Oidc": { "authority": "https://id.example.test", "clientId": "z", "CallbackPath": "/auth/back" },
            "Other": { "ClientId": "no authority" }
        });
        assert_eq!(oidc_callbacks(&settings), [OIDC_CALLBACK.to_string(), "/auth/back".into()]);
        assert!(oidc_callbacks(&json!({ "Logging": {} })).is_empty());
    }
}
