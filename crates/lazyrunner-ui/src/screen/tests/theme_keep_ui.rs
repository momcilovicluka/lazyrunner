//! `t` over any screen, MAGI's included: the theme picker opens beside it - the screen stays, it doesn't go back to the
//! columns - and Esc leaves it as it was.

use serde_json::json;

use super::super::Overlay;
use super::super::magi::{self, labels, motion::Face};
use super::super::screens::{self, Screen as View};
use super::{Screen, screen};

const WIDE: (u16, u16) = (160, 40);

fn wide(screen: &mut Screen) -> String {
    screen.render(WIDE.0, WIDE.1)
}

fn left(frame: &str, cells: usize) -> Vec<String> {
    frame.lines().map(|line| line.chars().take(cells).collect()).collect()
}

#[tokio::test]
async fn t_opens_the_picker_beside_the_screen_youre_on_and_esc_goes_back_to_it() {
    let mut columns = screen("theme-keep-columns", json!({}));
    columns.press("t");
    let over_columns = wide(&mut columns);
    let mut kept = 0;
    for view in View::ALL.into_iter().filter(|view| *view != View::Database) {
        let mut screen = screen("theme-keep", json!({}));
        screens::go(&mut screen.ui, &mut screen.controller, view);
        if screens::current(&screen.ui) != Some(view) {
            continue;
        }
        kept += 1;
        let alone = wide(&mut screen);
        screen.press("t");
        assert!(matches!(screen.ui.overlay, Some(Overlay::Themes { .. })), "{view:?}: the picker");
        assert_eq!(View::of(screen.ui.behind.as_ref()), Some(view), "{view:?}: over the screen");
        let picking = wide(&mut screen);
        assert!(picking.contains("Dark"), "{view:?}: the picker's themes: {picking}");
        assert_eq!(left(&picking, 12)[0], left(&alone, 12)[0], "{view:?}: its bar stays: {picking}");
        assert_ne!(left(&picking, 60), left(&over_columns, 60), "{view:?}: not the columns: {picking}");
        screen.press("Esc");
        wide(&mut screen);
        assert_eq!(screens::current(&screen.ui), Some(view), "{view:?}: Esc goes back to it");
    }
    assert!(kept >= 5, "the screens that open with nothing running: {kept}");
}

#[tokio::test]
async fn over_magi_the_picker_opens_beside_it_and_magi_stays() {
    let mut screen = screen("theme-keep-magi", json!({}));
    screen.press("Alt+3");
    let balthasar = magi::letter_spaced(labels::BALTHASAR);
    assert!(wide(&mut screen).contains(&balthasar));
    screen.press("t");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Themes { .. })));
    assert_eq!(magi::showing(&screen.ui), Some(Face::Check), "MAGI's screen stays drawn");
    let picking = wide(&mut screen);
    assert!(picking.contains(&balthasar) && picking.contains("Dark"), "MAGI beside the picker: {picking}");
    screen.press("Down");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Themes { .. })), "the keys stay the picker's");
    screen.press("Esc");
    assert!(screen.ui.overlay.is_none() && screen.ui.magi.on, "Esc: MAGI again");
}
