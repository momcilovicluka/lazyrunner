//! Asking a command app's test tool for some of its tests by name (#91): from the names the results gave them
//! (`tests.test_cart.TestCart.test_adds`, `shop/cart.TestAdds`, `shop.cart::tests::adds`) to what the tool takes
//! (`tests/test_cart.py::TestCart::test_adds`, `^TestAdds$`, `--exact cart::tests::adds`; Maven and Gradle:
//! [`picked_java`]). Names it can't be asked
//! for give nothing, and all of the suite runs then: too much rather than too little.

use std::path::Path;

use super::picked_java;
use super::suites::{UNDER, WHOLE_FILE};
use crate::profile::tested::Format;

/// How a Go test function's name starts, after its package's.
const GO_TESTS: [&str; 4] = [".Test", ".Example", ".Fuzz", ".Benchmark"];
/// What's between a Rust test's modules, and between a pytest file, its class and its test.
const MODULES: &str = "::";
/// libtest: these names and no others that hold them.
const EXACT: &str = "--exact";
const PYTHON_FILE: &str = "py";

/// The arguments that ask for `names`, for tests whose files are in `folder`; `None` when some can't be asked for.
pub fn arguments(format: Format, names: &[String], folder: &Path) -> Option<Vec<String>> {
    match format {
        Format::Junit => names.iter().map(|name| pytest_node(name, folder)).collect(),
        Format::GoJson => go_pattern(names).map(|pattern| vec![pattern]),
        Format::Libtest => libtest_filters(names),
        Format::Surefire => picked_java::surefire(names),
        Format::Gradle => picked_java::gradle(names),
    }
}

/// The group a test's full name is in: what `c` in the test picker runs. A Rust test's modules (its program when it
/// has none), a Go test's package, a JUnit test's class.
pub fn class_of(format: Format, test: &str) -> Option<&str> {
    match format {
        Format::Junit => without_case(test).0.rsplit_once('.').map(|(class, _)| class),
        Format::GoJson => go_parts(test).map(|(package, _)| package),
        Format::Libtest => match test.rsplit_once(MODULES).filter(|_| !test.contains(' ')) {
            Some((modules, _)) => Some(modules),
            None => test.split_once('.').map(|(program, _)| program),
        },
        Format::Surefire | Format::Gradle => picked_java::class_of(test),
    }
}

/// A parameterised test's name and its case (`[1-2]`), which can hold anything.
fn without_case(name: &str) -> (&str, &str) {
    name.find('[').map_or((name, ""), |at| name.split_at(at))
}

/// pytest's name of a test, a class or a file of them: the longest start of the name that is a file, then the rest.
/// A folder of them by its own name.
fn pytest_node(name: &str, folder: &Path) -> Option<String> {
    let name = name.strip_suffix(WHOLE_FILE).or_else(|| name.strip_suffix(UNDER)).unwrap_or(name);
    let (name, case) = without_case(name);
    let parts: Vec<&str> = name.split('.').collect();
    let file = (1..=parts.len())
        .rev()
        .find(|&count| folder.join(parts[..count].join("/")).with_extension(PYTHON_FILE).is_file());
    let Some(count) = file else {
        let path = parts.join("/");
        return (case.is_empty() && folder.join(&path).is_dir()).then_some(path);
    };
    let file = format!("{}.{PYTHON_FILE}", parts[..count].join("/"));
    let inside = [file.as_str()].into_iter().chain(parts[count..].iter().copied()).collect::<Vec<_>>().join(MODULES);
    Some(inside + case)
}

/// A Go test's package and its own name (`TestTotals/two_items`).
fn go_parts(name: &str) -> Option<(&str, &str)> {
    let at = GO_TESTS.iter().filter_map(|start| name.find(start)).min()?;
    Some((&name[..at], &name[at + 1..]))
}

/// The `-run` pattern of these tests: a subtest's own (`^TestTotals$/^two_items$`) when it's the only one asked for,
/// else the functions they're in, with all of their subtests - the pattern can't tell which goes with which.
fn go_pattern(names: &[String]) -> Option<String> {
    let exactly = |name: &str| format!("^{}$", regex::escape(name));
    let tests: Vec<&str> = names.iter().map(|name| Some(go_parts(name)?.1)).collect::<Option<_>>()?;
    if let [test] = tests.as_slice() {
        return Some(test.split('/').map(exactly).collect::<Vec<_>>().join("/"));
    }
    let mut functions: Vec<String> =
        tests.iter().map(|test| regex::escape(test.split('/').next().unwrap_or_default())).collect();
    functions.sort();
    functions.dedup();
    Some(format!("^({})$", functions.join("|")))
}

/// The filters of these Rust tests, each without its program's name: exact ones, or - with a module among them -
/// ones that every test's name holding them passes, which takes too many rather than too few. A program's own tests
/// and a documentation test (its name has spaces, which cargo splits) can't be asked for.
fn libtest_filters(names: &[String]) -> Option<Vec<String>> {
    let modules = names.iter().any(|name| name.ends_with(UNDER));
    let filter = |name: &String| -> Option<String> {
        let (_, test) = name.split_once('.').filter(|_| !name.contains(' '))?;
        match test.strip_suffix(UNDER) {
            Some(module) => Some(format!("{module}{MODULES}")),
            None if test == &UNDER[1..] => None,
            None => Some(test.to_string()),
        }
    };
    let filters = names.iter().map(filter).collect::<Option<Vec<_>>>()?;
    Some(if modules { filters } else { [EXACT.to_string()].into_iter().chain(filters).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, write};

    fn asked(format: Format, names: &[&str], folder: &Path) -> Option<Vec<String>> {
        arguments(format, &names.iter().map(|name| name.to_string()).collect::<Vec<_>>(), folder)
    }

    fn joined(format: Format, names: &[&str]) -> Option<String> {
        asked(format, names, Path::new("nowhere")).map(|arguments| arguments.join(" "))
    }

    #[test]
    fn rust_tests_are_asked_for_by_their_exact_names_and_a_module_by_what_its_tests_start_with() {
        let rust = |names: &[&str]| joined(Format::Libtest, names);
        assert_eq!(rust(&["shop.cart::tests::adds"]).as_deref(), Some("--exact cart::tests::adds"));
        assert_eq!(
            rust(&["shop.cart::tests::adds", "orders.places"]).as_deref(),
            Some("--exact cart::tests::adds places")
        );
        assert_eq!(rust(&["shop.cart::tests.*"]).as_deref(), Some("cart::tests::"));
        assert_eq!(rust(&["shop.*"]), None, "a whole program");
        assert_eq!(rust(&["shop.cart::tests::adds", "shop (whole file)"]), None);
        assert_eq!(rust(&["shop.src/lib.rs - add (line 5)"]), None, "cargo splits a documentation test's name");
    }

    #[test]
    fn go_tests_are_asked_for_by_a_pattern_of_their_functions_and_one_subtest_by_its_own() {
        let go = |names: &[&str]| joined(Format::GoJson, names);
        assert_eq!(go(&["shop/cart.TestAdds"]).as_deref(), Some("^TestAdds$"));
        assert_eq!(go(&["shop/cart.TestTotals/two_items"]).as_deref(), Some("^TestTotals$/^two_items$"));
        assert_eq!(go(&["shop/cart.TestTotals/a+b"]).as_deref(), Some(r"^TestTotals$/^a\+b$"));
        let several =
            ["shop.example/cart.TestTotals", "shop.example/cart.TestTotals/two_items", "shop/tax.ExampleRate"];
        assert_eq!(go(&several).as_deref(), Some("^(ExampleRate|TestTotals)$"));
        assert_eq!(go(&["shop/cart.*"]), None, "a package");
        assert_eq!(go(&["shop/cart.TestAdds", "shop/tax (whole file)"]), None);
    }

    #[test]
    fn pytest_is_asked_by_the_file_a_name_starts_with_then_its_class_and_test() {
        let temp = TempDir::new("picked-pytest");
        write(temp.join("tests/test_cart.py"), "");
        write(temp.join("tests/unit/test_tax.py"), "");
        let node = |name: &str| asked(Format::Junit, &[name], temp.path()).map(|nodes| nodes.join(" "));
        assert_eq!(node("tests.test_cart.test_adds").as_deref(), Some("tests/test_cart.py::test_adds"));
        assert_eq!(
            node("tests.test_cart.TestCart.test_adds").as_deref(),
            Some("tests/test_cart.py::TestCart::test_adds")
        );
        let case = "tests.unit.test_tax.test_rate[0.5-a.b::c d]";
        assert_eq!(node(case).as_deref(), Some("tests/unit/test_tax.py::test_rate[0.5-a.b::c d]"));
        assert_eq!(node("tests.test_cart.TestCart.*").as_deref(), Some("tests/test_cart.py::TestCart"));
        assert_eq!(node("tests.test_cart.*").as_deref(), Some("tests/test_cart.py"));
        assert_eq!(node("tests.unit.*").as_deref(), Some("tests/unit"));
        assert_eq!(node("tests.test_cart (whole file)").as_deref(), Some("tests/test_cart.py"));
        assert_eq!(node("com.shop.CartTest.adds"), None, "another tool's");
        assert_eq!(asked(Format::Junit, &["tests.test_cart.test_adds", "x.y"], temp.path()), None, "not only some");
    }

    #[test]
    fn a_tests_group_is_its_modules_its_package_or_its_class() {
        let rust = |test| class_of(Format::Libtest, test);
        assert_eq!(rust("shop.cart::tests::adds"), Some("shop.cart::tests"));
        assert_eq!(rust("orders.places"), Some("orders"));
        assert_eq!(rust("shop.src/lib.rs - cart::add (line 5)"), Some("shop"));
        let go = |test| class_of(Format::GoJson, test);
        assert_eq!(go("shop.example/cart.TestTotals/v1.5"), Some("shop.example/cart"));
        assert_eq!(go("shop/cart (whole file)"), None);
        let junit = |test| class_of(Format::Junit, test);
        assert_eq!(junit("tests.test_cart.TestCart.test_adds[1.5-2]"), Some("tests.test_cart.TestCart"));
        assert_eq!(junit("test_adds"), None);
    }
}
