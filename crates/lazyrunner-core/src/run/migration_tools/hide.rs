//! What a tool prints, without the secrets in it, before anything keeps it: a failed connection names its URL, a
//! traceback the settings it was made with.

use std::sync::LazyLock;

use regex::Regex;

use crate::run::secrets::{SECRET_WORDS, mask_text};

const MASK: &str = "***";
/// A value shorter than this isn't looked for: it'd be found in ordinary words.
const SHORTEST: usize = 4;

/// The values not to show: those of an app's variables that are named for a secret.
#[derive(Clone, Debug, Default)]
pub struct Hide(Vec<String>);

impl Hide {
    pub fn of(env: &[(String, String)]) -> Self {
        let named = |name: &str| SECRET_WORDS.iter().any(|word| name.to_lowercase().contains(word));
        let mut values: Vec<String> = env
            .iter()
            .filter(|(name, value)| named(name) && value.chars().count() >= SHORTEST)
            .map(|(_, value)| value.clone())
            .collect();
        values.sort_by_key(|value| std::cmp::Reverse(value.len()));
        Self(values)
    }

    /// `line` with a URL's password masked to its last `@` (one in the password too), a quoted one, the ones of a
    /// connection string, and the app's own.
    pub fn line(&self, line: &str) -> String {
        static URL: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#"(://[^:/\s@'"]*:)[^\s'"]*@"#).expect("a valid pattern"));
        static QUOTED: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"(?i)((?:password|passwd|pwd)['"]?\s*[:=]\s*)(?:'[^']*'|"[^"]*")"#).expect("a valid pattern")
        });
        let line = self.0.iter().fold(line.to_string(), |line, value| line.replace(value.as_str(), MASK));
        let line = URL.replace_all(&line, "${1}***@");
        mask_text(&QUOTED.replace_all(&line, "${1}***"))
    }
}
