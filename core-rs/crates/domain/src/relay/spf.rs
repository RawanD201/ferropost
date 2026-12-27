//! The SPF record a domain needs when a relay sends its mail.

use std::net::IpAddr;

use ipnet::IpNet;

use crate::spf::TempFail;

/// The SPF record a domain needs once it also sends through a relay at
/// `ip` or `include_host`: `base` (the published record, else the server's
/// own) with the relay added before the term that ends it. Every other term
/// stays, so nobody who may send now is shut out.
pub fn spf_with_relay(base: &str, ip: &str, include_host: &str) -> String {
    let base = if base.trim().is_empty() {
        "v=spf1 +a +mx"
    } else {
        base
    };
    let mut terms: Vec<String> = base.split_whitespace().map(str::to_owned).collect();
    let end = terms.iter().position(|term| {
        let term = term.to_ascii_lowercase();
        term.trim_start_matches(['+', '-', '~', '?']) == "all" || term.starts_with("redirect=")
    });
    let mut added = Vec::new();
    if !ip.is_empty() && !spf_covers(base, ip, "") {
        let family = if ip.contains(':') { "ip6" } else { "ip4" };
        added.push(format!("+{family}:{ip}"));
    }
    if !include_host.is_empty() && !spf_covers(base, "", include_host) {
        added.push(format!("include:{include_host}"));
    }
    if end.is_none() {
        added.push("~all".to_owned());
    }
    let at = end.unwrap_or(terms.len());
    terms.splice(at..at, added);
    terms.join(" ")
}

/// The SPF record to suggest for a domain and whether the relay is missing
/// from the published one. `server` is the start for a domain without a
/// record. `None` when the lookup failed: any suggestion could then replace a
/// record nobody has seen.
pub fn spf_suggestion(
    published: Result<Option<&str>, TempFail>,
    server: &str,
    ip: &str,
    include_host: &str,
) -> Option<(String, bool)> {
    let published = published.ok()?;
    let known = !ip.is_empty() || !include_host.is_empty();
    let missing = known && !published.is_some_and(|spf| spf_covers(spf, ip, include_host));
    let record = spf_with_relay(published.unwrap_or(server), ip, include_host);
    Some((record, missing))
}

/// The server's own SPF record.
pub fn server_spf(server_ip: Option<IpAddr>) -> String {
    match server_ip {
        Some(IpAddr::V6(ip)) => format!("v=spf1 +a +mx +ip6:{ip} -all"),
        Some(ip) => format!("v=spf1 +a +mx +ip4:{ip} -all"),
        None => String::new(),
    }
}

/// Whether a published SPF record authorises the relay with a term of its
/// own. Terms are compared, not text: `ip4:1.2.3.45` does not cover
/// `1.2.3.4`, and `-ip4:1.2.3.4` forbids it.
pub fn spf_covers(record: &str, ip: &str, include_host: &str) -> bool {
    let address = ip.parse::<IpAddr>().ok();
    record.split_whitespace().any(|term| {
        let Some((name, value)) = term.strip_prefix('+').unwrap_or(term).split_once(':') else {
            return false;
        };
        match name.to_ascii_lowercase().as_str() {
            "ip4" | "ip6" => address.is_some_and(|address| {
                value
                    .parse::<IpNet>()
                    .or_else(|_| value.parse::<IpAddr>().map(IpNet::from))
                    .is_ok_and(|net| net.contains(&address))
            }),
            "include" => {
                ip.is_empty()
                    && !include_host.is_empty()
                    && value.eq_ignore_ascii_case(include_host)
            }
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spf_records() {
        let base = server_spf(Some("203.0.113.1".parse().expect("ip")));
        assert_eq!(base, "v=spf1 +a +mx +ip4:203.0.113.1 -all");
        assert_eq!(
            spf_with_relay(&base, "", "amazonses.com"),
            "v=spf1 +a +mx +ip4:203.0.113.1 include:amazonses.com -all"
        );
        assert_eq!(
            spf_with_relay("", "2001:db8::1", ""),
            "v=spf1 +a +mx +ip6:2001:db8::1 ~all"
        );
        // Nothing of a published record is lost, and nothing is added twice.
        assert_eq!(
            spf_with_relay(
                "v=spf1 ip4:192.0.2.0/24 include:_spf.x.com ~all",
                "198.51.100.7",
                "relay.y.com"
            ),
            "v=spf1 ip4:192.0.2.0/24 include:_spf.x.com +ip4:198.51.100.7 include:relay.y.com ~all"
        );
        let covered = "v=spf1 ip4:192.0.2.0/24 include:_spf.x.com -all";
        assert_eq!(spf_with_relay(covered, "192.0.2.9", "_spf.X.com"), covered);
        assert_eq!(
            spf_with_relay("v=spf1 redirect=_spf.x.com", "", "y.com"),
            "v=spf1 include:y.com redirect=_spf.x.com"
        );
        assert_eq!(
            spf_with_relay("v=spf1 include:small.com ?all", "", "y.com"),
            "v=spf1 include:small.com include:y.com ?all"
        );
        assert!(spf_covers("v=spf1 ip6:2001:db8::1 -all", "2001:db8::1", ""));
        assert!(!spf_covers("v=spf1 -all", "", "x.com"));
        assert!(spf_covers("v=spf1 +ip4:1.2.3.0/24 -all", "1.2.3.4", ""));
        assert!(!spf_covers("v=spf1 ip4:1.2.3.45 -all", "1.2.3.4", ""));
        assert!(!spf_covers("v=spf1 -ip4:1.2.3.4 ~all", "1.2.3.4", ""));
        assert!(spf_covers("v=spf1 include:X.com ~all", "", "x.com"));
        assert!(!spf_covers("v=spf1 include:x.com.au ~all", "", "x.com"));
    }

    #[test]
    fn spf_suggestions() {
        let server = "v=spf1 +a +mx +ip4:203.0.113.1 -all";
        let theirs = "v=spf1 include:_spf.x.com ~all";
        assert_eq!(
            spf_suggestion(Ok(None), server, "", "y.com"),
            Some((
                "v=spf1 +a +mx +ip4:203.0.113.1 include:y.com -all".to_owned(),
                true
            ))
        );
        assert_eq!(
            spf_suggestion(Ok(Some(theirs)), server, "", "y.com"),
            Some((
                "v=spf1 include:_spf.x.com include:y.com ~all".to_owned(),
                true
            ))
        );
        assert_eq!(
            spf_suggestion(Ok(Some(theirs)), server, "", "_spf.x.com"),
            Some((theirs.to_owned(), false))
        );
        assert_eq!(
            spf_suggestion(Ok(Some(theirs)), server, "", ""),
            Some((theirs.to_owned(), false)),
            "what the relay needs is not known"
        );
        assert_eq!(spf_suggestion(Err(TempFail), server, "", "y.com"), None);
    }
}
