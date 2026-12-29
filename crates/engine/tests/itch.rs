//! itch.io's downloads against the lab's fake itch.io (`mdm_labserver::itch`): its host names
//! resolve to the lab server, which answers as itch.io does (a page without a file's address, a
//! button that asks for one, addresses refused with 403 soon after), over plain http on the lab's
//! port. The browser hands over the signed address; the game's page comes as the tab the download
//! was started from (`Options::page`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use mdm_engine::hosts::HostLimits;
use mdm_engine::{Destination, Download, Error, Options, Outcome, Request};
use mdm_labserver::{Config, Faults, LabServer, LogEntry, content, itch};
use reqwest::header::{HeaderMap, HeaderValue, REFERER};

const SIZE: usize = 3 << 20;
/// The requests an address answers: the look for a fresh one, both connections, and one more, so
/// that a fresh one is always good for something. `SIZE` takes more.
const USES: u64 = 4;

async fn server(faults: &str) -> LabServer {
    LabServer::start(Config {
        faults: Faults::parse(faults).unwrap(),
        ..Config::default()
    })
    .await
    .unwrap()
}

/// itch.io's hosts at the lab server; the tab the download came from, when given.
fn opts(s: &LabServer, game: Option<&str>) -> Options {
    Options {
        hosts: itch::HOSTS
            .iter()
            .map(|h| (h.to_string(), vec!["127.0.0.1".parse().unwrap()]))
            .collect(),
        retry_delay: Duration::from_millis(50),
        max_connections: 2,
        page: game.map(|g| itch::page(s.addr().port(), g).parse().unwrap()),
        ..Options::default()
    }
}

/// The browser's Referer: the site's address alone (its referrer policy).
fn headers(s: &LabServer) -> HeaderMap {
    let mut h = HeaderMap::new();
    let site = format!("http://{}:{}/", itch::SITE, s.addr().port());
    h.insert(REFERER, HeaderValue::from_str(&site).unwrap());
    h
}

/// The browser's address of the file, good for `uses` requests.
fn request(s: &LabServer, uses: u64, dir: &std::path::Path) -> Request {
    Request {
        url: itch::link(s.addr().port(), uses, SIZE).parse().unwrap(),
        headers: headers(s),
        dest: Destination::Dir(dir.to_owned()),
    }
}

fn check(out: &Outcome) {
    let data = std::fs::read(&out.path).unwrap();
    let mut want = vec![0; SIZE];
    content::fill(0, 0, &mut want);
    assert!(data == want, "content mismatch, {} bytes", data.len());
}

fn count(s: &LabServer, outcome: &str) -> usize {
    let of = |e: &&LogEntry| e.outcome == outcome;
    s.log().iter().filter(of).count()
}

/// #2730: the address expires while the download still asks for parts of the file (connections
/// that broke and reconnect) and is refused with 403: the game's page is asked for a fresh one, as
/// its Download button asks, and the download goes on to the end. A free game, and a bought one,
/// whose page holds the purchase's key.
#[tokio::test]
async fn an_address_that_expires_mid_download_is_renewed_from_the_games_page() {
    for bought in [false, true] {
        let s = server("rate=1M&drop_after=256K").await;
        let game = itch::game(USES, bought);
        let dir = tempfile::tempdir().unwrap();
        let limits = Arc::new(HostLimits::default());
        let options = Options {
            host_limits: Some(limits.clone()),
            ..opts(&s, Some(&game))
        };
        let out = Download::start(request(&s, USES, dir.path()), options)
            .wait()
            .await
            .unwrap_or_else(|e| panic!("bought {bought}: {e}"));
        check(&out);
        assert!(count(&s, "expired") > 1, "addresses expired on the way");
        // Their refusals taught nothing about how many connections the host allows.
        assert_eq!(limits.learned(), vec![]);
        // The page and its button, once for each address.
        assert!(count(&s, "api") > 0);
        assert_eq!(count(&s, "api"), count(&s, "page"));
    }
}

/// A download started after its address expired (it waited in a queue): the page gives the file.
/// Its next address is the page's again, not the one it began with.
#[tokio::test]
async fn a_download_started_late_begins_with_a_fresh_address() {
    let s = server("rate=1M&drop_after=384K").await;
    let game = itch::game(USES, false);
    let dir = tempfile::tempdir().unwrap();
    let out = Download::start(request(&s, 0, dir.path()), opts(&s, Some(&game)))
        .wait()
        .await
        .unwrap();
    check(&out);
    assert!(count(&s, "api") > 1, "renewed more than once");
}

/// Stopped after its address was renewed, and resumed once that one expired too: the page is asked
/// again, though the download no longer has the address it began with.
#[tokio::test]
async fn a_resumed_download_is_renewed_again() {
    let s = server("rate=512K&drop_after=384K").await;
    let game = itch::game(USES, false);
    let dir = tempfile::tempdir().unwrap();
    let dl = Download::start(request(&s, USES, dir.path()), opts(&s, Some(&game)));
    let deadline = Instant::now() + Duration::from_secs(20);
    while count(&s, "api") == 0 {
        assert!(Instant::now() < deadline, "the address was never renewed");
        // sleep-ok: the pause between looks at the download's progress, under a deadline.
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    dl.cancel();
    assert!(matches!(dl.wait().await, Err(Error::Cancelled)));
    let state = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().ends_with(".mdm.json"))
        .expect("a resume state");
    itch::expire(s.addr().port());
    let before = count(&s, "api");
    let out = Download::resume(state, headers(&s), opts(&s, Some(&game)))
        .unwrap()
        .wait()
        .await
        .unwrap();
    check(&out);
    assert!(count(&s, "api") > before, "renewed after the stop");
}

/// No page known, or a purchase's page without its key: the download says its address expired.
#[tokio::test]
async fn without_a_page_that_gives_it_the_address_has_expired() {
    let s = server("rate=1M&drop_after=384K").await;
    let mut signed_out = opts(&s, None);
    let shop = format!(
        "http://{}:{}/{}",
        itch::SITE,
        s.addr().port(),
        itch::game(USES, true)
    );
    signed_out.page = Some(shop.parse().unwrap());
    for options in [opts(&s, None), signed_out] {
        let dir = tempfile::tempdir().unwrap();
        let end = Download::start(request(&s, USES, dir.path()), options)
            .wait()
            .await;
        assert!(matches!(end, Err(Error::LinkExpired)), "{end:?}");
    }
    assert_eq!(count(&s, "api"), 1, "the page's button asked once");
}
