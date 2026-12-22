//! Public URL of the console, used in links inside mail.
//!
//! `reverse_proxy_domain` wins when set. Otherwise `https://` plus, for a
//! sender's domain, its mail host name when that resolves to this server,
//! or the configured host name (`FERROPOST_HOSTNAME`), or the server IP;
//! with the HTTPS port unless it is 443.

use ferropost_store::options;

use crate::state::AppState;

pub async fn global(state: &AppState) -> String {
    for_sender(state, "").await
}

/// Base URL for links in mail from `sender`.
pub async fn for_sender(state: &AppState, sender: &str) -> String {
    let domain = sender
        .split_once('@')
        .map(|(_, d)| d.to_ascii_lowercase())
        .filter(|d| ferropost_domain::mail::is_safe_hostname(d))
        .unwrap_or_default();
    let cache = &state.caches.base_urls;
    if let Some(url) = cache.get(&domain).await {
        return url;
    }
    let (url, settled) = compute(state, &domain).await;
    if settled {
        cache.insert(domain, url.clone()).await;
    }
    url
}

/// The URL, and whether it can be kept: without the server's address or the
/// stored settings it is only a stopgap until the lookup works again.
async fn compute(state: &AppState, domain: &str) -> (String, bool) {
    let pg = &state.store.pg;
    let mut settled = true;
    match options::get_string(pg, options::REVERSE_PROXY).await {
        Ok(Some(proxy)) => return (proxy.trim_end_matches('/').to_owned(), true),
        Ok(None) => {}
        Err(err) => {
            tracing::warn!(error = %format!("{err:#}"), "reverse proxy URL not read");
            settled = false;
        }
    }
    let port = match state.config.https_port {
        443 => String::new(),
        port => format!(":{port}"),
    };
    let server_ip = crate::edge::server_public_ip(state).await;

    if !domain.is_empty() {
        let host = ferropost_store::domains::mail_hostname(pg, domain)
            .await
            .unwrap_or_else(|err| {
                tracing::warn!(%domain, error = %format!("{err:#}"), "mail host not read");
                settled = false;
                None
            })
            .unwrap_or_else(|| ferropost_domain::mail::mx_hostname_fallback(domain));
        if let Some(ip) = server_ip
            && resolves_to(&host, ip).await
        {
            return (format!("https://{host}{port}"), settled);
        }
    }

    let host = state
        .config
        .env
        .get("FERROPOST_HOSTNAME")
        .filter(|h| h != "mail.example.com")
        .or_else(|| server_ip.map(url_host))
        .unwrap_or_else(|| "localhost".to_owned());
    (
        format!("https://{host}{port}"),
        settled && server_ip.is_some(),
    )
}

/// An address as the host of a URL: IPv6 goes in brackets.
fn url_host(ip: std::net::IpAddr) -> String {
    match ip {
        std::net::IpAddr::V4(ip) => ip.to_string(),
        std::net::IpAddr::V6(ip) => format!("[{ip}]"),
    }
}

async fn resolves_to(host: &str, ip: std::net::IpAddr) -> bool {
    match tokio::time::timeout(
        std::time::Duration::from_secs(5),
        tokio::net::lookup_host((host, 443)),
    )
    .await
    {
        Ok(Ok(mut addrs)) => addrs.any(|a| a.ip().to_canonical() == ip),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::url_host;

    #[test]
    fn addresses_in_urls() {
        assert_eq!(url_host("192.0.2.1".parse().expect("ip")), "192.0.2.1");
        assert_eq!(
            url_host("2001:db8::1".parse().expect("ip")),
            "[2001:db8::1]"
        );
    }
}
