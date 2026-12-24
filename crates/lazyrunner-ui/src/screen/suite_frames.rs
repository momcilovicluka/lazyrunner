//! A failed test's stack in the tests view: a .NET, jest or vitest test's own frames alone, and a command app's
//! (Python, Go, Rust, Java: #91) with its libraries' frames dimmed, as its column has them.

use lazyrunner_core::links::{self, Target};
use lazyrunner_core::run::suites::Runner;

use super::theme::C;

/// Stack frames of the test framework and the runtime: shown only when a stack has nothing else.
const FRAMEWORK: [&str; 7] =
    ["at System.", "at Microsoft.", "at Xunit.", "at NUnit.", "at Castle.", "at Moq.", "node_modules"];

/// Whose a line of a stack is, the most worth showing first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Whose {
    /// A place in the app's own code.
    OwnPlace,
    Own,
    Library,
}

/// At most `most` lines of a test's stack, each with its colour.
pub fn shown<'a>(runner: &Runner, stack: &'a str, most: usize) -> Vec<(&'a str, C)> {
    if runner.command().is_none() {
        return own_frames(stack).into_iter().take(most).map(|frame| (frame, C::DarkGray)).collect();
    }
    let lines: Vec<(&str, Whose)> = whose(stack);
    let mut best: Vec<usize> = (0..lines.len()).collect();
    best.sort_by_key(|&at| (lines[at].1, at));
    best.truncate(most);
    best.sort_unstable();
    let color = |whose| if whose == Whose::Library { C::DarkGray } else { C::Gray };
    best.into_iter().map(|at| (lines[at].0, color(lines[at].1))).collect()
}

/// The stack's lines, and whose each is: a frame's file is in its own line, or in the one after its function (Go,
/// Rust) or its code (pytest).
fn whose(stack: &str) -> Vec<(&str, Whose)> {
    let mut after = Whose::Own;
    let mut lines: Vec<(&str, Whose)> = stack
        .lines()
        .rev()
        .filter(|line| !line.trim().is_empty())
        .map(|line| match place(line) {
            Some(whose) => {
                after = if whose == Whose::Library { whose } else { Whose::Own };
                (line, whose)
            }
            None => (line, after),
        })
        .collect();
    lines.reverse();
    lines
}

/// Whose code a line names a place in.
fn place(line: &str) -> Option<Whose> {
    if links::library_frame(line, None) {
        return Some(Whose::Library);
    }
    links::find(line).into_iter().find_map(|link| match link.target {
        Target::File { path, .. } if links::is_library(&path) => Some(Whose::Library),
        Target::File { .. } => Some(Whose::OwnPlace),
        Target::Url(_) => None,
    })
}

/// The test's own stack frames; the framework's and the runtime's only when there is nothing else.
fn own_frames(stack: &str) -> Vec<&str> {
    let frames: Vec<&str> = stack.lines().filter(|line| !line.trim().is_empty()).collect();
    let own: Vec<&str> = frames
        .iter()
        .copied()
        .filter(|frame| {
            !FRAMEWORK.iter().any(|framework| frame.trim_start().starts_with(framework) || frame.contains(framework))
        })
        .collect();
    if own.is_empty() { frames } else { own }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colors(stack: &str) -> Vec<(&str, bool)> {
        whose(stack).into_iter().map(|(line, whose)| (line.trim(), whose == Whose::Library)).collect()
    }

    #[test]
    fn a_dotnet_stack_shows_the_tests_own_frames() {
        let stack = "at Xunit.Assert.Equal()\nat Shop.Tests.CartTests.Totals() in C:\\src\\CartTests.cs:line 42\nat System.Threading.Run()";
        assert_eq!(own_frames(stack), ["at Shop.Tests.CartTests.Totals() in C:\\src\\CartTests.cs:line 42"]);
        assert_eq!(own_frames("at System.A()\nat System.B()").len(), 2, "nothing else: all of them");
    }

    #[test]
    fn a_library_s_frame_is_dimmed_with_the_function_or_code_before_its_place() {
        let rust = "   0: std::panicking::begin_panic\n             at /rustc/abc/library/std/src/panicking.rs:689:5\n   1: shop::cart::tests::totals\n             at ./src/lib.rs:38:13";
        assert_eq!(colors(rust).iter().map(|(_, library)| *library).collect::<Vec<_>>(), [true, true, false, false]);
        let go = "goroutine 7 [running]:\ntesting.tRunner(0x1)\n\t/usr/local/go/src/testing/testing.go:1690 +0xf4\nshop/cart.TestQuote(0x2)\n\t/work/shop/cart/cart_test.go:41 +0x39";
        assert_eq!(
            colors(go)[2..],
            [
                ("/usr/local/go/src/testing/testing.go:1690 +0xf4", true),
                ("shop/cart.TestQuote(0x2)", false),
                ("/work/shop/cart/cart_test.go:41 +0x39", false),
            ]
        );
        let pytest = "    def get(url):\n>       raise Refused(url)\n\n.venv/lib/python3.13/site-packages/http/api.py:73: Refused\n    def test_quote():\n\ntests/test_cart.py:12: in test_quote";
        assert_eq!(
            colors(pytest).iter().map(|(_, library)| *library).collect::<Vec<_>>(),
            [true, true, true, false, false]
        );
    }

    #[test]
    fn the_apps_own_places_are_kept_when_a_stack_is_long() {
        let lines = whose("a\nb\nc\nsrc/lib.rs:3:1\n/rustc/x/library/core/src/ops.rs:1:1");
        assert!(lines[3].1 == Whose::OwnPlace && lines[4].1 == Whose::Library && lines[0].1 == Whose::Own);
    }
}
