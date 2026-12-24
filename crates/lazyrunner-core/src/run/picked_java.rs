//! Asking Maven and Gradle for some of a Java or Kotlin app's tests by name (#108): from the names their results gave
//! them to `-Dtest=com.shop.CartTest#adds+totals` and `--tests com.shop.CartTest.adds`. What a name doesn't say - a
//! `@DisplayName`, one case of a parameterised test - is asked for by its method, or by its class: too much rather
//! than too little.

use std::sync::LazyLock;

use regex::Regex;

use super::suites::{UNDER, WHOLE_FILE};

/// Gradle's option for a test, once for each.
const GRADLE_TESTS: &str = "--tests";
/// What's between a class and one in it.
const INNER: char = '$';

/// A method as the results name it: `adds`, `adds(int, int)[1]`, `adds{int}[1]` (Surefire 2), `adds[0]` (JUnit 4).
static METHOD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<name>[^(\[{]*[^(\[{\s])(?P<types>\([^()]*\)|\{[^{}]*\})?(?P<case>\[.*\])?$")
        .expect("a valid pattern")
});
/// The types a method takes, and not what a `@DisplayName` has in brackets (`rounds (up, 0.5)`).
static TYPES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[({](?:[A-Za-z_$][\w$.<>\[\]? ]*(?:, ?|[)}]))*[)}]?$").expect("a valid pattern"));

/// What a name asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked<'a> {
    /// A class with those in it.
    Class(&'a str),
    /// What's in a package.
    Package(&'a str),
    /// A class's test, as the results name it.
    Test(&'a str, &'a str),
}

fn asked(name: &str) -> Option<Asked<'_>> {
    if let Some(all) = name.strip_suffix(WHOLE_FILE).or_else(|| name.strip_suffix(UNDER)) {
        return Some(if is_class(all) { Asked::Class(all) } else { Asked::Package(all) });
    }
    let class = class_of(name)?;
    Some(Asked::Test(class, &name[class.len() + 1..]))
}

fn starts_a_class(part: &str) -> bool {
    part.starts_with(char::is_uppercase) && part.chars().all(|c| c.is_alphanumeric() || c == '_' || c == INNER)
}

fn is_class(name: &str) -> bool {
    name.split('.').any(starts_a_class)
}

/// The class a test's full name is in: a package's parts start small and a class's name doesn't, as Java has it - a
/// test's own name can hold anything, a full stop too. Without such a name, what's before the last one.
pub fn class_of(name: &str) -> Option<&str> {
    let mut end = 0;
    for part in name.split('.') {
        end += part.len();
        if starts_a_class(part) {
            return (end < name.len()).then(|| &name[..end]);
        }
        end += 1;
    }
    let plain = name.find(['(', '[', '{', ' ']).unwrap_or(name.len());
    name[..plain].rsplit_once('.').map(|(class, _)| class)
}

/// The name of a method and whether it's one with types (`adds()`), as the results name it.
fn method(test: &str) -> Option<(&str, bool, bool)> {
    let found = METHOD.captures(test)?;
    let types = found.name("types").map(|types| types.as_str());
    if types.is_some_and(|types| !TYPES.is_match(types)) {
        return None;
    }
    Some((found.name("name")?.as_str(), types.is_some(), found.name("case").is_some()))
}

/// A name with what a command line or a pattern reads otherwise replaced: each such character by `any`.
fn safe(name: &str, kept: &str, any: char) -> String {
    let same = |c: char| c.is_ascii_alphanumeric() || c == '_' || kept.contains(c);
    // Java counts a character outside its first 65,536 as two.
    name.chars().flat_map(|c| if same(c) { vec![c] } else { vec![any; c.len_utf16()] }).collect()
}

/// Surefire's patterns of these tests, joined with commas by `-Dtest={tests}`: `com.shop.CartTest#adds+totals`, a
/// class (`com.shop.CartTest`), a package (`com/shop/**`). A class's nested ones are asked for beside it, as an older
/// Surefire reports their tests as the outer class's.
pub fn surefire(names: &[String]) -> Option<Vec<String>> {
    let mut patterns: Vec<String> = Vec::new();
    let mut classes: Vec<(&str, Vec<String>)> = Vec::new();
    for name in names {
        match asked(name)? {
            Asked::Class(class) => add_whole(&mut patterns, class),
            Asked::Package(package) => {
                add_whole(&mut patterns, package);
                add(&mut patterns, format!("{}/**", package.replace('.', "/")));
            }
            Asked::Test(class, test) => match surefire_methods(test) {
                None => add_whole(&mut patterns, class),
                Some(methods) => match classes.iter_mut().find(|(known, _)| *known == class) {
                    Some((_, known)) => methods.into_iter().for_each(|method| add(known, method)),
                    None => classes.push((class, methods)),
                },
            },
        }
    }
    classes.retain(|(class, _)| !patterns.iter().any(|known| known == class));
    for (class, methods) in classes {
        let methods = methods.join("+");
        patterns.push(format!("{class}#{methods}"));
        if !class.contains(INNER) {
            patterns.push(format!("{class}{INNER}*#{methods}"));
        }
    }
    Some(patterns)
}

/// Surefire names a test by its method, a Kotlin one's with its spaces; `None` for a case that says only its number.
fn surefire_methods(test: &str) -> Option<Vec<String>> {
    if test.starts_with(['[', '{']) || test.is_empty() {
        return None;
    }
    let (name, types, case) = method(test).unwrap_or((test, false, false));
    let name = safe(name, "$", '?');
    // JUnit 4's provider goes by the name with its case, JUnit 5's by the method's.
    let cases = (case && !types).then(|| format!("{name}[*]"));
    Some([name].into_iter().chain(cases).collect())
}

/// Gradle's patterns of these tests, each after its option. Its results have a test's display name, which is its
/// method's with its types (`adds()`) unless it has one of its own: then its class is asked for.
pub fn gradle(names: &[String]) -> Option<Vec<String>> {
    let mut patterns: Vec<String> = Vec::new();
    for name in names {
        let pattern = match asked(name)? {
            Asked::Class(class) => class.to_string(),
            Asked::Package(package) => format!("{package}.*"),
            Asked::Test(class, test) => match method(test).filter(|(_, types, _)| *types) {
                Some((name, ..)) => format!("{class}.{}", safe(name, "$ -", '*')),
                None => class.to_string(),
            },
        };
        add(&mut patterns, pattern);
    }
    Some(patterns.into_iter().flat_map(|pattern| [GRADLE_TESTS.to_string(), pattern]).collect())
}

/// A class, and those in it.
fn add_whole(patterns: &mut Vec<String>, class: &str) {
    add(patterns, class.to_string());
    add(patterns, format!("{class}{INNER}*"));
}

fn add(patterns: &mut Vec<String>, pattern: String) {
    if !patterns.contains(&pattern) {
        patterns.push(pattern);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(tool: fn(&[String]) -> Option<Vec<String>>, names: &[&str], between: &str) -> String {
        tool(&names.iter().map(|name| name.to_string()).collect::<Vec<_>>()).unwrap().join(between)
    }

    fn maven(names: &[&str]) -> String {
        ask(surefire, names, ",")
    }

    fn by_gradle(names: &[&str]) -> String {
        ask(gradle, names, " ")
    }

    #[test]
    fn maven_is_asked_for_a_classes_methods_at_once_and_for_those_of_the_classes_in_it() {
        assert_eq!(maven(&["com.shop.CartTest.adds"]), "com.shop.CartTest#adds,com.shop.CartTest$*#adds");
        assert_eq!(
            maven(&["com.shop.CartTest.adds", "com.shop.TaxTest.rate", "com.shop.CartTest.totals"]),
            "com.shop.CartTest#adds+totals,com.shop.CartTest$*#adds+totals,com.shop.TaxTest#rate,com.shop.TaxTest$*#rate"
        );
        assert_eq!(maven(&["com.shop.CartTest$WhenEmpty.adds"]), "com.shop.CartTest$WhenEmpty#adds");
    }

    #[test]
    fn a_parameterised_tests_cases_are_asked_for_by_their_method() {
        let adds = "com.shop.CartTest#adds,com.shop.CartTest$*#adds";
        assert_eq!(maven(&["com.shop.CartTest.adds(int, int)[1]", "com.shop.CartTest.adds(int, int)[2]"]), adds);
        assert_eq!(maven(&["com.shop.CartTest.adds{int, int}[1]"]), adds);
        assert_eq!(maven(&["CartTest$A.adds[1: a+b, (c)]"]), "CartTest$A#adds+adds[*]", "JUnit 4's");
        assert_eq!(maven(&["CartTest$A.[1] 1, 2"]), "CartTest$A,CartTest$A$*", "it doesn't say which method");
    }

    #[test]
    fn what_maven_reads_otherwise_in_a_kotlin_name_is_any_character() {
        assert_eq!(maven(&["CartTest$A.adds 1 + 1, twice (fast)"]), "CartTest$A#adds?1???1??twice??fast?");
        assert_eq!(maven(&["CartTest$A.größe"]), "CartTest$A#gr??e", "a console's code page has no say");
        assert_eq!(maven(&["CartTest$A.ships 📦"]), "CartTest$A#ships???", "two of Java's characters");
    }

    #[test]
    fn a_class_or_a_package_is_asked_for_whole() {
        assert_eq!(maven(&["com.shop.CartTest.*"]), "com.shop.CartTest,com.shop.CartTest$*");
        assert_eq!(
            maven(&["com.shop.CartTest.adds", "com.shop.CartTest (whole file)"]),
            "com.shop.CartTest,com.shop.CartTest$*",
            "its methods are in it"
        );
        assert_eq!(maven(&["com.shop.*"]), "com.shop,com.shop$*,com/shop/**");
        assert_eq!(by_gradle(&["com.shop.CartTest.*", "com.shop.*"]), "--tests com.shop.CartTest --tests com.shop.*");
        assert_eq!(by_gradle(&["com.shop.DbTest (whole file)"]), "--tests com.shop.DbTest");
    }

    #[test]
    fn gradle_is_asked_for_each_test_by_its_method_when_its_name_is_the_methods() {
        assert_eq!(
            by_gradle(&["com.shop.CartTest.adds()", "com.shop.CartTest$WhenEmpty.totals(Cart, List<Item>)"]),
            "--tests com.shop.CartTest.adds --tests com.shop.CartTest$WhenEmpty.totals"
        );
        assert_eq!(by_gradle(&["CartTest.adds two items, twice()"]), "--tests CartTest.adds two items* twice");
    }

    #[test]
    fn gradle_is_asked_for_the_class_when_a_test_is_named_otherwise() {
        for name in ["[1] 1, 2", "adds two items", "rounds (up, 0.5)", "v1.5 works", "repetition 1 of 3", "adds"] {
            assert_eq!(by_gradle(&[&format!("com.shop.CartTest.{name}")]), "--tests com.shop.CartTest", "{name}");
        }
        let cases = ["com.shop.CartTest.[1] 1, 2", "com.shop.CartTest.[2] 3, 4"];
        assert_eq!(by_gradle(&cases), "--tests com.shop.CartTest", "once");
    }

    #[test]
    fn a_tests_class_is_up_to_the_first_name_that_isnt_a_packages() {
        assert_eq!(class_of("com.shop.CartTest$WhenEmpty.v1.5 works"), Some("com.shop.CartTest$WhenEmpty"));
        assert_eq!(class_of("com.shop.CartTest.[1] a.b"), Some("com.shop.CartTest"));
        assert_eq!(class_of("com.shop.cart_test.adds(a.B)"), Some("com.shop.cart_test"), "a small class's name");
        assert_eq!((class_of("com.shop.CartTest"), class_of("adds")), (None, None));
    }
}
