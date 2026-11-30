//! The servers the connection strings name next to secrets.json: for each server, its databases compared with the
//! connection strings - in both, on the server only, or in secrets.json only (gone from the server, or a server that
//! doesn't answer at all). The database screen's `a` card and the agent's `database` op `sync` both read it, and both
//! make secrets.json match: a connection string added for each database only on a server (a copy of one to that
//! server, not in use), the ones that lead nowhere taken out - never the one in use. Nothing on a server is touched.

use std::path::Path;

use super::Controller;
use super::database_files::SYSTEM;
use super::secrets::{self, Entry};

/// A server's line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Server {
    /// It answers: how many databases it has (SQL Server's own left out).
    Answers(usize),
    /// It doesn't answer: how many connection strings name it.
    Down(usize),
    /// Its databases aren't read yet.
    Reading,
}

/// One line of the comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Server {
        server: String,
        state: Server,
    },
    /// On the server and in a connection string; `active` the one in use.
    Both {
        server: String,
        database: String,
        active: bool,
    },
    /// On the server, in no connection string.
    Missing {
        server: String,
        database: String,
    },
    /// In a connection string, not on the server (`down`: the server doesn't answer at all); `active` the one in use.
    Gone {
        server: String,
        database: String,
        down: bool,
        active: bool,
    },
}

impl Row {
    /// A database's line, not a server's.
    pub fn is_database(&self) -> bool {
        !matches!(self, Self::Server { .. })
    }

    /// Its server and database, for a database's line.
    pub fn names(&self) -> Option<(&str, &str)> {
        match self {
            Self::Server { .. } => None,
            Self::Both { server, database, .. }
            | Self::Missing { server, database }
            | Self::Gone { server, database, .. } => Some((server, database)),
        }
    }
}

/// Every connection string's server and database, the one in use first, each pair once (ignoring case).
pub fn connections(entries: impl IntoIterator<Item = Entry>) -> Vec<Entry> {
    let mut all: Vec<Entry> = entries.into_iter().collect();
    all.sort_by_key(|entry| std::cmp::Reverse(entry.active));
    let mut seen: Vec<(String, String)> = Vec::new();
    all.retain(|entry| {
        let key = (entry.server.to_lowercase(), entry.database.to_lowercase());
        let new = !seen.contains(&key);
        seen.push(key);
        new
    });
    all
}

/// The servers `entries` name, each with its databases compared with them: `down` says a server doesn't answer,
/// `on_server` its databases as last read (none while they aren't).
pub fn compare(
    entries: &[Entry],
    down: impl Fn(&str) -> bool,
    on_server: impl Fn(&str) -> Option<Vec<String>>,
) -> Vec<Row> {
    let mut servers: Vec<String> = entries.iter().map(|entry| entry.server.clone()).collect();
    servers.sort_by_key(|server| server.to_lowercase());
    servers.dedup_by(|one, other| one.eq_ignore_ascii_case(other));
    let mut rows = Vec::new();
    for server in servers {
        let named: Vec<&Entry> = entries.iter().filter(|entry| entry.server.eq_ignore_ascii_case(&server)).collect();
        if down(&server) {
            rows.push(Row::Server { server: server.clone(), state: Server::Down(named.len()) });
            for entry in &named {
                let (database, active) = (entry.database.clone(), entry.active);
                rows.push(Row::Gone { server: server.clone(), database, down: true, active });
            }
            continue;
        }
        let Some(on) = on_server(&server) else {
            rows.push(Row::Server { server, state: Server::Reading });
            continue;
        };
        let on: Vec<String> =
            on.into_iter().filter(|name| !SYSTEM.iter().any(|system| system.eq_ignore_ascii_case(name))).collect();
        rows.push(Row::Server { server: server.clone(), state: Server::Answers(on.len()) });
        let mut names: Vec<String> = on.clone();
        names.extend(named.iter().map(|entry| entry.database.clone()));
        names.sort_by_key(|name| name.to_lowercase());
        names.dedup_by(|one, other| one.eq_ignore_ascii_case(other));
        for database in names {
            let entry = named.iter().find(|entry| entry.database.eq_ignore_ascii_case(&database));
            let there = on.iter().any(|name| name.eq_ignore_ascii_case(&database));
            let server = server.clone();
            rows.push(match (entry, there) {
                (Some(entry), true) => Row::Both { server, database, active: entry.active },
                (Some(entry), false) => Row::Gone { server, database, down: false, active: entry.active },
                (None, _) => Row::Missing { server, database },
            });
        }
    }
    rows
}

/// The databases on a server in no connection string: what adding adds.
pub fn missing(rows: &[Row]) -> Vec<(String, String)> {
    rows.iter()
        .filter_map(|row| match row {
            Row::Missing { server, database } => Some((server.clone(), database.clone())),
            _ => None,
        })
        .collect()
}

/// The connection strings that lead nowhere, not the one in use: what taking out takes out.
pub fn gone(rows: &[Row]) -> Vec<(String, String)> {
    rows.iter()
        .filter_map(|row| match row {
            Row::Gone { server, database, active: false, .. } => Some((server.clone(), database.clone())),
            _ => None,
        })
        .collect()
}

/// Adds a connection string to secrets.json at `path` for each wanted database: a copy of one to its server (from
/// `templates`, the first that names the server) with the database's name, not in use. How many were added, and
/// what went wrong with the others.
pub fn add(path: &Path, templates: &[Entry], wanted: &[(String, String)]) -> (usize, Vec<String>) {
    let mut added = 0;
    let mut failed = Vec::new();
    for (server, database) in wanted {
        let Some(template) = templates.iter().find(|entry| entry.server.eq_ignore_ascii_case(server)).cloned() else {
            failed.push(format!("{database} @ {server}: no connection string to copy"));
            continue;
        };
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let at = secrets::connections(&text)
            .into_iter()
            .find(|entry| entry.key == template.key && entry.server.eq_ignore_ascii_case(server))
            .unwrap_or(template);
        match secrets::add(path, &at, database) {
            Ok(()) => added += 1,
            Err(error) => failed.push(format!("{database} @ {server}: {error}")),
        }
    }
    (added, failed)
}

/// How the log says what adding did.
pub fn added_said(added: usize) -> String {
    let what = if added == 1 { "a connection string".to_string() } else { format!("{added} connection strings") };
    format!("Added {what} to secrets.json (not in use) - Enter switches to one")
}

impl Controller {
    /// The comparison of `entries` with their servers' databases as last measured; `down` says a server doesn't
    /// answer.
    pub fn sync_rows(&self, entries: &[Entry], down: impl Fn(&str) -> bool) -> Vec<Row> {
        compare(entries, down, |server| {
            let sizes = self.sizes(server).filter(|sizes| sizes.at.is_some() && sizes.error.is_none())?;
            Some(sizes.databases.iter().map(|(name, _)| name.clone()).collect())
        })
    }

    /// The connection strings in secrets.json, each pair of server and database once, the one in use first.
    pub fn sync_entries(&self) -> Vec<Entry> {
        connections(secrets::connections(&self.secrets_text().unwrap_or_default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(server: &str, database: &str, active: bool) -> Entry {
        let label = format!("{database} @ {server}");
        Entry {
            line: 0,
            key: "ConnectionStrings:Shop".into(),
            active,
            server: server.into(),
            database: database.into(),
            label,
        }
    }

    #[test]
    fn each_server_lists_its_databases_in_both_on_the_server_only_and_gone() {
        let entries = connections([
            entry("localhost", "Shop", true),
            entry("LOCALHOST", "shop", false),
            entry("localhost", "Orders_old", false),
            entry("old-box", "Billing", false),
            entry("qa-sql", "Shop", false),
        ]);
        assert_eq!(entries.len(), 4, "the same pair once, the one in use kept");
        let rows = compare(
            &entries,
            |server| server == "old-box",
            |server| (server == "localhost").then(|| vec!["Shop".into(), "Orders".into(), "master".into()]),
        );
        assert_eq!(
            rows,
            vec![
                Row::Server { server: "localhost".into(), state: Server::Answers(2) },
                Row::Missing { server: "localhost".into(), database: "Orders".into() },
                Row::Gone { server: "localhost".into(), database: "Orders_old".into(), down: false, active: false },
                Row::Both { server: "localhost".into(), database: "Shop".into(), active: true },
                Row::Server { server: "old-box".into(), state: Server::Down(1) },
                Row::Gone { server: "old-box".into(), database: "Billing".into(), down: true, active: false },
                Row::Server { server: "qa-sql".into(), state: Server::Reading },
            ]
        );
        assert_eq!(missing(&rows), vec![("localhost".into(), "Orders".into())]);
        assert_eq!(
            gone(&rows),
            vec![("localhost".into(), "Orders_old".into()), ("old-box".into(), "Billing".into())],
            "never the one in use"
        );
    }

    #[test]
    fn the_one_in_use_is_never_taken_out() {
        let entries = connections([entry("localhost", "Gone", true)]);
        let rows = compare(&entries, |_| false, |_| Some(vec!["Shop".into()]));
        assert!(rows.contains(&Row::Gone {
            server: "localhost".into(),
            database: "Gone".into(),
            down: false,
            active: true
        }));
        assert!(gone(&rows).is_empty());
    }

    #[test]
    fn adding_copies_a_connection_string_to_the_server_not_in_use() {
        let folder = std::env::temp_dir().join(format!("lr-db-sync-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("secrets.json");
        std::fs::write(
            &path,
            "{\n  \"ConnectionStrings:Shop\": \"Server=localhost;Database=Shop;Trusted_Connection=True\"\n}\n",
        )
        .unwrap();
        let templates = secrets::connections(&std::fs::read_to_string(&path).unwrap());
        let wanted = [("localhost".to_string(), "Orders".to_string()), ("nowhere".to_string(), "Billing".to_string())];
        let (added, failed) = add(&path, &templates, &wanted);
        assert_eq!(added, 1);
        assert_eq!(failed, vec!["Billing @ nowhere: no connection string to copy".to_string()]);
        let now = secrets::connections(&std::fs::read_to_string(&path).unwrap());
        assert!(now.iter().any(|entry| entry.database == "Orders" && !entry.active), "{now:?}");
        assert_eq!(added_said(2), "Added 2 connection strings to secrets.json (not in use) - Enter switches to one");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
