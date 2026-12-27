//! `/api/mailbox/*` for many mailboxes at once: made with generated names
//! and passwords, written to a file, and read from one.
//!
//! Batch creation uses a secure random generator and only reports mailboxes
//! it actually created; an imported mailbox without a password gets a random
//! one and the default quota.

use axum::Router;
use axum::extract::State;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use ferropost_domain::audit::LogType;
use ferropost_domain::contacts::is_valid_email;
use ferropost_domain::mailboxes::{
    DEFAULT_QUOTA, ImportEntry, export, is_password_hash, local_part_valid, parse_import,
};
use ferropost_sender::smtp::{decode_mailbox_password, mailbox_credentials, random_password};
use ferropost_store::mailboxes::{self as store, NewMailbox};
use serde::Deserialize;

use super::mailboxes::{domain_filter, known_domain, quota};
use super::now;
use crate::audit::Audit;
use crate::body::ApiBody;
use crate::de::{ApiQuery, opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::mailboxes::{self, Generated};
use crate::state::AppState;
use crate::validate;

/// Mailboxes made in one go.
const MAX_BATCH: i64 = 5000;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/mailbox/batch_create", post(batch_create))
        .route("/api/mailbox/export", post(export_file))
        .route("/api/mailbox/import", post(import))
}

#[derive(Debug, Deserialize)]
struct BatchBody {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    quota: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    count: Option<i64>,
    #[serde(default)]
    prefix: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    quota_active: Option<i64>,
}

fn random_letters(n: usize) -> String {
    use rand::RngExt;
    let mut rng = rand::rng();
    (0..n)
        .map(|_| char::from(rng.random_range(b'a'..=b'z')))
        .collect()
}

async fn batch_create(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<BatchBody>,
) -> Result<ApiResponse<Vec<Generated>>, ApiError> {
    let domain = known_domain(&state, &lang, &body.domain).await?;
    let count = body
        .count
        .ok_or_else(|| ApiError::Validation("The count field is required".to_owned()))?;
    if count < 2 {
        return Err(ApiError::Validation(format!(
            "The count value `{count}` must be equal or greater than 2"
        )));
    }
    if count > MAX_BATCH {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "You cannot create more than 5000 batches",
            &[],
        )));
    }
    let prefix = match body.prefix.as_deref().map(str::trim) {
        None | Some("") => random_letters(4),
        Some(p)
            if p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') =>
        {
            p.to_ascii_lowercase()
        }
        Some(_) => {
            return Err(ApiError::Rejected(state.i18n.tr(
                &lang,
                "Prefixes can contain only letters, numbers, underscores, and hyphens",
                &[],
            )));
        }
    };
    let quota = quota(body.quota)?.unwrap_or(DEFAULT_QUOTA);
    let quota_active =
        validate::optional_one_of("quota_active", body.quota_active, &[0, 1], 1)? as i32;

    let names = (0..count)
        .map(|i| format!("{prefix}{i}{}", random_letters(2)))
        .collect();
    let created = mailboxes::add_generated(&state, &domain, names, quota, quota_active).await?;
    if created.is_empty() {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "Failed to create any mailbox",
            &[],
        )));
    }
    if quota_active == 1 && quota > 0 {
        let usernames = created.iter().map(|m| m.username.clone()).collect();
        let state = state.clone();
        tokio::spawn(async move { mailboxes::prepare_folders(&state, usernames, quota).await });
    }
    audit
        .record_with(
            LogType::Mailboxes,
            "Batch email creation was successful",
            &serde_json::json!({"domain": domain, "count": count, "prefix": prefix, "quota": quota}),
        )
        .await;
    let msg = state.i18n.tr(
        &lang,
        "{} email accounts were successfully created",
        &[&created.len()],
    );
    Ok(ApiResponse::ok(msg, created))
}

#[derive(Debug, Deserialize)]
struct ExportBody {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    file_type: Option<String>,
}

/// A file with the mailboxes, for moving them to another server: the CSV
/// and JSON files hold the password hashes, so their users keep their
/// passwords. The reversible copy, which anyone can decode, is left out.
async fn export_file(
    State(state): State<AppState>,
    audit: Audit,
    ApiQuery(q): ApiQuery<ExportBody>,
    ApiBody(body): ApiBody<ExportBody>,
) -> Result<Response, ApiError> {
    let domain = domain_filter(&body.domain.or(q.domain))?;
    let file_type = body
        .file_type
        .or(q.file_type)
        .unwrap_or_else(|| "csv".to_owned());
    validate::str_one_of(
        "file_type",
        &Some(file_type.clone()),
        &["csv", "txt", "json"],
    )?;
    let mut rows = store::all(&state.store.pg, domain.as_deref()).await?;
    for m in &mut rows {
        m.password_encode.clear();
    }
    let (content, _kind, name) = export(&file_type, &rows)
        .ok_or_else(|| ApiError::Rejected("Unsupported export type".to_owned()))?;
    audit
        .record_with(
            LogType::Mailboxes,
            "Exporting the email box was successful.",
            &serde_json::json!({"domain": domain, "file_type": file_type, "count": rows.len()}),
        )
        .await;
    Ok((
        [
            (CONTENT_TYPE, "application/octet-stream".to_owned()),
            (CONTENT_DISPOSITION, format!("attachment; filename={name}")),
        ],
        content,
    )
        .into_response())
}

#[derive(Debug, Deserialize)]
struct ImportBody {
    #[serde(default)]
    file_data: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    file_type: Option<String>,
}

/// Credentials of an imported mailbox: the hash of an export (with the
/// reversible copy when an older install wrote it; without it the server cannot
/// send as this mailbox until it gets a new password), a plaintext
/// password, or a random one.
fn import_credentials(e: &ImportEntry) -> anyhow::Result<(String, String)> {
    match (e.password.is_empty(), e.password_encode.is_empty()) {
        (false, false) => Ok((e.password.clone(), e.password_encode.clone())),
        (true, false) => mailbox_credentials(&decode_mailbox_password(&e.password_encode)?),
        (false, true) if is_password_hash(&e.password) => Ok((e.password.clone(), String::new())),
        (false, true) => mailbox_credentials(&e.password),
        (true, true) => mailbox_credentials(&random_password()),
    }
}

/// Adds the mailbox of one entry. `false` when the entry is not valid, its
/// domain is not here, or the mailbox exists.
async fn import_one(
    state: &AppState,
    entry: &ImportEntry,
    uncounted: &mut Vec<String>,
) -> Result<bool, ApiError> {
    let valid = is_valid_email(&entry.username)
        && local_part_valid(&entry.local_part)
        && store::domain_exists(&state.store.pg, &entry.domain).await?;
    if !valid {
        return Ok(false);
    }
    let Ok((hash, encoded)) = import_credentials(entry) else {
        return Ok(false);
    };
    // Defaults only for what the file leaves out: a mailbox switched off,
    // or without a quota, stays so.
    let mailbox = NewMailbox {
        username: &entry.username,
        local_part: &entry.local_part,
        domain: &entry.domain,
        full_name: &entry.full_name,
        password_hash: &hash,
        password_encoded: &encoded,
        quota: entry.quota.filter(|q| *q >= 0).unwrap_or(DEFAULT_QUOTA),
        quota_active: entry.quota_active.unwrap_or(1).clamp(0, 1),
        is_admin: entry.is_admin.clamp(0, 1),
        active: entry.active.unwrap_or(1).clamp(0, 1),
        now: now(),
    };
    Ok(mailboxes::add(state, &mailbox, uncounted).await?)
}

async fn import(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<ImportBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let content = body.file_data.unwrap_or_default();
    if content.trim().is_empty() {
        return Err(ApiError::Validation(
            "The file_data field is required".to_owned(),
        ));
    }
    let file_type = body.file_type.unwrap_or_else(|| "csv".to_owned());
    let entries = parse_import(&file_type, &content)
        .map_err(|msg| ApiError::Rejected(state.i18n.tr(&lang, msg, &[])))?;
    if entries.is_empty() {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "Failed to parse valid email data",
            &[],
        )));
    }
    let total = entries.len();
    let mut failed = Vec::new();
    let mut uncounted = Vec::new();
    for entry in entries.into_iter().map(ImportEntry::normalise) {
        if !import_one(&state, &entry, &mut uncounted).await? {
            failed.push(entry.username);
        }
    }
    let imported = total - failed.len();
    mailboxes::recount(&state, uncounted);
    audit
        .record_with(
            LogType::Mailboxes,
            &format!(
                "Import of email account was successful. Total: {total}, Success: {imported}, Failed: {}",
                failed.len()
            ),
            &serde_json::json!({"total": total, "success": imported, "failed": failed.len(), "failed_list": failed}),
        )
        .await;
    if !failed.is_empty() {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "The import is complete, but {} email addresses failed to be imported",
            &[&failed.len()],
        )));
    }
    Ok(ApiResponse::ok(
        state.i18n.tr(
            &lang,
            "Import completed. A total of {} email addresses were imported.",
            &[&imported],
        ),
        (),
    ))
}
