//! Key/value settings in `bm_options`.

use anyhow::Result;
use sqlx::PgPool;

pub const CURRENT_LANGUAGE: &str = "CurrentLanguage";
/// The domain system mail is sent from.
pub const DEFAULT_SENDER_DOMAIN: &str = "default_sender_domain";
/// Public URL of the console behind a reverse proxy.
pub const REVERSE_PROXY: &str = "reverse_proxy_domain";
/// The API token for the DNS zones at Cloudflare.
pub const CLOUDFLARE_TOKEN: &str = "cloudflare_api_token";

pub async fn get(pg: &PgPool, name: &str) -> Result<Option<String>> {
    let value = sqlx::query_scalar::<_, String>("SELECT value FROM bm_options WHERE name = $1")
        .bind(name)
        .fetch_optional(pg)
        .await?;
    Ok(value.filter(|v| !v.is_empty()))
}

pub async fn set(pg: &PgPool, name: &str, value: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO bm_options (name, value) VALUES ($1, $2)
         ON CONFLICT (name) DO UPDATE SET value = EXCLUDED.value",
    )
    .bind(name)
    .bind(value)
    .execute(pg)
    .await?;
    Ok(())
}

/// Sets `name` only if absent or empty, then returns the stored value (so
/// concurrent callers agree on one value). The options kept this way are
/// secrets: an empty one would let anyone sign.
pub async fn get_or_init(pg: &PgPool, name: &str, value: &str) -> Result<String> {
    Ok(sqlx::query_scalar::<_, String>(
        "INSERT INTO bm_options (name, value) VALUES ($1, $2)
         ON CONFLICT (name) DO UPDATE
            SET value = COALESCE(NULLIF(bm_options.value, ''), EXCLUDED.value)
         RETURNING value",
    )
    .bind(name)
    .bind(value)
    .fetch_one(pg)
    .await?)
}

/// A string option. Older installs hold some values as JSON (`"text"`);
/// plain values are returned as they are.
pub async fn get_string(pg: &PgPool, name: &str) -> Result<Option<String>> {
    Ok(get(pg, name)
        .await?
        .map(|raw| serde_json::from_str::<String>(&raw).unwrap_or(raw))
        .filter(|v| !v.trim().is_empty()))
}

/// Writes a string option, stored as it is.
pub async fn set_string(pg: &PgPool, name: &str, value: &str) -> Result<()> {
    set(pg, name, value).await
}

/// A boolean option (stored as `true`/`false`); `None` when unset or not a
/// boolean.
pub async fn get_bool(pg: &PgPool, name: &str) -> Result<Option<bool>> {
    Ok(get(pg, name)
        .await?
        .and_then(|raw| serde_json::from_str::<bool>(raw.trim()).ok()))
}

pub async fn set_bool(pg: &PgPool, name: &str, value: bool) -> Result<()> {
    set(pg, name, if value { "true" } else { "false" }).await
}
