//! What a command app's log hasn't shown the stack map yet, on its start sheet (#94): while no call of its HTTP client
//! was seen, what turns each client's log on, and the same for the database commands of an app that uses one. They're
//! said, never set: the app logs more once they are.

use lazyrunner_core::profile::outgoing::Log;
use lazyrunner_core::profile::{App, AppKind};
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::app::AppState;

use super::{Row, heading};

pub fn rows(controller: &Controller, app: &App, state: &AppState) -> Vec<Row> {
    let AppKind::Command(command) = &app.kind else { return Vec::new() };
    let mut rows = Vec::new();
    if !state.outgoing.logged {
        rows.extend(suggested("Calls · none in its log yet, what logs them:", &command.calls));
    }
    if !state.sql.seen && controller.database_users().contains(&app.key) {
        rows.extend(suggested("Database commands · none in its log yet, what logs them:", &command.database.sql));
    }
    rows
}

fn suggested(title: &str, log: &Log) -> Vec<Row> {
    if log.lines.is_empty() || log.turn_on.is_empty() {
        return Vec::new();
    }
    let each = log.turn_on.iter().map(|(library, how)| Row::Suggested { key: library.clone(), value: how.clone() });
    std::iter::once(heading(title, false)).chain(each).collect()
}
