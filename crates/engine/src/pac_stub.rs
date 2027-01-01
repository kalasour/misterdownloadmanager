//! PAC stub when the `pac` feature is off (e.g. iOS: QuickJS has no bindings for the target).

use std::sync::Arc;

use url::Url;

/// Where a request goes, in the script's order of preference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Direct,
    /// A proxy address: `http://host:port`, `https://…`, `socks5h://…` or `socks4://…`.
    Proxy(String),
}

/// PAC is unavailable without the `pac` feature (QuickJS).
pub fn routes(_script: &Arc<str>, _url: &Url) -> Result<Vec<Route>, String> {
    Err("PAC is not available on this build (enable the engine `pac` feature)".into())
}

/// `FindProxyForURL`'s answer: same parsing as the full implementation (no QuickJS).
pub fn parse(answer: &str) -> Vec<Route> {
    let mut out: Vec<Route> = answer
        .split(';')
        .filter_map(|entry| {
            let mut it = entry.split_whitespace();
            let kind = it.next()?.to_ascii_uppercase();
            let at = it.next();
            match (kind.as_str(), at) {
                ("DIRECT", _) => Some(Route::Direct),
                ("PROXY" | "HTTP", Some(a)) => Some(Route::Proxy(format!("http://{a}"))),
                ("HTTPS", Some(a)) => Some(Route::Proxy(format!("https://{a}"))),
                ("SOCKS" | "SOCKS5", Some(a)) => Some(Route::Proxy(format!("socks5h://{a}"))),
                ("SOCKS4", Some(a)) => Some(Route::Proxy(format!("socks4://{a}"))),
                _ => None,
            }
        })
        .collect();
    if out.is_empty() {
        out.push(Route::Direct);
    }
    out
}