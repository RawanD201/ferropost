//! DNS lookups.

use std::net::SocketAddr;
use std::sync::{LazyLock, OnceLock};

use hickory_resolver::TokioResolver;
use hickory_resolver::config::{
    ConnectionConfig, GOOGLE, NameServerConfig, ResolverConfig, ResolverOpts,
};
use hickory_resolver::lookup::Lookup;
use hickory_resolver::net::NetError;
use hickory_resolver::net::runtime::TokioRuntimeProvider;
use hickory_resolver::proto::rr::{RData, RecordType};

static SERVER: OnceLock<SocketAddr> = OnceLock::new();

/// Asks `server` from now on, not the system's (`FERROPOST_DNS_SERVER`).
/// Has no effect after the first lookup.
pub fn use_server(server: SocketAddr) {
    let _ = SERVER.set(server);
}

static RESOLVER: LazyLock<TokioResolver> = LazyLock::new(|| {
    if let Some(server) = SERVER.get() {
        return only(*server).expect("a resolver without TLS always builds");
    }
    TokioResolver::builder_tokio()
        .and_then(|builder| builder.build())
        .or_else(|_| {
            TokioResolver::builder_with_config(
                ResolverConfig::udp_and_tcp(&GOOGLE),
                TokioRuntimeProvider::default(),
            )
            .build()
        })
        .expect("a resolver without TLS always builds")
});

fn only(server: SocketAddr) -> Result<TokioResolver, NetError> {
    let connections = [ConnectionConfig::udp(), ConnectionConfig::tcp()].map(|mut connection| {
        connection.port = server.port();
        connection
    });
    let server = NameServerConfig::new(server.ip(), true, connections.into());
    TokioResolver::builder_with_config(
        ResolverConfig::from_parts(None, Vec::new(), vec![server]),
        TokioRuntimeProvider::default(),
    )
    .build()
}

/// The answers `read` accepts; an answer may also hold the CNAMEs on the way.
fn records<T>(found: &Lookup, read: impl Fn(&RData) -> Option<T>) -> Vec<T> {
    found
        .answers()
        .iter()
        .filter_map(|record| read(&record.data))
        .collect()
}

fn ipv4(data: &RData) -> Option<std::net::Ipv4Addr> {
    match data {
        RData::A(a) => Some(a.0),
        _ => None,
    }
}

/// A TXT record's strings, joined.
fn text(data: &RData) -> Option<String> {
    match data {
        RData::TXT(txt) => Some(
            txt.txt_data
                .iter()
                .map(|part| String::from_utf8_lossy(part))
                .collect(),
        ),
        _ => None,
    }
}

/// Whether a domain can receive mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailDomain {
    Reachable,
    /// It cannot: the reason.
    Unreachable(String),
    /// The lookup failed (timeout, server failure): nothing is known.
    Unknown(String),
}

/// MX records, falling back to an address record as RFC 5321 allows; a
/// null MX (RFC 7505) means no mail. A failed lookup is not a missing
/// record: a DNS hiccup must not get a whole domain's contacts blocked or
/// deleted.
pub async fn mail_domain(domain: &str) -> MailDomain {
    let name = fqdn(domain);
    match RESOLVER.mx_lookup(name.as_str()).await {
        Ok(found) => {
            let hosts = records(&found, |data| match data {
                RData::MX(mx) => Some(!mx.exchange.is_root()),
                _ => None,
            });
            if hosts.contains(&true) {
                return MailDomain::Reachable;
            }
            if !hosts.is_empty() {
                return MailDomain::Unreachable("null MX: the domain accepts no mail".to_owned());
            }
        }
        Err(err) if err.is_nx_domain() => {
            return MailDomain::Unreachable("the domain does not exist".to_owned());
        }
        Err(err) if err.is_no_records_found() => {}
        Err(err) => return MailDomain::Unknown(format!("DNS lookup failed: {err}")),
    }
    match RESOLVER.lookup_ip(name.as_str()).await {
        Ok(ips) if ips.iter().next().is_some() => MailDomain::Reachable,
        Ok(_) => MailDomain::Unreachable("no MX or address record".to_owned()),
        Err(err) if err.is_no_records_found() => {
            MailDomain::Unreachable("no MX or address record".to_owned())
        }
        Err(err) => MailDomain::Unknown(format!("DNS lookup failed: {err}")),
    }
}

/// The domain's published SPF record (`v=spf1 ...`), if any. A failed
/// lookup is an error: advice based on "no record" would replace a record
/// that is there.
pub async fn spf_record(domain: &str) -> Result<Option<String>, ferropost_domain::spf::TempFail> {
    Ok(txt(domain)
        .await?
        .into_iter()
        .find(|text| text.trim_start().to_ascii_lowercase().starts_with("v=spf1")))
}

/// A blocklist query: no record means not listed. Uses the system resolver
/// (Spamhaus refuses queries from Google's).
pub async fn dnsbl(name: &str) -> ferropost_domain::blocklist::Answer {
    use ferropost_domain::blocklist::Answer;
    let name = fqdn(name);
    match tokio::time::timeout(
        std::time::Duration::from_secs(8),
        RESOLVER.ipv4_lookup(name.as_str()),
    )
    .await
    {
        Ok(Ok(found)) => records(&found, ipv4)
            .first()
            .map_or(Answer::NotListed, |a| Answer::Address(*a)),
        Ok(Err(err)) if err.is_no_records_found() => Answer::NotListed,
        _ => Answer::Failed,
    }
}

/// A host's first IPv4 address.
pub async fn first_ipv4(host: &str) -> Option<std::net::Ipv4Addr> {
    let name = fqdn(host);
    let found = tokio::time::timeout(
        std::time::Duration::from_secs(8),
        RESOLVER.ipv4_lookup(name.as_str()),
    )
    .await
    .ok()?
    .ok()?;
    records(&found, ipv4).first().copied()
}

/// How long one record check may wait for DNS.
const CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

fn fqdn(name: &str) -> String {
    format!("{}.", name.trim_end_matches('.'))
}

/// An answer for the record checks: no such name or record is an empty
/// answer; a timeout or server failure is `TempFail`.
async fn answer<T>(
    lookup: impl Future<Output = Result<Lookup, NetError>>,
    read: impl Fn(&RData) -> Option<T>,
) -> Result<Vec<T>, ferropost_domain::spf::TempFail> {
    use ferropost_domain::spf::TempFail;
    match tokio::time::timeout(CHECK_TIMEOUT, lookup).await {
        Ok(Ok(found)) => Ok(records(&found, read)),
        Ok(Err(err)) if err.is_no_records_found() => Ok(Vec::new()),
        _ => Err(TempFail),
    }
}

/// TXT records of `name`, each one's strings joined.
pub async fn txt(name: &str) -> Result<Vec<String>, ferropost_domain::spf::TempFail> {
    answer(RESOLVER.txt_lookup(fqdn(name)), text).await
}

/// A zone's own name servers, asked directly: a resolver on the way would
/// remember that a new record was not there yet.
pub struct NameServers(TokioResolver);

impl NameServers {
    /// `None` when none of `hosts` has an address.
    pub async fn find(hosts: &[String]) -> Option<Self> {
        let mut servers = Vec::new();
        for host in hosts {
            if let Some(ip) = first_ipv4(host).await {
                servers.push(NameServerConfig::udp_and_tcp(ip.into()));
            }
        }
        if servers.is_empty() {
            return None;
        }
        let mut options = ResolverOpts::default();
        options.cache_size = 0;
        TokioResolver::builder_with_config(
            ResolverConfig::from_parts(None, Vec::new(), servers),
            TokioRuntimeProvider::default(),
        )
        .with_options(options)
        .build()
        .ok()
        .map(Self)
    }

    /// TXT records of `name`; none when the lookup fails.
    pub async fn txt(&self, name: &str) -> Vec<String> {
        answer(self.0.txt_lookup(fqdn(name)), text)
            .await
            .unwrap_or_default()
    }
}

/// A and AAAA records of `name`.
pub async fn addresses(
    name: &str,
) -> Result<Vec<std::net::IpAddr>, ferropost_domain::spf::TempFail> {
    let name = fqdn(name);
    let (v4, v6) = tokio::join!(
        answer(RESOLVER.ipv4_lookup(name.as_str()), |data| {
            ipv4(data).map(std::net::IpAddr::V4)
        }),
        answer(RESOLVER.ipv6_lookup(name.as_str()), |data| match data {
            RData::AAAA(a) => Some(std::net::IpAddr::V6(a.0)),
            _ => None,
        }),
    );
    either(v4, v6)
}

/// Both answers together. One that failed may be missing next to addresses
/// of the other kind, but "no address" needs both.
fn either<T, E>(a: Result<Vec<T>, E>, b: Result<Vec<T>, E>) -> Result<Vec<T>, E> {
    match (a, b) {
        (Ok(mut a), Ok(b)) => {
            a.extend(b);
            Ok(a)
        }
        (Ok(found), Err(_)) | (Err(_), Ok(found)) if !found.is_empty() => Ok(found),
        (Err(err), _) | (_, Err(err)) => Err(err),
    }
}

/// The exchanges of `name`'s MX records, without the final dot.
pub async fn mx_hosts(name: &str) -> Result<Vec<String>, ferropost_domain::spf::TempFail> {
    answer(RESOLVER.mx_lookup(fqdn(name)), |data| match data {
        RData::MX(mx) => Some(mx.exchange.to_ascii().trim_end_matches('.').to_owned()),
        _ => None,
    })
    .await
}

/// The ports and hosts of `name`'s SRV records, hosts without the final dot.
pub async fn srv(name: &str) -> Result<Vec<(u16, String)>, ferropost_domain::spf::TempFail> {
    let lookup = RESOLVER.lookup(fqdn(name), RecordType::SRV);
    answer(lookup, |data| match data {
        RData::SRV(srv) => Some((
            srv.port,
            srv.target.to_ascii().trim_end_matches('.').to_owned(),
        )),
        _ => None,
    })
    .await
}

/// The PTR names of `ip`, without the final dot.
pub async fn ptr_names(
    ip: std::net::IpAddr,
) -> Result<Vec<String>, ferropost_domain::spf::TempFail> {
    answer(RESOLVER.reverse_lookup(ip), |data| match data {
        RData::PTR(ptr) => Some(ptr.to_string().trim_end_matches('.').to_owned()),
        _ => None,
    })
    .await
}

/// The system resolver, for SPF evaluation.
pub struct Dns;

impl ferropost_domain::spf::Resolver for Dns {
    async fn txt(&self, name: &str) -> Result<Vec<String>, ferropost_domain::spf::TempFail> {
        txt(name).await
    }

    async fn addresses(
        &self,
        name: &str,
    ) -> Result<Vec<std::net::IpAddr>, ferropost_domain::spf::TempFail> {
        addresses(name).await
    }

    async fn mx(&self, name: &str) -> Result<Vec<String>, ferropost_domain::spf::TempFail> {
        mx_hosts(name).await
    }
}

#[cfg(test)]
mod tests {
    use super::either;

    #[test]
    fn a_failed_half_is_not_a_missing_address() {
        assert_eq!(either::<_, ()>(Ok(vec![1]), Ok(vec![2])), Ok(vec![1, 2]));
        assert_eq!(either(Ok(vec![1]), Err(())), Ok(vec![1]));
        assert_eq!(either(Err(()), Ok(vec![2])), Ok(vec![2]));
        assert_eq!(either::<i32, _>(Err(()), Ok(vec![])), Err(()));
        assert_eq!(either::<i32, _>(Ok(vec![]), Err(())), Err(()));
        assert_eq!(either::<i32, ()>(Ok(vec![]), Ok(vec![])), Ok(vec![]));
    }
}
