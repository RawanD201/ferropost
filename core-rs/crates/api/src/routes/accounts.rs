//! The console's users: administrators manage them, and everyone can see
//! and change their own login.
//!
//! - The main administrator, whose login is in `.env`, cannot be changed or
//!   deleted here, so there is always one.
//! - An API token cannot manage users: someone who got hold of it could
//!   otherwise make a login that outlives it.
//! - A changed role, password or switched-off account counts from the next
//!   request, also in sessions that are open.

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Extension, Router};
use ferropost_domain::audit::LogType;
use ferropost_domain::roles::{Role, password_ok};
use ferropost_domain::settings as rules;
use ferropost_store::accounts::{self as store, Account};
use ferropost_store::{rbac, two_step as two_step_store};
use serde::{Deserialize, Serialize};

use super::now;
use super::two_step::{Attempts, confirm_password, own_account};
use crate::audit::Audit;
use crate::auth::CurrentUser;
use crate::body::ApiBody;
use crate::conn::{ClientIp, client_key};
use crate::de::opt_string;
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/account/list", get(list))
        .route("/api/account/create", post(create))
        .route("/api/account/update", post(update))
        .route("/api/account/delete", post(delete))
        .route("/api/account/two_step_off", post(two_step_off))
}

pub fn signed_in_routes() -> Router<AppState> {
    Router::new()
        .route("/api/account/me", get(me))
        .route("/api/account/password", post(change_password))
}

fn administrator(user: &CurrentUser) -> Result<(), ApiError> {
    if user.is_admin() && !user.api_token {
        Ok(())
    } else {
        Err(ApiError::Forbidden)
    }
}

/// The account whose login `.env` holds.
async fn main_account(state: &AppState) -> Result<Option<i64>, ApiError> {
    let username = state.config.env.get("ADMIN_USERNAME").unwrap_or_default();
    Ok(rbac::admin_account_id(&state.store.pg, &username).await?)
}

async fn hashed(password: String) -> Result<String, ApiError> {
    Ok(
        tokio::task::spawn_blocking(move || pwhash::bcrypt::hash(password))
            .await
            .map_err(|e| anyhow::anyhow!("hash: {e}"))?
            .map_err(|e| anyhow::anyhow!("hash: {e}"))?,
    )
}

/// The role shown for an account; empty for one of an older install.
fn role_of<'a>(roles: impl IntoIterator<Item = &'a String>) -> &'static str {
    let mut known: Vec<Role> = roles
        .into_iter()
        .filter_map(|name| Role::from_name(name))
        .collect();
    known.sort_by_key(|role| *role as u8);
    known.first().map_or("", |role| role.name())
}

#[derive(Serialize)]
struct Me {
    username: String,
    role: &'static str,
    /// Paths of the console's pages this account can use.
    pages: &'static [&'static str],
}

async fn me(
    State(state): State<AppState>,
    Lang(lang): Lang,
    user: CurrentUser,
) -> Result<ApiResponse<Me>, ApiError> {
    let role = role_of(user.roles.iter());
    let account = rbac::account_by_id(&state.store.pg, user.account_id).await?;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        Me {
            username: account.map_or(user.username, |a| a.username),
            role,
            pages: Role::from_name(role).unwrap_or(Role::Admin).pages(),
        },
    ))
}

#[derive(Deserialize)]
struct PasswordBody {
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    new_password: Option<String>,
}

/// Changes the caller's own password, which ends their sessions.
async fn change_password(
    State(state): State<AppState>,
    Lang(lang): Lang,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    user: CurrentUser,
    audit: Audit,
    ApiBody(body): ApiBody<PasswordBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let account = own_account(&state, &user).await?;
    let new = body.new_password.unwrap_or_default();
    password_ok(&new).map_err(|e| ApiError::Validation(state.i18n.tr(&lang, e, &[])))?;
    let attempts = Attempts::take(&state, &lang, &client_key(ip), account.account_id).await?;
    confirm_password(&state, &lang, &attempts, &account, body.password).await?;
    attempts.passed().await?;
    if main_account(&state).await? == Some(account.account_id) {
        super::settings::set_admin_password(&state, &lang, &user, &audit, &new).await?;
    } else {
        let hash = hashed(new).await?;
        rbac::set_login(
            &state.store.pg,
            account.account_id,
            None,
            Some(&hash),
            now(),
        )
        .await?;
        state.caches.roles.invalidate(&account.account_id).await;
        audit
            .record(LogType::Login, "Changed their own password")
            .await;
    }
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Password changed, please sign in again", &[]),
        (),
    ))
}

#[derive(Serialize)]
struct Listed {
    #[serde(flatten)]
    account: Account,
    role: &'static str,
    /// Its login is changed under General instead.
    main: bool,
}

async fn list(
    State(state): State<AppState>,
    Lang(lang): Lang,
    user: CurrentUser,
) -> Result<ApiResponse<Vec<Listed>>, ApiError> {
    administrator(&user)?;
    let main = main_account(&state).await?;
    let accounts = store::list(&state.store.pg).await?;
    let list = accounts
        .into_iter()
        .map(|account| Listed {
            role: role_of(&account.roles),
            main: main == Some(i64::from(account.id)),
            account,
        })
        .collect();
    Ok(ApiResponse::ok(state.i18n.tr(&lang, "Success", &[]), list))
}

fn role_given(state: &AppState, lang: &str, role: Option<&str>) -> Result<Role, ApiError> {
    role.and_then(Role::from_name)
        .ok_or_else(|| ApiError::Validation(state.i18n.tr(lang, "Choose a role", &[])))
}

#[derive(Deserialize)]
struct CreateBody {
    #[serde(default, deserialize_with = "opt_string")]
    username: Option<String>,
    #[serde(default)]
    password: Option<String>,
    /// `admin`, `marketing`, `mail_server` or `viewer`.
    #[serde(default, deserialize_with = "opt_string")]
    role: Option<String>,
}

async fn create(
    State(state): State<AppState>,
    Lang(lang): Lang,
    user: CurrentUser,
    audit: Audit,
    ApiBody(body): ApiBody<CreateBody>,
) -> Result<ApiResponse<()>, ApiError> {
    administrator(&user)?;
    let invalid = |msg: &str| ApiError::Validation(state.i18n.tr(&lang, msg, &[]));
    let username = rules::normalize("ADMIN_USERNAME", &body.username.unwrap_or_default())
        .map_err(|_| invalid("The username needs 4 to 32 letters, numbers or underscores"))?;
    let password = body.password.unwrap_or_default();
    password_ok(&password).map_err(invalid)?;
    let role = role_given(&state, &lang, body.role.as_deref())?;
    let hash = hashed(password).await?;
    store::create(&state.store.pg, &username, &hash, role.name(), now())
        .await?
        .ok_or_else(|| {
            ApiError::Conflict(state.i18n.tr(
                &lang,
                "The username {} is already in use",
                &[&username],
            ))
        })?;
    audit
        .record(
            LogType::Settings,
            &format!("Added the user {username} with the role {}", role.name()),
        )
        .await;
    Ok(ApiResponse::ok(state.i18n.tr(&lang, "User saved", &[]), ()))
}

/// An account that can be changed here: neither the caller's own nor the
/// main administrator's.
async fn changeable(
    state: &AppState,
    lang: &str,
    user: &CurrentUser,
    id: i32,
) -> Result<Account, ApiError> {
    administrator(user)?;
    let account = store::get(&state.store.pg, id)
        .await?
        .ok_or_else(|| ApiError::NotFound(state.i18n.tr(lang, "The user does not exist", &[])))?;
    let refused = if main_account(state).await? == Some(i64::from(id)) {
        "The main administrator can only be changed in the general settings"
    } else if user.account_id == i64::from(id) {
        "You cannot change your own user here"
    } else {
        return Ok(account);
    };
    Err(ApiError::Rejected(state.i18n.tr(lang, refused, &[])))
}

/// Makes open sessions notice a change at once.
async fn changed(state: &AppState, id: i32) {
    state.caches.roles.invalidate(&i64::from(id)).await;
    state.caches.permissions.invalidate_all();
}

#[derive(Deserialize)]
struct UpdateBody {
    id: i32,
    #[serde(default, deserialize_with = "opt_string")]
    role: Option<String>,
    active: bool,
    /// A new password; left out or empty keeps the present one.
    #[serde(default)]
    password: Option<String>,
}

async fn update(
    State(state): State<AppState>,
    Lang(lang): Lang,
    user: CurrentUser,
    audit: Audit,
    ApiBody(body): ApiBody<UpdateBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let account = changeable(&state, &lang, &user, body.id).await?;
    let role = role_given(&state, &lang, body.role.as_deref())?;
    let hash = match body.password.filter(|p| !p.is_empty()) {
        Some(password) => {
            password_ok(&password)
                .map_err(|e| ApiError::Validation(state.i18n.tr(&lang, e, &[])))?;
            Some(hashed(password).await?)
        }
        None => None,
    };
    store::update(
        &state.store.pg,
        body.id,
        role.name(),
        body.active,
        hash.as_deref(),
        now(),
    )
    .await?;
    changed(&state, body.id).await;
    let what = format!(
        "Changed the user {}: role {}, {}{}",
        account.username,
        role.name(),
        if body.active { "on" } else { "off" },
        if hash.is_some() { ", new password" } else { "" }
    );
    audit.record(LogType::Settings, &what).await;
    Ok(ApiResponse::ok(state.i18n.tr(&lang, "User saved", &[]), ()))
}

#[derive(Deserialize)]
struct IdBody {
    id: i32,
}

async fn delete(
    State(state): State<AppState>,
    Lang(lang): Lang,
    user: CurrentUser,
    audit: Audit,
    ApiBody(body): ApiBody<IdBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let account = changeable(&state, &lang, &user, body.id).await?;
    store::delete(&state.store.pg, body.id).await?;
    changed(&state, body.id).await;
    audit
        .record(
            LogType::Settings,
            &format!("Deleted the user {}", account.username),
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "User deleted", &[]),
        (),
    ))
}

/// For a user who lost their phone and recovery codes.
async fn two_step_off(
    State(state): State<AppState>,
    Lang(lang): Lang,
    user: CurrentUser,
    audit: Audit,
    ApiBody(body): ApiBody<IdBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let account = changeable(&state, &lang, &user, body.id).await?;
    two_step_store::remove(&state.store.pg, i64::from(body.id)).await?;
    audit
        .record(
            LogType::Settings,
            &format!(
                "Turned off two-step sign-in of the user {}",
                account.username
            ),
        )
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
    fn strongest_known_role() {
        let roles = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(role_of(&roles(&["viewer", "admin"])), "admin");
        assert_eq!(role_of(&roles(&["editor", "viewer"])), "viewer");
        assert_eq!(role_of(&roles(&["editor"])), "");
    }
}
