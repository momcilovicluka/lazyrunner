//! A trigger or a requeue through an app's own Hangfire dashboard (#120): lazyrunner never writes Hangfire's tables,
//! the dashboard asks Hangfire to do it. A dashboard page is read first for its antiforgery token - the
//! `csrf-header` and `csrf-token` meta tags Hangfire's layout writes, and the cookie ASP.NET set with it - then the
//! form its own buttons send is posted: `jobs[]=<id>` to `<path>/recurring/trigger` for a recurring job, to
//! `<path>/jobs/failed/requeue` for a failed one. Only this machine's apps are asked (`localhost`), no redirect is
//! followed but a move to https on this machine, and a dashboard that wants a sign-in lazyrunner can't give it - a 401,
//! a 403, a move to a sign-in page - is said plainly: lazyrunner never signs in.

use std::time::Duration;

/// What a dashboard is asked to do with a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A recurring job, run now.
    Trigger,
    /// A failed job, enqueued again.
    Requeue,
}

impl Kind {
    pub fn verb(self) -> &'static str {
        match self {
            Self::Trigger => "trigger",
            Self::Requeue => "requeue",
        }
    }
}

/// One job sent to a dashboard: what's asked, the job's id, the app's address (`http://localhost:5000`) and the
/// dashboard's path (`/hangfire`), and the app's key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub kind: Kind,
    pub id: String,
    pub base: String,
    pub path: String,
    pub app: String,
}

/// Each command's page (its token comes from there) and the action its button posts to, under the dashboard's path.
const TRIGGER_PAGE: &str = "/recurring";
const TRIGGER_ACTION: &str = "/recurring/trigger";
const REQUEUE_PAGE: &str = "/jobs/failed";
const REQUEUE_ACTION: &str = "/jobs/failed/requeue";
/// The form's field, as Hangfire's batch commands read it (`jobs[]`, encoded).
const JOBS_FIELD: &str = "jobs%5B%5D";
/// The header the token goes in when the page names none: ASP.NET's own.
const DEFAULT_HEADER: &str = "RequestVerificationToken";
const FORM: &str = "application/x-www-form-urlencoded";
const AJAX: (&str, &str) = ("X-Requested-With", "XMLHttpRequest");
const TIMEOUT: Duration = Duration::from_secs(15);
/// The page's bytes read at most, looking for its token.
const MOST_PAGE: u64 = 2_000_000;
/// Words in a redirect's address that mean a sign-in page.
const SIGN_IN: [&str; 5] = ["login", "signin", "sign-in", "account", "auth"];
const HTTP: &str = "http://";
const HTTPS: &str = "https://";

impl Command {
    fn page(&self) -> &'static str {
        match self.kind {
            Kind::Trigger => TRIGGER_PAGE,
            Kind::Requeue => REQUEUE_PAGE,
        }
    }

    fn action(&self) -> &'static str {
        match self.kind {
            Kind::Trigger => TRIGGER_ACTION,
            Kind::Requeue => REQUEUE_ACTION,
        }
    }

    /// The form posted: the job's id as `jobs[]`.
    pub fn form(&self) -> String {
        format!("{JOBS_FIELD}={}", encode(&self.id))
    }

    /// A dashboard page in the browser: `page` under the dashboard's path (`/recurring`, `/jobs/details/42`).
    pub fn browser_url(base: &str, path: &str, page: &str) -> String {
        format!("{base}{path}{page}")
    }
}

/// A form value, percent-encoded.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (byte as char).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// The antiforgery token a dashboard page carries: the header it goes in and its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub header: String,
    pub value: String,
}

/// A `<meta name="name" content="...">`'s content, either order of the two, HTML entities read.
fn meta(page: &str, name: &str) -> Option<String> {
    let lower = page.to_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find("<meta") {
        let start = from + at;
        let end = lower[start..].find('>').map_or(lower.len(), |end| start + end);
        let tag = &page[start..end];
        from = end;
        if attribute(tag, "name").is_some_and(|value| value.eq_ignore_ascii_case(name)) {
            return attribute(tag, "content").map(|value| entities(&value));
        }
    }
    None
}

/// A tag's attribute's value, quoted either way.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(name) {
        let after = from + at + name.len();
        from = after;
        let before = lower[..from - name.len()].chars().last();
        if before.is_some_and(|c| !c.is_whitespace()) {
            continue;
        }
        let rest = tag[after..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else { continue };
        let rest = rest.trim_start();
        let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let value = &rest[1..];
        return value.find(quote).map(|end| value[..end].to_string());
    }
    None
}

/// HTML's entities as Razor writes them in an attribute.
fn entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(end) = tail.find(';').filter(|end| *end <= 8) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let name = &tail[1..end];
        let decoded = match name {
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "lt" => Some('<'),
            "gt" => Some('>'),
            _ => name
                .strip_prefix("#x")
                .or_else(|| name.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|decimal| decimal.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The antiforgery token a dashboard page carries, when it carries one (a dashboard that ignores antiforgery has none).
pub fn token(page: &str) -> Option<Token> {
    let value = meta(page, "csrf-token").filter(|value| !value.is_empty())?;
    let header = meta(page, "csrf-header").filter(|header| !header.is_empty()).unwrap_or(DEFAULT_HEADER.into());
    Some(Token { header, value })
}

/// The `Cookie` header that sends back what `Set-Cookie` set: each cookie's name and value.
pub fn cookies<'a>(set: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let pairs: Vec<&str> = set
        .into_iter()
        .filter_map(|cookie| cookie.split(';').next().map(str::trim))
        .filter(|pair| pair.contains('='))
        .collect();
    (!pairs.is_empty()).then(|| pairs.join("; "))
}

/// Why the dashboard didn't do it, by what it answered (`location` a redirect's): none when it did.
pub fn refusal(status: u16, location: Option<&str>, path: &str) -> Option<String> {
    let sign_in = || {
        let place = location.unwrap_or_default();
        let lower = place.to_lowercase();
        let page = if SIGN_IN.iter().any(|word| lower.contains(word)) { "a sign-in page" } else { "another page" };
        format!(
            "the dashboard sends it to {page} ({place}) - it wants a sign-in lazyrunner can't give; trigger it there"
        )
    };
    match status {
        200..=299 => None,
        300..=399 => Some(sign_in()),
        401 | 403 => Some(format!(
            "the dashboard refused it ({status}) - it wants a sign-in or a role lazyrunner can't give; do it in the \
             dashboard"
        )),
        404 => Some(format!("no Hangfire dashboard answers at {path} (404)")),
        422 => Some("the dashboard didn't take the job's id (422)".into()),
        _ => Some(format!("the dashboard answered {status}")),
    }
}

/// Whether a redirect only moves the same page to https on this machine (`UseHttpsRedirection`).
fn to_https(location: &str, url: &str) -> bool {
    let local = super::requests::is_local(location) && location.starts_with(HTTPS);
    let path = |address: &str| address.splitn(4, '/').nth(3).map(str::to_string);
    local && url.starts_with(HTTP) && path(location) == path(url)
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().disable_verification(true).build();
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .tls_config(tls)
        .build()
        .into()
}

type Response = ureq::http::Response<ureq::Body>;

fn location(response: &Response) -> Option<String> {
    response.headers().get("location").and_then(|value| value.to_str().ok()).map(str::to_string)
}

/// The dashboard's page: its address (https after a move there), what it answered, and the response.
fn page(agent: &ureq::Agent, command: &Command) -> Result<(String, Response), String> {
    let mut base = command.base.clone();
    for _ in 0..2 {
        let url = format!("{base}{}{}", command.path, command.page());
        let response = agent.get(&url).call().map_err(|error| format!("the dashboard can't be reached: {error}"))?;
        match location(&response).filter(|_| response.status().is_redirection()) {
            Some(moved) if to_https(&moved, &url) => {
                base = moved.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
            }
            _ => return Ok((base, response)),
        }
    }
    Err("the dashboard keeps moving its page".into())
}

/// Sends `command` to its app's dashboard: its page read for the token and cookie, then its form posted.
pub fn send(command: &Command) -> Result<(), String> {
    let base = &command.base;
    if !super::requests::is_local(base) {
        return Err(format!("{base} isn't an app on this machine"));
    }
    let agent = agent();
    let (base, mut response) = page(&agent, command)?;
    if let Some(why) = refusal(response.status().as_u16(), location(&response).as_deref(), &command.path) {
        return Err(why);
    }
    let set: Vec<String> = response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok().map(str::to_string))
        .collect();
    let mut text = String::new();
    let mut reader = std::io::Read::take(response.body_mut().as_reader(), MOST_PAGE);
    std::io::Read::read_to_string(&mut reader, &mut text).map_err(|error| error.to_string())?;
    let url = format!("{base}{}{}", command.path, command.action());
    let mut request = ureq::http::Request::builder().method("POST").uri(&url).header("Content-Type", FORM);
    request = request.header(AJAX.0, AJAX.1);
    if let Some(token) = token(&text) {
        request = request.header(token.header.as_str(), token.value.as_str());
    }
    if let Some(cookie) = cookies(set.iter().map(String::as_str)) {
        request = request.header("Cookie", cookie.as_str());
    }
    let request = request.body(command.form()).map_err(|error| error.to_string())?;
    let answered = agent.run(request).map_err(|error| format!("the dashboard can't be reached: {error}"))?;
    match refusal(answered.status().as_u16(), location(&answered).as_deref(), &command.path) {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use super::*;

    /// A dashboard page as Hangfire's layout writes it, with ASP.NET's antiforgery on.
    const PAGE: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
    <title>Recurring jobs – Hangfire Dashboard</title>
    <meta http-equiv="X-UA-Compatible" content="IE=edge">
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <meta name="robots" content="none">
     <meta name="csrf-header" content="RequestVerificationToken">
     <meta name="csrf-token" content="CfDJ8Abc-123_x&#x2B;Y&amp;Z">
</head>
<body>...</body>
</html>"#;

    fn command(kind: Kind, base: String) -> Command {
        Command { kind, id: "nightly cleanup".into(), base, path: "/hangfire".into(), app: "orders".into() }
    }

    #[test]
    fn the_token_comes_from_the_pages_meta_tags() {
        let token = token(PAGE).unwrap();
        assert_eq!(token.header, "RequestVerificationToken");
        assert_eq!(token.value, "CfDJ8Abc-123_x+Y&Z", "entities read");
        let reversed = r#"<meta content='T0k3n' name='CSRF-TOKEN' /><meta content="X-XSRF" name="csrf-header">"#;
        assert_eq!(super::token(reversed), Some(Token { header: "X-XSRF".into(), value: "T0k3n".into() }));
        let headerless = r#"<meta name="csrf-token" content="abc">"#;
        assert_eq!(super::token(headerless).unwrap().header, DEFAULT_HEADER);
        assert_eq!(super::token("<html><meta name=\"robots\" content=\"none\"></html>"), None, "antiforgery off");
    }

    #[test]
    fn the_cookies_go_back_without_their_attributes() {
        let set = [".AspNetCore.Antiforgery.x1=abc; path=/; samesite=strict; httponly", "theme=dark; Path=/"];
        assert_eq!(cookies(set).as_deref(), Some(".AspNetCore.Antiforgery.x1=abc; theme=dark"));
        assert_eq!(cookies([]), None);
    }

    #[test]
    fn what_the_dashboard_answers_says_why_not() {
        assert_eq!(refusal(204, None, "/hangfire"), None);
        assert!(refusal(401, None, "/hangfire").unwrap().contains("sign-in or a role"));
        assert!(refusal(403, None, "/hangfire").unwrap().contains("(403)"));
        let moved = refusal(302, Some("/Account/Login?ReturnUrl=%2Fhangfire"), "/hangfire").unwrap();
        assert!(moved.contains("a sign-in page") && moved.contains("can't give"), "{moved}");
        assert!(refusal(404, None, "/jobs").unwrap().contains("at /jobs"));
        assert!(refusal(422, None, "/hangfire").unwrap().contains("job's id"));
    }

    #[test]
    fn the_form_and_the_routes_are_hangfires_own() {
        let trigger = command(Kind::Trigger, "http://localhost:5000".into());
        assert_eq!(trigger.form(), "jobs%5B%5D=nightly%20cleanup");
        assert_eq!((trigger.page(), trigger.action()), ("/recurring", "/recurring/trigger"));
        let requeue = Command { id: "42".into(), ..command(Kind::Requeue, "http://localhost:5000".into()) };
        assert_eq!((requeue.page(), requeue.action()), ("/jobs/failed", "/jobs/failed/requeue"));
        let page = Command::browser_url("http://localhost:5000", "/hangfire", "/jobs/details/42");
        assert_eq!(page, "http://localhost:5000/hangfire/jobs/details/42");
        assert!(to_https("https://localhost:5001/hangfire/recurring", "http://localhost:5000/hangfire/recurring"));
        assert!(!to_https("https://login.example.com/hangfire/recurring", "http://localhost:5000/hangfire/recurring"));
        assert!(!to_https("https://localhost:5001/Account/Login", "http://localhost:5000/hangfire/recurring"));
    }

    /// A dashboard on this machine: its page with a token and a cookie, then the post - what it was sent, kept.
    fn dashboard(answer: &'static str) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (told, heard) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for reply in [None, Some(answer)] {
                let Ok((mut stream, _)) = listener.accept() else { return };
                stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut asked = Vec::new();
                let mut chunk = [0; 4096];
                while !String::from_utf8_lossy(&asked).contains("\r\n\r\n")
                    || (reply.is_some() && !String::from_utf8_lossy(&asked).contains("jobs%5B%5D="))
                {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => asked.extend_from_slice(&chunk[..read]),
                    }
                }
                let _ = told.send(String::from_utf8_lossy(&asked).to_string());
                let response = match reply {
                    None => format!(
                        "HTTP/1.1 200 OK\r\nSet-Cookie: .AspNetCore.Antiforgery.x1=abc; path=/; httponly\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{PAGE}",
                        PAGE.len()
                    ),
                    Some(answer) => answer.to_string(),
                };
                let _ = stream.write_all(response.as_bytes());
            }
        });
        (format!("http://127.0.0.1:{port}"), heard)
    }

    #[test]
    fn a_trigger_reads_the_page_and_posts_the_form_with_the_token_and_cookie() {
        let (base, heard) = dashboard("HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        send(&command(Kind::Trigger, base)).unwrap();
        let page = heard.recv().unwrap();
        assert!(page.starts_with("GET /hangfire/recurring "), "{page}");
        let post = heard.recv().unwrap();
        assert!(post.starts_with("POST /hangfire/recurring/trigger "), "{post}");
        let lower = post.to_lowercase();
        assert!(lower.contains("requestverificationtoken: cfdj8abc-123_x+y&z"), "{post}");
        assert!(lower.contains("cookie: .aspnetcore.antiforgery.x1=abc"), "{post}");
        assert!(post.ends_with("jobs%5B%5D=nightly%20cleanup"), "{post}");
    }

    #[test]
    fn a_dashboard_that_wants_a_sign_in_is_refused_plainly() {
        let (base, _heard) = dashboard("HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let refused = send(&command(Kind::Requeue, base)).unwrap_err();
        assert!(refused.contains("(401)") && refused.contains("can't give"), "{refused}");
        let elsewhere = send(&command(Kind::Trigger, "http://example.com".into())).unwrap_err();
        assert!(elsewhere.contains("isn't an app on this machine"), "{elsewhere}");
    }
}
