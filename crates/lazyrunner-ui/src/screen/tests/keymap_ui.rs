//! Your own keys (#88): the key editor in the settings editor's Keys tab - its list, listening, a conflict swapped or
//! left, a clash with the terminal kept once and remembered, a preset's preview applied over the user's bindings,
//! reset and undo - and everything that follows the keymap: the main screen's keys, the panel's hints, `?`, the
//! palette, the `x` menu, the screens' bar and `list_actions`, while text typed into a prompt stays text.

use std::time::Duration;

use serde_json::{Value, json};

use super::super::Overlay;
use super::super::key_clash::Place;
use super::super::key_editor::{self, editor};
use super::super::keymap::{self, Preset, Source};
use super::{Screen, agent};

/// The sample project with its profile in a copy of its own, as the settings editor's tests have it.
fn screen(label: &str, config: Value) -> Screen {
    super::settings_ui::settings_screen(label, config)
}

fn keys_file(screen: &Screen) -> Value {
    let path = keymap::path_beside(&screen.controller.paths().config_file).unwrap();
    serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_else(|_| "{}".into())).unwrap()
}

/// The editor's Keys tab, filtered to `filter`, its first row picked.
fn keys_tab(screen: &mut Screen, filter: &str) {
    if editor(&screen.ui).is_none() {
        screen.press(", K");
    }
    assert!(editor(&screen.ui).is_some(), "`, K` opens the Keys tab");
    screen.press("/ Esc /");
    for c in filter.chars() {
        let key = if c == ' ' { "Space".to_string() } else { c.to_string() };
        screen.press(&key);
    }
    screen.press("Enter");
}

fn bound(screen: &Screen, id: &str) -> Vec<String> {
    key_editor::entries_with(&screen.ui, &screen.controller, &screen.ui.keymap)
        .into_iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.keys)
        .unwrap_or_default()
}

fn zellij() -> Place {
    Place::detect(|name| (name == "ZELLIJ").then(|| "0".to_string()))
}

#[tokio::test]
async fn keys_editor_list() {
    let mut screen = screen("keys-list", json!({}));
    screen.ui.keymap.set("timeline", vec!["Alt+t".into()]);
    screen.ui.keymap.set("theme", Vec::new());
    screen.ui.keymap.set_preset(Preset::Vim);
    screen.press(", K");
    let frame = screen.frame();
    for expected in ["Keys", "preset vim", "Start / stop Orders", "Space", "j k action"] {
        assert!(frame.contains(expected), "{expected}: {frame}");
    }
    insta::assert_snapshot!("keys_editor_list", frame);
    keys_tab(&mut screen, "time");
    let frame = screen.frame();
    assert!(frame.contains("● Timeline") && frame.contains(" Alt+t ") && frame.contains("yours"), "{frame}");
    keys_tab(&mut screen, "theme");
    assert!(screen.frame().contains("—"), "unbound shows a dim dash");
}

#[tokio::test]
async fn keys_editor_listening() {
    let mut screen = screen("keys-listening", json!({}));
    keys_tab(&mut screen, "zoom");
    screen.press("Enter");
    let frame = screen.frame();
    assert!(frame.contains("press a key…") && frame.contains("5 s"), "{frame}");
    insta::assert_snapshot!("keys_editor_listening", frame);
    screen.press("Esc");
    assert!(editor(&screen.ui).unwrap().listening.is_none(), "Esc cancels");
    screen.press("Enter");
    screen.ui.now += key_editor::LISTEN + Duration::from_millis(1);
    screen.frame();
    assert!(editor(&screen.ui).unwrap().listening.is_none(), "it listens 5 s");
    screen.press("Enter j");
    assert!(editor(&screen.ui).unwrap().listening.is_some(), "j moves around: refused, it still listens");
    assert!(screen.frame().contains("j moves around the screen"), "{}", screen.frame());
    screen.press("Alt+z");
    assert_eq!(bound(&screen, "zoom"), ["Alt+z"]);
    assert_eq!(keys_file(&screen)["zoom"], "Alt+z", "saved at once");
}

#[tokio::test]
async fn keys_editor_conflict() {
    let mut screen = screen("keys-conflict", json!({}));
    keys_tab(&mut screen, "zoom");
    screen.press("Enter t");
    let frame = screen.frame();
    assert!(frame.contains("conflicts with Theme picker"), "{frame}");
    insta::assert_snapshot!("keys_editor_conflict", frame);
    screen.press("Esc");
    assert_eq!((bound(&screen, "zoom"), bound(&screen, "theme")), (vec!["z".into()], vec!["t".into()]), "both left");
    screen.press("Enter t Enter");
    assert_eq!(bound(&screen, "zoom"), ["t"], "Enter again: swapped");
    assert_eq!(bound(&screen, "theme"), ["z"]);
    let file = keys_file(&screen);
    assert_eq!((&file["zoom"], &file["theme"]), (&json!("t"), &json!("z")));
    screen.press("Esc");
    screen.press("t");
    assert!(screen.ui.zoom, "t zooms now");
    screen.press("z");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Themes { .. })), "z picks a theme");
}

#[tokio::test]
async fn keys_editor_clash_warning() {
    let mut screen = screen("keys-clash", json!({}));
    screen.ui.keymap.place = zellij();
    keys_tab(&mut screen, "zoom");
    screen.press("Enter Ctrl+t");
    let frame = screen.frame();
    assert!(frame.contains("Ctrl+T is Zellij's tab mode here - it may never reach lazyrunner"), "{frame}");
    insta::assert_snapshot!("keys_editor_clash_warning", frame);
    assert!(screen.controller.log.iter().any(|line| line.text.contains("Zellij's tab mode")), "and in the log");
    screen.press("Esc");
    assert!(editor(&screen.ui).unwrap().listening.is_some(), "Esc picks another");
    screen.press("Ctrl+t Enter");
    assert_eq!(bound(&screen, "zoom"), ["Ctrl+T"], "Enter keeps it");
    assert_eq!(keys_file(&screen)["acknowledged"], json!(["Ctrl+T"]), "remembered");
    screen.press("a Ctrl+t");
    assert!(editor(&screen.ui).unwrap().pending.is_none(), "not warned again for that key");
    let place = screen.ui.keymap.place.clone();
    let _ = screen.ui.load_keymap(&screen.controller, place);
    assert!(screen.ui.keymap.acknowledged.contains("Ctrl+T"), "read back from keys.json");
}

#[tokio::test]
async fn keys_editor_preset_preview() {
    let mut screen = screen("keys-preset", json!({}));
    screen.ui.keymap.set("zoom", vec!["Alt+z".into()]);
    screen.ui.keymap.place = Place::detect(|name| (name == "TERM_PROGRAM").then(|| "vscode".to_string()));
    screen.press(", K p p p");
    let frame = screen.frame();
    assert!(frame.contains("minimal") && frame.contains("1 of yours kept"), "{frame}");
    screen.press("p");
    let frame = screen.frame();
    assert!(frame.contains("vim: 5 keys change · 1 of yours kept"), "{frame}");
    insta::assert_snapshot!("keys_editor_preset_preview", frame);
    screen.press("Esc");
    assert_eq!(screen.ui.keymap.preset, Preset::Default, "Esc leaves things as they were");
    screen.press("p Enter");
    assert_eq!(screen.ui.keymap.preset, Preset::Vim);
    assert_eq!(bound(&screen, "zoom"), ["Alt+z"], "the user's kept");
    assert_eq!(bound(&screen, "palette"), [":"]);
    assert_eq!(keys_file(&screen), json!({ "preset": "vim", "zoom": "Alt+z" }));
    let entry = key_editor::entries_with(&screen.ui, &screen.controller, &screen.ui.keymap)
        .into_iter()
        .find(|entry| entry.id == "layout")
        .unwrap();
    assert_eq!(entry.source, Source::Preset, "the preset's told from the user's");
}

#[tokio::test]
async fn a_preset_that_sets_a_key_taken_here_says_so() {
    let mut screen = screen("keys-preset-clash", json!({}));
    screen.ui.keymap.place = zellij();
    screen.press(", K p");
    assert!(screen.frame().contains("Ctrl+O is Zellij's session mode here"), "{}", screen.frame());
}

#[tokio::test]
async fn r_resets_one_capital_r_every_one_and_u_undoes() {
    let mut screen = screen("keys-reset", json!({}));
    screen.ui.keymap.set("zoom", vec!["Alt+z".into()]);
    screen.ui.keymap.set("theme", vec!["Alt+y".into()]);
    keys_tab(&mut screen, "zoom");
    screen.press("r");
    assert_eq!(bound(&screen, "zoom"), ["z"], "r: its default");
    screen.press("u");
    assert_eq!(bound(&screen, "zoom"), ["Alt+z"], "u: back");
    screen.press("R");
    assert!(screen.ui.keymap.mine.is_empty() && bound(&screen, "theme") == ["t"], "R: every default");
    screen.press("Delete");
    assert!(bound(&screen, "zoom").is_empty(), "Del unbinds");
}

#[tokio::test]
async fn the_main_screen_runs_its_keys_through_the_keymap() {
    let mut screen = screen("keys-dispatch", json!({}));
    screen.ui.keymap.set("timeline", vec!["Alt+t".into()]);
    screen.ui.keymap.set("zoom", vec!["Ctrl+R".into()]);
    screen.press("~");
    assert!(screen.ui.overlay.is_none(), "~ isn't the timeline's any more");
    screen.press("Alt+t");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Timeline(_))), "Alt+t is");
    screen.press("Esc Ctrl+R");
    assert!(screen.ui.reload.is_none() && screen.ui.zoom, "Ctrl+R went to zoom, not the reload");
    screen.ui.keymap.set("jump-back", vec!["Alt+b".into()]);
    assert!(!screen.ui.keymap.claims("Ctrl+O"), "Ctrl+O no longer jumps back");
    screen.ui.keymap.set("requests", vec!["Alt+h".into()]);
    screen.press("Alt+h");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Requests(_))), "a screen opens on its new key");
    assert!(screen.frame().contains("Alt+t  d"), "the bar shows the keys as bound: {}", screen.frame());
}

#[tokio::test]
async fn hints_the_key_reference_the_palette_the_menu_and_list_actions_show_the_users_keys() {
    let mut screen = screen("keys-everywhere", json!({}));
    screen.running();
    screen.ui.keymap.set("restart", vec!["Alt+r".into()]);
    screen.ui.keymap.set("quit", vec!["Ctrl+Q".into()]);
    let frame = screen.frame();
    assert!(frame.contains("Alt+r  restart"), "the panel: {frame}");
    screen.press("?");
    let keys = screen.render(200, 60);
    assert!(keys.contains("Alt+r") && keys.contains("Ctrl+Q"), "?: {keys}");
    screen.press("Esc :");
    for c in "restart".chars() {
        screen.press(&c.to_string());
    }
    assert!(screen.frame().contains(" Alt+r "), "the palette: {}", screen.frame());
    screen.press("Esc x");
    assert!(screen.frame().contains(" Alt+r "), "the x menu: {}", screen.frame());
    screen.press("Esc");
    let listed = agent(&mut screen, "actions", json!({}), None);
    let actions = listed["result"]["actions"].as_array().cloned().unwrap_or_default();
    let restart = actions.iter().find(|action| action["id"] == "restart").cloned().unwrap_or_default();
    assert_eq!((&restart["key"], &restart["keys"]), (&json!("Alt+r"), &json!(["Alt+r"])), "{restart}");
    let quit = actions.iter().find(|action| action["id"] == "quit").cloned().unwrap_or_default();
    assert_eq!(quit["key"], "Ctrl+Q");
    let ran = agent(&mut screen, "run_action", json!({ "key": "zoom" }), None);
    assert!(screen.ui.zoom, "run_action takes an id too: {ran}");
}

#[tokio::test]
async fn text_typed_into_a_prompt_stays_text_whatever_the_keys() {
    let mut screen = screen("keys-text", json!({}));
    screen.running();
    screen.ui.keymap.set("zoom", vec!["a".into()]);
    screen.ui.keymap.set("timeline", vec!["Alt+t".into()]);
    screen.press("/ a");
    assert_eq!(screen.ui.search.as_ref().map(|search| search.query.as_str()), Some("a"), "searched, not zoomed");
    assert!(!screen.ui.zoom);
    screen.press("Esc Esc : a");
    assert!(matches!(&screen.ui.overlay, Some(Overlay::Palette { query, .. }) if query == "a"), "the palette's text");
    screen.press("Alt+t");
    assert!(matches!(screen.ui.overlay, Some(Overlay::Palette { .. })), "Alt+t types in the palette");
}

#[tokio::test]
async fn the_key_reference_marks_a_default_taken_here_and_names_the_key_that_does_the_same() {
    let mut screen = screen("keys-defaults-taken", json!({}));
    screen.ui.keymap.place = Place::detect(|name| (name == "TERM_PROGRAM").then(|| "iTerm.app".to_string()));
    screen.press("?");
    let frame = screen.render(200, 60);
    assert!(frame.contains("Alt+← is the terminal's here - Ctrl+O does the same"), "{frame}");
}

#[tokio::test]
async fn the_minimal_preset_keeps_every_key_in_the_left_hands_reach() {
    let mut screen = screen("keys-minimal", json!({}));
    screen.ui.keymap.set_preset(Preset::Minimal);
    let right = "yuiophjklnmYUIOPHJKLNM67890-=[]\\;',./^&*()_+{}|:\"<>?";
    for entry in key_editor::entries_with(&screen.ui, &screen.controller, &screen.ui.keymap) {
        for key in &entry.keys {
            let first = key.split(' ').next().unwrap_or(key);
            let base = first.rsplit('+').next().unwrap_or(first);
            let reach = !(base.chars().count() == 1 && right.contains(base)) && !base.contains(['←', '→']);
            assert!(reach, "{}: {key}", entry.id);
        }
    }
}

#[tokio::test]
async fn keys_json_problems_are_reported_once() {
    let mut screen = screen("keys-report", json!({}));
    let path = keymap::path_beside(&screen.controller.paths().config_file).unwrap();
    std::fs::write(&path, r#"{ "fly": "f", "zoom": "Hyper+z" }"#).unwrap();
    let said = screen.ui.load_keymap(&screen.controller, Place::default());
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(screen.ui.load_keymap(&screen.controller, Place::default()).is_empty(), "once");
}

#[tokio::test]
async fn nothing_in_the_key_editor_moves_with_reduced_motion_and_listening_draws_every_frame_without() {
    let mut screen = screen("keys-motion", json!({}));
    screen.ui.motion.enabled = true;
    keys_tab(&mut screen, "zoom");
    screen.press("Enter");
    assert!(key_editor::animating(&screen.ui), "the keycap pulses, drawn every frame");
    screen.press("t");
    assert!(key_editor::animating(&screen.ui), "the conflicting row nudges");
    screen.ui.now += key_editor::NUDGE;
    screen.frame();
    screen.press("Enter");
    assert!(key_editor::animating(&screen.ui), "the saved row flashes");

    let mut still = self::screen("keys-still", json!({ "reducedMotion": true }));
    still.ui.motion.enabled = true;
    keys_tab(&mut still, "zoom");
    still.press("Enter");
    assert!(!key_editor::animating(&still.ui), "nothing moves with reduced motion");
}
