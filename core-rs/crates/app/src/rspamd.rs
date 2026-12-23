//! The rspamd web interface behind the console, logged in with the
//! controller password.
//!
//! The console shows it in an iframe, which sends cookies but no token. So
//! an admin's API calls set a signed `ferropost_rspamd` cookie bound to
//! their login session: logging out, losing the admin role, a new password
//! or a disabled account ends access at once.

use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{AUTHORIZATION, COOKIE};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use ferropost_domain::rbac::ADMIN_ROLE;
use ferropost_domain::spam_score::Checked;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::auth::{ACCESS_TTL_SECS, Claims};
use crate::conn::{ClientIp, ConnInfo};
use crate::state::AppState;

pub const COOKIE_NAME: &str = "ferropost_rspamd";
const PASSWORD_OPTION: &str = "rspamd_worker_controller_password";
/// A cookie this close to its end is renewed by the next API call.
const RENEW_SECS: i64 = 3600;
/// Blocklists that do not answer take rspamd some seconds.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/rspamd", any(proxy))
        .route("/rspamd/", any(proxy))
        .route("/rspamd/{*rest}", any(proxy))
}

/// The login session a cookie belongs to: the token's session ID, else the
/// token's own ID (tokens of older installs have no session ID).
fn session_of(claims: &Claims) -> Option<String> {
    let session = match (&claims.sid, &claims.jti) {
        (Some(sid), _) => sid.clone(),
        (None, Some(jti)) => format!("j:{jti}"),
        (None, None) => return None,
    };
    session
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b':' || b == b'-' || b == b'_')
        .then_some(session)
}

fn mac(secret: &str, account: i64, session: &str, exp: i64) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(format!("ferropost:rspamd:{secret}").as_bytes())
        .expect("any key length");
    mac.update(format!("{account}.{session}.{exp}").as_bytes());
    hex::encode(&mac.finalize().into_bytes()[..16])
}

/// A verified cookie.
#[derive(Debug, PartialEq, Eq)]
struct Pass {
    account: i64,
    session: String,
    exp: i64,
}

fn verify(secret: &str, value: &str, now: i64) -> Option<Pass> {
    let (body, tag) = value.rsplit_once('.')?;
    let mut fields = body.splitn(3, '.');
    let account: i64 = fields.next()?.parse().ok()?;
    let session = fields.next()?.to_owned();
    let exp: i64 = fields.next()?.parse().ok()?;
    let expected = mac(secret, account, &session, exp);
    let same = expected.len() == tag.len()
        && expected
            .bytes()
            .zip(tag.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0;
    // No login session's cookie lasts longer than its access token.
    (same && exp > now && exp - now <= ACCESS_TTL_SECS).then_some(Pass {
        account,
        session,
        exp,
    })
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(n, _)| *n == name)
        .map(|(_, v)| v)
}

/// The `Set-Cookie` an admin's API response carries when their rspamd
/// cookie is missing, belongs to another session or is about to end.
pub fn renewal(
    state: &AppState,
    headers: &HeaderMap,
    claims: &Claims,
    tls: bool,
    now: i64,
) -> Option<HeaderValue> {
    let exp = claims.exp?.min(now + ACCESS_TTL_SECS);
    let session = session_of(claims)?;
    let secret = &state.config.jwt_secret;
    let current = cookie(headers, COOKIE_NAME).and_then(|v| verify(secret, v, now));
    let fine = current.is_some_and(|c| {
        c.account == claims.account_id
            && c.session == session
            && (c.exp >= exp || c.exp - now > RENEW_SECS)
    });
    if fine || exp <= now {
        return None;
    }
    issue(secret, claims.account_id, &session, exp, tls, now)
}

fn issue(
    secret: &str,
    account: i64,
    session: &str,
    exp: i64,
    tls: bool,
    now: i64,
) -> Option<HeaderValue> {
    let value = format!(
        "{account}.{session}.{exp}.{}",
        mac(secret, account, session, exp)
    );
    HeaderValue::from_str(&format!(
        "{COOKIE_NAME}={value}; Path=/rspamd; Max-Age={}; HttpOnly; SameSite=Strict{}",
        exp - now,
        if tls { "; Secure" } else { "" }
    ))
    .ok()
}

/// The cookie for a token pair just issued (login, refresh, SSO), so the
/// interface works before the console's first other call.
pub fn for_new_tokens(
    state: &AppState,
    account: i64,
    roles: &[String],
    session: &str,
    tls: bool,
) -> Option<HeaderValue> {
    if !roles.iter().any(|r| r == ADMIN_ROLE) {
        return None;
    }
    let now = chrono::Utc::now().timestamp();
    issue(
        &state.config.jwt_secret,
        account,
        session,
        now + ACCESS_TTL_SECS,
        tls,
        now,
    )
}

/// Clears the cookie (logout).
pub fn clearing() -> HeaderValue {
    HeaderValue::from_static(
        "ferropost_rspamd=; Path=/rspamd; Max-Age=0; HttpOnly; SameSite=Strict",
    )
}

/// Has rspamd check a mail without keeping it in its history or learning
/// from it.
pub async fn check(
    state: &AppState,
    mail: Vec<u8>,
    from: &str,
    recipient: &str,
) -> anyhow::Result<Checked> {
    let password = ferropost_store::options::get_string(&state.store.pg, PASSWORD_OPTION).await?;
    let url = format!("{}/checkv2", state.config.rspamd_url.trim_end_matches('/'));
    let answer = reqwest::Client::builder()
        .no_proxy()
        .timeout(CHECK_TIMEOUT)
        .build()?
        .post(url)
        .header("Password", password.unwrap_or_default())
        .header("From", from)
        .header("Rcpt", recipient)
        .header("Flags", "no_log,no_stat")
        .body(mail)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    Ok(serde_json::from_slice(&answer)?)
}

/// Whether the request carries a live admin session.
async fn allowed(state: &AppState, headers: &HeaderMap) -> bool {
    let now = chrono::Utc::now().timestamp();
    let Some(pass) =
        cookie(headers, COOKIE_NAME).and_then(|v| verify(&state.config.jwt_secret, v, now))
    else {
        return false;
    };
    let redis = &state.store.redis;
    let revoked = match pass.session.strip_prefix("j:") {
        Some(jti) => ferropost_store::tokens::is_revoked(redis, jti).await,
        None => ferropost_store::tokens::session_revoked(redis, &pass.session).await,
    };
    if !matches!(revoked, Ok(false)) {
        return false;
    }
    matches!(
        crate::auth::account_access(state, pass.account).await,
        Ok(Some(access)) if access.roles.iter().any(|r| r == ADMIN_ROLE)
            // A token's own ID (`j:`) carries no password stamp.
            && (pass.session.starts_with("j:")
                || crate::auth::session_current(&pass.session, &access.password_stamp)
                    != Some(false))
    )
}

async fn proxy(State(state): State<AppState>, req: Request) -> Response {
    if !allowed(&state, req.headers()).await {
        return (StatusCode::FORBIDDEN, "Access denied").into_response();
    }
    let password = ferropost_store::options::get_string(&state.store.pg, PASSWORD_OPTION)
        .await
        .unwrap_or_else(|err| {
            tracing::warn!(error = %format!("{err:#}"), "rspamd controller password not read");
            None
        });
    let tls = req.extensions().get::<ConnInfo>().is_some_and(|c| c.tls);
    let ip = req
        .extensions()
        .get::<ClientIp>()
        .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |c| c.0);
    let (mut parts, body) = req.into_parts();
    let path = parts.uri.path();
    let path = path.strip_prefix("/rspamd").unwrap_or(path);
    let path = if path.is_empty() { "/" } else { path };
    let target = match parts.uri.query() {
        Some(query) => format!("{path}?{query}"),
        None => path.to_owned(),
    };
    let Ok(uri) = target.parse::<Uri>() else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    parts.uri = uri;
    // rspamd needs none of the console's credentials.
    parts.headers.remove(COOKIE);
    parts.headers.remove(AUTHORIZATION);
    let password_header = HeaderName::from_static("password");
    parts.headers.remove(&password_header);
    if let Some(value) = password.and_then(|p| HeaderValue::from_str(&p).ok()) {
        parts.headers.insert(password_header, value);
    }
    match state
        .rspamd
        .send(Request::from_parts(parts, body), ip, tls)
        .await
    {
        Ok(response) => response,
        Err(err) => {
            tracing::warn!(error = %err, "rspamd controller unreachable");
            (StatusCode::BAD_GATEWAY, Body::from("Bad Gateway")).into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_verify() {
        let value = format!("7.sid1.100.{}", mac("s", 7, "sid1", 100));
        assert_eq!(
            verify("s", &value, 50),
            Some(Pass {
                account: 7,
                session: "sid1".into(),
                exp: 100
            })
        );
        assert_eq!(verify("s", &value, 100), None, "expired");
        assert_eq!(verify("other", &value, 50), None, "another secret");
        let long = 100 + ACCESS_TTL_SECS;
        let year = format!("7.sid1.{long}.{}", mac("s", 7, "sid1", long));
        assert_eq!(verify("s", &year, 50), None, "longer than any session");
        let forged = value.replacen("7.", "1.", 1);
        assert_eq!(verify("s", &forged, 50), None, "another account");
        assert_eq!(verify("s", "garbage", 50), None);
        let j = format!("1.j:abc.100.{}", mac("s", 1, "j:abc", 100));
        assert_eq!(verify("s", &j, 0).map(|p| p.session), Some("j:abc".into()));
    }

    #[test]
    fn reads_cookies() {
        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            HeaderValue::from_static("a=1; ferropost_rspamd=v.1; b=2"),
        );
        assert_eq!(cookie(&headers, COOKIE_NAME), Some("v.1"));
        assert_eq!(cookie(&headers, "c"), None);
    }
}
