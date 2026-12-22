//! Stops password guessing at the mail services: a client with too many
//! different wrong passwords is refused for a while.
//!
//! Dovecot asks here before each login and reports how it went (its "auth
//! policy" protocol); Postfix logs in through Dovecot, so this covers IMAP,
//! POP3 and SMTP. The webmail uses the same counters. fail2ban cannot do
//! this: it only sees the core's own network.
//!
//! The same wrong password counts once, so a phone that keeps trying an old
//! one blocks nobody. When Redis is away, logins go on uncounted.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::Json;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use ferropost_store::ratelimit;
use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::auth::bearer_token;
use crate::state::AppState;

/// Where Dovecot asks (`Dockerfiles/dovecot/dovecot.sh`).
pub const PATH: &str = "/__ferropost/login-policy";
/// Different wrong passwords one client may try in [`WINDOW_SECS`].
const LIMIT: i64 = 20;
const WINDOW_SECS: i64 = 3600;
const BLOCK_SECS: i64 = 3600;
const MAX_BODY: usize = 16 * 1024;
/// Most of a login name that is logged: it is whatever the client sent.
const LOGGED_LOGIN: usize = 255;

/// The key Dovecot shows, made from `REDISPASS` on both sides.
pub fn key(redis_password: &str) -> String {
    hex::encode(Sha256::digest(format!(
        "ferropost login policy:{redis_password}"
    )))
}

/// Whether a request to [`PATH`] is Dovecot's.
pub fn is_dovecot(state: &AppState, req: &Request) -> bool {
    let Some(password) = state.config.env.get("REDISPASS").filter(|p| !p.is_empty()) else {
        return false;
    };
    let Some(given) = bearer_token(req.headers()) else {
        return false;
    };
    // Compared through a MAC, which takes the same time for any key.
    let mac = |text: &str| {
        let mut mac = Hmac::<Sha256>::new_from_slice(password.as_bytes()).expect("any key length");
        mac.update(text.as_bytes());
        mac
    };
    mac(&key(&password))
        .verify_slice(&mac(given).finalize().into_bytes())
        .is_ok()
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Attempt {
    login: String,
    /// A short hash of the password, which only Dovecot can make.
    pwhash: String,
    remote: String,
    success: bool,
    policy_reject: bool,
    /// "internal" when Dovecot could not check the password.
    fail_type: String,
}

/// Answers Dovecot: status -1 refuses the login, 0 lets it go on.
pub async fn answer(state: &AppState, req: Request) -> Response {
    let report = req
        .uri()
        .query()
        .is_some_and(|q| q.contains("command=report"));
    let Ok(body) = axum::body::to_bytes(req.into_body(), MAX_BODY).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let Ok(attempt) = serde_json::from_slice::<Attempt>(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let mut status = 0;
    if let Ok(ip) = attempt.remote.trim().parse::<IpAddr>() {
        if !report {
            if blocked(state, ip).await {
                status = -1;
            }
        } else if !attempt.success && !attempt.policy_reject && attempt.fail_type != "internal" {
            failed(state, ip, &attempt.login, &attempt.pwhash).await;
        }
    }
    Json(serde_json::json!({"status": status, "msg": ""})).into_response()
}

/// The clients counted together: one IPv4 address, or the /64 an IPv6
/// client can pick its addresses from. `None` for addresses that stand for
/// many people: this machine, private networks and the Docker network
/// (webmail, the core, and visitors whose address Docker hides).
fn client(state: &AppState, ip: IpAddr) -> Option<String> {
    let ip = ip.to_canonical();
    let docker = state
        .config
        .env
        .get("IPV4_NETWORK")
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "172.66.1".to_owned());
    match ip {
        IpAddr::V4(v4) => {
            let shared = v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.to_string().starts_with(&format!("{}.", docker.trim()));
            (!shared).then(|| v4.to_string())
        }
        IpAddr::V6(v6) => {
            let shared = v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_unique_local()
                || v6.is_unicast_link_local();
            let [a, b, c, d, ..] = v6.segments();
            (!shared).then(|| Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0).to_string())
        }
    }
}

/// Whether `ip` stands for one client, so that limits may apply to it.
pub fn is_counted(state: &AppState, ip: IpAddr) -> bool {
    client(state, ip).is_some()
}

/// A few places for each client, for work it may not do too much of at once.
pub struct Places {
    each: usize,
    taken: Mutex<HashMap<String, Arc<Semaphore>>>,
}

impl Places {
    pub fn new(each: usize) -> Self {
        Self {
            each,
            taken: Mutex::default(),
        }
    }

    /// A place until the permit is dropped; `None` when none got free in
    /// time.
    pub async fn take(&self, client: String, wait: Duration) -> Option<OwnedSemaphorePermit> {
        let places = {
            let mut taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
            // Permits and waiting clients hold theirs.
            taken.retain(|_, places| Arc::strong_count(places) > 1);
            taken
                .entry(client)
                .or_insert_with(|| Arc::new(Semaphore::new(self.each)))
                .clone()
        };
        tokio::time::timeout(wait, places.acquire_owned())
            .await
            .ok()?
            .ok()
    }
}

/// Whether logins from `ip` are refused for now.
pub async fn blocked(state: &AppState, ip: IpAddr) -> bool {
    let Some(client) = client(state, ip) else {
        return false;
    };
    ratelimit::is_set(&state.store.redis, &format!("maillogin:blocked:{client}"))
        .await
        .unwrap_or_else(|err| {
            tracing::warn!(error = %format!("{err:#}"), "blocked mail logins not read");
            false
        })
}

/// Counts a wrong password; `password` may be a hash of it.
pub async fn failed(state: &AppState, ip: IpAddr, login: &str, password: &str) {
    let Some(client) = client(state, ip) else {
        return;
    };
    let mut mac =
        Hmac::<Sha256>::new_from_slice(state.config.jwt_secret.as_bytes()).expect("any key length");
    mac.update(login.trim().to_lowercase().as_bytes());
    mac.update(&[0]);
    mac.update(password.as_bytes());
    let attempt = hex::encode(&mac.finalize().into_bytes()[..12]);
    let redis = &state.store.redis;
    let done = async {
        let key = format!("maillogin:failed:{client}");
        if ratelimit::distinct_in_window(redis, &key, &attempt, WINDOW_SECS).await? >= LIMIT
            && ratelimit::first_in_window(redis, &format!("maillogin:blocked:{client}"), BLOCK_SECS)
                .await?
        {
            let login: String = login.chars().take(LOGGED_LOGIN).collect();
            // Quoted: it may hold line breaks.
            tracing::warn!(%client, ?login, "mail logins blocked for an hour: too many wrong passwords");
        }
        anyhow::Ok(())
    };
    if let Err(err) = done.await {
        tracing::warn!(error = %format!("{err:#}"), "wrong mail password not counted");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn places_are_per_client() {
        let wait = Duration::from_millis(20);
        let places = Places::new(2);
        let first = places.take("a".to_owned(), wait).await;
        let second = places.take("a".to_owned(), wait).await;
        assert!(first.is_some() && second.is_some());
        assert!(places.take("a".to_owned(), wait).await.is_none());
        assert!(places.take("b".to_owned(), wait).await.is_some());
        drop(first);
        assert!(places.take("a".to_owned(), wait).await.is_some());
        drop(second);
        let _last = places.take("c".to_owned(), wait).await;
        assert_eq!(places.taken.lock().expect("lock").len(), 1, "free ones go");
    }
}
