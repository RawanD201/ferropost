//! Connection metadata and client IP resolution.

use std::net::{IpAddr, SocketAddr};

use axum::http::HeaderMap;
use ipnet::IpNet;

/// Inserted into every request by the listener.
#[derive(Debug, Clone, Copy)]
pub struct ConnInfo {
    pub peer: SocketAddr,
    pub tls: bool,
}

/// The client address after trusted-proxy resolution, inserted by the edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientIp(pub IpAddr);

/// Resolves the real client address.
///
/// Taking the first `X-Forwarded-For` entry from anyone would let any client
/// claim to be `127.0.0.1` and pass the IP whitelist. Forwarding headers are
/// honoured only when the TCP peer is a configured trusted proxy, and the
/// chain is read right to left, stopping at the first untrusted hop.
pub fn client_ip(peer: IpAddr, headers: &HeaderMap, trusted: &[IpNet]) -> IpAddr {
    let peer = peer.to_canonical();
    if !is_trusted(peer, trusted) {
        return peer;
    }

    let chain: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .flat_map(|v| v.to_str().unwrap_or("unreadable").split(','))
        .map(str::trim)
        .filter(|hop| !hop.is_empty())
        .collect();

    let mut client = peer;
    for hop in chain.into_iter().rev() {
        // What stands left of an unreadable entry may come from the client.
        let Some(ip) = parse_hop(hop) else { break };
        client = ip;
        if !is_trusted(ip, trusted) {
            break;
        }
    }
    client
}

/// An address as proxies write it: some add the port.
fn parse_hop(hop: &str) -> Option<IpAddr> {
    hop.trim_matches(['[', ']'])
        .parse::<IpAddr>()
        .ok()
        .or_else(|| hop.parse::<SocketAddr>().ok().map(|addr| addr.ip()))
        .map(|ip| ip.to_canonical())
}

fn is_trusted(ip: IpAddr, trusted: &[IpNet]) -> bool {
    trusted.iter().any(|net| net.contains(&ip))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(xff: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(
            "x-forwarded-for",
            HeaderValue::from_str(xff).expect("header"),
        );
        h
    }

    fn ip(s: &str) -> IpAddr {
        s.parse().expect("ip")
    }

    #[test]
    fn untrusted_peer_cannot_spoof() {
        let got = client_ip(ip("203.0.113.9"), &headers("127.0.0.1"), &[]);
        assert_eq!(got, ip("203.0.113.9"));
    }

    #[test]
    fn trusted_proxy_chain_is_read_right_to_left() {
        let trusted = vec!["10.0.0.0/8".parse().expect("net")];
        let got = client_ip(
            ip("10.0.0.2"),
            &headers("127.0.0.1, 198.51.100.7, 10.0.0.5"),
            &trusted,
        );
        assert_eq!(got, ip("198.51.100.7"));
    }

    #[test]
    fn entries_with_ports_or_garbage_do_not_expose_spoofed_ones() {
        let trusted = vec!["10.0.0.0/8".parse().expect("net")];
        let got = |xff: &str| client_ip(ip("10.0.0.2"), &headers(xff), &trusted);
        assert_eq!(got("127.0.0.1, 198.51.100.7:4711"), ip("198.51.100.7"));
        assert_eq!(got("127.0.0.1, [2001:db8::1]:443"), ip("2001:db8::1"));
        assert_eq!(got("127.0.0.1, unknown"), ip("10.0.0.2"));
        assert_eq!(got("127.0.0.1, unknown, 10.0.0.5"), ip("10.0.0.5"));
    }

    #[test]
    fn trusted_proxy_without_header_is_the_client() {
        let trusted = vec!["10.0.0.0/8".parse().expect("net")];
        assert_eq!(
            client_ip(ip("10.0.0.2"), &HeaderMap::new(), &trusted),
            ip("10.0.0.2")
        );
    }

    #[test]
    fn ipv4_mapped_ipv6_is_canonicalised() {
        let got = client_ip(ip("::ffff:192.0.2.1"), &HeaderMap::new(), &[]);
        assert_eq!(got, ip("192.0.2.1"));
    }
}
