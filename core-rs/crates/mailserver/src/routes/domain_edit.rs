//! `/api/domains/create` and `update`.
//!
//! - An update changes only what it is given: the console sends neither
//!   `active` nor `hasbrandinfo`, so both keep their value.
//! - A dedicated address is checked before anything is written, so a failed
//!   check does not leave a half-made domain behind.

use std::net::Ipv4Addr;

use axum::Router;
use axum::extract::State;
use axum::routing::post;
use ferropost_domain::audit::LogType;
use ferropost_domain::contacts::is_valid_email;
use ferropost_domain::domains as rules;
use ferropost_domain::mail::mx_hostname_fallback;
use ferropost_store::domains::{self as store, DomainChanges, NewDomain};
use ferropost_store::multi_ip::{self as multi_ip_store, DedicatedIpRow};
use serde::{Deserialize, Serialize};

use super::domains::{domain_name, known};
use crate::audit::Audit;
use crate::auth::CurrentUser;
use crate::body::ApiBody;
use crate::de::{opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/domains/create", post(create))
        .route("/api/domains/update", post(update))
}

#[derive(Debug, Default, Deserialize)]
struct DomainBody {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    hostname: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    mailboxes: Option<i64>,
    #[serde(default, rename = "mailboxQuota", deserialize_with = "opt_i64")]
    mailbox_quota: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    quota: Option<i64>,
    #[serde(default, rename = "rateLimit", deserialize_with = "opt_i64")]
    rate_limit: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    active: Option<i64>,
    /// The catch-all address; empty turns it off.
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    urls: Option<Vec<String>>,
    #[serde(default, deserialize_with = "opt_i64")]
    hasbrandinfo: Option<i64>,
    /// 0 when another server receives the domain's mail; this one only sends.
    #[serde(default, deserialize_with = "opt_i64")]
    receives_mail: Option<i64>,
    /// The dedicated sending address; empty removes it.
    #[serde(default)]
    outbound_ip: Option<String>,
}

impl DomainBody {
    /// The dedicated sending address: `Some(None)` for none.
    fn dedicated(&self) -> Result<Option<Option<Ipv4Addr>>, ApiError> {
        self.outbound_ip.as_deref().map(dedicated_ip).transpose()
    }

    /// The catch-all address: `Some(None)` turns it off.
    fn catchall(&self) -> Result<Option<Option<String>>, ApiError> {
        self.email.as_deref().map(catchall).transpose()
    }

    fn host(&self) -> Result<Option<String>, ApiError> {
        self.hostname
            .as_deref()
            .map(|raw| domain_name("hostname", Some(raw)))
            .transpose()
    }
}

/// 0 or 1; `None` when absent.
fn flag(field: &str, value: Option<i64>) -> Result<Option<i32>, ApiError> {
    value
        .map(|v| validate::one_of(field, Some(v), &[0, 1]).map(|v| v as i32))
        .transpose()
}

/// A changed number: zero or absent keeps the value.
fn positive(field: &str, value: Option<i64>) -> Result<Option<i64>, ApiError> {
    match value {
        Some(v) if v < 0 => Err(ApiError::Validation(format!(
            "The {field} value `{v}` must be equal or greater than 1"
        ))),
        Some(0) | None => Ok(None),
        Some(v) => Ok(Some(v)),
    }
}

/// A number of at least 1 for a new domain, `None` when absent.
fn at_least_one(field: &str, value: Option<i64>) -> Result<Option<i64>, ApiError> {
    match value {
        Some(v) if v < 1 => Err(ApiError::Validation(format!(
            "The {field} value `{v}` must be equal or greater than 1"
        ))),
        other => Ok(other),
    }
}

/// The catch-all address: `None` turns it off.
fn catchall(raw: &str) -> Result<Option<String>, ApiError> {
    let address = raw.trim().to_ascii_lowercase();
    if address.is_empty() {
        return Ok(None);
    }
    if !is_valid_email(&address) {
        return Err(ApiError::Validation(format!(
            "The email value `{address}` is not a valid email address"
        )));
    }
    Ok(Some(address))
}

/// The dedicated sending address: `None` for none.
fn dedicated_ip(raw: &str) -> Result<Option<Ipv4Addr>, ApiError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    raw.parse().map(Some).map_err(|_| {
        ApiError::Validation(format!(
            "The outbound_ip value `{raw}` is not a valid IPv4 address"
        ))
    })
}

fn urls(raw: &[String]) -> Result<Vec<String>, ApiError> {
    rules::clean_urls(raw).map_err(ApiError::Validation)
}

/// Requests the mail host's certificate in the background.
fn obtain_certificate(state: &AppState, domain: &str, account_id: i64) {
    let (state, domain) = (state.clone(), domain.to_owned());
    tokio::spawn(async move {
        let email = ferropost_store::rbac::email_of(&state.store.pg, account_id)
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
        if let Err(err) = crate::mail_tls::obtain_if_due(&state, &domain, account_id, &email).await
        {
            tracing::info!(%domain, error = %format!("{err:#}"), "certificate not obtained yet");
        }
    });
}

fn not_dedicated(state: &AppState, lang: &str, err: anyhow::Error) -> ApiError {
    ApiError::Rejected(state.i18n.tr(
        lang,
        "Failed to add dedicated IP: {}",
        &[&format!("{err:#}")],
    ))
}

/// Gives a domain its dedicated address, in place of the one it has.
async fn set_dedicated(
    state: &AppState,
    lang: &str,
    audit: &Audit,
    domain: &str,
    existing: Option<&DedicatedIpRow>,
    ip: Ipv4Addr,
) -> Result<(), ApiError> {
    if existing.is_some() {
        multi_ip_store::delete_for_domain(&state.store.pg, domain).await?;
    }
    crate::multi_ip::add_config(state, domain, ip)
        .await
        .map_err(|err| not_dedicated(state, lang, err))?;
    let verb = if existing.is_some() {
        "Updated"
    } else {
        "Added"
    };
    audit
        .record(
            LogType::Domain,
            &format!("{verb} dedicated sending IP for domain: {domain} -> {ip}"),
        )
        .await;
    crate::domains::forget(state, domain).await;
    Ok(())
}

/// What the audit log keeps of a new domain.
#[derive(Serialize)]
struct Created<'a> {
    #[serde(flatten)]
    domain: &'a NewDomain<'a>,
    email: Option<&'a str>,
}

async fn create(
    State(state): State<AppState>,
    Lang(lang): Lang,
    user: CurrentUser,
    audit: Audit,
    ApiBody(body): ApiBody<DomainBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = domain_name("domain", body.domain.as_deref())?;
    let host = body
        .host()?
        .unwrap_or_else(|| mx_hostname_fallback(&domain));
    let catchall = body.catchall()?.flatten();
    let dedicated = body.dedicated()?.flatten();
    let quota = body.quota.unwrap_or(rules::DEFAULT_QUOTA);
    if quota < 0 {
        return Err(ApiError::Validation(format!(
            "The quota value `{quota}` must be equal or greater than 0"
        )));
    }
    let new = NewDomain {
        domain: &domain,
        a_record: &host,
        mailboxes: at_least_one("mailboxes", body.mailboxes)?.unwrap_or(rules::DEFAULT_MAILBOXES),
        mailbox_quota: at_least_one("mailboxQuota", body.mailbox_quota)?
            .unwrap_or(rules::DEFAULT_MAILBOX_QUOTA),
        quota,
        rate_limit: at_least_one("rateLimit", body.rate_limit)?
            .unwrap_or(rules::DEFAULT_RATE_LIMIT),
        urls: &urls(body.urls.as_deref().unwrap_or_default())?,
        hasbrandinfo: flag("hasbrandinfo", body.hasbrandinfo)?.unwrap_or(0),
        receives_mail: flag("receives_mail", body.receives_mail)?.unwrap_or(1),
        now: crate::routes::now(),
    };

    let pg = &state.store.pg;
    let exists =
        || ApiError::Conflict(state.i18n.tr(&lang, "domain {} already exists", &[&domain]));
    if store::exists(pg, &domain).await? {
        return Err(exists());
    }
    if let Some(ip) = dedicated {
        crate::multi_ip::check_address(&domain, &host, ip)
            .await
            .map_err(|err| not_dedicated(&state, &lang, err))?;
    }
    if !store::insert(pg, &new).await? {
        return Err(exists());
    }
    crate::domains::set_up(&state, &domain, &host).await;
    if let Some(goto) = &catchall {
        store::set_catchall(pg, &domain, Some(goto), new.now).await?;
    }
    obtain_certificate(&state, &domain, user.account_id);
    crate::domains::forget(&state, &domain).await;
    audit
        .record_with(
            LogType::Domain,
            &format!("Add domain :{domain} successfully"),
            &Created {
                domain: &new,
                email: catchall.as_deref(),
            },
        )
        .await;
    if let Some(ip) = dedicated {
        set_dedicated(&state, &lang, &audit, &domain, None, ip).await?;
    }
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Domain added successfully", &[]),
        (),
    ))
}

#[derive(Serialize)]
struct Updated<'a> {
    domain: &'a str,
    #[serde(flatten)]
    changes: &'a DomainChanges,
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<&'a str>,
}

async fn update(
    State(state): State<AppState>,
    Lang(lang): Lang,
    user: CurrentUser,
    audit: Audit,
    ApiBody(body): ApiBody<DomainBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let name = domain_name("domain", body.domain.as_deref())?;
    let host = body.host()?;
    let catchall = body.catchall()?;
    let dedicated = body.dedicated()?;
    let mut changes = DomainChanges {
        a_record: None,
        mailboxes: positive("mailboxes", body.mailboxes)?,
        mailbox_quota: positive("mailboxQuota", body.mailbox_quota)?,
        quota: positive("quota", body.quota)?,
        rate_limit: positive("rateLimit", body.rate_limit)?,
        active: flag("active", body.active)?,
        urls: body.urls.as_deref().map(urls).transpose()?,
        hasbrandinfo: flag("hasbrandinfo", body.hasbrandinfo)?,
        receives_mail: flag("receives_mail", body.receives_mail)?,
    };

    let pg = &state.store.pg;
    let current = known(&state, &lang, &name).await?;
    let domain = current.domain.clone();
    changes.a_record = host.filter(|h| *h != current.a_record);
    let existing = multi_ip_store::for_domain(pg, &domain).await?;
    // Absent: kept, as the console's form never fills the field in.
    let new_ip = dedicated.flatten().filter(|ip| {
        existing
            .as_ref()
            .is_none_or(|row| row.outbound_ip != ip.to_string())
    });
    if let Some(ip) = new_ip {
        let a_record = changes.a_record.as_deref().unwrap_or(&current.a_record);
        let mail_host = crate::domains::mail_host(&domain, a_record);
        crate::multi_ip::check_address(&domain, &mail_host, ip)
            .await
            .map_err(|err| not_dedicated(&state, &lang, err))?;
    }

    store::update(pg, &domain, &changes).await?;
    if let Some(goto) = &catchall {
        store::set_catchall(pg, &domain, goto.as_deref(), crate::routes::now()).await?;
    }
    if changes.a_record.is_some() {
        obtain_certificate(&state, &domain, user.account_id);
    }
    crate::domains::forget(&state, &domain).await;
    audit
        .record_with(
            LogType::Domain,
            &format!("Update domain :{domain} successfully"),
            &Updated {
                domain: &domain,
                changes: &changes,
                email: catchall.as_ref().map(|c| c.as_deref().unwrap_or_default()),
            },
        )
        .await;

    if let Some(ip) = new_ip {
        set_dedicated(&state, &lang, &audit, &domain, existing.as_ref(), ip).await?;
    } else if dedicated == Some(None) && existing.is_some() {
        multi_ip_store::delete_for_domain(pg, &domain).await?;
        audit
            .record(
                LogType::Domain,
                &format!("Deleted multi-IP domain configuration: {domain}"),
            )
            .await;
        crate::domains::forget(&state, &domain).await;
    }
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Domain updated successfully", &[]),
        (),
    ))
}
