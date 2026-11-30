//! Checking a value as it's typed (#115): what a field's type allows - its range, its choices, its pattern - and for
//! the profile the same checks as `lazyrunner profile check` (the loader's, the schema's and the checkout's), each
//! problem on the field it names. A field with an error can't be saved.

use regex::Regex;
use serde_json::{Number, Value};

use super::fields::Kind;
use super::{Path, parse_path};
use crate::profile::{Found, ProfileDirs};
use crate::profiletools::{self, Severity};

/// What `true` and `false` are typed as.
const ON: [&str; 3] = ["true", "on", "yes"];
const OFF: [&str; 3] = ["false", "off", "no"];
/// A schema error names its place after this.
const SCHEMA_AT: &str = " at '";
const SCHEMA: &str = "schema";

/// A problem on a field: where, what, and whether it's an error (a warning doesn't stop a save).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub path: Path,
    pub message: String,
    pub error: bool,
}

fn number(value: f64, whole: bool) -> Value {
    if whole {
        return Value::from(value as i64);
    }
    Number::from_f64(value).map_or(Value::Null, Value::Number)
}

/// The value `typed` is for a field of `kind`, or why it isn't one.
pub fn typed(kind: &Kind, typed: &str) -> Result<Value, String> {
    let text = typed.trim();
    match kind {
        Kind::Switch if ON.contains(&text.to_lowercase().as_str()) => Ok(Value::Bool(true)),
        Kind::Switch if OFF.contains(&text.to_lowercase().as_str()) => Ok(Value::Bool(false)),
        Kind::Switch => Err("on or off".into()),
        Kind::Pick(choices) => choices
            .iter()
            .find(|choice| choice.eq_ignore_ascii_case(text))
            .map(|choice| Value::String(choice.clone()))
            .ok_or_else(|| format!("one of {}", choices.join(", "))),
        Kind::Number { word: Some(word), .. } if text.eq_ignore_ascii_case(word) => Ok(Value::String(word.clone())),
        Kind::Number { whole, word, .. } => {
            let or_word = word.as_ref().map_or(String::new(), |word| format!(", or {word}"));
            let parsed: f64 = text.parse().map_err(|_| format!("a number{or_word}"))?;
            let value = number(parsed, *whole);
            problem(kind, &value).map_or(Ok(value), Err)
        }
        Kind::Text { command: true, .. } if text.starts_with('[') => serde_json::from_str(text)
            .ok()
            .filter(Value::is_array)
            .ok_or_else(|| "a list of the command's parts, as JSON".into()),
        Kind::Text { .. } => {
            let value = Value::String(typed.to_string());
            problem(kind, &value).map_or(Ok(value), Err)
        }
        Kind::Fixed(value) => Ok(value.clone()),
        _ => serde_json::from_str(text).map_err(|error| format!("JSON: {error}")),
    }
}

/// What's wrong with `value` for a field of `kind`, if anything.
pub fn problem(kind: &Kind, value: &Value) -> Option<String> {
    match (kind, value) {
        (Kind::Switch, Value::Bool(_)) => None,
        (Kind::Switch, _) => Some("on or off".into()),
        (Kind::Pick(choices), Value::String(text)) if choices.contains(text) => None,
        (Kind::Pick(choices), _) => Some(format!("one of {}", choices.join(", "))),
        (Kind::Number { word: Some(word), .. }, Value::String(text)) if text == word => None,
        (Kind::Number { least, most, whole, word }, Value::Number(number)) => {
            let value = number.as_f64().unwrap_or_default();
            let range = match (least, most) {
                (Some(least), Some(most)) => format!("from {least} to {most}"),
                (Some(least), None) => format!("{least} or more"),
                (None, Some(most)) => format!("{most} at most"),
                (None, None) => String::new(),
            };
            let or_word = word.as_ref().map_or(String::new(), |word| format!(", or {word}"));
            let out = least.is_some_and(|least| value < least) || most.is_some_and(|most| value > most);
            let fraction = *whole && value.fract() != 0.0;
            (out || fraction)
                .then(|| format!("{} {range}{or_word}", if *whole { "a whole number" } else { "a number" }))
        }
        (Kind::Number { word, .. }, _) => {
            Some(format!("a number{}", word.as_ref().map_or(String::new(), |word| format!(", or {word}"))))
        }
        (Kind::Text { least, most, pattern, .. }, Value::String(text)) => {
            let count = text.chars().count();
            if count < *least {
                return Some(if *least == 1 {
                    "can't be empty".into()
                } else {
                    format!("{least} characters at least")
                });
            }
            if most.is_some_and(|most| count > most) {
                return Some(format!("{} characters at most", most.unwrap_or_default()));
            }
            let pattern = pattern.as_deref().and_then(|pattern| Regex::new(pattern).ok());
            pattern.filter(|pattern| !pattern.is_match(text)).map(|pattern| format!("doesn't match {pattern}"))
        }
        (Kind::Text { command: true, .. }, Value::Array(_)) => None,
        (Kind::Text { .. }, _) => Some("text".into()),
        _ => None,
    }
}

/// Every problem `lazyrunner profile check` finds in the profile as `text` has it, each on its field.
pub fn profile(target: &Found, dirs: &ProfileDirs, text: &str) -> Vec<Problem> {
    profiletools::draft_problems(target, dirs, text)
        .into_iter()
        .filter(|problem| problem.level != Severity::Info)
        .map(|problem| Problem {
            path: field_of(&problem),
            message: problem.message.clone(),
            error: problem.level == Severity::Error,
        })
        .collect()
}

/// The field a `profile check` problem is about: the one it names, or for the schema's the place its message ends
/// with. Empty when it's about the whole profile.
pub fn field_of(problem: &profiletools::Problem) -> Path {
    let at = match problem.message.rfind(SCHEMA_AT) {
        Some(found) if problem.at == SCHEMA => problem.message[found + SCHEMA_AT.len()..].trim_end_matches('\''),
        _ => problem.at.as_str(),
    };
    parse_path(at)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::settings::fields::{Field, config};
    use crate::testing::{TempDir, sample_profile, sample_repo};

    fn kind(key: &str) -> Kind {
        Field::find(config(), key).unwrap().kind.clone()
    }

    #[test]
    fn a_typed_value_is_checked_against_its_type_and_range() {
        assert_eq!(typed(&kind("frameRate"), "auto"), Ok(json!("auto")));
        assert_eq!(typed(&kind("frameRate"), "144"), Ok(json!(144)));
        assert_eq!(typed(&kind("frameRate"), "10"), Err("a whole number from 30 to 480, or auto".into()));
        assert_eq!(typed(&kind("frameRate"), "fast"), Err("a number, or auto".into()));
        assert_eq!(typed(&kind("layout"), "Stacked"), Ok(json!("stacked")));
        assert!(typed(&kind("layout"), "diagonal").unwrap_err().starts_with("one of auto"));
        assert_eq!(typed(&kind("mouse"), "off"), Ok(json!(false)));
        assert_eq!(typed(&kind("gitTool"), ""), Err("can't be empty".into()));
        assert_eq!(problem(&kind("panelLogLines"), &json!(80)), Some("a whole number from 0 to 50".into()));
        assert_eq!(problem(&kind("panelLogLines"), &json!(8)), None);
    }

    #[test]
    fn the_profile_is_checked_as_profile_check_checks_it_each_problem_on_its_field() {
        let temp = TempDir::new("settings-checks");
        let root = sample_repo(&temp.join("repo"));
        let text = std::fs::read_to_string(sample_profile()).unwrap();
        let found = Found { path: sample_profile(), source: crate::profile::Source::Given, root: Some(root) };
        let dirs = ProfileDirs { user: temp.join("u"), bundled: temp.join("b"), only: Some(sample_profile()) };
        assert!(profile(&found, &dirs, &text).iter().all(|problem| !problem.error), "the sample is fine");
        let mut data: Value = serde_json::from_str(&text).unwrap();
        data["apps"][0]["launchProfile"] = json!("Nowhere");
        let problems = profile(&found, &dirs, &serde_json::to_string_pretty(&data).unwrap());
        let launch = problems.iter().find(|problem| problem.error).expect("a launch profile that isn't there");
        assert_eq!(launch.path, parse_path("apps[0].launchProfile"), "{launch:?}");
        data["apps"][0]["port"] = json!("x");
        let problems = profile(&found, &dirs, &serde_json::to_string_pretty(&data).unwrap());
        assert!(
            problems.iter().any(|problem| problem.path.first() == Some(&crate::settings::Step::Key("apps".into())))
        );
    }
}
