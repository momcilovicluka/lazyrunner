//! The kinds of lines a column leaves out (`Alt+h`): every line like one picked - what changes from one to the next, a
//! time, an id, a port, doesn't count (`entries::Entry::kind`). One that says something went wrong is never left out.
//! Kept per app with the project's settings (`"apps": { "<key>": { "hidden": [{ "kind": …, "text": … }] } }`); only the
//! column leaves them out: the log file, the counts, the timeline and an agent still have them.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::app::AppState;
use super::entries::Entry;
use super::secrets::{SECRET_WORDS, mask_text};
use crate::apptypes;
use crate::output::{ColumnView, LevelFilter, OutputLine, blanked};

pub(super) const SETTING: &str = "hidden";
/// How much of a line its kind is named by.
const TEXT_CHARS: usize = 160;
/// Words before a secret that a setting's name hasn't.
const MORE_SECRET_WORDS: [&str; 3] = ["api-key", "api key", "authorization"];
static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"'[^']*'|"[^"]*""#).expect("a valid pattern"));

/// A kind of lines left out: what tells it, and what its lines say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HiddenLines {
    pub kind: u64,
    pub text: String,
}

/// `text` up to a word that says a secret follows, with quoted values blanked and what else is a secret masked: it's
/// written to the settings file.
fn without_secrets(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let secret = SECRET_WORDS.iter().chain(&MORE_SECRET_WORDS).filter_map(|word| lower.find(word)).min();
    let said = secret.map_or(text.to_string(), |at| format!("{}…", &text[..at]));
    QUOTED.replace_all(&mask_text(&said), "'#'").into_owned()
}

impl HiddenLines {
    /// The kind of the lines like `text`, named by what they say without what changes in them or may be a secret.
    pub fn new(kind: u64, text: &str) -> Self {
        Self { kind, text: blanked(&without_secrets(text)).chars().take(TEXT_CHARS).collect() }
    }

    fn read(value: &Value) -> Option<Self> {
        let kind = u64::from_str_radix(value["kind"].as_str()?, 16).ok()?;
        Some(Self { kind, text: value["text"].as_str().unwrap_or_default().to_string() })
    }

    pub(super) fn written(&self) -> Value {
        json!({ "kind": format!("{:016x}", self.kind), "text": self.text })
    }
}

/// The kinds app `key`'s column leaves out, from the settings.
pub fn load(config: &Value, key: &str) -> Vec<HiddenLines> {
    let kept = apptypes::app_setting(config, key, SETTING).as_array();
    kept.into_iter().flatten().filter_map(HiddenLines::read).collect()
}

/// Whether `entry` can be left out: not when it says something went wrong.
pub fn can_hide(entry: &Entry) -> bool {
    !entry.went_wrong()
}

impl AppState {
    /// Whether the column leaves `entry` out.
    pub fn hides(&self, entry: &Entry) -> bool {
        self.hidden.iter().any(|hidden| hidden.kind == entry.kind()) && can_hide(entry)
    }

    /// The lines a raw column shows and where each is among those kept (0 = the oldest), oldest first: those its level
    /// filter lets through that aren't of a kind it leaves out.
    pub fn column_lines(&self) -> Vec<(usize, &OutputLine)> {
        let oldest = self.output.number_at(0);
        let mut left_out = self.output.entries().iter().filter(|entry| self.hides(entry)).peekable();
        self.output
            .numbered(oldest, self.output.total())
            .enumerate()
            .filter(|(position, line)| {
                let number = oldest + *position as u64;
                while left_out.next_if(|entry| entry.last < number).is_some() {}
                self.filter.admits(line) && !left_out.peek().is_some_and(|entry| entry.holds(number))
            })
            .collect()
    }

    /// The newest lines a push can change the rows of: from the entry before the newest in a parsed view (the newest
    /// may turn out to be that one again), else from the newest while some are left out (it may turn out to be one of
    /// them), but for the oldest line kept, which may go.
    pub(super) fn changing_from(&self) -> u64 {
        let entries = self.output.entries();
        let newest = |back: usize| entries.iter().rev().nth(back).map_or(0, |entry| entry.first);
        match self.view {
            ColumnView::Parsed => newest(1),
            ColumnView::Raw if self.hidden.is_empty() => self.output.total() + 1,
            ColumnView::Raw => newest(0).max(self.output.number_at(0) + 1),
        }
    }

    /// The rows the lines from number `from` on take in the column.
    pub(super) fn rows_since(&self, from: u64) -> usize {
        let shown = self
            .output
            .entries()
            .iter()
            .rev()
            .take_while(|entry| entry.last >= from)
            .filter(|entry| !self.hides(entry));
        match (self.view, self.filter) {
            (ColumnView::Parsed, filter) => shown.filter(|entry| filter.admits_level(entry.level)).count(),
            (ColumnView::Raw, LevelFilter::All) => {
                shown.map(|entry| (entry.last + 1 - entry.first.max(from)) as usize).sum()
            }
            (ColumnView::Raw, filter) => shown
                .map(|entry| self.output.numbered(entry.first.max(from), entry.last))
                .map(|lines| lines.filter(|line| filter.admits(line)).count())
                .sum(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::output::Hue;

    fn state(lines: &[(&str, Hue)]) -> AppState {
        let mut state = AppState::new("orders");
        lines.iter().for_each(|(text, hue)| state.add_line(text, *hue, Instant::now()));
        state
    }

    fn hide(state: &mut AppState, at: usize) {
        let entry = state.output.entries().iter().nth(at).unwrap();
        state.hidden.push(HiddenLines::new(entry.kind(), &entry.message));
    }

    fn shown(state: &AppState) -> Vec<&str> {
        state.column_lines().into_iter().map(|(_, line)| line.text.trim()).collect()
    }

    #[test]
    fn a_whole_entry_like_the_hidden_one_goes_and_another_of_its_category_stays() {
        let mut state = state(&[
            ("info: Orders.Poll[0]", Hue::Cyan),
            ("      Polled 3 orders in 12 ms", Hue::Gray),
            ("info: Orders.Poll[0]", Hue::Cyan),
            ("      Queue is empty", Hue::Gray),
            ("info: Orders.Poll[0]", Hue::Cyan),
            ("      Polled 41 orders in 9 ms", Hue::Gray),
        ]);
        hide(&mut state, 0);
        assert_eq!(shown(&state), ["info: Orders.Poll[0]", "Queue is empty"], "its header goes with it");
        assert_eq!(state.column_lines()[0].0, 2, "a line keeps its place among all of them");
        assert_eq!(state.hidden[0].text, "Polled # orders in # ms", "named without what changes");
    }

    #[test]
    fn an_error_a_stack_and_a_failed_answer_still_show() {
        let mut state = state(&[
            ("GET /rates responded 200 in 3 ms", Hue::Gray),
            ("GET /rates responded 200 in 4 ms", Hue::Gray),
            ("GET /rates responded 503 in 5 ms", Hue::Gray),
            ("GET /rates responded 200 in 6 ms", Hue::Red),
            ("GET /rates responded 200 in 7 ms", Hue::Gray),
            ("    at Rates.get (rates.js:4:2)", Hue::Gray),
        ]);
        hide(&mut state, 0);
        let left: Vec<&str> = shown(&state);
        assert_eq!(left.len(), 4, "{left:?}");
        assert!(left[0].contains("503") && left[1].contains("6 ms") && left[2].contains("7 ms"), "{left:?}");
        let can: Vec<bool> = state.output.entries().iter().map(can_hide).collect();
        assert_eq!(can, [true, false, false, false], "nor can any of them be picked to hide");
    }

    #[test]
    fn what_may_be_a_secret_is_not_in_a_kinds_text() {
        for (line, kept) in [
            ("Connecting with Server=db;Password='hunter';", "Connecting with Server=db;…"),
            (r#"config {"apiKey":"abcdef"}"#, r#"config {"…"#),
            ("calling with client_secret=abcdef", "calling with client_…"),
            ("Authorization: Basic abcdef", "…"),
            ("SQL SELECT * FROM Users WHERE Name = 'Jane Doe'", "SQL SELECT * FROM Users WHERE Name = '#'"),
            ("GET https://me:hunter@host/x", "GET https://me:***@host/x"),
        ] {
            assert_eq!(HiddenLines::new(1, line).text, kept, "{line}");
        }
    }

    #[test]
    fn a_scrolled_back_column_stays_put_while_hidden_lines_come() {
        for view in [ColumnView::Raw, ColumnView::Parsed] {
            let mut state = state(&[
                ("info: Orders.Poll[0]", Hue::Cyan),
                ("      Polled 3 orders", Hue::Gray),
                ("started", Hue::Gray),
                ("ready", Hue::Gray),
            ]);
            hide(&mut state, 0);
            (state.view, state.scroll) = (view, 1);
            state.add_line("info: Orders.Poll[0]", Hue::Cyan, Instant::now());
            assert_eq!(state.scroll, 2, "{view:?}: not known yet to be one of them");
            state.add_line("      Polled 9 orders", Hue::Gray, Instant::now());
            assert_eq!(state.scroll, 1, "{view:?}: it is, so its header went too");
            state.add_line("listening", Hue::Gray, Instant::now());
            assert_eq!(state.scroll, 2, "{view:?}: a line it shows");
        }
    }

    #[test]
    fn a_scrolled_back_column_stays_put_once_the_buffer_is_full() {
        let mut state = AppState::new("orders");
        (0..crate::run::app::MAX_PANE_LINES).for_each(|_| state.add_line("same", Hue::Gray, Instant::now()));
        state.scroll = 3;
        state.add_line("same", Hue::Gray, Instant::now());
        assert_eq!(state.scroll, 4, "the oldest line went, the view didn't move");
    }
}
