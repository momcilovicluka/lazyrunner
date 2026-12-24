//! Links in output: URLs, and places in files - a build error's `Orders.cs(12,5)`, a .NET stack frame's
//! `in C:\src\Orders.cs:line 42`, a node, jest, Go or Rust frame's `src/cart.ts:12:5`, and a command app's own
//! frames (its `frames` pattern) - so a click can open them: a URL in the browser, a file at its line in the editor
//! (`"editor"`).

use std::collections::VecDeque;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::run::tools::find_on_path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Url(String),
    File { path: String, line: Option<u32>, column: Option<u32> },
}

/// A link in a line: its bytes `start..end`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub start: usize,
    pub end: usize,
    pub target: Target,
}

/// Folders a file name is never looked for in: build output, packages, tools' own.
const SKIPPED: [&str; 9] = [".git", "node_modules", "bin", "obj", "dist", "target", ".vs", ".idea", ".angular"];
/// How many folder entries a search for a bare file name reads at most (a click must not hang on a huge tree).
const SEARCH_BUDGET: usize = 20_000;
/// Lines longer than this aren't looked through for links (minified output, base64).
const LONGEST_SCANNED: usize = 2_000;
/// The files a link may name: source, markup, styles, data and text - never anything the system would run.
const EXTENSIONS: &str = "cs|fs|vb|cshtml|razor|xaml|csproj|props|targets|ts|tsx|js|jsx|mjs|cjs|vue|svelte|css|scss|less|html|json|xml|yml|yaml|md|sql|txt|config|log|py|pyi|go|rs|java|kt|kts|scala|rb|php|swift|dart|ex|exs|erl|lua|c|h|cc|cpp|hpp|toml|gradle|ini|cfg";
const KOTLIN: &str = "kt";
/// Source files the system would run, not open, when there's no editor to open them in.
pub const RUNNABLE: [&str; 6] = ["py", "rb", "php", "lua", "exs", "erl"];

fn pattern(regex: &str) -> Regex {
    Regex::new(regex).expect("a valid pattern")
}

static URL: LazyLock<Regex> = LazyLock::new(|| pattern(r#"https?://[^\s<>"'`]+"#));
/// `Orders.cs(12,5)` and `C:\src\Orders.cs(12)`: MSBuild's errors and warnings.
static PARENS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r"(?P<path>(?:[A-Za-z]:)?[\w.\-\\/]+\.(?i:{EXTENSIONS}))\((?P<line>\d+)(?:,(?P<column>\d+))?\)"))
});
/// `in C:\src\Orders.cs:line 42`: a .NET stack frame (its path may have spaces).
static DOTNET_FRAME: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r"\bin (?P<path>(?:[A-Za-z]:)?[^:*?<>|\r\n]+?\.(?i:{EXTENSIONS})):line (?P<line>\d+)"))
});
/// `src/cart.ts:12:5`: node, jest, vite, eslint and tsc's places.
static COLONS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r"(?P<path>(?:[A-Za-z]:)?[\w.\-\\/@]+\.(?i:{EXTENSIONS})):(?P<line>\d+)(?::(?P<column>\d+))?"))
});

/// The links in `text`, in order, none overlapping (a URL first, then the earliest place in a file).
pub fn find(text: &str) -> Vec<Link> {
    find_with(text, None)
}

/// The links in `text`, an app's own `frames` pattern (its `file`, `line` and `col` groups) first among the places.
/// Where a stack frame's file is a library's, not the app's own: site-packages, Python's and Go's own sources, Go's
/// module cache, the cargo registry, Rust's standard library.
const LIBRARY_PATHS: [&str; 12] = [
    "site-packages",
    "dist-packages",
    "<frozen ",
    "/lib/python",
    "/go/src/",
    "\\go\\src\\",
    "/pkg/mod/",
    "\\pkg\\mod\\",
    ".cargo/registry",
    ".cargo\\registry",
    "/rustc/",
    ".rustup",
];

/// A JVM frame's class: `at com.shop.Pricing.quote(` (after a module, `app//`, `java.base/`), its package the
/// lowercase parts before the class.
static JVM_CLASS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bat\s+(?:[\w.$@-]+/+)?((?:[a-z_][\w]*\.)+)[A-Z_$][\w$]*").expect("a valid pattern"));
/// A JVM frame in a library: the JDK's, Kotlin's, Scala's, Spring's, Quarkus', Netty's, Apache's...
static JVM_LIBRARY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*at\s+(?:[\w.$@-]+/+)?(java|javax|jakarta|jdk|sun|com\.sun|kotlin|kotlinx|scala|groovy|org\.springframework|io\.quarkus|io\.vertx|io\.netty|io\.smallrye|org\.apache|org\.hibernate|org\.junit|junit|org\.opentest4j|org\.testng|org\.assertj|org\.hamcrest|org\.mockito|(?:worker\.)?org\.gradle|com\.fasterxml|reactor)\.",
    )
    .expect("a valid pattern")
});

/// A JVM frame's file as a path from its package (`com/shop/Pricing.java`): the frame names only the file.
fn jvm_path(frame: &str, file: &str) -> Option<String> {
    if file.contains(['/', '\\']) {
        return None;
    }
    let package = JVM_CLASS.captures(frame)?.get(1)?.as_str().trim_end_matches('.').replace('.', "/");
    Some(format!("{package}/{file}"))
}

/// Whether a stack frame's file is a library's (dimmed, the app's own frames bright).
pub fn is_library(path: &str) -> bool {
    let path = path.to_lowercase();
    let windows_python = path.contains("\\lib\\") && path.contains("python");
    windows_python || LIBRARY_PATHS.iter().any(|library| path.contains(library))
}

/// Whether a line is a stack frame (by `frames`) in a library's file.
pub fn library_frame(text: &str, frames: Option<&Regex>) -> bool {
    if JVM_LIBRARY.is_match(text) {
        return true;
    }
    let file = frames
        .and_then(|frames| frames.captures(text))
        .and_then(|found| found.name("file").map(|file| file.as_str().to_string()));
    file.is_some_and(|file| is_library(&file))
}

pub fn find_with(text: &str, frames: Option<&Regex>) -> Vec<Link> {
    if text.len() > LONGEST_SCANNED {
        return Vec::new();
    }
    let mut links: Vec<Link> = Vec::new();
    if text.contains("://") {
        links.extend(URL.find_iter(text).filter_map(|found| {
            let trimmed = trim_url(found.as_str());
            let host = trimmed.split_once("://").map_or("", |(_, rest)| rest);
            (!host.is_empty()).then(|| Link {
                start: found.start(),
                end: found.start() + trimmed.len(),
                target: Target::Url(trimmed.into()),
            })
        }));
    }
    for found in frames.into_iter().flat_map(|frames| frames.captures_iter(text)) {
        let (Some(whole), Some(path)) = (found.get(0), found.name("file")) else { continue };
        let file = path.as_str().trim();
        if !openable(file) || links.iter().any(|link| path.start() < link.end && whole.end() > link.start) {
            continue;
        }
        let number = |name| found.name(name).and_then(|value| value.as_str().parse().ok());
        let file = jvm_path(whole.as_str(), file).unwrap_or_else(|| file.to_string());
        let target = Target::File { path: file, line: number("line"), column: number("col") };
        links.push(Link { start: path.start(), end: whole.end(), target });
    }
    if !(text.contains('.') && (text.contains('(') || text.contains(':'))) {
        return links;
    }
    for (regex, frame) in [(&*DOTNET_FRAME, true), (&*PARENS, false), (&*COLONS, false)] {
        for found in regex.captures_iter(text) {
            let (Some(whole), Some(path)) = (found.get(0), found.name("path")) else { continue };
            let start = if frame { path.start() } else { whole.start() };
            let path = path.as_str().trim();
            if !openable(path) || links.iter().any(|link| start < link.end && whole.end() > link.start) {
                continue;
            }
            let number = |name| found.name(name).and_then(|value| value.as_str().parse().ok());
            let target = Target::File { path: path.into(), line: number("line"), column: number("column") };
            links.push(Link { start, end: whole.end(), target });
        }
    }
    links.sort_by_key(|link| link.start);
    links
}

/// A URL without the punctuation after it; a closing bracket stays when the URL opened one.
fn trim_url(url: &str) -> &str {
    let mut url = url.trim_end_matches(['.', ',', ';', ':', ']', '}', '\'', '"']);
    while url.ends_with(')') && url.matches('(').count() < url.matches(')').count() {
        url = url[..url.len() - 1].trim_end_matches(['.', ',', ';', ':']);
    }
    url
}

/// Whether a link may name this file: one with an extension in `EXTENSIONS` (never one the system would run), and
/// not on another machine (looking at a `\\server` path makes Windows sign in to it).
pub fn openable(path: &str) -> bool {
    if path.starts_with("\\\\") || path.starts_with("//") {
        return false;
    }
    let extension = Path::new(path).extension().and_then(|extension| extension.to_str()).unwrap_or_default();
    EXTENSIONS.split('|').any(|known| known.eq_ignore_ascii_case(extension))
}

/// Where a file a link names is: as given when absolute, else under `root`; a bare name (a build error shows only
/// the file's) is looked for under `root`, outside build output and packages. A Kotlin file's folders can leave out
/// the start of its package, so it's also looked for with less and less of it.
pub fn resolve(root: &Path, path: &str) -> Option<PathBuf> {
    if !openable(path) {
        return None;
    }
    let given = Path::new(path);
    if given.is_absolute() {
        return given.is_file().then(|| given.to_path_buf());
    }
    let joined = root.join(given);
    if joined.is_file() {
        return Some(joined);
    }
    if given.components().any(|part| matches!(part, Component::ParentDir | Component::Prefix(_))) {
        return None; // never the end of a path under the root
    }
    let wanted: Vec<_> = given.components().collect();
    let kotlin = given.extension().is_some_and(|extension| extension.eq_ignore_ascii_case(KOTLIN));
    let shortest = if kotlin { wanted.len() } else { 1 };
    (0..shortest).find_map(|left_out| search(root, &wanted[left_out..]))
}

/// The first file under `root` whose path ends with `wanted`: breadth first, not into links (junctions, symlinks),
/// build output, packages or other checkouts, and only so far.
fn search(root: &Path, wanted: &[Component<'_>]) -> Option<PathBuf> {
    let mut budget = SEARCH_BUDGET;
    let mut folders = VecDeque::from([root.to_path_buf()]);
    while let Some(folder) = folders.pop_front() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            if budget == 0 {
                return None;
            }
            budget -= 1;
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_dir() {
                let skipped = SKIPPED.iter().any(|skipped| entry.file_name().eq_ignore_ascii_case(skipped));
                if !skipped && !crate::run::tools::another_checkout(&path) {
                    folders.push_back(path);
                }
            } else if kind.is_file()
                && path
                    .components()
                    .rev()
                    .zip(wanted.iter().rev())
                    .all(|(have, want)| have.as_os_str().eq_ignore_ascii_case(want.as_os_str()))
            {
                return Some(path);
            }
        }
    }
    None
}

/// How the `"editor"` setting opens a file at a line: the program and its arguments; `None` is the default app.
/// `auto` (the default) is VS Code when it is on PATH, else Rider, else the default app; `code`, `rider` and
/// `default` pick one; anything else is a command with `{file}`, `{line}` and `{column}` in it.
pub fn editor_command(
    editor: &str,
    file: &Path,
    line: Option<u32>,
    column: Option<u32>,
) -> Option<(PathBuf, Vec<String>)> {
    let file_text = file.display().to_string();
    let (line, column) = (line.unwrap_or(1), column.unwrap_or(1));
    let code = || find_on_path("code").map(|code| (code, vec!["-g".into(), format!("{file_text}:{line}:{column}")]));
    let rider = || {
        find_on_path("rider").or_else(|| find_on_path("rider64")).map(|rider| {
            (rider, vec!["--line".into(), line.to_string(), "--column".into(), column.to_string(), file_text.clone()])
        })
    };
    match editor.trim() {
        "" | "auto" => code().or_else(rider),
        "code" => code(),
        "rider" => rider(),
        "default" => None,
        template => {
            let mut words = template.split_whitespace().map(|word| {
                word.replace("{file}", &file_text)
                    .replace("{line}", &line.to_string())
                    .replace("{column}", &column.to_string())
            });
            let program = words.next()?;
            let program = find_on_path(&program).unwrap_or_else(|| PathBuf::from(program));
            Some((program, words.collect()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, write};

    #[test]
    fn a_jvm_frame_links_its_file_by_its_package_and_a_librarys_is_dimmed() {
        let java =
            Regex::new(r"\bat [\w$./<>@-]+\((?P<file>[\w$-]+\.(?:java|kt|kts|scala|groovy)):(?P<line>\d+)\)").unwrap();
        let own = "\tat com.shop.pricing.Pricing.quote(Pricing.java:42)";
        let found = find_with(own, Some(&java));
        let expected = Target::File { path: "com/shop/pricing/Pricing.java".into(), line: Some(42), column: None };
        assert_eq!(found.first().map(|link| &link.target), Some(&expected), "{found:?}");
        let inner = find_with("\tat app//com.shop.Pricing$Rules.lambda$apply$0(Pricing.kt:7)", Some(&java));
        assert!(matches!(&inner[0].target, Target::File { path, .. } if path == "com/shop/Pricing.kt"), "{inner:?}");
        assert!(!library_frame(own, Some(&java)));
        assert!(library_frame("\tat java.base/java.lang.Thread.run(Thread.java:1583)", Some(&java)));
        assert!(library_frame(
            "\tat org.springframework.web.servlet.FrameworkServlet.service(FrameworkServlet.java:885)",
            None
        ));
        assert!(library_frame("\tat jdk.internal.reflect.DirectMethodHandleAccessor.invoke(Unknown Source)", None));
    }

    #[test]
    fn a_librarys_frame_is_told_from_the_apps_own() {
        let python = Regex::new(r#"File "(?P<file>[^"]+)", line (?P<line>\d+)"#).unwrap();
        let own = r#"  File "C:\work\shop\app\api.py", line 12, in handler"#;
        let theirs = r#"  File "C:\work\shop\.venv\Lib\site-packages\starlette\routing.py", line 74, in app"#;
        let stdlib = r#"  File "C:\Python312\Lib\asyncio\runners.py", line 118, in run"#;
        assert!(!library_frame(own, Some(&python)));
        assert!(library_frame(theirs, Some(&python)) && library_frame(stdlib, Some(&python)));
        let go = Regex::new(r"(?P<file>(?:[A-Za-z]:)?[^\s:]+\.go):(?P<line>\d+)").unwrap();
        assert!(library_frame("\tC:/Program Files/Go/src/runtime/panic.go:770 +0x132", Some(&go)));
        assert!(library_frame("\t/home/me/go/pkg/mod/github.com/gin-gonic/gin@v1.9.1/context.go:174", Some(&go)));
        assert!(!library_frame("\t/src/api/handler.go:42 +0x1d", Some(&go)));
        assert!(is_library(
            "/home/me/.cargo/registry/src/index.crates.io-6f17d22bba15001f/tokio-1.40.0/src/runtime.rs"
        ));
        assert!(!library_frame("nothing to see", Some(&go)) && !library_frame(own, None));
    }

    fn targets(text: &str) -> Vec<(String, Target)> {
        find(text).into_iter().map(|link| (text[link.start..link.end].to_string(), link.target)).collect()
    }

    fn file(path: &str, line: u32, column: Option<u32>) -> Target {
        Target::File { path: path.into(), line: Some(line), column }
    }

    #[test]
    fn a_command_apps_frames_and_other_languages_places_are_links() {
        let python = Regex::new(r#"File "(?P<file>[^"]+)", line (?P<line>\d+)"#).unwrap();
        let text = r#"  File "app/api.py", line 12, in handler"#;
        let found: Vec<Target> = find_with(text, Some(&python)).into_iter().map(|link| link.target).collect();
        assert_eq!(found, [file("app/api.py", 12, None)]);
        assert_eq!(
            targets("  --> src/main.rs:42:5"),
            [("src/main.rs:42:5".to_string(), file("src/main.rs", 42, Some(5)))]
        );
        assert_eq!(targets("\t/src/api/handler.go:42 +0x1d")[0].1, file("/src/api/handler.go", 42, None));
    }

    #[test]
    fn urls_and_places_in_files_are_found() {
        assert_eq!(
            targets("  ➜  Local:   http://localhost:47301/."),
            [("http://localhost:47301/".into(), Target::Url("http://localhost:47301/".into()))]
        );
        assert_eq!(
            targets("Orders.cs(12,5): error CS1002: ; expected"),
            [("Orders.cs(12,5)".into(), file("Orders.cs", 12, Some(5)))]
        );
        assert_eq!(
            targets(r"   at Shop.Orders.Checkout.Pay() in C:\src\shop app\Orders\Checkout.cs:line 42"),
            [(
                r"C:\src\shop app\Orders\Checkout.cs:line 42".into(),
                file(r"C:\src\shop app\Orders\Checkout.cs", 42, None)
            )]
        );
        assert_eq!(
            targets("    at Object.<anonymous> (src/cart/cart.test.ts:18:7)"),
            [("src/cart/cart.test.ts:18:7".into(), file("src/cart/cart.test.ts", 18, Some(7)))]
        );
        assert!(targets("info: Now listening on: localhost:47201 (12 ms)").is_empty());
    }

    #[test]
    fn nothing_that_runs_and_nothing_on_another_machine_is_a_link() {
        assert!(targets(r"   at X.Y() in C:\Users\me\Downloads\payload.exe:line 1").is_empty());
        assert!(targets("build.cmd(1): error").is_empty());
        assert!(
            targets(r"\\evil\share\cart.ts:1:1")
                .iter()
                .all(|(_, target)| !matches!(target, Target::File { path, .. } if path.starts_with("\\\\")))
        );
        assert!(targets("Thread.Sleep(1000); Retry.Attempt(3)").is_empty());
        assert!(!openable("tools/run.bat") && !openable(r"\\server\share\a.cs") && openable("src/App.tsx"));
        assert_eq!(resolve(Path::new("."), r"..\..\x.cs"), None);
    }

    #[test]
    fn a_url_keeps_its_own_brackets() {
        assert_eq!(
            targets("see https://en.wikipedia.org/wiki/Rust_(programming_language)."),
            [(
                "https://en.wikipedia.org/wiki/Rust_(programming_language)".into(),
                Target::Url("https://en.wikipedia.org/wiki/Rust_(programming_language)".into())
            )]
        );
        assert_eq!(targets("(at http://localhost:47201/)")[0].0, "http://localhost:47201/");
        assert!(targets("bare http://. here").is_empty());
    }

    #[test]
    fn a_url_with_a_file_in_it_is_one_link() {
        let found = targets("GET http://localhost:47301/src/main.ts:12 404");
        assert_eq!(found.len(), 1);
        assert!(matches!(found[0].1, Target::Url(_)));
    }

    #[test]
    fn a_bare_file_name_is_found_in_the_project_but_not_in_build_output() {
        let dir = TempDir::new("links-resolve");
        write(dir.join("services/Orders/bin/Debug/Orders.cs"), "");
        write(dir.join("services/Orders/Checkout.cs"), "");
        write(dir.join("web/src/cart/cart.ts"), "");
        assert_eq!(resolve(dir.path(), "Checkout.cs"), Some(dir.join("services/Orders/Checkout.cs")));
        assert_eq!(resolve(dir.path(), "src/cart/cart.ts"), Some(dir.join("web/src/cart/cart.ts")));
        assert_eq!(resolve(dir.path(), "Orders.cs"), None, "only in bin");
        assert_eq!(resolve(dir.path(), "Missing.cs"), None);
    }

    #[test]
    fn a_kotlin_file_is_found_without_the_start_of_its_package_and_a_java_one_isnt() {
        let dir = TempDir::new("links-kotlin");
        write(dir.join("src/test/kotlin/tax/RateTest.kt"), "");
        write(dir.join("src/test/kotlin/RateTest.kt"), "");
        write(dir.join("src/test/java/tax/TaxTest.java"), "");
        let found = resolve(dir.path(), "com/shop/tax/RateTest.kt");
        assert_eq!(found, Some(dir.join("src/test/kotlin/tax/RateTest.kt")), "as much of it as there is");
        assert_eq!(resolve(dir.path(), "com/shop/RateTest.kt"), Some(dir.join("src/test/kotlin/RateTest.kt")));
        assert_eq!(resolve(dir.path(), "com/shop/tax/TaxTest.java"), None);
    }

    #[test]
    fn a_frame_of_a_test_library_is_a_librarys_and_a_tests_own_isnt() {
        for library in [
            "org.junit.jupiter.api.Assertions.fail(Assertions.java:1)",
            "org.gradle.api.X.run(X.java:2)",
            "worker.org.gradle.process.Y.main(Y.java:3)",
            "org.assertj.core.api.Z.isTrue(Z.java:4)",
            "junit.framework.A.b(A.java:5)",
        ] {
            assert!(library_frame(&format!("\tat {library}"), None), "{library}");
        }
        assert!(!library_frame("\tat com.shop.CartTest$WhenEmpty.adds(CartTest.java:21)", None));
    }

    #[test]
    fn the_editor_opens_the_file_at_its_line() {
        let file = Path::new("/work/shop/Orders.cs");
        let (program, args) = editor_command("notepad++ -n{line} {file}", file, Some(12), Some(5)).unwrap();
        assert!(program.to_string_lossy().contains("notepad++"));
        assert_eq!(args, ["-n12", "/work/shop/Orders.cs"]);
        assert_eq!(editor_command("default", file, Some(12), None), None);
    }
}
