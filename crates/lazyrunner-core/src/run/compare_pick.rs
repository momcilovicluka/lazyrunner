//! Which endpoints are compared (#118): of the requests kept in this run, each GET endpoint once an app, with its last
//! arguments - but not those whose answers the log says are streams, files or too long to compare. Endpoints of the
//! other methods are named apart: they may change data, so they're only ever sent one by one, once asked about.

use std::collections::HashMap;

use super::compare::MOST_BODY;
use super::requests::{REPLAYABLE, Request};

/// The only method sent without asking.
pub const GET: &str = "GET";
/// The status of a connection that became a WebSocket.
const SWITCHED: u16 = 101;
/// How the content types of answers that go on start: events, and rows sent as they come.
const STREAMS: [&str; 6] = [
    "text/event-stream",
    "multipart/x-mixed-replace",
    "application/grpc",
    "application/x-ndjson",
    "application/stream+json",
    "application/json-seq",
];
/// How the content types of files start.
const FILES: [&str; 14] = [
    "image/",
    "audio/",
    "video/",
    "font/",
    "application/octet-stream",
    "application/pdf",
    "application/zip",
    "application/gzip",
    "application/x-zip",
    "application/x-gzip",
    "application/x-7z",
    "application/msword",
    "application/vnd.ms-",
    "application/vnd.openxmlformats",
];

/// Why an endpoint isn't sent: what the log says it answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    /// It goes on: server-sent events, a WebSocket.
    Stream,
    /// A file.
    Download,
    /// More than what's compared of an answer.
    TooLong,
}

impl Skip {
    /// It in words, for a list.
    pub fn said(self) -> &'static str {
        match self {
            Self::Stream => "a stream",
            Self::Download => "a download",
            Self::TooLong => "too long to compare",
        }
    }

    fn of(request: &Request) -> Option<Self> {
        let content = request.content.to_ascii_lowercase();
        let starts = |kinds: &[&str]| kinds.iter().any(|kind| content.starts_with(kind));
        if request.status == SWITCHED || starts(&STREAMS) {
            return Some(Self::Stream);
        }
        if starts(&FILES) {
            return Some(Self::Download);
        }
        request.length.parse::<u64>().is_ok_and(|bytes| bytes > MOST_BODY).then_some(Self::TooLong)
    }
}

/// The endpoints of the requests kept, each once an app by its newest request, the newest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picked<'a> {
    /// The GET endpoints to send.
    pub gets: Vec<&'a Request>,
    /// The other methods' that may change data, so each is asked about: not a HEAD's or an OPTIONS', which browsers send.
    pub others: Vec<&'a Request>,
    /// GET endpoints left out, and why: any of their requests looked like it.
    pub skipped: Vec<(&'a Request, Skip)>,
}

fn writes(request: &Request) -> bool {
    !REPLAYABLE.contains(&request.method.as_str())
}

/// What to compare of `requests` (the oldest first, as they're kept; lazyrunner's own probes never are).
pub fn pick<'a>(requests: impl DoubleEndedIterator<Item = &'a Request>) -> Picked<'a> {
    let mut places: HashMap<(&str, &str, &str), usize> = HashMap::new();
    let mut found: Vec<(&Request, Option<Skip>)> = Vec::new();
    for request in requests.rev() {
        let key = (request.app.as_str(), request.method.as_str(), request.endpoint.as_str());
        let at = *places.entry(key).or_insert_with(|| {
            found.push((request, None));
            found.len() - 1
        });
        found[at].1 = found[at].1.or_else(|| Skip::of(request));
    }
    let (gets, others): (Vec<_>, Vec<_>) = found.into_iter().partition(|(request, _)| request.method == GET);
    Picked {
        gets: gets.iter().filter(|(_, skip)| skip.is_none()).map(|(request, _)| *request).collect(),
        others: others.into_iter().map(|(request, _)| request).filter(|request| writes(request)).collect(),
        skipped: gets.into_iter().filter_map(|(request, skip)| Some((request, skip?))).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::requests::{Finished, Requests};

    /// Requests as `(app, method, path, status, content type, length)`, the oldest first.
    fn kept(requests: &[(&str, &str, &str, u16, &str, &str)]) -> Requests {
        let mut kept = Requests::default();
        for (app, method, path, status, content, length) in requests {
            let finished = Finished {
                method: (*method).into(),
                path: (*path).into(),
                status: *status,
                content: (*content).into(),
                length: (*length).into(),
                ..Finished::default()
            };
            kept.add(app, finished, jiff::ZonedDateTime::now());
        }
        kept
    }

    fn paths(requests: &[&Request]) -> Vec<String> {
        requests.iter().map(|request| format!("{} {} {}", request.app, request.method, request.path)).collect()
    }

    #[test]
    fn each_get_endpoint_is_picked_once_an_app_with_its_last_arguments_and_the_others_apart() {
        let json = "application/json;+charset=utf-8";
        let kept = kept(&[
            ("orders", "GET", "/api/orders/1?full=1", 200, json, "10"),
            ("billing", "GET", "/api/orders/5", 200, json, "10"),
            ("orders", "POST", "/api/orders", 201, json, "10"),
            ("orders", "DELETE", "/api/orders/1", 204, "", ""),
            ("orders", "OPTIONS", "/api/orders", 204, "", ""),
            ("orders", "HEAD", "/api/orders", 200, "", ""),
            ("orders", "GET", "/api/orders/2?full=0", 404, "", ""),
            ("orders", "POST", "/api/orders", 400, json, "10"),
            ("orders", "GET", "/api/orders", 200, json, "10"),
        ]);
        let picked = pick(kept.items.iter());
        let gets = ["orders GET /api/orders", "orders GET /api/orders/2?full=0", "billing GET /api/orders/5"];
        assert_eq!(paths(&picked.gets), gets, "the newest first");
        assert_eq!(paths(&picked.others), ["orders POST /api/orders", "orders DELETE /api/orders/1"]);
        assert_eq!(picked.others[0].status, 400, "the last one sent");
        assert!(picked.skipped.is_empty());
    }

    #[test]
    fn streams_files_and_answers_too_long_are_left_out_even_when_the_last_one_was_refused() {
        let long = (MOST_BODY + 1).to_string();
        let kept = kept(&[
            ("orders", "GET", "/api/orders/events", 200, "text/event-stream", ""),
            ("orders", "GET", "/api/orders/events", 401, "application/problem+json", "90"),
            ("orders", "GET", "/hub?id=x", 101, "", ""),
            ("orders", "GET", "/api/orders/7/invoice", 200, "application/pdf", "900"),
            ("orders", "GET", "/img/logo.png", 200, "Image/PNG", "900"),
            ("orders", "GET", "/api/orders/all", 200, "application/json", &long),
            ("orders", "GET", "/api/orders/csv", 200, "text/csv", "900"),
            ("orders", "POST", "/api/orders/export", 200, "application/zip", "900"),
        ]);
        let picked = pick(kept.items.iter());
        let skipped: Vec<(&str, Skip)> =
            picked.skipped.iter().map(|(request, skip)| (request.endpoint.as_str(), *skip)).collect();
        assert_eq!(
            skipped,
            [
                ("/api/orders/all", Skip::TooLong),
                ("/img/logo.png", Skip::Download),
                ("/api/orders/{id}/invoice", Skip::Download),
                ("/hub", Skip::Stream),
                ("/api/orders/events", Skip::Stream),
            ]
        );
        assert_eq!(paths(&picked.gets), ["orders GET /api/orders/csv"], "text that can be compared");
        assert_eq!(paths(&picked.others), ["orders POST /api/orders/export"]);
    }
}
