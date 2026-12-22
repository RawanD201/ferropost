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

use std::net::{IpAddr, Ipv6Addr};

use axum::Json;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use ferropost_store::ratelimit;
use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::auth::bearer_token;
use crate::state::AppState;

/// Where Dovecot asks (`Dockerfiles/dovecot/dovecot.sh`).
pub const PATH: &str = "/__ferropost/login-policy";
/// Different wrong passwords one client may try in [`WINDOW_SECS`].
const LIMIT: i64 = 20;
const WINDOW_SECS: i64 = 3600;
const BLOCK_SECS: i64 = 3600;
const MAX_BODY: usize = 16 * 1024;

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
            tracing::warn!(%client, %login, "mail logins blocked for an hour: too many wrong passwords");
        }
        anyhow::Ok(())
    };
    if let Err(err) = done.await {
        tracing::warn!(error = %format!("{err:#}"), "wrong mail password not counted");
    }
}
