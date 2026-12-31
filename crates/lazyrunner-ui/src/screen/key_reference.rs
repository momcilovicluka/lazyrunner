//! The key reference (`?`), on the whole screen: every key by group, the open screen's own first, filtered with `/`.

use lazyrunner_core::changelog::VERSION;
use lazyrunner_core::run::Controller;
use unicode_width::UnicodeWidthStr;

use super::actions::{self, Action};
use super::icons::{self, Icon};
use super::overlays::{box_inner, boxed};
use super::seg::{Seg, seg, width};
use super::theme::C;
use super::{Overlay, Ui};

/// The digits that focus a column, for the key reference: "1 2 3", or "1-9" for many columns.
fn column_digits(count: usize) -> String {
    let count = count.clamp(1, 9);
    if count <= 4 { (1..=count).map(|n| n.to_string()).collect::<Vec<_>>().join(" ") } else { format!("1-{count}") }
}

/// Opens the key reference at its first line, unfiltered.
pub fn open(ui: &mut Ui) {
    (ui.help_filter, ui.help_typing, ui.help_top) = (String::new(), false, 0);
    ui.overlay = Some(Overlay::Help);
}

/// Its keys: `/` filters it (`Enter` keeps the filter, `Esc` clears it), the scrolling keys scroll it when it's longer
/// than the screen, any other key closes it.
pub fn key(ui: &mut Ui, name: &str, key: &crossterm::event::KeyEvent) {
    if ui.help_typing {
        match name {
            "Escape" => (ui.help_filter, ui.help_typing) = (String::new(), false),
            "Enter" => ui.help_typing = false,
            "Backspace" => {
                ui.help_filter.pop();
            }
            _ => ui.help_filter.extend(super::keys::typed(key)),
        }
        return;
    }
    if name == "/" {
        (ui.help_typing, ui.help_filter, ui.help_top) = (true, String::new(), 0);
        return;
    }
    if ui.help_scrolls && super::keys::scroll_box(&mut ui.help_top, name) {
        return;
    }
    ui.help_filter.clear();
    ui.overlay = None;
}

/// Where one of an action's keys is taken in this terminal (#88): which, by what, and the key that does the same
/// (`⚠ Alt+← is the terminal's here - Ctrl+O does the same`), or that the palette finds it.
fn clash_said(ui: &Ui, action: &Action) -> Option<String> {
    let keys: Vec<&String> = std::iter::once(&action.key).chain(&action.alt).filter(|key| !key.is_empty()).collect();
    let taken = |key: &str| super::key_clash::taken_here(&ui.keymap.place, key);
    let clash = keys.iter().find_map(|key| taken(key))?;
    let instead = keys
        .iter()
        .find(|key| taken(key).is_none())
        .map_or_else(|| "the palette finds it".to_string(), |key| format!("{key} does the same"));
    let icon = icons::icon(ui.nerd, Icon::Clash);
    Some(format!("{icon} {} is {}'s here - {instead}", clash.key, clash.host.name()))
}

/// The groups' colours for their keys.
const GROUP_COLORS: [C; 6] = [C::Yellow, C::Green, C::Magenta, C::Cyan, C::Blue, C::DarkYellow];
/// The keys used most this session, listed at most.
const MOST_USED: usize = 6;
/// The cells a line's keys take, before the space ahead of what they do.
const KEY_CELLS: usize = 11;
/// Between two columns.
const GAP: usize = 4;
const MOST_COLUMNS: usize = 4;
/// What a full box takes of the screen's rows besides its lines: its edges, the footer and a row of air.
const BOX_ROWS: usize = 4;
const FOOTER: &str =
    "/ filters · any key closes · : searches every command · lowercase = focused app, uppercase = all apps or a tool";

/// Every action by group, lowercase and uppercase twins on one line, then navigation: in the columns that fit whole,
/// scrolling when they don't hold it all.
pub fn rows(ui: &mut Ui, controller: &Controller, cells: usize, rows: usize) -> Vec<Vec<Seg>> {
    let (inner, visible) = (box_inner(cells, usize::MAX), rows.saturating_sub(BOX_ROWS).max(1));
    let mut entries = entries(ui, controller);
    if columns(&entries, inner, visible).len() == 1 {
        entries = entries.iter().flat_map(|entry| wrapped(entry, inner)).collect();
    }
    let widths = columns(&entries, inner, visible);
    let per_column = entries.len().div_ceil(widths.len());
    ui.help_scrolls = per_column > visible;
    ui.help_top = ui.help_top.min(per_column.saturating_sub(visible));
    let top = ui.help_top;
    let line = |at: usize| {
        let mut line = Vec::new();
        for (column, column_width) in widths.iter().enumerate() {
            let Some(entry) = entries.get(column * per_column + at) else { break };
            line.extend(entry.clone());
            if column + 1 < widths.len() {
                line.push(seg(" ".repeat(column_width.saturating_sub(width(entry))), C::Gray));
            }
        }
        line
    };
    let lines: Vec<Vec<Seg>> = (top..per_column.min(top + visible)).map(line).collect();
    let footer = if ui.help_typing {
        format!("/{}{} · Enter keeps it · Esc clears it", ui.help_filter, ui.cursor())
    } else if ui.help_scrolls {
        format!("{}-{} of {per_column} · j k scroll · / filters · any other key closes", top + 1, top + lines.len())
    } else {
        FOOTER.into()
    };
    boxed(
        &icons::titled(ui.nerd, Icon::Keyboard, &format!("Keys · lazyrunner v{VERSION}")),
        lines,
        &footer,
        cells,
        rows,
        widths.iter().sum::<usize>().saturating_sub(GAP),
    )
}

/// How wide each column is, its gap too: the fewest columns (two at least) that show every entry in `visible` rows,
/// else as many as fit in `inner` cells with nothing cut off.
fn columns(entries: &[Vec<Seg>], inner: usize, visible: usize) -> Vec<usize> {
    let widths = |count: usize| -> Vec<usize> {
        let widest = |column: &[Vec<Seg>]| column.iter().map(|entry| width(entry)).max().unwrap_or(0) + GAP;
        entries.chunks(entries.len().div_ceil(count)).map(widest).collect()
    };
    let mut best = widths(1);
    for count in 2..=MOST_COLUMNS {
        let next = widths(count);
        if next.iter().sum::<usize>() > inner + GAP {
            break;
        }
        best = next;
        if entries.len().div_ceil(count) <= visible {
            break;
        }
    }
    best
}

/// `entry` in lines of `inner` cells at most: what doesn't fit goes on under what the keys do, broken between words.
fn wrapped(entry: &[Seg], inner: usize) -> Vec<Vec<Seg>> {
    let [keys, said @ ..] = entry else { return Vec::new() };
    if width(entry) <= inner {
        return vec![entry.to_vec()];
    }
    let mut lines = vec![vec![keys.clone()]];
    for part in said {
        for word in part.text.split_inclusive(' ') {
            let word = Seg { text: word.into(), ..part.clone() };
            let is_full = lines.last().is_some_and(|line| width(line) + word.text.trim_end().width() > inner);
            if is_full {
                lines.push(vec![seg(" ".repeat(width(std::slice::from_ref(keys))), C::Gray)]);
            }
            lines.last_mut().expect("the keys' line").push(word);
        }
    }
    lines
}

/// A line of the reference: the keys in their `color`, and what they do.
fn entry(color: C, keys: &str, label: &str) -> Vec<Seg> {
    vec![seg(format!("  {keys:<KEY_CELLS$} "), color), seg(label.to_string(), C::Gray)]
}

fn entries(ui: &Ui, controller: &Controller) -> Vec<Vec<Seg>> {
    let color = std::cell::Cell::new(C::Yellow);
    let entry = |keys: &str, label: &str| entry(color.get(), keys, label);
    let all = actions::actions(ui, controller);
    let mut groups: Vec<&str> = Vec::new();
    for action in &all {
        if !groups.contains(&action.group) {
            groups.push(action.group);
        }
    }
    let mut entries: Vec<Vec<Seg>> = Vec::new();
    let mut used: Vec<(&String, &usize)> = ui.key_counts.iter().collect();
    used.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    if !used.is_empty() {
        entries.push(vec![seg("You use most", C::White)]);
        for (key, count) in used.into_iter().take(MOST_USED) {
            let label = all.iter().find(|action| &action.key == key).map_or("", |action| action.label.as_str());
            entries.push(entry(key, &format!("{label} ×{count}")));
        }
    }
    // Opened from a screen: its own keys first. Filtered: every screen's.
    if let Some((title, keys)) = super::screen_keys::of(ui.behind.as_ref(), ui.picker.is_some()) {
        entries.push(vec![seg(format!("On {title}"), C::Cyan)]);
        entries.extend(keys.iter().map(|(keys, does)| entry(keys, does)));
    }
    if !ui.help_filter.is_empty() {
        entries.push(vec![seg("On the screens", C::Cyan)]);
        for (title, keys) in super::screen_keys::ALL {
            entries.extend(keys.iter().map(|(keys, does)| entry(keys, &format!("{title} · {does}"))));
        }
    }
    for (place, group) in groups.into_iter().enumerate() {
        color.set(GROUP_COLORS[place % GROUP_COLORS.len()]);
        entries.push(vec![seg(group, C::Cyan)]);
        for action in all.iter().filter(|action| action.group == group) {
            let key = action.key.as_str();
            // A focused-app key and its uppercase twin for every app - in the same group, the same verb - share a line
            // (u U); other keys stand alone (d D, m M, o O).
            let is_upper = key.len() == 1 && key.chars().all(|c| c.is_ascii_uppercase());
            let verb = |label: &str| label.split_whitespace().next().unwrap_or_default().to_string();
            let twinned = |other: &Action| other.group == action.group && verb(&other.label) == verb(&action.label);
            let lower = |other: &&Action| twinned(other) && other.focused && other.key == key.to_lowercase();
            if is_upper && !action.focused && all.iter().any(|other| lower(&other)) {
                continue;
            }
            if key == "-" {
                continue;
            }
            let twin = all.iter().find(|other| {
                twinned(other)
                    && action.focused
                    && !other.focused
                    && other.key != key
                    && other.key == key.to_uppercase()
                    && key.len() == 1
            });
            let warned = clash_said(ui, action);
            if let Some(twin) = twin {
                entries.push(entry(
                    &format!("{key} {}", twin.key),
                    &format!("{} · focused / all", action.label.replace(" the focused app", "")),
                ));
            } else if key == "+" {
                entries.push(entry("+ -", "Widen / narrow the focused column"));
            } else {
                entries.push(entry(key, &action.label));
            }
            if let (Some(warned), Some(last)) = (warned, entries.last_mut()) {
                last.push(seg(format!("  {warned}"), C::Yellow));
            }
        }
    }
    color.set(C::Yellow);
    entries.push(vec![seg("Navigate", C::Cyan)]);
    let digits = column_digits(controller.apps.len());
    for (keys, label) in [
        ("h l Tab", "focus another column"),
        (digits.as_str(), "jump to a column"),
        ("j k ↑ ↓", "scroll a line"),
        ("^u ^d ^b ^f", "half page / page (PgUp PgDn)"),
        ("gg G < >", "oldest / follow new output"),
        ("n N Esc", "search: older / newer / clear"),
        ("?", "on a screen: its own keys, listed first"),
    ] {
        entries.push(entry(keys, label));
    }
    if !ui.help_filter.is_empty() {
        let wanted = ui.help_filter.to_lowercase();
        let text = |entry: &Vec<Seg>| entry.iter().map(|part| part.text.to_lowercase()).collect::<String>();
        entries.retain(|entry| entry.len() > 1 && text(entry).contains(&wanted));
        if entries.is_empty() {
            entries.push(vec![seg(format!("No key matches '{}'.", ui.help_filter), C::DarkGray)]);
        }
    }
    entries
}
