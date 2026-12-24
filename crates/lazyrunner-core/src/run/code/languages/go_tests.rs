//! Go's side of the code map: its modules and packages, and which imports are links.

use super::super::shop::Shop;
use super::*;

const GO: &str = "go";

fn stock() -> Shop {
    let files = [
        ("go.work", "go 1.22\n\nuse (\n\t./stock\n\t./money\n)\n"),
        ("stock/go.mod", "// the stock\nmodule shop.example/stock\n\ngo 1.22\n\nrequire shop.example/money v0.1.0\n"),
        (
            "stock/cmd/stock/main.go",
            "// Package main.\npackage main\n\nimport (\n\t\"fmt\"\n\n\tshelf \"shop.example/stock/internal/shelf\" // the shelves\n\t/* \"shop.example/stock/internal/gone\" */\n)\n",
        ),
        (
            "stock/internal/shelf/shelf.go",
            "package shelf\n\nimport \"shop.example/money/round\"\nimport . \"shop.example/stock\"\n\nvar text = `\nimport \"shop.example/stock/cmd/stock\"\n`\n",
        ),
        ("stock/internal/shelf/shelf_test.go", "package shelf_test\n\nimport \"shop.example/stock/internal/web\"\n"),
        ("stock/internal/web/web.go", "package web\n\nimport \"shop.example/stock/internal/shelf\"\n"),
        ("stock/internal/shelf/testdata/x/x.go", "package x"),
        (
            "stock/stock.go",
            "package stock\n\nimport \"shop.example/stocking\"\nimport \"shop.example/stock/nothing\"\n",
        ),
        ("stock/vendor/shop.example/other/other.go", "package other"),
        ("money/go.mod", "module shop.example/money"),
        ("money/round/round.go", "package round"),
    ];
    Shop::new("code-go", &files).app("stock", GO, "stock", "go run ./cmd/stock")
}

#[test]
fn modules_are_linked_by_their_imports_and_their_packages_inside_them() {
    let map = stock().map();
    assert_eq!(map.projects(), ["money library 1", "stock app 5"]);
    assert_eq!(map.links(), ["stock > money"]);
    assert_eq!(map.inside("stock"), ["(root)", "cmd/stock", "internal/shelf", "internal/web"]);
    let expected = [
        "cmd/stock > internal/shelf",
        "internal/shelf > (root)",
        "internal/shelf > money*",
        "internal/web > internal/shelf",
    ];
    assert_eq!(map.uses("stock"), expected, "not what a test, a comment or a text says");
    assert_eq!(map.of("stock"), ["money", "stock"]);
}

#[test]
fn two_programs_of_one_module_are_two_apps_that_share_it() {
    let map = stock()
        .app("shelves", GO, "", "go run ./stock/cmd/shelves")
        .with("stock/cmd/shelves/main.go", "package main")
        .map();
    assert_eq!((map.of("stock"), map.of("shelves")), (vec!["money".to_string(), "stock".into()], map.of("stock")));
    assert_eq!(map.apps(), [""; 0], "they don't use each other");
    assert_eq!(map.0.shared_projects("stock", "shelves"), 2);
}

#[test]
fn a_modules_name_is_its_paths_end_and_two_of_one_name_go_by_their_folders() {
    assert_eq!((short("shop.example/stock/v2"), short("stock"), short("v2")), ("stock", "stock", "v2"));
    assert_eq!(module_path("module (\n)"), Some("(".into()), "no crash on what isn't one");
    assert_eq!(module_path("go 1.22"), None);
    let map = stock()
        .with("old/stock/go.mod", "module shop.example/old/stock")
        .with("old/stock/x.go", "package stock\nimport \"shop.example/stock/internal/web\"")
        .map();
    assert_eq!(map.projects(), ["money library 1", "old/stock library 1", "stock app 5"]);
    assert_eq!(map.links(), ["old/stock > stock", "stock > money"]);
}

#[test]
fn a_module_path_two_folders_have_is_only_their_own() {
    let map = stock()
        .with("copy/go.mod", "module shop.example/money")
        .with("copy/a/a.go", "package a\nimport \"shop.example/money/b\"")
        .with("copy/b/b.go", "package b")
        .map();
    assert_eq!(map.links(), [""; 0], "which money the stock uses can't be told");
    assert_eq!(map.uses("copy"), ["a > b"]);
}

#[test]
fn a_workspaces_module_outside_the_repo_isnt_read() {
    let map = stock()
        .with("go.work", "go 1.22\nuse ../outside\n")
        .with("stock/more.go", "package stock\nimport \"shop.example/outside\"")
        .beside("outside/go.mod", "module shop.example/outside")
        .beside("outside/x.go", "package outside")
        .map();
    assert_eq!(map.projects(), ["money library 1", "stock app 6"]);
}
