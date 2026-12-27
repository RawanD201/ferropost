//! `/api/mailbox/*`; many at once are in `mailbox_batch`.
//!
//! New and changed passwords are hashed with SHA512-CRYPT; the list leaves
//! out the passwords; the audit log never records them; `update` keeps
//! fields it is not given; the domain must exist and local parts are
//! validated; the mail of a deleted mailbox is kept under another name,
//! where a new mailbox with the same address does not see it.

use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use ferropost_domain::audit::LogType;
use ferropost_domain::contacts::is_valid_email;
use ferropost_domain::mail::{is_safe_hostname, mx_hostname_fallback};
use ferropost_domain::mailboxes::{
    DEFAULT_QUOTA, Mailbox, existing_local_part_valid, local_part_valid,
};
use ferropost_domain::paging::Page;
use ferropost_sender::smtp::mailbox_credentials;
use ferropost_store::mailboxes::{self as store, MailboxChanges, NewMailbox};
use serde::{Deserialize, Serialize};

use super::now;
use crate::audit::Audit;
use crate::body::ApiBody;
use crate::de::{ApiQuery, opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::mailboxes;
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/mailbox/create", post(create))
        .route("/api/mailbox/update", post(update))
        .route("/api/mailbox/delete", post(delete))
        .route("/api/mailbox/list", get(list))
        .route("/api/mailbox/all_email", get(all_email))
}

const FLAG: &[i64] = &[0, 1];
const MIN_PASSWORD: usize = 8;

/// A domain field: a hostname this server handles, lower-cased.
pub(super) async fn known_domain(
    state: &AppState,
    lang: &str,
    value: &Option<String>,
) -> Result<String, ApiError> {
    let domain = validate::required("domain", value)?.to_ascii_lowercase();
    if !(is_safe_hostname(&domain) && domain.contains('.')) {
        return Err(ApiError::Validation(format!(
            "The domain value `{domain}` is not a valid domain format"
        )));
    }
    if !store::domain_exists(&state.store.pg, &domain).await? {
        return Err(ApiError::Rejected(state.i18n.tr(
            lang,
            "Domain not found",
            &[],
        )));
    }
    Ok(domain)
}

/// An optional domain filter.
pub(super) fn domain_filter(value: &Option<String>) -> Result<Option<String>, ApiError> {
    match value.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        None => Ok(None),
        Some(d) if is_safe_hostname(d) && d.contains('.') => Ok(Some(d.to_ascii_lowercase())),
        Some(d) => Err(ApiError::Validation(format!(
            "The domain value `{d}` is not a valid domain format"
        ))),
    }
}

fn check_password(password: &str) -> Result<(), ApiError> {
    // The message must not repeat the password.
    if password.chars().count() < MIN_PASSWORD {
        return Err(ApiError::Validation(format!(
            "The password length must be equal or greater than {MIN_PASSWORD}"
        )));
    }
    Ok(())
}

fn credentials(password: &str) -> Result<(String, String), ApiError> {
    Ok(mailbox_credentials(password)?)
}

/// What the audit log records of a mailbox: never its passwords.
#[derive(Serialize)]
struct Logged<'a> {
    username: &'a str,
    full_name: &'a str,
    is_admin: i32,
    quota: i64,
    quota_active: i32,
    active: i32,
}

impl<'a> From<&'a Mailbox> for Logged<'a> {
    fn from(m: &'a Mailbox) -> Self {
        Self {
            username: &m.username,
            full_name: &m.full_name,
            is_admin: m.is_admin,
            quota: m.quota,
            quota_active: m.quota_active,
            active: m.active,
        }
    }
}

impl<'a> From<&NewMailbox<'a>> for Logged<'a> {
    fn from(m: &NewMailbox<'a>) -> Self {
        Self {
            username: m.username,
            full_name: m.full_name,
            is_admin: m.is_admin,
            quota: m.quota,
            quota_active: m.quota_active,
            active: m.active,
        }
    }
}

#[derive(Debug, Deserialize)]
struct MailboxBody {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    full_name: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    local_part: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    password: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    active: Option<i64>,
    #[serde(default, rename = "isAdmin", deserialize_with = "opt_i64")]
    is_admin: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    quota: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    quota_active: Option<i64>,
}

fn local_part(value: &Option<String>, valid: fn(&str) -> bool) -> Result<String, ApiError> {
    let local = validate::required("local_part", value)?.to_ascii_lowercase();
    if !valid(&local) {
        return Err(ApiError::Validation(format!(
            "The local_part value `{local}` is not a valid mailbox name"
        )));
    }
    Ok(local)
}

pub(super) fn quota(value: Option<i64>) -> Result<Option<i64>, ApiError> {
    match value {
        Some(q) if q < 0 => Err(ApiError::Validation(format!(
            "The quota value `{q}` must be equal or greater than 0"
        ))),
        other => Ok(other),
    }
}

async fn create(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<MailboxBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = known_domain(&state, &lang, &body.domain).await?;
    let local = local_part(&body.local_part, local_part_valid)?;
    let password = validate::required("password", &body.password)?;
    check_password(password)?;
    let username = format!("{local}@{domain}");
    if !is_valid_email(&username) {
        return Err(ApiError::Validation(format!(
            "`{username}` is not a valid email address"
        )));
    }
    let active = validate::optional_one_of("active", body.active, FLAG, 1)? as i32;
    let is_admin = validate::optional_one_of("isAdmin", body.is_admin, FLAG, 0)? as i32;
    let quota_active =
        validate::optional_one_of("quota_active", body.quota_active, FLAG, 1)? as i32;
    let quota = quota(body.quota)?.unwrap_or(DEFAULT_QUOTA);
    let full_name = body
        .full_name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&local)
        .to_owned();
    let (hash, encoded) = credentials(password)?;
    let mailbox = NewMailbox {
        username: &username,
        local_part: &local,
        domain: &domain,
        full_name: &full_name,
        password_hash: &hash,
        password_encoded: &encoded,
        quota,
        quota_active,
        is_admin,
        active,
        now: now(),
    };
    let mut uncounted = Vec::new();
    if !mailboxes::add(&state, &mailbox, &mut uncounted).await? {
        return Err(ApiError::Conflict(state.i18n.tr(
            &lang,
            "mailbox {} already exists",
            &[&username],
        )));
    }
    mailboxes::recount(&state, uncounted);
    audit
        .record_with(
            LogType::Mailboxes,
            &format!("Add email address :{username} successfully"),
            &Logged::from(&mailbox),
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Mailbox added successfully", &[]),
        (),
    ))
}

async fn update(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<MailboxBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = validate::required("domain", &body.domain)?.to_ascii_lowercase();
    let local = local_part(&body.local_part, existing_local_part_valid)?;
    let username = format!("{local}@{domain}");
    let new_credentials = match body
        .password
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        Some(password) => {
            check_password(password)?;
            Some(credentials(password)?)
        }
        None => None,
    };
    let opt_flag = |field: &str, value: Option<i64>| -> Result<Option<i32>, ApiError> {
        value
            .map(|v| validate::one_of(field, Some(v), FLAG).map(|v| v as i32))
            .transpose()
    };
    let new_password = new_credentials.is_some();
    let changes = MailboxChanges {
        // An emptied name falls back to the local part; an absent one is kept.
        full_name: body.full_name.as_deref().map(|name| match name.trim() {
            "" => local.clone(),
            name => name.to_owned(),
        }),
        credentials: new_credentials,
        is_admin: opt_flag("isAdmin", body.is_admin)?,
        quota: quota(body.quota)?,
        active: opt_flag("active", body.active)?,
        quota_active: opt_flag("quota_active", body.quota_active)?,
    };
    let (before, after) = store::update(&state.store.pg, &username, &changes, now())
        .await?
        .ok_or_else(|| ApiError::NotFound(state.i18n.tr(&lang, "Mailbox not found", &[])))?;
    if new_password || (before.active == 1 && after.active != 1) {
        crate::maildir::end_sessions(&state, vec![username.clone()]);
    }
    if (before.quota, before.quota_active) != (after.quota, after.quota_active)
        && mailboxes::needs_recount(
            &state,
            &after.domain,
            &after.local_part,
            after.quota,
            after.quota_active == 1,
        )
    {
        mailboxes::recount(&state, vec![username.clone()]);
    }
    audit
        .record_with(
            LogType::Mailboxes,
            &format!("Updated mailbox:{username} successfully"),
            &Logged::from(&after),
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Mailbox updated successfully", &[]),
        (),
    ))
}

#[derive(Debug, Deserialize)]
struct DeleteBody {
    #[serde(default)]
    emails: Option<Vec<String>>,
}

async fn delete(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<DeleteBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let emails = body.emails.unwrap_or_default();
    if emails.is_empty() {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "Email addresses cannot be empty",
            &[],
        )));
    }
    let emails: Vec<String> = emails
        .iter()
        .map(|e| e.trim().to_ascii_lowercase())
        .filter(|e| !e.is_empty())
        .collect();
    if emails.is_empty() {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "No valid email addresses provided",
            &[],
        )));
    }
    for email in &emails {
        crate::mail_copy::stop(&state, email).await?;
    }
    let deleted = store::delete_many(&state.store.pg, &emails).await?;
    mailboxes::set_mail_aside(&state, deleted.clone()).await;
    crate::maildir::end_sessions(&state, deleted.clone());
    for email in &deleted {
        audit
            .record(
                LogType::Mailboxes,
                &format!("Deleted mailbox:{email} successfully"),
            )
            .await;
    }
    let msg = if deleted.is_empty() {
        state
            .i18n
            .tr(&lang, "No mailboxes were deleted (they may not exist)", &[])
    } else {
        state.i18n.tr(
            &lang,
            "Successfully deleted {} mailbox(es)",
            &[&deleted.len()],
        )
    };
    Ok(ApiResponse::ok(msg, ()))
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    #[serde(default, deserialize_with = "opt_string")]
    keyword: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    page: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    page_size: Option<i64>,
}

#[derive(Serialize)]
struct Listed {
    #[serde(flatten)]
    mailbox: Mailbox,
    /// The mail host name to point MX records at.
    mx: String,
}

/// Mailboxes, without their passwords.
async fn list(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> Result<ApiResponse<Page<Listed>>, ApiError> {
    let pg = &state.store.pg;
    let domain = domain_filter(&q.domain)?;
    let page = q.page.filter(|p| *p > 0).unwrap_or(1);
    let page_size = q.page_size.filter(|p| *p > 0).unwrap_or(10).min(1000);
    let (total, rows) =
        store::list(pg, domain.as_deref(), q.keyword.as_deref(), page, page_size).await?;
    let mut hosts = std::collections::HashMap::new();
    let mut list = Vec::with_capacity(rows.len());
    for mut mailbox in rows {
        if !hosts.contains_key(&mailbox.domain) {
            let host = ferropost_store::domains::mail_hostname(pg, &mailbox.domain)
                .await?
                .unwrap_or_else(|| mx_hostname_fallback(&mailbox.domain));
            hosts.insert(mailbox.domain.clone(), host);
        }
        mailbox.password.clear();
        mailbox.password_encode.clear();
        list.push(Listed {
            mx: hosts[&mailbox.domain].clone(),
            mailbox,
        });
    }
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        Page { total, list },
    ))
}

#[derive(Debug, Deserialize)]
struct DomainQuery {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
}

async fn all_email(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<DomainQuery>,
) -> Result<ApiResponse<Vec<String>>, ApiError> {
    let domain = domain_filter(&q.domain)?;
    let rows = store::usernames(&state.store.pg, domain.as_deref()).await?;
    Ok(ApiResponse::ok(state.i18n.tr(&lang, "Success", &[]), rows))
}
