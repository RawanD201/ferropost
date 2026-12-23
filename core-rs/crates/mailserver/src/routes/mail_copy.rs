//! `/api/mailbox/copy_mail*`: copies the mail of a mailbox on another server
//! into one here. The password for the other server is used once and neither
//! stored nor logged.

use std::net::IpAddr;

use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use ferropost_domain::audit::LogType;
use ferropost_domain::mail::is_safe_hostname;
use ferropost_domain::mail_copy::Security;
use ferropost_store::mail_copies::MailCopy;
use serde::Deserialize;

use crate::audit::Audit;
use crate::body::ApiBody;
use crate::de::{ApiQuery, opt_bool, opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::mail_copy::{self, Account, Target};
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/mailbox/copy_mail", post(start))
        .route("/api/mailbox/copy_mail_stop", post(stop))
        .route("/api/mailbox/copy_mail_status", get(status))
}

/// The address of a mailbox here and its maildir.
async fn target(
    state: &AppState,
    lang: &str,
    mailbox: &Option<String>,
) -> Result<Target, ApiError> {
    let address = validate::required("mailbox", mailbox)?.to_lowercase();
    let mailbox = ferropost_store::mailboxes::get(&state.store.pg, &address)
        .await?
        .ok_or_else(|| ApiError::Rejected(state.i18n.tr(lang, "Mailbox not found", &[])))?;
    Ok(Target {
        maildir: crate::maildir::dir(state, &mailbox.domain, &mailbox.local_part),
        mailbox: mailbox.username,
    })
}

#[derive(Deserialize)]
struct StartBody {
    /// The mailbox here.
    #[serde(default, deserialize_with = "opt_string")]
    mailbox: Option<String>,
    /// The other mail server: a host name or an IP address.
    #[serde(default, deserialize_with = "opt_string")]
    host: Option<String>,
    /// 993 for `tls`, 143 for `starttls` when left out.
    #[serde(default, deserialize_with = "opt_i64")]
    port: Option<i64>,
    /// `tls` or `starttls`.
    #[serde(default, deserialize_with = "opt_string")]
    security: Option<String>,
    /// The user name there; the mailbox's address when left out.
    #[serde(default, deserialize_with = "opt_string")]
    username: Option<String>,
    /// The password there.
    #[serde(default)]
    password: Option<String>,
    /// Goes on when the certificate there cannot be verified.
    #[serde(default, deserialize_with = "opt_bool")]
    any_certificate: Option<bool>,
}

fn account(body: &StartBody, mailbox: &str) -> Result<Account, ApiError> {
    let invalid = |msg: &str| ApiError::Validation(msg.to_owned());
    let host = validate::required("host", &body.host)?;
    if host.parse::<IpAddr>().is_err() && !is_safe_hostname(host) {
        return Err(invalid("The host is not a server name or IP address"));
    }
    let (security, usual_port) = match body.security.as_deref() {
        None | Some("tls") => (Security::Tls, 993),
        Some("starttls") => (Security::StartTls, 143),
        Some(_) => return Err(invalid("The security must be tls or starttls")),
    };
    let port = body
        .port
        .map_or(Ok(usual_port), u16::try_from)
        .ok()
        .filter(|port| *port > 0)
        .ok_or_else(|| invalid("The port must be between 1 and 65535"))?;
    let login = body.username.as_deref().unwrap_or(mailbox).trim();
    let password = body.password.as_deref().unwrap_or_default();
    if password.is_empty() {
        return Err(invalid("The password field is required"));
    }
    // The messages do not repeat the values.
    let fits = |text: &str| text.len() <= 500 && !text.chars().any(char::is_control);
    if !fits(login) || !fits(password) {
        return Err(invalid("The username or password is not valid"));
    }
    Ok(Account {
        host: host.to_owned(),
        port,
        security,
        any_certificate: body.any_certificate.unwrap_or(false),
        login: login.to_owned(),
        password: password.to_owned(),
    })
}

async fn start(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<StartBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let target = target(&state, &lang, &body.mailbox).await?;
    let account = account(&body, &target.mailbox)?;
    let entry = format!(
        "Copying the mail of {} on {} into {}",
        account.login, account.host, target.mailbox
    );
    let mailbox = ferropost_store::mailboxes::get(&state.store.pg, &target.mailbox).await?;
    if let Some(m) = mailbox {
        crate::maildir::ensure(&target.maildir, m.quota, m.quota_active == 1)
            .map_err(anyhow::Error::from)?;
    }
    if !mail_copy::start(&state, target, account).await? {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "Mail is already being copied into this mailbox",
            &[],
        )));
    }
    audit.record(LogType::Mailboxes, &entry).await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Copying started", &[]),
        (),
    ))
}

#[derive(Deserialize)]
struct MailboxBody {
    #[serde(default, deserialize_with = "opt_string")]
    mailbox: Option<String>,
}

async fn stop(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<MailboxBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let target = target(&state, &lang, &body.mailbox).await?;
    if mail_copy::stop(&state, &target.mailbox).await? {
        let entry = format!("Stopped copying mail into {}", target.mailbox);
        audit.record(LogType::Mailboxes, &entry).await;
    }
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Copying stopped", &[]),
        (),
    ))
}

/// The mailbox's last copy; `null` when there was none.
async fn status(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(query): ApiQuery<MailboxBody>,
) -> Result<ApiResponse<Option<MailCopy>>, ApiError> {
    let target = target(&state, &lang, &query.mailbox).await?;
    let copy = ferropost_store::mail_copies::get(&state.store.pg, &target.mailbox).await?;
    Ok(ApiResponse::ok(state.i18n.tr(&lang, "Success", &[]), copy))
}
