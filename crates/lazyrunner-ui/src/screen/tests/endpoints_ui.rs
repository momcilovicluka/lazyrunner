//! The endpoints tab's table (H, Tab): a name too long for its column says so.

use lazyrunner_core::run::requests::Finished;
use serde_json::json;

use super::{screen, with_requests};

/// Fifteen folders of eight characters: longer than any width below leaves a name.
const LONG: &str = "/folder01/folder02/folder03/folder04/folder05/folder06/folder07/folder08/folder09/folder10/folder11/\
                    folder12/folder13/folder14/folder15";

#[tokio::test]
async fn an_endpoints_name_that_doesnt_fit_ends_in_an_ellipsis_at_every_width() {
    let mut screen = screen("endpoints-cut", json!({}));
    with_requests(&mut screen);
    let request =
        Finished { method: "GET".into(), path: LONG.into(), status: 200, ms: Some(5.0), ..Finished::default() };
    screen.controller.requests.add("orders", request, jiff::ZonedDateTime::now());
    screen.press("H Tab");
    for width in [80, 100, 118, 120, 150] {
        let frame = screen.render(width, 40);
        let row = frame.lines().find(|line| line.contains("/folder01")).unwrap_or_else(|| panic!("{width}: {frame}"));
        let name = row.split_whitespace().find(|word| word.starts_with("/folder01")).unwrap();
        assert!(name.ends_with('…'), "{width}: {row}");
    }
}
