//! What the diagnostics zip says without saying whose it is: it is attached to public issues, so the project's names
//! (its apps, suites, branches, databases, folders), code, queries, paths and addresses are taken out, not only its
//! passwords. The log keeps what lazyrunner did and when; settings and the profile keep their shape.

use std::sync::LazyLock;

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::secrets::mask_text;
use regex::{Captures, Regex};
use serde_json::{Map, Value, json};

/// A name shorter than this would be found inside everything else.
const SHORTEST_NAME: usize = 3;
/// What stands for a text that isn't shown.
const TEXT: &str = "…";
/// Settings whose text is one of lazyrunner's own words, or a tool's or a theme's name.
const PLAIN_SETTINGS: [&str; 9] =
    ["theme", "layout", "frameRate", "columnView", "rewindPinned", "changelogSeen", "tunnelTool", "gitTool", "editor"];
/// The profile's fields whose text is one of lazyrunner's own words.
const PLAIN_FIELDS: [&str; 2] = ["type", "preset"];
/// The profile's fields named by the project: only how many there are is said.
const NAMED_FIELDS: [&str; 3] = ["env", "settings", "commands"];

/// What gives a project away whatever its names are, and what stands for it. In this order: a path has names in it.
static ANYWHERE: LazyLock<[(Regex, &str); 12]> = LazyLock::new(|| {
    let pattern = |pattern: &str| Regex::new(pattern).expect("a valid pattern");
    [
        (pattern(r#"(?i)\b[a-z][a-z0-9+.-]*://[^\s"'<>)]+"#), "<url>"),
        (pattern(r"\S+ @ \S+"), "<database>"),
        (pattern(r"(?i)[a-z0-9._%+-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)+"), "<email>"),
        (pattern(r"(?i)\b[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}\b"), "<id>"),
        (pattern(r"\b\d{1,3}(?:\.\d{1,3}){3}\b"), "<address>"),
        (pattern(r#""[^"]*""#), "\"…\""),
        (pattern(r"(^|[\s(\[:=])'[^']*'"), "${1}'…'"),
        (pattern(r"@[\w.-]+/[\w.-]+"), "<package>"),
        // C:\… and \\server\share, then src\app or api/orders - not a lone / between words.
        (pattern(r#"(?i)(?:\b[a-z]:[\\/]|\\\\)[^\s"'<>|]*"#), "<path>"),
        (pattern(r"[^\s/\\(]*[/\\][^\s/\\)][^\s)]*"), "<path>"),
        // Acme.Orders.Tests: a namespace, a project, a class.
        (pattern(r"\b[A-Z]\w*(?:\.[A-Z]\w*)+\b"), "<name>"),
        // Plan.cs, order-list.component.html: a file of the project's.
        (
            pattern(
                r"(?i)\b[\w-]+(?:\.[\w-]+)*\.(?:cs|csproj|slnx?|tsx?|jsx?|vue|py|go|rs|java|kt|sql|razor|cshtml|html|s?css|bacpac|bak)\b",
            ),
            "<file>",
        ),
    ]
});
/// What is left of a project's names once its known ones are out: a suite not listed yet, by the line about it, an npm
/// script, and any word written LikeThis.
static UNKNOWN: LazyLock<[(Regex, &str); 5]> = LazyLock::new(|| {
    let pattern = |pattern: &str| Regex::new(pattern).expect("a valid pattern");
    [
        (pattern(r"^(\S )[^:]+?( (?:\(\d+ tests? again\) )?- \d+ (?:passed|failed)\b)"), "${1}<suite>${2}"),
        (pattern(r"^(✗ )[^:<]+(: (?:Test |no results))"), "${1}<suite>${2}"),
        (pattern(r"^(Running tests: |Running the tests in )[^\d<,][^,]*"), "${1}<suite>"),
        (pattern(r"\(\S+ watches the files"), "(<script> watches the files"),
        (pattern(r"\b[A-Z][a-z0-9]+(?:[A-Z]+[a-z0-9]+)+\b"), "<name>"),
    ]
});
/// Words written LikeThis that lazyrunner says itself.
const OWN_WORDS: [&str; 8] =
    ["GitHub", "SqlPackage", "TypeScript", "JavaScript", "PowerShell", "SignalR", "DevTools", "MsBuild"];
/// lazyrunner's own pages: said as they are.
static OWN_ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"https://github\.com/momcilovicluka/lazyrunner(?:[/#?][^\s]*)?(?:\s|$)").expect("a valid pattern")
});
/// Stands for one of them while the rest is taken out (a character no text has).
const SHIELD: &str = "\u{E000}";
/// An agent's call: who made it, and the first word of what it does - the rest is a query, a test, a request.
static CALL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^▸ ([\w-]+)[^:]*: (?:the )?([a-z]+)").expect("a valid pattern"));

/// The names to take out of a text.
pub struct Scrub {
    names: Vec<(Regex, String)>,
}

impl Scrub {
    pub fn new(controller: &Controller) -> Self {
        let mut names: Vec<(String, String)> = Vec::new();
        let mut add = |name: &str, shown: &str| {
            if name.trim().chars().count() >= SHORTEST_NAME {
                names.push((name.trim().to_string(), shown.to_string()));
            }
        };
        let last = |path: &std::path::Path| path.file_name().map(|name| name.to_string_lossy().into_owned());
        for (index, app) in controller.apps.iter().enumerate() {
            add(&app.name, &format!("<app {}>", index + 1));
        }
        for suite in controller.suites.iter().flatten() {
            add(&suite.name, "<suite>");
        }
        for context in controller.contexts.iter().flatten() {
            add(&context.name, "<context>");
        }
        for task in &controller.project.tasks {
            add(&task.name, "<task>");
        }
        add(&controller.project.name, "<project>");
        add(&controller.project.id, "<project>");
        add(&controller.branch, "<branch>");
        if let Some(label) = &controller.db_label {
            for part in std::iter::once(label.as_str()).chain(label.split(" @ ")) {
                add(part, "<database>");
            }
        }
        add(&controller.root.to_string_lossy(), "<folder>");
        add(&last(&controller.root).unwrap_or_default(), "<folder>");
        for entry in controller.worktrees.entries.iter().flatten() {
            add(&entry.worktree.path.to_string_lossy(), "<folder>");
            add(&last(&entry.worktree.path).unwrap_or_default(), "<folder>");
            add(entry.worktree.branch.as_deref().unwrap_or_default(), "<branch>");
        }
        for user in ["USERNAME", "USER", "COMPUTERNAME", "HOSTNAME"] {
            add(&std::env::var(user).unwrap_or_default(), "<user>");
        }
        // The longest first: a branch may hold the project's name.
        names.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
        let whole = |name: &str| Regex::new(&format!(r"(?i)(^|[^\w]){}($|[^\w])", regex::escape(name)));
        Self { names: names.into_iter().filter_map(|(name, shown)| Some((whole(&name).ok()?, shown))).collect() }
    }

    /// `text` without the project in it: what gives any project away first (a namespace with a name taken out of its
    /// middle isn't one any more), then this one's names.
    pub fn text(&self, text: &str) -> String {
        let mut own: Vec<String> = Vec::new();
        let kept = OWN_ADDRESS.replace_all(text, |found: &Captures| {
            own.push(found[0].to_string());
            SHIELD.to_string()
        });
        let general = ANYWHERE
            .iter()
            .fold(mask_text(&kept), |text, (pattern, with)| pattern.replace_all(&text, *with).into_owned());
        let named = self.names.iter().fold(general, |mut text, (name, shown)| {
            // Twice: a name right after another shares the character between them.
            for _ in 0..2 {
                text = name
                    .replace_all(&text, |found: &Captures| format!("{}{shown}{}", &found[1], &found[2]))
                    .into_owned();
            }
            text
        });
        let unknown = UNKNOWN.iter().fold(named, |text, (pattern, with)| {
            let shown = |found: &Captures| {
                let mut shown = String::new();
                found.expand(with, &mut shown);
                if OWN_WORDS.contains(&&found[0]) { found[0].to_string() } else { shown }
            };
            pattern.replace_all(&text, shown).into_owned()
        });
        own.iter().fold(unknown, |text, address| text.replacen(SHIELD, address, 1))
    }

    /// lazyrunner's log without the project in it: the lines builds, tasks and tests wrote are only counted, and an
    /// agent's call says what it did, not on what.
    pub fn log(&self, controller: &Controller) -> String {
        let mut lines = Vec::new();
        let mut left_out = 0;
        for entry in &controller.log {
            let output = entry.task.is_some() || entry.text.starts_with(char::is_whitespace) || is_task(&entry.text);
            if output {
                left_out += 1;
                continue;
            }
            count(&mut lines, &mut left_out);
            let text = match (entry.hue, CALL.captures(&entry.text)) {
                (Hue::Magenta, Some(call)) => format!("▸ {}: {} {TEXT}", &call[1], &call[2]),
                (Hue::Magenta, None) => format!("▸ {TEXT}"),
                _ => self.text(&entry.text),
            };
            lines.push(format!("{} {text}", entry.time));
        }
        count(&mut lines, &mut left_out);
        lines.join("\n") + "\n"
    }
}

/// How many lines were left out since the last one shown.
fn count(lines: &mut Vec<String>, left_out: &mut usize) {
    if *left_out > 0 {
        lines.push(format!("         ({left_out} lines of output left out)"));
        *left_out = 0;
    }
}

/// A line of the box a task's run, or a hook, is shown in: its command.
fn is_task(text: &str) -> bool {
    text.starts_with(['╭', '│', '╰']) || text.starts_with("▸ hook ")
}

/// The settings: switches, numbers and lazyrunner's own words as they are, how many entries a list or a map has, and
/// only that a text is set.
pub fn settings(config: &Value) -> Value {
    let shown = |(key, value): (&String, &Value)| {
        let plain = PLAIN_SETTINGS.contains(&key.as_str());
        let value = match value {
            Value::String(text) if text.is_empty() || (plain && is_word(text)) => json!(text),
            Value::String(_) => json!(TEXT),
            Value::Array(items) => json!(entries(items.len())),
            Value::Object(map) => json!(entries(map.len())),
            other => other.clone(),
        };
        (key.clone(), value)
    };
    config.as_object().map_or(Value::Null, |map| Value::Object(map.iter().map(shown).collect()))
}

/// The profile's shape: which fields each app and task has, their types, ports and switches - no name, folder or
/// command.
pub fn profile(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let field = |(key, value): (&String, &Value)| {
                let value = match value {
                    Value::Object(named) if NAMED_FIELDS.contains(&key.as_str()) => json!(entries(named.len())),
                    Value::String(text) if PLAIN_FIELDS.contains(&key.as_str()) && is_word(text) => json!(text),
                    other => profile(other),
                };
                (key.clone(), value)
            };
            Value::Object(map.iter().map(field).collect::<Map<String, Value>>())
        }
        Value::Array(items) => Value::Array(items.iter().map(profile).collect()),
        Value::String(_) => json!(TEXT),
        other => other.clone(),
    }
}

fn entries(count: usize) -> String {
    format!("{count} {}", if count == 1 { "entry" } else { "entries" })
}

/// One word, not a path or a command.
fn is_word(text: &str) -> bool {
    text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_keeps_its_words_and_loses_what_names_a_project() {
        let scrub = Scrub { names: Vec::new() };
        for (text, left) in [
            ("spa\\package-lock.json changed since the last npm ci", "<path> changed since the last npm ci"),
            (
                "Reopening lazyrunner for D:\\Acme\\Shop (v1.2.3 installed)…",
                "Reopening lazyrunner for <path> (v1.2.3 installed)…",
            ),
            ("GET /orders/7 sent again → 200 in 52 ms", "GET <path> sent again → 200 in 52 ms"),
            ("unchanged - skipped (b / B force a full build)", "unchanged - skipped (b / B force a full build)"),
            ("✓ @acme/core - 31 passed (39s)", "✓ <suite> - 31 passed (39s)"),
            ("✗ Acme.Tests - 1 failed", "✗ <suite> - 1 failed"),
            ("✓ staff-portal - 31 passed (39s)", "✓ <suite> - 31 passed (39s)"),
            ("Running tests: staff-portal, up to 4 at once", "Running tests: <suite>, up to 4 at once"),
            ("Running tests: 13 test suites, up to 11 at once", "Running tests: 13 test suites, up to 11 at once"),
            ("StaffDbContext: 2 pending on Staff @ .\\SQL", "<name>: 2 pending on <database>"),
            ("SqlPackage installed - e exports now", "SqlPackage installed - e exports now"),
            (
                "Opening https://github.com/momcilovicluka/lazyrunner#readme",
                "Opening https://github.com/momcilovicluka/lazyrunner#readme",
            ),
            ("Opening https://github.com/acme/shop", "Opening <url>"),
            ("told jo@acme.example at 10.1.2.3", "told <email> at <address>"),
            ("no column 'Salary' in \"Staff\"", "no column '…' in \"…\""),
            ("it isn't there, so it won't start", "it isn't there, so it won't start"),
        ] {
            assert_eq!(scrub.text(text), left);
        }
    }

    #[test]
    fn settings_and_a_profile_keep_their_shape() {
        let config = json!({ "theme": "nerv", "editor": "C:\\Acme\\e.exe", "autoUpdate": true, "updateBranch": "",
            "githubToken": "ghx", "columnWidths": { "acme": 40 }, "hooks": [1, 2] });
        assert_eq!(
            settings(&config),
            json!({ "theme": "nerv", "editor": "…", "autoUpdate": true, "updateBranch": "",
                "githubToken": "…", "columnWidths": "1 entry", "hooks": "2 entries" })
        );
        let project = json!({ "name": "Acme", "apps": [{ "type": "dotnet", "project": "a/b.csproj", "port": 5000,
            "env": { "ACME_KEY": "k" } }] });
        assert_eq!(
            profile(&project),
            json!({ "name": "…", "apps": [{ "type": "dotnet", "project": "…", "port": 5000, "env": "1 entry" }] })
        );
    }
}
