//! What a Rust file's `use` declarations name, each path whole (`crate::cart::{rate, tax::Vat}` is two), as the file's
//! own module sees it: one in a `mod inner { … }` is told from there. Those only a `#[cfg(test)]` has are left out.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use super::plain::{Syntax, plain};
use crate::run::code::{Declared, Parsed, pattern};

pub const CRATE: &str = "crate";
pub const SELF: &str = "self";
pub const SUPER: &str = "super";
pub const BETWEEN: &str = "::";
/// How deep a `use`'s braces go, and how many names one path has: more is no code anyone wrote.
const DEEPEST: usize = 64;

/// The braces a place in the file is inside of.
#[derive(Default)]
struct Scope {
    /// Each open brace: whether it's a module's, and whether only the tests have it.
    braces: Vec<(bool, bool)>,
    modules: Vec<String>,
    tests: usize,
    /// What the next brace is of.
    module: Option<String>,
    is_test: bool,
}

impl Scope {
    fn open(&mut self) {
        let module = self.module.take();
        self.braces.push((module.is_some(), self.is_test));
        self.tests += usize::from(self.is_test);
        self.modules.extend(module);
        self.is_test = false;
    }

    fn close(&mut self) {
        let Some((is_module, is_test)) = self.braces.pop() else { return };
        self.tests -= usize::from(is_test);
        if is_module {
            self.modules.pop();
        }
    }
}

pub fn parse(text: &str) -> Parsed {
    static WORD: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r#"(?P<brace>[{};])|#\s*\[\s*(?P<test>cfg\s*\(\s*(?:all\s*\(\s*)?test\b)|#\s*\[\s*path\s*=\s*"(?P<path>[^"]*)"|\bmod\s+(?:r#)?(?P<module>\w+)|\buse\s(?P<uses>[^;]+)"#,
        )
    });
    let own = plain(text, Syntax::Rust);
    let mut scope = Scope::default();
    let mut path = None;
    let (mut imports, mut declared) = (BTreeSet::new(), Vec::new());
    for found in WORD.captures_iter(&own) {
        if let Some(at) = found.name("path") {
            // The plain text has no strings, the file has them in the same place.
            path = text.get(at.range()).map(str::to_string);
        } else if found.name("test").is_some() {
            scope.is_test = true;
        } else if let Some(module) = found.name("module") {
            scope.module = Some(module.as_str().to_string());
        } else if let Some(uses) = found.name("uses") {
            if scope.tests == 0 && !scope.is_test {
                let paths = paths(uses.as_str());
                let paths = paths.iter().filter(|path| !path.is_empty());
                imports.extend(paths.filter_map(|path| from_the_file(path, &scope.modules)));
            }
        } else if &found["brace"] == "{" {
            scope.open();
            path = None;
        } else if &found["brace"] == "}" {
            scope.close();
        } else {
            let module = scope.module.take().filter(|_| scope.modules.is_empty());
            let is_told = path.is_some() || scope.is_test;
            declared.extend(module.filter(|_| is_told).map(|name| Declared {
                name,
                path: path.take(),
                is_test: scope.is_test,
            }));
            (scope.is_test, path) = (false, None);
        }
    }
    Parsed { imports: imports.into_iter().map(|import| (import, false)).collect(), declared, ..Parsed::default() }
}

/// Every path a `use` names: `a::{b, c::{self, d as e}, f::*}` is a::b, a::c, a::c::d and a::f. One that starts with
/// `::` keeps it.
fn paths(uses: &str) -> Vec<String> {
    static PART: LazyLock<Regex> = LazyLock::new(|| pattern(r"::|[{},*]|(?:r#)?[\w]+"));
    let mut found = Vec::new();
    // The names so far, and how many were there at each open brace.
    let (mut names, mut open): (Vec<&str>, Vec<usize>) = (Vec::new(), Vec::new());
    let (mut is_outside, mut is_renamed, mut has_name) = (false, false, false);
    let whole =
        |names: &[&str], is_outside: bool| format!("{}{}", if is_outside { BETWEEN } else { "" }, names.join(BETWEEN));
    for part in PART.find_iter(uses) {
        match part.as_str() {
            "::" => is_outside |= names.is_empty(),
            "{" if open.len() < DEEPEST => {
                open.push(names.len());
                has_name = false;
            }
            "{" => return found,
            end @ ("," | "}") => {
                if has_name {
                    found.push(whole(&names, is_outside));
                }
                let kept = open.last().copied().unwrap_or(0);
                while names.len() > kept {
                    names.pop();
                }
                if end == "}" {
                    open.pop();
                }
                (has_name, is_renamed) = (false, false);
            }
            "as" => is_renamed = true,
            _ if is_renamed => {}
            "*" => has_name = true,
            // `{self}` is the module itself.
            SELF if !names.is_empty() && open.last() == Some(&names.len()) => has_name = true,
            name if names.len() < DEEPEST => {
                names.push(name.trim_start_matches("r#"));
                has_name = true;
            }
            _ => return found,
        }
    }
    if has_name {
        found.push(whole(&names, is_outside));
    }
    found
}

/// A path as the file's own module has it, from inside its `modules`: `super` there is the file's module. One that
/// names none of `crate`, `self` and `super` can only be another crate's (`::`) or that inner module's own.
fn from_the_file(path: &str, modules: &[String]) -> Option<String> {
    let names: Vec<&str> = path.split(BETWEEN).collect();
    if modules.is_empty() || path.starts_with(BETWEEN) || names[0] == CRATE {
        return Some(path.to_string());
    }
    let ups = names.iter().take_while(|name| **name == SUPER).count();
    let is_own = names[0] == SELF;
    if ups == 0 && !is_own {
        return Some(format!("{BETWEEN}{path}"));
    }
    let rest = &names[ups.max(usize::from(is_own))..];
    let inner = modules.len().checked_sub(ups);
    let start: Vec<&str> = match inner {
        Some(kept) => [SELF].into_iter().chain(modules[..kept].iter().map(String::as_str)).collect(),
        None => vec![SUPER; ups - modules.len()],
    };
    Some(start.iter().chain(rest).copied().collect::<Vec<_>>().join(BETWEEN))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uses(text: &str) -> Vec<String> {
        parse(text).imports.into_iter().map(|(import, _)| import).collect()
    }

    #[test]
    fn every_path_of_a_use_is_read_and_none_from_a_comment_or_a_text() {
        let text = "//! use a_comment;\n/* use b_comment; */\npub(crate) use crate::cart::{self, rate::Rate as R, tax::{Vat, old::*}};\nuse shop_money::round;\nuse ::serde::Serialize;\nuse super::r#type::X;\nconst TEXT: &str = r#\"\nuse a_text;\n\"#;\nfn f() { use self::inner::*; }";
        let expected = [
            "::serde::Serialize",
            "crate::cart",
            "crate::cart::rate::Rate",
            "crate::cart::tax::Vat",
            "crate::cart::tax::old",
            "self::inner",
            "shop_money::round",
            "super::type::X",
        ];
        assert_eq!(uses(text), expected);
    }

    #[test]
    fn a_use_in_an_inner_module_is_told_from_the_files_own() {
        let text = "mod inner { use super::rate; use super::super::tax; use self::x; use round; mod deep { use super::super::y; } }\nuse z;";
        assert_eq!(uses(text), ["::round", "self::inner::x", "self::rate", "self::y", "super::tax", "z"]);
    }

    #[test]
    fn what_only_the_tests_have_is_left_out_and_a_module_elsewhere_is_told() {
        let text = "use a;\n#[cfg(test)]\nuse b;\n#[cfg(test)]\nmod tests { use super::*; fn f() { use c; } }\nuse d;\n#[cfg(all(test, unix))]\nmod more;\n#[path = \"rate_tests.rs\"]\nmod rate;\nmod plain;";
        assert_eq!(uses(text), ["a", "d"]);
        let declared = |name: &str, path: Option<&str>, is_test| Declared {
            name: name.into(),
            path: path.map(str::to_string),
            is_test,
        };
        assert_eq!(
            parse(text).declared,
            [declared("more", None, true), declared("rate", Some("rate_tests.rs"), false)]
        );
    }

    #[test]
    fn a_use_no_one_wrote_is_no_crash() {
        let deep = format!("use {}a{};", "a::{".repeat(500), "}".repeat(500));
        assert!(uses(&deep).is_empty());
        for text in
            ["use ;", "use {};", "use }}}{{{;", "}}}} use a;", "use a", "mod", "#[path = \"x", "use ::;", "use *;"]
        {
            assert!(uses(text).len() <= 1, "{text}");
        }
    }
}
