//! PostgreSQL and Redis access.
//!
//! The schema is brought up to date by `migrations/` (see [`migrate`]),
//! databases of older installs included.

#![warn(clippy::too_many_lines)]

pub mod abnormal;
pub mod accounts;
pub mod audit;
pub mod automations;
pub mod campaign_files;
pub mod campaigns;
pub mod certs;
pub mod contacts;
pub mod domains;
pub mod groups;
pub mod lock;
pub mod mail_copies;
pub mod mail_services;
pub mod mailboxes;
pub mod maillog;
pub mod multi_ip;
pub mod options;
pub mod overview;
pub mod ratelimit;
pub mod rbac;
pub mod relay;
pub mod send_api;
pub mod ses;
mod sql;
pub mod subscriptions;
pub mod tags;
pub mod templates;
pub mod tokens;
pub mod tracking;
pub mod two_step;
pub mod warmup;
pub mod webhooks;
pub mod whitelist;

use std::time::Duration;

use anyhow::{Context, Result};
use ferropost_common::Config;
use fred::prelude::{
    Builder, ClientLike, Config as RedisClientConfig, ReconnectPolicy, Server, ServerConfig,
};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

pub use fred::prelude::Client as RedisClient;
pub use sqlx::PgPool;

const CONNECT_ATTEMPTS: u32 = 10;
const RETRY_DELAY: Duration = Duration::from_secs(5);
/// Longest wait for the answer to one Redis command.
const REDIS_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct Store {
    pub pg: PgPool,
    pub redis: RedisClient,
}

impl Store {
    /// Connects to PostgreSQL and Redis, retrying while the other containers
    /// start.
    pub async fn connect(cfg: &Config) -> Result<Self> {
        let pg = retry("postgres", || connect_pg(cfg)).await?;
        let redis = retry("redis", || connect_redis(cfg)).await?;
        Ok(Self { pg, redis })
    }
}

async fn connect_pg(cfg: &Config) -> Result<PgPool> {
    let db = &cfg.database;
    let options = match &db.url {
        Some(url) => url
            .parse::<PgConnectOptions>()
            .context("parse FERROPOST_DATABASE_URL")?,
        None => PgConnectOptions::new()
            .socket(&db.socket_dir)
            .username(&db.user)
            .password(&db.password)
            .database(&db.name),
    }
    .application_name("ferropost");

    let pool = PgPoolOptions::new()
        .max_connections(db.max_connections)
        .acquire_timeout(Duration::from_secs(5))
        .connect_with(options)
        .await
        .context("connect to postgres")?;
    sqlx::query("SELECT 1")
        .execute(&pool)
        .await
        .context("postgres ping")?;
    Ok(pool)
}

async fn connect_redis(cfg: &Config) -> Result<RedisClient> {
    let r = &cfg.redis;
    let config = match &r.url {
        Some(url) => RedisClientConfig::from_url(url).context("parse FERROPOST_REDIS_URL")?,
        None => RedisClientConfig {
            server: ServerConfig::Centralized {
                server: Server::new(r.host.clone(), r.port),
            },
            password: r.password.clone(),
            database: Some(r.db),
            ..Default::default()
        },
    };

    let client = Builder::from_config(config)
        .with_connection_config(|c| c.connection_timeout = Duration::from_secs(5))
        .with_performance_config(|p| p.default_command_timeout = REDIS_TIMEOUT)
        // Without a policy the client stays disconnected after Redis restarts.
        // 0: no limit on the attempts; 0.1 to 30 seconds apart.
        .set_policy(ReconnectPolicy::new_exponential(0, 100, 30_000, 2))
        .build()
        .context("build redis client")?;
    client.init().await.context("connect to redis")?;
    Ok(client)
}

async fn retry<T, F, Fut>(what: &str, mut attempt: F) -> Result<T>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T>>,
{
    let mut last_err = None;
    for n in 1..=CONNECT_ATTEMPTS {
        match attempt().await {
            Ok(value) => {
                tracing::info!(what, "connected");
                return Ok(value);
            }
            Err(err) => {
                tracing::warn!(what, attempt = n, error = %format!("{err:#}"), "connection failed, retrying");
                last_err = Some(err);
                if n < CONNECT_ATTEMPTS {
                    tokio::time::sleep(RETRY_DELAY).await;
                }
            }
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("{what}: no attempts made")))
        .with_context(|| format!("{what} unavailable after {CONNECT_ATTEMPTS} attempts"))
}

/// Outcome of an update that can hit a missing row or a unique constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Write {
    Done,
    NotFound,
    Duplicate,
}

/// Escapes `%`, `_` and `\` so user input matches literally inside `LIKE`.
pub(crate) fn like_escape(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for c in input.chars() {
        if matches!(c, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// A `LIKE` pattern for text containing `input` literally.
pub(crate) fn like_contains(input: &str) -> String {
    format!("%{}%", like_escape(input))
}

/// Longest text kept in an indexed column: a B-tree refuses rows over about
/// 2700 bytes, which would fail the whole insert.
const MAX_INDEXED_BYTES: usize = 2000;

/// The start of `text` that fits an indexed column.
pub(crate) fn indexable(text: &str) -> &str {
    let mut end = text.len().min(MAX_INDEXED_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Brings the database schema up to date (`migrations/`; the first one is
/// written so that it also applies to databases of older installs).
///
/// Migrations a newer core applied are left alone instead of refusing to
/// start, so an update can be rolled back to the previous image; the ones
/// this core knows are still checked against their checksums.
pub async fn migrate(pg: &PgPool) -> Result<()> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.set_ignore_missing(true);
    migrator
        .run(pg)
        .await
        .context("apply database migrations")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{MAX_INDEXED_BYTES, indexable, like_contains};

    #[test]
    fn like_patterns_are_escaped() {
        assert_eq!(like_contains("vip"), "%vip%");
        assert_eq!(like_contains("50%_off\\"), "%50\\%\\_off\\\\%");
    }

    #[test]
    fn long_text_is_cut_for_indexed_columns() {
        assert_eq!(indexable("short"), "short");
        let long = format!("a{}", "é".repeat(MAX_INDEXED_BYTES));
        let kept = indexable(&long);
        assert_eq!(kept.len(), MAX_INDEXED_BYTES - 1, "whole characters only");
        assert!(long.starts_with(kept));
    }
}
