//! Keys as `keys.json` and the key editor name them (#88): one name per key, whichever way it's written or pressed -
//! `Ctrl+r` and `ctrl+R` are `Ctrl+R`, `Alt+Left` is `Alt+←`, `Shift+a` is `A`. The modifiers come in the order Ctrl,
//! Alt, Shift, then Win or Cmd; a letter with Ctrl is a capital (`Ctrl+L`), Shift with it said (`Ctrl+Shift+T`).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

const CTRL: &str = "Ctrl";
const ALT: &str = "Alt";
const SHIFT: &str = "Shift";
const WIN: &str = "Win";
const CMD: &str = "Cmd";
/// The function keys there are.
const FUNCTION_KEYS: u8 = 24;

/// The modifiers a key is pressed with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Held {
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
    cmd: bool,
}

/// The key's name as written in `keys.json` (`ctrl+r`, `Alt+Left`, `Ctrl++`), or None when it isn't a key.
pub fn parse(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    let (mods, base) = match text.strip_suffix("++") {
        Some(rest) => (rest, "+"),
        None if text == "+" => ("", "+"),
        None => text.rsplit_once('+').unwrap_or(("", text)),
    };
    let mut held = Held::default();
    for part in mods.split('+').filter(|part| !part.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "ctl" => held.ctrl = true,
            "alt" | "option" | "meta" => held.alt = true,
            "shift" => held.shift = true,
            "win" | "super" | "windows" => held.win = true,
            "cmd" | "command" => held.cmd = true,
            _ => return None,
        }
    }
    let mut chars = base.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_control() => Some(char_name(held, c, false)),
        _ => named(base).map(|name| compose(held, &name)),
    }
}

/// The name of a key as the terminal sent it; None for what has no name (a media key, a lone modifier).
pub fn of_event(key: &KeyEvent) -> Option<String> {
    let held = Held {
        ctrl: key.modifiers.contains(KeyModifiers::CONTROL),
        alt: key.modifiers.contains(KeyModifiers::ALT),
        shift: key.modifiers.contains(KeyModifiers::SHIFT),
        win: key.modifiers.contains(KeyModifiers::SUPER),
        cmd: false,
    };
    let name = match key.code {
        KeyCode::Char(c) if held.ctrl && held.alt && !c.is_ascii_alphanumeric() => return Some(c.to_string()),
        KeyCode::Char(' ') => "Space".to_string(),
        KeyCode::Char(c) if !c.is_control() => return Some(char_name(held, c, true)),
        KeyCode::BackTab => return Some(compose(Held { shift: true, ..held }, "Tab")),
        KeyCode::Tab => "Tab".into(),
        KeyCode::Enter => "Enter".into(),
        KeyCode::Esc => "Esc".into(),
        KeyCode::Backspace => "Backspace".into(),
        KeyCode::Up => "↑".into(),
        KeyCode::Down => "↓".into(),
        KeyCode::Left => "←".into(),
        KeyCode::Right => "→".into(),
        KeyCode::PageUp => "PageUp".into(),
        KeyCode::PageDown => "PageDown".into(),
        KeyCode::Home => "Home".into(),
        KeyCode::End => "End".into(),
        KeyCode::Insert => "Insert".into(),
        KeyCode::Delete => "Delete".into(),
        KeyCode::F(n) => format!("F{n}"),
        _ => return None,
    };
    Some(compose(held, &name))
}

/// A character key: a letter with Ctrl a capital, with Shift said (a capital pressed with Ctrl is Shift's, one
/// written isn't: `Ctrl+O`); a capital without Ctrl is Shift's own.
fn char_name(held: Held, c: char, pressed: bool) -> String {
    if c == ' ' {
        return compose(held, "Space");
    }
    if c.is_ascii_alphabetic() {
        if held.ctrl {
            let shift = held.shift || (pressed && c.is_ascii_uppercase());
            return compose(Held { shift, ..held }, &c.to_ascii_uppercase().to_string());
        }
        let letter = if held.shift { c.to_ascii_uppercase() } else { c };
        return compose(Held { shift: false, ..held }, &letter.to_string());
    }
    compose(Held { shift: held.shift && held.ctrl, ..held }, &c.to_string())
}

/// A named key, whatever it's called: `Escape` is `Esc`, `Left` and `LeftArrow` are `←`.
fn named(base: &str) -> Option<String> {
    let lower = base.to_ascii_lowercase();
    let name = match lower.as_str() {
        "space" => "Space",
        "tab" => "Tab",
        "enter" | "return" => "Enter",
        "esc" | "escape" => "Esc",
        "backspace" => "Backspace",
        "up" | "uparrow" => "↑",
        "down" | "downarrow" => "↓",
        "left" | "leftarrow" => "←",
        "right" | "rightarrow" => "→",
        "pageup" | "pgup" => "PageUp",
        "pagedown" | "pgdn" => "PageDown",
        "home" => "Home",
        "end" => "End",
        "insert" | "ins" => "Insert",
        "delete" | "del" => "Delete",
        "plus" => "+",
        _ => {
            let n = lower.strip_prefix('f')?.parse::<u8>().ok().filter(|n| (1..=FUNCTION_KEYS).contains(n))?;
            return Some(format!("F{n}"));
        }
    };
    Some(name.to_string())
}

fn compose(held: Held, base: &str) -> String {
    let mut name = String::new();
    for (on, part) in [(held.ctrl, CTRL), (held.alt, ALT), (held.shift, SHIFT), (held.win, WIN), (held.cmd, CMD)] {
        if on {
            name.push_str(part);
            name.push('+');
        }
    }
    name.push_str(base);
    name
}

/// Whether the key is pressed with Win or Cmd: the OS has those.
pub fn with_os_key(name: &str) -> bool {
    name.split('+').any(|part| part == WIN || part == CMD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_has_one_name_however_it_is_written() {
        assert_eq!(parse("ctrl+r").as_deref(), Some("Ctrl+R"));
        assert_eq!(parse("Ctrl+Shift+t").as_deref(), Some("Ctrl+Shift+T"));
        assert_eq!(parse("Ctrl+O").as_deref(), Some("Ctrl+O"));
        assert_eq!(parse("Alt+t").as_deref(), Some("Alt+t"));
        assert_eq!(parse("Shift+a").as_deref(), Some("A"));
        assert_eq!(parse("Alt+Left").as_deref(), Some("Alt+←"));
        assert_eq!(parse("Ctrl++").as_deref(), Some("Ctrl++"));
        assert_eq!(parse("escape").as_deref(), Some("Esc"));
        assert_eq!(parse("F11").as_deref(), Some("F11"));
        assert_eq!(parse("Win+d").as_deref(), Some("Win+d"));
        assert_eq!(parse("~").as_deref(), Some("~"));
        assert_eq!(parse("Hyper+x"), None);
        assert_eq!(parse("g g"), None, "one key, not a sequence");
        assert_eq!(parse("F99"), None);
    }

    #[test]
    fn a_pressed_key_has_the_same_name() {
        let pressed = |code, modifiers| of_event(&KeyEvent::new(code, modifiers));
        assert_eq!(pressed(KeyCode::Char('r'), KeyModifiers::CONTROL).as_deref(), Some("Ctrl+R"));
        assert_eq!(pressed(KeyCode::Char('t'), KeyModifiers::ALT).as_deref(), Some("Alt+t"));
        assert_eq!(pressed(KeyCode::Char('D'), KeyModifiers::ALT | KeyModifiers::SHIFT).as_deref(), Some("Alt+D"));
        assert_eq!(pressed(KeyCode::Left, KeyModifiers::ALT).as_deref(), Some("Alt+←"));
        assert_eq!(pressed(KeyCode::BackTab, KeyModifiers::SHIFT).as_deref(), Some("Shift+Tab"));
        assert_eq!(pressed(KeyCode::Char(' '), KeyModifiers::NONE).as_deref(), Some("Space"));
        assert_eq!(pressed(KeyCode::Char('@'), KeyModifiers::CONTROL | KeyModifiers::ALT).as_deref(), Some("@"));
        assert_eq!(pressed(KeyCode::Char('?'), KeyModifiers::SHIFT).as_deref(), Some("?"));
    }
}
