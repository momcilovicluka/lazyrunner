//! Cargo's, Gradle's and Maven's output read into a build's map: cargo's and Gradle's as they printed it (made short),
//! Maven's as its source writes it.

use super::*;
use crate::run::build_map::ProjectState;

const ROOT: &str = "/work/shop";

/// kernel <- core, data <- api; api has a program.
fn shop(tool: Tool, is_ours: bool) -> (Reader, BuildRun) {
    let project = |name: &str, references: &[usize]| Built {
        name: name.into(),
        file: Path::new(ROOT).join(name).join("Cargo.toml"),
        id: match tool {
            Tool::Gradle => format!(":{name}"),
            Tool::Maven => format!("com.shop:{name}"),
            _ => name.into(),
        },
        references: references.to_vec(),
        has_program: name == "api",
    };
    let all = vec![project("kernel", &[]), project("core", &[0]), project("data", &[0]), project("api", &[1, 2])];
    let reader = Reader::new(tool, is_ours, all);
    let run = reader.run("api", "Api");
    (reader, run)
}

fn states(run: &BuildRun) -> Vec<String> {
    let said = |at: usize| format!("{} {:?}", run.projects[at].name, run.state(at));
    (0..run.projects.len()).map(said).collect()
}

/// Feeds `lines`, a second apart from the first at 1s; which of them are shown.
fn feed(reader: &mut Reader, run: &mut BuildRun, lines: &[String]) -> Vec<String> {
    let mut shown = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if !reader.line(run, line, at as f64 + 1.0) {
            shown.push(line.clone());
        }
    }
    shown
}

fn compiling(name: &str) -> String {
    format!("   Compiling {name} v0.1.0 ({ROOT}/{name})")
}

fn artifact(name: &str, kind: &str, fresh: bool) -> String {
    format!(
        r#"{{"reason":"compiler-artifact","package_id":"path+file://{ROOT}/{name}#0.1.0","manifest_path":"{ROOT}/{name}/Cargo.toml","target":{{"kind":["{kind}"],"name":"{name}"}},"filenames":[],"executable":null,"fresh":{fresh}}}"#
    )
}

const ENDED: &str = r#"{"reason":"build-finished","success":true}"#;

#[test]
fn cargos_crates_start_with_their_line_and_are_done_with_their_last_part() {
    let (mut reader, mut run) = shop(Tool::Cargo, true);
    let warning = "warning: unused variable: `unused`".to_string();
    let lines = [
        compiling("kernel"),
        warning.clone(),
        artifact("kernel", "lib", false),
        compiling("core"),
        compiling("data"),
        artifact("data", "custom-build", false),
    ];
    let shown = feed(&mut reader, &mut run, &lines);
    assert_eq!(shown, [compiling("kernel"), warning, compiling("core"), compiling("data")], "all but the messages");
    assert_eq!(states(&run), ["kernel Done", "core Building", "data Building", "api Queued"], "a script isn't data");
    assert_eq!(run.own_seconds(0), Some(2.0));
    reader.line(&mut run, &artifact("core", "lib", false), 7.0);
    reader.line(&mut run, &artifact("data", "lib", false), 8.0);
    reader.line(&mut run, &compiling("api"), 8.0);
    reader.line(&mut run, &artifact("api", "lib", false), 9.0);
    assert_eq!(run.state(3), ProjectState::Building, "its program is still to come");
    reader.line(&mut run, &artifact("api", "bin", false), 11.0);
    assert!(reader.line(&mut run, ENDED, 11.0));
    assert!(reader.finish(&mut run, 11.0, true));
    assert_eq!((run.done(), run.own_seconds(3)), (4, Some(3.0)));
    let path: Vec<&str> = run.critical_path().iter().map(|&at| run.projects[at].name.as_str()).collect();
    assert_eq!((path, run.critical_seconds()), (vec!["kernel", "data", "api"], Some(10.0)));
}

#[test]
fn a_fresh_crate_is_up_to_date_and_one_cargo_never_names_isnt_in_the_build() {
    let (mut reader, mut run) = shop(Tool::Cargo, true);
    let lines = [artifact("kernel", "lib", true), compiling("core"), artifact("core", "lib", false), ENDED.to_string()];
    feed(&mut reader, &mut run, &lines);
    assert!(reader.finish(&mut run, 4.0, true));
    assert_eq!(states(&run), ["kernel UpToDate", "core Done"]);
    assert_eq!((run.own_seconds(0), run.projects[1].references.as_slice()), (None, &[0][..]));
}

#[test]
fn a_crate_that_fails_is_named_and_what_was_under_way_isnt_finished() {
    let (mut reader, mut run) = shop(Tool::Cargo, true);
    let lines = [
        artifact("kernel", "lib", true),
        compiling("core"),
        compiling("data"),
        "error[E0277]: cannot add `&str` to `i32`".into(),
        "error: could not compile `core` (lib) due to 1 previous error".into(),
        "warning: build failed, waiting for other jobs to finish...".into(),
        r#"{"reason":"build-finished","success":false}"#.into(),
    ];
    let shown = feed(&mut reader, &mut run, &lines);
    assert_eq!(shown, lines[1..6], "the errors as they are");
    assert!(reader.finish(&mut run, 7.0, false));
    assert_eq!(states(&run), ["kernel UpToDate", "core Failed", "data Unfinished", "api Skipped"]);
    let (mut reader, mut run) = shop(Tool::Cargo, true);
    let script = format!("error: failed to run custom build command for `data v0.1.0 ({ROOT}/data)`");
    feed(&mut reader, &mut run, &[compiling("data"), script]);
    assert!(reader.finish(&mut run, 3.0, false) && run.state(2) == ProjectState::Failed);
}

#[test]
fn a_program_that_fails_after_its_library_leaves_its_crate_failed() {
    let (mut reader, mut run) = shop(Tool::Cargo, true);
    let failed = "error: could not compile `api` (bin \"api\") due to 1 previous error".to_string();
    feed(&mut reader, &mut run, &[compiling("api"), artifact("api", "lib", false), failed]);
    assert!(reader.finish(&mut run, 4.0, false));
    assert_eq!((run.state(3), run.done()), (ProjectState::Failed, 0));
    let (mut reader, mut run) = shop(Tool::Cargo, true);
    feed(&mut reader, &mut run, &[compiling("api"), artifact("api", "lib", false)]);
    assert!(reader.finish(&mut run, 4.0, false), "stopped");
    assert_eq!(run.state(3), ProjectState::Unfinished);
}

#[test]
fn a_build_that_says_too_little_has_no_map() {
    let cases: [(&str, &[String]); 4] = [
        ("nothing of its crates", &["    Finished `dev` profile in 0.2s".into()]),
        ("no end", &[artifact("kernel", "lib", false)]),
        ("a cut message of its own", &[artifact("kernel", "lib", false)[..150].to_string(), ENDED.into()]),
        ("only other crates", &[artifact("elsewhere", "lib", false), ENDED.into()]),
    ];
    for (what, lines) in cases {
        let (mut reader, mut run) = shop(Tool::Cargo, true);
        feed(&mut reader, &mut run, lines);
        assert!(!reader.finish(&mut run, 3.0, true), "{what}");
    }
}

#[test]
fn a_long_message_of_a_crate_from_elsewhere_is_skipped_in_all_its_pieces() {
    let (mut reader, mut run) = shop(Tool::Cargo, true);
    let whole = artifact("web-sys", "lib", false).replace("path+file", "registry+https");
    let (first, rest) = whole.split_at(whole.len() - 40);
    let lines = [first.to_string(), rest.to_string(), artifact("kernel", "lib", true), ENDED.to_string()];
    assert!(feed(&mut reader, &mut run, &lines).is_empty());
    assert!(reader.finish(&mut run, 4.0, true));
}

#[test]
fn a_users_own_cargo_messages_with_errors_in_them_stay_shown() {
    let (mut reader, mut run) = shop(Tool::Cargo, false);
    let error = r#"{"reason":"compiler-message","message":{"rendered":"error: expected `;`"}}"#.to_string();
    assert_eq!(feed(&mut reader, &mut run, &[error.clone(), artifact("kernel", "lib", true)]), [error]);
}

fn task(task: &str, took: u32, ago: u32, result: &str) -> String {
    format!(r#"lazyrunner-task {{"task":"{task}","took":{took},"ago":{ago},"result":"{result}"}}"#)
}

#[test]
fn a_gradle_modules_time_is_its_tasks_own_and_it_is_done_once_another_used_it() {
    let (mut reader, mut run) = shop(Tool::Gradle, true);
    reader.line(&mut run, &task(":kernel:compileJava", 2000, 500, "worked"), 5.5);
    assert_eq!(states(&run)[0], "kernel Building", "it may have more to do");
    assert!(!reader.line(&mut run, "Core.java:3: warning: [removal] stop()", 5.6));
    reader.line(&mut run, &task(":core:processResources", 0, 0, "unchanged"), 6.0);
    assert_eq!(states(&run)[..2], ["kernel Building", "core Building"], "core didn't need kernel for that");
    reader.line(&mut run, &task(":core:compileJava", 1000, 0, "worked"), 7.0);
    assert_eq!((run.state(0), run.own_seconds(0)), (ProjectState::Done, Some(2.0)));
    reader.line(&mut run, &task(":data:compileJava", 5, 0, "unchanged"), 7.1);
    for name in ["data", "core", "kernel"] {
        reader.line(&mut run, &task(&format!(":{name}:classes"), 0, 0, "worked"), 9.0);
    }
    reader.line(&mut run, &task(":api:classes", 0, 0, "unchanged"), 9.0);
    assert!(reader.finish(&mut run, 9.5, true));
    assert_eq!(states(&run), ["kernel Done", "core Done", "data UpToDate", "api UpToDate"]);
    assert_eq!((run.projects[0].done_at, run.projects[0].started_at), (Some(5.0), Some(3.0)), "when it compiled");
    assert_eq!(run.own_seconds(1), Some(1.0));
    assert!(run.critical_path().is_empty(), "Gradle may have built them in turn");
}

#[test]
fn a_gradle_module_that_fails_leaves_the_rest_unfinished_or_not_built() {
    let (mut reader, mut run) = shop(Tool::Gradle, true);
    let lines = [
        task(":kernel:compileJava", 900, 0, "worked"),
        task(":data:compileJava", 500, 0, "worked"),
        task(":core:compileJava", 200, 0, "failed"),
    ];
    assert!(feed(&mut reader, &mut run, &lines).is_empty());
    assert!(reader.finish(&mut run, 4.0, false));
    assert_eq!(states(&run), ["kernel Done", "core Failed", "data Unfinished", "api Skipped"]);
    let (mut reader, mut run) = shop(Tool::Gradle, true);
    feed(&mut reader, &mut run, &[lines[0].clone(), "lazyrunner-task {\"task\":".into()]);
    assert!(!reader.finish(&mut run, 4.0, true), "a line of it couldn't be read");
}

/// Maven's lines for a module it starts, as its ExecutionEventLogger writes them.
fn module(id: &str, at: usize) -> [String; 3] {
    [
        format!("[INFO] ----------------------< {id} >----------------------"),
        format!("[INFO] Building Shop 1.0                                [{at}/5]"),
        "[INFO] --------------------------------[ jar ]---------------------------------".into(),
    ]
}

#[test]
fn a_maven_module_is_done_when_the_next_starts_and_the_last_when_the_build_is() {
    let (mut reader, mut run) = shop(Tool::Maven, true);
    let mut lines: Vec<String> = Vec::new();
    for (at, name) in ["shop-parent", "kernel", "core", "data", "api"].iter().enumerate() {
        lines.extend(module(&format!("com.shop:{name}"), at + 1));
    }
    let shown = feed(&mut reader, &mut run, &lines);
    assert!(shown.is_empty(), "quiet, as the preset's build is: {shown:?}");
    assert_eq!(states(&run), ["kernel Done", "core Done", "data Done", "api Building"]);
    assert_eq!((run.projects[0].started_at, run.own_seconds(0)), (Some(4.0), Some(3.0)));
    reader.line(&mut run, "[INFO] Reactor Summary for Shop 1.0:", 20.0);
    assert_eq!(run.state(3), ProjectState::Building, "well or not, it doesn't say yet");
    reader.line(&mut run, "[INFO] BUILD SUCCESS", 20.5);
    assert!(reader.finish(&mut run, 21.0, true));
    assert_eq!((run.done(), run.projects[3].done_at), (4, Some(20.0)));
}

#[test]
fn a_maven_module_that_fails_is_named_and_modules_built_at_once_have_no_map() {
    let (mut reader, mut run) = shop(Tool::Maven, true);
    let failed = "[ERROR] Failed to execute goal org.apache.maven.plugins:maven-compiler-plugin:3.13.0:compile \
                  (default-compile) on project core: Compilation failure"
        .to_string();
    let lines = [&module("com.shop:kernel", 1)[0], &module("com.shop:core", 2)[0], &failed].map(String::clone);
    assert_eq!(feed(&mut reader, &mut run, &lines), [failed]);
    assert!(reader.finish(&mut run, 4.0, false));
    assert_eq!(states(&run), ["kernel Done", "core Failed", "data Skipped", "api Skipped"]);
    let (mut reader, mut run) = shop(Tool::Maven, false);
    let threads = "[INFO] Using the MultiThreadedBuilder implementation with a thread count of 4".to_string();
    let lines = [threads, module("com.shop:kernel", 1)[0].clone(), "[INFO] BUILD SUCCESS".into()];
    assert_eq!(feed(&mut reader, &mut run, &lines).len(), 3, "the user's own command: all is shown");
    assert!(!reader.finish(&mut run, 4.0, true));
}
