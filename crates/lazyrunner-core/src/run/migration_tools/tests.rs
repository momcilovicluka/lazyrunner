//! What Alembic and Django print, as their own code writes it, for the made-up shop's migrations.

use super::*;
use crate::testing::{TempDir, write};

fn lines(text: &str) -> Vec<String> {
    text.lines().map(String::from).collect()
}

const HISTORY: &str = "\
Rev: 9f3c2b7a1d04 (head)
Parent: 5b1e8c0d7f22
Path: C:\\shop\\pricing\\versions\\9f3c2b7a1d04_add_currency.py

    add currency

    Revision ID: 9f3c2b7a1d04
    Revises: 5b1e8c0d7f22
    Create Date: 2026-11-02 10:15:00.000000

Rev: 5b1e8c0d7f22
Parent: 1a2b3c4d5e6f
Path: C:\\shop\\pricing\\versions\\5b1e8c0d7f22_add_orders.py

    add orders

    Revision ID: 5b1e8c0d7f22

Rev: 1a2b3c4d5e6f
Parent: <base>
Path: C:\\shop\\pricing\\versions\\1a2b3c4d5e6f_init.py

    init

";
const VERSION: &str = "alembic 1.13.1";
const LOGGED: &str = "\
INFO  [alembic.runtime.migration] Context impl SQLiteImpl.
INFO  [alembic.runtime.migration] Will assume non-transactional DDL.
";
const PLAN: &str = "\
[X]  contenttypes.0001_initial
[X]  auth.0001_initial ... (contenttypes.0001_initial)
[X]  orders.0001_initial ... (auth.0001_initial)
[X]  billing.0001_initial ... (orders.0001_initial)
[X]  orders.0002_currency ... (orders.0001_initial)
[ ]  billing.0002_fees ... (billing.0001_initial, orders.0002_currency)
[ ]  orders.0003_notes ... (orders.0002_currency)
";

fn alembic(history: &str, current: &str) -> Result<Listed, String> {
    read(Tool::Alembic, &[lines(VERSION), lines(history), lines(&format!("{LOGGED}{current}"))])
}

fn django(plan: &str) -> Result<Listed, String> {
    read(Tool::Django, &[lines(plan)])
}

fn stands(listed: &Listed) -> Vec<(&str, bool)> {
    listed.items.iter().map(|item| (item.id.as_str(), item.applied == Some(true))).collect()
}

fn set(tool: Tool, listed: &Listed) -> Set {
    Set { tool, command: vec![tool.name().into()], database: "Shop's database".into(), links: listed.links.clone() }
}

/// Where a move to `id` goes, by the migrations' ids.
fn moves<'a>(tool: Tool, listed: &'a Listed, id: &str) -> Option<(bool, Vec<&'a str>)> {
    let target = listed.items.iter().position(|item| item.id == id).unwrap();
    let (back, moved) = set(tool, listed).moves(&listed.items, target)?;
    Some((back, moved.into_iter().map(|at| listed.items[at].id.as_str()).collect()))
}

#[test]
fn alembics_history_is_listed_oldest_first_with_what_its_current_revision_has_applied() {
    let listed = alembic(HISTORY, "5b1e8c0d7f22\n").unwrap();
    assert_eq!(stands(&listed), [("1a2b3c4d5e6f", true), ("5b1e8c0d7f22", true), ("9f3c2b7a1d04", false)]);
    let names: Vec<&str> = listed.items.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, ["init", "add orders", "add currency"]);
    let file = listed.links["9f3c2b7a1d04"].file.as_ref().unwrap();
    assert!(file.to_string_lossy().ends_with("9f3c2b7a1d04_add_currency.py"));
}

#[test]
fn a_database_alembic_never_touched_has_everything_pending() {
    let listed = alembic(HISTORY, "").unwrap();
    assert!(listed.items.iter().all(|item| item.applied == Some(false)));
    let newest = alembic(HISTORY, "9f3c2b7a1d04 (head)").unwrap();
    assert!(newest.items.iter().all(|item| item.applied == Some(true)));
}

#[test]
fn alembics_branches_apply_and_go_back_on_their_own() {
    let history = "\
Rev: dddd (head) (mergepoint)
Merges: bbbb, cccc
Path: d.py

    merge

Rev: cccc
Parent: aaaa
Also depends on: billing
Path: c.py

    right

Rev: bbbb
Parent: aaaa
Path: b.py

    left

Rev: aaaa (branchpoint)
Parent: <base>
Branches into: bbbb, cccc
Path: a.py

    root

Rev: eeee
Parent: <base>
Branch names: billing
Path: e.py

    fees
";
    let listed = alembic(history, "bbbb").unwrap();
    assert_eq!(stands(&listed), [("eeee", false), ("aaaa", true), ("bbbb", true), ("cccc", false), ("dddd", false)]);
    assert_eq!(moves(Tool::Alembic, &listed, "cccc"), Some((false, vec!["eeee", "cccc"])), "what it depends on too");
    assert_eq!(moves(Tool::Alembic, &listed, "aaaa"), Some((true, vec!["bbbb"])));
    assert_eq!(moves(Tool::Alembic, &listed, "bbbb"), None, "it's there");
    let merged = alembic(history, "dddd (head) (mergepoint)").unwrap();
    assert_eq!(moves(Tool::Alembic, &merged, "bbbb"), Some((true, vec!["dddd"])), "not the other branch");
}

#[test]
fn an_answer_that_cant_be_read_whole_is_an_error_and_never_up_to_date() {
    assert!(alembic("", "").unwrap_err().contains("no revisions"));
    assert!(alembic("Rev:\nParent: <base>", "").unwrap_err().contains("can't be read"));
    let two = format!("{LOGGED}5b1e8c0d7f22");
    assert!(alembic(HISTORY, &two).unwrap_err().contains("several databases"));
    assert!(django("Loading settings\n").unwrap_err().contains("printed no list"));
    assert!(django("(no migrations)").unwrap_err().contains("no migrations"));
    assert!(django("[X]  orders.0001_initial\n[ ]  orders").unwrap_err().contains("can't be read"));
    assert!(read(Tool::Django, &[]).is_err() && read(Tool::Alembic, &[]).is_err());
}

#[test]
fn djangos_plan_is_every_apps_migrations_in_the_order_they_apply() {
    let listed = django(&format!("DEBUG settings\n{PLAN}")).unwrap();
    assert_eq!(listed.items.len(), 7);
    let pending: Vec<&str> =
        listed.items.iter().filter(|item| item.applied == Some(false)).map(|item| item.id.as_str()).collect();
    assert_eq!(pending, ["billing.0002_fees", "orders.0003_notes"]);
    assert_eq!(listed.links["billing.0002_fees"].follows, ["billing.0001_initial"], "its own app's");
}

#[test]
fn djangos_moves_are_an_apps_own_with_those_of_the_others_that_need_them() {
    let listed = django(PLAN).unwrap();
    assert_eq!(moves(Tool::Django, &listed, "orders.0003_notes"), Some((false, vec!["orders.0003_notes"])));
    let applied = django(&PLAN.replace("[ ]", "[X]")).unwrap();
    let back = moves(Tool::Django, &applied, "orders.0001_initial");
    let gone = vec!["orders.0003_notes", "billing.0002_fees", "orders.0002_currency"];
    assert_eq!(back, Some((true, gone)), "billing's fees need orders' currency, its first one stays");
    assert_eq!(moves(Tool::Django, &applied, "billing.0002_fees"), None, "nothing of its app comes after it");
}

#[test]
fn a_name_the_tool_could_take_for_something_else_is_refused() {
    let to = |id: &'static str, back: bool| Some(Target { id, back });
    assert_eq!(moving(Tool::Alembic, None).unwrap(), ["upgrade", "heads"]);
    assert_eq!(moving(Tool::Alembic, to("5b1e8c0d7f22", false)).unwrap(), ["upgrade", "5b1e8c0d7f22"]);
    assert_eq!(moving(Tool::Alembic, to("5b1e8c0d7f22", true)).unwrap(), ["downgrade", "5b1e8c0d7f22"]);
    for id in ["", "-1", "--sql", "base", "heads", "a+1", "a-b", "a:b", "x@head", "{cwd}", "a b"] {
        assert!(moving(Tool::Alembic, to(id, true)).is_err(), "{id}");
    }
    assert_eq!(moving(Tool::Django, None).unwrap(), ["migrate", "--noinput"]);
    let named = moving(Tool::Django, to("orders.0002_currency", true)).unwrap();
    assert_eq!(named, ["migrate", "--noinput", "orders", "0002_currency"]);
    for id in ["", "orders", "orders.zero", "orders.--fake", "--fake.0001", ".0001", "orders.", "orders.a b"] {
        assert!(moving(Tool::Django, to(id, true)).is_err(), "{id}");
    }
}

#[test]
fn an_alembic_that_writes_when_its_only_asked_isnt_asked() {
    let version = |text: &str, code: i32| accepted(Tool::Alembic, alembic::VERSION, &lines(text), Some(code));
    assert_eq!(version("alembic 1.4.3", 0), Ok(()));
    assert_eq!(version("alembic.exe 2.0", 0), Ok(()));
    assert!(version("alembic 1.4.2", 0).unwrap_err().contains("1.4.3 or later is needed (this is 1.4.2)"));
    assert!(
        version("usage: alembic [-h]\nalembic: error: too few arguments", 2).unwrap_err().contains("1.4.3 or later")
    );
    assert!(version("hello", 0).unwrap_err().contains("didn't say its version"));
    assert_eq!(
        version("ModuleNotFoundError: No module named 'alembic'", 1).unwrap_err(),
        "ModuleNotFoundError: No module named 'alembic'"
    );
}

#[test]
fn settings_that_make_a_list_write_or_mean_several_databases_are_refused() {
    let temp = TempDir::new("alembic-settings");
    let folder = temp.join("pricing");
    let refused = |command: &[&str], env: &[(String, String)]| {
        let command: Vec<String> = command.iter().map(|word| word.to_string()).collect();
        refusal(&Set { command, ..set(Tool::Alembic, &Listed::default()) }, &folder, env)
    };
    write(folder.join("alembic.ini"), "[alembic]\nscript_location = db\n# revision_environment = false\n");
    assert_eq!(refused(&["alembic"], &[]), None);
    write(folder.join("db/other.ini"), "[alembic]\nrevision_environment = true\n");
    for command in
        [&["alembic", "-c", "db/other.ini"][..], &["alembic", "--config=db/other.ini"], &["alembic", "-cdb/other.ini"]]
    {
        assert!(refused(command, &[]).unwrap().contains("revision_environment"), "{command:?}");
    }
    let named = [("ALEMBIC_CONFIG".to_string(), "db/other.ini".to_string())];
    assert!(refused(&["alembic"], &named).is_some());
    write(folder.join("alembic.ini"), "[alembic]\ndatabases = orders, billing\n");
    assert!(refused(&["alembic"], &[]).unwrap().contains("several databases"));
    write(folder.join("alembic.ini"), "[alembic]\n");
    write(folder.join("pyproject.toml"), "[tool.alembic]\nrevision_environment = true\n");
    assert!(refused(&["alembic"], &[]).is_some());
}

#[test]
fn a_failure_is_in_the_tools_words() {
    let refused = "\
Traceback (most recent call last):
  File \"C:\\shop\\manage.py\", line 22, in <module>
django.db.utils.InterfaceError: connection to server at \"localhost\", port 5432 failed: Connection refused
\tIs the server running on that host and accepting TCP/IP connections?
";
    let why = failure(Tool::Django, &lines(refused), Some(1));
    assert!(why.starts_with("django.db.utils.InterfaceError: connection to server"), "{why}");
    let missing = "INFO  [alembic] x\nERROR [alembic.util.messaging] Can't locate\n  FAILED: Can't locate revision identified by 'ffff'";
    assert_eq!(failure(Tool::Alembic, &lines(missing), Some(255)), "Can't locate revision identified by 'ffff'");
    assert_eq!(failure(Tool::Django, &[], Some(3)), "manage.py exited with code 3 and said nothing");
    let stopped = failure(Tool::Django, &lines("  Applying orders.0003_notes..."), None);
    assert_eq!(stopped, "manage.py was stopped after: Applying orders.0003_notes...", "no error of its own");
}

#[test]
fn no_password_is_kept_of_what_a_tool_prints() {
    let env = [("DB_PASSWORD", "s3cr3t-value"), ("DB_NAME", "shop"), ("API_TOKEN", "abc")];
    let hide = Hide::of(&env.map(|(name, value)| (name.to_string(), value.to_string())));
    for line in [
        "could not connect to postgresql://shop:hunter2@db/shop",
        "could not connect to postgresql://shop:hun@ter2@db/shop",
        "redis://:hunter2@cache:6379/0",
        "{'user': 'shop', 'password': 'hunter2'}",
        "Password=hunter2;Server=db",
        "tried s3cr3t-value and hunter2x".trim_end_matches(" and hunter2x"),
    ] {
        let shown = hide.line(line);
        assert!(shown.contains("***") && !shown.contains("hunter2") && !shown.contains("ter2"), "{shown}");
        assert!(!shown.contains("s3cr3t"), "{shown}");
    }
    let plain = "password authentication failed for user \"shop\" on abc";
    assert_eq!(hide.line(plain), plain, "no secret in it, and a short value isn't looked for");
}

#[test]
fn a_long_history_is_read_and_moved_without_recursion() {
    let count = 20_000;
    let mut history = String::new();
    for at in (1..=count).rev() {
        let parent = if at == 1 { "<base>".to_string() } else { format!("r{}", at - 1) };
        history.push_str(&format!("Rev: r{at}\nParent: {parent}\nPath: r{at}.py\n\n    step {at}\n\n"));
    }
    let listed = alembic(&history, &format!("r{count}")).unwrap();
    let (back, moved) = set(Tool::Alembic, &listed).moves(&listed.items, 0).unwrap();
    assert!(back && moved.len() == count - 1 && moved[0] == count - 1);
}
