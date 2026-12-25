//! What the apps post to lazyrunner on localhost - structured logs as to a Seq, OpenTelemetry's spans and logs - over
//! plain HTTP/1.1: a request read whole within limits (its length said or in chunks, gzip or not), then answered.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const BIND_TRIES: usize = 3;
/// What one request may hold: its body, a header line, its headers.
pub(super) const MAX_BODY: usize = 10 * 1024 * 1024;
const MAX_HEADER_LINE: u64 = 8 * 1024;
const MAX_HEADERS: usize = 100;
/// Connections served at once, and how long one may wait for its next request.
const MAX_CONNECTIONS: usize = 32;
const IDLE: Duration = Duration::from_secs(120);
/// How long a refused connection's rest is read before it's closed, so the refusal reaches the client.
const DRAIN: Duration = Duration::from_secs(2);
const BAD_REQUEST: &str = "400 Bad Request";
const LENGTH_REQUIRED: &str = "411 Length Required";
const TOO_LARGE: &str = "413 Payload Too Large";
const UNSUPPORTED: &str = "415 Unsupported Media Type";
pub const JSON: &str = "application/json";
const GZIP: &str = "gzip";
const PLAIN: &str = "identity";
const CHUNKED: &str = "chunked";

/// A request as read: its method, its path without the query, its content type and its body, unpacked.
pub struct Posted {
    pub method: String,
    pub path: String,
    pub content: String,
    pub body: Vec<u8>,
}

impl Posted {
    /// The app a request to `endpoint` is from: posts go under the app's own path (`/<app key>/v1/logs`).
    pub fn app(&self, endpoint: &str) -> Option<&str> {
        let app = self.path.strip_suffix(endpoint).filter(|_| self.method.eq_ignore_ascii_case("POST"))?;
        Some(app.trim_matches('/'))
    }

    pub fn is_json(&self) -> bool {
        self.content.trim_start().to_ascii_lowercase().starts_with(JSON)
    }
}

/// What a request is answered: its status, and its body with what that is.
pub struct Answer {
    pub status: &'static str,
    pub content: &'static str,
    pub body: &'static str,
}

impl Answer {
    fn text(&self) -> String {
        let (status, content, body) = (self.status, self.content, self.body);
        format!("HTTP/1.1 {status}\r\nContent-Type: {content}\r\nContent-Length: {}\r\n\r\n{body}", body.len())
    }
}

/// Listens on a free localhost port, never on `taken`; `answer` is asked for each request.
pub fn listen(taken: Option<u16>, answer: impl Fn(Posted) -> Answer + Send + Sync + 'static) -> Option<u16> {
    let listener = (0..BIND_TRIES)
        .filter_map(|_| TcpListener::bind(("127.0.0.1", 0)).ok())
        .find(|listener| listener.local_addr().is_ok_and(|address| Some(address.port()) != taken))?;
    let port = listener.local_addr().ok()?.port();
    let (open, answer) = (Arc::new(AtomicUsize::new(0)), Arc::new(answer));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if !stream.peer_addr().is_ok_and(|peer| peer.ip().is_loopback()) {
                continue;
            }
            if open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                open.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let (answer, open) = (Arc::clone(&answer), Arc::clone(&open));
            std::thread::spawn(move || {
                serve(stream, &*answer);
                open.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    Some(port)
}

/// One connection: request after request, each answered at once; closed after a refusal. Read and written as it is,
/// never cloned: on Windows a clone passes on to the programs lazyrunner starts, which hold it open once it's closed
/// here and reset it when they end - an app stopped, another's events lost.
fn serve(stream: TcpStream, answer: &dyn Fn(Posted) -> Answer) {
    let _ = stream.set_read_timeout(Some(IDLE));
    let mut writer = &stream;
    let mut reader = BufReader::new(&stream);
    loop {
        let answered = match read_request(&mut reader) {
            Ok(None) => return,
            Ok(Some(posted)) => answer(posted).text(),
            Err(status) => {
                let _ = writer.write_all(Answer { status, content: JSON, body: "" }.text().as_bytes());
                close_gently(writer, &mut reader);
                return;
            }
        };
        if writer.write_all(answered.as_bytes()).is_err() {
            return;
        }
    }
}

/// Closes a refused connection without resetting it: this side says it's done, and what the client still sends is read
/// and dropped (up to [`MAX_BODY`], for [`DRAIN`] at most) - closing on unread data resets the connection on Windows,
/// and the client can lose the refusal.
fn close_gently(writer: &TcpStream, reader: &mut BufReader<&TcpStream>) {
    let _ = writer.shutdown(std::net::Shutdown::Write);
    let _ = reader.get_ref().set_read_timeout(Some(DRAIN));
    let _ = std::io::copy(&mut reader.by_ref().take(MAX_BODY as u64), &mut std::io::sink());
}

/// A line of at most [`MAX_HEADER_LINE`] bytes; `None` at the end of the stream.
fn read_line(reader: &mut impl BufRead) -> Result<Option<String>, &'static str> {
    let mut line = String::new();
    match reader.by_ref().take(MAX_HEADER_LINE).read_line(&mut line) {
        Ok(0) | Err(_) => Ok(None),
        Ok(_) if !line.ends_with('\n') => Err(BAD_REQUEST),
        Ok(_) => Ok(Some(line)),
    }
}

/// What a request's headers say of its body.
#[derive(Default)]
struct Headers {
    length: Option<usize>,
    is_chunked: bool,
    encoding: String,
    content: String,
}

impl Headers {
    fn read(&mut self, header: &str) -> Result<(), &'static str> {
        let Some((name, value)) = header.split_once(':') else { return Ok(()) };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "content-length" => self.length = Some(value.parse().map_err(|_| BAD_REQUEST)?),
            "transfer-encoding" => self.is_chunked = value.eq_ignore_ascii_case(CHUNKED),
            "content-encoding" => self.encoding = value.to_ascii_lowercase(),
            "content-type" => self.content = value.to_string(),
            _ => {}
        }
        Ok(())
    }
}

/// The next request on a connection, its size held to the limits; `None` once it's closed.
fn read_request(reader: &mut impl BufRead) -> Result<Option<Posted>, &'static str> {
    let Some(first) = read_line(reader)? else { return Ok(None) };
    let mut words = first.split_whitespace();
    let method = words.next().unwrap_or_default().to_string();
    let path = words.next().unwrap_or_default().split('?').next().unwrap_or_default().to_string();
    let mut headers = Headers::default();
    for _ in 0..=MAX_HEADERS {
        let Some(header) = read_line(reader)? else { return Ok(None) };
        if !header.trim().is_empty() {
            headers.read(&header)?;
            continue;
        }
        let sent = if headers.is_chunked { read_chunks(reader)? } else { read_whole(reader, headers.length)? };
        let Some(sent) = sent else { return Ok(None) };
        let body = unpacked(sent, &headers.encoding)?;
        return Ok(Some(Posted { method, path, content: headers.content, body }));
    }
    Err(BAD_REQUEST)
}

/// A body of `length` bytes; `None` when the connection ends before that.
fn read_whole(reader: &mut impl BufRead, length: Option<usize>) -> Result<Option<Vec<u8>>, &'static str> {
    let length = length.ok_or(LENGTH_REQUIRED)?;
    if length > MAX_BODY {
        return Err(TOO_LARGE);
    }
    let mut body = vec![0; length];
    Ok(reader.read_exact(&mut body).is_ok().then_some(body))
}

/// A body sent in chunks, each after its size in hex, the last one empty (Node's exporters don't say a length).
fn read_chunks(reader: &mut impl BufRead) -> Result<Option<Vec<u8>>, &'static str> {
    let mut body = Vec::new();
    loop {
        let Some(line) = read_line(reader)? else { return Ok(None) };
        let size = line.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(size, 16).map_err(|_| BAD_REQUEST)?;
        if size > MAX_BODY - body.len() {
            return Err(TOO_LARGE);
        }
        let start = body.len();
        body.resize(start + size, 0);
        if reader.read_exact(&mut body[start..]).is_err() {
            return Ok(None);
        }
        // The line end after a chunk; after the last one, the trailers up to an empty line.
        for _ in 0..=MAX_HEADERS {
            let Some(end) = read_line(reader)? else { return Ok(None) };
            if end.trim().is_empty() {
                break;
            }
            if size > 0 {
                return Err(BAD_REQUEST);
            }
        }
        if size == 0 {
            return Ok(Some(body));
        }
    }
}

/// `body` as it was before it was packed as `encoding` says, held to the same limit.
fn unpacked(body: Vec<u8>, encoding: &str) -> Result<Vec<u8>, &'static str> {
    match encoding {
        "" | PLAIN => Ok(body),
        GZIP => {
            let mut plain = Vec::new();
            let mut packed = flate2::read::MultiGzDecoder::new(body.as_slice()).take(MAX_BODY as u64 + 1);
            packed.read_to_end(&mut plain).map_err(|_| BAD_REQUEST)?;
            if plain.len() > MAX_BODY { Err(TOO_LARGE) } else { Ok(plain) }
        }
        _ => Err(UNSUPPORTED),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(request: &[u8]) -> Result<Option<Posted>, &'static str> {
        read_request(&mut BufReader::new(request))
    }

    fn gzip(body: &[u8]) -> Vec<u8> {
        let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        packed.write_all(body).unwrap();
        packed.finish().unwrap()
    }

    #[test]
    fn a_body_in_chunks_or_packed_is_read_as_it_was_and_the_next_request_after_it() {
        let two = "POST /api/v1/logs?x=1 HTTP/1.1\r\nTransfer-Encoding: chunked\r\nContent-Type: application/json; charset=utf-8\r\n\r\n4;a=b\r\nWiki\r\n5\r\npedia\r\n0\r\nX: y\r\n\r\nPOST /b/v1/logs HTTP/1.1\r\nContent-Length: 2\r\n\r\nok";
        let mut reader = BufReader::new(two.as_bytes());
        let first = read_request(&mut reader).unwrap().unwrap();
        assert_eq!(
            (first.app("/v1/logs"), first.body.as_slice(), first.is_json()),
            (Some("api"), &b"Wikipedia"[..], true)
        );
        let second = read_request(&mut reader).unwrap().unwrap();
        assert_eq!((second.app("/v1/logs"), second.body.as_slice(), second.is_json()), (Some("b"), &b"ok"[..], false));
        assert!(second.app("/v1/traces").is_none() && read_request(&mut reader).unwrap().is_none());
        let packed = gzip(b"the same");
        let head = format!("POST /a/x HTTP/1.1\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n", packed.len());
        assert_eq!(read(&[head.as_bytes(), &packed].concat()).unwrap().unwrap().body, b"the same");
    }

    #[test]
    fn what_is_too_big_or_cant_be_read_is_refused_however_its_sent() {
        let refused = |request: &[u8]| read(request).err();
        assert_eq!(refused(b"POST /a HTTP/1.1\r\n\r\n"), Some(LENGTH_REQUIRED));
        assert_eq!(refused(b"POST /a HTTP/1.1\r\nContent-Length: -1\r\n\r\n"), Some(BAD_REQUEST));
        assert_eq!(refused(b"POST /a HTTP/1.1\r\nContent-Length: 99999999999\r\n\r\n"), Some(TOO_LARGE));
        let chunked = |rest: &str| format!("POST /a HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n{rest}").into_bytes();
        assert_eq!(refused(&chunked("ffffffffffff\r\n")), Some(TOO_LARGE));
        assert_eq!(refused(&chunked("xyz\r\n")), Some(BAD_REQUEST));
        assert_eq!(refused(&chunked("2\r\nabcd\r\n")), Some(BAD_REQUEST));
        assert!(read(&chunked("5\r\nab")).unwrap().is_none(), "cut off");
        let sent = |encoding: &str, body: &[u8]| {
            let head =
                format!("POST /a HTTP/1.1\r\nContent-Encoding: {encoding}\r\nContent-Length: {}\r\n\r\n", body.len());
            [head.as_bytes(), body].concat()
        };
        assert_eq!(refused(&sent("br", b"x")), Some(UNSUPPORTED));
        assert_eq!(refused(&sent("gzip", b"not gzip")), Some(BAD_REQUEST));
        assert_eq!(refused(&sent("gzip", &gzip(&vec![b'a'; MAX_BODY + 1]))), Some(TOO_LARGE), "small packed, too big");
    }
}
