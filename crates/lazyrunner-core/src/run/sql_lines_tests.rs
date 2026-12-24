//! Database commands as each library logs them - each format from its own project's source - read by the bundled
//! presets' patterns.

use super::*;
use crate::json::{field, text};
use crate::output::strip_ansi;
use crate::profile::outgoing;
use crate::profile::preset::bundled;

fn preset(id: &str) -> SqlLines {
    let preset = bundled().into_iter().find(|preset| text(field(preset, "id")) == id).unwrap();
    let patterns = outgoing::database(field(&preset, outgoing::DATABASE)).sql.lines;
    let lines = SqlLines::new(&patterns);
    assert_eq!(lines.patterns.len(), patterns.len(), "{id}");
    lines
}

/// The commands some lines say, by their times.
fn said(id: &str, lines: &[&str]) -> Vec<Option<f64>> {
    let preset = preset(id);
    lines.iter().filter_map(|line| preset.read(&strip_ansi(line))).map(|command| command.ms).collect()
}

#[test]
fn sqlalchemys_echo_is_one_command_a_statement_and_its_cache_age_is_no_time() {
    let echo = [
        "2026-12-24 10:00:00,000 INFO sqlalchemy.engine.Engine BEGIN (implicit)",
        "2026-12-24 10:00:00,001 INFO sqlalchemy.engine.Engine SELECT orders.id, orders.total ",
        "FROM orders ",
        "WHERE orders.id = %(id_1)s",
        "2026-12-24 10:00:00,001 INFO sqlalchemy.engine.Engine [generated in 0.00021s] {'id_1': 7}",
        "2026-12-24 10:00:00,002 INFO sqlalchemy.engine.Engine SELECT orders.id",
        "2026-12-24 10:00:00,002 INFO sqlalchemy.engine.Engine [cached since 12.5s ago] {'id_1': 8}",
        "2026-12-24 10:00:00,003 INFO sqlalchemy.engine.Engine COMMIT",
    ];
    assert_eq!(said("python", &echo), [None, None]);
}

#[test]
fn djangos_line_says_its_time() {
    let line = "(0.003) SELECT \"orders\".\"id\" FROM \"orders\" LIMIT 21; args=(); alias=default";
    assert_eq!(said("python", &[line, "Watching for file changes (0.003) with StatReloader"]), [Some(3.0)]);
}

#[test]
fn gorms_line_counts_when_it_logs_every_command_and_not_when_only_the_slow_ones() {
    let all = ["2026/12/24 10:00:00 C:/shop/orders.go:31", "[1.234ms] [rows:1] SELECT * FROM \"orders\""];
    assert_eq!(said("go", &all), [None]);
    let coloured = [
        "\u{1b}[32m2026/12/24 10:00:00 /shop/orders.go:31",
        "\u{1b}[0m\u{1b}[33m[1.234ms] \u{1b}[34;1m[rows:1]\u{1b}[0m SELECT 1",
    ];
    assert_eq!(said("go", &coloured), [None]);
    let slow = ["2026/12/24 10:00:00 /shop/orders.go:31 SLOW SQL >= 200ms", "[251.234ms] [rows:1] SELECT 1"];
    assert_eq!(said("go", &slow), []);
}

#[test]
fn pgxs_tracer_says_its_time_through_slog() {
    let line = "time=2026-12-24T10:00:00.000+01:00 level=INFO msg=Query sql=\"select 1\" args=[] time=1.5ms commandTag=\"SELECT 1\"";
    let first = "time=2026-12-24T10:00:00.000+01:00 level=INFO msg=Query time=1.5ms sql=\"select 1\"";
    let connect = "time=2026-12-24T10:00:00.000+01:00 level=INFO msg=Connect time=1.5ms host=localhost";
    assert_eq!(said("go", &[line, first, connect]), [Some(1.5), Some(1.5)]);
    let json = r#"{"time":"2026-12-24T10:00:00Z","level":"INFO","msg":"Query","sql":"select 1","time":1500000}"#;
    assert_eq!(said("go", &[json]), [None]);
}

#[test]
fn sqlxs_statement_log_says_its_time_and_its_slow_ones_alone_dont_count() {
    let line = r#"2026-12-24T10:00:00.000000Z DEBUG request{method=GET uri=/orders}: sqlx::query: summary="SELECT id FROM orders" db.statement="" rows_affected=0 rows_returned=2 elapsed=1.25ms elapsed_secs=0.00125"#;
    let slow = r#"2026-12-24T10:00:00.000000Z  WARN sqlx::query: slow statement: execution time exceeded alert threshold summary="SELECT" db.statement="" rows_affected=0 rows_returned=2 elapsed=1.25s elapsed_secs=1.25 slow_threshold=1s"#;
    let json = r#"{"timestamp":"2026-12-24T10:00:00Z","level":"DEBUG","fields":{"summary":"SELECT id FROM orders","db.statement":"","rows_affected":0,"rows_returned":2,"elapsed":"500µs","elapsed_secs":0.0005},"target":"sqlx::query"}"#;
    assert_eq!(said("rust", &[line, slow, json]), [Some(1.25), Some(0.5)]);
}

#[test]
fn tokio_postgres_logs_each_statement_it_executes() {
    let lines = [
        "[2026-12-24T10:00:00Z DEBUG tokio_postgres::prepare] preparing query s0: SELECT id FROM orders",
        "[2026-12-24T10:00:00Z DEBUG tokio_postgres::query] executing statement s0 with parameters: []",
        "2026-12-24T10:00:00.000000Z DEBUG tokio_postgres::simple_query: executing simple query: SELECT 1",
    ];
    assert_eq!(said("rust", &lines), [None, None]);
}

#[test]
fn a_java_apps_sql_is_hibernates_jdbc_templates_and_jooqs() {
    let spring = |logger: &str, says: &str| {
        format!("2026-12-24T10:00:00.000+01:00 DEBUG 4120 --- [shop] [nio-8080-exec-1] {logger:<40} : {says}")
    };
    let lines = [
        "Hibernate: select o1_0.id from orders o1_0".to_string(),
        spring("org.hibernate.SQL", "select o1_0.id from orders o1_0"),
        "2026-12-24 10:00:00,000 DEBUG [org.hibernate.SQL] (executor-thread-1) select o1_0.id from orders o1_0".into(),
        spring("o.s.jdbc.core.JdbcTemplate", "Executing prepared SQL query"),
        spring("o.s.jdbc.core.JdbcTemplate", "Executing prepared SQL statement [select id from orders]"),
        spring("o.s.r2dbc.core.DefaultDatabaseClient", "Executing SQL statement [select id from orders]"),
        spring("org.jooq.tools.LoggerListener", "Executing query          : select id from orders"),
        spring("org.jooq.tools.LoggerListener", "-> with bind values      : select id from orders"),
        spring("org.jooq.tools.LoggerListener", "Fetched row(s)           : 2"),
    ];
    assert_eq!(said("java", &lines.each_ref().map(String::as_str)).len(), 6);
}

#[test]
fn a_minute_of_commands_forgets_the_older_ones_and_knows_their_time_only_when_each_said_it() {
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let mut commands = Commands::default();
    assert!(!commands.seen);
    for (ms, took) in [(0, 2.0), (400, 3.0), (30_000, 5.0)] {
        commands.add(Command { ms: Some(took) }, at(ms));
    }
    let minute = commands.last_minute(at(31_000));
    assert_eq!((minute.commands, minute.times()), (3, Some((10.0, 5.0))));
    assert_eq!(commands.last_minute(at(61_000)).commands, 1);
    commands.add(Command { ms: None }, at(61_500));
    let minute = commands.last_minute(at(62_000));
    assert_eq!((minute.commands, minute.times()), (2, None));
    assert_eq!(commands.seconds.len(), 2, "the older second is gone");
    assert!(commands.seen);
    assert_eq!(commands.last_minute(at(600_000)), Sum::default());
}

#[test]
fn a_busy_apps_commands_are_kept_by_the_second() {
    let start = Instant::now();
    let mut commands = Commands::default();
    for at in 0..100_000 {
        commands.add(Command { ms: Some(1.0) }, start + Duration::from_micros(at * 500));
    }
    assert!(commands.seconds.len() <= 51, "{}", commands.seconds.len());
    assert_eq!(commands.last_minute(start + Duration::from_secs(50)).commands, 100_000);
}
