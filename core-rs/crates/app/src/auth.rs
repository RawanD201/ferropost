//! JWT authentication, compatible with tokens issued by older installs.

use std::sync::Arc;

use axum::extract::{FromRequestParts, Request, State};
use axum::http::HeaderMap;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::Response;
use ferropost_domain::clock;
use ferropost_domain::rbac::ADMIN_ROLE;
use hmac::{Hmac, KeyInit, Mac};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::envelope::ApiError;
use crate::state::{Access, AppState};

/// Claims of a token; the names are those of already issued tokens.
#[derive(Debug, Clone, Deserialize)]
pub struct Claims {
    #[serde(rename = "accountId")]
    pub account_id: i64,
    pub username: String,
    #[serde(rename = "apiToken", default)]
    pub api_token: bool,
    pub exp: Option<i64>,
    #[serde(default)]
    pub iat: Option<i64>,
    /// When the password was given (missing in tokens from before sessions
    /// could be renewed: those were issued at the sign-in).
    #[serde(default)]
    pub auth_time: Option<i64>,
    pub sub: Option<String>,
    pub jti: Option<String>,
    /// Login session (missing in
    /// tokens of older installs), so logout can end both.
    #[serde(default)]
    pub sid: Option<String>,
}

const ACCESS_SUBJECT: &str = "access_token";
const API_SUBJECT: &str = "api_token";
/// The issuer name in every token; it is not checked, older tokens carry
/// another one.
const ISSUER: &str = "ferropost";
/// How long a token of a sign-in lasts.
pub const SESSION_TTL_SECS: i64 = 86_400;
/// How long a session can be renewed after its sign-in.
const SESSION_MAX_SECS: i64 = 30 * 86_400;

#[derive(Serialize)]
struct Issued<'a> {
    #[serde(rename = "accountId")]
    account_id: i64,
    username: &'a str,
    roles: &'a [String],
    #[serde(rename = "apiToken")]
    api_token: bool,
    exp: i64,
    iat: i64,
    nbf: i64,
    auth_time: i64,
    iss: &'static str,
    sub: &'static str,
    jti: String,
    sid: &'a str,
}

/// A token of a sign-in and the seconds it is valid for.
#[derive(Debug, Clone, Serialize)]
pub struct SessionToken {
    pub token: String,
    pub ttl: i64,
}

fn random_hex(bytes: usize) -> String {
    use rand::Rng;
    let mut buf = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut buf);
    hex::encode(buf)
}

/// A new login session ID, `<random>_<password stamp>`: a session belongs
/// to the password it was opened with and ends when that changes.
pub fn new_session_id(password_stamp: &str) -> String {
    format!("{}_{password_stamp}", random_hex(16))
}

/// Identifies a stored password hash without revealing anything about it.
pub fn password_stamp(secret: &str, password_hash: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(format!("ferropost:session:{secret}").as_bytes())
        .expect("any key length");
    mac.update(password_hash.as_bytes());
    hex::encode(&mac.finalize().into_bytes()[..8])
}

/// Whether session `sid` was opened with the password `stamp` stands for;
/// `None` for an ID without a stamp (issued before stamps existed).
pub fn session_current(sid: &str, stamp: &str) -> Option<bool> {
    sid.rsplit_once('_').map(|(_, opened)| opened == stamp)
}

pub struct JwtVerifier {
    key: DecodingKey,
    signing: EncodingKey,
    validation: Validation,
}

impl JwtVerifier {
    pub fn new(secret: &str) -> Self {
        let mut validation = Validation::new(Algorithm::HS256);
        // API tokens may carry no `exp`; it is still enforced whenever present.
        validation.required_spec_claims.clear();
        validation.validate_exp = true;
        validation.validate_nbf = true;
        validation.leeway = 0;
        Self {
            key: DecodingKey::from_secret(secret.as_bytes()).expect("the secret is not empty"),
            signing: EncodingKey::from_secret(secret.as_bytes()).expect("the secret is not empty"),
            validation,
        }
    }

    /// Verifies signature, expiry and subject.
    pub fn verify(&self, token: &str) -> Option<Claims> {
        let claims = jsonwebtoken::decode::<Claims>(token, &self.key, &self.validation)
            .ok()?
            .claims;
        matches!(claims.sub.as_deref(), Some(ACCESS_SUBJECT | API_SUBJECT)).then_some(claims)
    }

    /// A new API token for `account_id`, valid for `days` (0: no expiry) or
    /// until the next one is issued.
    pub fn issue_api_token(&self, account_id: i64, username: &str, days: u32) -> String {
        let now = clock::now();
        let mut claims = serde_json::json!({
            "accountId": account_id,
            "username": username,
            "roles": [ADMIN_ROLE],
            "apiToken": true,
            "iat": now,
            "nbf": now,
            "iss": ISSUER,
            "sub": API_SUBJECT,
            "jti": random_hex(32),
        });
        if days > 0 {
            claims["exp"] = (now + i64::from(days) * 86_400).into();
        }
        jsonwebtoken::encode(&Header::new(Algorithm::HS256), &claims, &self.signing)
            .unwrap_or_default()
    }

    /// When an API token ends, also one that already did; `None` for a token
    /// without expiry.
    pub fn api_token_expiry(&self, token: &str) -> Option<i64> {
        let mut validation = self.validation.clone();
        validation.validate_exp = false;
        jsonwebtoken::decode::<Claims>(token, &self.key, &validation)
            .ok()?
            .claims
            .exp
    }

    /// Issues the first token of a sign-in, tied to `sid`.
    pub fn issue_session(
        &self,
        account_id: i64,
        username: &str,
        roles: &[String],
        sid: &str,
    ) -> SessionToken {
        let now = clock::now();
        self.session_token(account_id, username, roles, sid, now, SESSION_TTL_SECS)
    }

    /// The next token of the session `claims` belong to, which the caller
    /// has found valid. `None` for an API token, for a session without an ID
    /// (it could not be ended) and when the last sign-in is too long ago.
    pub fn renew_session(&self, claims: &Claims, roles: &[String]) -> Option<SessionToken> {
        let sid = claims.sid.as_deref().filter(|_| !claims.api_token)?;
        let signed_in = claims.auth_time.or(claims.iat)?;
        let left = signed_in + SESSION_MAX_SECS - clock::now();
        (left > 0).then(|| {
            self.session_token(
                claims.account_id,
                &claims.username,
                roles,
                sid,
                signed_in,
                left.min(SESSION_TTL_SECS),
            )
        })
    }

    fn session_token(
        &self,
        account_id: i64,
        username: &str,
        roles: &[String],
        sid: &str,
        auth_time: i64,
        ttl: i64,
    ) -> SessionToken {
        let now = clock::now();
        let claims = Issued {
            account_id,
            username,
            roles,
            api_token: false,
            exp: now + ttl,
            iat: now,
            nbf: now,
            auth_time,
            iss: ISSUER,
            sub: ACCESS_SUBJECT,
            jti: random_hex(32),
            sid,
        };
        SessionToken {
            token: jsonwebtoken::encode(&Header::new(Algorithm::HS256), &claims, &self.signing)
                .unwrap_or_default(),
            ttl,
        }
    }
}

/// Extracts the token from `Authorization: Bearer <token>` (the bare token
/// is accepted too).
pub fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?.trim_start();
    let token = value.strip_prefix("Bearer ").unwrap_or(value).trim();
    (!token.is_empty()).then_some(token)
}

/// The authenticated caller, available to handlers as an extractor.
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub account_id: i64,
    pub username: String,
    pub roles: Arc<[String]>,
    pub api_token: bool,
}

impl CurrentUser {
    pub fn is_admin(&self) -> bool {
        self.roles.iter().any(|r| r == ADMIN_ROLE)
    }

    /// Refuses everyone but an administrator who signed in. An API token may
    /// not change logins or tokens: whoever got hold of it could keep access
    /// after it was replaced.
    pub fn signed_in_admin(&self) -> Result<(), ApiError> {
        if self.is_admin() && !self.api_token {
            Ok(())
        } else {
            Err(ApiError::Forbidden)
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, ApiError> {
        parts
            .extensions
            .get::<CurrentUser>()
            .cloned()
            .ok_or_else(|| ApiError::Unauthorized(String::new()))
    }
}

/// Whether the token or its login session was revoked.
pub async fn revoked(state: &AppState, claims: &Claims) -> Result<bool, ApiError> {
    let redis = &state.store.redis;
    let unavailable = |e: anyhow::Error| ApiError::Unavailable(format!("redis: {e:#}"));
    let jti = claims.jti.as_deref().unwrap_or_default();
    if ferropost_store::tokens::is_revoked(redis, jti)
        .await
        .map_err(unavailable)?
    {
        return Ok(true);
    }
    match claims.sid.as_deref() {
        Some(sid) => ferropost_store::tokens::session_revoked(redis, sid)
            .await
            .map_err(unavailable),
        None => Ok(false),
    }
}

/// Whether `token`, an API token, is the one issued last: regenerating the
/// token ends every earlier one.
pub async fn api_token_current(state: &AppState, token: &str) -> Result<bool, ApiError> {
    let pg = state.store.pg.clone();
    let current = state
        .caches
        .api_token
        .try_get_with((), async move {
            ferropost_store::options::get_string(&pg, API_TOKEN_OPTION)
                .await
                .map(|t| t.map(|t| Arc::<str>::from(t.trim())))
        })
        .await
        .map_err(|e| ApiError::Unavailable(format!("load API token: {e:#}")))?;
    Ok(current.is_some_and(|current| {
        current.len() == token.len()
            && current
                .bytes()
                .zip(token.bytes())
                .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                == 0
    }))
}

/// Option holding the API token.
pub const API_TOKEN_OPTION: &str = "API_TOKEN";
/// How long a new API token is valid unless the console asks otherwise.
pub const API_TOKEN_DAYS: u32 = 365;

/// Route layer for every authenticated API route.
pub async fn require_auth(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let token = bearer_token(req.headers())
        .ok_or_else(|| ApiError::Unauthorized("no authorization".to_owned()))?;
    let claims = state
        .jwt
        .verify(token)
        .ok_or_else(|| ApiError::Unauthorized(String::new()))?;

    // Logout revokes a token by writing its ID to Redis. An unavailable
    // Redis rejects the request.
    if claims.exp.is_some() && revoked(&state, &claims).await? {
        return Err(ApiError::Unauthorized(String::new()));
    }
    if claims.api_token && !api_token_current(&state, token).await? {
        return Err(ApiError::Unauthorized("API token revoked".to_owned()));
    }

    let access = account_access(&state, claims.account_id)
        .await?
        .ok_or_else(|| ApiError::Unauthorized(String::new()))?;
    // API tokens have no session: a new password leaves them alone.
    if let Some(sid) = &claims.sid
        && session_current(sid, &access.password_stamp) == Some(false)
    {
        return Err(ApiError::Unauthorized(
            "The password was changed, please sign in again".to_owned(),
        ));
    }
    let roles = access.roles.clone();

    // An admin's calls keep the cookie the rspamd interface needs fresh. An
    // API token gets none: the cookie would outlive a replaced token.
    let rspamd_cookie = if !claims.api_token && roles.iter().any(|r| r == ADMIN_ROLE) {
        let tls = req
            .extensions()
            .get::<crate::conn::ConnInfo>()
            .is_some_and(|c| c.tls);
        crate::rspamd::renewal(&state, req.headers(), &claims, tls, clock::now())
    } else {
        None
    };

    req.extensions_mut().insert(CurrentUser {
        account_id: claims.account_id,
        username: claims.username,
        roles,
        api_token: claims.api_token,
    });
    let mut response = next.run(req).await;
    if let Some(cookie) = rspamd_cookie {
        response
            .headers_mut()
            .append(axum::http::header::SET_COOKIE, cookie);
    }
    Ok(response)
}

/// An account's roles and password stamp, cached; `None` for an account
/// that is disabled or gone, whose tokens end at once.
pub async fn account_access(
    state: &AppState,
    account_id: i64,
) -> Result<Option<Arc<Access>>, ApiError> {
    state
        .caches
        .roles
        .try_get_with(account_id, async {
            ferropost_store::rbac::account_access(&state.store.pg, account_id)
                .await
                .map(|found| {
                    found.filter(|a| a.status == 1).map(|a| {
                        Arc::new(Access {
                            password_stamp: password_stamp(
                                &state.config.jwt_secret,
                                &a.password_hash,
                            ),
                            roles: a.roles.into(),
                        })
                    })
                })
        })
        .await
        // Not `Unauthorized`: the console would sign the user out.
        .map_err(|e| ApiError::Unavailable(format!("load account roles: {e:#}")))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use jsonwebtoken::{EncodingKey, Header};
    use serde_json::json;

    pub(crate) fn sign(secret: &str, claims: serde_json::Value) -> String {
        jsonwebtoken::encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(secret.as_bytes()).expect("key"),
        )
        .expect("sign")
    }

    pub(crate) fn now() -> i64 {
        clock::now()
    }

    #[test]
    fn accepts_older_access_token() {
        let token = sign(
            "s3cret",
            json!({
                "accountId": 1, "username": "admin", "roles": ["admin"], "apiToken": false,
                "iss": "billion-mail", "sub": "access_token", "jti": "abc",
                "exp": now() + 60, "nbf": now() - 1, "iat": now() - 1
            }),
        );
        let claims = JwtVerifier::new("s3cret").verify(&token).expect("valid");
        assert_eq!(claims.account_id, 1);
        assert_eq!(claims.jti.as_deref(), Some("abc"));
        assert!(!claims.api_token);
    }

    #[test]
    fn accepts_api_token_without_exp() {
        let token = sign(
            "s3cret",
            json!({"accountId": 1, "username": "a", "roles": null, "apiToken": true, "sub": "api_token"}),
        );
        let claims = JwtVerifier::new("s3cret").verify(&token).expect("valid");
        assert!(claims.api_token);
        assert!(claims.exp.is_none());
    }

    #[test]
    fn rejects_expired_wrong_key_and_other_tokens() {
        let verifier = JwtVerifier::new("s3cret");
        let expired = sign(
            "s3cret",
            json!({"accountId": 1, "username": "a", "sub": "access_token", "exp": now() - 1}),
        );
        let other_key = sign(
            "other",
            json!({"accountId": 1, "username": "a", "sub": "access_token", "exp": now() + 60}),
        );
        let other = sign(
            "s3cret",
            json!({"accountId": 1, "username": "a", "sub": "refresh_token", "exp": now() + 60}),
        );
        let not_yet = sign(
            "s3cret",
            json!({"accountId": 1, "username": "a", "sub": "access_token", "nbf": now() + 60}),
        );
        assert!(verifier.verify(&expired).is_none());
        assert!(verifier.verify(&other_key).is_none());
        assert!(verifier.verify(&other).is_none());
        assert!(verifier.verify(&not_yet).is_none());
        assert!(verifier.verify("garbage").is_none());
    }

    #[test]
    fn sessions_belong_to_a_password() {
        let (old, new) = (
            password_stamp("s", "$2b$old"),
            password_stamp("s", "$2b$new"),
        );
        assert_ne!(old, new);
        assert_ne!(old, password_stamp("other", "$2b$old"), "keyed");
        let sid = new_session_id(&old);
        assert_eq!(session_current(&sid, &old), Some(true));
        assert_eq!(session_current(&sid, &new), Some(false));
        assert_eq!(session_current("0123abcd", &new), None, "no stamp");
    }

    #[test]
    fn a_session_is_renewed_for_a_month() {
        let verifier = JwtVerifier::new("s3cret");
        let roles = [ADMIN_ROLE.to_owned()];
        let signed_in = |ago: i64| {
            let claims = json!({
                "accountId": 1, "username": "a", "sub": "access_token", "sid": "s_1",
                "auth_time": now() - ago, "iat": now() - 60, "exp": now() + 60,
            });
            verifier.verify(&sign("s3cret", claims)).expect("valid")
        };
        let renewed = |ago: i64| verifier.renew_session(&signed_in(ago), &roles);

        let next = renewed(86_400).expect("a day later");
        assert_eq!(next.ttl, SESSION_TTL_SECS);
        let claims = verifier.verify(&next.token).expect("valid");
        assert_eq!(claims.sid.as_deref(), Some("s_1"), "the same session");
        assert!(claims.auth_time.is_some_and(|t| now() - t >= 86_400));

        let last = renewed(SESSION_MAX_SECS - 3600).expect("the last hour");
        assert!((3590..=3600).contains(&last.ttl), "{}", last.ttl);
        assert!(renewed(SESSION_MAX_SECS + 1).is_none(), "a month is over");

        let mut older = signed_in(0);
        older.auth_time = None;
        assert!(verifier.renew_session(&older, &roles).is_some());
        older.sid = None;
        assert!(verifier.renew_session(&older, &roles).is_none());
        let mut api = signed_in(0);
        api.api_token = true;
        assert!(verifier.renew_session(&api, &roles).is_none());
    }

    #[test]
    fn bearer_parsing() {
        let mut headers = HeaderMap::new();
        assert_eq!(bearer_token(&headers), None);
        headers.insert(AUTHORIZATION, "Bearer abc".parse().expect("header"));
        assert_eq!(bearer_token(&headers), Some("abc"));
        headers.insert(AUTHORIZATION, "abc".parse().expect("header"));
        assert_eq!(bearer_token(&headers), Some("abc"));
        headers.insert(AUTHORIZATION, "Bearer ".parse().expect("header"));
        assert_eq!(bearer_token(&headers), None);
    }
}
