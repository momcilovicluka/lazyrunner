use super::*;
use crate::testing::TempDir;

/// A made-up `seq` in `folder`: no Seq is installed for these tests and no service is touched. Its service is as
/// `state` says; started or stopped it says so there, unless `denied` does what Windows does to who may not. What it
/// was asked is in `ran`.
pub(crate) fn fake(folder: &Path, state: &str, listens: &str) -> Ways {
    crate::testing::write(folder.join("state"), state);
    crate::testing::write(folder.join("listens"), listens);
    let program = folder.join(if cfg!(windows) { "seq.cmd" } else { "seq" });
    let script = if cfg!(windows) {
        concat!(
            "@echo off\r\necho %*>>\"%~dp0ran\"\r\n",
            "if \"%~1\"==\"version\" (echo 2026.1& exit /b 0)\r\n",
            "if \"%~1\"==\"config\" (type \"%~dp0listens\"& exit /b 0)\r\n",
            "if \"%~2\"==\"status\" (type \"%~dp0state\"& exit /b 1)\r\n",
            "if exist \"%~dp0denied\" (echo Cannot open Seq service on computer '.'.& echo Access is denied.& exit /b 1)\r\n",
            "if \"%~2\"==\"start\" (echo is installed and running>\"%~dp0state\")\r\n",
            "if \"%~2\"==\"stop\" (echo is installed and stopped>\"%~dp0state\")\r\n",
            "exit /b 0\r\n"
        )
    } else {
        concat!(
            "#!/bin/sh\nhere=$(dirname \"$0\")\necho \"$@\" >> \"$here/ran\"\n",
            "case \"$1 $2\" in\n",
            "version*) echo 2026.1; exit 0;;\n",
            "config*) cat \"$here/listens\"; exit 0;;\n",
            "'service status') cat \"$here/state\"; exit 1;;\nesac\n",
            "[ -e \"$here/denied\" ] && { echo \"Cannot open Seq service on computer '.'.\"; echo 'Access is denied.'; exit 1; }\n",
            "case \"$2\" in\nstart) echo 'is installed and running' > \"$here/state\";;\n",
            "stop) echo 'is installed and stopped' > \"$here/state\";;\nesac\nexit 0\n"
        )
    };
    crate::testing::write(&program, script);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    Ways { find: Arc::new(move || Ok(program.clone())), holder: Arc::new(|_| None) }
}

pub(crate) const STOPPED: &str = "The Seq service is installed and stopped.";
pub(crate) const RUNNING: &str = "The Seq service is installed and running.";
pub(crate) const LISTENS: &str = "http://localhost:5342";

pub(crate) fn ran(folder: &Path) -> String {
    std::fs::read_to_string(folder.join("ran")).unwrap_or_default().replace("\r\n", "\n")
}

fn held_by(ways: Ways, name: &'static str) -> Ways {
    Ways { holder: Arc::new(move |_| Some(Owner { pid: 77, name: name.into() })), ..ways }
}

#[test]
fn the_services_state_is_read_from_its_words() {
    for (said, service) in [
        ("The Seq service is not installed.", Service::Missing),
        ("The Seq service is installed and running.", Service::Running),
        ("The Seq service is installed and startpending.", Service::Starting),
        ("The Seq service is installed and stoppending.", Service::Stopping),
        ("The Seq service is installed and stopped.", Service::Stopped),
        ("The Seq service is not running", Service::Stopped),
        ("", Service::Unknown),
    ] {
        assert_eq!(parse_status(said), service, "{said}");
    }
}

#[test]
fn its_page_is_the_first_plain_address_localhost_reaches() {
    for (addresses, port) in [
        ("http://localhost:5341", Some(5341)),
        ("https://localhost,http://localhost:5342/", Some(5342)),
        ("http://my-seq/prd,http://*:8080", Some(8080)),
        ("http://localhost", Some(80)),
        ("http://[::1]:5000", Some(5000)),
        ("https://localhost:443", None),
        ("http://logs.example.com:5341", None),
        ("http://localhost:5341/prd", None),
    ] {
        assert_eq!(local_port(addresses), port, "{addresses}");
    }
}

#[test]
fn a_stopped_service_is_started_and_is_lazyrunners_to_stop() {
    let temp = TempDir::new("installed-start");
    let ways = fake(temp.path(), STOPPED, LISTENS);
    assert_eq!(start(&ways, None, || true), Ok(Running { port: 5342, ours: true }));
    assert!(ran(temp.path()).ends_with("service status\nservice start\n"), "{}", ran(temp.path()));
    assert!(stop(&ways).unwrap().wait().unwrap().success());
    assert_eq!(service(&(ways.find)().unwrap()), Ok(Service::Stopped));
    assert!(!ran(temp.path()).contains("run"), "never a second Seq on its data");
}

#[test]
fn one_that_runs_already_is_only_used() {
    let temp = TempDir::new("installed-running");
    let ways = fake(temp.path(), RUNNING, LISTENS);
    assert_eq!(start(&ways, None, || true), Ok(Running { port: 5342, ours: false }));
    crate::testing::write(temp.join("state"), "The Seq service is not installed.");
    let by_hand = held_by(ways, "Seq");
    assert_eq!(start(&by_hand, None, || true), Ok(Running { port: 5342, ours: false }), "started in a terminal");
    assert!(!ran(temp.path()).contains("service start"));
}

#[test]
fn what_keeps_it_from_starting_says_what_to_do() {
    let temp = TempDir::new("installed-denied");
    let ways = fake(temp.path(), STOPPED, LISTENS);
    crate::testing::write(temp.join("denied"), "");
    let said = start(&ways, None, || true).unwrap_err();
    assert!(said.starts_with("starting Seq's service needs an administrator - run "), "{said}");
    assert!(said.contains("service start in ") && said.contains("opened as administrator"), "{said}");

    let said = start(&held_by(ways.clone(), "nginx"), None, || true).unwrap_err();
    assert_eq!(said, "Seq can't start: its port 5342 is held by nginx (PID 77)");
    crate::testing::write(temp.join("state"), "The Seq service is not installed.");
    let said = start(&ways, None, || true).unwrap_err();
    assert!(said.contains("not its Windows service") && said.contains("service install"), "{said}");
    crate::testing::write(temp.join("listens"), "https://logs.example.com");
    assert!(start(&ways, None, || true).unwrap_err().contains("https://logs.example.com"));
    let none = Ways { find: Arc::new(|| Err(NOT_INSTALLED.into())), ..ways };
    assert_eq!(start(&none, None, || true), Err(NOT_INSTALLED.to_string()));
}

#[test]
fn one_no_longer_wanted_isnt_started_and_settings_it_wont_say_are_the_usual_ones() {
    let temp = TempDir::new("installed-unwanted");
    let ways = fake(temp.path(), STOPPED, "Access to the path is denied.");
    assert!(start(&ways, None, || false).is_err());
    assert!(!ran(temp.path()).contains("service start"));
    assert_eq!(start(&ways, None, || true).unwrap().port, DEFAULT_PORT);
}

#[cfg(not(windows))]
#[test]
fn elsewhere_it_says_it_isnt_available() {
    assert_eq!(find(), Err(ELSEWHERE.to_string()));
}

#[cfg(windows)]
#[test]
fn a_seq_that_only_counts_isnt_taken_for_it() {
    let temp = TempDir::new("installed-counts");
    let counts = temp.join("seq.cmd");
    crate::testing::write(&counts, "@echo seq: invalid floating point argument: 'version' 1>&2\r\n@exit /b 1\r\n");
    assert!(!is_seq(&counts));
}
