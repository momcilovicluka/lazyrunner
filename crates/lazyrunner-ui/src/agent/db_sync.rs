//! The `database` tool's `sync` op: the servers the connection strings name next to secrets.json, as the database
//! screen's `a` card compares them (`lazyrunner_core::run::db_sync`). Without `apply` it answers the comparison -
//! each server, whether it answers (a quick TCP check, as the database screen's), and per database whether it's in
//! both, only on the server, or only in secrets.json (gone) - never a connection string or a password. With `apply`
//! (`add`, `remove` or `both`) and `"confirm": true` it makes secrets.json match as the card's `+`, `-` and `r` do:
//! never the connection string in use, nothing on a server touched.

use std::time::Duration;

use lazyrunner_core::output::Hue;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::db_sync::{self as sync, Row, Server};
use lazyrunner_core::run::secrets::Entry;
use serde_json::{Value, json};

use super::Refusal;
use super::drive::{confirm_first, confirmed};
use crate::screen::Ui;
use crate::screen::database::{self, Reach};

/// A server's databases read longer ago than this are read again.
const SIZES_STALE: Duration = Duration::from_secs(30);
/// What `apply` takes.
const APPLY: [&str; 3] = ["add", "remove", "both"];
/// Databases a confirm question names at most.
const NAMED_MOST: usize = 8;
const PENDING: &str = "some servers are still being checked or their databases read - call op sync again in a moment";

/// The connection strings, each server checked and its databases read when they aren't (or are old): in the
/// background, an answer saying so meanwhile.
fn refreshed(ui: &mut Ui, controller: &mut Controller) -> Result<Vec<Entry>, Refusal> {
    if controller.secrets_file().is_none() {
        return Err(("not_found", "no secrets.json: no API has a UserSecretsId".into()));
    }
    let entries = controller.sync_entries();
    if entries.is_empty() {
        return Err(("not_found", "no SQL connection strings in secrets.json".into()));
    }
    let unchecked = entries.iter().any(|entry| database::reach_of(ui, &entry.server).is_none());
    if unchecked {
        ui.db_reach = Some(database::check(&entries));
    }
    let mut servers: Vec<String> = entries.iter().map(|entry| entry.server.clone()).collect();
    servers.dedup_by(|one, other| one.eq_ignore_ascii_case(other));
    for server in servers {
        let stale = controller
            .sizes(&server)
            .is_none_or(|sizes| sizes.reading.is_none() && sizes.at.is_none_or(|at| at.elapsed() > SIZES_STALE));
        if stale && database::reach_of(ui, &server) != Some(Reach::Down) {
            controller.measure(&server);
        }
    }
    Ok(entries)
}

fn rows(ui: &Ui, controller: &Controller, entries: &[Entry]) -> Vec<Row> {
    controller.sync_rows(entries, |server| database::reach_of(ui, server) == Some(Reach::Down))
}

/// Whether a server is still being checked, or its databases read.
fn pending(ui: &Ui, rows: &[Row]) -> bool {
    rows.iter().any(|row| match row {
        Row::Server { server, state } => {
            *state == Server::Reading || database::reach_of(ui, server) == Some(Reach::Checking)
        }
        _ => false,
    })
}

/// A server's answer to the TCP check, as the answer says it.
fn answers(ui: &Ui, server: &str) -> Value {
    match database::reach_of(ui, server) {
        Some(Reach::Up(ms)) => json!({ "answers": true, "ms": ms }),
        Some(Reach::Down) => json!({ "answers": false }),
        Some(Reach::Checking) => json!({ "answers": "checking" }),
        None => json!({ "answers": "unknown", "why": "a local instance or a pipe: not checked" }),
    }
}

/// The comparison, server by server.
pub fn read(ui: &mut Ui, controller: &mut Controller) -> Result<Value, Refusal> {
    let entries = refreshed(ui, controller)?;
    let rows = rows(ui, controller, &entries);
    let mut servers: Vec<Value> = Vec::new();
    for row in &rows {
        match row {
            Row::Server { server, state } => {
                let mut said = answers(ui, server);
                said["server"] = json!(server);
                match state {
                    Server::Answers(count) => said["databases_on_server"] = json!(count),
                    Server::Down(count) => said["connection_strings"] = json!(count),
                    Server::Reading => {
                        said["reading"] = json!(true);
                        let error = controller.sizes(server).and_then(|sizes| sizes.error.clone());
                        said["error"] = json!(error);
                    }
                }
                said["databases"] = json!([]);
                servers.push(said);
            }
            database => {
                let (state, active) = match database {
                    Row::Both { active, .. } => ("both", *active),
                    Row::Missing { .. } => ("only_on_server", false),
                    Row::Gone { active, .. } => ("gone", *active),
                    Row::Server { .. } => continue,
                };
                let name = database.names().map(|(_, name)| name).unwrap_or_default();
                if let Some(Value::Array(list)) = servers.last_mut().map(|server| &mut server["databases"]) {
                    list.push(json!({ "database": name, "state": state, "in_use": active }));
                }
            }
        }
    }
    Ok(json!({
        "servers": servers,
        "to_add": sync::missing(&rows).len(),
        "to_take_out": sync::gone(&rows).len(),
        "apply": "add (the only_on_server ones), remove (the gone ones, never the one in use) or both, with confirm",
        "note": pending(ui, &rows).then_some(PENDING),
    }))
}

/// Up to `NAMED_MOST` databases by name, and how many more.
fn named(wanted: &[(String, String)]) -> String {
    let mut names: Vec<String> =
        wanted.iter().take(NAMED_MOST).map(|(server, database)| format!("{database} @ {server}")).collect();
    if wanted.len() > NAMED_MOST {
        names.push(format!("{} more", wanted.len() - NAMED_MOST));
    }
    names.join(", ")
}

/// Makes secrets.json match the servers: `apply` add, remove or both, after `"confirm": true`.
pub fn apply(ui: &mut Ui, controller: &mut Controller, args: &Value) -> Result<String, Refusal> {
    let apply = args["apply"].as_str().filter(|apply| APPLY.contains(apply));
    let Some(apply) = apply else {
        return Err(("bad_args", format!("\"apply\" is one of {}", APPLY.join(", "))));
    };
    let entries = refreshed(ui, controller)?;
    let rows = rows(ui, controller, &entries);
    if pending(ui, &rows) {
        return Err(("busy", PENDING.into()));
    }
    let adds = if apply == "remove" { Vec::new() } else { sync::missing(&rows) };
    let outs = if apply == "add" { Vec::new() } else { sync::gone(&rows) };
    if adds.is_empty() && outs.is_empty() {
        return Err(("nothing_to_do", "secrets.json already matches the servers for that".into()));
    }
    if !confirmed(args) {
        let mut parts = Vec::new();
        if !adds.is_empty() {
            parts.push(format!("adds connection strings (not in use) for {}", named(&adds)));
        }
        if !outs.is_empty() {
            parts.push(format!("takes the connection strings to {} out", named(&outs)));
        }
        return Err(confirm_first(&format!(
            "syncing secrets.json {} (nothing on a server is touched) -",
            parts.join(" and ")
        )));
    }
    let mut done = Vec::new();
    if !outs.is_empty() {
        let mut servers: Vec<String> = outs.iter().map(|(server, _)| server.clone()).collect();
        servers.dedup_by(|one, other| one.eq_ignore_ascii_case(other));
        for server in servers {
            let databases: Vec<String> =
                outs.iter().filter(|(of, _)| of.eq_ignore_ascii_case(&server)).map(|(_, db)| db.clone()).collect();
            controller.forget_connections(&server, &databases).map_err(|why| ("refused", why))?;
        }
        done.push(format!("took {} connection string(s) out", outs.len()));
    }
    if !adds.is_empty() {
        let path = controller.secrets_file().ok_or_else(|| ("not_found", "no secrets.json".to_string()))?;
        let (added, failed) = sync::add(&path, &entries, &adds);
        for why in &failed {
            controller.add_log(format!("✗ {why}"), Hue::Red);
        }
        if added > 0 {
            controller.add_log(sync::added_said(added), Hue::Cyan);
        }
        done.push(format!("added {added} connection string(s), not in use"));
        if !failed.is_empty() {
            done.push(format!("couldn't add {}: {}", failed.len(), failed.join("; ")));
        }
    }
    crate::screen::database_files::reload(ui, None);
    Ok(format!("sync secrets.json with the servers: {}", done.join(", ")))
}
