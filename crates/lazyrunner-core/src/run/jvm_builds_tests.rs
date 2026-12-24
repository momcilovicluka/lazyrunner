//! What Maven and Gradle print around a made-up shop's tests.

use super::*;

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

fn cut(format: Format, text: &str) -> Option<String> {
    cut_short(format, &lines(text))
}

const MAVEN_FAILED_TESTS: &str = "[ERROR] Failed to execute goal org.apache.maven.plugins:maven-surefire-plugin:3.2.5:test (default-test) on project cart: There are test failures.";

const MAVEN_REACTOR: &str = "\
[INFO] Reactor Summary for Shop 1.0:
[INFO]
[INFO] Shop ............................................... SUCCESS [  0.120 s]
[INFO] Shop Cart .......................................... FAILURE [  4.210 s]
[INFO] Shop Orders ........................................ SKIPPED
[INFO] Shop Web ........................................... SKIPPED
[INFO] ------------------------------------------------------------------------
[INFO] BUILD FAILURE";

#[test]
fn modules_maven_skipped_are_missing_from_a_run_with_failed_tests() {
    let all = MAVEN_REACTOR.replace("SKIPPED", "SUCCESS [  1.2 s]");
    assert_eq!(cut(Format::Surefire, &format!("{all}\n{MAVEN_FAILED_TESTS}")), None, "its failed tests say it all");
    let skipped = cut(Format::Surefire, &format!("{MAVEN_REACTOR}\n{MAVEN_FAILED_TESTS}"));
    assert_eq!(skipped.as_deref(), Some("Maven didn't get to Shop Orders (and 1 more)"));
    let quiet =
        "[WARNING] Tests run: 2, Failures: 0, Errors: 0, Skipped: 1, Time elapsed: 1 s -- in com.shop.A SKIPPED";
    assert_eq!(cut(Format::Surefire, quiet), None, "not the summary's");
}

#[test]
fn a_maven_module_that_wasnt_built_or_whose_test_process_ended_cuts_a_run_short() {
    let compile = "\
[ERROR] COMPILATION ERROR :
[ERROR] /C:/work/shop/web/src/test/java/com/shop/WebTest.java:[21,9] cannot find symbol
[ERROR] Failed to execute goal org.apache.maven.plugins:maven-compiler-plugin:3.13.0:testCompile (default-testCompile) on project web: Compilation failure -> [Help 1]";
    assert_eq!(cut(Format::Surefire, compile).as_deref(), Some("WebTest.java:21 cannot find symbol"));
    let packages = "[ERROR] Failed to execute goal on project web: Could not resolve dependencies for project com.shop:web:jar:1.0 -> [Help 1]";
    let said = cut(Format::Surefire, packages).unwrap();
    assert_eq!(said, "web: Could not resolve dependencies for project com.shop:web:jar:1.0");
    let ended = MAVEN_FAILED_TESTS.replace(
        "There are test failures.",
        "ExecutionException The forked VM terminated without properly saying goodbye. VM crash or System.exit called?",
    );
    assert!(cut(Format::Surefire, &ended).unwrap().contains("The forked VM terminated"));
    let hung = "[ERROR] There was a timeout in the fork\n[INFO] BUILD SUCCESS";
    assert!(cut(Format::Surefire, hung).unwrap().contains("hung"), "also where Maven is told to ignore failures");
}

fn gradle(task: &str, why: &str) -> String {
    format!("* What went wrong:\nExecution failed for task '{task}'.\n> {why}\n\n* Try:\n> Run with --scan\n")
}

const GRADLE_TESTS: &str =
    "There were failing tests. See the report at: file:///work/shop/cart/build/reports/tests/test/index.html";
const GRADLE_NONE: &str = "No tests found for given includes: [com.shop.CartTest.adds](--tests filter)";

#[test]
fn a_gradle_module_that_wasnt_built_cuts_a_run_short_and_failed_tests_dont() {
    let tests = gradle(":cart:test", GRADLE_TESTS);
    assert_eq!(cut(Format::Gradle, &tests), None);
    let compile = "Compilation failed; see the compiler error output for details.";
    let registered = gradle(":web:compileTestJava", compile).replace("'.\n", "' (registered by plugin 'java').\n");
    let said = cut(Format::Gradle, &(tests.clone() + &registered)).unwrap();
    assert_eq!(said, format!(":web:compileTestJava: {compile}"));
    let java = "/work/shop/web/src/test/java/com/shop/WebTest.java:21: error: cannot find symbol\n";
    let said = cut(Format::Gradle, &(java.to_string() + &tests + &registered)).unwrap();
    assert_eq!(said, "WebTest.java:21 cannot find symbol");
    let kotlin = "e: file:///C:/work/shop/web/src/test/kotlin/WebTest.kt:21:9 Unresolved reference 'cart'.\n";
    assert_eq!(
        cut(Format::Gradle, &(kotlin.to_string() + &registered)).as_deref(),
        Some("WebTest.kt:21 Unresolved reference 'cart'.")
    );
    let configured =
        "* What went wrong:\nA problem occurred configuring root project 'shop'.\n> No such property: version\n";
    assert_eq!(cut(Format::Gradle, configured).as_deref(), Some("A problem occurred configuring root project 'shop'."));
}

#[test]
fn modules_without_the_tests_asked_for_are_no_failure_when_another_had_them() {
    let none = gradle(":web:test", GRADLE_NONE) + &gradle(":orders:test", GRADLE_NONE);
    assert!(only_none_asked(Format::Gradle, &lines(&none)));
    assert_eq!(cut(Format::Gradle, &none), None);
    assert_eq!(why(Format::Gradle, &lines(&none)).as_deref(), Some("none of the tests asked for was found"));
    let failed = none + &gradle(":cart:test", GRADLE_TESTS);
    assert!(!only_none_asked(Format::Gradle, &lines(&failed)));
    assert!(!only_none_asked(Format::Gradle, &[]), "nothing failed");
}

#[test]
fn a_test_task_gradle_left_out_is_named() {
    let ran = "> Task :cart:cleanTest UP-TO-DATE\n> Task :cart:compileTestJava UP-TO-DATE\n> Task :cart:test\n";
    assert_eq!((cut(Format::Gradle, ran), unchanged(Format::Gradle, &lines(ran))), (None, None));
    let one = format!("{ran}> Task :web:test UP-TO-DATE\n");
    assert_eq!(cut(Format::Gradle, &one).as_deref(), Some("Gradle left out :web:test, UP-TO-DATE"));
    let all = lines("> Task :cart:test UP-TO-DATE\n> Task :web:integrationTest FROM-CACHE\nBUILD SUCCESSFUL in 1s");
    assert_eq!(
        unchanged(Format::Gradle, &all).as_deref(),
        Some("Gradle ran no tests: nothing changed since it last ran :cart:test (and 1 more)")
    );
    assert_eq!(unchanged(Format::Surefire, &all), None);
}

#[test]
fn a_run_without_tests_says_so() {
    let gradle = lines("> Task :cart:compileTestJava NO-SOURCE\n> Task :cart:test NO-SOURCE");
    assert_eq!(why(Format::Gradle, &gradle).as_deref(), Some(":cart:test has no tests"));
    assert_eq!(
        why(Format::Surefire, &lines("[INFO] No tests to run.")).as_deref(),
        Some("Maven found no tests to run")
    );
    assert_eq!(why(Format::Surefire, &lines("[INFO] BUILD SUCCESS")), None);
}

#[test]
fn a_class_surefire_finished_counts_its_tests_and_a_failed_one_is_shown() {
    let class = "[INFO] Tests run: 3, Failures: 0, Errors: 0, Skipped: 1, Time elapsed: 0.05 s -- in com.shop.CartTest";
    assert_eq!(line(class), Line::Tests { count: 3, shown: None });
    let failed = "[ERROR] Tests run: 2, Failures: 1, Errors: 0, Skipped: 0, Time elapsed: 0.05 s <<< FAILURE! - in com.shop.TaxTest";
    assert_eq!(line(failed), Line::Tests { count: 2, shown: Some(failed.into()) });
    let total = "[INFO] Tests run: 5, Failures: 1, Errors: 0, Skipped: 1";
    assert_eq!(line(total), Line::Said(total.into()), "the total isn't more tests");
    for noise in ["[INFO] ", "[INFO] -------------", "Downloading from central: https://repo.example/x.pom", ""] {
        assert_eq!(line(noise), Line::Noise, "{noise}");
    }
}

#[test]
fn a_test_gradle_names_counts_and_its_tasks_dont() {
    let failed = "CartTest > totals() FAILED";
    assert_eq!(line(failed), Line::Test { shown: Some(failed.into()) });
    assert_eq!(line("CartTest > WhenEmpty > adds() PASSED"), Line::Test { shown: None });
    assert_eq!(line("> Task :cart:test FAILED"), Line::Said("> Task :cart:test FAILED".into()));
}
