//! One request answered by two worktrees' apps (#118): the same request sent to both, one after the other, and their
//! answers compared - the status, the headers, and the bodies: JSON by structure (keys added, removed, changed; arrays
//! matched by an id-like field where they have one, else by position), other text line by line. What differs every
//! time ([`crate::run::compare_rules`]) and the profile's `compareIgnore` paths ([`crate::run::compare_path`]) are
//! kept, marked as ignored. A secret's value is never in a difference. Two answers are only ever called the same when
//! all of both was compared.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use serde_json::{Map, Value};

use crate::run::compare_path::{self, Pattern, Step};
use crate::run::compare_rules::{self as rules, Rules, SECRET};
use crate::run::requests;
use crate::run::secrets::{mask_text, secret_header};

/// How much of an answer's body is read and compared, and how many differences of each kind - those that count and
/// those ignored - are kept.
pub const MOST_BODY: u64 = 4 * 1024 * 1024;
pub const MOST_DIFFERENCES: usize = 500;
/// The fields an array's objects are matched by, the first all of them have, each with a value of its own.
const ID_FIELDS: [&str; 5] = ["id", "_id", "uuid", "guid", "code"];
/// A value longer than this many characters is cut in a difference.
const VALUE_MOST: usize = 2000;
/// What an order says of an array's ids, at most.
const ORDER_SHOWN: usize = 8;
const BODY: &str = "body";

/// The request both get.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

/// What an app answered: its status, how long the whole answer took (ms), its headers and the start of its body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub ms: f64,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The body was longer than what's kept.
    pub cut: bool,
}

impl Reply {
    /// Its body as text, JSON laid out, its secrets hidden; none when it isn't text, or JSON that was cut: its secrets
    /// can't all be told.
    pub fn text(&self) -> Option<String> {
        let text = self.utf8()?;
        if self.cut && text.trim_start().starts_with(['{', '[']) {
            return None;
        }
        let json = serde_json::from_str::<Value>(text).ok();
        let laid_out = json.and_then(|json| serde_json::to_string_pretty(&without_secrets(&json)).ok());
        Some(laid_out.unwrap_or_else(|| rules::mask_keys(&mask_text(text))))
    }

    /// Its body as text; one that was cut loses the character the cut went through.
    fn utf8(&self) -> Option<&str> {
        match std::str::from_utf8(&self.body) {
            Ok(text) => Some(text),
            Err(error) if self.cut && error.error_len().is_none() => {
                std::str::from_utf8(&self.body[..error.valid_up_to()]).ok()
            }
            Err(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Only this worktree's answer has it.
    Added,
    /// Only the other's has it.
    Removed,
    Changed,
}

/// Where the answers differ: `status`, `header Content-Type`, `$.items[id=7].total` or `line 12`, and each one's value.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub at: String,
    pub change: Change,
    /// It differs every time, or the profile says to ignore it.
    pub ignored: bool,
    pub here: Option<String>,
    pub there: Option<String>,
}

/// Both answers, and where they differ.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comparison {
    pub here: Reply,
    pub there: Reply,
    /// Those kept: at most [`MOST_DIFFERENCES`] that count, and as many ignored.
    pub differences: Vec<Difference>,
    /// How many there are in all that count, and how many ignored.
    pub counted: usize,
    pub ignored: usize,
}

impl Comparison {
    pub fn of(here: Reply, there: Reply, rules: &Rules) -> Self {
        let mut found = Found { list: Vec::new(), counted: 0, ignored: 0, rules };
        if here.status != there.status {
            let statuses = (Some(here.status.to_string()), Some(there.status.to_string()));
            found.add("status".into(), Change::Changed, false, statuses);
        }
        headers(&here.headers, &there.headers, &mut found);
        bodies(&here, &there, &mut found);
        let Found { list, counted, ignored, .. } = found;
        Self { here, there, differences: list, counted, ignored }
    }

    /// Whether a body was longer than what's compared: no difference found says little then.
    pub fn cut(&self) -> bool {
        self.here.cut || self.there.cut
    }

    /// Whether they answer the same, but for what's ignored.
    pub fn same(&self) -> bool {
        self.counted == 0 && !self.cut()
    }

    /// Whether both only said who's asking isn't let in: being the same says little then.
    pub fn both_refused(&self) -> bool {
        const REFUSED: [u16; 2] = [401, 403];
        REFUSED.contains(&self.here.status) && REFUSED.contains(&self.there.status)
    }
}

/// Why there's nothing to compare: which app didn't answer, and what the first one had answered when it's the second.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    /// This worktree's app had answered, with this status: it did what the request asks.
    pub here: Option<u16>,
    pub why: String,
}

/// Sends `asked` to `here`, then to `there` (their URLs, both on this machine) - one after the other, so neither slows
/// the other down - and compares the answers.
pub fn compare(asked: &Asked, (here, there): (&str, &str), ignore: &[Pattern]) -> Result<Comparison, Failure> {
    let ask = |url: &str| {
        requests::exchange(&asked.method, url, &asked.headers, asked.body.as_deref(), MOST_BODY)
            .map_err(|why| format!("{url}: {why}"))
    };
    let first = ask(here).map_err(|why| Failure { here: None, why })?;
    let second = ask(there).map_err(|why| Failure { here: Some(first.status), why })?;
    let writes = !requests::REPLAYABLE.contains(&asked.method.as_str());
    let rules = Rules { ignore: ignore.to_vec(), writes, shift: rules::shift(here, there) };
    Ok(Comparison::of(first, second, &rules))
}

struct Found<'a> {
    list: Vec<Difference>,
    counted: usize,
    ignored: usize,
    rules: &'a Rules,
}

impl Found<'_> {
    fn add(&mut self, at: String, change: Change, ignored: bool, (here, there): (Option<String>, Option<String>)) {
        let count = if ignored { &mut self.ignored } else { &mut self.counted };
        *count += 1;
        if *count <= MOST_DIFFERENCES {
            self.list.push(Difference { at, change, ignored, here: here.map(cut), there: there.map(cut) });
        }
    }

    /// A difference in the JSON at `path`: the value hidden when a key on the way to it names a secret.
    fn json(&mut self, path: &[Step], change: Change, volatile: bool, (here, there): (Option<&Value>, Option<&Value>)) {
        let secret = path.iter().any(|step| matches!(step, Step::Key(key) if rules::secret_key(key)));
        let shown = |value: &Value| if secret { SECRET.to_string() } else { without_secrets(value).to_string() };
        let ignored = volatile || self.rules.ignores(path);
        self.add(compare_path::written(path), change, ignored, (here.map(shown), there.map(shown)));
    }
}

fn cut(text: String) -> String {
    match text.char_indices().nth(VALUE_MOST) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text,
    }
}

/// `value` with what its secret keys hold hidden, however deep.
fn without_secrets(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| {
                    let kept = if rules::secret_key(key) { Value::from(SECRET) } else { without_secrets(value) };
                    (key.clone(), kept)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(without_secrets).collect()),
        other => other.clone(),
    }
}

/// The headers that differ, by name in any case; one sent more than once as its values together.
fn headers(here: &[(String, String)], there: &[(String, String)], found: &mut Found) {
    let value_of = |headers: &[(String, String)], name: &str| {
        let values: Vec<String> = headers
            .iter()
            .filter(|(each, _)| each.eq_ignore_ascii_case(name))
            .map(|(_, value)| if rules::is_cookie(name) { rules::cookie_shape(value) } else { value.clone() })
            .collect();
        (!values.is_empty()).then(|| values.join(", "))
    };
    let mut seen = HashSet::new();
    for (name, _) in here.iter().chain(there) {
        if !seen.insert(name.to_lowercase()) {
            continue;
        }
        let (mine, theirs) = (value_of(here, name), value_of(there, name));
        let Some(change) = changed(mine.as_ref(), theirs.as_ref()) else { continue };
        let volatile = matches!((&mine, &theirs), (Some(mine), Some(theirs))
            if found.rules.header_differs_every_time(name, mine, theirs));
        let hidden = secret_header(name) && !rules::is_cookie(name);
        let shown = |value: Option<String>| value.map(|value| if hidden { SECRET.into() } else { value });
        found.add(format!("header {name}"), change, volatile, (shown(mine), shown(theirs)));
    }
}

/// How two values that may be missing differ; none when they don't.
fn changed<T: PartialEq>(here: Option<&T>, there: Option<&T>) -> Option<Change> {
    match (here, there) {
        (Some(here), Some(there)) => (here != there).then_some(Change::Changed),
        (Some(_), None) => Some(Change::Added),
        (None, Some(_)) => Some(Change::Removed),
        (None, None) => None,
    }
}

fn bodies(here: &Reply, there: &Reply, found: &mut Found) {
    if here.body == there.body {
        return;
    }
    if here.cut || there.cut {
        let at = here.body.iter().zip(&there.body).take_while(|(mine, theirs)| mine == theirs).count();
        let said = |reply: &Reply| {
            let more = if reply.cut { "more than " } else { "" };
            Some(format!("{more}{} bytes, too long to compare: different from byte {}", reply.body.len(), at + 1))
        };
        return found.add(BODY.into(), Change::Changed, false, (said(here), said(there)));
    }
    let json = |reply: &Reply| serde_json::from_slice::<Value>(&reply.body).ok();
    if let (Some(mine), Some(theirs)) = (json(here), json(there)) {
        return walk(&mut Vec::new(), &mine, &theirs, found);
    }
    match (here.text(), there.text()) {
        (Some(mine), Some(theirs)) => lines(&mine, &theirs, found),
        _ => {
            let size = |reply: &Reply| {
                let what = if reply.utf8().is_some() { "text" } else { "not text" };
                Some(format!("{} bytes, {what}", reply.body.len()))
            };
            found.add(BODY.into(), Change::Changed, false, (size(here), size(there)));
        }
    }
}

/// Text that isn't JSON on both sides: the lines between what both start with and what both end with, each beside the
/// other's.
fn lines(here: &str, there: &str, found: &mut Found) {
    let (mine, theirs): (Vec<&str>, Vec<&str>) = (here.lines().collect(), there.lines().collect());
    let start = mine.iter().zip(&theirs).take_while(|(mine, theirs)| mine == theirs).count();
    let end = mine[start..].iter().rev().zip(theirs[start..].iter().rev()).take_while(|(mine, theirs)| mine == theirs);
    let end = end.count();
    let (mine, theirs) = (&mine[start..mine.len() - end], &theirs[start..theirs.len() - end]);
    if mine.is_empty() && theirs.is_empty() {
        let only = Some("the same lines: its line ends or a hidden secret differ".to_string());
        return found.add(BODY.into(), Change::Changed, false, (only.clone(), only));
    }
    for at in 0..mine.len().max(theirs.len()) {
        let (one, other) = (mine.get(at), theirs.get(at));
        let Some(change) = changed(one, other) else { continue };
        let volatile =
            matches!((one, other), (Some(one), Some(other)) if found.rules.text_differs_every_time(one, other));
        let values = (one.map(|line| (*line).to_string()), other.map(|line| (*line).to_string()));
        found.add(format!("line {}", start + at + 1), change, volatile, values);
    }
}

fn walk(path: &mut Vec<Step>, here: &Value, there: &Value, found: &mut Found) {
    match (here, there) {
        (Value::Object(mine), Value::Object(theirs)) => objects(path, mine, theirs, found),
        (Value::Array(mine), Value::Array(theirs)) => arrays(path, mine, theirs, found),
        _ if same(here, there) => {}
        _ => {
            let volatile = matches!((here, there), (Value::String(mine), Value::String(theirs))
                if found.rules.value_differs_every_time(path, mine, theirs));
            found.json(path, Change::Changed, volatile, (Some(here), Some(there)));
        }
    }
}

/// Whether two values say the same: numbers by what they're worth (`1` and `1.0`).
fn same(here: &Value, there: &Value) -> bool {
    match (here, there) {
        (Value::Number(mine), Value::Number(theirs)) if mine.is_f64() || theirs.is_f64() => {
            mine.as_f64() == theirs.as_f64()
        }
        _ => here == there,
    }
}

fn objects(path: &mut Vec<Step>, here: &Map<String, Value>, there: &Map<String, Value>, found: &mut Found) {
    for (key, mine) in here {
        path.push(Step::Key(key.clone()));
        match there.get(key) {
            Some(theirs) => walk(path, mine, theirs, found),
            None => found.json(path, Change::Added, false, (Some(mine), None)),
        }
        path.pop();
    }
    for (key, theirs) in there.iter().filter(|(key, _)| !here.contains_key(*key)) {
        path.push(Step::Key(key.clone()));
        found.json(path, Change::Removed, false, (None, Some(theirs)));
        path.pop();
    }
}

fn arrays(path: &mut Vec<Step>, here: &[Value], there: &[Value], found: &mut Found) {
    let Some(field) = id_field(here, there) else {
        for at in 0..here.len().max(there.len()) {
            path.push(Step::At(at));
            pair(path, here.get(at), there.get(at), found);
            path.pop();
        }
        return;
    };
    let ids = |items: &[Value]| items.iter().map(|item| id_text(&item[field])).collect::<Vec<_>>();
    let (mine, theirs) = (ids(here), ids(there));
    let shared = |ids: &[String], others: &[String]| {
        let others: HashSet<&String> = others.iter().collect();
        ids.iter().filter(|id| others.contains(id)).cloned().collect::<Vec<_>>()
    };
    let (order, their_order) = (shared(&mine, &theirs), shared(&theirs, &mine));
    if order != their_order {
        let ignored = found.rules.ignores(path);
        let at = format!("{} order", compare_path::written(path));
        found.add(at, Change::Changed, ignored, (Some(order_text(&order)), Some(order_text(&their_order))));
    }
    let places: HashMap<&String, usize> = theirs.iter().zip(0..).collect();
    for (item, id) in here.iter().zip(&mine) {
        path.push(Step::Id(field.to_string(), id.clone()));
        pair(path, Some(item), places.get(id).map(|at| &there[*at]), found);
        path.pop();
    }
    let known: HashSet<&String> = mine.iter().collect();
    for (item, id) in there.iter().zip(&theirs).filter(|(_, id)| !known.contains(id)) {
        path.push(Step::Id(field.to_string(), id.clone()));
        pair(path, None, Some(item), found);
        path.pop();
    }
}

fn pair(path: &mut Vec<Step>, here: Option<&Value>, there: Option<&Value>, found: &mut Found) {
    match (here, there) {
        (Some(here), Some(there)) => walk(path, here, there, found),
        (Some(_), None) => found.json(path, Change::Added, false, (here, None)),
        (None, Some(_)) => found.json(path, Change::Removed, false, (None, there)),
        (None, None) => {}
    }
}

fn order_text(ids: &[String]) -> String {
    let mut text = ids.iter().take(ORDER_SHOWN).cloned().collect::<Vec<_>>().join(", ");
    if ids.len() > ORDER_SHOWN {
        let _ = write!(text, ", … {} more", ids.len() - ORDER_SHOWN);
    }
    text
}

fn id_text(id: &Value) -> String {
    id.as_str().map_or_else(|| id.to_string(), str::to_string)
}

/// The field both arrays' items are matched by: the first id-like one that every item has, each its own value. When no
/// id is in both and they're GUIDs, each answer made its own: none, so the items are matched by their place.
fn id_field(here: &[Value], there: &[Value]) -> Option<&'static str> {
    if here.is_empty() || there.is_empty() {
        return None;
    }
    let ids = |items: &[Value], field: &str| {
        let ids: Option<HashSet<String>> = items
            .iter()
            .map(|item| item.get(field).filter(|id| id.is_string() || id.is_number()).map(id_text))
            .collect();
        ids.filter(|ids| ids.len() == items.len())
    };
    ID_FIELDS.into_iter().find(|field| match (ids(here, field), ids(there, field)) {
        (Some(mine), Some(theirs)) => {
            !mine.is_disjoint(&theirs) || !mine.iter().chain(&theirs).all(|id| rules::is_guid(id))
        }
        _ => false,
    })
}

#[cfg(test)]
#[path = "compare_tests.rs"]
mod tests;
