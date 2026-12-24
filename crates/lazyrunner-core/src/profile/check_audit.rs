//! A command app's or a preset's `"audit"` (#93): what lists its vulnerable packages, what lists its outdated ones and
//! what installs a fix - or false, for an app the audit view leaves out.

use serde_json::Value;

use super::check::{FIELDS, known_fields, one_of, texts};
use super::load::words;
use super::{AUDIT_OUTDATED, AUDIT_PACKAGE, AUDIT_PACKAGES, AUDIT_VULNERABLE};
use crate::json::{field, text};
use crate::run::audit_formats::Format;

const EXAMPLE: &str = "{ \"vulnerable\": { \"run\": \"cargo audit --json\", \"format\": \"cargo-audit\" } }";

pub fn check(audit: &Value, at: &str, problems: &mut Vec<String>) {
    if audit.is_null() || audit.as_bool() == Some(false) {
        return;
    }
    if !audit.is_object() {
        problems.push(format!("{at} must be an object, e.g. {EXAMPLE}, or false to leave it out of the audit view"));
        return;
    }
    known_fields(audit, FIELDS.audit, at, problems);
    let (vulnerable, outdated) = (field(audit, AUDIT_VULNERABLE), field(audit, AUDIT_OUTDATED));
    if vulnerable.is_null() && outdated.is_null() {
        problems.push(format!("{at} needs {AUDIT_VULNERABLE} or {AUDIT_OUTDATED}: what lists those packages"));
    }
    for (name, tool) in [(AUDIT_VULNERABLE, vulnerable), (AUDIT_OUTDATED, outdated)] {
        if !tool.is_null() {
            check_tool(tool, name == AUDIT_VULNERABLE, &format!("{at}.{name}"), problems);
        }
    }
    check_listed(vulnerable, outdated, at, problems);
    check_fix(field(audit, "fix"), &format!("{at}.fix"), problems);
    let change = field(audit, "change");
    if !change.is_null() && change.as_str().is_none_or(|change| !change.contains(AUDIT_PACKAGE)) {
        problems.push(format!(
            "{at}.change must be text that says {AUDIT_PACKAGE} where the package's name goes (and {{version}} for its \
             version)"
        ));
    }
}

/// `{packages}` is what the other half lists: that one has to be there, and list them all.
fn check_listed(vulnerable: &Value, outdated: &Value, at: &str, problems: &mut Vec<String>) {
    let run = field(vulnerable, "run");
    let listed = (run.is_string() || texts(run)) && words(run).iter().any(|word| word.contains(AUDIT_PACKAGES));
    if listed && !Format::parse(&text(field(outdated, "format"))).is_some_and(Format::lists_all) {
        let known = Format::ALL.into_iter().filter(|format| format.lists_all());
        let known: Vec<String> = known.map(|format| format!("'{}'", format.name())).collect();
        problems.push(format!(
            "{at}.{AUDIT_VULNERABLE}.run says {AUDIT_PACKAGES}, the packages that {AUDIT_OUTDATED} lists: that one's \
             format must be {}",
            one_of(&known)
        ));
    }
}

fn is_command(value: &Value) -> bool {
    (value.is_string() || texts(value)) && !words(value).is_empty()
}

/// One half of it: a command, and the format of what it prints - one that lists what this half is for.
fn check_tool(tool: &Value, vulnerable: bool, at: &str, problems: &mut Vec<String>) {
    if !tool.is_object() {
        problems.push(format!("{at} must be an object: the command to run and the format of what it prints"));
        return;
    }
    known_fields(tool, FIELDS.audit_tool, at, problems);
    if !is_command(field(tool, "run")) {
        problems.push(format!("{at}.run must be a command: text, or a list of arguments"));
    }
    let format = Format::parse(&text(field(tool, "format")));
    if format.is_none_or(|format| format.finds_vulnerable() != vulnerable) {
        let known = Format::ALL.into_iter().filter(|format| format.finds_vulnerable() == vulnerable);
        let known: Vec<String> = known.map(|format| format!("'{}'", format.name())).collect();
        problems.push(format!("{at}.format must be {}: what its output is read as", one_of(&known)));
    }
    for name in ["tool", "get"] {
        let value = field(tool, name);
        if !value.is_null() && value.as_str().is_none_or(|value| value.trim().is_empty()) {
            problems.push(format!("{at}.{name} must be text"));
        }
    }
}

/// The commands that install a fix, one after another; the first ones name the package.
fn check_fix(fix: &Value, at: &str, problems: &mut Vec<String>) {
    if fix.is_null() {
        return;
    }
    let commands = fix.as_array().filter(|commands| !commands.is_empty() && commands.iter().all(is_command));
    let Some(commands) = commands else {
        problems.push(format!(
            "{at} must be a list of commands, e.g. [\"go get {{package}}@{{version}}\", \"go mod tidy\"]"
        ));
        return;
    };
    if !commands.iter().any(|command| words(command).iter().any(|word| word.contains(AUDIT_PACKAGE))) {
        problems.push(format!(
            "{at} must say {AUDIT_PACKAGE} where the package's name goes (and {{version}} for its version)"
        ));
    }
}
