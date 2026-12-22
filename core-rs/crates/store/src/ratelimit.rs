//! Simple Redis-backed limits.

use anyhow::Result;
use fred::prelude::{KeysInterface, SetsInterface};
use fred::types::{Expiration, SetOptions};

use crate::RedisClient;

/// True the first time `key` is seen within `window_secs`, false after.
pub async fn first_in_window(redis: &RedisClient, key: &str, window_secs: i64) -> Result<bool> {
    let set: Option<String> = redis
        .set(
            format!("ferropost:limit:{key}"),
            "1",
            Some(Expiration::EX(window_secs)),
            Some(SetOptions::NX),
            false,
        )
        .await?;
    Ok(set.is_some())
}

/// Counts one more `key` and returns how many there were within
/// `window_secs` of the first.
pub async fn count_in_window(redis: &RedisClient, key: &str, window_secs: i64) -> Result<i64> {
    let key = format!("ferropost:limit:{key}");
    let count: i64 = redis.incr(&key).await?;
    let left: i64 = redis.ttl(&key).await?;
    if left < 0 {
        let _: () = redis.expire(&key, window_secs, None).await?;
    }
    Ok(count)
}

/// Adds `member` to the set `key` and returns how many different ones it
/// got within `window_secs` of the first.
pub async fn distinct_in_window(
    redis: &RedisClient,
    key: &str,
    member: &str,
    window_secs: i64,
) -> Result<i64> {
    let key = format!("ferropost:limit:{key}");
    let _: () = redis.sadd(&key, member).await?;
    let left: i64 = redis.ttl(&key).await?;
    if left < 0 {
        let _: () = redis.expire(&key, window_secs, None).await?;
    }
    Ok(redis.scard(&key).await?)
}

/// Whether [`first_in_window`] has seen `key` within its window.
pub async fn is_set(redis: &RedisClient, key: &str) -> Result<bool> {
    let found: i64 = redis.exists(format!("ferropost:limit:{key}")).await?;
    Ok(found > 0)
}
