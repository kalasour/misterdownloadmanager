//! A torrent's info hash on its own (#2738), as forums share it: 40 hex digits or 32 Base32
//! letters, read as the magnet link `magnet:?xt=urn:btih:<hash>`. Such a link names no tracker:
//! the DHT and the person's own trackers find the peers.
//!
//! By its shape alone, a bare hash is also a Git commit's id or a file's SHA-1, and 32 Base32
//! letters are also the key of a two-step sign-in. So a bare one is a torrent only where someone
//! gives it to MDM as an address ([`typed`]); where MDM looks at the clipboard by itself, only a
//! text that says it is a torrent's hash ([`named`]). Looking a torrent up asks strangers for it.

/// The magnet link for a hash typed or pasted as an address: bare, or with its name.
pub fn typed(text: &str) -> Option<String> {
    magnet(text.trim()).or_else(|| named(text))
}

/// The magnet link for a text that says it is a torrent's hash: `urn:btih:<hash>`,
/// `btih:<hash>`, `Info hash: <hash>`. The whole text: not one in the middle of a sentence.
pub fn named(text: &str) -> Option<String> {
    let text = text.trim();
    for prefix in ["xt=urn:btih:", "urn:btih:"] {
        if text
            .get(..prefix.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
        {
            return magnet(&text[prefix.len()..]);
        }
    }
    // The full-width colon is how Chinese and Japanese pages write it.
    let (label, hash) = text.split_once([':', '=', '\u{ff1a}'])?;
    let label: String = label
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    ["btih", "infohash", "infohashv1", "torrenthash"]
        .contains(&label.as_str())
        .then(|| magnet(hash.trim()))
        .flatten()
}

/// The magnet link for a bare hash in hex, for Add URL's box as it opens, where the person sees
/// it and presses OK or not. Not Base32: that may be a sign-in's key, which isn't put on screen.
pub fn bare_hex(text: &str) -> Option<String> {
    let text = text.trim();
    (text.len() == 40).then(|| magnet(text)).flatten()
}

/// `hash` alone as a magnet link, its hash in the form the list keeps (40 lowercase hex digits).
fn magnet(hash: &str) -> Option<String> {
    if !hash.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let hash = mdm_torrent::trackers::magnet_hash(&format!("magnet:?xt=urn:btih:{hash}"))?;
    Some(format!("magnet:?xt=urn:btih:{hash}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEX: &str = "632872194091bedd387f2b2bb49aa76c1e591af4";
    /// The same 20 bytes in Base32.
    const BASE32: &str = "MMUHEGKASG7N2OD7FMV3JGVHNQPFSGXU";

    fn link() -> Option<String> {
        Some(format!("magnet:?xt=urn:btih:{HEX}"))
    }

    #[test]
    fn a_typed_hash_is_a_magnet_link() {
        for text in [
            HEX.to_owned(),
            HEX.to_uppercase(),
            format!("  {HEX}\r\n"),
            BASE32.to_owned(),
            BASE32.to_lowercase(),
            format!("Info hash: {HEX}"),
        ] {
            assert_eq!(typed(&text), link(), "{text}");
        }
        for text in [
            "",
            &HEX[1..],
            &format!("{HEX}0"),
            &format!("g{}", &HEX[1..]),
            &format!("{HEX} {HEX}"),
            // 32 characters, not Base32's (an MD5).
            "d41d8cd98f00b204e9800998ecf8427e",
            &format!("{HEX}&tr=udp://t.example"),
            &format!("https://git.example/commit/{HEX}"),
            "www.example.com",
        ] {
            assert_eq!(typed(text), None, "{text}");
        }
    }

    #[test]
    fn only_a_hash_with_its_name_is_named() {
        for text in [
            format!("urn:btih:{HEX}"),
            format!("URN:BTIH:{BASE32}"),
            format!("xt=urn:btih:{HEX}"),
            format!("btih:{HEX}"),
            format!("Info hash: {HEX}"),
            format!("InfoHash={HEX}"),
            format!("Info-Hash v1: {}", HEX.to_uppercase()),
            format!("infohash\u{ff1a}{HEX}"),
            format!(" Torrent hash:\t{HEX}\n"),
        ] {
            assert_eq!(named(&text), link(), "{text}");
        }
        for text in [
            // A Git commit's id or a file's SHA-1, and a sign-in's key.
            HEX.to_owned(),
            BASE32.to_owned(),
            format!("commit {HEX}"),
            format!("commit: {HEX}"),
            format!("SHA-1: {HEX}"),
            format!("hash: {HEX}"),
            format!("secret={BASE32}"),
            format!("The info hash: {HEX}"),
            format!("Info hash: {HEX} (1080p)"),
            "Info hash:".to_owned(),
        ] {
            assert_eq!(named(&text), None, "{text}");
        }
    }

    #[test]
    fn a_bare_hash_fills_add_url_in_hex_only() {
        assert_eq!(bare_hex(HEX), link());
        assert_eq!(bare_hex(BASE32), None);
        assert_eq!(bare_hex(&format!("btih:{}", &HEX[5..])), None);
    }
}
