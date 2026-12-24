//! The packages a `build.gradle` or `build.gradle.kts` names, by their artifact: `implementation("group:artifact:1")`,
//! Groovy's `group: "...", name: "..."`, and `libs.postgresql` as the build's version catalog
//! (`gradle/libs.versions.toml`) has it. A test's are left out.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::{Captures, Regex};

use super::{pattern, read, toml};

const CATALOG: &str = "gradle/libs.versions.toml";

/// The artifacts behind each of a catalog's accessors, `libs.` left out: `postgresql`, `bundles.db`.
pub type Catalog = HashMap<String, Vec<String>>;

/// An alias as a build script writes it: `spring-data_jpa` is `spring.data.jpa`.
fn accessor(alias: &str) -> String {
    alias.to_lowercase().replace(['-', '_'], ".")
}

/// The catalog of the build `folder` is in: the nearest one, up to the repo's root.
pub fn catalog(folder: &Path, root: &Path) -> Catalog {
    let within = folder.ancestors().take_while(|above| above.starts_with(root));
    let text = within.map(|above| above.join(CATALOG)).find_map(|file| read(&file)).unwrap_or_default();
    let toml::Tables { libraries, bundles } = toml::catalog(&text);
    let mut catalog: Catalog =
        libraries.into_iter().map(|(alias, artifact)| (accessor(&alias), vec![artifact])).collect();
    let bundled: Vec<(String, Vec<String>)> = bundles
        .into_iter()
        .map(|(alias, of)| {
            let artifacts = of.iter().filter_map(|alias| catalog.get(&accessor(alias))).flatten().cloned().collect();
            (format!("bundles.{}", accessor(&alias)), artifacts)
        })
        .collect();
    catalog.extend(bundled);
    catalog
}

/// A build script without its comments; what looks like one inside quotes (a glob's `**/*`, an address) stays.
pub fn uncommented(text: &str) -> Cow<'_, str> {
    static QUOTED_OR_COMMENT: LazyLock<Regex> =
        LazyLock::new(|| pattern(r#""[^"\n]*"|'[^'\n]*'|(?s:/\*.*?\*/)|//[^\n]*"#));
    QUOTED_OR_COMMENT.replace_all(
        text,
        |found: &Captures| {
            if found[0].starts_with('/') { String::new() } else { found[0].to_string() }
        },
    )
}

/// The packages a build script names; its catalog is read when it names one by it.
pub fn names(text: &str, catalog: &dyn Fn() -> Catalog) -> Vec<String> {
    static CONFIGURATION: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*(?P<name>[A-Za-z]\w*)\s*[( ]"));
    static NAMED: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r#"["'][\w.-]+:(?P<artifact>[\w.-]+)(?::[^"']*)?["']|\bname\s*[:=]\s*["'](?P<name>[\w.-]+)["']|\blibs\.(?P<alias>\w+(?:\.\w+)*)"#,
        )
    });
    let own = uncommented(text);
    let mut known: Option<Catalog> = None;
    let mut names = Vec::new();
    let mut of_tests = false;
    for line in own.lines() {
        let goes_on = line.trim_start().starts_with(['"', '\'']) || line.trim_start().starts_with("libs.");
        if !goes_on {
            let configuration = CONFIGURATION.captures(line);
            of_tests = configuration.is_some_and(|found| found["name"].to_lowercase().contains("test"));
        }
        if of_tests {
            continue;
        }
        for found in NAMED.captures_iter(line) {
            if let Some(name) = found.name("artifact").or_else(|| found.name("name")) {
                names.push(name.as_str().to_string());
            } else if let Some(alias) = found.name("alias") {
                let alias = accessor(alias.as_str());
                let known = known.get_or_insert_with(catalog);
                names.extend(known.get(alias.trim_end_matches(".get")).into_iter().flatten().cloned());
            }
        }
    }
    names
}
