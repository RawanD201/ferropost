//! The SPF record a sender domain needs so that its relay may send for it:
//! the published one with the relay added.

use std::collections::HashMap;

use ferropost_domain::relay as rules;
use ferropost_domain::spf::TempFail;
use ferropost_store::relay::RelayRow;
use futures_util::StreamExt;
use serde::Serialize;

use crate::state::AppState;

const LOOKUPS_AT_ONCE: usize = 20;

#[derive(Debug, Clone, Default, Serialize)]
pub(super) struct DnsRecord {
    #[serde(rename = "type")]
    kind: String,
    host: String,
    value: String,
}

/// The SPF IP or include a relay needs: the configured ones, else for a
/// server of one's own its address, or its name when that publishes SPF (an
/// include of a name without a record makes the whole policy fail). Both
/// empty when it is not known what the relay needs.
pub(super) async fn target(state: &AppState, relay: &RelayRow) -> (String, String) {
    if !relay.ip.is_empty() || !relay.host.is_empty() {
        return (relay.ip.clone(), relay.host.clone());
    }
    // A named provider's include is not its relay host.
    if relay.smtp_name != rules::GENERIC_NAME {
        return Default::default();
    }
    let server = &relay.relay_host;
    if server.parse::<std::net::IpAddr>().is_ok() {
        return (server.clone(), String::new());
    }
    match published(state, server).await {
        Ok(Some(_)) => (String::new(), server.clone()),
        Ok(None) | Err(TempFail) => Default::default(),
    }
}

/// The record to suggest for `domain` and whether its published one lacks
/// the relay. An empty record when the lookup failed.
pub(super) async fn suggestion(
    state: &AppState,
    domain: &str,
    published: Published,
    (ip, include): &(String, String),
) -> (DnsRecord, bool) {
    let server = rules::server_spf(crate::edge::server_public_ip(state).await);
    let published = published.as_ref().map(Option::as_deref).map_err(|e| *e);
    match rules::spf_suggestion(published, &server, ip, include) {
        Some((value, missing)) => (
            DnsRecord {
                kind: "TXT".to_owned(),
                host: domain.to_owned(),
                value,
            },
            missing,
        ),
        None => (DnsRecord::default(), false),
    }
}

/// A domain's published SPF record; an error when the lookup failed.
pub(super) type Published = Result<Option<String>, TempFail>;

/// Cached for a few minutes, failures excepted.
pub(super) async fn published(state: &AppState, domain: &str) -> Published {
    let domain = domain.to_owned();
    state
        .caches
        .spf_records
        .try_get_with(domain.clone(), async move {
            crate::dns::spf_record(&domain).await
        })
        .await
        .map_err(|err| *err)
}

/// The published records of many domains, looked up side by side: without
/// DNS each one waits for its timeout.
pub(super) async fn published_all(
    state: &AppState,
    domains: Vec<String>,
) -> HashMap<String, Published> {
    futures_util::stream::iter(domains)
        .map(|domain| {
            let state = state.clone();
            async move {
                let record = published(&state, &domain).await;
                (domain, record)
            }
        })
        .buffer_unordered(LOOKUPS_AT_ONCE)
        .collect()
        .await
}
