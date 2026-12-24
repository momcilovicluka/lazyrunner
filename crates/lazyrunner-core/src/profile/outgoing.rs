//! What a command app calls (#94), as data: how its HTTP clients log a call (`"calls"`), the packages that say it uses
//! a database and how its commands are logged (`"database"`), and for a client that logs nothing by default what turns
//! its log on. Python's, Go's, Rust's and Java's presets have both; a `false` leaves the preset's out.

use regex::Regex;
use serde_json::Value;

use crate::json::{field, keys, list, text};
use crate::run::client_lines::{ERROR, HOST, Kind, STATUS, URL};

/// The fields' names, and their own fields.
pub const CALLS: &str = "calls";
pub const DATABASE: &str = "database";
pub const CALLS_FIELDS: [&str; 2] = [LOG, TURN_ON];
pub const DATABASE_FIELDS: [&str; 3] = [DRIVERS, LOG, TURN_ON];
pub const DRIVER_FIELDS: [&str; 2] = ["name", CONTAINS];
const LOG: &str = "log";
const TURN_ON: &str = "turnOn";
const DRIVERS: &str = "drivers";
const CONTAINS: &str = "anyFileContains";

/// What a log says, and what turns it on where it's off by default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Log {
    /// Patterns of its lines.
    pub lines: Vec<String>,
    /// Each library, and what makes it log.
    pub turn_on: Vec<(String, String)>,
}

/// A package that says an app uses a database: its name, or a glob; with `any_file_contains`, only when a file the
/// app has says one of its texts (Django, with a database configured).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Driver {
    pub name: String,
    pub any_file_contains: Vec<(String, Vec<String>)>,
}

/// How a command app's database use is known.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Database {
    pub drivers: Vec<Driver>,
    pub sql: Log,
}

/// Files, and the texts one of them has to have.
pub fn contents(says: &Value) -> Vec<(String, Vec<String>)> {
    let files = says.as_object().into_iter().flatten();
    files.map(|(file, says)| (file.clone(), list(says).into_iter().map(text).collect())).collect()
}

/// An app's `"calls"`, or the log half of its `"database"`; empty for `false`.
pub fn log(value: &Value) -> Log {
    let turn_on = field(value, TURN_ON).as_object().into_iter().flatten();
    Log {
        lines: list(field(value, LOG)).into_iter().map(text).collect(),
        turn_on: turn_on.map(|(library, how)| (library.clone(), text(how))).collect(),
    }
}

/// An app's `"database"`; empty for `false`.
pub fn database(value: &Value) -> Database {
    let driver = |driver: &Value| match driver.as_str() {
        Some(name) => Driver { name: name.to_string(), any_file_contains: Vec::new() },
        None => Driver { name: text(field(driver, "name")), any_file_contains: contents(field(driver, CONTAINS)) },
    };
    Database { drivers: list(field(value, DRIVERS)).into_iter().map(driver).collect(), sql: log(value) }
}

/// The problems of an app's or a preset's `"calls"` and `"database"`.
pub fn check(app: &Value, at: &str, problems: &mut Vec<String>) {
    let calls = field(app, CALLS);
    if is_given(calls, &format!("{at}.{CALLS}"), &CALLS_FIELDS, problems) {
        check_log(calls, &format!("{at}.{CALLS}"), true, problems);
    }
    let database = field(app, DATABASE);
    if is_given(database, &format!("{at}.{DATABASE}"), &DATABASE_FIELDS, problems) {
        check_log(database, &format!("{at}.{DATABASE}"), false, problems);
        check_drivers(field(database, DRIVERS), &format!("{at}.{DATABASE}.{DRIVERS}"), problems);
    }
}

/// Whether there's an object to look into; one that's neither that, `false` nor left out is a problem.
fn is_given(value: &Value, at: &str, fields: &[&str], problems: &mut Vec<String>) -> bool {
    if value.is_null() || value.as_bool() == Some(false) {
        return false;
    }
    if !value.is_object() {
        problems.push(format!(
            "{at} must be false, or an object with {}",
            super::check::one_of(&fields.iter().map(|name| format!("\"{name}\"")).collect::<Vec<_>>())
        ));
        return false;
    }
    super::check::known_fields(value, fields, at, problems);
    true
}

fn check_log(value: &Value, at: &str, of_calls: bool, problems: &mut Vec<String>) {
    let lines = field(value, LOG);
    let texts = |value: &Value| value.as_array().is_some_and(|all| all.iter().all(Value::is_string));
    if !lines.is_null() && !texts(lines) {
        problems.push(format!("{at}.{LOG} must be a list of regular expressions, one for each kind of line"));
    }
    for (index, pattern) in list(lines).into_iter().enumerate() {
        let at = format!("{at}.{LOG}[{index}]");
        match Regex::new(&text(pattern)) {
            Err(error) => problems.push(format!("{at} must be a regular expression: {error}")),
            Ok(pattern) if of_calls && Kind::of(&pattern).is_none() => problems.push(format!(
                "{at} needs a (?P<{URL}>...) or a (?P<{HOST}>...) - where a call went - or a (?P<{STATUS}>...) or a \
                 (?P<{ERROR}>...) - how it ended"
            )),
            Ok(_) => {}
        }
    }
    let turn_on = field(value, TURN_ON);
    if !turn_on.is_null() && !turn_on.as_object().is_some_and(|all| all.values().all(Value::is_string)) {
        problems.push(format!(
            "{at}.{TURN_ON} must name libraries and what makes each log, e.g. {{ \"httpx\": \"logging.basicConfig(level=logging.INFO)\" }}"
        ));
    }
}

fn check_drivers(drivers: &Value, at: &str, problems: &mut Vec<String>) {
    if drivers.is_null() {
        return;
    }
    if !drivers.is_array() {
        problems.push(format!("{at} must be a list of packages, e.g. [\"psycopg\"]"));
        return;
    }
    let named = |name: &Value| name.as_str().is_some_and(|name| !name.is_empty());
    for (index, driver) in list(drivers).into_iter().enumerate() {
        let at = format!("{at}[{index}]");
        if named(driver) {
            continue;
        }
        if !named(field(driver, "name")) {
            problems.push(format!("{at} must be a package's name, or an object with one"));
            continue;
        }
        super::check::known_fields(driver, &DRIVER_FIELDS, &at, problems);
        let says = field(driver, CONTAINS);
        let texts = |value: &Value| !list(value).is_empty() && list(value).into_iter().all(named);
        if !says.is_null() && !(says.is_object() && keys(says).into_iter().all(|file| texts(field(says, file)))) {
            problems.push(format!("{at}.{CONTAINS} must name files and a text of each, or several in a list"));
        }
    }
}

#[cfg(test)]
#[path = "outgoing_tests.rs"]
mod tests;
