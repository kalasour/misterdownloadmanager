//! What a torrent's windows and its row say of the others sharing it (#2738): the seeds (those
//! with the whole torrent) apart from the peers still downloading it, what was sent since it
//! last started beside the total, and each peer's country and connection. The desktop's progress
//! window, the download list and the phone's torrent page read the same words here.
//!
//! A peer's country comes from the table shipped with MDM ([`crate::whereis::of_address`]): its
//! address is never sent anywhere to ask.

use std::net::SocketAddr;

use mdm_torrent::{Peer, Phase, Stats};

use crate::model::{Item, Status};
use crate::torrents::ShareNow;

/// How many others have the whole torrent, as last counted: its trackers' count or those met,
/// the larger (`Stats::other_seeds`). It stays while the torrent is stopped. None for anything
/// but a torrent, and for one that isn't running while none was ever counted: nobody asked, which
/// isn't "no seeds".
pub fn seeds(it: &Item) -> Option<u32> {
    let known = it.torrent.as_ref()?.other_seeds;
    let running = it.live.is_some()
        || it.status == Status::Downloading
        || matches!(it.sharing, ShareNow::On { .. } | ShareNow::Metered);
    (running || known > 0).then_some(known)
}

/// [`seeds`] as the list's Seeds column and the General tab write it; blank when not known.
pub fn seeds_text(it: &Item) -> String {
    seeds(it).map_or(String::new(), |n| crate::i18n::integer(u64::from(n)))
}

/// The peers connected now, the seeds among them apart from the others, and all those heard of.
pub fn peers_text(s: &Stats) -> String {
    let n = |n: usize| crate::i18n::integer(n as u64);
    crate::i18n::fmt(
        // i18n: a torrent's peers: {live} = connected now; of those, {seeds} have the whole torrent and {others} are still downloading it; {known} = peers heard of
        crate::i18n::t("{live} connected (seeds: {seeds}, others: {others}), {known} known"),
        &[
            ("live", &n(s.peers_live)),
            ("seeds", &n(s.seeds_live)),
            ("others", &n(s.peers_live.saturating_sub(s.seeds_live))),
            ("known", &n(s.peers_seen)),
        ],
    )
}

/// What a torrent sent: `total` in all its runs and, while it runs, how much of it since it last
/// started (librqbit's count begins again at 0 at each start and resume).
pub fn sent_text(total: u64, s: Option<&Stats>) -> String {
    let now = s
        .filter(|s| matches!(s.phase, Phase::Downloading | Phase::Finished))
        .map(|s| s.uploaded);
    let Some(now) = now else {
        return crate::model::size(total);
    };
    crate::i18n::fmt(
        // i18n: how much a torrent sent to others: {total} = in all, {now} = the part sent since it last started ("1.2 GB in all, 300 MB since it last started")
        crate::i18n::t("{total} in all, {now} since it last started"),
        &[
            // The total is added up every few seconds: never less than its own part.
            ("total", &crate::model::size(total.max(now))),
            ("now", &crate::model::size(now)),
        ],
    )
}

/// How the connection to a peer is made, in words: its protocol, and encrypted or incoming when
/// it is.
pub fn connection_text(q: &Peer) -> String {
    let mut parts: Vec<&str> = Vec::new();
    match q.kind.as_deref() {
        Some("tcp") => parts.push("TCP"),
        Some("utp") => parts.push("uTP"),
        Some("socks") => parts.push("SOCKS"),
        _ => {}
    }
    if q.encrypted {
        // i18n: a torrent's Peers tab, the Connection column: the connection to this peer is encrypted (after its protocol: "uTP · encrypted")
        parts.push(crate::i18n::t("encrypted"));
    }
    if q.incoming {
        // i18n: a torrent's Peers tab, the Connection column: this peer connected to this computer, not the other way round (after its protocol: "TCP · incoming")
        parts.push(crate::i18n::t("incoming"));
    }
    parts.join(" · ")
}

/// Where a peer is: its country's name, or "this computer", "the local network" or "unknown",
/// and the country for its flag. The words are "..." for the moment the table loads, blank when
/// the address isn't one.
pub fn country(q: &Peer) -> (String, Option<mdm_geo::Country>) {
    if !mdm_geo::ready() {
        return (LOADING.to_owned(), None);
    }
    match q.addr.parse::<SocketAddr>() {
        Ok(a) => crate::whereis::of_address(a.ip()).unwrap_or_else(|| (LOADING.to_owned(), None)),
        Err(_) => (String::new(), None),
    }
}

const LOADING: &str = "...";

/// Unpack the countries' table, off the window's thread, once a window lists `peers`, and draw
/// again when it may be there. Once a frame, not for each peer.
pub fn load_countries(ctx: &egui::Context, peers: &[Peer]) {
    if !peers.is_empty() && !mdm_geo::ready() {
        mdm_geo::prepare();
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

/// The desktop's Peers tab: its rows (Address, Country, Client, Connection, Received, Sent), the
/// web seeds (#2155) after the peers so that a row's index stays its peer's, and each row's
/// country for its flag.
pub fn rows(
    peers: &[Peer],
    web_seeds: &[mdm_torrent::WebSeed],
) -> (Vec<Vec<String>>, Vec<Option<mdm_geo::Country>>) {
    let mut flags = Vec::with_capacity(peers.len());
    let mut rows: Vec<Vec<String>> = peers
        .iter()
        .map(|q| {
            let (words, flag) = country(q);
            flags.push(flag);
            vec![
                q.addr.clone(),
                words,
                q.client.clone().unwrap_or_default(),
                connection_text(q),
                crate::model::size(q.fetched),
                crate::model::size(q.uploaded),
            ]
        })
        .collect();
    rows.extend(web_seeds.iter().map(|w| {
        vec![
            w.url.clone(),
            String::new(),
            crate::torrents::web_seed_text(w).to_owned(),
            String::new(),
            crate::model::size(w.fetched),
            String::new(),
        ]
    }));
    (rows, flags)
}

/// The phone's line under a peer's address: what the desktop's columns say, the blank ones left
/// out.
pub fn phone_line(q: &Peer) -> String {
    let (place, _) = country(q);
    let sizes = [
        crate::i18n::ltr(&crate::model::size(q.fetched)),
        crate::i18n::ltr(&crate::model::size(q.uploaded)),
    ];
    let client = q.client.as_deref().map(crate::i18n::isolate);
    [
        client.unwrap_or_default(),
        place,
        connection_text(q),
        format!("↓ {}", sizes[0]),
        format!("↑ {}", sizes[1]),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(addr: &str) -> Peer {
        Peer {
            addr: addr.into(),
            client: None,
            fetched: 0,
            uploaded: 0,
            kind: None,
            encrypted: false,
            incoming: false,
        }
    }

    fn stats(phase: Phase) -> Stats {
        Stats {
            phase,
            checked: None,
            done: 0,
            total: 0,
            uploaded: 0,
            fetched: 0,
            down_speed: 0.0,
            up_speed: 0.0,
            file_done: Vec::new(),
            peers_live: 0,
            seeds_live: 0,
            peers_seen: 0,
            other_seeds: 0,
            error: None,
        }
    }

    /// The table unpacked (a window's first frames show "..." instead of waiting).
    fn table_ready() {
        mdm_geo::country("8.8.8.8".parse().unwrap());
        assert!(mdm_geo::ready());
    }

    #[test]
    fn connected_seeds_are_said_apart_from_the_other_peers() {
        let mut s = stats(Phase::Downloading);
        (s.peers_live, s.seeds_live, s.peers_seen) = (10, 3, 140);
        assert_eq!(
            peers_text(&s),
            "10 connected (seeds: 3, others: 7), 140 known"
        );
        // Read a moment apart, the seeds can be one ahead: never fewer than none.
        (s.peers_live, s.seeds_live) = (0, 1);
        assert_eq!(
            peers_text(&s),
            "0 connected (seeds: 1, others: 0), 140 known"
        );
    }

    #[test]
    fn what_was_sent_since_the_last_start_is_beside_the_total() {
        let mut s = stats(Phase::Finished);
        s.uploaded = 2048;
        let size = crate::model::size;
        assert_eq!(
            sent_text(10_240, Some(&s)),
            format!(
                "{} in all, {} since it last started",
                size(10_240),
                size(2048)
            )
        );
        // The total, added up later, is never shown as less than its part.
        assert_eq!(
            sent_text(0, Some(&s)),
            format!(
                "{} in all, {} since it last started",
                size(2048),
                size(2048)
            )
        );
        // Not running: the total alone.
        assert_eq!(sent_text(10_240, None), size(10_240));
        for phase in [Phase::Paused, Phase::Checking, Phase::Error] {
            assert_eq!(sent_text(10_240, Some(&stats(phase))), size(10_240));
        }
    }

    #[test]
    fn a_connection_is_said_in_words() {
        let mut q = peer("8.8.8.8:6881");
        assert_eq!(connection_text(&q), "");
        q.kind = Some("utp".into());
        assert_eq!(connection_text(&q), "uTP");
        (q.encrypted, q.incoming) = (true, true);
        assert_eq!(connection_text(&q), "uTP · encrypted · incoming");
        (q.kind, q.encrypted) = (Some("tcp".into()), false);
        assert_eq!(connection_text(&q), "TCP · incoming");
    }

    /// The name is always there beside the flag; an address without a country says what it is.
    #[test]
    fn each_peer_has_its_country_in_words() {
        table_ready();
        let of = |addr: &str| {
            let (words, flag) = country(&peer(addr));
            (words, flag.map(|c| c.code().to_owned()))
        };
        let us = ("United States".to_owned(), Some("US".to_owned()));
        assert_eq!(of("8.8.8.8:51413"), us);
        assert_eq!(of("[::ffff:8.8.8.8]:51413"), us);
        assert!(of("[2001:4860:4860::8888]:6881").1.is_some());
        assert_eq!(of("127.0.0.1:6881"), ("this computer".to_owned(), None));
        assert_eq!(
            of("192.168.1.7:6881"),
            ("the local network".to_owned(), None)
        );
        assert_eq!(of("not an address"), (String::new(), None));
    }

    #[test]
    fn the_rows_are_the_peers_then_the_web_seeds() {
        table_ready();
        let mut q = peer("1.0.0.1:6881");
        (q.client, q.kind) = (Some("qB 5.0".into()), Some("tcp".into()));
        q.fetched = 4096;
        let web = mdm_torrent::WebSeed {
            url: "https://example.com/f".into(),
            fetched: 1024,
            busy: false,
            error: None,
        };
        let (rows, flags) = rows(&[q.clone()], &[web]);
        let size = crate::model::size;
        assert_eq!(
            rows[0],
            [
                "1.0.0.1:6881",
                "Australia",
                "qB 5.0",
                "TCP",
                &size(4096),
                &size(0)
            ]
        );
        assert_eq!(
            rows[1],
            ["https://example.com/f", "", "Web seed", "", &size(1024), ""]
        );
        assert_eq!(flags.len(), 1, "a web seed has no flag");
        assert_eq!(flags[0].unwrap().code(), "AU");
        // The phone's line says the same, without the blanks.
        let line = phone_line(&q);
        assert!(line.contains("qB 5.0") && line.contains(" · Australia · TCP · ↓ "));
        q.client = None;
        assert!(phone_line(&q).starts_with("Australia · TCP"));
    }
}
