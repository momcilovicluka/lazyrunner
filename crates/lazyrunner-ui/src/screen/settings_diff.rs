//! `c` in the settings editor (#115): the profile's pending changes as Ctrl+S would write them - first each changed
//! field by its path, the app or item it belongs to named (`apps[0] (Orders).swagger: /swagger → /docs`), then the
//! file's lines that go and come, each wrapped whole so nothing of it is cut, a few unchanged lines around them.

use lazyrunner_core::settings::draft::{Draft, Line};
use lazyrunner_core::settings::{Step, get};
use serde_json::Value;
use unicode_width::UnicodeWidthStr;

use super::Ui;
use super::seg::{Seg, seg, take_cells, text_of};
use super::theme::C;

/// What names an item in a changed field's path: its name, else its key.
const NAMED_BY: [&str; 3] = ["name", "key", "script"];
/// What a field not there before or after is shown as.
const ABSENT: &str = "(not set)";
/// A line's mark and the indent its wrapped rest gets.
const GONE: &str = " - ";
const ADDED: &str = " + ";
const SAME: &str = "   ";
const CHANGED: &str = " • ";
const MORE: &str = "…";

/// A changed field's path, each list item in it named: `apps[0] (Orders).swagger`.
pub fn named(path: &[Step], profile: &Value) -> String {
    let mut text = String::new();
    for (at, step) in path.iter().enumerate() {
        match step {
            Step::Key(key) if text.is_empty() => text.push_str(key),
            Step::Key(key) => text.push_str(&format!(".{key}")),
            Step::Index(index) => {
                text.push_str(&format!("[{index}]"));
                let item = get(profile, &path[..=at]);
                let name = NAMED_BY.iter().find_map(|key| item.and_then(|item| item.get(*key)).and_then(Value::as_str));
                if let Some(name) = name {
                    text.push_str(&format!(" ({name})"));
                }
            }
        }
    }
    text
}

/// An unchanged line in `cells`, ending with `…` when it's longer: only the changed lines are shown whole.
fn cut(text: &str, cells: usize) -> String {
    if text.width() <= cells {
        text.to_string()
    } else {
        format!("{}{MORE}", take_cells(text, cells.saturating_sub(1)))
    }
}

fn shown(value: Option<&Value>) -> String {
    value.map_or_else(|| ABSENT.to_string(), text_of)
}

/// A line wrapped to `cells`: its mark first, the rest of it under, never cut.
fn wrapped(mark: &str, text: &str, color: C, cells: usize) -> Vec<Vec<Seg>> {
    let room = cells.saturating_sub(mark.width()).max(1);
    let mut rows = Vec::new();
    let mut rest = text;
    loop {
        let part = take_cells(rest, room);
        let lead = if rows.is_empty() { mark } else { SAME };
        rows.push(vec![seg(format!("{lead}{part}"), color)]);
        rest = &rest[part.len()..];
        if rest.is_empty() || part.is_empty() {
            return rows;
        }
    }
}

/// The diff's rows, `cells` wide, `rows` at most.
pub fn rows(ui: &Ui, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let Some(draft) = ui.profile_draft.as_ref() else { return Vec::new() };
    let mut lines = vec![vec![seg(format!(" {} - what Ctrl+S writes:", draft.file_name()), C::Cyan)]];
    lines.extend(summary(draft, cells));
    lines.push(Vec::new());
    for line in draft.diff() {
        match line {
            Line::Same(text) => lines.push(vec![seg(cut(&format!("{SAME}{text}"), cells), C::DarkGray)]),
            Line::Gone(text) => lines.extend(wrapped(GONE, &text, C::Red, cells)),
            Line::Added(text) => lines.extend(wrapped(ADDED, &text, C::Green, cells)),
            Line::Gap => lines.push(vec![seg(format!("{SAME}⋯"), C::DarkGray)]),
        }
    }
    lines.truncate(rows);
    lines
}

/// Each changed field: where, what it was, what it is.
fn summary(draft: &Draft, cells: usize) -> Vec<Vec<Seg>> {
    let mut lines = Vec::new();
    for change in draft.changes() {
        let at = named(&change.path, &draft.value);
        let text = format!("{at}: {} → {}", shown(change.before.as_ref()), shown(change.after.as_ref()));
        lines.extend(wrapped(CHANGED, &text, C::Yellow, cells));
    }
    lines
}

#[cfg(test)]
mod tests {
    use lazyrunner_core::settings::parse_path;
    use serde_json::json;

    use super::*;

    #[test]
    fn a_changed_field_names_the_app_it_belongs_to_and_a_long_line_wraps_whole() {
        let profile = json!({ "apps": [{ "key": "orders", "name": "Orders" }] });
        assert_eq!(named(&parse_path("apps[0].swagger"), &profile), "apps[0] (Orders).swagger");
        let line = "{ \"key\": \"orders\", \"name\": \"Orders\", \"swagger\": \"/docs\" },";
        let rows = wrapped(ADDED, line, C::Green, 30);
        let text: String = rows.iter().map(|row| row[0].text.chars().skip(3).collect::<String>()).collect();
        assert_eq!(text, line, "nothing of it cut");
        assert!(rows.len() > 1 && rows.iter().all(|row| row[0].text.width() <= 30));
    }
}
