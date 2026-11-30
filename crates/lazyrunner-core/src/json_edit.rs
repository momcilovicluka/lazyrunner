//! Changing one value in a JSON file's text and nothing else (#114): a profile written by hand keeps its order, its
//! indentation, its line endings and every other value as it was, so its diff is just the change. The text is read
//! into where each value starts and ends; a change replaces, adds or removes one span, and a new value is written in
//! the file's own style - its indent unit, its line ending, and an array's items on one line when its others are.

use serde_json::Value;

/// A new object is written on one line when it's at most this long and its values are plain.
const COMPACT_MOST: usize = 120;
/// The indent unit when the file shows none.
const INDENT: &str = "  ";

/// Where a value is in the text, and what's in it.
#[derive(Debug)]
enum Node {
    Object { start: usize, end: usize, members: Vec<(String, Node)> },
    Array { start: usize, end: usize, items: Vec<Node> },
    Plain { start: usize, end: usize },
}

impl Node {
    fn span(&self) -> (usize, usize) {
        match self {
            Self::Object { start, end, .. } | Self::Array { start, end, .. } | Self::Plain { start, end } => {
                (*start, *end)
            }
        }
    }

    fn member(&self, key: &str) -> Option<&Node> {
        match self {
            Self::Object { members, .. } => members.iter().find(|(name, _)| name == key).map(|(_, node)| node),
            _ => None,
        }
    }
}

/// A small reader that notes where each value is.
struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
        if self.text[self.at..].starts_with('\u{feff}') {
            self.at += '\u{feff}'.len_utf8();
            self.space();
        }
    }

    fn fail<T>(&self, what: &str) -> Result<T, String> {
        Err(format!("{what} at byte {}", self.at))
    }

    fn expect(&mut self, byte: u8) -> Result<(), String> {
        self.space();
        if self.peek() != Some(byte) {
            return self.fail(&format!("expected '{}'", byte as char));
        }
        self.at += 1;
        Ok(())
    }

    fn string(&mut self) -> Result<String, String> {
        let start = self.at;
        self.expect(b'"')?;
        loop {
            match self.peek() {
                None => return self.fail("an unfinished string"),
                Some(b'\\') => self.at += 2,
                Some(b'"') => {
                    self.at += 1;
                    break;
                }
                Some(_) => self.at += 1,
            }
        }
        serde_json::from_str(&self.text[start..self.at]).map_err(|error| error.to_string())
    }

    fn value(&mut self) -> Result<Node, String> {
        self.space();
        let start = self.at;
        match self.peek() {
            Some(b'{') => {
                self.at += 1;
                let mut members = Vec::new();
                self.space();
                if self.peek() == Some(b'}') {
                    self.at += 1;
                    return Ok(Node::Object { start, end: self.at, members });
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    self.expect(b':')?;
                    members.push((key, self.value()?));
                    self.space();
                    match self.peek() {
                        Some(b',') => self.at += 1,
                        Some(b'}') => {
                            self.at += 1;
                            return Ok(Node::Object { start, end: self.at, members });
                        }
                        _ => return self.fail("expected ',' or '}'"),
                    }
                }
            }
            Some(b'[') => {
                self.at += 1;
                let mut items = Vec::new();
                self.space();
                if self.peek() == Some(b']') {
                    self.at += 1;
                    return Ok(Node::Array { start, end: self.at, items });
                }
                loop {
                    items.push(self.value()?);
                    self.space();
                    match self.peek() {
                        Some(b',') => self.at += 1,
                        Some(b']') => {
                            self.at += 1;
                            return Ok(Node::Array { start, end: self.at, items });
                        }
                        _ => return self.fail("expected ',' or ']'"),
                    }
                }
            }
            Some(b'"') => {
                self.string()?;
                Ok(Node::Plain { start, end: self.at })
            }
            Some(_) => {
                while self.peek().is_some_and(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(&byte)) {
                    self.at += 1;
                }
                if self.at == start {
                    return self.fail("expected a value");
                }
                Ok(Node::Plain { start, end: self.at })
            }
            None => self.fail("expected a value"),
        }
    }
}

fn read(text: &str) -> Result<Node, String> {
    let mut reader = Reader { text, at: 0 };
    let root = reader.value()?;
    reader.space();
    if reader.at != text.len() {
        return reader.fail("more after the value");
    }
    Ok(root)
}

/// How the file is written: its line ending and its indent unit.
struct Style {
    eol: &'static str,
    unit: String,
}

fn style(text: &str) -> Style {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let unit = text
        .lines()
        .map(|line| &line[..line.len() - line.trim_start_matches([' ', '\t']).len()])
        .find(|indent| !indent.is_empty())
        .map_or_else(
            || INDENT.to_string(),
            |indent| if indent.starts_with('\t') { "\t".into() } else { indent.into() },
        );
    Style { eol, unit }
}

/// The whitespace a line starts with, for the line `at` is on.
fn line_indent(text: &str, at: usize) -> &str {
    let start = text[..at].rfind('\n').map_or(0, |found| found + 1);
    let line = &text[start..];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// How an object is written on one line: `{ "a": 1 }` or `{"a":1}`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OneLine {
    Spaced,
    Tight,
}

fn plain(value: &Value) -> bool {
    match value {
        Value::Object(_) => false,
        Value::Array(items) => items.iter().all(|item| !item.is_object() && !item.is_array()),
        _ => true,
    }
}

fn one_line(value: &Value, how: OneLine) -> String {
    let text = |value: &Value| value.to_string();
    match (value, how) {
        (Value::Object(members), OneLine::Spaced) if members.is_empty() => "{}".into(),
        (Value::Object(members), OneLine::Spaced) => {
            let inner: Vec<String> = members
                .iter()
                .map(|(key, value)| format!("{}: {}", text(&Value::from(key.as_str())), one_line(value, how)))
                .collect();
            format!("{{ {} }}", inner.join(", "))
        }
        (Value::Array(items), OneLine::Spaced) => {
            let inner: Vec<String> = items.iter().map(|item| one_line(item, how)).collect();
            format!("[{}]", inner.join(", "))
        }
        _ => text(value),
    }
}

/// A value as the file would have it, its first line where it's put and its others indented from `indent`: an
/// object with plain values on one line when it's short (`how`, or as `force` says), else one member a line.
fn render(value: &Value, indent: &str, style: &Style, force: Option<Option<OneLine>>) -> String {
    let inner = format!("{indent}{}", style.unit);
    match value {
        Value::Object(members) if !members.is_empty() => {
            let compact = one_line(value, OneLine::Spaced);
            let fits = members.values().all(plain) && compact.len() <= COMPACT_MOST;
            match force {
                Some(Some(how)) => return one_line(value, how),
                None if fits => return compact,
                _ => {}
            }
            let lines: Vec<String> = members
                .iter()
                .map(|(key, value)| {
                    format!("{inner}{}: {}", Value::from(key.as_str()), render(value, &inner, style, None))
                })
                .collect();
            format!("{{{eol}{}{eol}{indent}}}", lines.join(&format!(",{}", style.eol)), eol = style.eol)
        }
        Value::Array(items) if !items.is_empty() && !plain(value) => {
            let fits = |item: &Value| {
                item.as_object().is_some_and(|members| members.values().all(plain))
                    && one_line(item, OneLine::Spaced).len() <= COMPACT_MOST
            };
            let alike = Some(items.iter().all(fits).then_some(OneLine::Spaced));
            let lines: Vec<String> =
                items.iter().map(|item| format!("{inner}{}", render(item, &inner, style, alike))).collect();
            format!("[{eol}{}{eol}{indent}]", lines.join(&format!(",{}", style.eol)), eol = style.eol)
        }
        _ => one_line(value, OneLine::Spaced),
    }
}

/// The node at `path` (object keys from the root).
fn at<'a>(root: &'a Node, path: &[&str]) -> Result<&'a Node, String> {
    path.iter().try_fold(root, |node, key| node.member(key).ok_or_else(|| format!("no \"{key}\"")))
}

fn splice(text: &str, (start, end): (usize, usize), with: &str) -> String {
    format!("{}{with}{}", &text[..start], &text[end..])
}

/// Sets `key` of the object at `path` to `value`: its value replaced where it's there, else a member added after the
/// object's last one (an object along the path that isn't there is added too).
pub fn set_member(text: &str, path: &[&str], key: &str, value: &Value) -> Result<String, String> {
    let root = read(text)?;
    let style = style(text);
    let mut depth = 0;
    let mut node = &root;
    while depth < path.len() {
        match node.member(path[depth]) {
            Some(found) => node = found,
            None => break,
        }
        depth += 1;
    }
    let (key, value) = if depth < path.len() {
        let mut wrapped = serde_json::Map::new();
        wrapped.insert(key.to_string(), value.clone());
        let mut inner = Value::Object(wrapped);
        for name in path[depth + 1..].iter().rev() {
            let mut outer = serde_json::Map::new();
            outer.insert((*name).to_string(), inner);
            inner = Value::Object(outer);
        }
        (path[depth], inner)
    } else {
        (key, value.clone())
    };
    let Node::Object { start, end, members } = node else { return Err(format!("\"{key}\"'s place isn't an object")) };
    if let Some((_, old)) = members.iter().find(|(name, _)| name == key) {
        let indent = line_indent(text, old.span().0);
        return Ok(splice(text, old.span(), &render(&value, indent, &style, None)));
    }
    let name = Value::from(key).to_string();
    match members.last() {
        Some((_, last)) => {
            let spread = text[*start..*end].contains('\n');
            let first_key = text[*start + 1..].find('"').map_or(*start, |found| *start + 1 + found);
            let indent = if spread { line_indent(text, first_key).to_string() } else { String::new() };
            let gap = if spread { format!("{}{indent}", style.eol) } else { " ".into() };
            let added = format!(",{gap}{name}: {}", render(&value, &indent, &style, None));
            let after = last.span().1;
            Ok(splice(text, (after, after), &added))
        }
        None => {
            let outer = line_indent(text, *start);
            let inner = format!("{outer}{}", style.unit);
            let added = format!(
                "{{{eol}{inner}{name}: {}{eol}{outer}}}",
                render(&value, &inner, &style, None),
                eol = style.eol
            );
            Ok(splice(text, (*start, *end), &added))
        }
    }
}

/// The array at `path`.
fn array<'a>(root: &'a Node, path: &[&str]) -> Result<(usize, usize, &'a [Node]), String> {
    match at(root, path)? {
        Node::Array { start, end, items } => Ok((*start, *end, items)),
        _ => Err(format!("\"{}\" isn't a list", path.last().unwrap_or(&""))),
    }
}

/// How the array's items are written: on one line each (spaced or tight), or spread.
fn items_look(text: &str, items: &[Node]) -> Option<Option<OneLine>> {
    let sample = items.iter().find(|item| matches!(item, Node::Object { .. }))?;
    let (start, end) = sample.span();
    let written = &text[start..end];
    if written.contains('\n') {
        return Some(None);
    }
    Some(Some(if written.starts_with("{ ") || written == "{}" { OneLine::Spaced } else { OneLine::Tight }))
}

/// Adds `value` at the end of the array at `path`.
pub fn push_item(text: &str, path: &[&str], value: &Value) -> Result<String, String> {
    let root = read(text)?;
    let style = style(text);
    let (start, end, items) = array(&root, path)?;
    let force = items_look(text, items);
    match items.last() {
        Some(last) => {
            let spread = text[start..end].contains('\n');
            let indent = if spread { line_indent(text, items[0].span().0).to_string() } else { String::new() };
            let gap = if spread { format!("{}{indent}", style.eol) } else { " ".into() };
            let added = format!(",{gap}{}", render(value, &indent, &style, force));
            Ok(splice(text, (last.span().1, last.span().1), &added))
        }
        None => {
            let outer = line_indent(text, start);
            let inner = format!("{outer}{}", style.unit);
            let added = format!("[{eol}{inner}{}{eol}{outer}]", render(value, &inner, &style, force), eol = style.eol);
            Ok(splice(text, (start, end), &added))
        }
    }
}

/// Replaces item `index` of the array at `path` with `value`, written as the item was.
pub fn replace_item(text: &str, path: &[&str], index: usize, value: &Value) -> Result<String, String> {
    let root = read(text)?;
    let style = style(text);
    let (_, _, items) = array(&root, path)?;
    let item = items.get(index).ok_or_else(|| format!("no item {index}"))?;
    let (start, end) = item.span();
    let force = if text[start..end].contains('\n') {
        Some(None)
    } else {
        Some(Some(if text[start..end].starts_with("{ ") { OneLine::Spaced } else { OneLine::Tight }))
    };
    Ok(splice(text, (start, end), &render(value, line_indent(text, start), &style, force)))
}

/// Takes item `index` out of the array at `path`, with the comma and the space before it.
pub fn remove_item(text: &str, path: &[&str], index: usize) -> Result<String, String> {
    let root = read(text)?;
    let (start, end, items) = array(&root, path)?;
    let item = items.get(index).ok_or_else(|| format!("no item {index}"))?;
    let span = match (index, items.len()) {
        (_, 1) => (start + 1, end - 1),
        (0, _) => (item.span().0, items[1].span().0),
        _ => (items[index - 1].span().1, item.span().1),
    };
    Ok(splice(text, span, ""))
}

/// A change to the text: the span it replaces and what goes there.
type Edit = (usize, usize, String);

/// The text with only what differs between `old` (what it holds) and `new` written again (#115): a changed value
/// replaced where it is, a new member added after the object's last, a removed one taken out with its comma, a list
/// that only grew or lost one item changed by that item - the rest of the file, its order, its indentation and its
/// line endings, as it was.
pub fn rewrite(text: &str, old: &Value, new: &Value) -> Result<String, String> {
    let root = read(text)?;
    let style = style(text);
    let mut edits: Vec<Edit> = Vec::new();
    changes(text, &root, (old, new), &style, &mut edits);
    edits.sort_by_key(|(start, end, _)| (*start, *end));
    let mut written = text.to_string();
    for (start, end, with) in edits.into_iter().rev() {
        written.replace_range(start..end, &with);
    }
    Ok(written)
}

/// Where the key of the member whose value starts at `value` starts: its opening quote.
fn key_start(text: &str, value: usize) -> usize {
    let bytes = text.as_bytes();
    let colon = text[..value].rfind(':').unwrap_or(value);
    let close = text[..colon].rfind('"').unwrap_or(colon);
    let mut at = close;
    while at > 0 {
        at -= 1;
        if bytes[at] == b'"' && (at == 0 || bytes[at - 1] != b'\\') {
            return at;
        }
    }
    close
}

fn changes(text: &str, node: &Node, (old, new): (&Value, &Value), style: &Style, edits: &mut Vec<Edit>) {
    if old == new {
        return;
    }
    match (node, old, new) {
        (Node::Object { members, .. }, Value::Object(was), Value::Object(now))
            if members.len() == was.len() && now.keys().any(|key| was.contains_key(key)) =>
        {
            object_changes(text, members, (was, now), style, edits);
        }
        (Node::Array { items, .. }, Value::Array(was), Value::Array(now))
            if items.len() == was.len() && was.len() == now.len() =>
        {
            for (node, (old, new)) in items.iter().zip(was.iter().zip(now)) {
                changes(text, node, (old, new), style, edits);
            }
        }
        (Node::Array { start, end, items }, Value::Array(was), Value::Array(now))
            if items.len() == was.len() && !was.is_empty() && now.len() > was.len() && now[..was.len()] == was[..] =>
        {
            let spread = text[*start..*end].contains('\n');
            let indent = if spread { line_indent(text, items[0].span().0).to_string() } else { String::new() };
            let gap = if spread { format!("{}{indent}", style.eol) } else { " ".into() };
            let force = items_look(text, items);
            let added: String =
                now[was.len()..].iter().map(|item| format!(",{gap}{}", render(item, &indent, style, force))).collect();
            let after = items[items.len() - 1].span().1;
            edits.push((after, after, added));
        }
        (Node::Array { start, end, items }, Value::Array(was), Value::Array(now))
            if items.len() == was.len() && now.len() + 1 == was.len() && !now.is_empty() =>
        {
            let gone = (0..was.len()).find(|&at| was[..at] == now[..at] && was[at + 1..] == now[at..]);
            match gone {
                Some(0) => edits.push((items[0].span().0, items[1].span().0, String::new())),
                Some(at) => edits.push((items[at - 1].span().1, items[at].span().1, String::new())),
                None => replace(text, (*start, *end), new, style, items_look(text, items), edits),
            }
        }
        (Node::Array { start, end, items }, _, _) => {
            replace(text, (*start, *end), new, style, items_look(text, items), edits);
        }
        _ => replace(text, node.span(), new, style, None, edits),
    }
}

/// Writes `new` in place of the span, as the file writes its values (an array's items as its items were).
fn replace(
    text: &str,
    span: (usize, usize),
    new: &Value,
    style: &Style,
    force: Option<Option<OneLine>>,
    edits: &mut Vec<Edit>,
) {
    let force = if new.is_array() { force } else { None };
    edits.push((span.0, span.1, render(new, line_indent(text, span.0), style, force)));
}

/// The members of an object that changed, were taken out or were added.
fn object_changes(
    text: &str,
    members: &[(String, Node)],
    (was, now): (&serde_json::Map<String, Value>, &serde_json::Map<String, Value>),
    style: &Style,
    edits: &mut Vec<Edit>,
) {
    let first_kept = members.iter().position(|(key, _)| now.contains_key(key)).unwrap_or(members.len());
    for (at, (key, node)) in members.iter().enumerate() {
        match now.get(key) {
            Some(value) => changes(text, node, (&was[key], value), style, edits),
            None if at == 0 => {
                let until = members.get(first_kept).map_or(node.span().1, |(_, kept)| key_start(text, kept.span().0));
                edits.push((key_start(text, node.span().0), until, String::new()));
            }
            None if at < first_kept => {}
            None => edits.push((members[at - 1].1.span().1, node.span().1, String::new())),
        }
    }
    let Some((_, last)) = members.last() else { return };
    let first_key = key_start(text, members[0].1.span().0);
    let object_start = text[..first_key].rfind('{').unwrap_or(first_key);
    let spread = text[object_start..last.span().1].contains('\n');
    let indent = if spread { line_indent(text, first_key).to_string() } else { String::new() };
    let gap = if spread { format!("{}{indent}", style.eol) } else { " ".into() };
    let added: String = now
        .iter()
        .filter(|(key, _)| !was.contains_key(*key))
        .map(|(key, value)| format!(",{gap}{}: {}", Value::from(key.as_str()), render(value, &indent, style, None)))
        .collect();
    if !added.is_empty() {
        edits.push((last.span().1, last.span().1, added));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const LF: &str = "{\n  \"id\": \"shop\",\n  \"apps\": [\n    { \"key\": \"api\" }\n  ],\n  \"watch\": \"src\"\n}\n";

    fn parsed(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_new_member_goes_after_the_last_one_in_the_files_own_indent_and_line_ending() {
        let source = json!([{ "name": "qa", "server": "qa-sql.example.com,1433", "auth": "sql", "user": "reader" }]);
        let lf = set_member(LF, &[], "databaseSources", &source).unwrap();
        assert_eq!(
            lf,
            "{\n  \"id\": \"shop\",\n  \"apps\": [\n    { \"key\": \"api\" }\n  ],\n  \"watch\": \"src\",\n  \
             \"databaseSources\": [\n    { \"name\": \"qa\", \"server\": \"qa-sql.example.com,1433\", \"auth\": \
             \"sql\", \"user\": \"reader\" }\n  ]\n}\n"
        );
        let crlf_tabs = LF.replace("\n", "\r\n").replace("  ", "\t");
        let written = set_member(&crlf_tabs, &[], "databaseSources", &source).unwrap();
        assert!(written.starts_with(&crlf_tabs[..crlf_tabs.len() - 5]), "the rest untouched: {written:?}");
        assert!(written.contains(",\r\n\t\"databaseSources\": [\r\n\t\t{ \"name\""), "{written:?}");
        assert!(!written.replace("\r\n", "").contains('\n'), "CRLF throughout");
        assert_eq!(parsed(&written)["databaseSources"], source);
        let four = LF.replace("  ", "    ");
        let written = set_member(&four, &[], "keepPulled", &json!(2)).unwrap();
        assert!(written.ends_with("\"watch\": \"src\",\n    \"keepPulled\": 2\n}\n"), "{written}");
    }

    #[test]
    fn a_members_value_is_replaced_in_place_and_nothing_else_moves() {
        let written = set_member(LF, &[], "watch", &json!(["src", "lib"])).unwrap();
        assert_eq!(written, LF.replace("\"watch\": \"src\"", "\"watch\": [\"src\", \"lib\"]"));
        let nested = set_member("{}", &["projects", "shop"], "databaseSources", &json!([])).unwrap();
        assert_eq!(parsed(&nested), json!({ "projects": { "shop": { "databaseSources": [] } } }));
    }

    #[test]
    fn an_item_is_added_replaced_and_removed_as_its_neighbours_are_written() {
        let text = "{\r\n  \"databaseSources\": [\r\n    { \"name\": \"qa\", \"server\": \"a\" },\r\n    { \"name\": \"dev\", \"server\": \"b\" }\r\n  ]\r\n}";
        let pushed =
            push_item(text, &["databaseSources"], &json!({ "name": "staging", "connectionStringEnv": "X" })).unwrap();
        assert!(
            pushed.contains("\"b\" },\r\n    { \"name\": \"staging\", \"connectionStringEnv\": \"X\" }\r\n  ]"),
            "{pushed:?}"
        );
        let replaced = replace_item(text, &["databaseSources"], 0, &json!({ "name": "qa", "server": "c" })).unwrap();
        assert_eq!(replaced, text.replace("\"server\": \"a\"", "\"server\": \"c\""));
        let first = remove_item(text, &["databaseSources"], 0).unwrap();
        assert_eq!(first, "{\r\n  \"databaseSources\": [\r\n    { \"name\": \"dev\", \"server\": \"b\" }\r\n  ]\r\n}");
        let last = remove_item(text, &["databaseSources"], 1).unwrap();
        assert_eq!(last, "{\r\n  \"databaseSources\": [\r\n    { \"name\": \"qa\", \"server\": \"a\" }\r\n  ]\r\n}");
        let none = remove_item(&last, &["databaseSources"], 0).unwrap();
        assert_eq!(none, "{\r\n  \"databaseSources\": []\r\n}");
        let again = push_item(&none, &["databaseSources"], &json!({ "name": "qa" })).unwrap();
        assert_eq!(again, "{\r\n  \"databaseSources\": [\r\n    { \"name\": \"qa\" }\r\n  ]\r\n}");
    }

    #[test]
    fn spread_and_tight_items_stay_spread_and_tight() {
        let spread = "{\n\t\"s\": [\n\t\t{\n\t\t\t\"name\": \"qa\"\n\t\t}\n\t]\n}\n";
        let pushed = push_item(spread, &["s"], &json!({ "name": "dev", "user": "r" })).unwrap();
        assert_eq!(
            pushed,
            "{\n\t\"s\": [\n\t\t{\n\t\t\t\"name\": \"qa\"\n\t\t},\n\t\t{\n\t\t\t\"name\": \"dev\",\n\t\t\t\"user\": \"r\"\n\t\t}\n\t]\n}\n"
        );
        let tight = "{\"s\":[{\"name\":\"qa\"}]}";
        assert_eq!(
            push_item(tight, &["s"], &json!({ "name": "dev" })).unwrap(),
            "{\"s\":[{\"name\":\"qa\"}, {\"name\":\"dev\"}]}"
        );
    }

    #[test]
    fn a_rewrite_changes_only_the_keys_that_changed_and_keeps_order_indent_and_line_endings() {
        let text = "{\r\n\t\"id\": \"shop\",\r\n\t\"keepPulled\": 3,\r\n\t\"apps\": [\r\n\t\t{ \"key\": \"api\", \"port\": 1 },\r\n\t\t{ \"key\": \"web\" }\r\n\t],\r\n\t\"watch\": [\"src\"]\r\n}\r\n";
        let old = parsed(text);
        let mut new = old.clone();
        new["keepPulled"] = json!(2);
        new["apps"][0]["port"] = json!(5);
        new["migrateAfterPull"] = json!(true);
        let written = rewrite(text, &old, &new).unwrap();
        assert_eq!(
            written,
            text.replace("\"keepPulled\": 3", "\"keepPulled\": 2")
                .replace("\"port\": 1", "\"port\": 5")
                .replace("[\"src\"]\r\n}", "[\"src\"],\r\n\t\"migrateAfterPull\": true\r\n}")
        );
        assert_eq!(parsed(&written), new);
        assert!(!written.replace("\r\n", "").contains('\n'), "CRLF throughout");
    }

    #[test]
    fn a_rewrite_takes_members_and_items_out_with_their_commas_and_adds_items_as_their_neighbours_are() {
        let old = parsed(LF);
        let mut gone = old.clone();
        gone.as_object_mut().unwrap().remove("id");
        assert_eq!(rewrite(LF, &old, &gone).unwrap(), LF.replace("\"id\": \"shop\",\n  ", ""));
        let mut last = old.clone();
        last.as_object_mut().unwrap().remove("watch");
        assert_eq!(rewrite(LF, &old, &last).unwrap(), LF.replace(",\n  \"watch\": \"src\"", ""));
        let mut grown = old.clone();
        grown["apps"].as_array_mut().unwrap().push(json!({ "key": "web" }));
        assert_eq!(
            rewrite(LF, &old, &grown).unwrap(),
            LF.replace("{ \"key\": \"api\" }", "{ \"key\": \"api\" },\n    { \"key\": \"web\" }")
        );
        assert_eq!(rewrite(&rewrite(LF, &old, &grown).unwrap(), &grown, &old).unwrap(), LF, "and back");
        let mut swapped = parsed("{ \"a\": [1, 2, 3] }");
        swapped["a"] = json!([2, 1, 3]);
        assert_eq!(
            rewrite("{ \"a\": [1, 2, 3] }", &parsed("{ \"a\": [1, 2, 3] }"), &swapped).unwrap(),
            "{ \"a\": [2, 1, 3] }"
        );
        assert_eq!(rewrite(LF, &old, &old).unwrap(), LF, "nothing changed, nothing written");
    }

    #[test]
    fn a_file_that_isnt_json_is_never_changed() {
        assert!(set_member("{ \"a\": 1, }", &[], "b", &json!(1)).is_err());
        assert!(push_item("{ \"a\": 1 }", &["a"], &json!(1)).unwrap_err().contains("isn't a list"));
        assert!(
            set_member("\u{feff}{ \"a\": \"x\\\"y\" }", &[], "b", &json!(true)).unwrap().ends_with(", \"b\": true }")
        );
    }
}
