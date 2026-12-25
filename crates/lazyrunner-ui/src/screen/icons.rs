//! The icons in lazyrunner's chrome - title bars, the status line, the views' headers - in two sets: symbols every
//! font has (the default), or Nerd Font icons (`, i`) for a terminal whose font is a Nerd Font, a "Mono" one, so each
//! icon takes one cell. With them an app's title shows its `"nerdIcon"`, else .NET's or its framework's (Angular,
//! React, Vue) else Node.js's; text written into the columns and the log stays as it is.

use lazyrunner_core::apptypes::{self, Framework};
use lazyrunner_core::profile::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// An app without an icon of its own, by its kind.
    Dotnet,
    Npm,
    Branch,
    Database,
    Tests,
    Requests,
    Migrations,
    /// A column scrolled back.
    Pause,
    /// Memory growing.
    Growing,
    Ok,
    Fail,
    Warn,
    /// A key a terminal or the OS takes first (#88).
    Clash,
    Skip,
    Queued,
    Cancelled,
    Reload,
    Readme,
    Changelog,
    /// The session resumed (#85).
    History,
    Releases,
    License,
    Bug,
    Idea,
    Source,
    Update,
    Person,
    Heart,
    /// The Health tab (#35), an alert, an acknowledged one.
    Health,
    Alert,
    Acknowledged,
    /// A hot frame in a flame chart (#83).
    Fire,
    Rust,
    /// The command palette's groups.
    Run,
    Tools,
    View,
    Help,
    Settings,
    /// An app up, or all of them.
    Up,
    /// Built, watching for changes (no port to ask).
    Watching,
    Stopped,
    /// An app that exited or couldn't start.
    Exited,
    /// A column's warnings count.
    Warnings,
    /// A column's level filter.
    Filter,
    Search,
    /// A duration's trend.
    Slower,
    Faster,
    /// The boxes' titles, and what they hold.
    Terminal,
    Bookmark,
    /// A secret's key, and a variable overridden on this machine (the start sheet).
    Lock,
    Pencil,
    /// The audit view's title.
    Shield,
    /// The stack map's title.
    Stack,
    /// An Angular (TypeScript) project in the code map.
    Angular,
    Keyboard,
    Package,
    /// A compose app, and Docker in the checklist.
    Docker,
    /// The palette's tasks.
    Tasks,
    /// A command app in Python, in Go, in Java.
    Python,
    Go,
    Java,
    /// The build map (#82).
    Hammer,
    Clipboard,
    Copy,
    Hourglass,
    /// The timeline (`~`).
    Timeline,
    Brush,
    /// A project's own theme.
    Pin,
    Sun,
    Moon,
    Globe,
    JavaScript,
    Link,
    /// An app running outside lazyrunner, adopted (#52).
    External,
    /// The log file an adopted app's column tails.
    LogFile,
    /// The startup checklist's checks.
    Git,
    Plug,
    Folder,
    /// The jump list in the panel.
    Back,
    Zip,
    /// A column showing what's new since its last run.
    Diff,
    /// Two worktrees' answers side by side (#118).
    Compare,
    /// A burst of one request (#121).
    Burst,
    /// A fault on an app's calls (#105).
    Fault,
    /// A log category at another level for a while (#112).
    Loud,
    /// The code map's tab, the endpoints' and the spec's.
    Code,
    Endpoints,
    Spec,
    /// The requests heatmap (#122).
    Heatmap,
    /// A snapshot of the run (#106).
    Camera,
    /// A whole server among the database sources (#114).
    Server,
    /// A suite's code coverage (#33): none in the plain set, where the `%` says it.
    Coverage,
    /// A worktree of the repo (#36).
    Worktree,
    /// A branch's open pull request (#36).
    PullRequest,
    /// Background jobs (#120).
    Jobs,
    /// Lint's findings (#125).
    Lint,
    /// The structured events the apps sent.
    Events,
    /// A .NET app's runtime: its garbage collection, heap, thread pool and exceptions (#119).
    Runtime,
    /// A parsed view's entry with more lines than it shows, folded or open (#27).
    Fold {
        open: bool,
    },
}

/// The icon, plain or (`nerd`) the Nerd Font's.
pub fn icon(nerd: bool, icon: Icon) -> &'static str {
    match (icon, nerd) {
        (Icon::Dotnet | Icon::Npm, false) => "■",
        (Icon::Dotnet, true) => "\u{e77f}", // .NET
        (Icon::Npm, true) => "\u{e718}",    // Node.js
        (Icon::Branch, false) => "⎇",
        (Icon::Branch, true) => "\u{e725}", // git branch
        (Icon::Database, false) => "DB",
        (Icon::Database | Icon::Migrations, true) => "\u{f1c0}", // database
        (Icon::Tests, false) => "⚗",
        (Icon::Tests, true) => "\u{f0c3}", // flask
        (Icon::Requests, false) => "⇄",
        (Icon::Requests, true) => "\u{f0ec}", // exchange
        (Icon::Migrations, false) => "⛁",
        (Icon::Pause, false) => "⏸",
        (Icon::Pause, true) => "\u{f04c}", // pause
        (Icon::Growing, false) => "↗",
        (Icon::Growing, true) => "\u{f201}", // line chart
        (Icon::Ok, false) => "✓",
        (Icon::Ok, true) => "\u{f00c}", // check
        (Icon::Fail, false) => "✗",
        (Icon::Fail, true) => "\u{f00d}", // times
        (Icon::Warn, false) => "!",
        (Icon::Warn, true) => "\u{f071}", // warning
        (Icon::Clash, false) => "⚠",
        (Icon::Clash, true) => "\u{f071}", // warning
        (Icon::Skip, false) => "–",
        (Icon::Skip, true) => "\u{f068}", // minus
        (Icon::Queued, false) => "◌",
        (Icon::Queued, true) => "\u{f43a}", // clock (Octicons': Font Awesome's is a solid disc in Cascadia NF)
        (Icon::Cancelled, false) => "■",
        (Icon::Cancelled, true) => "\u{f04d}", // stop
        (Icon::Reload, false) => "↻",
        (Icon::Reload, true) => "\u{f021}", // refresh
        (Icon::Readme, false) => "¶",
        (Icon::Readme, true) => "\u{f02d}", // book
        (Icon::Changelog, false) => "✦",
        (Icon::Changelog, true) => "\u{f1da}", // history
        (Icon::History, false) => "↺",
        (Icon::History, true) => "\u{f02da}", // md history
        (Icon::Releases, false) => "⇩",
        (Icon::Releases, true) => "\u{f02b}", // tag
        (Icon::License, false) => "§",
        (Icon::License, true) => "\u{f24e}", // balance scale
        (Icon::Bug, false) => "⚑",
        (Icon::Bug, true) => "\u{f188}", // bug
        (Icon::Idea, false) => "☼",
        (Icon::Idea, true) => "\u{f0eb}", // light bulb
        (Icon::Source, false) => "⑂",
        (Icon::Source, true) => "\u{f09b}", // GitHub
        (Icon::Update, false) => "⇣",
        (Icon::Update, true) => "\u{f019}", // download
        (Icon::Person, false) => "•",
        (Icon::Person, true) => "\u{f007}", // user
        (Icon::Heart, false) => "♥",
        (Icon::Heart, true) => "\u{f004}", // heart
        (Icon::Health, false) => "♥",
        (Icon::Health, true) => "\u{f21e}", // heartbeat
        (Icon::Alert, false) => "!",
        (Icon::Alert, true) => "\u{f0f3}", // bell
        (Icon::Acknowledged, false) => "!",
        (Icon::Acknowledged, true) => "\u{f1f6}", // bell slash
        (Icon::Fire, false) => "▲",
        (Icon::Fire, true) => "\u{f06d}", // fire
        (Icon::Rust, false) => "⚙",
        (Icon::Rust, true) => "\u{e7a8}", // Rust
        (Icon::Run, false) => "▸",
        (Icon::Run, true) => "\u{f04b}", // play
        (Icon::Tools, false) => "✱",
        (Icon::Tools, true) => "\u{f0ad}", // wrench
        (Icon::View, false) => "◧",
        (Icon::View, true) => "\u{f06e}", // eye
        (Icon::Help, false) => "?",
        (Icon::Help, true) => "\u{f059}", // question
        (Icon::Settings, false) => "≡",
        (Icon::Settings, true) => "\u{f013}", // cog
        (Icon::Up, false) => "●",
        (Icon::Up, true) => "\u{f04b}", // play
        (Icon::Watching, false) => "●",
        (Icon::Watching, true) => "\u{f06e}", // eye
        (Icon::Stopped, false) => "○",
        (Icon::Stopped, true) => "\u{f04d}", // stop
        (Icon::Exited, false) => "✗",
        (Icon::Exited, true) => "\u{f057}", // times circle
        (Icon::Warnings, false) => "△",
        (Icon::Warnings, true) => "\u{f071}", // warning
        (Icon::Filter, false) => "⧩",
        (Icon::Filter, true) => "\u{f0b0}", // filter
        (Icon::Search, false) => "⌕",
        (Icon::Search, true) => "\u{f002}", // search
        (Icon::Slower, false) => "▲",
        (Icon::Slower, true) => "\u{f062}", // arrow up
        (Icon::Faster, false) => "▼",
        (Icon::Faster, true) => "\u{f063}", // arrow down
        (Icon::Docker, false) => "■",
        (Icon::Python | Icon::Go | Icon::Java, false) => "■",
        (Icon::Java, true) => "\u{e738}", // Java
        (Icon::Hammer | Icon::Burst, false) => "⚒",
        (Icon::Hammer, true) => "\u{f0ad}", // wrench
        (Icon::Python, true) => "\u{e73c}", // Python
        (Icon::Go, true) => "\u{e724}",     // Go
        (Icon::Tasks, false) => "▸",
        (Icon::Tasks, true) => "\u{f0ae}",  // tasks
        (Icon::Docker, true) => "\u{e7b0}", // Docker
        (Icon::Terminal, false) => "$",
        (Icon::Terminal, true) => "\u{f120}", // terminal
        (Icon::Bookmark, false) => "▌",
        (Icon::Bookmark, true) => "\u{f02e}", // bookmark
        (Icon::Lock, false) => "*",
        (Icon::Lock, true) => "\u{f023}", // lock
        (Icon::Pencil, false) => "✎",
        (Icon::Pencil, true) => "\u{f040}", // pencil
        (Icon::Shield, false) => "◈",
        (Icon::Shield, true) => "\u{f132}", // shield
        (Icon::Angular, false) => "▲",
        (Icon::Angular, true) => "\u{e753}", // Angular
        (Icon::Stack, false) => "⋈",
        (Icon::Stack, true) => "\u{f1e0}", // share-alt: three linked nodes
        (Icon::Keyboard, false) => "?",
        (Icon::Keyboard, true) => "\u{f11c}", // keyboard
        (Icon::Package, false) => "▣",
        (Icon::Package, true) => "\u{f1b2}", // cube
        (Icon::Clipboard, false) => "⧉",
        (Icon::Clipboard, true) => "\u{f0ea}", // clipboard
        (Icon::Copy, false) => "⧉",
        (Icon::Copy, true) => "\u{f0c5}", // copy
        (Icon::Hourglass, false) => "⧗",
        (Icon::Hourglass, true) => "\u{f252}", // hourglass
        (Icon::Timeline, false) => "~",
        (Icon::Timeline, true) => "\u{f1da}", // history
        (Icon::Brush, false) => "◐",
        (Icon::Brush, true) => "\u{f1fc}", // paint brush
        (Icon::Pin, false) => "◆",
        (Icon::Pin, true) => "\u{f08d}", // thumb tack
        (Icon::Sun, false) => "○",
        (Icon::Sun, true) => "\u{f185}", // sun
        (Icon::Moon, false) => "●",
        (Icon::Moon, true) => "\u{f186}", // moon
        (Icon::Globe, false) => "@",
        (Icon::Globe, true) => "\u{f0ac}", // globe
        (Icon::JavaScript, false) => "J",
        (Icon::JavaScript, true) => "\u{e74e}", // JavaScript
        (Icon::Link, false) => "~",
        (Icon::Link, true) => "\u{f0c1}", // link
        (Icon::External, false) => "◆",
        (Icon::External, true) => "\u{f08e}", // external link
        (Icon::LogFile, false) => "~",
        (Icon::LogFile, true) => "\u{f15c}", // file text
        (Icon::Git, false) => "±",
        (Icon::Git, true) => "\u{e702}", // git
        (Icon::Plug, false) => "#",
        (Icon::Plug, true) => "\u{f1e6}", // plug
        (Icon::Folder, false) => "/",
        (Icon::Folder, true) => "\u{f07b}", // folder
        (Icon::Back, false) => "↶",
        (Icon::Back, true) => "\u{f0e2}", // undo
        (Icon::Zip, false) => "▤",
        (Icon::Zip, true) => "\u{f1c6}", // file archive
        (Icon::Diff | Icon::Compare, false) => "Δ",
        (Icon::Diff, true) => "\u{e728}",    // git compare
        (Icon::Compare, true) => "\u{f0db}", // columns
        (Icon::Burst, true) => "\u{f135}",   // rocket
        (Icon::Fault, false) => "↯",
        (Icon::Fault, true) => "\u{f0e7}", // bolt
        (Icon::Loud, false) => "±",
        (Icon::Loud, true) => "\u{f0a1}", // bullhorn
        (Icon::Code, false) => "{",
        (Icon::Code, true) => "\u{f121}", // code
        (Icon::Endpoints, false) => "≡",
        (Icon::Endpoints, true) => "\u{f0ca}", // list
        (Icon::Spec, false) => "¶",
        (Icon::Spec, true) => "\u{f15c}", // file text
        (Icon::Heatmap, false) => "▤",
        (Icon::Heatmap, true) => "\u{f00a}", // th: a grid
        (Icon::Camera, false) => "◉",
        (Icon::Camera, true) => "\u{f030}", // camera
        (Icon::Server, false) => "≡",
        (Icon::Server, true) => "\u{f233}", // server
        (Icon::Coverage, false) => "",
        (Icon::Coverage, true) => "\u{f132}", // shield
        (Icon::Worktree, false) => "⑂",
        (Icon::Worktree, true) => "\u{f126}", // code fork
        (Icon::PullRequest, false) => "⇅",
        (Icon::PullRequest, true) => "\u{f407}", // git pull request
        (Icon::Jobs, false) => "⧗",
        (Icon::Jobs, true) => "\u{f017}", // clock
        (Icon::Lint, false) => "⚑",
        (Icon::Events, false) => "≣",
        (Icon::Events, true) => "\u{f0f6}", // file-text
        (Icon::Lint, true) => "\u{f024}",   // flag
        (Icon::Runtime, false) => "⚙",
        (Icon::Runtime, true) => "\u{f0e4}", // dashboard
        (Icon::Fold { open: false }, false) => "▸",
        (Icon::Fold { open: false }, true) => "\u{f054}", // chevron right
        (Icon::Fold { open: true }, false) => "▾",
        (Icon::Fold { open: true }, true) => "\u{f078}", // chevron down
    }
}

/// A box's title, after its icon with Nerd Font icons; plain, as it is.
pub fn titled(nerd: bool, icon: Icon, title: &str) -> String {
    if nerd { format!("{} {title}", self::icon(true, icon)) } else { title.to_string() }
}

/// A language's icon (with Nerd Font icons).
pub fn language_icon(language: &str) -> Icon {
    match language {
        apptypes::PYTHON => Icon::Python,
        apptypes::GO => Icon::Go,
        apptypes::RUST => Icon::Rust,
        apptypes::JAVA => Icon::Java,
        _ => Icon::Npm,
    }
}

/// A language's chip without Nerd Font icons: `py`, `go`, `rs`, `js`.
pub fn language_chip(language: &str) -> &'static str {
    match language {
        apptypes::PYTHON => "py",
        apptypes::GO => "go",
        apptypes::RUST => "rs",
        apptypes::JAVA => "jv",
        _ => "js",
    }
}

/// A startup check's icon, by its name; none for a command app's, which is its language's or a terminal.
pub fn check(name: &str) -> Option<Icon> {
    match name {
        "lazyrunner" => Some(Icon::Rust),
        "git" => Some(Icon::Git),
        ".NET SDK" => Some(Icon::Dotnet),
        "dotnet-trace" => Some(Icon::Fire),
        lazyrunner_core::run::sql::PROGRAM => Some(Icon::Terminal),
        lazyrunner_core::run::checks::SQLPACKAGE_CHECK => Some(Icon::Zip),
        "Node.js / npm" => Some(Icon::Npm),
        "Branch" => Some(Icon::Branch),
        "Ports" => Some(Icon::Plug),
        "Database" => Some(Icon::Database),
        "Profile" => Some(Icon::Folder),
        "Vulnerabilities" => Some(Icon::Shield),
        lazyrunner_core::run::checks::SESSION_CHECK => Some(Icon::History),
        lazyrunner_core::run::checks::DOCKER_CHECK | lazyrunner_core::run::checks::PODMAN_CHECK => Some(Icon::Docker),
        lazyrunner_core::run::coverage_needs::CHECK => Some(Icon::Coverage),
        _ if name.ends_with(" packages") => Some(Icon::Package),
        _ => None,
    }
}

/// An app's icon in its title bar: its profile's, else one for its kind - with Nerd Font icons .NET's, a command
/// app's terminal, or its framework's (`framework`) else Node.js's.
pub fn app(nerd: bool, app: &App, framework: Option<Framework>) -> &str {
    let dotnet = app.is_dotnet();
    let compose = app.command().is_some_and(|command| command.compose.is_some());
    if !nerd {
        return app.icon.as_deref().unwrap_or(icon(false, if dotnet { Icon::Dotnet } else { Icon::Npm }));
    }
    let kind = match framework {
        _ if dotnet => icon(true, Icon::Dotnet),
        _ if compose => icon(true, Icon::Docker),
        _ if app.command().is_some() => icon(true, apptypes::language(app).map_or(Icon::Terminal, language_icon)),
        Some(Framework::Angular) => "\u{e753}",
        Some(Framework::React) => "\u{e7ba}",
        Some(Framework::Vue) => "\u{e6a0}",
        None => icon(true, Icon::Npm),
    };
    app.nerd_icon.as_deref().unwrap_or(kind)
}

#[cfg(test)]
mod tests {
    use unicode_width::UnicodeWidthStr;

    use super::*;

    #[test]
    fn a_languages_icon_and_chip() {
        assert_eq!((language_icon(apptypes::PYTHON), language_chip(apptypes::PYTHON)), (Icon::Python, "py"));
        assert_eq!((language_icon(apptypes::GO), language_chip(apptypes::GO)), (Icon::Go, "go"));
        assert_eq!((language_icon(apptypes::RUST), language_chip(apptypes::RUST)), (Icon::Rust, "rs"));
        assert_eq!((language_icon(apptypes::NODE), language_chip(apptypes::NODE)), (Icon::Npm, "js"));
        assert_eq!((language_icon(apptypes::JAVA), language_chip(apptypes::JAVA)), (Icon::Java, "jv"));
    }

    #[test]
    fn every_nerd_icon_takes_one_cell() {
        let all = [
            Icon::Dotnet,
            Icon::Npm,
            Icon::Branch,
            Icon::Database,
            Icon::Tests,
            Icon::Requests,
            Icon::Migrations,
            Icon::Pause,
            Icon::Growing,
            Icon::Ok,
            Icon::Fail,
            Icon::Warn,
            Icon::Clash,
            Icon::Skip,
            Icon::Queued,
            Icon::Cancelled,
            Icon::Reload,
            Icon::Readme,
            Icon::Changelog,
            Icon::History,
            Icon::Releases,
            Icon::License,
            Icon::Bug,
            Icon::Idea,
            Icon::Source,
            Icon::Update,
            Icon::Person,
            Icon::Heart,
            Icon::Health,
            Icon::Alert,
            Icon::Acknowledged,
            Icon::Fire,
            Icon::Rust,
            Icon::Run,
            Icon::Tools,
            Icon::View,
            Icon::Help,
            Icon::Settings,
            Icon::Up,
            Icon::Watching,
            Icon::Stopped,
            Icon::Exited,
            Icon::Warnings,
            Icon::Filter,
            Icon::Search,
            Icon::Slower,
            Icon::Faster,
            Icon::Terminal,
            Icon::Docker,
            Icon::Tasks,
            Icon::Python,
            Icon::Go,
            Icon::Java,
            Icon::Hammer,
            Icon::Bookmark,
            Icon::Lock,
            Icon::Pencil,
            Icon::Shield,
            Icon::Stack,
            Icon::Angular,
            Icon::Keyboard,
            Icon::Package,
            Icon::Clipboard,
            Icon::Copy,
            Icon::Hourglass,
            Icon::Brush,
            Icon::Pin,
            Icon::Timeline,
            Icon::Sun,
            Icon::Moon,
            Icon::Globe,
            Icon::JavaScript,
            Icon::Link,
            Icon::External,
            Icon::LogFile,
            Icon::Git,
            Icon::Plug,
            Icon::Folder,
            Icon::Back,
            Icon::Zip,
            Icon::Diff,
            Icon::Compare,
            Icon::Burst,
            Icon::Fault,
            Icon::Loud,
            Icon::Code,
            Icon::Endpoints,
            Icon::Spec,
            Icon::Heatmap,
            Icon::Camera,
            Icon::Server,
            Icon::Coverage,
            Icon::Worktree,
            Icon::PullRequest,
            Icon::Jobs,
            Icon::Lint,
            Icon::Events,
            Icon::Runtime,
            Icon::Fold { open: false },
            Icon::Fold { open: true },
        ];
        for each in all {
            assert_eq!(icon(true, each).width(), 1, "{each:?}");
            let plain = match each {
                Icon::Database => 2,
                Icon::Coverage => 0,
                _ => 1,
            };
            assert_eq!(icon(false, each).width(), plain, "{each:?}");
        }
        for framework in ["\u{e753}", "\u{e7ba}", "\u{e6a0}"] {
            assert_eq!(framework.width(), 1);
        }
    }
}
