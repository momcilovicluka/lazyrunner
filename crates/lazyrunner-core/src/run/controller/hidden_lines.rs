//! `Alt+h`: the kinds of lines an app's column leaves out (`run::hidden_lines`), kept with the project's settings.

use serde_json::{Value, json};

use super::Controller;
use crate::run::hidden_lines::{HiddenLines, SETTING};

impl Controller {
    /// Leaves the lines like `lines` out of app `key`'s column, or shows them again; whether they're left out now. Kept
    /// for the app between runs.
    pub fn toggle_hidden_lines(&mut self, key: &str, lines: HiddenLines) -> bool {
        let Some(state) = self.state(key) else { return false };
        let mut hidden: Vec<HiddenLines> =
            state.hidden.iter().filter(|each| each.kind != lines.kind).cloned().collect();
        let hides = hidden.len() == state.hidden.len();
        if hides {
            hidden.push(lines);
        }
        self.set_hidden_lines(key, hidden);
        hides
    }

    /// The kinds app `key`'s column leaves out from now on; none shows every line again.
    pub fn set_hidden_lines(&mut self, key: &str, hidden: Vec<HiddenLines>) {
        let written: Vec<Value> = hidden.iter().map(HiddenLines::written).collect();
        if let Some(state) = self.states.iter_mut().find(|state| state.key == key) {
            (state.hidden, state.scroll) = (hidden, 0);
        }
        self.set_app_setting(key, SETTING, (!written.is_empty()).then(|| json!(written)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::hidden_lines;
    use crate::testing::TempDir;

    #[tokio::test]
    async fn what_a_column_hides_is_kept_with_the_settings_and_a_password_is_not() {
        let temp = TempDir::new("hidden-lines");
        let (mut controller, _rx) = super::super::tests::controller(&temp, json!({}));
        let key = controller.apps[0].key.clone();
        let lines = HiddenLines::new(7, "Connecting with Server=db;Password=hunter;");
        assert!(!lines.text.contains("hunter"), "{}", lines.text);
        controller.states[0].scroll = 4;
        assert!(controller.toggle_hidden_lines(&key, lines.clone()));
        assert_eq!(controller.states[0].scroll, 0);
        assert_eq!(hidden_lines::load(&controller.config, &key), std::slice::from_ref(&lines));
        controller.states[0].hidden.clear();
        controller.reload_settings();
        assert_eq!(controller.states[0].hidden, std::slice::from_ref(&lines), "read again from the file");
        assert!(!controller.toggle_hidden_lines(&key, lines), "again shows them");
        assert!(controller.config["apps"][&key].get(SETTING).is_none(), "nothing hidden: nothing kept");
    }
}
