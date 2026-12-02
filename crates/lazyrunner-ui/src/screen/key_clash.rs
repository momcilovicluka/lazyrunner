//! The shortcuts taken before lazyrunner sees them (#88): the terminal's - Windows Terminal, VS Code's terminal,
//! tmux's prefix, Zellij's modes, iTerm's word jumps - told apart by `WT_SESSION`, `TERM_PROGRAM`, `TMUX` and
//! `ZELLIJ`, and the OS's (`Alt+Tab`, `Alt+F4`, `Alt+Space`, `Ctrl+Alt+Delete`, every `Win` / `Cmd` combination).
//! A key taken where lazyrunner runs warns when it's bound; one taken by a terminal it isn't in is "elsewhere".

use super::key_names;

/// What can take a key first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Host {
    WindowsTerminal,
    VsCode,
    Tmux,
    Zellij,
    /// iTerm, Apple's Terminal and others that make `Alt+←` `→` word jumps.
    WordJumps,
    Os,
}

impl Host {
    pub fn name(self) -> &'static str {
        match self {
            Self::WindowsTerminal => "Windows Terminal",
            Self::VsCode => "VS Code",
            Self::Tmux => "tmux",
            Self::Zellij => "Zellij",
            Self::WordJumps => "the terminal",
            Self::Os => "the OS",
        }
    }
}

/// A shortcut a host takes, by the key's name.
pub struct Taken {
    pub key: &'static str,
    pub host: Host,
    pub does: &'static str,
}

const fn taken(key: &'static str, host: Host, does: &'static str) -> Taken {
    Taken { key, host, does }
}

/// Every shortcut known to be taken.
pub const TAKEN: [Taken; 27] = [
    taken("Ctrl+Shift+T", Host::WindowsTerminal, "new tab"),
    taken("Ctrl+Shift+W", Host::WindowsTerminal, "close pane"),
    taken("Ctrl+Shift+P", Host::WindowsTerminal, "command palette"),
    taken("Ctrl+Tab", Host::WindowsTerminal, "next tab"),
    taken("Ctrl+Shift+Tab", Host::WindowsTerminal, "previous tab"),
    taken("Alt+D", Host::WindowsTerminal, "split pane (Alt+Shift+D)"),
    taken("Alt+Enter", Host::WindowsTerminal, "full screen"),
    taken("F11", Host::WindowsTerminal, "full screen"),
    taken("Ctrl+,", Host::WindowsTerminal, "settings"),
    taken("Ctrl+P", Host::VsCode, "quick open"),
    taken("Ctrl+`", Host::VsCode, "terminal toggle"),
    taken("Ctrl+Shift+5", Host::VsCode, "terminal split"),
    taken("Ctrl+B", Host::Tmux, "prefix"),
    taken("Ctrl+P", Host::Zellij, "pane mode"),
    taken("Ctrl+T", Host::Zellij, "tab mode"),
    taken("Ctrl+N", Host::Zellij, "resize mode"),
    taken("Ctrl+O", Host::Zellij, "session mode"),
    taken("Ctrl+S", Host::Zellij, "scroll mode"),
    taken("Ctrl+G", Host::Zellij, "locked mode"),
    taken("Ctrl+Q", Host::Zellij, "quit"),
    taken("Alt+←", Host::WordJumps, "word jump back"),
    taken("Alt+→", Host::WordJumps, "word jump forward"),
    taken("Alt+Tab", Host::Os, "window switch"),
    taken("Alt+F4", Host::Os, "window close"),
    taken("Alt+Space", Host::Os, "window menu"),
    taken("Ctrl+Alt+Delete", Host::Os, "security screen"),
    taken("Ctrl+Alt+Tab", Host::Os, "window switch"),
];

/// Where lazyrunner runs: the hosts in front of it, from the environment (the OS is always there).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub hosts: Vec<Host>,
}

impl Place {
    /// From the environment `var` reads (the tests give one of their own).
    pub fn detect(var: impl Fn(&str) -> Option<String>) -> Self {
        let set = |name: &str| var(name).is_some_and(|value| !value.is_empty());
        let program = var("TERM_PROGRAM").unwrap_or_default();
        let mut hosts = Vec::new();
        if set("WT_SESSION") {
            hosts.push(Host::WindowsTerminal);
        }
        match program.as_str() {
            "vscode" => hosts.push(Host::VsCode),
            "iTerm.app" | "Apple_Terminal" | "WezTerm" => hosts.push(Host::WordJumps),
            _ => {}
        }
        if set("TMUX") {
            hosts.push(Host::Tmux);
        }
        if set("ZELLIJ") {
            hosts.push(Host::Zellij);
        }
        hosts.push(Host::Os);
        Self { hosts }
    }

    /// The real environment's.
    pub fn here() -> Self {
        Self::detect(|name| std::env::var(name).ok())
    }

    fn holds(&self, host: Host) -> bool {
        host == Host::Os || self.hosts.contains(&host)
    }
}

/// A key a host takes: which, what it does there, and whether lazyrunner runs in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clash {
    pub key: String,
    pub host: Host,
    pub does: &'static str,
    pub here: bool,
}

impl Clash {
    /// What the row and the log say: `Ctrl+P is Zellij's pane mode here - it may never reach lazyrunner`.
    pub fn said(&self) -> String {
        if self.here {
            format!("{} is {}'s {} here - it may never reach lazyrunner", self.key, self.host.name(), self.does)
        } else {
            format!("elsewhere: {}'s {}", self.host.name(), self.does)
        }
    }
}

/// What takes `key` first: a host lazyrunner runs in before one elsewhere.
pub fn clash(place: &Place, key: &str) -> Option<Clash> {
    if key_names::with_os_key(key) {
        return Some(Clash { key: key.into(), host: Host::Os, does: "shortcut", here: true });
    }
    let found = |here: bool| {
        TAKEN.iter().find(|taken| taken.key == key && place.holds(taken.host) == here).map(|taken| Clash {
            key: key.into(),
            host: taken.host,
            does: taken.does,
            here,
        })
    };
    found(true).or_else(|| found(false))
}

/// What takes `key` where lazyrunner runs, if anything does.
pub fn taken_here(place: &Place, key: &str) -> Option<Clash> {
    clash(place, key).filter(|clash| clash.here)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(vars: &[(&str, &str)]) -> Place {
        let vars: Vec<(String, String)> =
            vars.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect();
        Place::detect(|name| vars.iter().find(|(each, _)| each == name).map(|(_, value)| value.clone()))
    }

    #[test]
    fn the_terminal_is_told_apart_by_its_environment() {
        assert_eq!(place(&[]).hosts, [Host::Os]);
        assert_eq!(place(&[("WT_SESSION", "1")]).hosts, [Host::WindowsTerminal, Host::Os]);
        assert_eq!(
            place(&[("TERM_PROGRAM", "vscode"), ("TMUX", "/tmp/x")]).hosts,
            [Host::VsCode, Host::Tmux, Host::Os]
        );
        assert_eq!(place(&[("ZELLIJ", "0")]).hosts, [Host::Zellij, Host::Os]);
        assert_eq!(place(&[("TERM_PROGRAM", "iTerm.app")]).hosts, [Host::WordJumps, Host::Os]);
    }

    #[test]
    fn a_key_clashes_here_or_elsewhere() {
        let zellij = place(&[("ZELLIJ", "0")]);
        let here = clash(&zellij, "Ctrl+P").unwrap();
        assert_eq!(here.said(), "Ctrl+P is Zellij's pane mode here - it may never reach lazyrunner");
        let vscode = place(&[("TERM_PROGRAM", "vscode")]);
        assert_eq!(clash(&vscode, "Ctrl+P").unwrap().host, Host::VsCode);
        let plain = place(&[]);
        let elsewhere = clash(&plain, "Ctrl+B").unwrap();
        assert!(!elsewhere.here && elsewhere.said() == "elsewhere: tmux's prefix");
        assert!(taken_here(&plain, "Alt+Tab").is_some(), "the OS's keys are taken everywhere");
        assert!(taken_here(&plain, "Win+e").is_some(), "and every Win combination");
        assert_eq!(clash(&plain, "z"), None);
    }
}
