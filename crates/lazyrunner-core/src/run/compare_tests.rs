use serde_json::json;

use super::*;

fn reply(status: u16, body: &Value) -> Reply {
    Reply { status, ms: 10.0, headers: Vec::new(), body: body.to_string().into_bytes(), cut: false }
}

fn compared(here: &Value, there: &Value) -> Comparison {
    Comparison::of(reply(200, here), reply(200, there), &Rules { shift: 100, ..Rules::default() })
}

/// Each difference as `mark at here | there`, `(…)` around an ignored one.
fn said(comparison: &Comparison) -> Vec<String> {
    let line = |difference: &Difference| {
        let mark = match difference.change {
            Change::Added => '+',
            Change::Removed => '-',
            Change::Changed => '~',
        };
        let value = |value: &Option<String>| value.clone().unwrap_or_default();
        let text = format!("{mark} {} {} | {}", difference.at, value(&difference.here), value(&difference.there));
        if difference.ignored { format!("({text})") } else { text }
    };
    comparison.differences.iter().map(line).collect()
}

#[test]
fn keys_added_removed_and_changed_are_found_wherever_they_stand() {
    let here = json!({ "id": 7, "total": 12.5, "customer": { "name": "Ann", "vip": true } });
    let there = json!({ "customer": { "name": "Anne" }, "note": "gift", "total": 12.5, "id": 7.0 });
    assert_eq!(
        said(&compared(&here, &there)),
        ["~ $.customer.name \"Ann\" | \"Anne\"", "+ $.customer.vip true | ", "- $.note  | \"gift\""],
        "not the keys' order, nor 7 as 7.0"
    );
    assert!(compared(&here, &here).same());
}

#[test]
fn an_arrays_items_are_matched_by_their_id_and_their_order_is_one_difference() {
    let here = json!([{ "id": 1, "qty": 2 }, { "id": 2, "qty": 1 }, { "id": 4, "qty": 9 }]);
    let there = json!([{ "id": 2, "qty": 1 }, { "id": 1, "qty": 3 }, { "id": 5, "qty": 9 }]);
    assert_eq!(
        said(&compared(&here, &there)),
        [
            "~ $ order 1, 2 | 2, 1",
            "~ $[id=1].qty 2 | 3",
            "+ $[id=4] {\"id\":4,\"qty\":9} | ",
            "- $[id=5]  | {\"id\":5,\"qty\":9}",
        ]
    );
}

#[test]
fn an_array_without_ids_of_their_own_is_matched_by_place() {
    let twice = json!([{ "id": 1, "qty": 2 }, { "id": 1, "qty": 4 }]);
    let other = json!([{ "id": 1, "qty": 2 }, { "id": 1, "qty": 5 }, 3]);
    assert_eq!(said(&compared(&twice, &other)), ["~ $[1].qty 4 | 5", "- $[2]  | 3"]);
    let made = |id: &str| json!([{ "id": format!("{id}1b4e28-2fa1-41d2-883f-0016d3cca427"), "qty": 1 }]);
    assert_eq!(compared(&made("55"), &made("66")).counted, 0, "GUIDs each made: the same item, its id ignored");
    assert_eq!(compared(&made("55"), &made("66")).ignored, 1);
}

#[test]
fn what_differs_every_time_is_kept_as_ignored() {
    let here = json!({ "at": "2026-12-22T10:00:01.123Z", "day": "2026-12-22", "self": "http://localhost:5001/api/1",
        "traceId": "551b4e28-2fa1-41d2-883f-0016d3cca427" });
    let there = json!({ "at": "2026-12-22T10:00:02Z", "day": "2026-12-21", "self": "http://wt1.localhost:5101/api/1",
        "traceId": "661b4e28-2fa1-41d2-883f-0016d3cca427" });
    let compared = compared(&here, &there);
    let counted: Vec<&str> =
        compared.differences.iter().filter(|each| !each.ignored).map(|each| each.at.as_str()).collect();
    assert_eq!(counted, ["$.day"], "a date alone is data: {:?}", said(&compared));
    assert_eq!(compared.ignored, 3);
    let gone = Comparison::of(reply(200, &here), reply(200, &json!({})), &Rules::default());
    assert_eq!(gone.counted, 4, "a timestamp that's missing counts");
}

#[test]
fn compare_ignore_leaves_out_what_its_paths_name() {
    let here = json!({ "items": [{ "id": 1, "version": 3, "qty": 1 }], "meta": { "took": 5 } });
    let there = json!({ "items": [{ "id": 1, "version": 4, "qty": 2 }], "meta": { "took": 9 } });
    let ignore: Vec<Pattern> =
        ["$.items[*].version", "$.meta"].iter().map(|path| Pattern::parse(path).unwrap()).collect();
    let rules = Rules { ignore, ..Rules::default() };
    let compared = Comparison::of(reply(200, &here), reply(200, &there), &rules);
    assert_eq!(
        said(&compared),
        ["(~ $.items[id=1].version 3 | 4)", "~ $.items[id=1].qty 1 | 2", "(~ $.meta.took 5 | 9)"]
    );
}

#[test]
fn the_status_and_the_headers_are_compared_and_no_secret_is_shown() {
    let header = |name: &str, value: &str| (name.to_string(), value.to_string());
    let mut here =
        reply(200, &json!({ "accessToken": "abc", "author": "Ann", "user": { "pass_word": "p1", "name": "Ann" } }));
    here.headers =
        vec![header("Content-Type", "application/json"), header("Date", "now"), header("Set-Cookie", "a=1; Path=/")];
    let mut there = reply(404, &json!({ "accessToken": "xyz", "author": "Bo" }));
    there.headers =
        vec![header("content-type", "text/plain"), header("Date", "then"), header("Set-Cookie", "a=2; path=/")];
    let compared = Comparison::of(here, there, &Rules::default());
    assert_eq!(
        said(&compared),
        [
            "~ status 200 | 404",
            "~ header Content-Type application/json | text/plain",
            "(~ header Date now | then)",
            "~ $.accessToken *** | ***",
            "~ $.author \"Ann\" | \"Bo\"",
            "+ $.user {\"pass_word\":\"***\",\"name\":\"Ann\"} | ",
        ]
    );
}

#[test]
fn text_is_compared_line_by_line_and_bytes_as_one() {
    let text = |body: &str| Reply { status: 200, body: body.as_bytes().to_vec(), ..Reply::default() };
    let compared = Comparison::of(text("a\nb\nc\nd"), text("a\nx\ny\nd"), &Rules::default());
    assert_eq!(said(&compared), ["~ line 2 b | x", "~ line 3 c | y"]);
    let bytes = |byte: u8| Reply { status: 200, body: vec![0xff, byte], ..Reply::default() };
    assert_eq!(
        said(&Comparison::of(bytes(1), bytes(2), &Rules::default())),
        ["~ body 2 bytes, not text | 2 bytes, not text"]
    );
}

#[test]
fn only_so_many_differences_are_kept_and_two_refusals_say_so() {
    let many = |by: usize| Value::from((0..MOST_DIFFERENCES + 5).map(|at| at + by).collect::<Vec<_>>());
    let compared = compared(&many(0), &many(1));
    assert_eq!((compared.differences.len(), compared.counted), (MOST_DIFFERENCES, MOST_DIFFERENCES + 5));
    let refused = Comparison::of(reply(401, &json!({})), reply(403, &json!({})), &Rules::default());
    assert!(refused.both_refused() && !compared.both_refused());
}

#[test]
fn both_get_the_same_request_and_only_on_this_machine() {
    use std::io::{Read, Write};
    let serve = |body: &'static str| {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let heard = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            let (mut asked, mut chunk) = (Vec::new(), [0; 1024]);
            while !String::from_utf8_lossy(&asked).ends_with("{\"qty\":2}") {
                match stream.read(&mut chunk) {
                    Ok(read) if read > 0 => asked.extend_from_slice(&chunk[..read]),
                    _ => break,
                }
            }
            let answer = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}", body.len());
            stream.write_all(answer.as_bytes()).unwrap();
            String::from_utf8_lossy(&asked).to_lowercase()
        });
        (format!("http://127.0.0.1:{port}/api/orders"), heard)
    };
    let ((here, first), (there, second)) = (serve("{\"id\":1}"), serve("{\"id\":2}"));
    let asked = Asked {
        method: "POST".into(),
        headers: vec![("X-Tenant".into(), "shop".into())],
        body: Some("{\"qty\":2}".into()),
    };
    let compared = compare(&asked, (&here, &there), &[]).unwrap();
    assert_eq!(said(&compared), ["~ $.id 1 | 2"]);
    assert_eq!(compared.here.text().unwrap(), "{\n  \"id\": 1\n}");
    for heard in [first, second] {
        let heard = heard.join().unwrap();
        assert!(heard.starts_with("post /api/orders") && heard.contains("x-tenant: shop"), "{heard}");
    }
    let elsewhere = compare(&asked, ("http://example.test/", &there), &[]).unwrap_err();
    assert!(elsewhere.here.is_none() && elsewhere.why.contains("isn't an app's"), "{elsewhere:?}");
}

#[test]
fn ignored_differences_never_crowd_out_one_that_counts() {
    let rows = |second: u8, total: u32| {
        let row = |at: usize| json!({ "id": at, "at": format!("2026-12-22T10:00:0{second}Z"), "total": if at == 550 { total } else { 1 } });
        Value::from((0..600).map(row).collect::<Vec<_>>())
    };
    let compared = compared(&rows(1, 1), &rows(2, 9));
    assert_eq!((compared.counted, compared.ignored, compared.same()), (1, 600, false));
    let listed = compared.differences.iter().find(|each| !each.ignored).unwrap();
    assert_eq!(listed.at, "$[id=550].total");
}

#[test]
fn a_cut_body_is_never_called_the_same_and_says_where_it_differs() {
    let cut = |body: &[u8]| Reply { status: 200, body: body.to_vec(), cut: true, ..Reply::default() };
    let alike = Comparison::of(cut(b"[1, 2"), cut(b"[1, 2"), &Rules::default());
    assert!(alike.counted == 0 && !alike.same());
    let other = Comparison::of(cut(b"[1, 2, \"pwd\""), cut(b"[1, 3"), &Rules::default());
    let most = "more than";
    assert_eq!(
        said(&other),
        [format!(
            "~ body {most} 12 bytes, too long to compare: different from byte 5 | {most} 5 bytes, too long to compare: \
             different from byte 5"
        )]
    );
    assert_eq!(cut(b"{\"token\":\"abc").text(), None, "its secrets can't be told");
    assert_eq!(cut("caf\u{e9}".as_bytes().split_last().unwrap().1).text().unwrap(), "caf", "cut in a character");
}

#[test]
fn a_secret_is_hidden_however_deep_it_stands_and_in_the_bodies() {
    let here = json!({ "token": { "value": "abc" }, "passwords": ["p1"], "pwd": "x" });
    let there = json!({ "token": { "value": "xyz" }, "passwords": ["p2"], "pwd": "y" });
    let compared = compared(&here, &there);
    assert_eq!(compared.counted, 3);
    let shown = format!("{:?}{}", said(&compared), compared.here.text().unwrap());
    assert!(!["abc", "xyz", "p1", "p2", "\"x\""].iter().any(|secret| shown.contains(secret)), "{shown}");
    let text = |body: &str| Reply { status: 200, body: body.as_bytes().to_vec(), ..Reply::default() };
    let lines = Comparison::of(text("a;Password=one"), text("a;Password=two"), &Rules::default());
    assert_eq!(said(&lines).len(), 1);
    assert!(!said(&lines)[0].contains("one") && !lines.same(), "{:?}", said(&lines));
}

#[test]
fn a_cookie_that_lost_a_part_and_an_etag_no_longer_sent_count() {
    let with = |headers: &[(&str, &str)]| Reply {
        status: 200,
        headers: headers.iter().map(|(name, value)| ((*name).to_string(), (*value).to_string())).collect(),
        ..Reply::default()
    };
    let here = with(&[("Set-Cookie", "sid=1; HttpOnly; Path=/"), ("ETag", "a"), ("Date", "now")]);
    let there = with(&[("Set-Cookie", "sid=2; Path=/"), ("Date", "then")]);
    let compared = Comparison::of(here, there, &Rules::default());
    assert_eq!(
        said(&compared),
        [
            "~ header Set-Cookie sid=***; httponly; path=/ | sid=***; path=/",
            "+ header ETag a | ",
            "(~ header Date now | then)"
        ]
    );
}

#[test]
fn when_only_the_second_doesnt_answer_what_the_first_said_is_known() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let here = format!("http://127.0.0.1:{}/", listener.local_addr().unwrap().port());
    let hanging_up = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let there = format!("http://127.0.0.1:{}/", hanging_up.local_addr().unwrap().port());
    std::thread::spawn(move || hanging_up.incoming().for_each(drop));
    let answering = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let (mut asked, mut byte) = (Vec::new(), [0]);
        while !asked.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap() > 0 {
            asked.push(byte[0]);
        }
        stream.write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n").unwrap();
        // Closed with something still unread, Windows resets the connection, and the answer can be lost with it.
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let _ = stream.read_to_end(&mut asked);
    });
    let asked = Asked { method: "POST".into(), headers: Vec::new(), body: None };
    let failure = compare(&asked, (&here, &there), &[]).unwrap_err();
    assert!(failure.here == Some(201) && failure.why.starts_with(&there), "{failure:?}");
    answering.join().unwrap();
}
