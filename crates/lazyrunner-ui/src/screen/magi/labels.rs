//! What MAGI says. Japanese only decorates - headings and stamps - and every fact is in English. A terminal can't say
//! for sure whether its font has the kanji (a width probe only tells how wide it thinks they are), so it's Japanese
//! unless the terminal surely has none (the Linux console) or `LAZYRUNNER_MAGI=english` asks.

/// The name the palette gives it when `magi` is typed whole, and that word.
pub const SYSTEM: &str = "MAGI SYSTEM";
pub const WORD: &str = "magi";
/// The action's id in `keys.json`, its key, and the key editor's label for it before it was ever opened.
pub const ACTION: &str = "magi";
pub const KEY: &str = "Alt+3";
pub const UNKNOWN: &str = "???";
/// Screen B's keys for the picked arm's window: their ids in `keys.json`, their keys, and their labels.
pub const SCROLL_KEYS: [(&str, &str, &str); 4] = [
    ("magi-page-up", "PageUp", "MAGI arm page up"),
    ("magi-page-down", "PageDown", "MAGI arm page down"),
    ("magi-top", "g", "MAGI arm top"),
    ("magi-bottom", "G", "MAGI arm bottom"),
];
/// The environment variable that asks for English decoration, and its value.
const ENV: &str = "LAZYRUNNER_MAGI";
const ENGLISH: &str = "english";
/// The terminal without a font for kanji.
const LINUX_CONSOLE: &str = "linux";

pub const MAGI: &str = "MAGI";
pub const MELCHIOR: &str = "MELCHIOR";
pub const BALTHASAR: &str = "BALTHASAR";
pub const CASPER: &str = "CASPER";
pub const TOO_SMALL: &str = "MAGI: TERMINAL TOO SMALL";
pub const OFFLINE: &str = "OFFLINE";
pub const ALL_GREEN: &str = "ALL GREEN";
pub const CODE: &str = "CODE";
pub const FILE: &str = "FILE";
pub const EXTENTION: &str = "EXTENTION";
pub const EX_MODE: &str = "EX_MODE";
pub const PRIORITY: &str = "PRIORITY";
pub const ON: &str = "ON";
pub const OFF: &str = "OFF";
pub const TYPE_B: &str = "LAZYRUNNER TYPE-B";
pub const TEST_SCREEN: &str = "TEST SCREEN";
pub const ON_MAGI: &str = "on MAGI-01";
pub const ORIGINAL: &str = "ORIGINAL";
pub const REMAINING: &str = "TIME REMAINING TO COLLAPSE";
pub const RAISED: &str = "TIME SINCE SCREEN RAISED";
pub const PROTECT: &str = "PROTECT NO.";
pub const SECONDS: &str = "sec.";
/// The countdown past zero.
pub const ACTIVITY_LIMIT: &str = "ACTIVITY LIMIT";
pub const ACTIVITY_LIMIT_JAPANESE: &str = "活動限界 · ACTIVITY LIMIT";
pub const HUB: &str = "MAGI 01";
pub const BOOT_LINES: [&str; 4] =
    ["MAGI SYSTEM 3.11 ... SELF CHECK", "CONNECTING MELCHIOR-1 ...", "BALTHASAR-2 ...", "CASPER-3 ... LINK OK"];

/// The decoration, in Japanese or in English.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Labels {
    pub english: bool,
}

impl Labels {
    /// As the environment says (`get` reads a variable).
    pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Self {
        let asked = get(ENV).is_some_and(|value| value.eq_ignore_ascii_case(ENGLISH));
        let console = get("TERM").as_deref() == Some(LINUX_CONSOLE);
        Self { english: asked || console }
    }

    fn pick(self, japanese: &'static str, english: &'static str) -> &'static str {
        if self.english { english } else { japanese }
    }

    pub fn periodic(self) -> &'static str {
        self.pick("定期検診", "PERIODIC CHECK")
    }
    pub fn appeal(self) -> &'static str {
        self.pick("提訴", "APPEAL")
    }
    pub fn resolution(self) -> &'static str {
        self.pick("決議", "RESOLUTION")
    }
    pub fn complete(self) -> &'static str {
        self.pick("終  了", "COMPLETE")
    }
    pub fn deliberating(self) -> &'static str {
        self.pick("審議中", "DELIBERATING")
    }
    pub fn passed(self) -> &'static str {
        self.pick("可決", "CARRIED")
    }
    pub fn rejected(self) -> &'static str {
        self.pick("否決", "REJECTED")
    }
    pub fn standby(self) -> &'static str {
        self.pick("待機", "STANDBY")
    }
    pub fn approve(self) -> &'static str {
        self.pick("承認", "APPROVED")
    }
    pub fn boot(self) -> &'static str {
        self.pick("起動", "START")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn japanese_unless_asked_or_on_the_linux_console() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).to_string())
        };
        assert!(!Labels::from_env(env(&[("TERM", "xterm-256color")])).english);
        assert!(Labels::from_env(env(&[("LAZYRUNNER_MAGI", "English")])).english);
        assert!(Labels::from_env(env(&[("TERM", "linux")])).english);
        assert_eq!(Labels { english: true }.periodic(), "PERIODIC CHECK");
        assert_eq!(Labels::default().rejected(), "否決");
    }
}
