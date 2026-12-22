//! Simple Redis-backed limits.

use anyhow::Result;
use fred::prelude::KeysInterface;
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
