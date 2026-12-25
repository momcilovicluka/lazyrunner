//! The migrations of the command apps (#95), Alembic's and Django's, in the same view as EF Core's: their contexts,
//! found by the profile without running anything, and their jobs - each a talk with the tool, a question at a time.
//! A move lists first and goes on only when what it would do is still what the yes was for: Django finds its own way,
//! so on a database that has moved since, the same words could go back instead of on.

use std::time::Instant;

use serde_json::Value;

use super::Controller;
use super::migrations::{EfJob, Work};
use crate::output::Hue;
use crate::profile::{App, Command};
use crate::run::Tag;
use crate::run::child::Child;
use crate::run::migration_tools::{self, Hide, Listed, Migrated, Set, Target};
use crate::run::migrations::{Context, Status};

/// How far a job is with its tool: the answers it has, what of them isn't shown, when it began.
pub(super) struct Talk {
    answers: Vec<Vec<String>>,
    hide: Hide,
    since: Instant,
    doing: String,
}

impl Talk {
    /// The tool and the word it's asked: `alembic current`, `manage.py migrate`.
    pub(super) fn doing(&self) -> &str {
        &self.doing
    }

    pub(super) fn shown(&self, line: &str) -> String {
        self.hide.line(line)
    }
}

impl Controller {
    /// A context for each command app that says what makes its migrations, named for its tool - and its app, when
    /// several use the same one.
    pub(super) fn tool_contexts(&self) -> Vec<Context> {
        let with = |app| -> Option<(&App, &Command, &Migrated)> {
            let command = App::command(app)?;
            Some((app, command, command.migrations.as_ref()?))
        };
        let apps: Vec<_> = self.apps.iter().filter_map(with).collect();
        let context = |(app, command, migrated): &(&App, &Command, &Migrated)| {
            let tool = migrated.tool;
            let alone = apps.iter().filter(|(.., other)| other.tool == tool).count() == 1;
            let name = if alone { tool.name().to_string() } else { format!("{} ({})", tool.name(), app.key) };
            let set = Set {
                tool,
                command: migrated.command.clone(),
                database: format!("{}'s database", app.name),
                links: Default::default(),
            };
            Context::of_tool(&app.key, &name, self.root.join(&command.cwd), set)
        };
        apps.iter().map(context).collect()
    }

    /// Starts a job of a context that has a tool, with its first question.
    pub(super) fn start_talk(&mut self, work: Work) {
        let Some((context, set)) = self.context(work.key()).and_then(|context| Some((context, context.tool.as_ref()?)))
        else {
            return;
        };
        let env = self.app(&context.app).map(|app| app.env.clone()).unwrap_or_default();
        if let Some(why) = migration_tools::refusal(set, &context.project, &env) {
            return self.talk_failed(&work, why);
        }
        let status = if matches!(work, Work::Update { .. }) { Status::Migrating } else { Status::Loading };
        if let Some(context) = self.context_mut(work.key()) {
            context.status = status;
        }
        let talk = Talk { answers: Vec::new(), hide: Hide::of(&env), since: (self.now)(), doing: String::new() };
        self.ask(work, talk);
    }

    /// The next question of a list.
    fn ask(&mut self, work: Work, talk: Talk) {
        let Some(tool) = self.context(work.key()).and_then(|context| Some(context.tool.as_ref()?.tool)) else { return };
        let question = migration_tools::questions(tool)[talk.answers.len()];
        self.run_tool(work, talk, question.iter().map(|word| word.to_string()).collect());
    }

    /// Runs the context's tool with these words, in the app's folder with its env.
    fn run_tool(&mut self, work: Work, mut talk: Talk, words: Vec<String>) {
        let Some(context) = self.context_mut(work.key()) else { return };
        context.output.clear();
        let Some(set) = context.tool.clone() else { return };
        let key = context.app.clone();
        let Some(app) = self.app(&key).cloned() else { return };
        let asked = words.first().map_or("", |word| word.trim_start_matches('-'));
        talk.doing = format!("{} {asked}", migration_tools::program(set.tool));
        let words: Vec<String> = set.command.iter().cloned().chain(words).collect();
        self.next_job += 1;
        let id = self.next_job;
        let child = self.commands.migrations(&self.root, &app, &words).and_then(|spec| {
            Ok(Child::spawn(&spec, Tag::Migration { job: id }, self.events.clone(), self.guard.as_ref())?)
        });
        match child {
            Ok(child) => {
                let started = talk.since;
                self.migration_jobs.push(EfJob { id, work, started, lines: Vec::new(), child, talk: Some(talk) });
            }
            Err(error) => {
                let why = talk.shown(&format!("{} couldn't start ({error})", migration_tools::program(set.tool)));
                self.talk_failed(&work, why);
            }
        }
    }

    /// The tool has answered: on to the next question, to what the list is for, or done with a move.
    pub(super) fn tool_answered(&mut self, job: EfJob, mut talk: Talk, code: Option<i32>) {
        self.migration_retry.done(job.work.key());
        let Some(set) = self.context(job.work.key()).and_then(|context| context.tool.clone()) else { return };
        let (tool, asked) = (set.tool, migration_tools::questions(set.tool).len());
        if talk.answers.len() == asked {
            if let Work::Update { context, what, .. } = job.work {
                let failure = (code != Some(0)).then(|| migration_tools::failure(tool, &job.lines, code));
                self.updated(&context, &what, &set.database, failure);
            }
            return;
        }
        if let Err(why) = migration_tools::accepted(tool, talk.answers.len(), &job.lines, code) {
            return self.talk_failed(&job.work, why);
        }
        talk.answers.push(job.lines);
        if talk.answers.len() < asked {
            return self.ask(job.work, talk);
        }
        match migration_tools::read(tool, &talk.answers) {
            Ok(listed) => self.talk_listed(job.work, talk, listed, &set.database),
            Err(why) => self.talk_failed(&job.work, why),
        }
    }

    /// The list is whole: what a check is for; a move goes on when it's still the one that was agreed to.
    fn talk_listed(&mut self, work: Work, talk: Talk, listed: Listed, db: &str) {
        let Some(context) = self.context_mut(work.key()) else { return };
        let folder = context.project.clone();
        let Some(set) = context.tool.as_mut() else { return };
        let tool = set.tool;
        set.links = migration_tools::with_files(tool, &folder, listed.links);
        let Work::Update { context: key, target, what } = &work else {
            return self.checked(work.key(), listed.items, db);
        };
        context.items = listed.items;
        let (back, planned) = context.planned(target.as_deref());
        if !context.run.as_ref().is_some_and(|run| (run.back, &run.planned) == (back, &planned)) {
            let (items, name) = (context.items.clone(), context.name.clone());
            context.run = None;
            self.checked(key, items, db);
            let why = "has moved since it was checked, so nothing was run - look at it again, then say yes again";
            self.add_log(format!("! Migrating {name}: {db} {why}"), Hue::Yellow);
            self.notifications
                .push(("Migration not run".into(), format!("{name}: {db} has moved since it was checked")));
            return;
        }
        let name = context.name.clone();
        match migration_tools::moving(tool, target.as_deref().map(|id| Target { id, back })) {
            Ok(words) => {
                self.add_log(format!("Migrating {name} on {db}: {what}…"), Hue::Cyan);
                self.forget_check(work.key(), db);
                self.run_tool(work, talk, words);
            }
            Err(why) => self.talk_failed(&work, why),
        }
    }

    /// A move begins: the check kept of this context isn't of the database any more, whatever comes of the move - also
    /// when lazyrunner is closed before it's over.
    fn forget_check(&mut self, key: &str, db: &str) {
        if let Some(context) = self.context_mut(key) {
            context.checked_at = None;
        }
        let path = self.saved_checks_path();
        let Some(mut saved) = crate::json::read(&path) else { return };
        if saved.get_mut(db).and_then(Value::as_object_mut).and_then(|checks| checks.remove(key)).is_none() {
            return;
        }
        if let Err(error) = crate::config::write(&path, &saved) {
            self.add_log(format!("Couldn't forget the last migrations check: {error}"), Hue::Yellow);
        }
    }

    /// What answers in the place of the apps' tools, for the screen's tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn answer_with(&mut self, commands: std::sync::Arc<dyn crate::run::tools::Commands>) {
        self.commands = commands;
    }

    /// The tool couldn't be asked, or its answer couldn't be read, before any move began: nothing is known of the
    /// database now, so the list of an earlier check goes. When it was to be asked where a move had left it, what
    /// became of that move is said too.
    fn talk_failed(&mut self, work: &Work, why: String) {
        let now = (self.now)();
        let moving = matches!(work, Work::Update { .. });
        let Some(context) = self.context_mut(work.key()) else { return };
        let since_a_move = !moving && context.checked_at.is_none();
        let why = match context.run.as_ref().and_then(|run| run.ended.as_ref()).filter(|_| since_a_move) {
            Some((_, Some(failure))) => {
                format!("the move failed ({failure}), and where it left the database isn't known: {why}")
            }
            Some((_, None)) => format!("the move is done, but it couldn't be checked: {why}"),
            None => why,
        };
        (context.status, context.error) = (Status::Error, why.clone());
        context.items.clear();
        if let Some(run) = context.run.as_mut().filter(|run| moving && run.ended.is_none()) {
            run.ended = Some((now, Some(why.clone())));
        }
        let name = context.name.clone();
        if moving {
            self.add_log(format!("✗ Migrating {name} failed before it moved anything: {why}"), Hue::Red);
            self.notifications.push(("Migration failed".into(), name));
        } else {
            self.add_log(format!("✗ Migrations of {name}: {why}"), Hue::Red);
        }
    }
}
