//! `/` on the screens whose rows have no filter of their own - the migrations' contexts, the ports, the durations -
//! as the problems, requests, tests, audit and database screens have one: typed text narrows the rows to those that
//! hold it (any case), `Enter` keeps it, `Esc` drops it (then, again, closes the screen). One filter, for the screen
//! it was typed on; another screen starts without one. A box with rows of its own (the worktrees) keeps a filter of
//! its own that works the same.

use super::Ui;
use super::screens::Screen;
use super::seg::{Seg, seg};
use super::theme::C;

/// The filter: the screen it's for, what's typed, and whether it's being typed.
#[derive(Clone, Debug, Default)]
pub struct ListFilter {
    pub screen: Option<Screen>,
    pub text: String,
    pub typing: bool,
}

/// The hint while a filter is typed.
const TYPING_HINT: &str = " type to filter the rows · Enter keeps it · Esc drops it";

impl ListFilter {
    /// Its keys: `/` starts typing, and while typing the text, `Backspace`, `Enter` (keeps it) and `Esc` (drops it);
    /// `Esc` with a filter kept drops it. False for any other key.
    pub fn key(&mut self, name: &str) -> bool {
        if self.typing {
            match name {
                "Escape" => (self.text, self.typing) = (String::new(), false),
                "Enter" => self.typing = false,
                "Backspace" => {
                    self.text.pop();
                }
                "Space" => self.text.push(' '),
                _ if name.chars().count() == 1 => self.text.push_str(name),
                _ => {}
            }
            return true;
        }
        match name {
            "/" => self.typing = true,
            "Escape" if !self.text.is_empty() => self.text.clear(),
            _ => return false,
        }
        true
    }

    /// Whether a row's words pass it.
    pub fn passes(&self, words: &str) -> bool {
        self.text.is_empty() || super::columns::contains_ignore_case(words, &self.text)
    }

    /// The hint while it's typed, if it is.
    pub fn hint(&self) -> Option<&'static str> {
        self.typing.then_some(TYPING_HINT)
    }

    /// Its line - `/ text`, `cursor` after it while it's typed - when there is one.
    pub fn line(&self, cursor: &str) -> Option<Vec<Seg>> {
        (self.typing || !self.text.is_empty()).then(|| {
            let cursor = if self.typing { cursor } else { "" };
            vec![seg(format!(" / {}{cursor}", self.text), C::Cyan)]
        })
    }
}

/// The filter's text on `screen` (empty when it has none).
pub fn text(ui: &Ui, screen: Screen) -> &str {
    if ui.list_filter.screen == Some(screen) { &ui.list_filter.text } else { "" }
}

/// Whether a row's words pass `screen`'s filter.
pub fn passes(ui: &Ui, screen: Screen, words: &str) -> bool {
    ui.list_filter.screen != Some(screen) || ui.list_filter.passes(words)
}

/// Whether the filter is being typed on the screen open: its keys are text then.
pub fn typing(ui: &Ui) -> bool {
    ui.list_filter.typing && ui.list_filter.screen.is_some() && ui.list_filter.screen == super::screens::current(ui)
}

/// The filter's keys on `screen`: `/` starts typing, and while typing the text, `Backspace`, `Enter` (keeps it) and
/// `Esc` (drops it); `Esc` with a filter kept drops it. False for any other key.
pub fn key(ui: &mut Ui, screen: Screen, name: &str) -> bool {
    let filter = &mut ui.list_filter;
    if filter.screen != Some(screen) {
        *filter = ListFilter { screen: Some(screen), ..ListFilter::default() };
    }
    filter.key(name)
}

/// The hint while the filter is typed, if it is.
pub fn hint(ui: &Ui, screen: Screen) -> Option<&'static str> {
    (ui.list_filter.screen == Some(screen)).then(|| ui.list_filter.hint()).flatten()
}

/// The filter's line under the keys - `/ text`, the cursor while it's typed - when there is one.
pub fn line(ui: &Ui, screen: Screen) -> Option<Vec<Seg>> {
    (ui.list_filter.screen == Some(screen)).then(|| ui.list_filter.line(ui.cursor())).flatten()
}

/// The next of `shown` (the rows passing the filter, by their place) `by` rows from `at`, going round; `at` itself
/// when none passes.
pub fn step(shown: &[usize], at: usize, by: isize) -> usize {
    if shown.is_empty() {
        return at;
    }
    let here = shown.iter().position(|row| *row >= at).unwrap_or(0);
    let here = if shown.get(here) == Some(&at) { here as isize } else { here as isize - by.signum().max(0) };
    let count = shown.len() as isize;
    let next = if by.abs() == 1 { (here + by).rem_euclid(count) } else { (here + by).clamp(0, count - 1) };
    shown[next as usize]
}

/// `at` when it passes, else the first row that does.
pub fn kept(shown: &[usize], at: usize) -> usize {
    if shown.contains(&at) { at } else { shown.first().copied().unwrap_or(at) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_goes_from_one_shown_row_to_the_next_and_round() {
        let shown = [1, 4, 7];
        assert_eq!(step(&shown, 4, 1), 7);
        assert_eq!(step(&shown, 7, 1), 1, "round");
        assert_eq!(step(&shown, 1, -1), 7, "round back");
        assert_eq!(step(&shown, 5, 1), 7, "from a hidden row, the next shown");
        assert_eq!(step(&shown, 5, -1), 4, "and back, the one before");
        assert_eq!(step(&shown, 1, 10), 7, "a page stops at the end");
        assert_eq!(step(&[], 3, 1), 3);
        assert_eq!((kept(&shown, 4), kept(&shown, 5), kept(&[], 5)), (4, 1, 5));
    }
}
