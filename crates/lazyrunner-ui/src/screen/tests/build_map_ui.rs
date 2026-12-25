//! A Rust or Java app's build over the code map (#95): what had nothing to compile, what it stopped at, and what its
//! tool didn't say, each in words of its own.

use std::path::PathBuf;

use serde_json::json;

use lazyrunner_core::run::build_map::{BuildRun, ProjectRun, Tool};

use super::{Screen, agent, screen, with_code};

/// Orders.Api -> Orders.Core -> Shared.Kernel built by `tool`: when each started and was done.
fn built(tool: Tool, times: [(Option<f64>, Option<f64>); 3]) -> BuildRun {
    let named = [("Orders.Api", vec![1]), ("Orders.Core", vec![2]), ("Shared.Kernel", Vec::new())];
    let projects = named.into_iter().zip(times).map(|((name, references), (started_at, done_at))| ProjectRun {
        name: name.into(),
        path: PathBuf::from(format!("/work/sample/src/{name}/{name}.csproj")),
        references,
        started_at,
        done_at,
        ..ProjectRun::default()
    });
    BuildRun::of("orders", "Orders", tool, projects.collect())
}

fn shown(screen: &mut Screen, run: BuildRun) -> String {
    screen.controller.build_runs.insert("orders".into(), run);
    screen.frame()
}

#[tokio::test]
async fn a_build_says_what_was_up_to_date_and_what_it_didnt_finish() {
    let mut screen = screen("build-map-languages", json!({ "layout": "stacked" }));
    with_code(&mut screen);
    let mut run = built(Tool::Cargo, [(None, None), (Some(1.0), None), (None, Some(1.0))]);
    run.projects[2].is_up_to_date = true;
    screen.controller.build_runs.insert("orders".into(), run.clone());
    screen.press("Alt+b w");
    let frame = screen.frame();
    assert!(frame.contains("✓ up to date") && frame.contains("building") && frame.contains("queued"), "{frame}");
    run.finish(5.0, false);
    let frame = shown(&mut screen, run);
    assert!(frame.contains("Orders build failed after 5.0s (1/3 built)"), "{frame}");
    assert!(frame.contains("■ not finished") && frame.contains("– not built"), "{frame}");
    let answer = agent(&mut screen, "build_map", json!({ "app": "Orders" }), None);
    let states: Vec<&str> =
        answer["result"]["projects"].as_array().unwrap().iter().filter_map(|own| own["state"].as_str()).collect();
    assert_eq!(states, ["skipped", "unfinished", "up_to_date"], "{answer}");
}

#[tokio::test]
async fn modules_built_one_after_another_have_no_critical_path() {
    let mut screen = screen("build-map-modules", json!({ "layout": "stacked" }));
    with_code(&mut screen);
    let mut run = built(Tool::Gradle, [(Some(6.0), Some(7.0)), (Some(2.0), Some(5.0)), (Some(0.5), Some(2.0))]);
    run.finish(8.0, true);
    screen.controller.build_runs.insert("orders".into(), run);
    screen.press("Alt+b");
    let frame = screen.frame();
    assert!(frame.contains("Orders built in 8.0s") && frame.contains("✓ 3.0s"), "{frame}");
    assert!(!frame.contains("critical path"), "{frame}");
}
