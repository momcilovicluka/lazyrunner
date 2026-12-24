//! The packages a `pom.xml` names, by their `artifactId`: its own dependencies, not the versions it only manages, its
//! plugins' or its tests'.

use std::sync::LazyLock;

use regex::Regex;

use super::pattern;

const TEST: &str = "test";

pub fn names(text: &str) -> Vec<String> {
    static ELSEWHERE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?s)<!--.*?-->|<dependencyManagement>.*?</dependencyManagement>|<build>.*?</build>|<reporting>.*?</reporting>|<exclusions>.*?</exclusions>",
        )
    });
    static DEPENDENCY: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?s)<dependency>(?P<says>.*?)</dependency>"));
    static ARTIFACT: LazyLock<Regex> = LazyLock::new(|| pattern(r"<artifactId>\s*(?P<name>[^<\s]+)\s*</artifactId>"));
    static SCOPE: LazyLock<Regex> = LazyLock::new(|| pattern(r"<scope>\s*(?P<scope>[^<\s]+)\s*</scope>"));
    let own = ELSEWHERE.replace_all(text, "");
    DEPENDENCY
        .captures_iter(&own)
        .map(|found| found.name("says").map_or("", |says| says.as_str()))
        .filter(|says| SCOPE.captures(says).is_none_or(|found| &found["scope"] != TEST))
        .filter_map(|says| ARTIFACT.captures(says).map(|found| found["name"].to_string()))
        .collect()
}
