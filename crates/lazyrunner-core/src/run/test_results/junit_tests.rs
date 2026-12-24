//! JUnit files of a made-up shop, written by hand: none of the tools was there to run. pytest's follow its
//! `junitxml.py`, nextest's its documentation and the tests of its writer, Surefire's its own sample reports, and
//! Gradle's its `JUnitXmlResultWriter`.

use super::super::testing::{named, never_passes_when_cut, outcomes};
use super::*;
use Outcome::{Failed, Passed, Skipped};

const PYTEST: &str = r#"<?xml version="1.0" encoding="utf-8"?><testsuites name="pytest tests"><testsuite name="pytest" errors="1" failures="2" skipped="2" tests="7" time="1.250" timestamp="2026-11-10T09:41:07.123456+01:00" hostname="shop"><testcase classname="tests.test_cart" name="test_adds[1-2]" time="0.012" /><testcase classname="tests.test_cart.TestTotals" name="test_two_items" time="0.004"><failure message="AssertionError: the total is off&#10;assert 3 == 2&#10; +  where 3 = add(1, 2)">def test_two_items():
        print("two items in the cart")
&gt;       assert add(1, 2) == 2, "the total is off"
E       AssertionError: the total is off
E       assert 3 == 2
E        +  where 3 = add(1, 2)

tests/test_cart.py:12: AssertionError</failure></testcase><testcase classname="tests.test_cart" name="test_stored" time="0.001"><skipped type="pytest.skip" message="needs the database">tests/test_cart.py:20: needs the database</skipped></testcase><testcase classname="tests.test_cart" name="test_rounds" time="0.001"><skipped type="pytest.xfail" message="not yet" /></testcase><testcase classname="tests.test_orders" name="test_ships" time="0.003"><failure message="ValueError: no address">tests/test_orders.py:8: ValueError</failure></testcase><testcase classname="tests.test_orders" name="test_ships" time="0.001"><error message="failed on teardown with &quot;OSError: still open&quot;">tests/conftest.py:5: OSError</error></testcase></testsuite></testsuites>"#;

const PYTEST_NOT_COLLECTED: &str = r#"<?xml version="1.0" encoding="utf-8"?><testsuites name="pytest tests"><testsuite name="pytest" errors="1" failures="0" skipped="0" tests="1" time="0.080"><testcase classname="" name="tests.test_cart" time="0.000"><error message="collection failure">ImportError while importing test module '/shop/tests/test_cart.py'.
tests/test_cart.py:1: in &lt;module&gt;
    import prices
E   ModuleNotFoundError: No module named 'prices'</error></testcase></testsuite></testsuites>"#;

const NEXTEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<testsuites name="nextest-run" tests="4" failures="1" errors="0" uuid="45c50042-482e-477e-88b0-60cfcc3eaf95" timestamp="2026-11-10T09:41:07.123+01:00" time="0.500">
    <testsuite name="shop" tests="3" disabled="0" errors="0" failures="1">
        <testcase name="cart::tests::adds" classname="shop" timestamp="2026-11-10T09:41:07.124+01:00" time="0.012">
        </testcase>
        <testcase name="cart::tests::totals" classname="shop" timestamp="2026-11-10T09:41:07.125+01:00" time="0.023">
            <failure message="thread &apos;cart::tests::totals&apos; (4044) panicked at src/lib.rs:38:13" type="test failure with exit code 101">thread &apos;cart::tests::totals&apos; (4044) panicked at src/lib.rs:38:13:
assertion `left == right` failed: the total is off
  left: 3
 right: 2
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace</failure>
            <system-out>running 1 test
test cart::tests::totals ... FAILED</system-out>
            <system-err>two items in the cart</system-err>
        </testcase>
        <testcase name="cart::tests::quotes" classname="shop" timestamp="2026-11-10T09:41:07.126+01:00" time="0.004">
            <flakyFailure timestamp="2026-11-10T09:41:07.125+01:00" time="0.003" type="test failure with exit code 101">no price yet</flakyFailure>
        </testcase>
    </testsuite>
    <testsuite name="shop::orders" tests="1" disabled="0" errors="0" failures="0">
        <testcase name="places_an_order" classname="shop::orders" timestamp="2026-11-10T09:41:07.127+01:00" time="0.002">
        </testcase>
    </testsuite>
</testsuites>"#;

const SUREFIRE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<testsuite xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="3.0.2" name="com.shop.CartTest" time="1,021.5" tests="4" errors="1" skipped="1" failures="1" flakes="0">
  <properties>
    <property name="java.version" value="21.0.5"/>
  </properties>
  <testcase name="adds(int, int)[1]" classname="com.shop.CartTest" time="0.021"/>
  <testcase name="totals" classname="com.shop.CartTest" time="1,000.004">
    <failure message="the total is off ==&gt; expected: &lt;2&gt; but was: &lt;3&gt;" type="org.opentest4j.AssertionFailedError"><![CDATA[org.opentest4j.AssertionFailedError: the total is off ==> expected: <2> but was: <3>
	at com.shop.CartTest.totals(CartTest.java:21)
	at java.base/java.lang.reflect.Method.invoke(Method.java:580)
]]></failure>
    <system-out><![CDATA[two items in the cart
]]></system-out>
  </testcase>
  <testcase name="quotes" classname="com.shop.CartTest" time="0.002">
    <error type="java.lang.NullPointerException"><![CDATA[java.lang.NullPointerException
	at com.shop.Pricing.quote(Pricing.java:9)
	at com.shop.CartTest.quotes(CartTest.java:28)
]]></error>
  </testcase>
  <testcase name="stored" classname="com.shop.CartTest" time="0">
    <skipped message="needs the database"/>
  </testcase>
</testsuite>"#;

const GRADLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<testsuite name="com.shop.OrdersTest" tests="2" skipped="0" failures="0" errors="0" timestamp="2026-11-10T08:41:07.123Z" hostname="shop" time="0.5">
  <properties/>
  <testcase name="[1] 1, 2" classname="com.shop.OrdersTest" time="0.25"/>
  <testcase name="ships()" classname="com.shop.OrdersTest" time="0.004"/>
  <system-out><![CDATA[an order is on its way
]]></system-out>
  <system-err><![CDATA[]]></system-err>
</testsuite>"#;

#[test]
fn pytests_file_gives_each_test_by_its_module_class_and_parameters() {
    let report = read_junit(PYTEST).unwrap();
    let expected = [
        ("tests.test_cart.test_adds[1-2]", Passed),
        ("tests.test_cart.TestTotals.test_two_items", Failed),
        ("tests.test_cart.test_stored", Skipped),
        ("tests.test_cart.test_rounds", Skipped),
        ("tests.test_orders.test_ships", Failed),
        ("tests.test_orders.test_ships", Failed),
    ];
    assert_eq!(outcomes(&report), expected);
    assert_eq!((report.seconds, &report.broke_off, report.tests[0].ms), (Some(1.25), &None, 12.0));
    assert_eq!(report.tests[2].message, "needs the database");
}

#[test]
fn pytests_failure_has_its_message_and_its_traceback() {
    let report = read_junit(PYTEST).unwrap();
    let failed = named(&report, "tests.test_cart.TestTotals.test_two_items");
    assert_eq!(failed.message, "AssertionError: the total is off\nassert 3 == 2\n +  where 3 = add(1, 2)");
    assert!(failed.stack.starts_with("def test_two_items():\n"));
    assert!(failed.stack.ends_with("tests/test_cart.py:12: AssertionError"));
}

#[test]
fn a_file_pytest_couldnt_load_is_a_whole_file_that_failed() {
    let report = read_junit(PYTEST_NOT_COLLECTED).unwrap();
    assert_eq!(outcomes(&report), [("tests.test_cart (whole file)", Failed)]);
    assert!(report.tests[0].stack.contains("tests/test_cart.py:1: in <module>"));
}

#[test]
fn nextests_failure_says_what_the_panic_said_as_cargo_tests_does() {
    let report = read_junit(NEXTEST).unwrap();
    let expected = [
        ("shop.cart::tests::adds", Passed),
        ("shop.cart::tests::totals", Failed),
        ("shop.cart::tests::quotes", Passed),
        ("shop::orders.places_an_order", Passed),
    ];
    assert_eq!(outcomes(&report), expected, "one that passed when tried again passed");
    let failed = &report.tests[1];
    assert_eq!(failed.message, "assertion `left == right` failed: the total is off\n  left: 3\n right: 2");
    assert_eq!(failed.stack, "thread 'cart::tests::totals' (4044) panicked at src/lib.rs:38:13:");
    assert_eq!(report.seconds, Some(0.5));
}

#[test]
fn surefires_failure_has_its_stack_without_its_message_again() {
    let report = read_junit(SUREFIRE).unwrap();
    let totals = named(&report, "com.shop.CartTest.totals");
    assert_eq!(totals.message, "the total is off ==> expected: <2> but was: <3>");
    assert_eq!(totals.stack.lines().next(), Some("at com.shop.CartTest.totals(CartTest.java:21)"));
    assert_eq!(totals.ms, 1_000_004.0, "Surefire groups its thousands");
    let quotes = named(&report, "com.shop.CartTest.quotes");
    assert_eq!(quotes.message, "java.lang.NullPointerException", "no message: its first line");
    assert!(quotes.stack.starts_with("at com.shop.Pricing.quote(Pricing.java:9)"));
    assert_eq!(named(&report, "com.shop.CartTest.adds(int, int)[1]").outcome, Passed);
    assert_eq!(report.seconds, Some(1021.5));
}

#[test]
fn a_file_per_class_is_one_run() {
    let report = read_junit_files([("TEST-com.shop.CartTest.xml", SUREFIRE), ("TEST-com.shop.OrdersTest.xml", GRADLE)]);
    let report = report.unwrap();
    assert_eq!((report.tests.len(), report.seconds, &report.broke_off), (6, Some(1022.0), &None));
    assert_eq!(report.tests[4].name, "com.shop.OrdersTest.[1] 1, 2");
}

#[test]
fn a_file_cut_short_among_whole_ones_keeps_their_tests_and_says_so() {
    let report = read_junit_files([("TEST-a.xml", GRADLE), ("TEST-b.xml", &SUREFIRE[..600])]).unwrap();
    assert_eq!(report.tests.len(), 2);
    assert!(report.broke_off.as_deref().is_some_and(|why| why.starts_with("TEST-b.xml: not a JUnit file")));
    assert!(!report.passed());
    let error = read_junit_files([("TEST-b.xml", "")]).unwrap_err();
    assert!(error.starts_with("TEST-b.xml: not a JUnit file"), "{error}");
    assert_eq!(read_junit_files([]).unwrap_err(), "no JUnit files");
}

#[test]
fn several_failures_in_one_test_are_all_said() {
    let report = read_junit(
        r#"<testsuite name="s" tests="1" failures="2"><testcase classname="Cart" name="checks">
        <failure message="the total is off">Cart.java:3</failure><failure>no address
Cart.java:4</failure></testcase></testsuite>"#,
    )
    .unwrap();
    assert_eq!(report.tests[0].message, "the total is off\nno address");
    assert_eq!(report.tests[0].stack, "Cart.java:3\nCart.java:4");
}

#[test]
fn a_failure_that_says_nothing_shows_what_the_test_printed() {
    let report = read_junit(
        r#"<testsuite><testcase classname="Cart" name="ships"><failure type="exit"/><system-out>on its way</system-out><system-err>src/cart.c:12: lost</system-err></testcase></testsuite>"#,
    )
    .unwrap();
    assert_eq!((report.tests[0].message.as_str(), report.tests[0].outcome), ("exit", Failed));
    assert_eq!(report.tests[0].stack, "src/cart.c:12: lost\non its way");
}

#[test]
fn suites_in_suites_give_every_test_once() {
    let report = read_junit(
        r#"<testsuites><testsuite name="all" time="2"><testsuite name="cart" time="1.5"><testcase classname="Cart" name="adds"/></testsuite><testcase classname="All" name="starts"/></testsuite><testsuite name="more" time="1"/></testsuites>"#,
    )
    .unwrap();
    assert_eq!(outcomes(&report), [("Cart.adds", Passed), ("All.starts", Passed)]);
    assert_eq!(report.seconds, Some(3.0), "a suite's time has its own suites' in it");
}

#[test]
fn a_class_that_failed_before_its_tests_is_a_whole_file_that_failed() {
    let report = read_junit(
        r#"<testsuite name="com.shop.DbTest" tests="1" errors="1"><testcase name="" classname="com.shop.DbTest" time="0"><error message="no database" type="java.lang.IllegalStateException"/></testcase></testsuite>"#,
    )
    .unwrap();
    assert_eq!(outcomes(&report), [("com.shop.DbTest (whole file)", Failed)]);
}

#[test]
fn what_failed_around_a_classes_tests_is_its_class_and_a_test_of_that_name_that_passed_isnt() {
    for name in ["initializationError", "executionError", "classMethod"] {
        let class = |inside: &str| {
            format!(r#"<testsuite><testcase name="{name}" classname="com.shop.DbTest">{inside}</testcase></testsuite>"#)
        };
        let report = read_junit(&class(r#"<failure message="no database"/>"#)).unwrap();
        assert_eq!(outcomes(&report), [("com.shop.DbTest (whole file)", Failed)]);
        let report = read_junit(&class("")).unwrap();
        assert_eq!(outcomes(&report), [(format!("com.shop.DbTest.{name}").as_str(), Passed)]);
    }
}

#[test]
fn a_suite_that_counts_failures_or_tests_it_doesnt_name_didnt_pass() {
    let hidden = r#"<testsuite name="cart" tests="1" errors="1"><testcase classname="Cart" name="adds"/></testsuite>"#;
    let report = read_junit(hidden).unwrap();
    assert_eq!(report.broke_off.as_deref(), Some("cart counts 1 failed and names none"));
    let empty = read_junit(r#"<testsuites><testsuite name="cart" tests="3"/></testsuites>"#).unwrap();
    assert_eq!(empty.broke_off.as_deref(), Some("cart counts 3 tests and names none"));
    // Gradle counts a flaky test's first try as a failure; pytest a test's subtests as tests.
    let flaky = r#"<testsuite name="cart" tests="5" failures="1"><testcase classname="Cart" name="adds"><flakyFailure/></testcase></testsuite>"#;
    assert!(read_junit(flaky).unwrap().passed());
    assert!(read_junit("<testsuites/>").unwrap().passed(), "no tests, and none counted");
}

#[test]
fn what_isnt_junit_is_an_error() {
    assert_eq!(read_junit("<TestRun/>").unwrap_err(), "not a JUnit file (it's a <TestRun>)");
    assert!(read_junit("").is_err() && read_junit("{}").is_err());
    let bomb = r#"<!DOCTYPE t [<!ENTITY a "aaaa">]><testsuite name="&a;"/>"#;
    assert!(read_junit(bomb).is_err(), "no entities of its own");
    assert!(read_junit(&format!("\u{feff}{GRADLE}")).is_ok(), "a byte order mark is fine");
}

#[test]
fn suites_nested_without_end_dont_overflow_the_stack() {
    const DEEP: usize = 100_000;
    let deep = format!("{}{}", "<testsuite>".repeat(DEEP), "</testsuite>".repeat(DEEP));
    let error = read_junit(&deep).unwrap_err();
    assert_eq!(error, "not a JUnit file (more than 100 elements in one another)");
    assert!(read_junit(&"<testsuite>".repeat(DEEP)).is_err());
    assert!(read_junit(&r#"<testsuite name="/>">"#.repeat(DEEP)).is_err(), "an attribute doesn't end its tag");
}

#[test]
fn only_elements_count_towards_how_deep_a_file_goes() {
    let printed = "<b>".repeat(1_000);
    let tests = r#"<testcase name="a > b"/><testcase name='c "d'></testcase>"#.repeat(1_000);
    let file =
        format!("<testsuite><!-- {printed} -->{tests}<system-out><![CDATA[{printed}]]></system-out></testsuite>");
    assert_eq!(read_junit(&file).unwrap().tests.len(), 2_000);
}

#[test]
fn times_that_arent_numbers_are_none() {
    let report = read_junit(
        r#"<testsuite time="soon"><testcase name="a" time="NaN"/><testcase name="b" time="-1"/></testsuite>"#,
    );
    let report = report.unwrap();
    assert_eq!((report.seconds, report.tests[0].ms, report.tests[1].ms), (None, 0.0, 0.0));
}

#[test]
fn a_file_cut_off_anywhere_never_reads_as_passed() {
    never_passes_when_cut(GRADLE, read_junit);
}
