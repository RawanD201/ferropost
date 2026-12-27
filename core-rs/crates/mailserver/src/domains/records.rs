//! A domain's DNS records, checked by what they mean, not as text: SPF is
//! evaluated for the sending address, DKIM keys and DMARC policies are read
//! tag by tag. A dedicated sending address is part of the SPF and PTR
//! records.

use std::net::IpAddr;

use anyhow::Result;
use ferropost_domain::domains::{self as rules, DnsRecords, Setup};
use ferropost_domain::mail::mx_hostname_fallback;
use ferropost_domain::mail_apps;
use ferropost_domain::spf::{self, SpfResult};
use futures_util::StreamExt;

use crate::state::AppState;

/// Domains whose records are checked at once.
pub const CHECKS_AT_ONCE: usize = 8;

/// What the records of a domain must point at. Each method looks one record
/// up; what cannot be looked up counts as missing.
struct Expected<'a> {
    domain: &'a str,
    mail_host: &'a str,
    /// The address the domain's mail leaves from.
    sending: Option<IpAddr>,
    server_ip: Option<IpAddr>,
    receives_mail: bool,
    https_port: u16,
}

impl Expected<'_> {
    async fn address(&self) -> bool {
        let Some(ip) = self.sending else { return false };
        crate::dns::addresses(self.mail_host)
            .await
            .is_ok_and(|found| found.iter().any(|a| a.to_canonical() == ip))
    }

    async fn mx(&self) -> bool {
        crate::dns::mx_hosts(self.domain)
            .await
            .is_ok_and(|found| found.iter().any(|mx| rules::same_host(mx, self.mail_host)))
    }

    async fn spf(&self) -> bool {
        let Some(ip) = self.sending else { return false };
        spf::check_host(&crate::dns::Dns, ip, self.domain).await == SpfResult::Pass
    }

    async fn dkim(&self, selector: &str, value: &str) -> bool {
        self.txt(&format!("{selector}._domainkey"), |found| {
            rules::dkim_published(found, value)
        })
        .await
    }

    async fn dmarc(&self) -> bool {
        self.txt("_dmarc", rules::dmarc_published).await
    }

    async fn txt(&self, name: &str, check: impl FnOnce(&[String]) -> bool) -> bool {
        crate::dns::txt(&format!("{name}.{}", self.domain))
            .await
            .is_ok_and(|found| check(&found))
    }

    async fn ptr(&self) -> bool {
        let Some(ip) = self.sending else { return false };
        crate::dns::ptr_names(ip)
            .await
            .is_ok_and(|names| names.iter().any(|n| rules::same_host(n, self.mail_host)))
    }

    /// For Thunderbird, which asks a host of its own.
    async fn autoconfig(&self) -> bool {
        if !self.receives_mail {
            return false;
        }
        let ours = [self.sending, self.server_ip.map(|ip| ip.to_canonical())];
        crate::dns::addresses(&format!("{}.{}", mail_apps::THUNDERBIRD_HOST, self.domain))
            .await
            .is_ok_and(|found| found.iter().any(|a| ours.contains(&Some(a.to_canonical()))))
    }

    /// For Outlook, which asks for a service.
    async fn autodiscover(&self) -> bool {
        if !self.receives_mail {
            return false;
        }
        crate::dns::srv(&format!("{}.{}", mail_apps::OUTLOOK_SERVICE, self.domain))
            .await
            .is_ok_and(|found| {
                found.iter().any(|(port, target)| {
                    *port == self.https_port && rules::same_host(target, self.mail_host)
                })
            })
    }
}

/// A domain's records, checked against DNS now.
pub async fn check(state: &AppState, domain: &str) -> DnsRecords {
    let pg = &state.store.pg;
    let host = ferropost_store::domains::format_mx(pg, domain)
        .await
        .unwrap_or_else(|_| mx_hostname_fallback(domain));
    let dedicated: Option<IpAddr> = ferropost_store::multi_ip::for_domain(pg, domain)
        .await
        .ok()
        .flatten()
        .and_then(|row| row.outbound_ip.parse().ok());
    let receives_mail = ferropost_store::domains::get(pg, domain)
        .await
        .ok()
        .flatten()
        .is_none_or(|row| row.receives_mail != 0);
    let server_ip = crate::edge::server_public_ip(state).await;
    let (dkim, dkim_short) = tokio::join!(
        crate::dkim::record(state, domain, "default"),
        crate::dkim::record(state, domain, "short"),
    );
    let https_port = state.config.https_port;
    let setup = Setup {
        domain,
        mail_host: &host,
        server_ip,
        dedicated_ip: dedicated,
        dkim: dkim.as_deref(),
        dkim_short: dkim_short.as_deref(),
        receives_mail,
        https_port,
    };
    let mut records = rules::expected(&setup);
    let expected = Expected {
        domain,
        mail_host: &host,
        sending: setup.sending_ip().map(|ip| ip.to_canonical()),
        server_ip,
        receives_mail,
        https_port,
    };
    let (a, mx, spf, published_spf, dkim, dkim_short, dmarc, ptr, autoconfig, autodiscover) = tokio::join!(
        expected.address(),
        expected.mx(),
        expected.spf(),
        crate::dns::spf_record(domain),
        expected.dkim("default", &records.dkim.value),
        expected.dkim("short", &records.dkim_short.value),
        expected.dmarc(),
        expected.ptr(),
        expected.autoconfig(),
        expected.autodiscover(),
    );
    // A domain has one SPF record: one that is there is added to, so the
    // servers it names may go on sending.
    if let Ok(Some(published)) = published_spf {
        let ips = if spf {
            Vec::new()
        } else {
            [server_ip, dedicated].into_iter().flatten().collect()
        };
        records.spf.value = rules::spf_with_addresses(&published, &ips);
    }
    records.a.valid = a;
    records.spf.valid = spf;
    records.dkim.valid = dkim;
    records.dkim_short.valid = dkim_short;
    records.dmarc.valid = dmarc;
    records.ptr.valid = ptr;
    for (record, valid) in [
        (&mut records.mx, mx),
        (&mut records.autoconfig, autoconfig),
        (&mut records.autodiscover, autodiscover),
    ] {
        if let Some(record) = record {
            record.valid = valid;
        }
    }
    records
}

/// A domain's records as last checked (at most ten minutes ago), checking
/// them now when they were not.
pub async fn records(state: &AppState, domain: &str) -> DnsRecords {
    let (st, name) = (state.clone(), domain.to_owned());
    state
        .caches
        .dns_records
        .get_with(domain.to_owned(), async move { check(&st, &name).await })
        .await
}

/// Checks a domain's records again now.
pub async fn refresh(state: &AppState, domain: &str) -> DnsRecords {
    let fresh = check(state, domain).await;
    state
        .caches
        .dns_records
        .insert(domain.to_owned(), fresh.clone())
        .await;
    fresh
}

/// Drops what is cached about a domain after it changed.
pub async fn forget(state: &AppState, domain: &str) {
    state.caches.dns_records.invalidate(domain).await;
    state.caches.base_urls.invalidate(domain).await;
}

/// Checks every domain's records.
pub async fn refresh_all(state: &AppState) -> Result<usize> {
    let names = ferropost_store::domains::names(&state.store.pg).await?;
    let count = names.len();
    futures_util::stream::iter(names)
        .map(|domain| async move {
            refresh(state, &domain).await;
        })
        .buffer_unordered(CHECKS_AT_ONCE)
        .collect::<Vec<()>>()
        .await;
    Ok(count)
}
