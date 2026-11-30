//! Everything that's configured, as one model to edit (#115): this machine's settings (lazyrunner.config.json) and
//! the project's profile (.lazyrunner.json), each field read from the same descriptions that make
//! profile.schema.json's reference and the configuration reference - config.schema.json for the settings - so a
//! field added there is editable with no other work. Where a value comes from (the default, the profile, this
//! project's settings or every project's), the profile's changes kept until they're saved, written back with the
//! file's shape kept, and checked as `lazyrunner profile check` checks them.

pub mod checks;
pub mod draft;
pub mod fields;
pub mod picks;
pub mod place;
pub mod reference;

use serde_json::{Map, Value};

/// config.schema.json, as shipped: what each of this machine's settings is.
pub const CONFIG_SCHEMA: &str = include_str!("../../../../projects/config.schema.json");

/// One step into a value: an object's key or a list's item.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Step {
    Key(String),
    Index(usize),
}

/// Where a field's value is, from the top of its file.
pub type Path = Vec<Step>;

/// A path from keys alone.
pub fn keys(names: &[&str]) -> Path {
    names.iter().map(|name| Step::Key((*name).to_string())).collect()
}

/// A path as `profile check` names a field: `apps[0].variants[1].port`.
pub fn path_text(path: &[Step]) -> String {
    let mut text = String::new();
    for step in path {
        match step {
            Step::Key(key) if text.is_empty() => text.push_str(key),
            Step::Key(key) => {
                text.push('.');
                text.push_str(key);
            }
            Step::Index(index) => text.push_str(&format!("[{index}]")),
        }
    }
    text
}

/// A field as a message names it - `apps[0] (orders).project`, `detect.anyFile`, a schema error's `'/apps/0/port'`,
/// or a setting's key - as a path.
pub fn parse_path(text: &str) -> Path {
    let text = text.trim().trim_matches(['\'', '`']);
    if let Some(pointer) = text.strip_prefix('/') {
        return pointer
            .split('/')
            .filter(|part| !part.is_empty())
            .map(|part| {
                part.parse().map_or_else(|_| Step::Key(part.replace("~1", "/").replace("~0", "~")), Step::Index)
            })
            .collect();
    }
    let mut path = Vec::new();
    for part in text.split('.') {
        let part = part.split(" (").next().unwrap_or(part).trim();
        let (name, rest) = part.split_once('[').map_or((part, ""), |(name, rest)| (name, rest));
        if !name.is_empty() {
            path.push(Step::Key(name.to_string()));
        }
        for index in rest.split('[') {
            if let Ok(index) = index.trim_end_matches(']').parse() {
                path.push(Step::Index(index));
            }
        }
    }
    path
}

/// The value at `path`, if there is one.
pub fn get<'a>(value: &'a Value, path: &[Step]) -> Option<&'a Value> {
    path.iter().try_fold(value, |value, step| match step {
        Step::Key(key) => value.get(key),
        Step::Index(index) => value.get(index),
    })
}

/// `value` with `new` at `path` (objects along the way made), or what's there taken out with `None`.
pub fn set(value: &mut Value, path: &[Step], new: Option<Value>) {
    let Some((last, along)) = path.split_last() else {
        if let Some(new) = new {
            *value = new;
        }
        return;
    };
    let mut at = value;
    for step in along {
        at = match step {
            Step::Key(key) => {
                if !at.is_object() {
                    *at = Value::Object(Map::new());
                }
                at.as_object_mut().map(|object| object.entry(key.clone()).or_insert(Value::Null)).expect("an object")
            }
            Step::Index(index) => match at.get_mut(*index) {
                Some(item) => item,
                None => return,
            },
        };
    }
    match (last, new) {
        (Step::Key(key), Some(new)) => {
            if !at.is_object() {
                *at = Value::Object(Map::new());
            }
            if let Some(object) = at.as_object_mut() {
                object.insert(key.clone(), new);
            }
        }
        (Step::Key(key), None) => {
            if let Some(object) = at.as_object_mut() {
                object.shift_remove(key);
            }
        }
        (Step::Index(index), Some(new)) => {
            if let Some(items) = at.as_array_mut() {
                match items.get_mut(*index) {
                    Some(item) => *item = new,
                    None => items.push(new),
                }
            }
        }
        (Step::Index(index), None) => {
            if let Some(items) = at.as_array_mut().filter(|items| *index < items.len()) {
                items.remove(*index);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_field_is_found_however_a_message_names_it() {
        let expected = vec![Step::Key("apps".into()), Step::Index(0), Step::Key("project".into())];
        assert_eq!(parse_path("apps[0] (orders).project"), expected);
        assert_eq!(parse_path("'/apps/0/project'"), expected);
        assert_eq!(path_text(&expected), "apps[0].project");
        assert_eq!(parse_path("keepPulled"), keys(&["keepPulled"]));
    }

    #[test]
    fn a_value_is_set_and_taken_out_along_its_path() {
        let mut value = json!({ "apps": [{ "key": "api" }] });
        set(&mut value, &parse_path("apps[0].port"), Some(json!(5)));
        set(&mut value, &keys(&["projects", "shop", "theme"]), Some(json!("nord")));
        assert_eq!(get(&value, &parse_path("apps[0].port")), Some(&json!(5)));
        assert_eq!(value["projects"]["shop"]["theme"], "nord");
        set(&mut value, &parse_path("apps[0]"), None);
        assert_eq!(value["apps"], json!([]));
    }
}
