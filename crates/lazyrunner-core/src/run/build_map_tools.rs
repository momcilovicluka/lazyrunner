//! What has a Rust or Java app's build say enough for its map (#95): what lazyrunner adds to the build its own preset
//! has - none of it changes what is built, or what its column shows. A build of the user's own runs as it's written,
//! and has a map only when it says enough by itself. Go says nothing of its packages, so it has none.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::build_map::Tool;
use super::code::{Building, Built, built};
use crate::profile::preset;

/// Cargo's messages for programs beside its own words: with this one, its errors and warnings stay as they are.
const CARGO_MESSAGES: &str = "--message-format";
const CARGO_FORMAT: &str = "json-render-diagnostics";
const JSON: &str = "json";
/// Maven's loggers that say which module starts, and that several are built at a time; `-q` silences them.
const MAVEN_LOGGERS: [&str; 2] =
    ["org.apache.maven.cli.event.ExecutionEventLogger", "org.apache.maven.lifecycle.internal.LifecycleStarter"];
const GRADLE_SCRIPT_OPTION: &str = "--init-script";
const GRADLE_SCRIPT: (&str, &str) = ("build-map.gradle", include_str!("build_map.gradle"));
const GRADLE_TASKS: (&str, &str) = ("build-map-tasks.gradle", include_str!("build_map_tasks.gradle"));

/// How a build is followed.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub tool: Tool,
    /// It's lazyrunner's preset's: what was added to it isn't shown.
    pub is_ours: bool,
    /// The arguments to add.
    pub adds: Vec<OsString>,
}

/// The tool a command starts, by its program's name: `./gradlew`, `mvn.cmd`.
fn tool(program: &str) -> Option<Tool> {
    let name = Path::new(program).file_stem()?.to_string_lossy().to_lowercase();
    match name.as_str() {
        "cargo" => Some(Tool::Cargo),
        "mvn" | "mvnw" => Some(Tool::Maven),
        "gradle" | "gradlew" => Some(Tool::Gradle),
        _ => None,
    }
}

/// Whether a cargo command of the user's has its messages for programs.
fn says_json(words: &[String]) -> bool {
    words.iter().enumerate().any(|(at, word)| {
        let format = match word.strip_prefix(CARGO_MESSAGES) {
            Some("") => words.get(at + 1).map(String::as_str),
            Some(rest) => rest.strip_prefix('='),
            None => None,
        };
        format.is_some_and(|format| format.starts_with(JSON))
    })
}

/// Lazyrunner's scripts for Gradle, in `state` (always the same place, so Gradle knows them again): the one to add.
fn gradle_script(state: &Path) -> Option<PathBuf> {
    for (name, text) in [GRADLE_TASKS, GRADLE_SCRIPT] {
        let file = state.join(name);
        if std::fs::read_to_string(&file).is_ok_and(|own| own == text) {
            continue;
        }
        crate::config::write_text(&file, text).ok()?;
    }
    Some(state.join(GRADLE_SCRIPT.0))
}

/// How the build `words` of an app of `preset` is followed; none when it can't be.
pub fn plan(words: &[String], preset: Option<&str>, state: &Path) -> Option<Plan> {
    let tool = tool(words.first()?)?;
    let is_ours = preset.is_some_and(|id| preset::builds_with(id, words));
    let adds: Vec<OsString> = match (tool, is_ours) {
        (Tool::Cargo, true) => vec![format!("{CARGO_MESSAGES}={CARGO_FORMAT}").into()],
        (Tool::Cargo, false) if says_json(words) => Vec::new(),
        (Tool::Maven, true) => {
            MAVEN_LOGGERS.iter().map(|name| format!("-Dorg.slf4j.simpleLogger.log.{name}=info").into()).collect()
        }
        (Tool::Maven, false) => Vec::new(),
        (Tool::Gradle, true) => vec![GRADLE_SCRIPT_OPTION.into(), gradle_script(state)?.into()],
        _ => return None,
    };
    Some(Plan { tool, is_ours, adds })
}

/// The projects a followed build in `folder` compiles, as the repo's own files say.
pub fn projects(plan: &Plan, root: &Path, folder: &Path) -> Vec<Built> {
    let by = match plan.tool {
        Tool::Dotnet => return Vec::new(),
        Tool::Cargo => Building::Cargo { every: !plan.is_ours },
        Tool::Maven => Building::Maven,
        Tool::Gradle => Building::Gradle,
    };
    built(root, folder, &by)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    fn plan_of(preset: &str, build: &str, state: &Path) -> Option<Plan> {
        let words: Vec<String> = build.split_whitespace().map(str::to_string).collect();
        plan(&words, Some(preset), state)
    }

    fn adds(plan: &Plan) -> Vec<String> {
        plan.adds.iter().map(|word| word.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn a_presets_cargo_build_gets_cargos_messages_and_the_users_own_stays_as_it_is() {
        let temp = TempDir::new("map-plan-cargo");
        let ours = plan_of("rust", "cargo build", temp.path()).expect("a plan");
        assert!(ours.is_ours && adds(&ours) == ["--message-format=json-render-diagnostics"], "{ours:?}");
        for own in ["cargo build --release", "cargo build --message-format short", "just build", "go build ./..."] {
            assert_eq!(plan_of("rust", own, temp.path()), None, "{own}");
        }
        for own in ["cargo build -p api --message-format=json", "cargo b --message-format json-render-diagnostics"] {
            let told = Plan { tool: Tool::Cargo, is_ours: false, adds: Vec::new() };
            assert_eq!(plan_of("rust", own, temp.path()), Some(told), "{own}: it says enough already");
        }
        assert_eq!(plan_of("go", "go build ./...", temp.path()), None);
    }

    #[test]
    fn a_presets_maven_build_says_its_modules_and_stays_quiet_otherwise() {
        let temp = TempDir::new("map-plan-maven");
        for build in ["./mvnw -q compile", "mvn -q compile"] {
            let plan = plan_of("java", build, temp.path()).expect("a plan");
            assert!(plan.is_ours && plan.adds.len() == MAVEN_LOGGERS.len(), "{plan:?}");
            assert!(adds(&plan).iter().all(|word| word.starts_with("-D") && word.ends_with("=info")));
        }
        let own = plan_of("java", "mvn package", temp.path()).expect("it names its modules by itself");
        assert!(!own.is_ours && own.adds.is_empty());
    }

    #[test]
    fn a_presets_gradle_build_gets_lazyrunners_script_from_the_state_folder() {
        let temp = TempDir::new("map-plan-gradle");
        let state = temp.join("state");
        let plan = plan_of("java", "./gradlew -q classes", &state).expect("a plan");
        let script = state.join("build-map.gradle");
        assert_eq!(adds(&plan), ["--init-script".to_string(), script.display().to_string()]);
        assert!(script.is_file() && state.join("build-map-tasks.gradle").is_file());
        assert!(GRADLE_SCRIPT.1.contains(GRADLE_TASKS.0), "the one names the other");
        assert_eq!(plan_of("java", "./gradlew assemble", &state), None, "the user's own");
    }
}
