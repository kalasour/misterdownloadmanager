//! Why a request was refused, for MDM's log: the method, the option and the reason, so a program
//! that only says "failed" can be helped from the log.
//!
//! Every part is one of this file's or [`crate::options`]' own words, looked up from the answer:
//! nothing a caller sent (a secret, an address, a header, a folder, a name) can get into it. An
//! answer whose reason isn't listed is logged as [`OTHER`].

use std::fmt;

use crate::options::{GLOBAL, HOOKS, INPUT};
use crate::rpc::METHODS;

/// A refusal's reason that isn't listed here.
pub const OTHER: &str = "another reason (the answer names it)";
/// The most different refusals of one request that are logged.
pub const MOST: usize = 8;

/// aria2's methods MDM doesn't answer.
const NOT_ANSWERED: &[&str] = &[
    "aria2.addMetalink",
    "aria2.changePosition",
    "aria2.changeUri",
    "aria2.forceShutdown",
    "aria2.shutdown",
];

/// The reasons the answers give, as they end (an option's name or a GID comes before).
const REASONS: &[&str] = &[
    // The request.
    "Invalid Request",
    "Method not found",
    "Parse error",
    "a call is a struct",
    "methodName is needed",
    "params must be an array",
    "system.multicall can't be nested",
    "system.multicall takes an array of calls",
    "too deep",
    "too many calls",
    "too many values",
    // Its parameters.
    "a GID is needed",
    "an address is empty or too long",
    "keys must be an array of strings",
    "keys must be strings",
    "options are needed",
    "options must be a struct",
    "uris must be an array of addresses",
    "uris must list 1 to 64 addresses",
    "MDM downloads http, https, ftp and magnet addresses",
    "not an address MDM downloads",
    "not a .torrent file",
    "the .torrent file is needed, in Base64",
    "the .torrent file is too large",
    "the .torrent file isn't Base64",
    // Its options.
    "16 hexadecimal digits",
    "GIDs starting 6d646d are MDM's own",
    "Name: value",
    "TYPE=DIGEST (md5, sha-1, sha-256 or sha-512)",
    "a folder's whole path",
    "a number from 1 to 100",
    "a number from 1 to 128",
    "a size, as 0, 500K or 2M",
    "an HTTP proxy's address (host:port)",
    "file numbers, as 1,3-5",
    "not a header's name",
    "the value is too long or not one line",
    "the value must be a string",
    "this option can't be changed here",
    "too large",
    "too many files",
    "too many headers",
    "true or false",
    // The folder (the app).
    "a device's path isn't a folder",
    "a network share isn't taken from here",
    "a network share must be one of MDM's download folders",
    "from a web page, a browser add-on or the local network, it must be one of MDM's download folders",
    // The download (the app too).
    "it is finished: aria2.removeDownloadResult clears it",
    "it isn't finished",
    "it isn't paused",
    "it isn't running or waiting",
    "no such download",
    "not a GID",
    "not now: its files are being looked up",
    // MDM.
    "MDM could not do it now",
    "MDM didn't answer in time",
    "the aria2 RPC is off in MDM",
];

/// The reasons that need the start of their answer (a GID, a parameter's name) to be read, and
/// how the log says them without it.
const SAID: &[(&str, &str)] = &[
    ("can't be changed now", "the download can't be changed now"),
    ("is in use", "the GID is in use"),
    (
        "is not a finished, failed or removed download",
        "the download is not finished, failed or removed",
    ),
    ("is not found", "the GID is not found"),
    (
        "must be a whole number",
        "offset and num must be whole numbers",
    ),
    (
        "names more than one download",
        "the GID names more than one download",
    ),
];

/// One refusal, in MDM's own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub method: &'static str,
    pub option: Option<&'static str>,
    pub reason: &'static str,
}

impl Refusal {
    /// The refusal of a call to `method` ("": the request's, before any) that was answered
    /// `message`.
    pub fn of(method: &str, message: &str) -> Refusal {
        let name = message.split(':').next().unwrap_or_default();
        Refusal {
            method: method_named(method),
            option: [INPUT, GLOBAL, HOOKS]
                .into_iter()
                .flatten()
                .copied()
                .find(|o| *o == name),
            reason: REASONS
                .iter()
                .map(|r| (*r, *r))
                .chain(SAID.iter().copied())
                .filter(|(end, _)| message.ends_with(*end))
                .max_by_key(|(end, _)| end.len())
                .map_or(OTHER, |(_, said)| said),
        }
    }

    /// The refusal of a call to `method` for its secret: `reason` says which way.
    pub fn secret(method: &str, reason: &'static str) -> Refusal {
        Refusal {
            method: method_named(method),
            option: None,
            reason,
        }
    }
}

fn method_named(method: &str) -> &'static str {
    if method.is_empty() {
        return "a request";
    }
    [METHODS, NOT_ANSWERED]
        .into_iter()
        .flatten()
        .copied()
        .find(|m| *m == method)
        .unwrap_or("an unknown method")
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.method)?;
        if let Some(o) = self.option {
            write!(f, ", option {o}")?;
        }
        write!(f, ": {}", self.reason)
    }
}
