//! Rust's side of the code map: its crates and modules, which dependencies and `use`s are links.

use super::super::shop::Shop;

const RUST: &str = "rust";

fn mail() -> Shop {
    let files = [
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/old\"]\n\n[workspace.dependencies]\nshop-core = { path = \"crates/core\" }\n",
        ),
        (
            "crates/mail/Cargo.toml",
            "[package]\nname = \"mail\"\n\n[dependencies]\nshop-core.workspace = true\nserde = \"1\"\nmoney = { path = \"../../libs/money\", package = \"shop-money\" }\n\n[dev-dependencies]\nfakes = { path = \"../fakes\" }\n",
        ),
        (
            "crates/mail/src/main.rs",
            "mod queue;\nmod send;\n// use shop_core::a_comment;\nuse send::Sender;\nuse shop_core::cart::Cart;\nfn main() {}",
        ),
        (
            "crates/mail/src/queue.rs",
            "use crate::send::{smtp::Smtp, Sender};\n#[cfg(test)]\nmod tests { use super::*; use fakes::Clock; }",
        ),
        ("crates/mail/src/send/mod.rs", "mod smtp;\nuse money::Price;\nuse self::smtp::Smtp;"),
        (
            "crates/mail/src/send/smtp.rs",
            "use super::Sender;\nuse serde::Serialize;\nconst HELP: &str = \"\nuse crate::queue;\n\";",
        ),
        ("crates/mail/tests/sends.rs", "use fakes::Clock;\nuse mail::queue;"),
        ("crates/mail/target/debug/build/out.rs", "use shop_core::x;"),
        ("crates/core/Cargo.toml", "[package]\nname = \"shop-core\"\n"),
        ("crates/core/src/lib.rs", "pub mod cart;\npub struct Config;"),
        ("crates/core/src/cart.rs", "use crate::Config;\nuse cart_elsewhere::X;"),
        ("crates/fakes/Cargo.toml", "[package]\nname = \"fakes\"\n[dependencies]\nmail = { path = \"../mail\" }"),
        ("crates/fakes/src/lib.rs", "use mail::queue::Queue;"),
        ("crates/old/Cargo.toml", "[package]\nname = \"old\""),
        ("crates/old/src/lib.rs", ""),
        ("libs/money/Cargo.toml", "[package]\nname = \"shop-money\"\nedition = \"2024\""),
        ("libs/money/src/lib.rs", ""),
    ];
    Shop::new("code-rust", &files).app("mail", RUST, "", "cargo run -p mail")
}

#[test]
fn the_workspaces_crates_are_linked_by_their_paths_and_their_modules_by_what_they_use() {
    let map = mail().map();
    let expected = ["fakes library 1", "mail app 5", "shop-core library 2", "shop-money library 1"];
    assert_eq!(map.projects(), expected, "not one it leaves out, and one only named by a path");
    assert_eq!(map.links(), ["fakes > mail", "mail > shop-core", "mail > shop-money"], "not what its tests need");
    assert_eq!(map.inside("mail"), ["main", "queue", "send", "tests"]);
    let expected =
        ["main > send", "main > shop-core*", "queue > send", "send > shop-money*", "tests > fakes*", "tests > queue"];
    assert_eq!(map.uses("mail"), expected);
    assert_eq!(map.uses("shop-core"), ["cart > lib"]);
    assert_eq!(map.of("mail"), ["mail", "shop-core", "shop-money"]);
}

#[test]
fn a_modules_folder_is_one_part_with_those_that_have_others_apart() {
    let map = mail()
        .with("crates/core/src/cart/rate.rs", "use super::super::Config;")
        .with("crates/core/src/cart/tax.rs", "mod vat;\nuse vat::Vat;")
        .with("crates/core/src/cart/tax/vat.rs", "use crate::cart::rate::Rate;")
        .map();
    assert_eq!(map.inside("shop-core"), ["cart", "cart::tax", "lib"]);
    assert_eq!(map.uses("shop-core"), ["cart > lib", "cart::tax > cart"]);
}

#[test]
fn a_module_elsewhere_is_where_its_declared_and_a_tests_module_is_no_use() {
    let map = mail()
        .with(
            "crates/core/src/cart.rs",
            "#[cfg(test)]\n#[path = \"cart_tests.rs\"]\nmod tests;\n#[path = \"far/rate.rs\"]\nmod rate;",
        )
        .with("crates/core/src/cart_tests.rs", "use super::*;\nuse crate::stock::Shelf;")
        .with("crates/core/src/far/rate.rs", "use super::Cart;")
        .with("crates/core/src/stock.rs", "")
        .map();
    assert_eq!(map.inside("shop-core"), ["cart", "lib", "stock"]);
    assert_eq!(map.uses("shop-core"), [""; 0]);
}

#[test]
fn a_crates_other_programs_tests_and_build_are_beside_its_modules() {
    let map = mail()
        .with("crates/mail/src/lib.rs", "pub mod queue;")
        .with("crates/mail/src/bin/drain.rs", "use mail::queue::Queue;\nuse crate::nothing;")
        .with("crates/mail/build.rs", "use shop_core::Config;")
        .app("drain", RUST, "crates", "cargo run --bin drain")
        .map();
    assert_eq!(map.inside("mail"), ["bin", "build", "lib", "main", "queue", "send", "tests"]);
    let uses = map.uses("mail");
    assert!(uses.contains(&"bin > queue".into()) && uses.contains(&"build > shop-core*".into()), "{uses:?}");
    assert_eq!(map.of("drain"), map.of("mail"), "one crate's two programs");
    assert_eq!(map.apps(), [""; 0]);
}

#[test]
fn a_crate_alone_is_its_own_and_one_outside_the_repo_isnt_read() {
    let files = [
        (
            "api/Cargo.toml",
            "[package]\nname = \"api\"\n[dependencies.out]\npath = \"../../out\"\n[target.'cfg(unix)'.dependencies]\nnear = { path = \"../near\" }\n[target.'cfg(unix)'.dev-dependencies]\nfar = { path = \"../far\" }",
        ),
        ("api/src/main.rs", "use out::x;\nuse near::y;"),
        ("near/Cargo.toml", "[package]\nname = \"near\"\n[lib]\nname = \"near\"\npath = \"near.rs\""),
        ("near/near.rs", ""),
        ("near/tests/a.rs", "use far::z;"),
        ("far/Cargo.toml", "[package]\nname = \"far\""),
        ("far/src/lib.rs", ""),
        ("other/Cargo.toml", "[package]\nname = \"other\""),
        ("other/src/lib.rs", ""),
    ];
    let map = Shop::new("code-rust-alone", &files)
        .beside("out/Cargo.toml", "[package]\nname = \"out\"")
        .beside("out/src/lib.rs", "")
        .app("api", RUST, "api", "cargo run")
        .map();
    assert_eq!(map.projects(), ["api app 1", "far library 1", "near library 2"], "not one no crate names");
    assert_eq!(map.links(), ["api > near"]);
}

#[test]
fn a_manifest_that_isnt_one_is_no_crash() {
    for text in [
        "",
        "[",
        "[package]\nname",
        "[package]\nname = \"api\"\n[dependencies]\nx = {",
        "[workspace]\nmembers = [\"***[\"]",
    ] {
        Shop::new("code-rust-odd", &[("api/Cargo.toml", text), ("api/src/main.rs", "use x;")])
            .app("api", RUST, "api", "cargo run --manifest-path")
            .map();
    }
}
