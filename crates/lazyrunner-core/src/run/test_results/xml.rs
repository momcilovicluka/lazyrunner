//! Results written as XML (TRX, JUnit), parsed: they come from outside, and the parser calls itself for each element in
//! another, so one nested far too deep would end lazyrunner with it.

use roxmltree::Document;

/// Elements in one another at most: the XML parser calls itself for each, and these files need a handful.
const DEEPEST: usize = 100;
/// What isn't an element, by how it starts and ends.
const ASIDES: [(&str, &str); 3] = [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>")];

/// The document; why it isn't one, or that it's nested too deep to be one.
pub fn parse(text: &str) -> Result<Document<'_>, String> {
    let text = text.trim_start_matches('\u{feff}');
    if too_deep(text) {
        return Err(format!("more than {DEEPEST} elements in one another"));
    }
    Document::parse(text).map_err(|error| error.to_string())
}

/// Whether the text's elements go deeper than the parser can follow without running out of stack.
fn too_deep(text: &str) -> bool {
    let mut depth = 0_usize;
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        let aside = ASIDES.iter().find(|(start, _)| rest.starts_with(start));
        let end = match aside {
            Some((_, end)) => rest.find(end).map(|at| at + end.len()),
            None => tag_length(rest),
        };
        let Some(end) = end else { return false }; // the parser stops here too
        let tag = &rest[..end];
        if aside.is_none() && tag.starts_with("</") {
            depth = depth.saturating_sub(1);
        } else if aside.is_none() && !tag.ends_with("/>") {
            depth += 1;
        }
        if depth > DEEPEST {
            return true;
        }
        rest = &rest[end..];
    }
    false
}

/// How long the tag at the start of the text is: to its `>`, not one in an attribute's value.
fn tag_length(text: &str) -> Option<usize> {
    let mut quote = None;
    for (at, byte) in text.bytes().enumerate() {
        match (quote, byte) {
            (None, b'>') => return Some(at + 1),
            (None, b'"' | b'\'') => quote = Some(byte),
            (Some(open), _) if open == byte => quote = None,
            _ => {}
        }
    }
    None
}
