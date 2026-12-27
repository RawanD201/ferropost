//! `/api/domains/*`: the server's sending domains. Adding and changing one
//! is in `domain_edit`, their records and job in `crate::domains`, their
//! keys in `crate::dkim`.
//!
//! - The list never sends a domain's TLS private key, and `all` marks the
//!   default domain, which the campaign form preselects.
//! - Deleting a domain also removes its BCC rules, dedicated address and
//!   default-domain setting, and stops rspamd signing for it; unknown
//!   domains are refused instead of "updated" or "deleted".

use std::collections::HashMap;

use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use ferropost_domain::audit::LogType;
use ferropost_domain::blocklist::{CheckResult, Listing};
use ferropost_domain::domains::{self as rules, DnsRecords};
use ferropost_domain::paging::{Page, PageRequest};
use ferropost_store::domains::{self as store, DomainRow};
use ferropost_store::multi_ip::{self as multi_ip_store, DedicatedIpRow};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::audit::Audit;
use crate::body::ApiBody;
use crate::de::{ApiQuery, opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::mail_tls::CertSummary;
use crate::state::AppState;

const DEFAULT_OPTION: &str = ferropost_store::options::DEFAULT_SENDER_DOMAIN;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/domains/delete", post(delete))
        .route("/api/domains/list", get(list))
        .route("/api/domains/all", get(all))
        .route("/api/domains/fresh_dns_records", post(fresh_dns_records))
        .route("/api/domains/set_default_domain", post(set_default_domain))
}

/// Which domain a request is about.
#[derive(Debug, Default, Deserialize)]
struct NameBody {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
}

/// A domain name from a request, lower-cased.
pub(super) fn domain_name(field: &str, raw: Option<&str>) -> Result<String, ApiError> {
    let name = raw
        .unwrap_or_default()
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if name.is_empty() {
        return Err(ApiError::Validation(format!(
            "The {field} field is required"
        )));
    }
    if !rules::is_domain_name(&name) {
        return Err(ApiError::Validation(format!(
            "The {field} value `{name}` is not a valid domain format"
        )));
    }
    Ok(name)
}

pub(super) async fn known(
    state: &AppState,
    lang: &str,
    domain: &str,
) -> Result<DomainRow, ApiError> {
    store::get(&state.store.pg, domain).await?.ok_or_else(|| {
        ApiError::NotFound(state.i18n.tr(lang, "domain {} does not exist", &[&domain]))
    })
}

async fn delete(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<NameBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let name = domain_name("domain", body.domain.as_deref())?;
    let domain = known(&state, &lang, &name).await?.domain;
    let Some(removed) = store::delete(&state.store.pg, &domain).await? else {
        return Err(ApiError::NotFound(state.i18n.tr(
            &lang,
            "domain {} does not exist",
            &[&domain],
        )));
    };
    crate::maildir::end_sessions(&state, vec![format!("*@{domain}")]);
    crate::dkim::sync_signing_soon(&state);
    if removed.relay_bindings > 0 {
        let st = state.clone();
        tokio::spawn(async move {
            if let Err(err) = crate::relay::sync(&st).await {
                tracing::warn!(error = %format!("{err:#}"), "relays not updated");
            }
        });
    }
    if removed.bcc_rules > 0 {
        let st = state.clone();
        tokio::spawn(async move {
            if let Err(err) = crate::postfix::sync_bcc(&st).await {
                tracing::warn!(error = %format!("{err:#}"), "BCC maps not updated");
            }
        });
    }
    crate::domains::forget(&state, &domain).await;
    audit
        .record_with(
            LogType::Domain,
            &format!("Delete domain :{domain} successfully"),
            &removed,
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Domain deleted successfully", &[]),
        (),
    ))
}

/// A mail host's last blocklist check, as the console reads it.
#[derive(Debug, Default, Serialize)]
struct BlockCheck {
    time: i64,
    results: String,
    ip: String,
    tested: i64,
    passed: i64,
    invalid: i64,
    blacklisted: i64,
    black_list: Vec<Listing>,
}

impl From<CheckResult> for BlockCheck {
    fn from(r: CheckResult) -> Self {
        Self {
            time: r.time,
            results: r.domain,
            ip: r.ip,
            tested: r.tested,
            passed: r.passed,
            invalid: r.invalid,
            blacklisted: r.blacklisted,
            black_list: r.black_list,
        }
    }
}

/// A domain as the console lists it.
#[derive(Serialize)]
struct DomainView {
    #[serde(flatten)]
    row: DomainRow,
    dns_records: DnsRecords,
    cert_info: CertSummary,
    email: String,
    default: i32,
    multi_ip_domains: Option<DedicatedIpRow>,
    black_check_result: BlockCheck,
    black_check_log: String,
}

async fn default_domain(state: &AppState) -> Result<String, ApiError> {
    Ok(
        ferropost_store::options::get_string(&state.store.pg, DEFAULT_OPTION)
            .await?
            .unwrap_or_default(),
    )
}

async fn describe(
    state: &AppState,
    row: DomainRow,
    default: &str,
    catchalls: &HashMap<String, String>,
    dedicated: &HashMap<String, DedicatedIpRow>,
) -> DomainView {
    let host = crate::domains::mail_host(&row.domain, &row.a_record);
    let (dns_records, cert, check) = tokio::join!(
        crate::domains::records(state, &row.domain),
        crate::mail_tls::current(state, &host),
        crate::blocklist::result_for(state, &host),
    );
    DomainView {
        dns_records,
        cert_info: cert.ok().flatten().unwrap_or_default(),
        email: catchalls.get(&row.domain).cloned().unwrap_or_default(),
        default: i32::from(row.domain.eq_ignore_ascii_case(default)),
        multi_ip_domains: dedicated.get(&row.domain.to_ascii_lowercase()).cloned(),
        black_check_result: check.map(BlockCheck::from).unwrap_or_default(),
        black_check_log: crate::blocklist::log_path(state, &host),
        row,
    }
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    #[serde(default, deserialize_with = "opt_string")]
    keyword: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    page: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    page_size: Option<i64>,
}

async fn list(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> Result<ApiResponse<Page<DomainView>>, ApiError> {
    let page_size = match q.page_size {
        None => 20,
        Some(n) if n <= 0 => 10,
        Some(n) => n,
    };
    let paging = PageRequest::new(q.page.unwrap_or(1), page_size);
    let keyword = q
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty());
    let pg = &state.store.pg;
    let (total, rows) = store::list(pg, keyword, paging.offset, paging.limit).await?;
    let default = default_domain(&state).await?;
    let names: Vec<String> = rows.iter().map(|r| r.domain.clone()).collect();
    let catchalls = store::catchalls(pg, &names).await?;
    let mut dedicated: HashMap<String, DedicatedIpRow> = HashMap::new();
    for row in multi_ip_store::active(pg).await? {
        dedicated
            .entry(row.domain.to_ascii_lowercase())
            .or_insert(row);
    }
    let list = futures_util::stream::iter(rows)
        .map(|row| describe(&state, row, &default, &catchalls, &dedicated))
        .buffered(crate::domains::CHECKS_AT_ONCE)
        .collect()
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        Page { total, list },
    ))
}

#[derive(Serialize)]
struct Listed {
    #[serde(flatten)]
    row: DomainRow,
    default: i32,
}

async fn all(
    State(state): State<AppState>,
    Lang(lang): Lang,
) -> Result<ApiResponse<Vec<Listed>>, ApiError> {
    let default = default_domain(&state).await?;
    let rows = store::all(&state.store.pg).await?;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        rows.into_iter()
            .map(|row| Listed {
                default: i32::from(row.domain.eq_ignore_ascii_case(&default)),
                row,
            })
            .collect(),
    ))
}

async fn fresh_dns_records(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<NameBody>,
) -> Result<ApiResponse<DnsRecords>, ApiError> {
    let name = domain_name("domain", body.domain.as_deref())?;
    let domain = known(&state, &lang, &name).await?.domain;
    let records = crate::domains::refresh(&state, &domain).await;
    audit
        .record_with(
            LogType::Domain,
            &format!("Fresh DNS records for domain :{domain} successfully"),
            &records,
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        records,
    ))
}

async fn set_default_domain(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<NameBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let name = domain_name("domain", body.domain.as_deref())?;
    let row = store::get(&state.store.pg, &name)
        .await?
        .filter(|row| row.active == 1)
        .ok_or_else(|| {
            ApiError::NotFound(state.i18n.tr(
                &lang,
                "Domain does not exist or is not activated",
                &[],
            ))
        })?;
    ferropost_store::options::set_string(&state.store.pg, DEFAULT_OPTION, &row.domain).await?;
    audit
        .record_with(
            LogType::Domain,
            &format!("Set default sender domain :{} successfully", row.domain),
            &json!({"domain": row.domain}),
        )
        .await;
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Default sender domain set successfully", &[]),
        (),
    ))
}
