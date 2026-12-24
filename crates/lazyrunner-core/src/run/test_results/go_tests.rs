//! `go test -json`'s events for a made-up shop, written by hand from Go's documentation (`go doc test2json`,
//! `go help buildjson`) and the samples in Go's own tests of them: Go wasn't there to run.

use super::super::testing::{named, never_passes_when_cut, outcomes};
use super::*;
use Outcome::{Failed, Passed, Skipped};

/// A package with subtests, one of them failed, and a skipped test; one without tests.
const CART: &str = r#"{"Time":"2026-11-10T09:41:07.5+01:00","Action":"start","Package":"example.com/shop/cart"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"run","Package":"example.com/shop/cart","Test":"TestAdds"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"output","Package":"example.com/shop/cart","Test":"TestAdds","Output":"=== RUN   TestAdds\n","OutputType":"frame"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"output","Package":"example.com/shop/cart","Test":"TestAdds","Output":"    cart_test.go:9: two items in the cart\n"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"output","Package":"example.com/shop/cart","Test":"TestAdds","Output":"--- PASS: TestAdds (0.25s)\n","OutputType":"frame"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"pass","Package":"example.com/shop/cart","Test":"TestAdds","Elapsed":0.25}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"run","Package":"example.com/shop/cart","Test":"TestTotals"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"output","Package":"example.com/shop/cart","Test":"TestTotals","Output":"=== RUN   TestTotals\n","OutputType":"frame"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"run","Package":"example.com/shop/cart","Test":"TestTotals/two_items"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"output","Package":"example.com/shop/cart","Test":"TestTotals/two_items","Output":"=== RUN   TestTotals/two_items\n","OutputType":"frame"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"output","Package":"example.com/shop/cart","Test":"TestTotals/two_items","Output":"    cart_test.go:22: the total is off:\n","OutputType":"error"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"output","Package":"example.com/shop/cart","Test":"TestTotals/two_items","Output":"        got 3, want 2\n","OutputType":"error-continue"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"run","Package":"example.com/shop/cart","Test":"TestTotals/none"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"output","Package":"example.com/shop/cart","Test":"TestTotals","Output":"--- FAIL: TestTotals (0.00s)\n","OutputType":"frame"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"output","Package":"example.com/shop/cart","Test":"TestTotals/two_items","Output":"    --- FAIL: TestTotals/two_items (0.00s)\n","OutputType":"frame"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"fail","Package":"example.com/shop/cart","Test":"TestTotals/two_items","Elapsed":0}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"pass","Package":"example.com/shop/cart","Test":"TestTotals/none","Elapsed":0}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"fail","Package":"example.com/shop/cart","Test":"TestTotals","Elapsed":0}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"run","Package":"example.com/shop/cart","Test":"TestStored"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"output","Package":"example.com/shop/cart","Test":"TestStored","Output":"    cart_test.go:30: needs the database\n"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"output","Package":"example.com/shop/cart","Test":"TestStored","Output":"--- SKIP: TestStored (0.00s)\n","OutputType":"frame"}
{"Time":"2026-11-10T09:41:07.6+01:00","Action":"skip","Package":"example.com/shop/cart","Test":"TestStored","Elapsed":0}
{"Time":"2026-11-10T09:41:07.7+01:00","Action":"output","Package":"example.com/shop/cart","Output":"FAIL\n","OutputType":"frame"}
{"Time":"2026-11-10T09:41:07.7+01:00","Action":"output","Package":"example.com/shop/cart","Output":"FAIL\texample.com/shop/cart\t0.262s\n","OutputType":"frame"}
{"Time":"2026-11-10T09:41:07.7+01:00","Action":"fail","Package":"example.com/shop/cart","Elapsed":0.262}
{"Time":"2026-11-10T09:41:07.7+01:00","Action":"start","Package":"example.com/shop/cmd"}
{"Time":"2026-11-10T09:41:07.7+01:00","Action":"output","Package":"example.com/shop/cmd","Output":"?   \texample.com/shop/cmd\t[no test files]\n"}
{"Time":"2026-11-10T09:41:09+01:00","Action":"skip","Package":"example.com/shop/cmd","Elapsed":0}
"#;

/// A package whose results Go had cached: its events carry no time.
const CACHED: &str = r#"{"Action":"start","Package":"example.com/shop/stock"}
{"Action":"run","Package":"example.com/shop/stock","Test":"TestCounts"}
{"Action":"output","Package":"example.com/shop/stock","Test":"TestCounts","Output":"=== RUN   TestCounts\n"}
{"Action":"output","Package":"example.com/shop/stock","Test":"TestCounts","Output":"--- PASS: TestCounts (0.01s)\n"}
{"Action":"pass","Package":"example.com/shop/stock","Test":"TestCounts","Elapsed":0.01}
{"Action":"output","Package":"example.com/shop/stock","Output":"PASS\n"}
{"Action":"output","Package":"example.com/shop/stock","Output":"ok  \texample.com/shop/stock\t(cached)\n"}
{"Action":"pass","Package":"example.com/shop/stock","Elapsed":0}
"#;

/// A test that panics: Go ends the package there.
const PANICKED: &str = r#"{"Action":"start","Package":"shop/cart"}
{"Action":"run","Package":"shop/cart","Test":"TestWaits"}
{"Action":"output","Package":"shop/cart","Test":"TestWaits","Output":"=== RUN   TestWaits\n"}
{"Action":"output","Package":"shop/cart","Test":"TestWaits","Output":"=== PAUSE TestWaits\n"}
{"Action":"pause","Package":"shop/cart","Test":"TestWaits"}
{"Action":"run","Package":"shop/cart","Test":"TestQuote"}
{"Action":"output","Package":"shop/cart","Test":"TestQuote","Output":"=== RUN   TestQuote\n"}
{"Action":"output","Package":"shop/cart","Test":"TestQuote","Output":"--- FAIL: TestQuote (0.00s)\n"}
{"Action":"output","Package":"shop/cart","Test":"TestQuote","Output":"panic: no price [recovered]\n"}
{"Action":"output","Package":"shop/cart","Test":"TestQuote","Output":"\tpanic: no price\n"}
{"Action":"output","Package":"shop/cart","Test":"TestQuote","Output":"\n"}
{"Action":"output","Package":"shop/cart","Test":"TestQuote","Output":"goroutine 7 [running]:\n"}
{"Action":"output","Package":"shop/cart","Test":"TestQuote","Output":"shop/cart.TestQuote(0xc000092100)\n"}
{"Action":"output","Package":"shop/cart","Test":"TestQuote","Output":"\t/src/shop/cart/cart_test.go:41 +0x39\n"}
{"Action":"fail","Package":"shop/cart","Test":"TestQuote","Elapsed":0}
{"Action":"output","Package":"shop/cart","Output":"FAIL\tshop/cart\t0.042s\n"}
{"Action":"fail","Package":"shop/cart","Elapsed":0.042}
"#;

/// A test still running when its package's time was up: nothing says how it went.
const TIMED_OUT: &str = r#"{"Action":"start","Package":"shop/orders"}
{"Action":"run","Package":"shop/orders","Test":"TestShips"}
{"Action":"output","Package":"shop/orders","Test":"TestShips","Output":"=== RUN   TestShips\n"}
{"Action":"output","Package":"shop/orders","Test":"TestShips","Output":"panic: test timed out after 1s\n"}
{"Action":"output","Package":"shop/orders","Test":"TestShips","Output":"\trunning tests:\n"}
{"Action":"output","Package":"shop/orders","Test":"TestShips","Output":"\t\tTestShips (1s)\n"}
{"Action":"output","Package":"shop/orders","Output":"FAIL\tshop/orders\t1.111s\n"}
{"Action":"fail","Package":"shop/orders","Elapsed":1.111}
"#;

/// Packages that don't build, since Go 1.24: one's own test file, one's import.
const NOT_BUILT: &str = r##"{"ImportPath":"shop/cart [shop/cart.test]","Action":"build-output","Output":"# shop/cart [shop/cart.test]\n"}
{"ImportPath":"shop/cart [shop/cart.test]","Action":"build-output","Output":"cart/cart_test.go:3:11: undefined: price\n"}
{"ImportPath":"shop/cart [shop/cart.test]","Action":"build-fail"}
{"Action":"start","Package":"shop/cart"}
{"Action":"output","Package":"shop/cart","Output":"FAIL\tshop/cart [build failed]\n"}
{"Action":"fail","Package":"shop/cart","Elapsed":0,"FailedBuild":"shop/cart [shop/cart.test]"}
{"ImportPath":"shop/db","Action":"build-output","Output":"# shop/db\n"}
{"ImportPath":"shop/db","Action":"build-output","Output":"db/db.go:8:2: undefined: open\n"}
{"ImportPath":"shop/db","Action":"build-fail"}
{"Action":"start","Package":"shop/orders"}
{"Action":"output","Package":"shop/orders","Output":"FAIL\tshop/orders [build failed]\n"}
{"Action":"fail","Package":"shop/orders","Elapsed":0,"FailedBuild":"shop/db"}
"##;

/// The same before Go 1.24: the compiler's lines aren't events, and the package's end may not be either.
const NOT_BUILT_IN_TEXT: &str = "# shop/cart [shop/cart.test]
cart/cart_test.go:3:11: undefined: price
FAIL\tshop/cart [build failed]
{\"Action\":\"start\",\"Package\":\"shop/orders\"}
{\"Action\":\"output\",\"Package\":\"shop/orders\",\"Output\":\"FAIL\\tshop/orders [build failed]\\n\"}
{\"Action\":\"fail\",\"Package\":\"shop/orders\",\"Elapsed\":0}
FAIL
";

#[test]
fn each_test_and_subtest_is_named_by_its_package() {
    let report = read_go_json(CART).unwrap();
    let expected = [
        ("example.com/shop/cart.TestAdds", Passed),
        ("example.com/shop/cart.TestTotals", Failed),
        ("example.com/shop/cart.TestTotals/two_items", Failed),
        ("example.com/shop/cart.TestTotals/none", Passed),
        ("example.com/shop/cart.TestStored", Skipped),
    ];
    assert_eq!(outcomes(&report), expected, "a package without tests adds none");
    assert_eq!((report.seconds, &report.broke_off), (Some(1.5), &None));
    assert_eq!((report.tests[0].ms, report.tests[0].message.as_str()), (250.0, ""), "a passed test's log isn't kept");
}

#[test]
fn a_failed_test_says_what_it_logged_with_its_file_and_line() {
    let report = read_go_json(CART).unwrap();
    let failed = named(&report, "example.com/shop/cart.TestTotals/two_items");
    assert_eq!(failed.message, "cart_test.go:22: the total is off:\n    got 3, want 2");
    assert_eq!(failed.stack, "");
    assert_eq!(named(&report, "example.com/shop/cart.TestStored").message, "cart_test.go:30: needs the database");
}

#[test]
fn cached_results_are_results() {
    let report = read_go_json(CACHED).unwrap();
    assert_eq!(outcomes(&report), [("example.com/shop/stock.TestCounts", Passed)]);
    assert!(report.passed() && report.seconds.is_none());
}

#[test]
fn a_panic_is_its_tests_failure_and_the_tests_it_stopped_didnt_finish() {
    let report = read_go_json(PANICKED).unwrap();
    assert_eq!(outcomes(&report), [("shop/cart.TestWaits", Failed), ("shop/cart.TestQuote", Failed)]);
    assert_eq!(report.tests[0].message, UNFINISHED);
    assert_eq!(report.tests[1].message, "panic: no price [recovered]\n\tpanic: no price");
    assert!(report.tests[1].stack.starts_with("goroutine 7 [running]:\nshop/cart.TestQuote("));
    assert!(report.tests[1].stack.ends_with("/src/shop/cart/cart_test.go:41 +0x39"));
    assert_eq!(report.broke_off.as_deref(), Some("shop/cart ended before its tests were done"));
}

#[test]
fn a_test_running_when_its_packages_time_was_up_failed_with_what_go_said() {
    let report = read_go_json(TIMED_OUT).unwrap();
    assert_eq!(outcomes(&report), [("shop/orders.TestShips", Failed)]);
    assert!(report.tests[0].message.starts_with(UNFINISHED));
    assert!(report.tests[0].message.contains("panic: test timed out after 1s"));
    assert!(report.broke_off.is_some());
}

#[test]
fn a_test_without_a_result_doesnt_pass_even_when_its_package_does() {
    // A test that ends the process with exit code 0 around Go's own check (C's exit): go says the package passed.
    let left = CACHED
        .replace(r#"{"Action":"pass","Package":"example.com/shop/stock","Test":"TestCounts","Elapsed":0.01}"#, "");
    let report = read_go_json(&left).unwrap();
    assert!(!report.passed() && report.broke_off.is_some());
    let benchmark = left.replace("TestCounts", "BenchmarkCounts");
    assert!(read_go_json(&benchmark).unwrap().passed(), "a benchmark has no result unless it fails or logs");
}

#[test]
fn a_package_that_doesnt_build_is_one_failed_test_with_the_compilers_lines() {
    let report = read_go_json(NOT_BUILT).unwrap();
    assert_eq!(outcomes(&report), [("shop/cart (whole file)", Failed), ("shop/orders (whole file)", Failed)]);
    assert_eq!(report.tests[0].message, "cart/cart_test.go:3:11: undefined: price");
    assert_eq!(report.tests[1].message, "db/db.go:8:2: undefined: open", "its import's");
    assert_eq!(report.broke_off.as_deref(), Some("shop/cart didn't build (and 1 more)"));
}

#[test]
fn before_go_1_24_the_compilers_lines_come_as_text() {
    let report = read_go_json(NOT_BUILT_IN_TEXT).unwrap();
    assert_eq!(outcomes(&report), [("shop/cart (whole file)", Failed), ("shop/orders (whole file)", Failed)]);
    assert_eq!(report.tests[0].message, "cart/cart_test.go:3:11: undefined: price");
    assert_eq!(report.tests[1].message, "shop/orders didn't build");
}

#[test]
fn a_package_that_fails_outside_its_tests_is_one_failed_test() {
    let failed = r#"{"Action":"start","Package":"shop/db"}
{"Action":"output","Package":"shop/db","Output":"panic: no "}
{"Action":"output","Package":"shop/db","Output":"database\n"}
{"Action":"output","Package":"shop/db","Output":"\n"}
{"Action":"output","Package":"shop/db","Output":"goroutine 1 [running]:\n"}
{"Action":"output","Package":"shop/db","Output":"shop/db.TestMain(0xc000092100)\n\t/src/shop/db/db_test.go:12 +0x1d\n"}
{"Action":"output","Package":"shop/db","Output":"FAIL\tshop/db\t0.005s\n"}
{"Action":"fail","Package":"shop/db","Elapsed":0.005}
"#;
    let report = read_go_json(failed).unwrap();
    assert_eq!(outcomes(&report), [("shop/db (whole file)", Failed)]);
    assert_eq!(report.tests[0].message, "panic: no database");
    assert!(report.tests[0].stack.contains("/src/shop/db/db_test.go:12"));
    assert_eq!(report.broke_off.as_deref(), Some("shop/db failed outside its tests"));
}

#[test]
fn lines_that_arent_events_are_passed_over() {
    let mixed = format!(
        "go: downloading example.com/money v1.2.0\n{{\"level\":\"info\"}}\n[1]\n\n{CACHED}exit status 1\n{{\"level\":\"info\"}}\n"
    );
    let report = read_go_json(&mixed).unwrap();
    assert!(report.passed() && report.tests.len() == 1);
}

#[test]
fn output_without_an_event_is_an_error_with_its_first_line() {
    let error = read_go_json("go: go.mod file not found in current directory\n").unwrap_err();
    assert_eq!(error, "no go test events: go: go.mod file not found in current directory");
    assert!(read_go_json("").is_err());
}

#[test]
fn a_test_run_twice_has_both_results() {
    let test = &CACHED[CACHED.find('\n').unwrap() + 1
        ..CACHED.find("{\"Action\":\"output\",\"Package\":\"example.com/shop/stock\",\"Output\":\"PASS").unwrap()];
    let failed = test.replace("\"pass\"", "\"fail\"");
    let report = read_go_json(&CACHED.replacen(test, &format!("{failed}{test}"), 1)).unwrap();
    assert_eq!(report.tests.iter().map(|test| test.outcome).collect::<Vec<_>>(), [Failed, Passed]);
}

#[test]
fn a_run_cut_off_anywhere_never_reads_as_passed() {
    never_passes_when_cut(CACHED, read_go_json);
    let two = format!("{CACHED}{}", &CART[..CART.find('\n').unwrap()]);
    for end in CACHED.len() + 1..two.len() {
        assert!(!read_go_json(&two[..end]).is_ok_and(|report| report.passed()), "halfway in the next package's event");
    }
    for sample in [CART, PANICKED, TIMED_OUT, NOT_BUILT, NOT_BUILT_IN_TEXT] {
        for (at, _) in sample.char_indices().step_by(7) {
            let _ = read_go_json(&sample[..at]);
            let _ = read_go_json(&sample[at..]);
        }
    }
}
