//! What a migration of Alembic's or Django's does, read from its file as EF Core's are: `create_table invoices`,
//! `AddField order.currency` - and which of its steps drop or delete.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use regex::Regex;

use super::Tool;
use crate::run::migrations::Step;

/// The steps that make what going back takes away again, with the data in it since.
const MAKES: [&str; 4] = ["create_table", "add_column", "CreateModel", "AddField"];

/// Whether going back from a migration with these steps takes a table or a column with it.
pub fn makes_data(steps: &[Step]) -> bool {
    steps.iter().any(|step| MAKES.contains(&step.what.split(' ').next().unwrap_or_default()))
}

type Read = HashMap<PathBuf, (Option<SystemTime>, Vec<Step>)>;

/// The steps of the migration in `file`; read again when it's saved.
pub fn steps(tool: Tool, file: &Path) -> Vec<Step> {
    static READ: LazyLock<Mutex<Read>> = LazyLock::new(Mutex::default);
    let saved = std::fs::metadata(file).and_then(|meta| meta.modified()).ok();
    if let Some((_, known)) = READ.lock().ok().and_then(|read| read.get(file).cloned()).filter(|(at, _)| *at == saved) {
        return known;
    }
    let steps = std::fs::read_to_string(file).map(|text| parse(tool, &text)).unwrap_or_default();
    if let Ok(mut read) = READ.lock() {
        read.insert(file.to_path_buf(), (saved, steps.clone()));
    }
    steps
}

pub fn parse(tool: Tool, text: &str) -> Vec<Step> {
    static ALEMBIC: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\b(?:op|batch_op)\s*\.\s*(\w+)\s*\(").expect("a valid pattern"));
    static DJANGO: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\bmigrations\s*\.\s*([A-Z]\w+)\s*\(").expect("a valid pattern"));
    let (pattern, body) = match tool {
        Tool::Alembic => (&*ALEMBIC, upgrade(text)),
        Tool::Django => (&*DJANGO, text),
    };
    let calls: Vec<regex::Captures> = pattern.captures_iter(body).collect();
    let starts: Vec<usize> = calls.iter().filter_map(|call| Some(call.get(0)?.start())).chain([body.len()]).collect();
    calls
        .iter()
        .zip(starts.windows(2))
        .filter(|(call, _)| !matches!(&call[1], "batch_alter_table" | "f" | "get_bind" | "get_context" | "Migration"))
        .map(|(call, place)| step(tool, &call[1], &body[place[0]..place[1]]))
        .collect()
}

/// What's in `upgrade()`, up to the next function.
fn upgrade(text: &str) -> &str {
    let body = text.split_once("def upgrade(").map_or("", |(_, body)| body);
    body.split("\ndef ").next().unwrap_or(body)
}

fn step(tool: Tool, call: &str, body: &str) -> Step {
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\bname=['"]([^'"]+)['"]"#).expect("a valid pattern"));
    static MODEL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"\bmodel_name=['"]([^'"]+)['"]"#).expect("a valid pattern"));
    static LOSES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(?:drop|delete|truncate)\b").expect("a valid pattern"));
    let first = |pattern: &Regex| pattern.captures(body).map(|found| found[1].to_string());
    let is_sql = matches!(call, "execute" | "RunSQL");
    let target = match tool {
        _ if is_sql => String::new(),
        Tool::Alembic => alembic_target(call, body),
        Tool::Django => [first(&MODEL), first(&NAME)].into_iter().flatten().collect::<Vec<_>>().join("."),
    };
    let drops = call.starts_with("drop_") || matches!(call, "DeleteModel" | "RemoveField");
    Step {
        what: format!("{call} {target}").trim_end().to_string(),
        destructive: drops || (is_sql && LOSES.is_match(body)),
    }
}

/// Its table, and its column when it's one's: `op.add_column("orders", sa.Column("currency", ...))`.
fn alembic_target(call: &str, body: &str) -> String {
    static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"['"]([^'"\n]+)['"]"#).expect("a valid pattern"));
    let count = if call.ends_with("_column") { 2 } else { 1 };
    let named = QUOTED.captures_iter(body).filter_map(|found| Some(found.get(1)?.as_str())).take(count);
    named.collect::<Vec<_>>().join(".")
}
