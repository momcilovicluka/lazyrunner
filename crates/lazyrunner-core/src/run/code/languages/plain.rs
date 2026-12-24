//! A source file with its comments and what its strings say blanked out: what looks like an import in either isn't one.
//! Each blanked byte is a space and the lines stay, so a place in the plain text is the same place in the file.

/// How a language writes its comments and strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Syntax {
    Python,
    Go,
    Rust,
    Java,
    Kotlin,
}

const TRIPLE: &[u8] = b"\"\"\"";
const TRIPLE_SINGLE: &[u8] = b"'''";

/// A comment or a string, by its bytes: how long it is, and how many of them open and close it (those stay).
struct Quoted {
    length: usize,
    open: usize,
    close: usize,
}

impl Quoted {
    fn comment(length: usize) -> Option<Self> {
        Some(Self { length, open: 0, close: 0 })
    }
}

pub fn plain(text: &str, syntax: Syntax) -> String {
    let bytes = text.as_bytes();
    let mut out = bytes.to_vec();
    let mut at = 0;
    while at < bytes.len() {
        let Some(quoted) = quoted(&bytes[at..], syntax, in_a_name(&bytes[..at])) else {
            at += 1;
            continue;
        };
        let end = at + quoted.length;
        for byte in &mut out[at + quoted.open..end - quoted.close] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
        at = end;
    }
    String::from_utf8(out).unwrap_or_default()
}

/// Whether what comes after `before` is still a name's: not when it's only a string's own `b` or `c` (`br"…"`).
fn in_a_name(before: &[u8]) -> bool {
    let named = |byte: Option<&u8>| byte.is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
    match before {
        [rest @ .., b'b' | b'c'] => named(rest.last()),
        _ => named(before.last()),
    }
}

/// The comment or string `rest` starts with.
fn quoted(rest: &[u8], syntax: Syntax, in_a_name: bool) -> Option<Quoted> {
    let line = || rest.iter().position(|&byte| byte == b'\n').unwrap_or(rest.len());
    match (syntax, rest[0]) {
        (Syntax::Python, b'#') => Quoted::comment(line()),
        (Syntax::Python, _) if rest.starts_with(TRIPLE) => Some(until(rest, TRIPLE, true)),
        (Syntax::Python, _) if rest.starts_with(TRIPLE_SINGLE) => Some(until(rest, TRIPLE_SINGLE, true)),
        (Syntax::Python, quote @ (b'"' | b'\'')) => Some(on_a_line(rest, quote)),
        (Syntax::Python, _) => None,
        (_, b'/') if rest.starts_with(b"//") => Quoted::comment(line()),
        (_, b'/') if rest.starts_with(b"/*") => Quoted::comment(block(rest, syntax)),
        (Syntax::Go, b'`') => Some(until(rest, b"`", false)),
        (Syntax::Java | Syntax::Kotlin, b'"') if rest.starts_with(TRIPLE) => {
            Some(until(rest, TRIPLE, syntax == Syntax::Java))
        }
        (Syntax::Rust, b'r') if !in_a_name => raw(rest),
        (Syntax::Rust, b'"') => Some(until(rest, b"\"", true)),
        (_, b'"') => Some(on_a_line(rest, b'"')),
        (_, b'\'') => character(rest),
        _ => None,
    }
}

/// A block comment's length; Rust's and Kotlin's can have others in them.
fn block(rest: &[u8], syntax: Syntax) -> usize {
    let nests = matches!(syntax, Syntax::Rust | Syntax::Kotlin);
    let (mut at, mut open) = (2, 1);
    while at < rest.len() {
        if rest[at..].starts_with(b"*/") {
            at += 2;
            open -= 1;
            if open == 0 {
                return at;
            }
        } else if nests && rest[at..].starts_with(b"/*") {
            at += 2;
            open += 1;
        } else {
            at += 1;
        }
    }
    rest.len()
}

/// A string that starts and ends with `quote`, over as many lines as it takes.
fn until(rest: &[u8], quote: &[u8], escapes: bool) -> Quoted {
    let mut at = quote.len();
    while at < rest.len() {
        if escapes && rest[at] == b'\\' {
            at += 2;
        } else if rest[at..].starts_with(quote) {
            return Quoted { length: at + quote.len(), open: quote.len(), close: quote.len() };
        } else {
            at += 1;
        }
    }
    Quoted { length: rest.len(), open: quote.len(), close: 0 }
}

/// A string that ends on its line, or goes on after a `\` at its end.
fn on_a_line(rest: &[u8], quote: u8) -> Quoted {
    let mut at = 1;
    while at < rest.len() {
        match rest[at] {
            b'\\' if rest[at + 1..].starts_with(b"\r\n") => at += 3,
            b'\\' => at += 2,
            b'\n' => return Quoted { length: at, open: 1, close: 0 },
            byte if byte == quote => return Quoted { length: at + 1, open: 1, close: 1 },
            _ => at += 1,
        }
    }
    Quoted { length: rest.len(), open: 1, close: 0 }
}

/// Rust's `r"…"` and `r#"…"#`; not `r#type`.
fn raw(rest: &[u8]) -> Option<Quoted> {
    let hashes = rest[1..].iter().take_while(|&&byte| byte == b'#').count();
    if rest.get(1 + hashes) != Some(&b'"') {
        return None;
    }
    let open = hashes + 2;
    let mut close = vec![b'"'];
    close.extend(std::iter::repeat_n(b'#', hashes));
    let mut at = open;
    while at < rest.len() {
        if rest[at] == b'"' && rest[at..].starts_with(&close) {
            return Some(Quoted { length: at + close.len(), open, close: close.len() });
        }
        at += 1;
    }
    Some(Quoted { length: rest.len(), open, close: 0 })
}

/// A character (`'"'`, `'\n'`); not a Rust lifetime (`'a`).
fn character(rest: &[u8]) -> Option<Quoted> {
    if rest.get(1) == Some(&b'\\') {
        return Some(on_a_line(rest, b'\''));
    }
    let width = match *rest.get(1)? {
        first if first < 0x80 => 1,
        first if first < 0xE0 => 2,
        first if first < 0xF0 => 3,
        _ => 4,
    };
    (rest.get(1 + width) == Some(&b'\'')).then_some(Quoted { length: width + 2, open: 1, close: 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn squeezed(text: &str, syntax: Syntax) -> String {
        let plain = plain(text, syntax);
        assert_eq!(plain.len(), text.len(), "each place stays");
        plain.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn python_docstrings_strings_and_comments_are_blank() {
        let text = "\"\"\"import a\nimport b\n\"\"\"\nimport c # import d\nx = 'import e\\'' + r\"import f\"\n'''é import g'''";
        assert_eq!(squeezed(text, Syntax::Python), "\"\"\" \"\"\" import c x = ' ' + r\" \" ''' '''");
        assert_eq!(squeezed("x = 'open\nimport a", Syntax::Python), "x = ' import a", "a quote ends with its line");
        assert_eq!(squeezed("x = 'a\\\r\nimport b'\r\nimport c", Syntax::Python), "x = ' ' import c", "or goes on");
    }

    #[test]
    fn rust_raw_strings_nested_comments_characters_and_lifetimes() {
        let text =
            "/* a /* b */ use c; */ use d; let q = '\"'; fn e<'a>(f: &'a str) {} r#\"use g;\"# br\"use h;\\\" r#type";
        let expected = "use d; let q = ' '; fn e<'a>(f: &'a str) {} r#\" \"# br\" \" r#type";
        assert_eq!(squeezed(text, Syntax::Rust), expected);
        assert_eq!(squeezed("let a = \"one\nuse b;\n\"; use c;", Syntax::Rust), "let a = \" \"; use c;");
    }

    #[test]
    fn go_java_and_kotlin_keep_their_quotes() {
        assert_eq!(squeezed("import \"a/b\" // x\nvar c = `import \"d\"`", Syntax::Go), "import \" \" var c = ` `");
        let java = "/* import a; */ String b = \"\"\"\n import c;\n\"\"\"; import d;";
        assert_eq!(squeezed(java, Syntax::Java), "String b = \"\"\" \"\"\"; import d;");
        assert_eq!(squeezed("/* a /* b */ import c */ import d", Syntax::Kotlin), "import d");
    }

    #[test]
    fn a_text_that_ends_in_the_middle_of_anything_is_read_to_its_end() {
        let syntaxes = [Syntax::Python, Syntax::Go, Syntax::Rust, Syntax::Java, Syntax::Kotlin];
        for text in
            ["\"", "\"\\", "'", "'\\", "'é", "/*", "/* /*", "\"\"\"", "\"\"\"\\", "'''", "r#\"", "r#", "r", "`", "/"]
        {
            for syntax in syntaxes {
                assert_eq!(plain(text, syntax).len(), text.len(), "{text} in {syntax:?}");
            }
        }
    }
}
