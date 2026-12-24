//! Java's and Kotlin's side of the code map: Maven's and Gradle's modules, their packages, and which dependencies and
//! imports are links.

use super::super::shop::Shop;

const LANGUAGE: &str = "java";

fn pom(name: &str, dependencies: &str) -> String {
    format!(
        "<project><!-- <artifactId>old</artifactId> --><parent><groupId>com.shop</groupId><artifactId>shop</artifactId></parent>\n<artifactId>{name}</artifactId><dependencies>{dependencies}</dependencies></project>"
    )
}

fn needs(group: &str, name: &str, more: &str) -> String {
    format!("<dependency><groupId>{group}</groupId><artifactId>{name}</artifactId>{more}</dependency>")
}

/// A Maven build: orders needs rates, and for its tests fakes, which needs orders.
fn orders() -> Shop {
    let own = needs("${project.groupId}", "rates", "")
        + &needs("com.shop", "fakes", "<scope>test</scope>")
        + &needs("org.other", "fakes", "")
        + "<!--"
        + &needs("com.shop", "fakes", "")
        + "-->";
    let files = [
        ("pom.xml", "<project><groupId>com.shop</groupId><artifactId>shop</artifactId></project>".to_string()),
        ("orders/pom.xml", pom("orders", &own)),
        (
            "orders/src/main/java/com/shop/orders/OrdersApplication.java",
            "package com.shop.orders;\n\nimport com.shop.orders.cart.Cart;\nimport java.util.List;\n\nclass OrdersApplication {\n    public static void main(String[] args) {}\n}".into(),
        ),
        (
            "orders/src/main/java/com/shop/orders/cart/Cart.java",
            "/* import com.shop.orders.web.Page; */\npackage com.shop.orders.cart;\n\nimport static com.shop.rates.Rate.of;\nimport com.shop.orders.generated.Line;\n\nclass Cart { String text = \"\"\"\nimport com.shop.orders.web.Page;\n\"\"\"; }".into(),
        ),
        ("orders/src/main/java/com/shop/orders/web/Page.java", "package com.shop.orders.web;\nimport com.shop.orders.cart.*;".into()),
        ("orders/src/test/java/com/shop/orders/cart/CartTest.java", "package com.shop.orders.cart;\nimport com.shop.orders.web.Page;\nimport com.shop.fakes.Clock;".into()),
        ("orders/target/generated-sources/com/shop/X.java", "package com.shop.x;".into()),
        ("rates/pom.xml", pom("rates", "")),
        ("rates/src/main/java/com/shop/rates/Rate.java", "package com.shop.rates;".into()),
        ("fakes/pom.xml", pom("fakes", &needs("com.shop", "orders", ""))),
        ("fakes/src/main/java/com/shop/fakes/Clock.java", "package com.shop.fakes;".into()),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(file, text)| (*file, text.as_str())).collect();
    Shop::new("code-java", &files).app("orders", LANGUAGE, "", "mvn -pl orders spring-boot:run")
}

#[test]
fn mavens_modules_are_linked_by_what_they_need_and_their_packages_by_their_imports() {
    let map = orders().map();
    assert_eq!(map.projects(), ["fakes library 1", "orders app 4", "rates library 1"], "not the one without sources");
    assert_eq!(map.links(), ["fakes > orders", "orders > rates"], "not what the tests need, nor another's fakes");
    assert_eq!(map.inside("orders"), ["com.shop.orders", "com.shop.orders.cart", "com.shop.orders.web"]);
    let expected = [
        "com.shop.orders > com.shop.orders.cart",
        "com.shop.orders.cart > rates*",
        "com.shop.orders.web > com.shop.orders.cart",
    ];
    assert_eq!(map.uses("orders"), expected);
    assert_eq!(map.of("orders"), ["orders", "rates"]);
}

/// A Gradle build in Kotlin: quotes needs money (in a folder of another name) and shared:order-lines.
fn quotes() -> Shop {
    let files = [
        (
            "settings.gradle.kts",
            "rootProject.name = \"shop\"\ninclude(\":quotes\", \"money\")\ninclude(\"shared:order-lines\")\n// include(\"gone\")\nproject(\":money\").projectDir = file(\"libs/money\")\n",
        ),
        ("build.gradle.kts", "project(\":quotes\") {\n}\nconfigure(listOf(project(\":money\"))) { }"),
        ("src/main/kotlin/All.kt", "package com.shop"),
        (
            "quotes/build.gradle.kts",
            "dependencies {\n    implementation(project(\":money\"))\n    api(\n        projects.shared.orderLines\n    )\n    testImplementation(project(\":fakes\"))\n    // implementation(project(\":fakes\"))\n}\n",
        ),
        (
            "quotes/src/main/kotlin/com/shop/quotes/Quotes.kt",
            "package com.shop.quotes\n\nimport com.shop.money.round\nimport com.shop.quotes.mail.Mail as Post\n\nfun main() {}\n",
        ),
        (
            "quotes/src/main/kotlin/com/shop/quotes/mail/Mail.kt",
            "package com.shop.quotes.mail\n\nimport com.shop.lines.Line.Part\n",
        ),
        ("libs/money/src/main/kotlin/com/shop/money/Rounding.kt", "package com.shop.money"),
        ("shared/order-lines/src/main/java/com/shop/lines/Line.java", "package com.shop.lines;"),
        ("fakes/build.gradle", ""),
        ("fakes/src/main/java/com/shop/fakes/Fake.java", "package com.shop.fakes;"),
    ];
    Shop::new("code-gradle", &files).app("quotes", LANGUAGE, "", "./gradlew :quotes:bootRun")
}

#[test]
fn gradles_modules_are_where_the_settings_have_them_and_needed_by_either_name() {
    let map = quotes().map();
    let expected = ["fakes library 1", "money library 1", "order-lines library 1", "quotes app 2", "shop library 1"];
    assert_eq!(map.projects(), expected);
    assert_eq!(map.links(), ["quotes > money", "quotes > order-lines"]);
    let expected =
        ["com.shop.quotes > com.shop.quotes.mail", "com.shop.quotes > money*", "com.shop.quotes.mail > order-lines*"];
    assert_eq!(map.uses("quotes"), expected);
    assert_eq!(map.of("quotes"), ["money", "order-lines", "quotes"]);
}

#[test]
fn a_package_two_modules_have_is_told_by_its_class_else_left_out() {
    let map = orders()
        .with("stock/pom.xml", &pom("stock", ""))
        .with("stock/src/main/java/com/shop/rates/Shelf.java", "package com.shop.rates;")
        .with("web/pom.xml", &pom("web", ""))
        .with("web/src/main/java/com/shop/web/A.java", "package com.shop.web;\nimport com.shop.rates.Shelf;")
        .with("mail/pom.xml", &pom("mail", ""))
        .with("mail/src/main/java/com/shop/mail/A.java", "package com.shop.mail;\nimport com.shop.rates.Unknown;")
        .map();
    assert_eq!(map.links(), ["fakes > orders", "orders > rates", "web > stock"]);
}

#[test]
fn an_apps_module_is_the_one_its_command_or_its_folder_names() {
    let of = |cwd: &str, run: &str| orders().app("own", LANGUAGE, cwd, run).map().of("own");
    assert_eq!(of("rates", "mvn exec:java"), ["rates"]);
    assert_eq!(of("", "mvn -f rates/pom.xml exec:java"), ["rates"]);
    assert_eq!(of("", "mvn -pl :rates exec:java"), ["rates"]);
    let map = quotes().app("money", LANGUAGE, "", "./gradlew money:run").map();
    assert_eq!(map.of("money"), ["money"]);
    assert_eq!(map.apps(), ["quotes > money"], "the quotes use the other app's code");
}

#[test]
fn a_module_outside_the_repo_or_in_anothers_tests_isnt_one() {
    let map = quotes()
        .with(
            "settings.gradle",
            "include 'quotes', 'out'\nproject(':out').projectDir = new File(settingsDir, '../out')",
        )
        .with("quotes/src/test/resources/sample/pom.xml", &pom("sample", ""))
        .with("quotes/src/test/resources/sample/A.java", "package sample;")
        .beside("out/build.gradle", "")
        .beside("out/src/main/java/Out.java", "package out;")
        .map();
    assert!(map.projects().iter().all(|project| !project.starts_with("out") && !project.starts_with("sample")));
}

#[test]
fn build_files_that_arent_ones_are_no_crash() {
    for text in ["", "<project><dependencies><dependency>", "<artifactId>", "include(\"", "project(\":", "'''"] {
        Shop::new(
            "code-java-odd",
            &[("pom.xml", text), ("settings.gradle", text), ("build.gradle", text), ("src/A.java", text)],
        )
        .app("odd", LANGUAGE, "", "mvn -pl")
        .map();
    }
}
