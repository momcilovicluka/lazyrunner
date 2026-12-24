//! The code map with a stack in several languages (#95): each box its language's chip or icon, the header how many
//! projects of each, a project's modules or packages inside it, and the language in an agent's answer.

use std::path::PathBuf;

use lazyrunner_core::run::code::{CodeMap, Kind, Link, Part, STACK, Source, Stack};
use serde_json::json;

use super::{Screen, agent, screen};

fn part(id: &str, name: &str, kind: Kind, stack: Stack, inside: Option<&str>) -> Part {
    Part {
        id: id.into(),
        name: name.into(),
        kind,
        stack,
        path: PathBuf::from(format!("/work/sample/{name}")),
        inside: inside.map(str::to_string),
        app: (kind == Kind::App).then(|| name.to_lowercase()),
        framework: None,
        files: 3,
        packages: 2,
        modules: 0,
        tags: Vec::new(),
    }
}

/// Each language's app with a library it uses, and what's inside the Python one and the Go one.
fn with_languages(screen: &mut Screen) {
    let link = |from, to| Link { from, to, lazy: false, implicit: false };
    let parts = vec![
        part("python:pricing", "pricing", Kind::App, Stack::Python, None),
        part("go:stock", "stock", Kind::App, Stack::Go, None),
        part("rust:mail", "mail", Kind::App, Stack::Rust, None),
        part("java:quotes", "quotes", Kind::App, Stack::Java, None),
        part("java:rates", "rates", Kind::Library, Stack::Java, None),
        part("python:pricing#pricing.cart", "pricing.cart", Kind::SourceModule, Stack::Python, Some("python:pricing")),
        part("python:pricing#pricing.db", "pricing.db", Kind::SourceModule, Stack::Python, Some("python:pricing")),
        part("go:stock#internal/shelf", "internal/shelf", Kind::Package, Stack::Go, Some("go:stock")),
        part("app:pricing", "Pricing", Kind::App, Stack::Python, Some(STACK)),
    ];
    let files = vec![Source { path: PathBuf::from("/work/sample/pricing/cart.py"), part: 5 }];
    let links = vec![link(3, 4), link(5, 6)];
    screen.controller.set_code_map(CodeMap { parts, links, files, ..CodeMap::default() });
}

#[tokio::test]
async fn every_language_has_its_chip_its_count_and_its_parts_inside() {
    let mut screen = screen("code-languages", json!({}));
    with_languages(&mut screen);
    screen.press("K Tab");
    assert!(screen.frame().contains("py Pricing") && screen.frame().contains("app · Python"), "{}", screen.frame());
    screen.press("a");
    let frame = screen.frame();
    assert!(frame.contains("1 Python · 1 Go · 1 Rust · 2 Java projects"), "{frame}");
    for named in ["py pricing", "go stock", "rs mail", "jv quotes", "jv rates"] {
        assert!(frame.contains(named), "{named}: {frame}");
    }
    screen.press("/ c a r t . p y Enter");
    let frame = screen.frame();
    assert!(frame.contains("pricing.cart   module · depends on 1"), "a file goes to its module: {frame}");
    screen.press("Backspace");
    assert!(screen.frame().contains("pricing · 2 modules"), "{}", screen.frame());
    screen.press("Backspace / s h e l f Enter Backspace");
    assert!(screen.frame().contains("stock · 1 packages"), "{}", screen.frame());
}

#[tokio::test]
async fn an_agent_is_told_each_projects_language() {
    let mut screen = screen("code-languages-agent", json!({}));
    with_languages(&mut screen);
    let answer = agent(&mut screen, "dependencies", json!({}), None);
    let projects = answer["result"]["projects"].as_array().cloned().unwrap_or_default();
    let said: Vec<String> =
        projects.iter().map(|project| format!("{} {}", project["name"], project["language"])).collect();
    assert!(said.contains(&"\"mail\" \"Rust\"".to_string()), "{answer}");
}
