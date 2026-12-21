//! Shared application state.

use std::net::IpAddr;
use std::ops::Deref;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use ferropost_common::{Config, Translator};
use ferropost_domain::rbac::RouteInfo;
use ferropost_store::Store;
use ipnet::IpNet;
use moka::Expiry;
use moka::future::Cache;

use crate::access_log::AccessLog;
use crate::auth::JwtVerifier;
use crate::proxy::Upstream;

/// A relay's last connection check, as the console shows it (cached here,
/// made by the relay routes).
#[derive(Debug, Clone, serde::Serialize)]
pub struct RelayStatus {
    pub status: bool,
    pub msg: String,
}

/// What a request needs of its account.
#[derive(Debug)]
pub struct Access {
    pub roles: Arc<[String]>,
    /// [`crate::auth::password_stamp`] of the current password.
    pub password_stamp: String,
}

#[derive(Clone)]
pub struct AppState(Arc<Inner>);

pub struct Inner {
    pub config: Config,
    pub store: Store,
    pub i18n: Translator,
    pub jwt: JwtVerifier,
    /// The Go core, while it still runs (`FERROPOST_GO_UPSTREAM=none`: gone).
    pub upstream: Option<Upstream>,
    /// rspamd's controller (its web interface).
    pub rspamd: Upstream,
    pub access_log: AccessLog,
    pub caches: Caches,
    /// Key for signing the safe-entrance cookie.
    pub entrance_key: [u8; 32],
    /// Key for signing tracking links.
    pub tracking_key: [u8; 32],
    /// Signalled when send-API mail is queued, so it goes out at once.
    pub api_mail_queued: tokio::sync::Notify,
}

/// Short-lived caches in front of hot database lookups. TTLs bound how long a
/// change made through the Go admin UI takes to apply here.
pub struct Caches {
    /// Roles and password stamp per account (Go cached roles for 20 seconds
    /// as well). Invalidate the account when its password changes.
    /// `None` for disabled or deleted accounts.
    pub roles: Cache<i64, Option<Arc<Access>>>,
    pub permissions: Cache<(i64, RouteInfo), bool>,
    pub whitelist: Cache<(), Arc<Vec<IpNet>>>,
    pub default_language: Cache<(), Option<String>>,
    /// The server's public address; a failed lookup (`None`) is tried again
    /// after a minute, not an hour.
    pub server_ip: Cache<(), Option<IpAddr>>,
    /// Postfix deferred-queue size (Go cached it for 120 seconds too).
    pub deferred_queue: Cache<(), i64>,
    /// Public base URL per sender domain (`""` for the global one).
    pub base_urls: Cache<String, String>,
    pub token_keys: Cache<(), ferropost_sender::tokens::TokenKeys>,
    /// The API token issued last (`API_TOKEN`); older ones are refused.
    pub api_token: Cache<(), Option<Arc<str>>>,
    /// Host directory of `docker-compose.yml`.
    pub compose_dir: Cache<(), Option<String>>,
    /// Last connection check per relay.
    pub relay_status: Cache<i64, RelayStatus>,
    /// Published SPF record per domain (`None`: none found).
    pub spf_records: Cache<String, Option<String>>,
    /// HTTP-01 key authorizations by token, while an order is validated.
    pub acme_challenges: Cache<String, String>,
    /// Each domain's DNS records as last checked (Go kept them ten minutes).
    pub dns_records: Cache<String, ferropost_domain::domains::DnsRecords>,
}

impl Caches {
    fn new() -> Self {
        Self {
            roles: ttl_cache(Duration::from_secs(20), 10_000),
            permissions: ttl_cache(Duration::from_secs(20), 100_000),
            whitelist: ttl_cache(Duration::from_secs(10), 1),
            default_language: ttl_cache(Duration::from_secs(30), 1),
            server_ip: Cache::builder()
                .max_capacity(1)
                .expire_after(ServerIpLife)
                .build(),
            deferred_queue: ttl_cache(Duration::from_secs(120), 1),
            base_urls: ttl_cache(Duration::from_secs(300), 10_000),
            token_keys: ttl_cache(Duration::from_secs(300), 1),
            api_token: ttl_cache(Duration::from_secs(10), 1),
            compose_dir: ttl_cache(Duration::from_secs(3600), 1),
            relay_status: ttl_cache(Duration::from_secs(900), 10_000),
            spf_records: ttl_cache(Duration::from_secs(180), 10_000),
            acme_challenges: ttl_cache(Duration::from_secs(600), 1_000),
            dns_records: ttl_cache(Duration::from_secs(600), 10_000),
        }
    }
}

/// How long an answer to the public address lookup is kept.
struct ServerIpLife;

impl ServerIpLife {
    fn of(ip: &Option<IpAddr>) -> Duration {
        Duration::from_secs(if ip.is_some() { 3600 } else { 60 })
    }
}

impl Expiry<(), Option<IpAddr>> for ServerIpLife {
    fn expire_after_create(
        &self,
        _key: &(),
        ip: &Option<IpAddr>,
        _created_at: Instant,
    ) -> Option<Duration> {
        Some(Self::of(ip))
    }

    fn expire_after_update(
        &self,
        _key: &(),
        ip: &Option<IpAddr>,
        _updated_at: Instant,
        _duration_until_expiry: Option<Duration>,
    ) -> Option<Duration> {
        Some(Self::of(ip))
    }
}

fn ttl_cache<K, V>(ttl: Duration, capacity: u64) -> Cache<K, V>
where
    K: std::hash::Hash + Eq + Send + Sync + 'static,
    V: Clone + Send + Sync + 'static,
{
    Cache::builder()
        .time_to_live(ttl)
        .max_capacity(capacity)
        .build()
}

impl AppState {
    /// Must be called inside a Tokio runtime (it starts the access-log writer).
    pub fn new(config: Config, store: Store) -> Result<Self> {
        Self::with_access_log(
            config.clone(),
            store,
            AccessLog::start(config.access_log_dir.clone()),
        )
    }

    pub fn with_access_log(config: Config, store: Store, access_log: AccessLog) -> Result<Self> {
        let entrance_key = crate::edge::derive_entrance_key(&config.jwt_secret);
        let tracking_key = ferropost_domain::tracking::tracking_key(&config.jwt_secret);
        Ok(Self(Arc::new(Inner {
            i18n: Translator::new(config.root.join("languages")),
            jwt: JwtVerifier::new(&config.jwt_secret),
            upstream: match config.go_upstream.trim() {
                "" | "none" => None,
                base => Some(Upstream::new(base)?),
            },
            rspamd: Upstream::new(&config.rspamd_url)?,
            access_log,
            caches: Caches::new(),
            entrance_key,
            tracking_key,
            api_mail_queued: tokio::sync::Notify::new(),
            config,
            store,
        })))
    }
}

impl Deref for AppState {
    type Target = Inner;

    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl AppState {
    /// Secrets for unsubscribe/subscribe links: a random current secret
    /// (created on first use) and Go's stored secrets for its links.
    pub async fn token_keys(&self) -> Result<ferropost_sender::tokens::TokenKeys> {
        let pg = self.store.pg.clone();
        self.caches
            .token_keys
            .try_get_with((), async move {
                let current = ferropost_store::options::get_or_init(
                    &pg,
                    "ferropost_token_secret",
                    &ferropost_sender::tokens::new_secret(),
                )
                .await?;
                let mut legacy = Vec::new();
                for name in ["unsubscribe_jwt_secret", "subscribe_confirm_jwt_secret"] {
                    if let Some(secret) = ferropost_store::options::get(&pg, name).await? {
                        legacy.push(secret);
                    }
                }
                Ok::<_, anyhow::Error>(ferropost_sender::tokens::TokenKeys { current, legacy })
            })
            .await
            .map_err(|e| anyhow::anyhow!("{e:#}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_address_lookup_is_soon_retried() {
        let now = Instant::now();
        let ip = Some(IpAddr::from([198, 51, 100, 1]));
        let hour = Some(Duration::from_secs(3600));
        let minute = Some(Duration::from_secs(60));
        assert_eq!(ServerIpLife.expire_after_create(&(), &ip, now), hour);
        assert_eq!(ServerIpLife.expire_after_create(&(), &None, now), minute);
        assert_eq!(
            ServerIpLife.expire_after_update(&(), &ip, now, minute),
            hour,
            "a later success is kept for the hour"
        );
        assert_eq!(
            ServerIpLife.expire_after_update(&(), &None, now, hour),
            minute
        );
    }
}
