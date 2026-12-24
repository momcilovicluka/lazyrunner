//! The startup checklist's row for the audit view (A): what its last scans found, which apps couldn't be scanned, and
//! the tools a scan would miss. It asks no registry and runs nothing: it scans only when asked.

use super::audit::{AppAudit, Severity, age, audited};
use super::audit_tools::missing_tool;
use super::checks::{Check, Kind, Outcome, Status, check};
use super::controller::Controller;

const NAME: &str = "Vulnerabilities";
const NOT_SCANNED: &str = "not scanned - A, then R scans every app's packages";

pub(super) fn audit_check(controller: &Controller) -> Check {
    let apps: Vec<crate::profile::App> = controller.apps.iter().filter(|app| audited(app)).cloned().collect();
    let last = |app: &crate::profile::App| Some((app.name.clone(), controller.audits().get(&app.key)?.clone()));
    let scans: Vec<(String, AppAudit)> = apps.iter().filter_map(last).collect();
    let root = controller.root.clone();
    check(Kind::Audit, NAME, move || {
        let missing: Vec<(String, String)> =
            apps.iter().filter_map(|app| Some((app.name.clone(), missing_tool(&root, app)?))).collect();
        report(&scans, &missing)
    })
}

/// A warning while an app has a high or critical advisory, or one whose tool gives no severity - unless the app is
/// known not to call it. An app that couldn't be scanned is said, and never counts as one without vulnerabilities.
/// `missing` has the apps whose tool isn't installed, and why each can't be scanned.
fn report(scans: &[(String, AppAudit)], missing: &[(String, String)]) -> Outcome {
    let tools = missing_tools(missing);
    let with_tools = |text: String| std::iter::once(text).chain(tools.clone()).collect::<Vec<_>>().join(" · ");
    let Some(oldest) = scans.iter().map(|(_, scan)| scan.at).min() else {
        return (Status::Skip, with_tools(NOT_SCANNED.into()));
    };
    let bad: Vec<String> = scans.iter().filter_map(|(name, scan)| Some(format!("{name}: {}", worst(scan)?))).collect();
    let known = |name: &str| missing.iter().any(|(app, _)| app == name);
    let failed = scans.iter().filter(|(name, _)| !known(name));
    let failed: Vec<String> =
        failed.filter_map(|(name, scan)| Some(format!("couldn't scan {name}: {}", scan.error.as_ref()?))).collect();
    let any_failed = scans.iter().any(|(_, scan)| scan.error.is_some());
    match (bad.is_empty(), any_failed) {
        (false, _) => {
            let all = bad.into_iter().chain(failed).collect::<Vec<_>>().join(" · ");
            (Status::Warn, with_tools(format!("{all} - A shows them")))
        }
        (true, true) => {
            let all = if failed.is_empty() { "not every app could be scanned".into() } else { failed.join(" · ") };
            (Status::Skip, with_tools(all))
        }
        (true, false) => (Status::Ok, with_tools(format!("nothing high or critical (scanned {})", age(oldest)))),
    }
}

/// An app's worst finding, when it's one to warn of.
fn worst(scan: &AppAudit) -> Option<String> {
    let worst = scan.worst().filter(|worst| *worst >= Severity::Unknown)?;
    if worst > Severity::Unknown {
        return Some(format!("{} {}", scan.count(worst), worst.name()));
    }
    let unknown = scan.packages.iter().filter(|package| package.severity == Some(Severity::Unknown));
    let count = unknown.filter(|package| !package.not_called()).count();
    (count > 0).then(|| format!("{count} vulnerable, of unknown severity"))
}

/// The tools that aren't there, each once with the apps that wait for it.
fn missing_tools(missing: &[(String, String)]) -> Vec<String> {
    let mut whys: Vec<&String> = missing.iter().map(|(_, why)| why).collect();
    whys.dedup();
    let apps = |why: &String| {
        let apps = missing.iter().filter(|(_, other)| other == why).map(|(app, _)| app.as_str());
        apps.collect::<Vec<_>>().join(", ")
    };
    whys.into_iter().map(|why| format!("{} can't be scanned: {why}", apps(why))).collect()
}

#[cfg(test)]
mod tests {
    use super::super::audit::{Package, Reach, Told};
    use super::*;

    fn scan(severity: Option<Severity>, reach: Option<Reach>) -> AppAudit {
        let told = Told { reach, ..Told::default() };
        let package = Package { name: "x".into(), severity, told, ..Package::default() };
        AppAudit { at: 1, packages: vec![package], ..AppAudit::default() }
    }

    fn said(scans: &[(&str, AppAudit)], missing: &[(&str, &str)]) -> Outcome {
        let scans: Vec<(String, AppAudit)> =
            scans.iter().map(|(name, scan)| (name.to_string(), scan.clone())).collect();
        let missing: Vec<(String, String)> =
            missing.iter().map(|(app, why)| (app.to_string(), why.to_string())).collect();
        report(&scans, &missing)
    }

    #[test]
    fn a_high_finding_warns_and_so_does_one_of_unknown_severity_unless_the_app_doesnt_call_it() {
        let high = said(&[("Orders", scan(Some(Severity::High), None))], &[]);
        assert_eq!(high, (Status::Warn, "Orders: 1 high - A shows them".into()));
        let unknown = said(&[("Pricing", scan(Some(Severity::Unknown), None))], &[]);
        assert_eq!(unknown, (Status::Warn, "Pricing: 1 vulnerable, of unknown severity - A shows them".into()));
        let called = said(&[("Gateway", scan(Some(Severity::Unknown), Some(Reach::Called)))], &[]);
        assert_eq!(called.0, Status::Warn);
        for quiet in [scan(Some(Severity::Unknown), Some(Reach::Imported)), scan(Some(Severity::Moderate), None)] {
            let (status, text) = said(&[("Gateway", quiet)], &[]);
            assert!(status == Status::Ok && text.starts_with("nothing high or critical (scanned"), "{text}");
        }
    }

    #[test]
    fn an_app_that_couldnt_be_scanned_isnt_one_without_vulnerabilities() {
        let failed = AppAudit { error: Some("cargo audit failed: no network".into()), ..scan(None, None) };
        let (status, text) = said(&[("Tracking", failed), ("Orders", scan(None, None))], &[]);
        assert_eq!((status, text.as_str()), (Status::Skip, "couldn't scan Tracking: cargo audit failed: no network"));
    }

    #[test]
    fn a_missing_tool_says_how_to_get_it_and_which_apps_wait_for_it() {
        let why = "govulncheck isn't installed - to get it: go install it";
        let missing = [("Gateway", why), ("Relay", why)];
        let (status, text) = said(&[], &missing);
        assert_eq!(status, Status::Skip);
        assert_eq!(text, format!("{NOT_SCANNED} · Gateway, Relay can't be scanned: {why}"));
        let failed = AppAudit { error: Some(why.into()), ..AppAudit::default() };
        let (status, text) = said(&[("Gateway", failed)], &missing[..1]);
        assert_eq!(status, Status::Skip);
        assert_eq!(text, format!("not every app could be scanned · Gateway can't be scanned: {why}"), "said once");
    }
}
