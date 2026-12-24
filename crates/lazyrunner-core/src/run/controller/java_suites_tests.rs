//! Maven's and Gradle's suites (#108) run by a controller, a script that prints what they do and leaves their results
//! files in their place.

use serde_json::{Value, json};

use super::command_suites_tests::{Shop, counts, says};
use crate::run::suites::Status;
use crate::run::watcher::Sources;
use crate::testing::TempDir;

const CORE: &str = "leaves/core/target/surefire-reports/TEST-com.shop.CartTest.xml";
const GRADLE_CORE: &str = "leaves/core/build/test-results/test/TEST-com.shop.CartTest.xml";
const TESTS_FAILED: &str = "[ERROR] Failed to execute goal org.apache.maven.plugins:maven-surefire-plugin:3.2.5:test (default-test) on project core: There are test failures.\n";

fn maven() -> Value {
    json!({ "format": "surefire", "picked": "some {tests}", "results": ["**/target/surefire-reports"] })
}

fn gradle() -> Value {
    json!({ "format": "gradle", "picked": "some {tests}", "results": "**/build/test-results/*" })
}

/// A class's results file: each test's name, and whether it passed.
fn class(tests: &[(&str, bool)]) -> String {
    let case = |(name, passed): &(&str, bool)| {
        let failure = "<failure message=\"the total is off\">at com.shop.CartTest.totals(CartTest.java:21)</failure>";
        let failure = if *passed { "" } else { failure };
        format!("<testcase classname=\"com.shop.CartTest\" name=\"{name}\" time=\"0.1\">{failure}</testcase>")
    };
    format!("<testsuite name=\"com.shop.CartTest\">{}</testsuite>", tests.iter().map(case).collect::<String>())
}

fn left_out(task: &str) -> String {
    format!("> Task {task} UP-TO-DATE\n\nBUILD SUCCESSFUL in 1s\n")
}

fn gradle_failure(task: &str, why: &str) -> String {
    format!("* What went wrong:\nExecution failed for task '{task}'.\n> {why}\n\n")
}

#[tokio::test]
async fn a_watched_suite_listens_for_saves_in_every_modules_code() {
    let temp = TempDir::new("java-watch");
    says(&temp.join("shop"), "pom.xml", "<project/>");
    let mut shop = Shop::new(&temp, "java", maven());
    let key = shop.key();
    shop.controller.toggle_watch(std::slice::from_ref(&key));
    let listens = shop.controller.test_watch.listens();
    let (folder, globs) = listens.first().expect("its folder is watched");
    let has = |file: &str| Sources::new(folder, globs).has(&folder.join(file));
    assert!(has("web/src/main/java/com/shop/Page.java") && has("web/pom.xml") && !has("web/target/src/Page.java"));
}

#[tokio::test]
async fn a_run_maven_cut_short_isnt_green_once_its_failed_test_passes() {
    let temp = TempDir::new("java-maven");
    let mut shop = Shop::new(&temp, "java", maven());
    let skipped =
        "[INFO] Reactor Summary for Shop 1.0:\n[INFO] Shop Core ... FAILURE [  1.2 s]\n[INFO] Shop Web ... SKIPPED\n";
    says(&shop.root, "whole.txt", &(skipped.to_string() + TESTS_FAILED));
    says(&shop.root, "exit.txt", "1");
    says(&shop.root, CORE, &class(&[("adds", true), ("totals", false)]));
    shop.run(false).await;
    assert_eq!(counts(shop.suite()), (Status::Failed, 1, 1, 0), "{}", shop.log());

    says(&shop.root, "picked.txt", "[INFO] BUILD SUCCESS\n");
    says(&shop.root, "exit.txt", "0");
    says(&shop.root, CORE, &class(&[("totals", true)]));
    shop.run(true).await;
    assert_eq!(counts(shop.suite()), (Status::Error, 2, 0, 0), "{}", shop.log());
    assert!(shop.suite().note.contains("Maven didn't get to Shop Web"), "{}", shop.suite().note);
    assert_eq!(shop.restarted().status, Status::Error);

    says(&shop.root, "whole.txt", "[INFO] BUILD SUCCESS\n");
    says(&shop.root, CORE, &class(&[("adds", true), ("totals", true)]));
    shop.run(false).await;
    assert_eq!(counts(shop.suite()), (Status::Passed, 2, 0, 0), "{}", shop.log());
}

#[tokio::test]
async fn a_maven_test_that_isnt_there_any_more_never_makes_its_suite_green() {
    let temp = TempDir::new("java-maven-gone");
    let mut shop = Shop::new(&temp, "java", maven());
    says(&shop.root, "whole.txt", TESTS_FAILED);
    says(&shop.root, "exit.txt", "1");
    says(&shop.root, CORE, &class(&[("totals", false)]));
    shop.run(false).await;
    std::fs::remove_dir_all(shop.root.join("services/cart/leaves")).unwrap();
    says(&shop.root, "picked.txt", "[INFO] BUILD SUCCESS\n");
    says(&shop.root, "exit.txt", "0");
    shop.run(true).await;
    let suite = shop.suite();
    assert_eq!((suite.status, suite.note.as_str()), (Status::Error, "none of the tests asked for was found"));
}

#[tokio::test]
async fn a_run_gradle_left_out_keeps_the_results_it_had() {
    let temp = TempDir::new("java-gradle-same");
    let mut shop = Shop::new(&temp, "java", gradle());
    says(&shop.root, "whole.txt", &left_out(":core:test"));
    shop.run(false).await;
    assert_eq!(counts(shop.suite()), (Status::Error, 0, 0, 0), "nothing is known of it: {}", shop.log());
    assert!(shop.suite().note.starts_with("Gradle ran no tests: nothing changed"), "{}", shop.suite().note);

    says(&shop.root, "whole.txt", "> Task :core:test\n");
    says(&shop.root, GRADLE_CORE, &class(&[("adds()", true)]));
    shop.run(false).await;
    assert_eq!(counts(shop.suite()), (Status::Passed, 1, 0, 0), "{}", shop.log());
    std::fs::remove_dir_all(shop.root.join("services/cart/leaves")).unwrap();
    says(&shop.root, "whole.txt", &left_out(":core:test"));
    shop.run(false).await;
    assert_eq!(counts(shop.suite()), (Status::Passed, 1, 0, 0), "{}", shop.log());
    assert!(shop.suite().note.contains("nothing changed since it last ran :core:test"), "{}", shop.suite().note);
    assert_eq!(counts(&shop.restarted()), (Status::Passed, 1, 0, 0));
}

#[tokio::test]
async fn a_picked_gradle_test_passes_though_the_other_modules_dont_have_it() {
    let temp = TempDir::new("java-gradle-picked");
    let mut shop = Shop::new(&temp, "java", gradle());
    says(&shop.root, "whole.txt", &gradle_failure(":core:test", "There were failing tests. See the report at: x"));
    says(&shop.root, "exit.txt", "1");
    says(&shop.root, GRADLE_CORE, &class(&[("adds()", true), ("totals()", false)]));
    shop.run(false).await;
    assert_eq!(counts(shop.suite()), (Status::Failed, 1, 1, 0), "{}", shop.log());

    let none = "No tests found for given includes: [com.shop.CartTest.totals](--tests filter)";
    says(&shop.root, "picked.txt", &gradle_failure(":web:test", none));
    says(&shop.root, GRADLE_CORE, &class(&[("totals()", true)]));
    shop.run(true).await;
    assert_eq!(counts(shop.suite()), (Status::Passed, 2, 0, 0), "{}", shop.log());
}

#[tokio::test]
async fn a_module_that_doesnt_compile_is_said_beside_the_tests_that_passed() {
    let temp = TempDir::new("java-gradle-compile");
    let mut shop = Shop::new(&temp, "java", gradle());
    let error = "/work/shop/web/src/test/java/com/shop/WebTest.java:21: error: cannot find symbol\n";
    let failure =
        gradle_failure(":web:compileTestJava", "Compilation failed; see the compiler error output for details.");
    says(&shop.root, "whole.txt", &(error.to_string() + &failure));
    says(&shop.root, "exit.txt", "1");
    says(&shop.root, GRADLE_CORE, &class(&[("adds()", true)]));
    shop.run(false).await;
    assert_eq!(counts(shop.suite()), (Status::Error, 1, 0, 0), "{}", shop.log());
    assert_eq!(shop.suite().note, "WebTest.java:21 cannot find symbol");
}
