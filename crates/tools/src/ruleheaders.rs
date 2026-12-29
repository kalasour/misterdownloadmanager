//! The site rules' headers (Options → Connection → Site rules, #1778) as the engine asks for
//! them: for the address of each request a download makes. The app and the command line share it.

use mdm_engine::ruleheaders::{RuleHeaders, Ruled};
use mdm_ipc::siterules::{self, Applied, SiteRule};
use reqwest::header::{HeaderName, USER_AGENT};

/// Whether any of `named_by`, the addresses that named a download's own (its page, its Referer, a
/// player's Origin), is HTTPS: a rule's sign-in then doesn't go to a plain HTTP address unless its
/// box says so.
pub fn over_https<'a>(named_by: impl IntoIterator<Item = Option<&'a str>>) -> bool {
    let https = |a: &str| {
        a.trim()
            .get(..8)
            .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
    };
    named_by.into_iter().flatten().any(https)
}

/// What `rules` add to a download's requests; None when none of them sets a header or a
/// User-Agent. `named_over_https`: what named the download's address was HTTPS ([`over_https`]).
pub fn rule_headers(rules: &[SiteRule], named_over_https: bool) -> Option<RuleHeaders> {
    let rules: Vec<SiteRule> = rules
        .iter()
        .filter(|r| !r.headers.is_empty() || !r.user_agent.trim().is_empty())
        .cloned()
        .collect();
    let any = !rules.is_empty();
    let at = move |url: &url::Url| headers_of(&siterules::for_url(&rules, &[], url));
    any.then(|| RuleHeaders::new(at, named_over_https))
}

/// The headers `site`, what the rules give an address, adds to a request there: a rule's own
/// User-Agent before one among its headers, and none MDM sets itself (a Range); and
/// which of them the rules let go over plain HTTP.
pub(crate) fn headers_of(site: &Applied) -> Ruled {
    let mut out = Ruled::default();
    for (name, value) in &site.headers {
        // A header MDM sets itself, or one the engine couldn't send (a hand-edited
        // file), is left out.
        if siterules::RESERVED_HEADERS
            .iter()
            .any(|r| r.eq_ignore_ascii_case(name))
        {
            continue;
        }
        if let (Ok(n), Ok(v)) = (
            HeaderName::from_bytes(name.as_bytes()),
            mdm_engine::header_value(value),
        ) {
            if site.over_http.iter().any(|o| o.eq_ignore_ascii_case(name)) {
                out.plain.push(n.clone());
            }
            out.headers.insert(n, v);
        }
    }
    // The rules' own User-Agent, before one among their headers.
    if let Some(Ok(agent)) = site.user_agent.as_deref().map(mdm_engine::header_value) {
        out.headers.insert(USER_AGENT, agent);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_beyond_ascii_are_sent_as_typed() {
        let rules = [SiteRule {
            site: "a.test".into(),
            user_agent: "Agent/1 (Z\u{fc}rich)".into(),
            headers: vec![
                ("X-Key".into(), "cl\u{e9} \u{645}".into()),
                ("X-Broken".into(), "a\r\nX-Other: 1".into()),
            ],
            ..SiteRule::default()
        }];
        let url = "http://a.test/f".parse().unwrap();
        let sent = headers_of(&siterules::for_url(&rules, &[], &url));
        let sent = |name: &str| sent.headers.get(name).map(|v| v.as_bytes().to_vec());
        let text = |t: &str| Some(t.as_bytes().to_vec());
        assert_eq!(sent("x-key"), text("cl\u{e9} \u{645}"));
        assert_eq!(sent("user-agent"), text("Agent/1 (Z\u{fc}rich)"));
        assert_eq!(sent("x-broken"), None, "a line break is refused");
    }

    #[test]
    fn what_named_an_address_over_https() {
        assert!(over_https([None, Some("HTTPS://a.test/")]));
        assert!(over_https([Some("http://a.test/"), Some("https://b.test")]));
        assert!(!over_https([
            None,
            Some("http://a.test/https://"),
            Some("")
        ]));
    }

    #[test]
    fn a_rules_user_agent_comes_before_one_among_its_headers() {
        let rule = |site: &str, agent: &str| SiteRule {
            site: site.into(),
            user_agent: agent.into(),
            headers: vec![
                ("User-Agent".into(), "Header/1".into()),
                ("Range".into(), "bytes=0-".into()),
                ("X-Key".into(), "1".into()),
            ],
            ..SiteRule::default()
        };
        let rules = rule_headers(&[rule("a.test", "Rule/1"), rule("b.test", "")], false).unwrap();
        let agent = |u: &str| rules.agent_at(&u.parse().unwrap());
        assert_eq!(agent("http://a.test/f").unwrap(), "Rule/1");
        assert_eq!(agent("http://b.test/f").unwrap(), "Header/1");
        assert_eq!(agent("http://c.test/f"), None);
        assert!(rule_headers(&[SiteRule::default()], false).is_none());
    }
}
