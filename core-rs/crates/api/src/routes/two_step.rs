//! Two-step sign-in: after the password, a code of an authenticator app or
//! one of the recovery codes.
//!
//! - A right password alone gets a ticket, good for five minutes and for one
//!   sign-in, and says nothing else about the account.
//! - Wrong codes are counted per account as well as per client: someone who
//!   knows the password must not get to try every code from many addresses.
//! - Turning it on or off asks for the password again, so a session left
//!   open is not enough, and API tokens cannot do either.
//! - Without phone and recovery codes: `ferropost two-step-off` on the server.
//! - Signing in from aaPanel skips it: the panel has its own sign-in.

use axum::extract::State;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Router};
use base64::Engine;
use ferropost_domain::audit::LogType;
use ferropost_domain::two_step as rules;
use ferropost_store::rbac::{self, LoginAccount};
use ferropost_store::{tokens, two_step as store};
use serde::{Deserialize, Serialize};

use super::sign_in::{FAILURE_WINDOW_SECS, MAX_FAILURES, complete, password_matches, redis_down};
use crate::audit::Audit;
use crate::auth::{CurrentUser, password_stamp};
use crate::body::ApiBody;
use crate::conn::{ClientIp, ConnInfo, client_key};
use crate::de::opt_string;
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;

const TICKET_SECS: i64 = 300;
/// Wrong codes an account may get in [`ACCOUNT_WINDOW_SECS`].
const ACCOUNT_FAILURES: i64 = 10;
const ACCOUNT_WINDOW_SECS: i64 = 900;

pub fn public_routes() -> Router<AppState> {
    Router::new().route("/api/login/two_step", post(second_step))
}

pub fn signed_in_routes() -> Router<AppState> {
    Router::new()
        .route("/api/two_step/status", get(status))
        .route("/api/two_step/setup", post(setup))
        .route("/api/two_step/enable", post(enable))
        .route("/api/two_step/disable", post(disable))
}

pub(super) async fn is_on(state: &AppState, account_id: i64) -> Result<bool, ApiError> {
    Ok(store::get(&state.store.pg, account_id)
        .await?
        .is_some_and(|t| t.enabled))
}

/// What a ticket stands for: the account with its present password.
fn ticket_value(state: &AppState, account: &LoginAccount) -> String {
    let stamp = password_stamp(&state.config.jwt_secret, &account.password);
    format!("{}:{stamp}", account.account_id)
}

pub(super) async fn issue_ticket(
    state: &AppState,
    account: &LoginAccount,
) -> Result<String, ApiError> {
    let ticket = hex::encode(rand::random::<[u8; 32]>());
    let value = ticket_value(state, account);
    tokens::store_two_step(&state.store.redis, &ticket, &value, TICKET_SECS)
        .await
        .map_err(redis_down)?;
    Ok(ticket)
}

/// The account a ticket was issued for, unless its password changed since.
async fn ticket_account(state: &AppState, ticket: &str) -> Result<Option<LoginAccount>, ApiError> {
    let Some(value) = tokens::two_step(&state.store.redis, ticket)
        .await
        .map_err(redis_down)?
    else {
        return Ok(None);
    };
    let id = value.split(':').next().and_then(|id| id.parse().ok());
    let Some(id) = id else { return Ok(None) };
    let account = rbac::account_by_id(&state.store.pg, id).await?;
    Ok(account.filter(|a| a.status == 1 && ticket_value(state, a) == value))
}

/// Whether `code` is right, using it up: of the app, or a recovery code.
async fn code_right(state: &AppState, account_id: i64, code: &str) -> Result<bool, ApiError> {
    let pg = &state.store.pg;
    let Some(row) = store::get(pg, account_id).await?.filter(|t| t.enabled) else {
        return Ok(false);
    };
    let code = rules::cleaned(code);
    let now = chrono::Utc::now().timestamp();
    if let Some(step) = rules::matching_step(&row.secret, &code, now, row.last_step) {
        return Ok(store::use_step(pg, account_id, step).await?);
    }
    Ok(store::use_recovery(pg, account_id, &rules::recovery_hash(&code)).await?)
}

/// Attempts counted under several names (the client, the account): taken
/// before anything is checked, as for passwords.
pub(super) struct Attempts<'a> {
    state: &'a AppState,
    counters: Vec<(String, i64, i64)>,
}

impl<'a> Attempts<'a> {
    pub(super) async fn take(
        state: &'a AppState,
        lang: &str,
        client: &str,
        account_id: i64,
    ) -> Result<Self, ApiError> {
        let attempts = Self {
            state,
            counters: vec![
                (client.to_owned(), MAX_FAILURES, FAILURE_WINDOW_SECS),
                (
                    format!("two-step:{account_id}"),
                    ACCOUNT_FAILURES,
                    ACCOUNT_WINDOW_SECS,
                ),
            ],
        };
        let mut wait = None;
        for (name, max, window) in &attempts.counters {
            let attempt = tokens::reserve_login(&state.store.redis, name, *max, *window)
                .await
                .map_err(redis_down)?;
            if !attempt.allowed {
                wait = wait.max(Some(attempt.wait));
            }
        }
        match wait {
            None => Ok(attempts),
            Some(wait) => {
                attempts.give_back().await?;
                Err(ApiError::Rejected(state.i18n.tr(
                    lang,
                    "Login failed too many times, please try again after {} seconds",
                    &[&wait],
                )))
            }
        }
    }

    async fn give_back(&self) -> Result<(), ApiError> {
        for (name, ..) in &self.counters {
            tokens::release_login(&self.state.store.redis, name)
                .await
                .map_err(redis_down)?;
        }
        Ok(())
    }

    async fn failed(&self) -> Result<(), ApiError> {
        for (name, _, window) in &self.counters {
            tokens::record_login_failure(&self.state.store.redis, name, *window)
                .await
                .map_err(redis_down)?;
        }
        Ok(())
    }

    pub(super) async fn passed(&self) -> Result<(), ApiError> {
        for (name, ..) in &self.counters {
            tokens::clear_login_failures(&self.state.store.redis, name)
                .await
                .map_err(redis_down)?;
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct SecondStepBody {
    /// `two_step` of the answer to `/api/login`.
    #[serde(default, deserialize_with = "opt_string")]
    ticket: Option<String>,
    /// Six digits of the authenticator app, or a recovery code.
    #[serde(default, deserialize_with = "opt_string")]
    code: Option<String>,
}

async fn second_step(
    State(state): State<AppState>,
    Lang(lang): Lang,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    conn: Option<Extension<ConnInfo>>,
    audit: Audit,
    ApiBody(body): ApiBody<SecondStepBody>,
) -> Result<Response, ApiError> {
    let reject = |msg: &str| ApiError::Rejected(state.i18n.tr(&lang, msg, &[]));
    let expired = || {
        ApiError::Conflict(state.i18n.tr(
            &lang,
            "The sign-in has expired, enter your password again",
            &[],
        ))
    };
    let ticket = body.ticket.ok_or_else(expired)?;
    let code = body
        .code
        .ok_or_else(|| reject("Enter the code from your authenticator app"))?;
    let account = ticket_account(&state, &ticket).await?.ok_or_else(expired)?;
    let client = client_key(ip);
    let attempts = Attempts::take(&state, &lang, &client, account.account_id).await?;
    if !code_right(&state, account.account_id, &code).await? {
        attempts.failed().await?;
        return Err(reject("The code is wrong or was used already"));
    }
    attempts.passed().await?;
    if !tokens::end_two_step(&state.store.redis, &ticket)
        .await
        .map_err(redis_down)?
    {
        return Err(expired());
    }
    complete(&state, &lang, &client, account, conn, audit).await
}

/// The caller's own account; refused with an API token.
pub(super) async fn own_account(
    state: &AppState,
    user: &CurrentUser,
) -> Result<LoginAccount, ApiError> {
    if user.api_token {
        return Err(ApiError::Forbidden);
    }
    rbac::account_by_id(&state.store.pg, user.account_id)
        .await?
        .ok_or(ApiError::Forbidden)
}

#[derive(Serialize)]
struct Status {
    enabled: bool,
    recovery_left: i32,
}

async fn status(
    State(state): State<AppState>,
    Lang(lang): Lang,
    user: CurrentUser,
) -> Result<ApiResponse<Status>, ApiError> {
    let row = store::get(&state.store.pg, user.account_id)
        .await?
        .filter(|t| t.enabled);
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        Status {
            enabled: row.is_some(),
            recovery_left: row.map_or(0, |t| t.recovery_left),
        },
    ))
}

#[derive(Debug, Deserialize)]
struct SetupBody {
    #[serde(default)]
    password: Option<String>,
}

#[derive(Serialize)]
struct Setup {
    /// For typing into the app.
    secret: String,
    /// The same as a QR code: a `data:` address of an image.
    qr: String,
}

/// The address an authenticator app reads from the QR code.
fn app_uri(username: &str, host: &str, secret: &str) -> String {
    let mut uri = url::Url::parse("otpauth://totp/").expect("valid base");
    uri.set_path(&format!("/Ferropost:{username}@{host}"));
    uri.query_pairs_mut()
        .append_pair("secret", secret)
        .append_pair("issuer", "Ferropost");
    uri.into()
}

fn qr_image(text: &str) -> anyhow::Result<String> {
    let svg = qrcode::QrCode::new(text)?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(200, 200)
        .build();
    let encoded = base64::engine::general_purpose::STANDARD.encode(svg);
    Ok(format!("data:image/svg+xml;base64,{encoded}"))
}

/// Checks the caller's password again.
pub(super) async fn confirm_password(
    state: &AppState,
    lang: &str,
    attempts: &Attempts<'_>,
    account: &LoginAccount,
    password: Option<String>,
) -> Result<(), ApiError> {
    if !password_matches(password.unwrap_or_default(), account.password.clone()).await {
        attempts.failed().await?;
        return Err(ApiError::Rejected(state.i18n.tr(
            lang,
            "The password is wrong",
            &[],
        )));
    }
    Ok(())
}

async fn setup(
    State(state): State<AppState>,
    Lang(lang): Lang,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    user: CurrentUser,
    ApiBody(body): ApiBody<SetupBody>,
) -> Result<ApiResponse<Setup>, ApiError> {
    let account = own_account(&state, &user).await?;
    let attempts = Attempts::take(&state, &lang, &client_key(ip), account.account_id).await?;
    confirm_password(&state, &lang, &attempts, &account, body.password).await?;
    attempts.passed().await?;
    let secret = rules::base32(&rand::random::<[u8; rules::SECRET_BYTES]>());
    let now = chrono::Utc::now().timestamp();
    if !store::begin(&state.store.pg, account.account_id, &secret, now).await? {
        return Err(ApiError::Conflict(state.i18n.tr(
            &lang,
            "Two-step sign-in is on already",
            &[],
        )));
    }
    let host = state
        .config
        .env
        .get("FERROPOST_HOSTNAME")
        .unwrap_or_default();
    let qr = qr_image(&app_uri(&account.username, &host, &secret))?;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        Setup { secret, qr },
    ))
}

#[derive(Debug, Deserialize)]
struct EnableBody {
    /// The first code of the app.
    #[serde(default, deserialize_with = "opt_string")]
    code: Option<String>,
}

#[derive(Serialize)]
struct Enabled {
    /// Shown this once.
    recovery_codes: Vec<String>,
}

async fn enable(
    State(state): State<AppState>,
    Lang(lang): Lang,
    user: CurrentUser,
    audit: Audit,
    ApiBody(body): ApiBody<EnableBody>,
) -> Result<ApiResponse<Enabled>, ApiError> {
    let account = own_account(&state, &user).await?;
    let pg = &state.store.pg;
    let wrong = || {
        ApiError::Rejected(state.i18n.tr(
            &lang,
            "The code does not match. Check that the time on your phone is right",
            &[],
        ))
    };
    let row = store::get(pg, account.account_id)
        .await?
        .filter(|t| !t.enabled)
        .ok_or_else(wrong)?;
    let code = rules::cleaned(&body.code.unwrap_or_default());
    let now = chrono::Utc::now().timestamp();
    let step = rules::matching_step(&row.secret, &code, now, row.last_step).ok_or_else(wrong)?;
    let recovery_codes: Vec<String> = (0..rules::RECOVERY_CODES)
        .map(|_| rules::recovery_code(&rand::random()))
        .collect();
    let hashes: Vec<String> = recovery_codes
        .iter()
        .map(|c| rules::recovery_hash(c))
        .collect();
    if !store::enable(pg, account.account_id, &row.secret, step, &hashes).await? {
        return Err(wrong());
    }
    audit
        .record(LogType::Login, "Two-step sign-in turned on")
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Two-step sign-in is on", &[]),
        Enabled { recovery_codes },
    ))
}

#[derive(Debug, Deserialize)]
struct DisableBody {
    #[serde(default)]
    password: Option<String>,
    /// Six digits of the authenticator app, or a recovery code.
    #[serde(default, deserialize_with = "opt_string")]
    code: Option<String>,
}

async fn disable(
    State(state): State<AppState>,
    Lang(lang): Lang,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    user: CurrentUser,
    audit: Audit,
    ApiBody(body): ApiBody<DisableBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let account = own_account(&state, &user).await?;
    let attempts = Attempts::take(&state, &lang, &client_key(ip), account.account_id).await?;
    confirm_password(&state, &lang, &attempts, &account, body.password).await?;
    if !code_right(&state, account.account_id, &body.code.unwrap_or_default()).await? {
        attempts.failed().await?;
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "The code is wrong or was used already",
            &[],
        )));
    }
    attempts.passed().await?;
    store::remove(&state.store.pg, account.account_id).await?;
    audit
        .record(LogType::Login, "Two-step sign-in turned off")
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Two-step sign-in is off", &[]),
        (),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_app_scans() {
        assert_eq!(
            app_uri("ad#min", "mail.ex.test", "ABC"),
            "otpauth://totp/Ferropost:ad%23min@mail.ex.test?secret=ABC&issuer=Ferropost"
        );
        let image = qr_image("otpauth://totp/x").expect("image");
        assert!(image.starts_with("data:image/svg+xml;base64,"));
    }
}
