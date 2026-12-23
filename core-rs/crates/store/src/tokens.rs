//! Revoked JWTs and other short-lived login state, in Redis.

use anyhow::Result;
use fred::prelude::KeysInterface;
use fred::types::Expiration;

use crate::RedisClient;

/// Key prefix of older installs, so tokens they revoked stay refused.
pub const REVOKED_PREFIX: &str = "JWT_BLACK_LIST:";
const SESSION_PREFIX: &str = "ferropost:session-revoked:";
const LOGIN_FAILURES_PREFIX: &str = "ferropost:login-failures:";
/// Logins being checked plus failed ones: what the lock counts.
const LOGIN_ATTEMPTS_PREFIX: &str = "ferropost:login-attempts:";
const CAPTCHA_PREFIX: &str = "ferropost:captcha:";
/// Sign-ins whose password was right and whose code is still to come.
const TWO_STEP_PREFIX: &str = "ferropost:two-step:";

pub async fn is_revoked(redis: &RedisClient, jti: &str) -> Result<bool> {
    let count: i64 = redis.exists(format!("{REVOKED_PREFIX}{jti}")).await?;
    Ok(count > 0)
}

/// Revokes a token until it would have expired anyway.
pub async fn revoke(redis: &RedisClient, jti: &str, ttl_secs: i64) -> Result<()> {
    if ttl_secs > 0 && !jti.is_empty() {
        let _: () = redis
            .set(
                format!("{REVOKED_PREFIX}{jti}"),
                "0",
                Some(Expiration::EX(ttl_secs)),
                None,
                false,
            )
            .await?;
    }
    Ok(())
}

/// Ends a login session: every token issued with this session ID.
pub async fn revoke_session(redis: &RedisClient, sid: &str, ttl_secs: i64) -> Result<()> {
    if ttl_secs > 0 && !sid.is_empty() {
        let _: () = redis
            .set(
                format!("{SESSION_PREFIX}{sid}"),
                "1",
                Some(Expiration::EX(ttl_secs)),
                None,
                false,
            )
            .await?;
    }
    Ok(())
}

pub async fn session_revoked(redis: &RedisClient, sid: &str) -> Result<bool> {
    let count: i64 = redis.exists(format!("{SESSION_PREFIX}{sid}")).await?;
    Ok(count > 0)
}

/// Failed logins from `client` in the current window, and seconds left.
pub async fn login_failures(redis: &RedisClient, client: &str) -> Result<(i64, i64)> {
    let key = format!("{LOGIN_FAILURES_PREFIX}{client}");
    let count: Option<i64> = redis.get(&key).await?;
    let ttl: i64 = redis.ttl(&key).await?;
    Ok((count.unwrap_or(0), ttl.max(0)))
}

/// The answer to [`reserve_login`].
#[derive(Debug, Clone, Copy)]
pub struct LoginAttempt {
    /// Whether the password may be checked.
    pub allowed: bool,
    /// Failed logins so far.
    pub failures: i64,
    /// Seconds until the lock ends.
    pub wait: i64,
}

/// Takes one of the `max` attempts `client` has per window, before its
/// password is checked, so requests sent at once cannot all pass a count
/// that is still zero. An allowed attempt ends with
/// [`record_login_failure`] (keeps it), [`release_login`] (gives it back) or
/// [`clear_login_failures`].
pub async fn reserve_login(
    redis: &RedisClient,
    client: &str,
    max: i64,
    window_secs: i64,
) -> Result<LoginAttempt> {
    let key = format!("{LOGIN_ATTEMPTS_PREFIX}{client}");
    let taken: i64 = redis.incr(&key).await?;
    let mut wait: i64 = redis.ttl(&key).await?;
    if wait < 0 {
        let _: () = redis.expire(&key, window_secs, None).await?;
        wait = window_secs;
    }
    let (failures, failures_wait) = login_failures(redis, client).await?;
    Ok(LoginAttempt {
        allowed: taken <= max && failures < max,
        failures,
        wait: wait.max(failures_wait),
    })
}

/// Gives back an attempt that never reached the password check.
pub async fn release_login(redis: &RedisClient, client: &str) -> Result<()> {
    let key = format!("{LOGIN_ATTEMPTS_PREFIX}{client}");
    let left: i64 = redis.decr(&key).await?;
    // The counter ended (expiry, a successful login) in between.
    if left < 0 {
        let _: i64 = redis.del(&key).await?;
    }
    Ok(())
}

/// Counts a failed login; the window restarts with each failure.
pub async fn record_login_failure(
    redis: &RedisClient,
    client: &str,
    window_secs: i64,
) -> Result<i64> {
    let key = format!("{LOGIN_FAILURES_PREFIX}{client}");
    let count: i64 = redis.incr(&key).await?;
    let _: () = redis.expire(&key, window_secs, None).await?;
    let attempts = format!("{LOGIN_ATTEMPTS_PREFIX}{client}");
    let _: () = redis.expire(attempts, window_secs, None).await?;
    Ok(count)
}

pub async fn clear_login_failures(redis: &RedisClient, client: &str) -> Result<()> {
    let _: i64 = redis
        .del(vec![
            format!("{LOGIN_FAILURES_PREFIX}{client}"),
            format!("{LOGIN_ATTEMPTS_PREFIX}{client}"),
        ])
        .await?;
    Ok(())
}

pub async fn store_captcha(
    redis: &RedisClient,
    id: &str,
    answer: &str,
    ttl_secs: i64,
) -> Result<()> {
    let _: () = redis
        .set(
            format!("{CAPTCHA_PREFIX}{id}"),
            answer,
            Some(Expiration::EX(ttl_secs)),
            None,
            false,
        )
        .await?;
    Ok(())
}

/// The captcha's answer, which can be used once.
pub async fn take_captcha(redis: &RedisClient, id: &str) -> Result<Option<String>> {
    Ok(redis.getdel(format!("{CAPTCHA_PREFIX}{id}")).await?)
}

/// Remembers a sign-in that waits for its second step.
pub async fn store_two_step(
    redis: &RedisClient,
    ticket: &str,
    account: &str,
    ttl_secs: i64,
) -> Result<()> {
    let _: () = redis
        .set(
            format!("{TWO_STEP_PREFIX}{ticket}"),
            account,
            Some(Expiration::EX(ttl_secs)),
            None,
            false,
        )
        .await?;
    Ok(())
}

pub async fn two_step(redis: &RedisClient, ticket: &str) -> Result<Option<String>> {
    Ok(redis.get(format!("{TWO_STEP_PREFIX}{ticket}")).await?)
}

/// Ends a waiting sign-in. `false` when it had ended already.
pub async fn end_two_step(redis: &RedisClient, ticket: &str) -> Result<bool> {
    let gone: i64 = redis.del(format!("{TWO_STEP_PREFIX}{ticket}")).await?;
    Ok(gone > 0)
}
