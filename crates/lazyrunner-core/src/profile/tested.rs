//! How a command app's tests run (`"tests"`, #91), as data: the command, the format of its results, how it's asked
//! for some of its tests, and what tells that the app has any. Python's, Go's, Rust's and Java's presets have one; a
//! `false` leaves the app's tests out.

use serde_json::{Map, Value};

use super::load::words;
use super::native;
use crate::json::{field, keys, list, text};

/// In a test command, the results file lazyrunner reads; and in what's added to it for some tests, those tests.
pub const RESULTS_PLACEHOLDER: &str = "{results}";
pub const TESTS_PLACEHOLDER: &str = "{tests}";
/// The field's name, and its own fields.
pub const TESTS: &str = "tests";
pub const FIELDS: [&str; 6] = ["run", "format", "picked", "detect", "results", "env"];
/// What its `detect` can look for.
pub const DETECT: [&str; 2] = ["anyFile", "anyFileContains"];

/// What a test command's results are written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// A JUnit XML file, or a folder of them.
    Junit,
    /// `go test -json`, as it prints it.
    GoJson,
    /// What `cargo test` prints.
    Libtest,
    /// The JUnit XML files Maven's Surefire and Failsafe write, one for each class of each module.
    Surefire,
    /// Gradle's, which name a test by what it shows.
    Gradle,
}

impl Format {
    pub const ALL: [Self; 5] = [Self::Junit, Self::GoJson, Self::Libtest, Self::Surefire, Self::Gradle];

    pub fn name(self) -> &'static str {
        match self {
            Self::Junit => "junit",
            Self::GoJson => "go-json",
            Self::Libtest => "libtest",
            Self::Surefire => "surefire",
            Self::Gradle => "gradle",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.name() == name)
    }

    /// The results are what the run prints, not a file it writes.
    pub fn is_printed(self) -> bool {
        matches!(self, Self::GoJson | Self::Libtest)
    }

    /// They're of a build of modules, each with its own folder of results.
    pub fn is_of_a_build(self) -> bool {
        matches!(self, Self::Surefire | Self::Gradle)
    }
}

/// A command app's tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tests {
    pub run: Vec<String>,
    pub format: Format,
    /// Added to `run` for some of the tests; empty: it can't be asked for some.
    pub picked: Vec<String>,
    /// The app has tests when one of these files is there (globs, from its folder), or one of those says one of its
    /// texts; both empty: it has.
    pub any_file: Vec<String>,
    pub any_file_contains: Vec<(String, Vec<String>)>,
    /// Where the tool writes its results when it chooses the place: files or folders, from the app's folder, `**/` at
    /// the start for every module's.
    pub results: Vec<String>,
    pub env: Vec<(String, String)>,
}

impl Tests {
    /// An app's `"tests"`, when it's one: not `false`, and with a command and a format.
    pub fn read(tests: &Value) -> Option<Self> {
        let detect = field(tests, "detect");
        let run = words(field(tests, "run"));
        let vars = field(tests, "env").as_object().into_iter().flatten();
        Some(Self {
            format: Format::parse(&text(field(tests, "format")))?,
            run: (!run.is_empty()).then_some(run)?,
            picked: words(field(tests, "picked")),
            any_file: list(field(detect, "anyFile")).into_iter().map(text).collect(),
            any_file_contains: field(detect, "anyFileContains")
                .as_object()
                .into_iter()
                .flatten()
                .map(|(file, says)| (file.clone(), list(says).into_iter().map(text).collect()))
                .collect(),
            results: places(field(tests, "results")).into_iter().map(|place| native(&place)).collect(),
            env: vars.filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_string()))).collect(),
        })
    }
}

/// One place, or a list of them.
fn places(results: &Value) -> Vec<String> {
    let all = if results.is_array() { list(results).into_iter().map(text).collect() } else { vec![text(results)] };
    all.into_iter().filter(|place| !place.is_empty()).collect()
}

/// `"tests"` of an app on top of its preset's: each of its fields wins, its variables join the preset's. Where the
/// preset's tool leaves its results is left out when the app's tests are written in another format, or its `run` is told
/// where to write them.
pub fn merged(mine: Option<Value>, preset: Value) -> Value {
    let (mut merged, mine) = match (preset, mine) {
        (Value::Object(preset), Some(Value::Object(mine))) => (preset, mine),
        (preset, None) => return preset,
        (_, Some(mine)) => return mine,
    };
    let another = |name: &str| mine.get(name).is_some_and(|own| merged.get(name) != Some(own));
    let told = mine.get("run").is_some_and(|run| words(run).join(" ").contains(RESULTS_PLACEHOLDER));
    if another("format") || told {
        merged.remove("results");
    }
    for (name, value) in mine {
        let value = match (merged.get("env"), value) {
            (Some(Value::Object(env)), Value::Object(vars)) if name == "env" => {
                Value::Object(env.clone().into_iter().chain(vars).collect::<Map<String, Value>>())
            }
            (_, value) => value,
        };
        merged.insert(name, value);
    }
    Value::Object(merged)
}

/// The problems of an app's `"tests"` (`whole`), or of a preset's or an option's, which can leave the rest to others.
pub fn check(tests: &Value, at: &str, whole: bool, problems: &mut Vec<String>) {
    if tests.is_null() || tests.as_bool() == Some(false) {
        return;
    }
    if !tests.is_object() {
        problems.push(format!(
            "{at} must be false, or an object, e.g. {{ \"run\": \"python -m pytest --junitxml={RESULTS_PLACEHOLDER}\", \"format\": \"junit\" }}"
        ));
        return;
    }
    super::check::known_fields(tests, &FIELDS, at, problems);
    check_commands(tests, at, whole, problems);
    check_detect(field(tests, "detect"), &format!("{at}.detect"), problems);
    let env = field(tests, "env");
    if !env.is_null() && !env.as_object().is_some_and(|vars| vars.values().all(Value::is_string)) {
        problems.push(format!("{at}.env must name text values, e.g. {{ \"APP_ENV\": \"test\" }}"));
    }
    check_results(tests, at, whole, problems);
}

fn is_command(value: &Value) -> bool {
    let is_text = value.is_string() || value.as_array().is_some_and(|words| words.iter().all(Value::is_string));
    is_text && !words(value).is_empty()
}

fn check_commands(tests: &Value, at: &str, whole: bool, problems: &mut Vec<String>) {
    let run = field(tests, "run");
    if (whole || !run.is_null()) && !is_command(run) {
        problems.push(format!("{at}.run must be a command: what runs the tests, e.g. \"cargo test\""));
    }
    let format = field(tests, "format");
    if (whole || !format.is_null()) && !format.as_str().is_some_and(|name| Format::parse(name).is_some()) {
        let names: Vec<String> = Format::ALL.iter().map(|format| format!("'{}'", format.name())).collect();
        problems.push(format!("{at}.format must be {} (it is '{}')", super::check::one_of(&names), text(format)));
    }
    let picked = field(tests, "picked");
    if !picked.is_null() && !(is_command(picked) && words(picked).join(" ").contains(TESTS_PLACEHOLDER)) {
        problems.push(format!("{at}.picked is what run gets for some of the tests: text with {TESTS_PLACEHOLDER}"));
    }
}

fn check_detect(detect: &Value, at: &str, problems: &mut Vec<String>) {
    if detect.is_null() {
        return;
    }
    if !detect.is_object() {
        problems.push(format!("{at} must be an object, e.g. {{ \"anyFile\": [\"**/test_*.py\"] }}"));
        return;
    }
    super::check::known_fields(detect, &DETECT, at, problems);
    let texts = |value: &Value| list(value).into_iter().all(|item| item.as_str().is_some_and(|item| !item.is_empty()));
    let files = field(detect, "anyFile");
    if !files.is_null() && !(files.is_array() && texts(files)) {
        problems.push(format!("{at}.anyFile must be a list of files, e.g. [\"**/test_*.py\"]"));
    }
    let says = field(detect, "anyFileContains");
    if !says.is_null() && !(says.is_object() && keys(says).into_iter().all(|file| texts(field(says, file)))) {
        problems.push(format!("{at}.anyFileContains must name files and a text of each, or several in a list"));
    }
}

/// A tool that writes its results is told where, or lazyrunner is.
fn check_results(tests: &Value, at: &str, whole: bool, problems: &mut Vec<String>) {
    let results = field(tests, "results");
    if !results.is_null() {
        let each = if results.is_array() { list(results) } else { vec![results] };
        if each.is_empty() {
            problems.push(format!("{at}.results names no file or folder"));
        }
        each.into_iter().for_each(|place| super::check::relative_path(place, &format!("{at}.results"), problems));
    }
    let Some(format) = Format::parse(&text(field(tests, "format"))).filter(|_| whole) else { return };
    let told = words(field(tests, "run")).join(" ").contains(RESULTS_PLACEHOLDER);
    let problem = match (format.is_printed(), told, !results.is_null()) {
        (true, true, _) | (true, _, true) => {
            format!(
                "{at}: {} is read from what run prints - leave out results and {RESULTS_PLACEHOLDER}",
                format.name()
            )
        }
        (false, false, false) => format!(
            "{at} doesn't say where the results are: {RESULTS_PLACEHOLDER} in run, or \"results\", the file or folder run writes"
        ),
        (false, true, true) => format!("{at} has both {RESULTS_PLACEHOLDER} and results: only one says where they are"),
        _ => return,
    };
    problems.push(problem);
}

#[cfg(test)]
#[path = "tested_tests.rs"]
mod tests;
