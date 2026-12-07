//! The database screen in NERV mode, as the data banks: a file card for a header, the answers a periodic check, the
//! save points a record round a spine, the archive and the links out, a pull's steps named and its tables streaming
//! past, a failed pull refused - only while NERV mode is on, every figure kept, English alone when asked.

use std::time::Duration;

use lazyrunner_core::run::controller::Counts;
use lazyrunner_core::run::controller::save_points::db_key;
use lazyrunner_core::run::database_files::Progress;
use lazyrunner_core::run::pull::{State, Step};
use lazyrunner_core::run::save_points::{Kind as PointKind, SavePoint, Table};
use serde_json::json;

use super::super::Overlay;
use super::super::magi::labels::Labels;
use super::super::migrations::{Confirm, Risk, SavePointYes};
use super::magi_screens_ui::{both, nerv, shown};
use super::{Picker, SIZE, Screen, pulling_screen, screen};

pub(super) fn saved() -> Screen {
    let mut screen = screen("nerv-database", json!({}));
    let path = screen.temp.join("secrets.json");
    let secrets = "{\n  \"DefaultConnection\": \"Server=localhost;Database=Shop;Trusted_Connection=True\"\n}\n";
    std::fs::write(&path, secrets).unwrap();
    let groups = lazyrunner_core::run::secrets::groups(secrets);
    screen.ui.picker = Some(Picker {
        path,
        groups,
        group: 0,
        index: 0,
        top: 0,
        filter: String::new(),
        filtering: false,
        new_name: None,
    });
    let table = |name: &str, rows: u64, checksum: Option<i64>| Table {
        schema: "dbo".into(),
        name: name.into(),
        rows,
        checksum,
    };
    let then = vec![table("AuditLog", 88_020, None), table("Drafts", 47, Some(1)), table("Approvals", 412, Some(5))];
    let local = |hour: i8, minute: i8| {
        let at = jiff::civil::Date::new(2026, 11, 23).unwrap().at(hour, minute, 0, 0);
        lazyrunner_core::time::rfc3339(&at.to_zoned_datetime(jiff::tz::TimeZone::system()).unwrap())
    };
    let point = |id: &str, label: &str, created: String, kind| SavePoint {
        id: id.into(),
        label: label.into(),
        kind,
        database: "Shop".into(),
        server: "localhost".into(),
        created,
        snapshot: (kind == PointKind::Snapshot).then(|| id.to_string()),
        backup: None,
        pinned: false,
        tables: then.clone(),
        gone: false,
    };
    screen.controller.save_points = vec![
        point("Shop_lr_20261123091500", "after import", local(9, 15), PointKind::Backup),
        point("Shop_lr_20261123104200", "before approval", local(10, 42), PointKind::Snapshot),
    ];
    let now = vec![table("AuditLog", 88_032, None), table("Drafts", 45, Some(1)), table("Approvals", 412, Some(6))];
    let counts = Counts { tables: now, at: Some(screen.ui.now), error: None, reading: None };
    screen.controller.db_counts.insert(db_key("localhost", "Shop"), counts);
    screen
}

#[tokio::test]
async fn the_database_is_the_data_banks_only_in_nerv_mode() {
    let mut screen = saved();
    let (plain, frame, narrow) = both(&mut screen);
    assert!(!plain.contains("記憶装置") && plain.contains("SAVE POINTS"), "{plain}");
    for said in [
        "記憶装置 · DATABASE",
        "FILE: secrets.json",
        "UNITS: 1",
        "◆ ACTIVE",
        "保存記録 · SAVE POINTS",
        "現在位置 · YOU ARE HERE",
    ] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    assert!(frame.contains(" ◆ ") && !frame.contains(" ● Shop"), "the active one's mark: {frame}");
    for kept in ["after import", "before approval", "AuditLog", "Drafts", "Approvals", "Shop"] {
        assert!(frame.contains(kept), "every row stays - {kept}: {frame}");
    }
    for kept in ["before approval", "AuditLog", "Shop @ localhost"] {
        assert!(narrow.contains(kept), "every row stays - {kept}: {narrow}");
    }
    insta::assert_snapshot!("nerv_database", frame);
    insta::assert_snapshot!("nerv_database_80", narrow);
}

#[tokio::test]
async fn english_alone_drops_the_japanese() {
    let mut screen = saved();
    nerv(&mut screen, true);
    screen.ui.magi.labels = Some(Labels { english: true });
    let frame = screen.frame();
    assert!(frame.contains("SAVE POINTS") && frame.contains("YOU ARE HERE"), "{frame}");
    assert!(!frame.contains(&shown("保存記録")) && !frame.contains(&shown("現在位置")), "{frame}");
}

fn pulling() -> Screen {
    let (mut screen, _) = pulling_screen("nerv-database-pull");
    let started = screen.ui.now - Duration::from_secs(252);
    let progress = Progress {
        share: Some(112.0 / 214.0),
        tables: Some((112, 214)),
        table: Some("dbo.OrderLines".into()),
        bytes: Some(612 * 1024 * 1024),
        ..Progress::default()
    };
    let states = [State::Done, State::Running, State::Waiting, State::Waiting, State::Waiting, State::Waiting];
    screen.controller.pretend_pull(("qa", "Shop_qa_20261123"), started, &states, progress);
    screen
}

#[tokio::test]
async fn a_pull_streams_its_tables_past_and_a_failed_one_is_refused() {
    let mut screen = pulling();
    let (plain, frame, _) = both(&mut screen);
    assert!(!plain.contains("▸00112") && plain.contains("● export"), "{plain}");
    for said in ["抽出 EXPORT", "▸00110 ▸00111 ▸00112 dbo.OrderLines", "112 / 214 tables"] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    insta::assert_snapshot!("nerv_database_pull", frame);

    if let Some(pull) = screen.controller.pull.as_mut() {
        pull.steps[1].state = State::Done;
        pull.steps[2] = lazyrunner_core::run::controller::pull::StepRun {
            state: State::Running,
            started: Some(screen.ui.now),
            ..Default::default()
        };
    }
    let why = "Could not import package. The target database is full.\nMore detail";
    screen.controller.pretend_pull_over(Some((Step::Import, why)), screen.ui.now);
    let (plain, short, _) = both(&mut screen);
    assert!(plain.contains("✗ import failed: Could not import package."), "{plain}");
    assert!(short.contains("✗ import failed: Could not import package.") && !short.contains('╔'), "no room: {short}");
    nerv(&mut screen, true);
    let frame = screen.render(SIZE.0, SIZE.1 + 12);
    for said in ["拒絶 · PULL REFUSED", "import · Could not import package.", "╔", "╚"] {
        assert!(frame.contains(&shown(said)), "{said}: {frame}");
    }
    assert!(!frame.contains("More detail"), "its first line: {frame}");
    insta::assert_snapshot!("nerv_database_pull_refused", frame);
}

#[tokio::test]
async fn a_rewind_asks_through_the_engine_telegraph_astern() {
    let mut screen = saved();
    let confirm = Confirm {
        lines: vec!["Rewind Shop to \"before approval\" (10:42)?".into()],
        jobs: Vec::new(),
        risk: Risk::LosesData,
        save_point: Some(SavePointYes::Rewind("Shop_lr_20261123104200".into())),
    };
    screen.ui.overlay = Some(Overlay::Confirm(Box::new(confirm)));
    let plain = screen.frame();
    assert!(plain.contains("before approval") && !plain.contains("ASTERN"), "{plain}");
    nerv(&mut screen, true);
    let astern = screen.frame();
    assert!(astern.contains(&shown("後進 ASTERN ◀")) && !astern.contains(&shown("▶ 前進")), "{astern}");
}
