//! Which addresses a request to an app on this machine tries. `localhost` is [::1] first, and Windows takes two seconds
//! to say nothing listens there: an app on 127.0.0.1 only would seem that slow.

use std::net::{Ipv6Addr, SocketAddr, TcpStream};
use std::time::Duration;

use ureq::config::IpFamily;
use ureq::http::Uri;
use ureq::http::uri::Scheme;

const PROBE_TIMEOUT: Duration = Duration::from_millis(250);
const HTTP_PORT: u16 = 80;
const HTTPS_PORT: u16 = 443;

/// The addresses to try for `uri`: only IPv4 when it's `localhost` and nothing listens on [::1].
pub(super) fn family(uri: &Uri) -> IpFamily {
    if !uri.host().is_some_and(|host| host.eq_ignore_ascii_case("localhost")) {
        return IpFamily::Any;
    }
    let usual = if uri.scheme() == Some(&Scheme::HTTPS) { HTTPS_PORT } else { HTTP_PORT };
    let address = SocketAddr::from((Ipv6Addr::LOCALHOST, uri.port_u16().unwrap_or(usual)));
    match TcpStream::connect_timeout(&address, PROBE_TIMEOUT) {
        Ok(_) => IpFamily::Any,
        Err(_) => IpFamily::Ipv4Only,
    }
}

/// [`family`] of a URL as text; one that isn't a URL fails when it's sent.
pub(super) fn family_of(url: &str) -> IpFamily {
    url.parse().map_or(IpFamily::Any, |uri| family(&uri))
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn localhost_is_ipv4_only_when_nothing_listens_on_ipv6() {
        let app = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = app.local_addr().unwrap().port();
        assert_eq!(family_of(&format!("http://localhost:{port}/api")), IpFamily::Ipv4Only);
        assert_eq!(family_of(&format!("http://127.0.0.1:{port}/api")), IpFamily::Any, "it's said already");
        assert_eq!(family_of("not a url"), IpFamily::Any);
    }

    #[test]
    fn an_app_on_ipv4_only_is_timed_without_the_wait_for_ipv6() {
        use std::io::{Read, Write};
        let app = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://localhost:{}/api", app.local_addr().unwrap().port());
        std::thread::spawn(move || {
            let (mut stream, _) = app.accept().unwrap();
            let _ = stream.read(&mut [0; 1024]);
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").unwrap();
            stream.shutdown(std::net::Shutdown::Write).unwrap();
            let _ = stream.read_to_end(&mut Vec::new());
        });
        let (status, ms) = crate::run::requests::send("GET", &url, &[], None).unwrap();
        assert!(status == 200 && ms < 1500.0, "{status} in {ms} ms");
    }
}
