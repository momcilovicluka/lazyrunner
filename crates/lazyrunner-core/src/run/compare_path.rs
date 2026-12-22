//! Paths into a JSON answer (#118): where two answers differ (`$.items[id=7].total`), and the profile's `compareIgnore`
//! patterns that say which differences don't count: `$.items[*].updatedAt`, `$.meta` (and all in it), `$..etag` (at any
//! depth), `$['odd.key']`, `$.items[0]`.

use std::fmt::Write as _;

/// A step into a JSON value: an object's key, an array's place, or its item with this id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Key(String),
    At(usize),
    Id(String, String),
}

/// `path` as it's shown.
pub fn written(path: &[Step]) -> String {
    let mut text = "$".to_string();
    for step in path {
        let _ = match step {
            Step::Key(key) if plain(key) => write!(text, ".{key}"),
            Step::Key(key) => write!(text, "['{key}']"),
            Step::At(at) => write!(text, "[{at}]"),
            Step::Id(field, id) => write!(text, "[{field}={id}]"),
        };
    }
    text
}

fn plain(key: &str) -> bool {
    !key.is_empty() && key.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '$' | '@'))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    /// This key, in any case.
    Key(String),
    At(usize),
    Any,
    /// Any steps, none too (`..`).
    Deep,
}

/// A `compareIgnore` path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    text: String,
    parts: Vec<Part>,
}

impl std::fmt::Display for Pattern {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl Pattern {
    /// Reads `text`; what's wrong with it when it isn't a path.
    pub fn parse(text: &str) -> Result<Self, String> {
        let wrong = |why: &str| format!("\"{text}\" {why}, e.g. $.items[*].updatedAt");
        let mut rest = text.trim().strip_prefix('$').ok_or_else(|| wrong("must start with $"))?;
        let mut parts = Vec::new();
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix('[') {
                let (part, after) =
                    bracket(after).ok_or_else(|| wrong("has a [ ] that isn't *, a number or a 'key'"))?;
                parts.push(part);
                rest = after;
                continue;
            }
            let mut after = rest.strip_prefix('.').ok_or_else(|| wrong("needs a . or a [ between its parts"))?;
            if let Some(deeper) = after.strip_prefix('.') {
                parts.push(Part::Deep);
                after = deeper;
                if after.starts_with('[') {
                    rest = after;
                    continue;
                }
            }
            let end = after.find(['.', '[']).unwrap_or(after.len());
            let (key, left) = after.split_at(end);
            if key.is_empty() {
                return Err(wrong("has a . with no key after it"));
            }
            parts.push(if key == "*" { Part::Any } else { Part::Key(key.to_string()) });
            rest = left;
        }
        if parts.is_empty() {
            return Err(wrong("names nothing: it would ignore the whole body"));
        }
        Ok(Self { text: text.trim().to_string(), parts })
    }

    /// Whether `path` is what it names, or in it.
    pub fn covers(&self, path: &[Step]) -> bool {
        covers(&self.parts, path)
    }
}

/// What's in a `[ ]`, and what follows it.
fn bracket(text: &str) -> Option<(Part, &str)> {
    for quote in ['\'', '"'] {
        if let Some(quoted) = text.strip_prefix(quote) {
            let (key, after) = quoted.split_once(quote)?;
            return Some((Part::Key(key.to_string()), after.strip_prefix(']')?));
        }
    }
    let (inside, after) = text.split_once(']')?;
    let part = if inside == "*" { Part::Any } else { Part::At(inside.parse().ok()?) };
    Some((part, after))
}

fn covers(parts: &[Part], path: &[Step]) -> bool {
    let Some((part, parts)) = parts.split_first() else { return true };
    if *part == Part::Deep {
        return (0..=path.len()).any(|skipped| covers(parts, &path[skipped..]));
    }
    let Some((step, path)) = path.split_first() else { return false };
    let fits = match (part, step) {
        (Part::Any, _) => true,
        (Part::Key(key), Step::Key(name)) => key.eq_ignore_ascii_case(name),
        (Part::At(at), Step::At(place)) => at == place,
        _ => false,
    };
    fits && covers(parts, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> Step {
        Step::Key(name.into())
    }

    #[test]
    fn a_pattern_covers_what_it_names_and_all_in_it() {
        let updated = [key("items"), Step::Id("id".into(), "7".into()), key("updatedAt")];
        let covers = |pattern: &str, path: &[Step]| Pattern::parse(pattern).unwrap().covers(path);
        assert!(covers("$.items[*].updatedAt", &updated));
        assert!(covers("$.items.*.UPDATEDAT", &updated), "in any case, and .* as [*]");
        assert!(covers("$.items", &updated) && covers("$..updatedAt", &updated) && covers("$..[*]", &updated));
        assert!(covers("$['items'][*][\"updatedAt\"]", &updated));
        assert!(covers("$.items[2]", &[key("items"), Step::At(2)]));
        assert!(!covers("$.items[2]", &[key("items"), Step::At(3)]));
        assert!(!covers("$.items[*].updatedAt.time", &updated), "it names something deeper");
        assert!(!covers("$.updatedAt", &updated));
        assert!(covers("$['odd.key']", &[key("odd.key")]));
    }

    #[test]
    fn a_text_that_isnt_a_path_says_why() {
        for (text, why) in [
            ("items", "must start with $"),
            ("$", "names nothing"),
            ("$items", "needs a . or a ["),
            ("$.items[x]", "has a [ ]"),
            ("$.items[*", "has a [ ]"),
            ("$.a.", "no key after it"),
            ("$..", "no key after it"),
        ] {
            let said = Pattern::parse(text).unwrap_err();
            assert!(said.contains(why), "{text}: {said}");
        }
    }

    #[test]
    fn a_path_is_written_as_its_read() {
        let path = [key("items"), Step::At(0), key("odd.key"), Step::Id("code".into(), "A1".into())];
        assert_eq!(written(&path), "$.items[0]['odd.key'][code=A1]");
        assert_eq!(written(&[]), "$");
    }
}
