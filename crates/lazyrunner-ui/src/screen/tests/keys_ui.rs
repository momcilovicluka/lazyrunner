//! The screens' keys alike everywhere: the keys a screen doesn't use do what they do on the columns, the panel hides
//! its hints where a screen gives a letter its own meaning, a card over the database screen keeps the screen keys,
//! `?` lists the open screen's keys first, and every screen with rows filters them with `/` and copies one with `y`.

use std::time::Duration;

use lazyrunner_core::run::history::Kind;
use lazyrunner_core::run::migrations::{Context, Migration, Status as Ef};
use serde_json::json;

use super::super::Overlay;
use super::{Screen, copied, fail, pulling_screen, screen, with_requests};

/// Two DbContexts of Orders, both checked.
fn with_contexts(screen: &mut Screen) {
    let migration = |id: &str, applied| Migration { id: id.into(), name: id[15..].into(), applied: Some(applied) };
    let context = |name: &str| {
        let mut context =
            Context::new("orders", name, "/work/sample/Data.csproj".into(), "/nowhere/Orders.csproj".into());
        context.items = vec![migration("20260101000000_Init", true), migration("20260301000000_Invoices", false)];
        context.status = Ef::Ok;
        context
    };
    screen.controller.contexts = Some(vec![context("ShopDbContext"), context("AuditDbContext")]);
    screen.ui.overlay = Some(Overlay::Migrations { index: 0, picking: None });
}

/// An agent's call on the migrations, followed: where the view stands - the context, the migration picked - and the
/// filter's text.
fn followed(screen: &mut Screen, op: &str, args: serde_json::Value) -> ((usize, Option<usize>), String) {
    let result = json!({ "doing": "check" });
    super::super::follow::agent_call(&mut screen.ui, &mut screen.controller, op, &args, &result, "claude-code");
    match screen.ui.overlay {
        Some(Overlay::Migrations { index, picking }) => ((index, picking), screen.ui.list_filter.text.clone()),
        _ => panic!("the migrations view after {op}"),
    }
}

#[tokio::test]
async fn following_an_agent_on_the_migrations_selects_the_context_its_call_is_about() {
    use super::super::list_filter::ListFilter;
    use super::super::screens::Screen as View;
    let mut screen = screen("follow-migrations", json!({}));
    with_contexts(&mut screen);
    (screen.ui.overlay, screen.ui.follow.on) = (None, true);
    let audit = json!({ "context": "AuditDbContext" });
    assert_eq!(followed(&mut screen, "apply_migrations", audit.clone()).0, (1, None));
    assert_eq!(followed(&mut screen, "migrations", json!({})).0, (1, None), "no context named: it stays");
    screen.ui.overlay = None;
    assert_eq!(followed(&mut screen, "migrations", json!({})).0, (0, None), "where M opens");

    screen.ui.overlay = Some(Overlay::Migrations { index: 1, picking: Some(1) });
    screen.ui.list_filter = ListFilter { screen: Some(View::Migrations), text: "DbContext".into(), typing: false };
    let same = followed(&mut screen, "check_migrations", json!({ "context": "auditdbcontext" }));
    assert_eq!(same, ((1, Some(1)), "DbContext".into()), "the same one: its migration and the filter kept");
    let other = followed(&mut screen, "check_migrations", json!({ "context": "ShopDbContext" }));
    assert_eq!(other, ((0, None), "DbContext".into()), "another one: its list");
    screen.ui.list_filter.text = "Shop".into();
    let hidden = followed(&mut screen, "apply_migrations", audit);
    assert_eq!(hidden, ((1, None), String::new()), "the filter hid it: dropped");
}

#[tokio::test]
async fn the_keys_problems_durations_and_the_timeline_dont_use_do_what_they_do_on_the_columns() {
    let mut screen = screen("keys-fall-through", json!({}));
    fail(&mut screen, 0, 1);
    screen.controller.durations.add(Kind::Build, "orders", "Orders", 12.0, true);
    for open in ["E", "D", "~"] {
        screen.press(open);
        assert!(screen.ui.overlay.is_some(), "{open} opens its screen");
        screen.press("?");
        assert!(matches!(screen.ui.overlay, Some(Overlay::Help)), "? lists the keys from {open}");
        screen.press("Esc");
        screen.frame();
        screen.press("L");
        assert!(screen.ui.git_tool_wanted, "L opens lazygit from {open}");
        screen.ui.git_tool_wanted = false;
        screen.press("Esc");
        screen.frame();
        screen.ui.overlay = None;
    }
}

#[tokio::test]
async fn the_panel_hides_the_focused_apps_hints_a_screen_gives_its_own_meaning() {
    let mut screen = screen("panel-hints", json!({}));
    screen.running();
    let panel = |frame: &str| {
        let lines: Vec<&str> = frame.lines().collect();
        let rule = lines.iter().rposition(|line| line.starts_with('─')).unwrap_or(0);
        lines[rule..].join("\n")
    };
    let columns = screen.frame();
    assert!(panel(&columns).contains("r  restart") && panel(&columns).contains("s  stop"), "{columns}");
    screen.press("T");
    let tests = screen.frame();
    assert!(
        !panel(&tests).contains("r  restart") && !panel(&tests).contains("s  stop"),
        "r runs, s stops tests: {tests}"
    );
    assert!(!panel(&tests).contains("q  quit"), "q closes the screen there: {tests}");
    assert!(panel(&tests).contains(":  commands"), "what still does the same stays: {tests}");
}

#[tokio::test]
async fn a_card_or_a_y_n_box_over_the_database_screen_keeps_the_screen_keys() {
    let (mut screen, _) = pulling_screen("card-keeps-keys");
    screen.press("a");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Pull(_))), "the servers card");
    screen.press("P E T");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Pull(_))) && screen.ui.picker.is_some(), "the card stays");
    screen.press("Esc Tab Delete");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Confirm(_))), "a y/n box: {}", screen.frame());
    screen.press("P");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Confirm(_))), "the box stays");
    screen.press("n");
    screen.frame();
    screen.press("Esc P");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Ports { .. })), "without a box, P is the Ports");
}

#[tokio::test]
async fn question_mark_lists_the_open_screens_keys_first_and_a_filter_finds_every_screens() {
    let mut screen = screen("screen-keys-reference", json!({}));
    fail(&mut screen, 0, 1);
    screen.press("E ?");
    let frame = screen.frame();
    assert!(frame.contains("On Problems") && frame.contains("open in your editor"), "{frame}");
    screen.press("/ p r o f i l e");
    let frame = screen.frame();
    assert!(frame.contains("Requests · profile its app") && frame.contains("Stack · profile it"), "{frame}");
}

#[tokio::test]
async fn one_key_per_action_errors_only_profiling_and_list_again() {
    let mut screen = screen("one-key-per-action", json!({}));
    with_requests(&mut screen);
    screen.press("H v");
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Requests(view)) if view.errors_only), "v: errors only");
    screen.press("e");
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Requests(view)) if !view.errors_only), "e still toggles it");
    screen.press("p");
    assert!(
        matches!(screen.ui.overlay, Some(Overlay::Flame(_))) || screen.last_log().contains("profil"),
        "p profiles the request's app: {}",
        screen.last_log()
    );
}

#[tokio::test]
async fn the_migrations_filter_their_contexts_and_y_copies_the_selected_row() {
    let mut screen = screen("migrations-filter", json!({}));
    with_contexts(&mut screen);
    screen.press("/ a u d Enter");
    let frame = screen.frame();
    assert!(frame.contains("/ aud") && frame.contains("AuditDbContext"), "{frame}");
    assert!(!frame.contains("ShopDbContext"), "only what matches: {frame}");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Migrations { index: 1, .. })), "the first that matches");
    screen.press("y");
    assert_eq!(copied().last().map(String::as_str), Some("AuditDbContext · Orders · 1 pending"));
    screen.press("Esc");
    assert!(screen.frame().contains("ShopDbContext"), "Esc drops the filter");
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none(), "then closes");
}

#[tokio::test]
async fn the_durations_filter_their_rows_and_y_copies_the_picked_one() {
    let mut screen = screen("durations-filter", json!({}));
    screen.controller.durations.add(Kind::Build, "orders", "Orders", 12.0, true);
    screen.controller.durations.add(Kind::Build, "billing", "Billing", 30.0, true);
    screen.press("D / b i l l Enter");
    let frame = screen.frame();
    assert!(frame.contains("/ bill") && frame.contains("Billing") && !frame.contains("Orders"), "{frame}");
    screen.press("y");
    assert!(copied().last().is_some_and(|text| text.starts_with("Billing · Builds · last 30s")), "{:?}", copied());
}

#[tokio::test]
async fn y_on_the_timeline_copies_the_picked_line() {
    let mut screen = screen("timeline-copy", json!({}));
    let at = screen.ui.now - Duration::from_secs(1);
    screen.controller.states[0].output.push("info: the newest line", at);
    screen.press("~ y");
    assert_eq!(copied().last().map(String::as_str), Some("Orders info: the newest line"));
}

#[tokio::test]
async fn the_spec_tab_filters_its_endpoints() {
    let mut screen = screen("spec-filter", json!({}));
    let document = json!({ "paths": {
        "/api/orders": { "get": { "tags": ["Orders"], "summary": "All orders" } },
        "/api/invoices": { "get": { "tags": ["Billing"], "summary": "All invoices" } }
    } });
    let operations = lazyrunner_core::run::openapi::parse(&document);
    let ready = super::super::spec::Loaded::Ready { from: "/swagger/v1/swagger.json".into(), operations };
    screen.ui.specs.insert("orders".into(), ready);
    screen.press("H Tab Tab / i n v Enter");
    let frame = screen.render(160, 30);
    assert!(frame.contains("/api/invoices") && !frame.contains("/api/orders"), "{frame}");
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Requests(_))), "still the spec tab");
}

#[tokio::test]
async fn r_lists_a_source_again_in_the_sources_section() {
    let (mut screen, _) = pulling_screen("sources-r");
    screen.press("Tab r");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Pull(_))), "r lists it (its password asked first)");
}

#[tokio::test]
async fn the_key_reference_and_the_commands_open_over_the_database_screen_too() {
    let (mut screen, _) = pulling_screen("database-help");
    screen.press("?");
    let frame = screen.frame();
    assert!(frame.contains("On Database") && frame.contains("pull again"), "{frame}");
    screen.press("Esc :");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Palette { .. })), "the commands");
    assert!(screen.ui.picker.is_some(), "over the database screen");
    screen.press("t e s t s Enter");
    screen.frame();
    assert!(screen.ui.picker.is_none(), "a command that opens a view leaves the database screen for it");
}
