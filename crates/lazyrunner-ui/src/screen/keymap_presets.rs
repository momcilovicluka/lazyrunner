//! The keymaps that ship with lazyrunner (#88): a base the user's own bindings go on top of. Each lists only what it
//! changes from lazyrunner's own keys, which already follow vim and lazygit; an empty list leaves the action to the
//! palette. The keys that move around - `h` `j` `k` `l`, `gg` `G`, `Ctrl+d` `Ctrl+u`, `/` `n` `N` - stay as they are
//! in every one.

/// A preset's bindings: action id, its keys.
pub type Bindings = &'static [(&'static str, &'static [&'static str])];

/// The keymap to start from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preset {
    /// lazyrunner's keys as they are.
    #[default]
    Default,
    /// Nothing that needs the arrows: `Ctrl+O` back, `Alt+i` forward (Ctrl+I is Tab), `:` the palette alone (no
    /// Ctrl+P), `Ctrl+W` the layout as vim's windows, `Alt+t` the timeline (no `~` chord).
    Vim,
    /// lazygit's: `e` opens in the editor (the start sheet moves to `Alt+e`).
    Lazygit,
    /// One hand: every action within the left hand's reach - no arrows, no F keys, no right-hand keys - the less
    /// used ones only in the palette.
    Minimal,
}

const VIM: Bindings = &[
    ("jump-back", &["Ctrl+O"]),
    ("jump-forward", &["Alt+i"]),
    ("palette", &[":"]),
    ("layout", &["Ctrl+W"]),
    ("timeline", &["Alt+t"]),
];

const LAZYGIT: Bindings = &[("open-in-editor", &["e"]), ("start-sheet", &["Alt+e"])];

const MINIMAL: Bindings = &[
    ("start", &["a"]),
    ("adopt", &["Alt+a"]),
    ("start-all", &["A"]),
    ("repeat", &["Alt+r"]),
    ("repeat-history", &[]),
    ("install", &[]),
    ("npm-ci", &[]),
    ("npm-install", &[]),
    ("open-seq", &[]),
    ("open-log", &[]),
    ("open-in-editor", &["Alt+e"]),
    ("launch-profile", &[]),
    ("log-levels", &[]),
    ("branch-changes", &[]),
    ("worktrees", &[]),
    ("jobs", &[]),
    ("share", &[]),
    ("share-public", &[]),
    ("share-qr", &[]),
    ("copy", &["c"]),
    ("requests", &["Alt+w"]),
    ("migrations", &[]),
    ("audit", &[]),
    ("ports", &[]),
    ("lint", &[]),
    ("stack", &[]),
    ("code-map", &[]),
    ("git", &["Alt+g"]),
    ("search", &["f"]),
    ("level-filter", &["Alt+f"]),
    ("hidden-lines", &[]),
    ("jump-back", &["Alt+a"]),
    ("jump-forward", &["Alt+s"]),
    ("mark", &[]),
    ("prev-mark", &[]),
    ("next-mark", &[]),
    ("marks", &[]),
    ("profile-cpu", &[]),
    ("widen", &[]),
    ("narrow", &[]),
    ("equal-widths", &[]),
    ("layout", &[]),
    ("clear", &[]),
    ("settings", &["`"]),
    ("help", &["#"]),
    ("palette", &["Ctrl+E"]),
];

impl Preset {
    pub const ALL: [Self; 4] = [Self::Default, Self::Vim, Self::Lazygit, Self::Minimal];

    /// Its name in `keys.json` and the editor's title.
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Vim => "vim",
            Self::Lazygit => "lazygit",
            Self::Minimal => "minimal",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|preset| preset.name().eq_ignore_ascii_case(name.trim()))
    }

    /// The next one, round the end (`p` in the editor).
    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|each| *each == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }

    pub fn bindings(self) -> Bindings {
        match self {
            Self::Default => &[],
            Self::Vim => VIM,
            Self::Lazygit => LAZYGIT,
            Self::Minimal => MINIMAL,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys the right hand types on a US keyboard, the arrows and the F keys.
    fn left_hand(key: &str) -> bool {
        let base = key.rsplit('+').next().unwrap_or(key);
        let right = "yuiophjklnmYUIOPHJKLNM67890-=[]\\;',./^&*()_+{}|:\"<>?";
        let named = ["←", "→", "↑", "↓", "PageUp", "PageDown", "Home", "End", "Enter", "Backspace", "Delete"];
        !(base.chars().count() == 1 && right.contains(base))
            && !named.contains(&base)
            && !(base.starts_with('F') && base.len() > 1)
    }

    #[test]
    fn every_preset_names_actions_and_keys_lazyrunner_knows() {
        for preset in Preset::ALL {
            for (id, keys) in preset.bindings() {
                assert!(super::super::keymap::IDS.contains(id), "{}: {id}", preset.name());
                for key in *keys {
                    assert_eq!(super::super::key_names::parse(key).as_deref(), Some(*key), "{}: {key}", preset.name());
                }
            }
            assert_eq!(Preset::parse(preset.name()), Some(preset));
        }
        assert_eq!(Preset::Minimal.next(), Preset::Default, "p goes round");
    }

    #[test]
    fn the_minimal_preset_stays_in_the_left_hands_reach() {
        for (id, keys) in Preset::Minimal.bindings() {
            for key in *keys {
                assert!(left_hand(key), "{id}: {key}");
            }
        }
    }

    #[test]
    fn the_vim_preset_needs_no_arrows() {
        for (_, keys) in Preset::Vim.bindings() {
            assert!(keys.iter().all(|key| !key.contains(['←', '→', '↑', '↓'])), "{keys:?}");
        }
    }
}
