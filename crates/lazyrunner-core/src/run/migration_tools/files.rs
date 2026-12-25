//! How migrations hang together, kept with a check for the next run, and where Django's files are.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{Link, Tool};
use crate::json::{field, list, text};
use crate::run::suites::walk_until;
use crate::run::watcher::Sources;

/// The folder of an app's migrations.
const MIGRATIONS_FOLDER: &str = "migrations";
/// The fields of a kept migration.
const AFTER: &str = "after";
const FOLLOWS: &str = "follows";
const FILE: &str = "file";

/// Adds to a migration kept as JSON what it comes after and its file.
pub fn keep_link(kept: &mut Value, link: &Link) {
    kept[AFTER] = json!(link.after);
    kept[FOLLOWS] = json!(link.follows);
    kept[FILE] = json!(link.file.as_ref().map(|file| file.to_string_lossy()));
}

/// The links of a check kept by an earlier run.
pub fn saved_links(check: &Value) -> HashMap<String, Link> {
    let ids = |item: &Value, name: &str| list(field(item, name)).into_iter().map(text).collect();
    let link = |item: &Value| Link {
        after: ids(item, AFTER),
        follows: ids(item, FOLLOWS),
        file: field(item, FILE).as_str().map(PathBuf::from),
    };
    list(field(check, "migrations")).into_iter().map(|item| (text(field(item, "id")), link(item))).collect()
}

/// The links with each migration's file, where the tool doesn't say it: `orders.0002_currency` is
/// `orders/migrations/0002_currency.py`, wherever the project has it. A package's stays unknown.
pub fn with_files(tool: Tool, folder: &Path, mut links: HashMap<String, Link>) -> HashMap<String, Link> {
    if tool != Tool::Django {
        return links;
    }
    walk_until(folder, Sources::enters, |path| {
        if let Some(link) = django_id(path).and_then(|id| links.get_mut(&id)) {
            link.file = Some(path.to_path_buf());
        }
        false
    });
    links
}

fn django_id(path: &Path) -> Option<String> {
    let folder = path.parent().filter(|folder| folder.ends_with(MIGRATIONS_FOLDER))?;
    path.extension().filter(|extension| *extension == "py")?;
    Some(format!("{}.{}", folder.parent()?.file_name()?.to_str()?, path.file_stem()?.to_str()?))
}
