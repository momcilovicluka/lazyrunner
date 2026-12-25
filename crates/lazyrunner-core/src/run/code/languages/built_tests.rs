//! What a build compiles (#95), by a made-up shop's own build files.

use super::shop::Shop;
use super::{Building, built};

const CARGO: Building = Building::Cargo { every: false };
const API: &str = "[package]\nname = \"api\"\n[dependencies]\ncore = { path = \"../core\" }\ndata.workspace = true\n\
                   [dev-dependencies]\nfixtures = { path = \"../fixtures\" }\n";
const CORE: &str = "[package]\nname = \"core\"\n[dependencies]\nkernel = { path = \"../../shared/kernel\" }\n";

/// Each project of the build with what it needs, `*` on one with a program: `api* > core data`.
fn said(shop: &Shop, folder: &str, by: &Building) -> Vec<String> {
    let all = built(&shop.root, &shop.root.join(folder), by);
    let mut said: Vec<String> = all
        .iter()
        .map(|project| {
            let needs: Vec<&str> = project.references.iter().map(|&at| all[at].name.as_str()).collect();
            let mark = if project.has_program { "*" } else { "" };
            format!("{}{mark} > {}", project.name, needs.join(" ")).trim_end_matches(" > ").to_string()
        })
        .collect();
    said.sort_unstable();
    said
}

fn crates() -> Shop {
    let root = "[workspace]\nmembers = [\"crates/*\"]\n[workspace.dependencies]\ndata = { path = \"crates/data\" }\n";
    Shop::new(
        "built-crates",
        &[
            ("Cargo.toml", root),
            ("crates/api/Cargo.toml", API),
            ("crates/api/src/main.rs", "fn main() {}\n"),
            ("crates/core/Cargo.toml", CORE),
            ("crates/data/Cargo.toml", "[package]\nname = \"data\"\n"),
            ("crates/fixtures/Cargo.toml", "[package]\nname = \"fixtures\"\n"),
            ("shared/kernel/Cargo.toml", "[package]\nname = \"kernel\"\n"),
            ("elsewhere/Cargo.toml", "[package]\nname = \"elsewhere\"\n"),
        ],
    )
}

#[test]
fn a_workspaces_build_is_its_members_and_what_they_name_by_a_path() {
    let all = said(&crates(), "", &CARGO);
    assert_eq!(all, ["api* > core data", "core > kernel", "data", "fixtures", "kernel"], "elsewhere is no member");
}

#[test]
fn a_build_in_a_member_is_that_crate_and_what_it_needs_but_not_for_its_tests() {
    let shop = crates();
    assert_eq!(said(&shop, "crates/api", &CARGO), ["api* > core data", "core > kernel", "data", "kernel"]);
    let own = said(&shop, "crates/api", &Building::Cargo { every: true });
    assert!(own.contains(&"fixtures".to_string()), "a command of the user's may name any: {own:?}");
}

#[test]
fn a_workspaces_default_members_are_what_cargo_builds() {
    let root = "[workspace]\nmembers = [\"crates/*\"]\ndefault-members = [\"crates/core\"]\n";
    let shop = crates().with("Cargo.toml", root);
    assert_eq!(said(&shop, "", &CARGO), ["core > kernel", "kernel"]);
    assert!(said(&Shop::new("built-none", &[("a.txt", "")]), "", &CARGO).is_empty());
}

fn pom(name: &str, more: &str) -> String {
    format!("<project><parent><groupId>com.shop</groupId></parent><artifactId>{name}</artifactId>{more}</project>")
}

#[test]
fn a_maven_build_is_the_modules_its_poms_list_that_have_sources() {
    let core = "<dependencies><dependency><groupId>com.shop</groupId><artifactId>core</artifactId></dependency>\
                </dependencies>";
    let shop = Shop::new(
        "built-maven",
        &[
            ("pom.xml", &pom("shop", "<modules><module>core</module><module>web/api</module></modules>")),
            ("core/pom.xml", &pom("core", "")),
            ("core/src/main/java/Core.java", ""),
            ("web/api/pom.xml", &pom("api", core)),
            ("web/api/src/main/java/Api.java", ""),
            ("old/pom.xml", &pom("old", "")),
            ("old/src/main/java/Old.java", ""),
        ],
    );
    let all = said(&shop, "", &Building::Maven);
    assert_eq!(all, ["api > core", "core"], "the parent compiles nothing, and nothing lists old");
    let ids: Vec<String> = built(&shop.root, &shop.root, &Building::Maven).into_iter().map(|own| own.id).collect();
    assert!(ids.contains(&"com.shop:core".to_string()), "{ids:?}");
}

#[test]
fn a_gradle_build_is_the_modules_its_settings_name_by_their_paths() {
    let shop = Shop::new(
        "built-gradle",
        &[
            ("settings.gradle", "rootProject.name = 'shop'\ninclude 'core', 'web:api', 'docs'\n"),
            ("build.gradle", ""),
            ("core/build.gradle", "plugins { id 'java-library' }\n"),
            ("core/src/main/java/Core.java", ""),
            ("web/api/build.gradle.kts", "dependencies { implementation(project(\":core\")) }\n"),
            ("web/api/src/main/java/Api.java", ""),
            ("docs/build.gradle", ""),
        ],
    );
    assert_eq!(said(&shop, "", &Building::Gradle), ["api > core", "core"]);
    let web = built(&shop.root, &shop.root.join("web/api"), &Building::Gradle);
    let ids: Vec<&str> = web.iter().map(|own| own.id.as_str()).collect();
    assert_eq!(ids, [":web:api", ":core"], "run in a module: it and what it needs");
}
