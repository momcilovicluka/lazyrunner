//! The sample project's controller, for the agent channel's own tests.

use std::path::PathBuf;

use lazyrunner_core::paths::Paths;
use lazyrunner_core::profile::{ProfileDirs, import};
use lazyrunner_core::run::Controller;
use lazyrunner_core::run::controller::Setup;
use lazyrunner_core::testing::{TempDir, sample_profile, sample_repo};
use serde_json::json;
use tokio::sync::mpsc;

pub fn controller(label: &str) -> (TempDir, Controller) {
    let temp = TempDir::new(label);
    let repo = sample_repo(&temp.join("repo"));
    let paths = Paths {
        config_file: temp.join("config.json"),
        state_dir: temp.join("state"),
        profiles: ProfileDirs {
            user: temp.join("profiles"),
            bundled: temp.join("bundled"),
            only: Some(sample_profile()),
        },
    };
    lazyrunner_core::config::write(&paths.config_file, &json!({ "followAgent": false })).unwrap();
    let project = import(&sample_profile(), &paths.profiles).unwrap();
    let (events, _) = mpsc::unbounded_channel();
    let mut controller = Controller::new(Setup { project, root: repo, paths, events, guard: None }).unwrap();
    controller.root = PathBuf::from("/work/sample");
    controller.branch = "main".into();
    controller.read_runtime = false;
    (temp, controller)
}
