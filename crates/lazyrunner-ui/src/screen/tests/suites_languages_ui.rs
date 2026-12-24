//! Python, Go, Rust and Java suites (#91, #108) in the tests view and for an agent.

use lazyrunner_core::profile::{App, ProfileDirs, import};
use lazyrunner_core::run::command_suite::CommandTests;
use lazyrunner_core::run::suites::{Outcome, Runner, Status, Suite, TestResult};
use lazyrunner_core::testing::TempDir;
use serde_json::json;

use super::super::theme::C;
use super::{Screen, agent, screen, with_suites};

const GO: &str = "go:services/cart";

fn failed(name: &str, message: &str, stack: &str) -> TestResult {
    TestResult { name: name.into(), outcome: Outcome::Failed, ms: 12.0, message: message.into(), stack: stack.into() }
}

fn passed(name: &str) -> TestResult {
    TestResult { outcome: Outcome::Passed, ..failed(name, "", "") }
}

/// The suite a command app of the profile named `key` has, its tests the ones its language's preset says.
fn command_suite(root: &std::path::Path, language: &str, key: &str) -> Suite {
    suite_with(root, language, key, &json!({ "detect": {} }))
}

/// The suite of one whose profile says `tests`.
fn suite_with(root: &std::path::Path, language: &str, key: &str, tests: &serde_json::Value) -> Suite {
    let app = json!({ "key": key, "name": format!("{key} service"), "type": language, "cwd": format!("services/{key}"),
        "run": "serve", "tests": tests });
    let profile = json!({ "schemaVersion": 1, "id": "shop", "name": "Shop", "watch": ["."], "detect": { "anyFile": ["go.mod"] },
        "apps": [app] });
    // A folder of its own: the screens of tests that run at once share theirs.
    let folder = TempDir::new("languages-profile");
    let path = folder.join(format!("{key}.json"));
    lazyrunner_core::testing::write(&path, &profile.to_string());
    let dirs = ProfileDirs { user: folder.join("n"), bundled: folder.join("n"), only: None };
    let apps: Vec<App> = import(&path, &dirs).unwrap().apps;
    let tests = CommandTests::of(root, &apps[0]).expect("its language has tests");
    let mut suite = Suite::new(tests.key(), apps[0].name.clone(), Runner::Command(Box::new(tests)));
    suite.app = Some("orders".into());
    suite
}

/// The sample's suites, and a Go and a Rust one after them.
fn with_languages(screen: &mut Screen) {
    with_suites(screen);
    let root = screen.controller.root.clone();
    let mut go = command_suite(&root, "go", "cart");
    let stack = "goroutine 7 [running]:\ntesting.tRunner(0x1)\n\t/usr/local/go/src/testing/testing.go:1690 +0xf4\nshop/cart.TestQuote(0x2)\n\t/work/shop/cart/cart_test.go:41 +0x39";
    go.set_tests(vec![passed("shop/cart.TestAdds"), failed("shop/cart.TestQuote", "panic: no price", stack)]);
    go.status = Status::Failed;
    let mut rust = command_suite(&root, "rust", "stock");
    rust.set_tests(vec![passed("stock.tests::reserves")]);
    rust.status = Status::Passed;
    let suites = screen.controller.suites.as_mut().unwrap();
    suites.splice(1..1, [go, rust]);
}

/// The tests view on the Go suite.
fn on_go(name: &str) -> Screen {
    let mut screen = screen(name, json!({}));
    with_languages(&mut screen);
    screen.press("T");
    screen.press("j");
    screen.frame();
    screen
}

#[tokio::test]
async fn a_languages_suite_has_its_mark_its_tool_and_its_libraries_frames_dimmed() {
    let mut screen = on_go("languages");
    let frame = screen.frame();
    let side = super::super::suites::title(&screen.controller, &super::super::suites::Row::Side { backend: true });
    assert_eq!(side, "Backend · dotnet test · go test · cargo test");
    assert!(frame.contains("go cart service") && frame.contains("rs stock service"), "{frame}");
    assert!(frame.contains("Go · go test"), "{frame}");
    assert!(!frame.contains("no coverlet"), "{frame}");
    let runner = screen.controller.suite(GO).unwrap().runner.clone();
    let stack = screen.controller.suite(GO).unwrap().tests[1].stack.clone();
    let shown = super::super::suite_frames::shown(&runner, &stack, 5);
    let color = |part: &str| shown.iter().find(|(line, _)| line.contains(part)).map(|(_, color)| *color);
    assert_eq!((color("testing.go:1690"), color("cart_test.go:41")), (Some(C::DarkGray), Some(C::Gray)));
}

#[tokio::test]
async fn its_coverage_says_it_isnt_collected_instead_of_what_dotnet_lacks() {
    let mut screen = screen("languages-coverage", json!({ "coverage": true }));
    with_languages(&mut screen);
    screen.press("T");
    screen.press("j");
    let frame = screen.frame();
    assert!(frame.contains("No coverage: only .NET, jest and vitest collect it so far."), "{frame}");
}

#[tokio::test]
async fn c_on_a_picked_go_test_runs_its_package_and_o_on_a_passed_one_says_why_it_cant() {
    let mut screen = on_go("languages-pick");
    screen.press("l");
    screen.press("j");
    screen.press("O");
    assert!(screen.last_log().contains("only a .NET test's file is looked up by its name"), "{}", screen.last_log());
    let suite = screen.controller.suite(GO).unwrap();
    assert_eq!(suite.runner.class_of("shop/cart.TestAdds"), Some("shop/cart"));
}

#[tokio::test]
async fn an_agent_reads_a_go_suites_failure() {
    let mut screen = on_go("languages-agent");
    let all = agent(&mut screen, "tests", json!({}), None)["result"].take();
    assert!(all["suites"].as_array().is_some_and(|suites| suites.iter().any(|suite| suite["key"] == GO)), "{all}");
    let one = agent(&mut screen, "tests", json!({ "suite": GO }), None)["result"].take();
    assert_eq!(one["failures"][0]["name"], "shop/cart.TestQuote", "{one}");
    assert_eq!(one["failures"][0]["message"], "panic: no price");
}

#[tokio::test]
async fn a_java_suite_names_its_build_tool_and_dims_what_isnt_its_own_code() {
    let mut screen = screen("languages-java", json!({}));
    with_suites(&mut screen);
    let root = screen.controller.root.clone();
    // Which build tool it is, is the folder's to say, and a profile alone has none.
    let tests =
        json!({ "run": "mvn test", "format": "surefire", "results": "**/target/surefire-reports", "detect": {} });
    let mut java = suite_with(&root, "java", "orders", &tests);
    let stack = "org.opentest4j.AssertionFailedError: expected: <2> but was: <1>\n\tat org.junit.jupiter.api.Assertions.fail(Assertions.java:39)\n\tat com.shop.CartTest$WhenEmpty.adds(CartTest.java:21)";
    java.set_tests(vec![failed("com.shop.CartTest$WhenEmpty.adds", "expected: <2> but was: <1>", stack)]);
    java.status = Status::Failed;
    let runner = java.runner.clone();
    screen.controller.suites.as_mut().unwrap().splice(1..1, [java]);
    screen.press("T");
    screen.press("j");
    let frame = screen.frame();
    assert!(frame.contains("Java · mvn test") && frame.contains("CartTest.java:21"), "{frame}");
    let shown = super::super::suite_frames::shown(&runner, stack, 5);
    let color = |part: &str| shown.iter().find(|(line, _)| line.contains(part)).map(|(_, color)| *color);
    assert_eq!((color("Assertions.java:39"), color("CartTest.java:21")), (Some(C::DarkGray), Some(C::Gray)));
    assert_eq!(runner.class_of("com.shop.CartTest$WhenEmpty.adds"), Some("com.shop.CartTest$WhenEmpty"));
}
