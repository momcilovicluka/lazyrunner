//! What `cargo test` (1.100, on Windows) printed for a made-up shop's crate, only its folders shortened - but for the
//! two samples that say they're written by hand.

use super::super::testing::{named, never_passes_when_cut, outcomes};
use super::*;
use Outcome::{Failed, Passed, Skipped};

/// `cargo test --no-fail-fast`: a library, an integration test and doc tests.
const WORKSPACE: &str = r#"   Compiling shop v0.1.0 (C:\shop)
    Finished `test` profile [unoptimized] target(s) in 1.26s
     Running unittests src\lib.rs (target\debug\build\shop/1073bef460a0dab7\out\shop-1073bef460a0dab7.exe)

running 8 tests
test cart::tests::later ... ignored
test cart::tests::adds ... ok
test cart::tests::stored ... ignored, needs the database
test cart::tests::reads_a_price ... FAILED
test cart::tests::refuses_an_empty_cart - should panic ... FAILED
test cart::tests::refuses_what_is_sold_out - should panic ... FAILED
test cart::tests::refuses_a_negative_price - should panic ... ok
test cart::tests::totals ... FAILED

failures:

---- cart::tests::reads_a_price stdout ----
Error: ParseIntError { kind: InvalidDigit }

---- cart::tests::refuses_an_empty_cart stdout ----
note: test did not panic as expected at src\lib.rs:53:12
---- cart::tests::refuses_what_is_sold_out stdout ----

thread 'cart::tests::refuses_what_is_sold_out' (14024) panicked at src\lib.rs:57:13:
no such item
note: panic did not contain expected string
      panic message: "no such item"
 expected substring: "sold out"
---- cart::tests::totals stdout ----
two items in the cart

thread 'cart::tests::totals' (27996) panicked at src\lib.rs:38:13:
assertion `left == right` failed: the total is off
  left: 3
 right: 2


failures:
    cart::tests::reads_a_price
    cart::tests::refuses_an_empty_cart
    cart::tests::refuses_what_is_sold_out
    cart::tests::totals

test result: FAILED. 2 passed; 4 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.25s

error: test failed, to rerun pass `--lib`
     Running tests\orders.rs (target\debug\build\shop/8b19e88f29b18b4a\out\orders-8b19e88f29b18b4a.exe)

running 1 test
test places_an_order ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.50s

   Doc-tests shop

running 4 tests
test src\lib.rs - add (line 17) - compile ... ok
test src\lib.rs - add (line 5) ... ok
test src\lib.rs - add (line 21) - should panic ... ok
test src\lib.rs - add (line 9) ... FAILED

failures:

---- src\lib.rs - add (line 9) stdout ----
Test executable failed (exit status: 101).

stderr:

thread 'main' (18484) panicked at C:\Temp\rustdoctestZvUmfS\doctest_bundle_2024.rs:30:1:
assertion `left == right` failed
  left: 3
 right: 4
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace



failures:
    src\lib.rs - add (line 9)

test result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 1 test
test src\lib.rs - add (line 13) - compile fail ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

all doctests ran in 2.12s; merged doctests compilation took 1.55s
error: doctest failed, to rerun pass `--doc`
error: 2 targets failed:
    `--lib`
    `--doc`
"#;

const PASSED: &str = r"    Finished `test` profile [unoptimized] target(s) in 0.04s
     Running tests\stock.rs (target\debug\build\shop/f2e467430eb6609e\out\stock-f2e467430eb6609e.exe)

running 3 tests
test a_counts_the_stock ... ok
test b_reserves_an_item ... ok
test c_ships_an_item ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
";

/// `cargo test --lib totals` with `RUST_BACKTRACE=1`.
const BACKTRACE: &str = r"     Running unittests src\lib.rs (target\debug\build\shop/1073bef460a0dab7\out\shop-1073bef460a0dab7.exe)

running 1 test
test cart::tests::totals ... FAILED

failures:

---- cart::tests::totals stdout ----
two items in the cart

thread 'cart::tests::totals' (27712) panicked at src\lib.rs:38:13:
assertion `left == right` failed: the total is off
  left: 3
 right: 2
stack backtrace:
   0: __rustc::rust_begin_unwind
   1: core::panicking::panic_fmt
   2: core::panicking::assert_failed_inner
   3: core::panicking::assert_failed::<i32, i32>
   4: shop::cart::tests::totals
note: Some details are omitted, run with `RUST_BACKTRACE=full` for a verbose backtrace.


failures:
    cart::tests::totals

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.01s

error: test failed, to rerun pass `--lib`
";

/// `-- --nocapture --test-threads=1`: the test's own output comes between its name and its result.
const NOT_CAPTURED: &str = r"     Running unittests src\lib.rs (target\debug\build\shop/1073bef460a0dab7\out\shop-1073bef460a0dab7.exe)

running 1 test
test cart::tests::totals ... two items in the cart

thread 'cart::tests::totals' (28104) panicked at src\lib.rs:38:13:
assertion `left == right` failed: the total is off
  left: 3
 right: 2
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
FAILED

failures:

failures:
    cart::tests::totals

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `--lib`
";

/// `--no-fail-fast -- --test-threads=1`, a test calling `std::process::exit(3)`.
const EXITED: &str = r"     Running tests\stock.rs (target\debug\build\shop/f2e467430eb6609e\out\stock-f2e467430eb6609e.exe)

running 3 tests
test a_counts_the_stock ... ok
test b_reserves_an_item ... error: test failed, to rerun pass `--test stock`

Caused by:
  process didn't exit successfully: `C:\shop\target\debug\build\shop/f2e467430eb6609e\out\stock-f2e467430eb6609e.exe --test-threads=1` (exit code: 3)
note: test exited abnormally; to see the full output pass --no-capture to the harness.
error: 1 target failed:
    `--test stock`
";

/// A test calling `std::process::exit(0)`: cargo takes the run for one that passed, and exits with 0.
const EXITED_WELL: &str = r"    Finished `test` profile [unoptimized] target(s) in 0.04s
     Running tests\stock.rs (target\debug\build\shop/f2e467430eb6609e\out\stock-f2e467430eb6609e.exe)

running 3 tests
";

const OVERFLOWED: &str = r"     Running tests\deep.rs (target\debug\build\shop/4632ef76c2f9ee95\out\deep-4632ef76c2f9ee95.exe)

running 1 test

thread 'walks_the_categories' (21304) has overflowed its stack
error: test failed, to rerun pass `--test deep`

Caused by:
  process didn't exit successfully: `C:\shop\target\debug\build\shop/4632ef76c2f9ee95\out\deep-4632ef76c2f9ee95.exe` (exit code: 0xc00000fd, STATUS_STACK_OVERFLOW)
note: test exited abnormally; to see the full output pass --no-capture to the harness.
";

const NOT_BUILT: &str = r#"   Compiling shop v0.1.0 (C:\shop)
error[E0425]: cannot find function `sum` in crate `shop`
 --> tests\orders.rs:3:22
  |
3 |     assert_eq!(shop::sum(2, 2), 4);
  |                      ^^^ not found in `shop`

For more information about this error, try `rustc --explain E0425`.
error: could not compile `shop` (test "orders") due to 1 previous error
"#;

/// `cargo test -q`.
const QUIET: &str = "
running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
";

#[test]
fn each_test_program_gives_its_tests_by_its_name_and_theirs() {
    let report = read_libtest(WORKSPACE).unwrap();
    let expected = [
        ("shop.cart::tests::later", Skipped),
        ("shop.cart::tests::adds", Passed),
        ("shop.cart::tests::stored", Skipped),
        ("shop.cart::tests::reads_a_price", Failed),
        ("shop.cart::tests::refuses_an_empty_cart", Failed),
        ("shop.cart::tests::refuses_what_is_sold_out", Failed),
        ("shop.cart::tests::refuses_a_negative_price", Passed),
        ("shop.cart::tests::totals", Failed),
        ("orders.places_an_order", Passed),
        (r"shop.src\lib.rs - add (line 17)", Passed),
        (r"shop.src\lib.rs - add (line 5)", Passed),
        (r"shop.src\lib.rs - add (line 21)", Passed),
        (r"shop.src\lib.rs - add (line 9)", Failed),
        (r"shop.src\lib.rs - add (line 13)", Passed),
    ];
    assert_eq!(outcomes(&report), expected);
    assert_eq!((report.seconds, &report.broke_off), (Some(0.75), &None), "every program got to its summary");
    assert_eq!(named(&report, "shop.cart::tests::stored").message, "needs the database");
}

#[test]
fn a_failed_test_says_what_its_panic_said_and_where_it_was() {
    let report = read_libtest(WORKSPACE).unwrap();
    let totals = named(&report, "shop.cart::tests::totals");
    assert_eq!(totals.message, "assertion `left == right` failed: the total is off\n  left: 3\n right: 2");
    assert_eq!(
        totals.stack, "thread 'cart::tests::totals' (27996) panicked at src\\lib.rs:38:13:\ntwo items in the cart",
        "its place first, then what it printed"
    );
    let price = named(&report, "shop.cart::tests::reads_a_price");
    assert_eq!((price.message.as_str(), price.stack.as_str()), ("Error: ParseIntError { kind: InvalidDigit }", ""));
}

#[test]
fn a_should_panic_test_that_failed_says_what_it_expected() {
    let report = read_libtest(WORKSPACE).unwrap();
    let empty = named(&report, "shop.cart::tests::refuses_an_empty_cart");
    assert_eq!(empty.message, r"note: test did not panic as expected at src\lib.rs:53:12");
    let sold_out = named(&report, "shop.cart::tests::refuses_what_is_sold_out");
    assert!(sold_out.message.starts_with("no such item\nnote: panic did not contain expected string"));
    assert!(sold_out.message.ends_with(r#"expected substring: "sold out""#));
    assert!(sold_out.stack.contains(r"src\lib.rs:57:13"));
}

#[test]
fn a_failed_doc_test_names_its_own_place_not_only_the_file_rustdoc_made_of_it() {
    let report = read_libtest(WORKSPACE).unwrap();
    let doc = named(&report, r"shop.src\lib.rs - add (line 9)");
    assert_eq!(doc.message, "assertion `left == right` failed\n  left: 3\n right: 4");
    assert_eq!(doc.stack.lines().next(), Some(r"src\lib.rs:9"));
    assert!(doc.stack.contains("Test executable failed (exit status: 101)."));
}

#[test]
fn a_backtrace_is_the_failures_stack_without_the_hints_about_it() {
    let report = read_libtest(BACKTRACE).unwrap();
    let totals = named(&report, "shop.cart::tests::totals");
    assert!(totals.message.ends_with("right: 2"), "{}", totals.message);
    assert!(totals.stack.contains("   4: shop::cart::tests::totals\n"), "{}", totals.stack);
    assert!(!totals.stack.contains("RUST_BACKTRACE"));
}

#[test]
fn a_test_whose_output_isnt_captured_keeps_its_result_and_its_panic() {
    let report = read_libtest(NOT_CAPTURED).unwrap();
    assert_eq!(outcomes(&report), [("shop.cart::tests::totals", Failed)]);
    assert!(report.tests[0].message.starts_with("assertion `left == right` failed: the total is off"));
    assert!(report.tests[0].stack.contains("two items in the cart"));
}

#[test]
fn a_panic_of_before_rust_1_73_keeps_its_place_in_its_message() {
    // Written by hand, from the older format.
    let old = "running 1 test\ntest totals ... FAILED\n\nfailures:\n\n---- totals stdout ----\nthread 'totals' panicked at 'assertion failed: `(left == right)`\n  left: `3`,\n right: `2`', src/lib.rs:20:9\nnote: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n\n\nfailures:\n    totals\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out\n";
    let report = read_libtest(old).unwrap();
    assert_eq!(outcomes(&report), [("totals", Failed)], "no program named: only the test");
    assert!(report.tests[0].message.ends_with("right: `2`', src/lib.rs:20:9"), "{}", report.tests[0].message);
    assert_eq!((report.tests[0].stack.as_str(), report.seconds), ("", None));
}

#[test]
fn a_test_program_that_ends_before_its_summary_didnt_pass() {
    let report = read_libtest(EXITED).unwrap();
    let expected =
        [("stock.a_counts_the_stock", Passed), ("stock.b_reserves_an_item", Failed), ("stock (whole file)", Failed)];
    assert_eq!(outcomes(&report), expected);
    assert_eq!(report.broke_off.as_deref(), Some("stock ended after 1 of its 3 tests (exit code: 3)"));
    assert_eq!(report.tests[1].message, UNFINISHED);
    assert!(report.tests[2].stack.contains("process didn't exit successfully"));

    let report = read_libtest(OVERFLOWED).unwrap();
    assert_eq!(outcomes(&report), [("deep (whole file)", Failed)]);
    assert!(report.tests[0].message.contains("STATUS_STACK_OVERFLOW"), "{}", report.tests[0].message);
    assert!(report.tests[0].stack.starts_with("thread 'walks_the_categories' (21304) has overflowed its stack"));
}

#[test]
fn a_test_that_exits_with_0_doesnt_make_its_run_one_that_passed() {
    let report = read_libtest(EXITED_WELL).unwrap();
    assert!(!report.passed());
    assert_eq!(report.broke_off.as_deref(), Some("stock ended after 0 of its 3 tests"));
}

#[test]
fn the_programs_after_a_crashed_one_are_read_too() {
    let report = read_libtest(&format!("{EXITED_WELL}{PASSED}")).unwrap();
    assert_eq!(report.tests.len(), 4);
    assert!(report.broke_off.is_some());
}

#[test]
fn a_program_that_couldnt_start_failed_and_one_with_its_own_harness_is_left_out() {
    // Written by hand: a program that printed nothing before cargo said it failed, and one that isn't libtest's.
    let started = "     Running benches/quotes.rs (target/debug/deps/quotes-0a1b2c3d4e5f6071)\nquotes: 12 ms\n";
    let failed = "     Running tests/tax.rs (target/debug/deps/tax-0a1b2c3d4e5f6071)\nerror: test failed, to rerun pass `--test tax`\n";
    let report = read_libtest(&format!("{started}{PASSED}")).unwrap();
    assert!(report.passed() && report.tests.len() == 3, "cargo went on: it passed");
    let report = read_libtest(&format!("{failed}{PASSED}")).unwrap();
    assert_eq!(outcomes(&report)[0], ("tax (whole file)", Failed));
    let report = read_libtest(&format!("{PASSED}{started}")).unwrap();
    assert!(!report.passed(), "nothing says how the last one ended");
}

#[test]
fn a_build_that_failed_is_an_error_with_its_place_not_an_empty_run() {
    let error = read_libtest(NOT_BUILT).unwrap_err();
    assert_eq!(
        error,
        r"it didn't build: error[E0425]: cannot find function `sum` in crate `shop` (tests\orders.rs:3:22)"
    );
    assert!(read_libtest("").is_err() && read_libtest("nothing of cargo's\n").is_err());
}

#[test]
fn a_run_without_its_tests_names_isnt_taken_for_an_empty_one() {
    let report = read_libtest(QUIET).unwrap();
    assert!(!report.passed() && report.tests.is_empty());
    let none = "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";
    assert!(read_libtest(none).unwrap().passed(), "a crate without tests");
}

#[test]
fn a_programs_name_that_comes_a_line_late_is_still_its_own() {
    // cargo says it on stderr, the program's lines come on stdout.
    let late = PASSED.replace("Running tests", "Moved").replace("running 3 tests\n", "running 3 tests\n     Running tests\\stock.rs (target\\debug\\build\\shop/f2e467430eb6609e\\out\\stock-f2e467430eb6609e.exe)\n");
    let report = read_libtest(&late).unwrap();
    assert!(report.passed());
    assert_eq!(report.tests[0].name, "stock.a_counts_the_stock");
}

#[test]
fn a_failed_tests_own_output_isnt_taken_for_the_runs() {
    let nested = BACKTRACE.replace(
        "two items in the cart",
        "running 9 tests\ntest inner ... ok\n---- inner stdout ----\ntest result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out",
    );
    let report = read_libtest(&(nested + "error: 1 target failed:\n    `--lib`\n")).unwrap();
    assert_eq!(outcomes(&report), [("shop.cart::tests::totals", Failed)]);
    assert!(report.broke_off.is_none(), "{:?}", report.broke_off);
}

#[test]
fn colours_dont_hide_the_results() {
    let colored =
        PASSED.replace("... ok", "... \u{1b}[32mok\u{1b}[m").replace("result: ok", "result: \u{1b}[32mok\u{1b}[m");
    assert_eq!(read_libtest(&colored).unwrap().tests.len(), 3);
    assert!(read_libtest(&colored).unwrap().passed());
}

#[test]
fn a_run_cut_off_anywhere_never_reads_as_passed() {
    let (counted, _) = PASSED.split_once("; finished").unwrap(); // from there on, every result is known
    never_passes_when_cut(counted, read_libtest);
    for (end, _) in WORKSPACE.char_indices().step_by(7) {
        let _ = read_libtest(&WORKSPACE[..end]);
        let _ = read_libtest(&WORKSPACE[end..]);
    }
}

#[test]
fn cargo_that_stops_at_the_first_failed_program_didnt_run_the_rest() {
    let failed = "     Running unittests src/lib.rs (target/debug/deps/shop-1073bef460a0dab7)\n\nrunning 1 test\ntest totals ... FAILED\n\nfailures:\n\nfailures:\n    totals\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\nerror: test failed, to rerun pass `--lib`\n";
    let stopped = read_libtest(failed).unwrap();
    assert_eq!(outcomes(&stopped), [("shop.totals", Failed)]);
    assert!(stopped.broke_off.is_some_and(|why| why.contains("--no-fail-fast")));
    let whole = read_libtest(&format!("{failed}error: 1 target failed:\n    `--lib`\n")).unwrap();
    assert_eq!(whole.broke_off, None, "it ran them all");
}
