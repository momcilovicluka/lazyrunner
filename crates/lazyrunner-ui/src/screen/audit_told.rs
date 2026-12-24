//! What the audit view says of a scan beyond its packages (#93): why an app couldn't be scanned and what a scan didn't
//! look at (over the table), which apps have no audit at all (under the apps' list), and in a package's details whether
//! the app calls what's vulnerable, that its tool gives no severity, and why there's no fix to install.

use lazyrunner_core::profile::App;
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::audit::{self, AppAudit, Package, Reach, Severity};

use super::overlays::words;
use super::seg::{Seg, seg};
use super::theme::C;

const CALLED: &str = "called";
const NOT_CALLED: &str = "not called";

/// The table's last column: whether the app calls what's vulnerable in it, when the scan says, else whether it
/// references the package itself - nothing when no tool says.
pub(super) fn kind(package: &Package) -> &'static str {
    match package.told.reach {
        Some(Reach::Called) => CALLED,
        Some(_) => NOT_CALLED,
        None if package.told.unplaced => "",
        None if package.direct => "direct",
        None => "transitive",
    }
}

/// The lines over the table: why the last scan couldn't be done, and what it didn't look at.
pub(super) fn notes(scan: Option<&AppAudit>, room: usize) -> Vec<Vec<Seg>> {
    let Some(scan) = scan else { return Vec::new() };
    let error = scan.error.iter().map(|error| (format!("✗ couldn't scan: {error} · r tries again"), C::Red));
    let gaps = scan.gaps.iter().map(|gap| (format!("! {gap}"), C::Yellow));
    error.chain(gaps).flat_map(|(text, color)| lines(&text, room, color)).collect()
}

fn lines(text: &str, room: usize, color: C) -> Vec<Vec<Seg>> {
    let pieces = words(text, room.saturating_sub(4).max(10));
    let indent = |at: usize| if at == 0 { "  " } else { "    " };
    pieces.into_iter().enumerate().map(|(at, piece)| vec![seg(format!("{}{piece}", indent(at)), color)]).collect()
}

/// The command apps the view leaves out, and why - under the apps' list, `room` cells wide.
pub(super) fn left_out(controller: &Controller, room: usize) -> Vec<Vec<Seg>> {
    let names: Vec<&str> = controller.audit_left_out().iter().map(|app| app.name.as_str()).collect();
    if names.is_empty() {
        return Vec::new();
    }
    let text = format!("not here: {} - no \"audit\" in the profile says how", names.join(", "));
    let lines = words(&text, room.saturating_sub(2).max(10)).into_iter();
    std::iter::once(Vec::new()).chain(lines.map(|line| vec![seg(format!(" {line}"), C::DarkGray)])).collect()
}

/// The whole view when none of the apps has an audit.
pub(super) fn nothing(controller: &Controller, view_width: usize) -> Vec<Vec<Seg>> {
    let mut rows = vec![
        vec![seg(format!("  {}", controller.project.name), C::White)],
        vec![seg(" Esc back", C::DarkGray)],
        Vec::new(),
        vec![seg("  No app here can be audited", C::Gray)],
    ];
    rows.extend(left_out(controller, view_width));
    rows
}

/// What scans `app`, before its first scan.
pub(super) fn scanners(app: &App) -> String {
    let Some(audit) = app.command().and_then(|command| command.audit.as_ref()) else {
        return "dotnet list package / npm audit and npm outdated: they ask the package feeds".into();
    };
    let tools = [&audit.vulnerable, &audit.outdated].into_iter().flatten();
    let tools: Vec<String> = tools.map(|tool| tool.run.join(" ")).collect();
    format!("{}: they ask the package registries", tools.join(" / "))
}

/// Where a package is, in its details, when no tool says how the app gets it.
pub(super) fn place(app: &App, package: &Package) -> Option<String> {
    package.told.unplaced.then(|| format!("in {}", app.name))
}

/// What a package's details say of it that only some tools do, `room` cells wide.
pub(super) fn details(package: &Package, room: usize) -> Vec<Vec<Seg>> {
    let mut out: Vec<Vec<Seg>> = Vec::new();
    let mut say = |text: &str, color: C| {
        out.extend(words(text, room).into_iter().map(|line| vec![seg(format!(" {line}"), color)]));
    };
    match package.told.reach {
        Some(Reach::Called) => say("the app's code calls what's vulnerable:", C::Yellow),
        Some(Reach::Imported) => say("not called: the app only imports it", C::Gray),
        Some(Reach::Required) => say("not called: it's only in the module graph", C::Gray),
        None => {}
    }
    for call in &package.told.calls {
        say(&format!("· {call}"), C::White);
    }
    if package.severity == Some(Severity::Unknown) {
        say("how bad it is isn't known: its scan gives no severity - see the advisory", C::DarkGray);
    }
    if let Some(note) = &package.told.note {
        say(note, C::Yellow);
    }
    out
}

/// Why there's nothing to install for a package - with what to change instead, when its app's audit says.
pub(super) fn no_fix(app: &App, package: &Package) -> String {
    if let Some(change) = audit::by_hand(app, package) {
        return format!("no command installs it: {change}");
    }
    match &package.fix {
        Some(fix) if !fix.version.is_empty() => {
            format!("{} fixes it - {}'s audit has no command that installs it", fix.version, app.name)
        }
        _ if package.told.note.is_some() => "nothing to install - see the note above".into(),
        _ => "no fixed version is known yet".into(),
    }
}

/// Whether what the apps' scans say holds for every app: none failed, or left something out.
pub(super) fn complete(controller: &Controller) -> bool {
    controller.audits().values().all(|scan| scan.error.is_none() && scan.gaps.is_empty())
}

#[cfg(test)]
mod tests {
    use lazyrunner_core::run::audit::Told;

    use super::*;

    fn told(told: Told) -> Package {
        Package { name: "x".into(), severity: Some(Severity::Unknown), told, ..Package::default() }
    }

    fn text(rows: Vec<Vec<Seg>>) -> String {
        rows.into_iter().flatten().map(|part| part.text.trim().to_string()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn the_last_column_says_only_what_the_scan_said() {
        let reach = |reach| kind(&told(Told { reach: Some(reach), ..Told::default() }));
        assert_eq!([Reach::Called, Reach::Imported, Reach::Required].map(reach), [CALLED, NOT_CALLED, NOT_CALLED]);
        assert_eq!(kind(&told(Told { unplaced: true, ..Told::default() })), "");
        assert_eq!(kind(&Package::default()), "transitive");
        assert_eq!(kind(&Package { direct: true, ..Package::default() }), "direct");
    }

    #[test]
    fn a_long_reason_wraps_so_how_to_get_the_tool_isnt_cut() {
        let scan = AppAudit {
            error: Some("govulncheck isn't installed - to get it: go install example.com/govulncheck@latest".into()),
            gaps: vec!["outdated packages aren't listed".into()],
            ..AppAudit::default()
        };
        let rows = notes(Some(&scan), 44);
        assert!(rows.len() > 2 && rows.iter().all(|row| super::super::seg::width(row) <= 44));
        let said = text(rows);
        assert!(said.contains("couldn't scan") && said.contains("govulncheck@latest"), "{said}");
        assert!(said.contains("! outdated packages aren't listed"), "{said}");
        assert!(notes(None, 44).is_empty());
    }

    #[test]
    fn the_details_say_what_the_app_calls_and_that_a_severity_isnt_known() {
        let calls = vec!["gjson.Get from main.go:14".to_string()];
        let said = text(details(&told(Told { reach: Some(Reach::Called), calls, ..Told::default() }), 60));
        assert!(said.contains("calls what's vulnerable") && said.contains("gjson.Get from main.go:14"), "{said}");
        assert!(said.contains("gives no severity"), "{said}");
        let outdated = Package { severity: None, ..told(Told::default()) };
        assert_eq!(details(&outdated, 60).len(), 0);
    }
}
