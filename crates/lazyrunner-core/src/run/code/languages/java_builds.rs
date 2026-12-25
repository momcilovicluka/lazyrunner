//! What a `pom.xml`, a Gradle build script and a Gradle build's settings say of a build's own modules.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::run::code::pattern;
use crate::run::dependencies::gradle::uncommented;

const TEST: &str = "test";

/// What Maven knows a module by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifact {
    pub group: Option<String>,
    pub name: String,
}

/// Something a module depends on: Maven's artifact, Gradle's `project(":shop:orders")`, or its `projects.shop.orders`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Named {
    Artifact { artifact: Artifact, is_for_tests: bool },
    Path { path: String, is_for_tests: bool },
    Accessor { name: String, is_for_tests: bool },
}

impl Named {
    pub fn is_for_tests(&self) -> bool {
        match self {
            Self::Artifact { is_for_tests, .. }
            | Self::Path { is_for_tests, .. }
            | Self::Accessor { is_for_tests, .. } => *is_for_tests,
        }
    }
}

/// A `pom.xml` without its comments, and the parts of it that name other artifacts than its own and those it depends
/// on.
fn own(text: &str) -> String {
    static ELSEWHERE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?s)<!--.*?-->|<dependencyManagement>.*?</dependencyManagement>|<build>.*?</build>|<reporting>.*?</reporting>|<profiles>.*?</profiles>|<exclusions>.*?</exclusions>",
        )
    });
    ELSEWHERE.replace_all(text, "").into_owned()
}

fn tag(text: &str, name: &str) -> Option<String> {
    let (_, rest) = text.split_once(&format!("<{name}>"))?;
    let (value, _) = rest.split_once('<')?;
    Some(value.trim().to_string()).filter(|value| !value.is_empty())
}

/// The module a `pom.xml` is: its group is its parent's when it has none of its own.
pub fn artifact(text: &str) -> Option<Artifact> {
    static OTHERS: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?s)<parent>.*?</parent>|<dependencies>.*?</dependencies>"));
    static PARENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?s)<parent>(?P<says>.*?)</parent>"));
    let own = own(text);
    let module = OTHERS.replace_all(&own, "");
    let parents = || PARENT.captures(&own).and_then(|found| tag(&found["says"], "groupId"));
    Some(Artifact { group: tag(&module, "groupId").or_else(parents), name: tag(&module, "artifactId")? })
}

/// What a `pom.xml` depends on.
pub fn maven(text: &str) -> Vec<Named> {
    static DEPENDENCY: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?s)<dependency>(?P<says>.*?)</dependency>"));
    let own = own(text);
    let named = |found: regex::Captures| {
        let says = &found["says"];
        let artifact = Artifact { group: tag(says, "groupId"), name: tag(says, "artifactId")? };
        Some(Named::Artifact { artifact, is_for_tests: tag(says, "scope").is_some_and(|scope| scope == TEST) })
    };
    DEPENDENCY.captures_iter(&own).filter_map(named).collect()
}

/// The modules a `pom.xml` lists, as it writes them: folders, or another `pom.xml`.
pub fn maven_modules(text: &str) -> Vec<String> {
    static MODULE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"<(?:module|subproject)>\s*(?P<path>[^<]+?)\s*</(?:module|subproject)>"));
    MODULE.captures_iter(&own(text)).map(|found| found["path"].to_string()).collect()
}

/// The other modules a Gradle build script depends on, by how the line that names them starts: a `testImplementation`
/// is for the tests.
pub fn gradle(text: &str) -> Vec<Named> {
    static CONFIGURATION: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*(?P<name>[A-Za-z]\w*)\s*[( ]"));
    static NAMED: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r#"\bproject\s*\(\s*(?:path\s*[:=]\s*)?["'](?P<path>:[\w.:-]+)["']|\bprojects\.(?P<accessor>\w+(?:\.\w+)*)"#,
        )
    });
    let own = uncommented(text);
    let mut found = Vec::new();
    let mut is_for_tests = false;
    for line in own.lines() {
        let trimmed = line.trim_start();
        if !["project", "\"", "'", ")"].iter().any(|start| trimmed.starts_with(start)) {
            let configuration = CONFIGURATION.captures(line);
            is_for_tests = configuration.is_some_and(|found| found["name"].to_lowercase().contains(TEST));
        }
        for named in NAMED.captures_iter(line) {
            if let Some(path) = named.name("path") {
                // `project(":orders") { … }` and `configure(project(":orders"))` set it up, they don't depend on it.
                let sets_up = trimmed.starts_with("configure")
                    || (trimmed.starts_with("project") && line.trim_end().ends_with('{'));
                found.extend((!sets_up).then(|| Named::Path { path: path.as_str().to_string(), is_for_tests }));
            } else if let Some(name) = named.name("accessor") {
                found.push(Named::Accessor { name: name.as_str().to_lowercase(), is_for_tests });
            }
        }
    }
    found
}

/// A module's path as a script writes it after `projects.`: `shop:order-lines` is `shop.orderLines`, any case.
pub fn accessor(path: &str) -> String {
    path.to_lowercase().replace(['-', '_'], "").replace(':', ".")
}

/// A Gradle build's settings: its name, its modules' paths (`shop:orders`) and where one is when it isn't where its path says.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub name: Option<String>,
    pub modules: Vec<(String, Option<String>)>,
}

pub fn settings(text: &str) -> Settings {
    static NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r#"\brootProject\.name\s*=\s*["'](?P<name>[^"'\n]+)["']"#));
    static INCLUDE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r#"\binclude\b\s*\(?(?P<list>\s*["'][^"'\n]*["'](?:\s*,\s*["'][^"'\n]*["'])*)"#));
    static TEXT: LazyLock<Regex> = LazyLock::new(|| pattern(r#"["'](?P<text>[^"'\n]+)["']"#));
    static PLACE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r#"\bproject\s*\(\s*["'](?P<path>:[^"'\n]+)["']\s*\)\.projectDir\s*=[^"'\n]*["'](?P<place>[^"'\n]+)["']"#,
        )
    });
    let own = uncommented(text);
    let places: HashMap<String, String> = PLACE
        .captures_iter(&own)
        .map(|found| (found["path"].trim_matches(':').to_string(), found["place"].to_string()))
        .collect();
    let includes = INCLUDE.captures_iter(&own).filter_map(|found| found.name("list")).map(|list| list.as_str());
    let paths =
        includes.flat_map(|list| TEXT.captures_iter(list)).map(|found| found["text"].trim_matches(':').to_string());
    let name = NAME.captures(&own).map(|found| found["name"].to_string());
    Settings { name, modules: paths.map(|path| (path.clone(), places.get(&path).cloned())).collect() }
}
