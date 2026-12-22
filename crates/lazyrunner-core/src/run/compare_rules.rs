//! What two answers to one request differ in every time, whatever the code does (#118): moments a few minutes apart, a
//! GUID made for the answer, ETags and dates in the headers, a cookie's value, and the addresses of the worktrees' own
//! apps. Anything else counts: a due date that moved, another customer's GUID, a header one of them no longer sends.
//! Also which values are secrets, never shown.

use std::sync::LazyLock;

use jiff::Timestamp;
use jiff::civil::DateTime;
use regex::Regex;

use crate::run::compare_path::{Pattern, Step};

pub const SECRET: &str = "***";
const SET_COOKIE: &str = "set-cookie";
/// A cookie's parts that say when it ends: another moment every time.
const COOKIE_ENDS: [&str; 2] = ["expires", "max-age"];
/// Two moments at most this far apart are when each answer was made.
const MOMENTS_APART_SECS: i64 = 5 * 60;
/// Headers with another value in every answer.
const VOLATILE_HEADERS: [&str; 11] = [
    "date",
    "etag",
    "last-modified",
    "expires",
    "age",
    "request-id",
    "x-request-id",
    "x-correlation-id",
    "traceparent",
    "server-timing",
    "content-length",
];
/// The keys a GUID of the answer's own stands under: its id, or one with one of these words.
const OWN_IDS: [&str; 4] = ["id", "uuid", "guid", "etag"];
const OWN_ID_WORDS: [&str; 6] = ["trace", "correlation", "requestid", "stamp", "nonce", "session"];
/// Words in a JSON key, without its `_` and `-`, that say its value is a secret (`key` or `auth` alone don't: a body
/// has keys and authors of its own).
const SECRET_KEYS: [&str; 11] = [
    "token",
    "secret",
    "password",
    "passwd",
    "pwd",
    "credential",
    "apikey",
    "accesskey",
    "privatekey",
    "connectionstring",
    "authorization",
];

static MOMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:\d{2})?$").expect("a pattern")
});
static GUID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\{?[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\}?$").expect("a pattern")
});
/// A W3C trace's id, as ASP.NET's error answers have it.
static TRACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[0-9a-f]{2}-[0-9a-f]{32}-[0-9a-f]{16}-[0-9a-f]{2}$").expect("a pattern"));
/// A key and its value in text that has JSON in it.
static KEYED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""([^"\\]+)"\s*:\s*("(?:[^"\\]|\\.)*"?|\[[^\]]*\]?|\{[^}]*\}?|[^,}\]\s]+)"#).expect("a pattern")
});
/// An app's address on this machine.
static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(https?|wss?)://(?:localhost|127\.0\.0\.1|\[::1\]|wt\d+\.localhost):(\d+)").expect("a pattern")
});

/// What doesn't count between two answers.
#[derive(Clone, Debug, Default)]
pub struct Rules {
    /// The profile's `compareIgnore`.
    pub ignore: Vec<Pattern>,
    /// The request changes data: each answer made GUIDs of its own.
    pub writes: bool,
    /// How far the other worktree's ports are from this one's.
    pub shift: i32,
}

impl Rules {
    pub fn ignores(&self, path: &[Step]) -> bool {
        self.ignore.iter().any(|pattern| pattern.covers(path))
    }

    /// Two texts in the JSON at `path`.
    pub fn value_differs_every_time(&self, path: &[Step], here: &str, there: &str) -> bool {
        let own = self.writes || path.last().is_some_and(|step| matches!(step, Step::Key(key) if own_id(key)));
        (own && is_made(here) && is_made(there)) || self.text_differs_every_time(here, there)
    }

    pub fn header_differs_every_time(&self, name: &str, here: &str, there: &str) -> bool {
        VOLATILE_HEADERS.contains(&name.to_lowercase().as_str())
            || (is_made(here) && is_made(there))
            || self.text_differs_every_time(here, there)
    }

    pub fn text_differs_every_time(&self, here: &str, there: &str) -> bool {
        moments_together(here, there) || self.same_but_addresses(here, there)
    }

    /// Whether they're the same once each worktree's apps are at the same address: every port of the other's moved as
    /// far as its app's.
    fn same_but_addresses(&self, here: &str, there: &str) -> bool {
        let moved = |text: &str, by: i32| {
            ADDRESS
                .replace_all(text, |found: &regex::Captures| {
                    let port =
                        found[2].parse::<i32>().map_or_else(|_| found[2].to_string(), |port| (port - by).to_string());
                    format!("{}://localhost:{port}", found[1].to_lowercase())
                })
                .into_owned()
        };
        ADDRESS.is_match(here) && moved(here, 0) == moved(there, self.shift)
    }
}

/// How far `there`'s port is from `here`'s.
pub fn shift(here: &str, there: &str) -> i32 {
    let port = |url: &str| crate::apptypes::url_port(url).map_or(0, i32::from);
    port(there) - port(here)
}

pub fn is_guid(text: &str) -> bool {
    GUID.is_match(text)
}

/// Whether it's an id made for one answer: a GUID, or a trace's.
fn is_made(text: &str) -> bool {
    is_guid(text) || TRACE.is_match(text)
}

/// `text` with the values its secret keys have hidden: lines of JSON, or JSON among other text.
pub fn mask_keys(text: &str) -> String {
    let masked = |found: &regex::Captures| match secret_key(&found[1]) {
        true => format!("\"{}\": \"{SECRET}\"", &found[1]),
        false => found[0].to_string(),
    };
    KEYED.replace_all(text, masked).into_owned()
}

fn bare(name: &str) -> String {
    name.chars().filter(|c| !matches!(c, '_' | '-')).flat_map(char::to_lowercase).collect()
}

fn own_id(key: &str) -> bool {
    let bare = bare(key);
    OWN_IDS.contains(&bare.as_str()) || OWN_ID_WORDS.iter().any(|word| bare.contains(word))
}

pub fn secret_key(name: &str) -> bool {
    let bare = bare(name);
    SECRET_KEYS.iter().any(|word| bare.contains(word))
}

/// Whether both are moments, written alike - in one time zone - and a few minutes apart at most.
fn moments_together(here: &str, there: &str) -> bool {
    let zone = |text: &str| MOMENT.captures(text).map(|found| found.get(3).map(|zone| zone.as_str().to_string()));
    let (Some(mine), Some(theirs)) = (zone(here), zone(there)) else { return false };
    if mine != theirs {
        return false;
    }
    let apart = match (here.parse::<Timestamp>(), there.parse::<Timestamp>()) {
        (Ok(mine), Ok(theirs)) => mine.as_second() - theirs.as_second(),
        (Err(_), Err(_)) => match (here.parse::<DateTime>(), there.parse::<DateTime>()) {
            (Ok(mine), Ok(theirs)) => mine.duration_since(theirs).as_secs(),
            _ => return false,
        },
        _ => return false,
    };
    apart.abs() <= MOMENTS_APART_SECS
}

pub fn is_cookie(header: &str) -> bool {
    header.eq_ignore_ascii_case(SET_COOKIE)
}

/// A `Set-Cookie` without what's another every time: its name and its parts (`path=/`, `httponly`), not its value or
/// when it ends.
pub fn cookie_shape(value: &str) -> String {
    let mut parts = value.split(';').map(str::trim);
    let name = parts.next().and_then(|cookie| cookie.split_once('=')).map_or("", |(name, _)| name);
    let ends = |part: &str| COOKIE_ENDS.contains(&part.split('=').next().unwrap_or_default());
    let kept = parts.map(str::to_lowercase).filter(|part| !part.is_empty() && !ends(part));
    std::iter::once(format!("{name}={SECRET}")).chain(kept).collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moments_a_few_minutes_apart_differ_every_time_and_dates_that_moved_dont() {
        for (here, there, together) in [
            ("2026-12-22T10:00:01.123Z", "2026-12-22T10:00:02Z", true),
            ("2026-12-22T10:00:01", "2026-12-22T10:04:00", true),
            ("2026-01-01T00:00:00", "2026-03-01T00:00:00", false),
            ("2026-12-22T10:00:01Z", "2026-12-22T11:00:01Z", false),
            ("2026-12-22T10:00:01Z", "2026-12-22T10:00:01", false),
            ("2026-12-22T10:00:00Z", "2026-12-22T12:00:00+02:00", false),
            ("2026-12-22", "2026-12-23", false),
        ] {
            assert_eq!(moments_together(here, there), together, "{here} {there}");
        }
    }

    #[test]
    fn a_guid_counts_unless_its_the_answers_own() {
        let (one, other) = ("551b4e28-2fa1-41d2-883f-0016d3cca427", "661b4e28-2fa1-41d2-883f-0016d3cca427");
        let at = |key: &str| [Step::Key(key.into())];
        let reads = Rules::default();
        assert!(reads.value_differs_every_time(&at("traceId"), one, other));
        assert!(reads.value_differs_every_time(&at("id"), one, other));
        let (first, second) = (
            "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-00",
            "00-1bf7651916cd43dd8448eb211c80319c-c7ad6b7169203331-00",
        );
        assert!(reads.value_differs_every_time(&at("traceId"), first, second), "an error answer's");
        assert!(!reads.value_differs_every_time(&at("customerId"), one, other), "another customer");
        let writes = Rules { writes: true, ..Rules::default() };
        assert!(writes.value_differs_every_time(&at("customerId"), one, other), "a write makes them");
    }

    #[test]
    fn an_address_is_the_same_only_when_its_port_moved_with_the_worktree() {
        let rules = Rules { shift: shift("http://localhost:5001/a", "http://localhost:5101/a"), ..Rules::default() };
        let same = |here, there| rules.text_differs_every_time(here, there);
        assert!(same("http://localhost:5001/api/1", "http://wt1.localhost:5101/api/1"));
        assert!(same("see http://localhost:5002/x", "see http://localhost:5102/x"), "another app of the stack");
        assert!(!same("http://localhost:5001/x", "https://localhost:5101/x"));
        assert!(!same("http://localhost:5001/x", "http://localhost:5102/x"), "another app");
        assert!(!same("http://localhost:5001/x", "/x"));
        assert!(!same("http://localhost:5001/x", "http://localhost:5101/y"));
    }

    #[test]
    fn a_cookie_keeps_its_name_and_its_parts() {
        let cookie = "sid=abc; Path=/; HttpOnly; expires=Tue, 22 Dec 2026 10:00:00 GMT; max-age=60";
        assert_eq!(cookie_shape(cookie), "sid=***; path=/; httponly");
    }

    #[test]
    fn json_among_other_text_has_its_secrets_hidden() {
        let lines = "{\"token\":\"abc\",\"id\":1}\n{\"pwd\": [\"p1\", \"p2\"], \"name\": \"Ann\"}";
        let masked = mask_keys(lines);
        assert_eq!(masked, "{\"token\": \"***\",\"id\":1}\n{\"pwd\": \"***\", \"name\": \"Ann\"}");
    }

    #[test]
    fn a_secret_is_told_by_its_key_and_an_author_isnt_one() {
        for key in ["accessToken", "api_key", "pwd", "userCredentials", "Pass-Word"] {
            assert!(secret_key(key), "{key}");
        }
        for key in ["author", "key", "keyword", "total"] {
            assert!(!secret_key(key), "{key}");
        }
    }
}
