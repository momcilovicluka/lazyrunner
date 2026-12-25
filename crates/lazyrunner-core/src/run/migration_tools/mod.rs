//! The migrations of a command app (#95): what Alembic and Django are asked, how their answers are read, and what
//! moves the database. A list is made of questions that write nothing to it, one after another; a move asks them again
//! first, so it only runs when the database is still where it was when its yes was given. What a list prints is
//! believed only whole: a line that should be a migration and can't be read fails it, so nothing pending is left out.

mod alembic;
mod django;
mod files;
mod hide;
mod steps;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

pub use crate::profile::migrated::{Migrated, Tool};
pub use files::{keep_link, saved_links, with_files};
pub use hide::Hide;
pub use steps::{makes_data, steps};

use super::migrations::Migration;

/// What a migration comes after: every one it needs, those that going back to takes it with them (its parents; for
/// Django the ones of its own app), and its file when it's known.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Link {
    pub after: Vec<String>,
    pub follows: Vec<String>,
    pub file: Option<PathBuf>,
}

/// What a list found: the migrations, each after those it needs, and how they hang together, by id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    pub items: Vec<Migration>,
    pub links: HashMap<String, Link>,
}

/// The tool of a context that isn't EF Core's: what runs it, what its database is called - lazyrunner doesn't know
/// which one the app's settings name - and how its migrations hang together.
#[derive(Clone, Debug)]
pub struct Set {
    pub tool: Tool,
    pub command: Vec<String>,
    pub database: String,
    pub links: HashMap<String, Link>,
}

/// Where a move goes: a migration's id, and whether back to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target<'a> {
    pub id: &'a str,
    pub back: bool,
}

/// What a tool is asked for its list, one question after another.
pub fn questions(tool: Tool) -> &'static [&'static [&'static str]] {
    match tool {
        Tool::Alembic => &alembic::QUESTIONS,
        Tool::Django => &django::QUESTIONS,
    }
}

/// Why the tool isn't asked in `folder` at all: something there would make its list write to the database, or tell
/// of several databases as if they were one.
pub fn refusal(set: &Set, folder: &Path, env: &[(String, String)]) -> Option<String> {
    match set.tool {
        Tool::Alembic => alembic::refusal(&set.command, folder, env),
        Tool::Django => None,
    }
}

/// Whether the next question can be asked after question `at` got this answer, else why not.
pub fn accepted(tool: Tool, at: usize, lines: &[String], code: Option<i32>) -> Result<(), String> {
    if tool == Tool::Alembic && at == alembic::VERSION {
        alembic::check_version(lines, code)?;
    }
    if code == Some(0) { Ok(()) } else { Err(failure(tool, lines, code)) }
}

/// The migrations its answers tell of.
pub fn read(tool: Tool, answers: &[Vec<String>]) -> Result<Listed, String> {
    match tool {
        Tool::Alembic => alembic::read(answers),
        Tool::Django => django::read(answers),
    }
}

/// The words that move the database: everything pending, or to one migration. An id that the tool could take for
/// something else - an option, a word of its own - is refused.
pub fn moving(tool: Tool, target: Option<Target>) -> Result<Vec<String>, String> {
    match tool {
        Tool::Alembic => alembic::moving(target),
        Tool::Django => django::moving(target),
    }
}

/// Whether the tool says on this line that it begins a migration (Django: that it's done with one).
pub fn moves_on(tool: Tool, line: &str) -> bool {
    match tool {
        Tool::Alembic => line.contains("Running upgrade ") || line.contains("Running downgrade "),
        Tool::Django => {
            let line = line.trim_start();
            (line.starts_with("Applying ") || line.starts_with("Unapplying ")) && line.contains("...")
        }
    }
}

/// What the tool is called where the view says what runs.
pub fn program(tool: Tool) -> &'static str {
    match tool {
        Tool::Alembic => "alembic",
        Tool::Django => "manage.py",
    }
}

/// What of the app says which database it is.
pub fn says_database(tool: Tool) -> &'static str {
    match tool {
        Tool::Alembic => "env.py says",
        Tool::Django => "settings say",
    }
}

/// What a yes to going back says that it does.
pub fn going_back(tool: Tool) -> &'static str {
    match tool {
        Tool::Alembic => "Their downgrade() runs - that can drop tables, columns and the data in them.",
        Tool::Django => "Django unapplies them - that can drop tables, columns and the data in them.",
    }
}

fn is_plain(name: &str) -> bool {
    static PLAIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\w[\w.-]*$").expect("a valid pattern"));
    PLAIN.is_match(name)
}

/// What went wrong, in the tool's words: what it says failed, else the last error of its traceback, else that it ended
/// and its last line.
pub fn failure(tool: Tool, lines: &[String], code: Option<i32>) -> String {
    static RAISED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:(?:[A-Za-z_]\w*\.)+[A-Z]\w*|[A-Z]\w*(?:Error|Exception))(?:: |$)").expect("a valid pattern")
    });
    let said: Vec<&str> = lines.iter().map(|line| line.trim()).filter(|line| !line.is_empty()).collect();
    let failed = said.iter().rev().find_map(|line| line.strip_prefix(alembic::FAILED));
    let raised = said.iter().rev().find(|line| RAISED.is_match(line)).copied();
    if let Some(why) = failed.or(raised) {
        return why.to_string();
    }
    let ended = code.map_or_else(|| "was stopped".to_string(), |code| format!("exited with code {code}"));
    match said.last() {
        Some(last) => format!("{} {ended} after: {last}", program(tool)),
        None => format!("{} {ended} and said nothing", program(tool)),
    }
}

impl Set {
    /// Where the migrations go for `target`, by their places in `items`: whether back, and which, in the order they
    /// go; none when the database is there already.
    pub fn moves(&self, items: &[Migration], target: usize) -> Option<(bool, Vec<usize>)> {
        let places: HashMap<&str, usize> = items.iter().enumerate().map(|(at, item)| (item.id.as_str(), at)).collect();
        let applied = |at: &usize| items[*at].applied == Some(true);
        let linked = |at: usize, of: fn(&Link) -> &Vec<String>| {
            let ids = self.links.get(&items[at].id).map(of).into_iter().flatten();
            ids.filter_map(|id| places.get(id.as_str()).copied()).collect::<Vec<usize>>()
        };
        if items.get(target)?.applied != Some(true) {
            let needed = reached(items.len(), vec![target], |at| linked(at, |link| &link.after));
            return Some((false, needed.into_iter().filter(|at| !applied(at)).collect()));
        }
        let mut needing: Vec<Vec<usize>> = vec![Vec::new(); items.len()];
        for at in 0..items.len() {
            linked(at, |link| &link.after).into_iter().for_each(|needed| needing[needed].push(at));
        }
        let next = (0..items.len()).filter(|at| linked(*at, |link| &link.follows).contains(&target)).collect();
        let mut back = reached(items.len(), next, |at| needing[at].clone());
        back.retain(applied);
        back.reverse();
        (!back.is_empty()).then_some((true, back))
    }
}

/// Every place that `next` leads to from `start`, itself too, in the list's order.
fn reached(count: usize, start: Vec<usize>, next: impl Fn(usize) -> Vec<usize>) -> Vec<usize> {
    let (mut seen, mut open) = (vec![false; count], start);
    while let Some(at) = open.pop() {
        if !std::mem::replace(&mut seen[at], true) {
            open.extend(next(at));
        }
    }
    (0..count).filter(|at| seen[*at]).collect()
}

#[cfg(test)]
mod tests;
