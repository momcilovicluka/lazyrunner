//! The port map (P) with more ports than its table has rows for: the picked one stays in view, and the rest are counted.

use lazyrunner_core::run::Event;
use lazyrunner_core::run::net::Listening;
use serde_json::json;

use super::super::{Overlay, ports};
use super::{Screen, screen};

const CELLS: usize = 150;

/// The view's lines, `rows` of them, with the port at `picked` picked.
fn view(screen: &mut Screen, picked: usize, rows: usize) -> Vec<String> {
    if let Some(Overlay::Ports { index, .. }) = &mut screen.ui.overlay {
        *index = picked;
    }
    let lines = ports::rows(&mut screen.ui, &screen.controller, CELLS, rows);
    lines.iter().map(|line| line.iter().map(|part| part.text.as_str()).collect()).collect()
}

/// The row of the table's titles.
fn titles(lines: &[String]) -> usize {
    lines.iter().position(|line| line.trim_start().starts_with("port ")).unwrap()
}

/// The ports the table shows.
fn listed(lines: &[String]) -> Vec<u16> {
    let rows = lines.iter().skip(titles(lines) + 1);
    rows.filter_map(|line| line.trim_start_matches([' ', '▌']).split(' ').next()?.parse::<u16>().ok()).collect()
}

#[tokio::test]
async fn a_table_longer_than_the_screen_follows_the_picked_port_and_counts_the_rest() {
    let mut screen = screen("ports-long", json!({}));
    screen.controller.reserved = Vec::new;
    screen.controller.handle(Event::Listening(Listening::default()));
    screen.press("P");
    let whole = view(&mut screen, 0, 40);
    let all = listed(&whole);
    assert!(all.len() >= 3, "{whole:?}");
    assert!(!whole.iter().any(|line| line.contains(" more ")), "all of it fits: {whole:?}");
    let titles = titles(&whole) + 1;

    let exactly = view(&mut screen, 0, titles + all.len());
    assert_eq!(listed(&exactly), all, "it fits to the last row: {exactly:?}");

    // Room for all but one: one row fewer still, as the last says what's left out.
    for (picked, port) in all.iter().enumerate() {
        let short = view(&mut screen, picked, titles + all.len() - 1);
        let shown = listed(&short);
        assert!(shown.contains(port), "the picked port is in view: {short:?}");
        assert_eq!((shown.len(), short.len()), (all.len() - 2, titles + all.len() - 1), "{short:?}");
        let above = all.iter().position(|each| *each == shown[0]).unwrap();
        let said = match (above, all.len() - shown.len() - above) {
            (0, below) => format!("… {below} more below"),
            (above, 0) => format!("… {above} more above"),
            (above, below) => format!("… {above} more above · {below} more below"),
        };
        assert_eq!(short.last().unwrap().trim(), said, "{short:?}");
    }
}
