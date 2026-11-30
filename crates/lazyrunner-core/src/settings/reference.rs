//! The configuration reference in README.md, as Markdown, from config.schema.json: a row per setting with its
//! default and what it does, then the ones a project's section has. A test keeps the README in step;
//! `LAZYRUNNER_WRITE_REFERENCE=1 cargo test -p lazyrunner-core reference` rewrites it after a schema change.

use serde_json::Value;

use crate::json::{field, text};

pub const START_MARKER: &str = "<!-- settings reference: made from projects/config.schema.json (LAZYRUNNER_WRITE_REFERENCE=1 cargo test -p lazyrunner-core reference) - change the schema, not this -->";
pub const END_MARKER: &str = "<!-- end of settings reference -->";
/// The human default some settings have instead of a value.
const DEFAULT_TEXT: &str = "x-default";
const PROJECT_PREFIX: &str = "projects.<id>.";
const KEY_PART: &str = ".<key>.";

/// The reference table.
pub fn reference(schema: &Value) -> String {
    let mut lines = vec!["| Key | Default | Meaning |".to_string(), "|-----|---------|---------|".to_string()];
    for (key, node) in field(schema, "properties").as_object().into_iter().flatten() {
        if key != super::fields::PROJECTS {
            lines.push(row(key, node));
        }
    }
    let project = field(field(field(schema, "$defs"), "project"), "properties");
    for (key, node) in project.as_object().into_iter().flatten() {
        let children = field(field(node, "additionalProperties"), "properties");
        match children.as_object() {
            Some(children) => {
                for (child, child_node) in children {
                    lines.push(row(&format!("{PROJECT_PREFIX}{key}{KEY_PART}{child}"), child_node));
                }
            }
            None => lines.push(row(&format!("{PROJECT_PREFIX}{key}"), node)),
        }
    }
    lines.join("\n")
}

fn row(key: &str, node: &Value) -> String {
    let default = match (field(node, DEFAULT_TEXT), field(node, "default")) {
        (Value::String(said), _) => said.clone(),
        (_, Value::Null) => String::new(),
        (_, value) => format!("`{value}`"),
    };
    let meaning = text(field(node, "description")).replace('|', "\\|");
    format!("| `{key}` | {default} | {meaning} |")
}

/// The README with its reference section replaced (its line endings kept); `None` when the markers are missing.
pub fn replace_section(readme: &str, reference: &str) -> Option<String> {
    let crlf = readme.contains("\r\n");
    let readme = readme.replace("\r\n", "\n");
    let start = readme.find(START_MARKER)? + START_MARKER.len();
    let end = readme.find(END_MARKER).filter(|&end| end >= start)?;
    let replaced = format!("{}\n\n{reference}\n\n{}", &readme[..start], &readme[end..]);
    Some(if crlf { replaced.replace('\n', "\r\n") } else { replaced })
}

/// The reference section of the README, as written there.
pub fn section(readme: &str) -> Option<String> {
    let readme = readme.replace("\r\n", "\n");
    let start = readme.find(START_MARKER)? + START_MARKER.len();
    let end = readme.find(END_MARKER).filter(|&end| end >= start)?;
    Some(readme[start..end].trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const README: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md");

    fn generated() -> String {
        reference(&serde_json::from_str(super::super::CONFIG_SCHEMA).unwrap())
    }

    #[test]
    fn the_readmes_settings_reference_is_made_from_the_config_schema() {
        let readme = std::fs::read_to_string(README).unwrap();
        if std::env::var_os("LAZYRUNNER_WRITE_REFERENCE").is_some() {
            std::fs::write(README, replace_section(&readme, &generated()).expect("the README has both markers"))
                .unwrap();
            return;
        }
        assert_eq!(
            section(&readme).expect("the README has both markers"),
            generated(),
            "README.md is out of date: LAZYRUNNER_WRITE_REFERENCE=1 cargo test -p lazyrunner-core reference"
        );
    }

    #[test]
    fn every_setting_lazyrunner_has_a_default_for_is_described() {
        let generated = generated();
        for key in crate::config::defaults().keys().filter(|key| !["updateBranch"].contains(&key.as_str())) {
            assert!(generated.contains(&format!("{key}` |")), "{key} is in config.schema.json");
        }
    }
}
