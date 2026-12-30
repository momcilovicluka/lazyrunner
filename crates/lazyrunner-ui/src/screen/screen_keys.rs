//! Every full screen's own keys, in one place: the key reference (`?`) lists the open screen's first (and finds every
//! screen's when filtered), and the panel hides its hints for the focused app where the screen gives those letters
//! a meaning of its own - the screen's own hints stand instead.

use super::requests::Tab;
use super::{Overlay, Ui};

/// What the fold keys do where a screen's list is split into groups (#116).
const FOLD_HEADER: &str = super::fold::HEADER_SAID;
const FOLD_ALL: &str = super::fold::ALL_SAID;

/// A screen's keys: a key (or a few, space-separated) and what it does there.
pub type Keys = &'static [(&'static str, &'static str)];

const MAP: Keys = &[
    ("h j k l", "choose an app"),
    ("Enter", "its column, Seq's page"),
    ("c", "its code"),
    ("Tab", "the code map"),
    ("p", "profile it"),
    ("f", "faults on its calls"),
    ("F", "take every fault away"),
    ("Esc q K", "back"),
];
const CODE: Keys = &[
    ("h j k l", "choose"),
    ("Enter", "inside"),
    ("Backspace", "out"),
    ("/", "search"),
    ("g", "its graph"),
    ("f + - =", "focus, and how far"),
    ("z Z", "zoom out / in"),
    ("r", "implied edges"),
    ("t", "tests"),
    ("a", "all projects"),
    ("c", "cycles"),
    ("b", "the build"),
    ("w", "follow the build"),
    ("B", "the build alone"),
    ("o", "open its folder"),
    ("O", "open in your editor"),
    ("y", "copy its path"),
    ("Tab", "health"),
    ("Esc q K", "back"),
];
const HEALTH: Keys = &[
    ("h j k l", "choose"),
    ("v", "another chart"),
    ("s", "sort"),
    (",", "its targets"),
    ("a", "acknowledge its alerts"),
    ("p", "profile it"),
    ("Enter", "its column, an endpoint's requests"),
    ("O", "open the endpoint in your editor"),
    ("g G", "first / last"),
    ("Tab", "the map"),
    ("Esc q K", "back"),
];
const FLAME: Keys = &[
    ("h j k l", "move"),
    ("Enter", "zoom in"),
    ("Backspace", "out"),
    ("g", "the root"),
    ("/", "find"),
    ("[ ]", "captures"),
    ("c", "compare"),
    ("o O", "its source in your editor"),
    ("y", "copy the top frames"),
    ("p", "profile again"),
    ("+ - =", "its length"),
    ("Esc q", "back"),
    ("K", "close"),
];
const PROBLEMS: Keys = &[
    ("j k", "choose"),
    ("Enter Space", "its line (on an app's header: fold it)"),
    ("z", FOLD_ALL),
    ("n N", "its occurrences"),
    ("s", "sort"),
    ("a", "by app"),
    ("/", "filter"),
    ("v", "errors only"),
    ("m", "mute"),
    ("u", "the muted ones"),
    ("y", "copy"),
    ("O", "open in your editor"),
    ("g G", "first / last"),
    ("Esc q E", "close (Esc: the filter first)"),
];
const EVENTS: Keys = &[
    ("j k", "choose"),
    ("Enter Space", "details (on a property: only its value)"),
    ("] [", "its properties"),
    ("x", "on a property: without its value"),
    ("v", "level"),
    ("a", "one app"),
    ("/", "filter"),
    ("f", "follow its request"),
    ("r", "its request in H"),
    ("y", "copy"),
    ("g G", "first / last"),
    ("Esc q V", "back"),
];
const REQUESTS: Keys = &[
    ("Tab", "requests / endpoints / spec / heatmap"),
    ("j k", "choose"),
    ("Enter Space", "details"),
    ("l h", "an endpoint's requests / back"),
    ("v", "errors only"),
    ("a", "one app"),
    ("s", "sort"),
    ("/", "filter"),
    ("y", "copy as"),
    ("m", "baseline"),
    ("C", "compare it (endpoints: every one) with another worktree"),
    ("b", "a burst of it"),
    ("p", "profile its app"),
    (".", "send it again"),
    ("u", "edit its URL and send"),
    ("] [", "its bars"),
    ("w", "open it"),
    ("o", "its app's log"),
    ("O", "open in your editor"),
    ("c", "clear (asked first)"),
    ("g G", "first / last"),
    ("Esc q H", "back (Esc: the filter first)"),
];
const BURST: Keys = &[
    ("Esc", "stop it / back to the requests"),
    (".", "again"),
    ("b", "another"),
    ("m", "baseline"),
    ("C", "the same in another worktree"),
    ("y", "copy it"),
    ("q h", "back, it goes on"),
    ("H", "close"),
];
const COMPARE_SUITES: Keys = &[
    ("Esc", "stop both / back to the tests"),
    ("j k", "choose"),
    ("Enter", "both results of the test side by side"),
    ("n N", "another test, while both results show"),
    ("y", "copy the comparison / the test"),
    (".", "again"),
    ("C", "with another worktree"),
    ("g G", "first / last"),
    ("q h", "back, it goes on"),
    ("T", "close"),
];
const COMPARE: Keys = &[
    ("j k", "choose"),
    ("n N", "next / previous difference"),
    ("Tab", "the differences / the two bodies"),
    ("y", "copy the comparison"),
    (".", "send it again"),
    ("C", "compare with another worktree"),
    ("g G", "first / last"),
    ("Esc q h", "back to the requests or endpoints"),
    ("H", "close"),
];
const COMPARE_ALL: Keys = &[
    ("Esc", "stop it / back to the requests"),
    ("j k", "choose"),
    ("Enter Space l", "compare it in full"),
    ("v", "those that answer the same too"),
    (".", "every endpoint again"),
    ("C", "compare with another worktree"),
    ("y", "copy the list"),
    ("g G", "first / last"),
    ("q h", "back, it goes on"),
    ("H", "close"),
];
const SPEC: Keys = &[
    ("Tab", "heatmap"),
    ("j k", "choose"),
    ("Enter Space", "fill it in and send (on an app or a tag: fold it)"),
    ("z", FOLD_ALL),
    ("l", "its request"),
    ("/", "filter"),
    ("y", "copy as curl"),
    ("Y", "copy as .http"),
    ("r", "read again"),
    ("Esc q H", "back"),
];
const HEATMAP: Keys = &[
    ("Tab", "requests"),
    ("h j k l", "move over the cells"),
    ("Enter Space", "the cell's requests"),
    ("v", "p95 / error rate / how many"),
    ("s", "sort: busiest / worst p95 / most errors"),
    ("+ -", "zoom: shorter or longer columns"),
    ("Home End", "oldest / newest column"),
    ("a", "one app"),
    ("/", "filter"),
    ("y", "copy as a table"),
    ("o", "its app's log"),
    ("O", "open in your editor"),
    ("c", "clear (asked first)"),
    ("g G", "first / last"),
    ("Esc q H", "back (Esc: the filter first)"),
];
const MIGRATIONS: Keys = &[
    ("j k", "choose"),
    ("l Enter", "its migrations"),
    ("h", "back to the contexts"),
    ("m", "migrate to the picked one"),
    ("r", "check it"),
    ("R", "find and check all"),
    ("u", "apply pending"),
    ("U", "apply pending everywhere"),
    ("+ -", "how many at once"),
    ("/", "filter"),
    ("y", "copy its row"),
    ("Esc q M", "back"),
];
const AUDIT: Keys = &[
    ("j k", "choose"),
    ("l Tab", "its packages"),
    ("h", "back to the apps"),
    ("/", "filter"),
    ("v", "vulnerable only / everything"),
    ("e", "details"),
    ("r", "scan it"),
    ("R", "scan all"),
    ("i", "install the fix"),
    ("Alt+m", "install many"),
    ("y", "copy the fix"),
    ("o Enter", "the advisory"),
    ("+ -", "how many at once"),
    ("Esc q A", "back"),
];
const TESTS: Keys = &[
    ("j k", "choose"),
    ("1-9", "an app"),
    ("r Enter", "run it (Enter on a side or an app: fold it)"),
    ("Space", FOLD_HEADER),
    ("z", FOLD_ALL),
    ("R", "run all"),
    ("Alt+r", "run the affected"),
    ("l", "its tests"),
    ("f F", "failed again"),
    ("Alt+f", "flaky again"),
    ("[ ]", "a run"),
    ("w W", "watch it / all"),
    ("v", "all / failed / flaky / affected"),
    ("/", "filter"),
    ("s", "stop"),
    ("o", "its log"),
    ("O", "its failed test in your editor"),
    ("y", "copy failures"),
    ("C", "compare with another worktree"),
    ("Esc q T", "back"),
];
const PORTS: Keys = &[
    ("j k", "move"),
    ("a", "adopt it, when it runs from this repo"),
    ("!", "stop what holds it"),
    ("Enter", "its column"),
    ("w", "open it"),
    ("r", "read again"),
    ("/", "filter"),
    ("y", "copy the row (a reserved one: what frees it)"),
    ("Esc q P", "close"),
];
const DURATIONS: Keys = &[
    ("j k", "choose"),
    ("Enter", "a build's map"),
    ("Space", "fold its group"),
    ("z", FOLD_ALL),
    ("g G", "first / last"),
    ("/", "filter"),
    ("y", "copy the row"),
    ("Esc q D", "close"),
];
const TIMELINE: Keys = &[
    ("j k", "scroll"),
    ("G", "follow"),
    ("g", "the oldest"),
    ("/", "search"),
    ("f", "level"),
    ("Enter", "the line in its column"),
    ("y", "copy the line"),
    ("Esc q ~", "close (Esc: the search first)"),
];
const DATABASE: Keys = &[
    ("j k", "choose"),
    ("Enter", "switch + restart the APIs"),
    ("h l", "another key"),
    ("s", "snapshot"),
    ("S", "backup save point"),
    ("r", "rewind"),
    ("R", "pin"),
    ("u", "count the changes again"),
    ("c", "copy (a new database)"),
    ("b", "back up"),
    ("e", "export"),
    ("i", "import"),
    ("Del", "drop"),
    ("p", "pull"),
    (".", "pull again"),
    ("x", "cancel the pull"),
    (",", "a source's password"),
    ("Ctrl+L", "link / unlink"),
    ("U", "update from its twin"),
    ("o", "the files' folder"),
    ("Tab", "save points, files, pull, sources"),
    ("n", "new connection string"),
    ("a", "servers vs secrets.json"),
    ("z", "fold every server (on that card)"),
    ("/", "filter"),
    ("y", "copy the row"),
    ("Esc q d", "back"),
];

const SETTINGS: Keys = &[
    ("Tab", "lazyrunner / Project"),
    ("j k", "choose"),
    ("l h", "the fields / the sections"),
    ("Enter Space", "edit, flip, pick, open"),
    ("LeftArrow RightArrow - +", "step a number or a pick"),
    ("a", "add an item"),
    ("Delete", "remove it"),
    ("Alt+j Alt+k", "move it down / up"),
    ("r", "its default"),
    ("u", "undo"),
    ("m", "the team's / only mine"),
    ("/", "search every field"),
    ("c", "the profile's changes as a diff"),
    ("Ctrl+S", "save the profile's changes"),
    ("R", "restart what a change needs"),
    ("p", "reload the profile"),
    ("y", "copy the field"),
    ("g G", "first / last"),
    ("Esc q ,", "back (asks to drop changes)"),
];

/// The settings editor's Keys tab (#88).
const KEYS: Keys = &[
    ("j k", "choose an action"),
    ("Enter Space", "rebind: press the key (Enter again swaps a conflict)"),
    ("a", "add a key"),
    ("Delete", "unbind"),
    ("r", "its default"),
    ("R", "every default"),
    ("u", "undo"),
    ("p", "presets: what one changes, Enter applies"),
    ("/", "filter"),
    ("g G", "first / last"),
    ("Tab", "lazyrunner / Project / Keys"),
    ("Esc q ,", "back"),
];

/// The worktrees (`Alt+w`, #36).
const WORKTREES: Keys = &[
    ("j k", "choose a worktree"),
    ("Enter", "switch lazyrunner to it"),
    ("n", "a new worktree: branch, folder, changes"),
    ("Delete", "remove it (asks first)"),
    ("/", "filter"),
    ("y", "copy its path"),
    ("r", "read them again"),
    ("Tab", "the branches"),
    ("Esc q Alt+w", "back"),
];

/// The worktree list's Branches tab (`Alt+w` `Tab`, #36).
const BRANCHES: Keys = &[
    ("j k", "choose a branch"),
    ("Enter", "switch this worktree to it (asks first)"),
    ("n", "a new worktree for it"),
    ("o", "open its pull request"),
    ("/", "filter"),
    ("y", "copy its name"),
    ("r", "read them again"),
    ("Tab", "the worktrees"),
    ("Esc q Alt+w", "back"),
];

/// The background jobs (`Alt+j`, #120).
const JOBS: Keys = &[
    ("j k", "choose a job"),
    ("Tab", "Recurring / Jobs / Servers"),
    ("Enter", "a failed job's exception"),
    ("t", "trigger a recurring job (asks first)"),
    ("r", "requeue a failed job (asks first)"),
    ("o", "the app's log around its run"),
    ("w", "the app's Hangfire dashboard at it"),
    ("Esc q Alt+j", "back"),
];

const LINT: Keys = &[
    ("j k", "choose a project, a rule or a finding"),
    ("Tab", "Projects / Rules"),
    ("Enter", "its findings, or why it can't lint"),
    ("o", "the finding in the editor, at its line"),
    ("r", "lint the project"),
    ("c", "lint the projects changed since the default branch"),
    ("R", "lint every project"),
    ("f", "fix the project, after a yes"),
    ("s", "suppress its errors, or the rule's, after a yes"),
    ("p", "prune its suppressions, after a yes"),
    ("/", "filter"),
    ("y", "copy its row"),
    ("Esc q I", "back"),
];

/// Every screen's keys, by its title, for a filtered key reference.
pub const ALL: [(&str, Keys); 25] = [
    ("Stack", MAP),
    ("Code map", CODE),
    ("Health", HEALTH),
    ("Flame graph", FLAME),
    ("Problems", PROBLEMS),
    ("Requests", REQUESTS),
    ("Events", EVENTS),
    ("Compare", COMPARE),
    ("Every endpoint", COMPARE_ALL),
    ("Burst", BURST),
    ("Compare tests", COMPARE_SUITES),
    ("Spec", SPEC),
    ("Heatmap", HEATMAP),
    ("Migrations", MIGRATIONS),
    ("Audit", AUDIT),
    ("Tests", TESTS),
    ("Ports", PORTS),
    ("Durations", DURATIONS),
    ("Timeline", TIMELINE),
    ("Database", DATABASE),
    ("Settings", SETTINGS),
    ("Keys", KEYS),
    ("Worktrees", WORKTREES),
    ("Branches", BRANCHES),
    ("Background jobs", JOBS),
];

/// The keys of the screen `overlay` is (the database screen when `picker`), with its title.
pub fn of(overlay: Option<&Overlay>, picker: bool) -> Option<(&'static str, Keys)> {
    if picker {
        return Some(("Database", DATABASE));
    }
    Some(match overlay? {
        Overlay::Stack { .. } => ("Stack", MAP),
        Overlay::Code(_) => ("Code map", CODE),
        Overlay::Health { .. } => ("Health", HEALTH),
        Overlay::Flame(_) => ("Flame graph", FLAME),
        Overlay::Problems(_) => ("Problems", PROBLEMS),
        Overlay::Requests(view) if view.tab == Tab::Spec => ("Spec", SPEC),
        Overlay::Requests(view) if view.tab == Tab::Heatmap => ("Heatmap", HEATMAP),
        Overlay::Requests(_) => ("Requests", REQUESTS),
        Overlay::Events(_) => ("Events", EVENTS),
        Overlay::Compare(_) => ("Compare", COMPARE),
        Overlay::CompareAll(_) => ("Every endpoint", COMPARE_ALL),
        Overlay::Burst(_) => ("Burst", BURST),
        Overlay::CompareSuites(_) => ("Compare tests", COMPARE_SUITES),
        Overlay::Migrations { .. } => ("Migrations", MIGRATIONS),
        Overlay::Audit { .. } => ("Audit", AUDIT),
        Overlay::Tests { .. } => ("Tests", TESTS),
        Overlay::Ports { .. } => ("Ports", PORTS),
        Overlay::Durations { .. } => ("Durations", DURATIONS),
        Overlay::Timeline(_) => ("Timeline", TIMELINE),
        Overlay::AllSettings(view) if view.keys.is_some() => ("Keys", KEYS),
        Overlay::AllSettings(_) => ("Settings", SETTINGS),
        Overlay::Worktrees { tab: super::branches::Tab::Branches, .. } => ("Branches", BRANCHES),
        Overlay::Worktrees { .. } => ("Worktrees", WORKTREES),
        Overlay::Jobs(_) => ("Background jobs", JOBS),
        Overlay::Lint(_) => ("Lint", LINT),
        _ => return None,
    })
}

/// Whether the screen open gives `key` a meaning of its own.
pub fn taken(ui: &Ui, key: &str) -> bool {
    of(ui.overlay.as_ref(), ui.picker.is_some())
        .is_some_and(|(_, keys)| keys.iter().any(|(each, _)| each.split(' ').any(|one| one == key)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_screen_has_its_keys_and_its_way_back() {
        for (title, keys) in ALL {
            assert!(keys.iter().any(|(each, _)| each.starts_with("Esc")), "{title} says how to go back");
            let mut seen: Vec<&str> = Vec::new();
            for one in keys.iter().flat_map(|(each, _)| each.split(' ')) {
                assert!(!seen.contains(&one), "{title} lists {one} once");
                seen.push(one);
            }
        }
    }
}
