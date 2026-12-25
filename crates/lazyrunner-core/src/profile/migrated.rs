//! A command app's or a preset's `"migrations"` (#95): the tool its database migrations are made with and the command
//! that runs it - or false, for an app the migrations view leaves out. Only a tool whose list never writes to the
//! database is here: diesel, golang-migrate and Liquibase make their own table just by being asked.

use serde_json::Value;

use super::check::{FIELDS as KNOWN, known_fields, one_of, texts};
use super::load::words;
use crate::json::{field, text};

/// The field's name, and its own fields.
pub const MIGRATIONS: &str = "migrations";
pub const FIELDS: [&str; 2] = ["tool", "command"];

const EXAMPLE: &str = "{ \"tool\": \"alembic\", \"command\": \"alembic\" }";

/// What an app's migrations are made with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Alembic,
    Django,
}

impl Tool {
    pub const ALL: [Self; 2] = [Self::Alembic, Self::Django];

    pub fn name(self) -> &'static str {
        match self {
            Self::Alembic => "alembic",
            Self::Django => "django",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.name() == name)
    }
}

/// A command app's migrations: the tool, and the command its own words go after (`alembic`, `python manage.py`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Migrated {
    pub tool: Tool,
    pub command: Vec<String>,
}

impl Migrated {
    /// An app's `"migrations"`, when it's one: not `false`, and with a tool and a command.
    pub fn read(migrations: &Value) -> Option<Self> {
        let command = words(field(migrations, "command"));
        Some(Self {
            tool: Tool::parse(&text(field(migrations, "tool")))?,
            command: (!command.is_empty()).then_some(command)?,
        })
    }
}

pub fn check(migrations: &Value, at: &str, problems: &mut Vec<String>) {
    if migrations.is_null() || migrations.as_bool() == Some(false) {
        return;
    }
    if !migrations.is_object() {
        problems
            .push(format!("{at} must be an object, e.g. {EXAMPLE}, or false to leave it out of the migrations view"));
        return;
    }
    known_fields(migrations, KNOWN.tool_migrations, at, problems);
    let tool = field(migrations, "tool");
    if Tool::parse(&text(tool)).is_none() {
        let names: Vec<String> = Tool::ALL.iter().map(|tool| format!("'{}'", tool.name())).collect();
        problems.push(format!("{at}.tool must be {} (it is '{}')", one_of(&names), text(tool)));
    }
    let command = field(migrations, "command");
    if !(command.is_string() || texts(command)) || words(command).is_empty() {
        problems.push(format!("{at}.command must be a command: what runs the tool, e.g. \"python manage.py\""));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::preset;
    use super::*;
    use crate::testing::{TempDir, write};

    fn problems(migrations: &Value) -> Vec<String> {
        let mut problems = Vec::new();
        check(migrations, "apps[0].migrations", &mut problems);
        problems
    }

    #[test]
    fn migrations_name_a_tool_and_the_command_that_runs_it() {
        let django = json!({ "tool": "django", "command": "python manage.py" });
        assert!(problems(&django).is_empty());
        let read = Migrated::read(&django).unwrap();
        assert_eq!((read.tool, read.command), (Tool::Django, vec!["python".to_string(), "manage.py".into()]));
        let listed = json!({ "tool": "alembic", "command": ["alembic", "-c", "my db/alembic.ini"] });
        assert!(problems(&listed).is_empty());
        assert_eq!(Migrated::read(&listed).unwrap().command[2], "my db/alembic.ini", "a word of its own");
    }

    #[test]
    fn false_and_nothing_are_no_migrations_and_no_problem() {
        for none in [json!(false), Value::Null] {
            assert!(problems(&none).is_empty());
            assert_eq!(Migrated::read(&none), None);
        }
    }

    #[test]
    fn a_mistake_says_what_belongs_there() {
        assert!(problems(&json!(true))[0].contains("must be an object"));
        let unknown = problems(&json!({ "tool": "diesel", "command": "diesel" }));
        assert_eq!(unknown, ["apps[0].migrations.tool must be 'alembic' or 'django' (it is 'diesel')"]);
        assert!(problems(&json!({ "tool": "django" }))[0].contains("command must be a command"));
        assert!(problems(&json!({ "tool": "django", "command": [1] }))[0].contains("command must be a command"));
        let more = json!({ "tool": "django", "command": "python manage.py", "contexts": [] });
        assert_eq!(problems(&more).len(), 1, "one of EF Core's");
        assert_eq!(Migrated::read(&json!({ "tool": "diesel", "command": "diesel" })), None);
    }
    #[test]
    fn pythons_preset_finds_alembic_and_django_by_what_the_folder_has() {
        let temp = TempDir::new("preset-migrations");
        let python = preset::bundled().into_iter().find(|preset| text(field(preset, "id")) == "python").unwrap();
        let app = json!({ "key": "pricing", "type": "command", "preset": "python" });
        let found = |name: &str, file: &str, says: &str| {
            write(temp.join(name).join(file), says);
            Migrated::read(&preset::apply(&app, &python, Some(&temp.join(name)))["migrations"]).map(|found| found.tool)
        };
        assert_eq!(found("alembic", "alembic.ini", "[alembic]"), Some(Tool::Alembic));
        let django = "from django.core.management import execute_from_command_line";
        assert_eq!(found("django", "manage.py", django), Some(Tool::Django));
        assert_eq!(found("flask", "manage.py", "from flask_script import Manager"), None, "another manage.py");
        assert_eq!(found("plain", "main.py", ""), None);
        let off = json!({ "key": "pricing", "type": "command", "preset": "python", "migrations": false });
        let off = preset::apply(&off, &python, Some(&temp.join("django")));
        assert_eq!(Migrated::read(&off["migrations"]), None, "turned off");
    }
}
