//! `/api/relay/*`: send a sender domain's mail through another provider's
//! SMTP server.
//!
//! - The list never sends relay passwords. An edit without a password keeps
//!   the stored one as long as the server, port and user stay the same, and a
//!   connection test without one uses the stored password of the relay with
//!   that same server, port and user.
//! - Edits change only what they send: toggling a relay on or off keeps its
//!   login. The fields are checked in `relay_fields`; sender domains must be
//!   your domains.
//! - The list shows each relay's real connection status and checks SPF
//!   against the relay's configured SPF IP or include when one is set. The
//!   record it suggests (`relay_spf`) is the published one with the relay
//!   added.

use axum::Router;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use ferropost_domain::audit::LogType;
use ferropost_domain::spf::TempFail;
use ferropost_store::relay::{self as store, NewRelay, RelayChanges, RelayRow};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::now;
use super::relay_fields::{RelayBody, host, login_incomplete, opt_text, sender_domains};
use super::relay_spf::{self as spf, DnsRecord};
use crate::audit::Audit;
use crate::body::ApiBody;
use crate::de::{ApiQuery, opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/relay/list", get(list))
        .route("/api/relay/add", post(create))
        .route("/api/relay/edit", post(edit))
        .route("/api/relay/delete", post(delete))
        .route("/api/relay/get_unbound_domains", get(unbound_domains))
        .route("/api/relay/test_connection", post(test_connection))
}

/// The SPF suggestion is sent next to `data`, not inside it.
#[derive(Serialize)]
struct WithSpf {
    success: bool,
    code: i32,
    msg: String,
    data: Option<()>,
    spf_record: DnsRecord,
}

impl IntoResponse for WithSpf {
    fn into_response(self) -> Response {
        axum::Json(self).into_response()
    }
}

fn domains_taken(state: &AppState, lang: &str, taken: &[String]) -> ApiError {
    ApiError::Conflict(format!(
        "{}: {}",
        state.i18n.tr(
            lang,
            "One or more sender domains are already used by another relay configuration",
            &[]
        ),
        taken.join(", ")
    ))
}

/// Writes the relays to Postfix; a failure is logged (the database
/// change stands and the relay job retries).
async fn sync_logged(state: &AppState) -> Result<(), anyhow::Error> {
    let result = crate::relay::sync(state).await;
    if let Err(err) = &result {
        tracing::error!(error = %format!("{err:#}"), "relay sync to Postfix failed");
    }
    result
}

/// Hands a saved relay to Postfix and answers with the SPF record `domain`
/// needs, saying so when Postfix does not have the change yet.
async fn saved(
    state: &AppState,
    lang: &str,
    relay: &RelayRow,
    domain: Option<&str>,
    done: &str,
) -> WithSpf {
    let synced = sync_logged(state).await;
    crate::relay::check_soon(state, relay.id);
    let mut msg = state.i18n.tr(lang, done, &[]);
    if let Err(err) = synced {
        let pending = state.i18n.tr(
            lang,
            "Postfix could not be updated yet, this is retried every five minutes: {}",
            &[&format!("{err:#}")],
        );
        msg = format!("{msg}. {pending}");
    }
    let spf_record = match domain {
        Some(domain) => {
            let target = spf::target(state, relay).await;
            let published = spf::published(state, domain).await;
            spf::suggestion(state, domain, published, &target).await.0
        }
        None => DnsRecord::default(),
    };
    WithSpf {
        success: true,
        code: 0,
        msg,
        data: None,
        spf_record,
    }
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    #[serde(default, deserialize_with = "opt_string")]
    keyword: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    rtype: Option<String>,
}

async fn list(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> Result<ApiResponse<Value>, ApiError> {
    let pg = &state.store.pg;
    let rows = store::list(pg, q.keyword.as_deref(), q.rtype.as_deref()).await?;
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let bindings = store::domains_of(pg, &ids).await?;
    let bound: Vec<String> = bindings.iter().map(|(_, d)| d.clone()).collect();
    let published = spf::published_all(&state, bound).await;
    let mut list = Vec::with_capacity(rows.len());
    for row in &rows {
        let domains: Vec<String> = bindings
            .iter()
            .filter(|(id, _)| *id == row.id)
            .map(|(_, d)| d.clone())
            .collect();
        let target = spf::target(&state, row).await;
        let mut spf_records = Vec::new();
        let mut check_spf = 0;
        for domain in &domains {
            let found = published.get(domain).cloned().unwrap_or(Err(TempFail));
            let (record, missing) = spf::suggestion(&state, domain, found, &target).await;
            let check = i32::from(missing);
            check_spf |= check;
            spf_records.push(json!({"dns_record": record, "check": check}));
        }
        let mut status = crate::relay::status_of(&state, row).await;
        status.msg = state.i18n.tr(&lang, &status.msg, &[]);
        list.push(json!({
            "id": row.id, "remark": row.remark, "rtype": row.rtype,
            "relay_host": row.relay_host, "relay_port": row.relay_port,
            "auth_user": row.auth_user, "auth_password": "",
            "ip": row.ip, "host": row.host, "active": row.active,
            "create_time": row.create_time, "update_time": row.update_time,
            "auth_method": row.auth_method, "tls_protocol": "",
            "skip_tls_verify": row.skip_tls_verify, "helo_name": row.helo_name,
            "smtp_name": row.smtp_name, "header_json": "", "max_concurrency": 0,
            "max_retries": 0, "max_idle_time": "", "max_wait_time": "",
            "sender_domains": domains, "spf_records": spf_records,
            "smtp_status": status, "check_spf": check_spf,
        }));
    }
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        json!({"total": list.len(), "list": list}),
    ))
}

/// A relay with the fields of the request, and defaults for the others.
fn new_relay(given: RelayChanges, defaults: RelayRow) -> NewRelay {
    NewRelay {
        remark: given.remark.unwrap_or_default(),
        rtype: given.rtype.unwrap_or_default(),
        relay_host: given.relay_host.unwrap_or_default(),
        relay_port: given.relay_port.unwrap_or_default(),
        auth_user: given.auth_user.unwrap_or_default(),
        auth_password: given.auth_password.unwrap_or_default(),
        ip: given.ip.unwrap_or_default(),
        host: given.host.unwrap_or_default(),
        active: given.active.unwrap_or(1),
        auth_method: given.auth_method.unwrap_or(defaults.auth_method),
        skip_tls_verify: given.skip_tls_verify.unwrap_or(0),
        helo_name: given.helo_name.unwrap_or_default(),
        smtp_name: given.smtp_name.unwrap_or_default(),
    }
}

async fn create(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<RelayBody>,
) -> Result<WithSpf, ApiError> {
    let missing = |field: &str| ApiError::Validation(format!("{field} is required"));
    if body.relay_host.is_none() {
        return Err(missing("relay_host"));
    }
    if body.relay_port.is_none() {
        return Err(missing("relay_port"));
    }
    if body.half_a_login() {
        return Err(login_incomplete(&state, &lang));
    }
    let given = body.sender_domains.as_deref().unwrap_or_default();
    let domains = sender_domains(&state, &lang, given).await?;
    if domains.is_empty() {
        return Err(missing("sender_domains"));
    }
    let empty = RelayRow {
        auth_method: "NONE".to_owned(),
        ..RelayRow::default()
    };
    let relay = new_relay(body.checked(&state, &lang, &empty).await?, empty);
    let pg = &state.store.pg;
    let id = store::create(pg, &relay, &domains, now())
        .await?
        .map_err(|taken| domains_taken(&state, &lang, &taken))?;
    audit
        .record(
            LogType::Smtp,
            &format!(
                "Created relay configuration: {} for domains: {}",
                relay.smtp_name,
                domains.join(", ")
            ),
        )
        .await;
    let relay = store::get(pg, id)
        .await?
        .ok_or_else(|| not_found(&state, &lang))?;
    let done = "Relay configuration created successfully";
    Ok(saved(&state, &lang, &relay, Some(&domains[0]), done).await)
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct EditBody {
    #[serde(deserialize_with = "opt_i64")]
    id: Option<i64>,
    #[serde(flatten)]
    relay: RelayBody,
}

fn not_found(state: &AppState, lang: &str) -> ApiError {
    ApiError::NotFound(
        state
            .i18n
            .tr(lang, "Relay configuration does not exist", &[]),
    )
}

async fn edit(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<EditBody>,
) -> Result<WithSpf, ApiError> {
    let id = body
        .id
        .filter(|id| *id > 0)
        .ok_or_else(|| ApiError::Validation("id is required".to_owned()))?;
    let pg = &state.store.pg;
    let current = store::get(pg, id)
        .await?
        .ok_or_else(|| not_found(&state, &lang))?;
    let changes = body.relay.checked(&state, &lang, &current).await?;
    let domains = match body.relay.sender_domains.as_deref() {
        Some(list) if !list.is_empty() => Some(sender_domains(&state, &lang, list).await?),
        _ => None,
    };
    store::update(pg, id, &changes, domains.as_deref(), now())
        .await?
        .map_err(|taken| domains_taken(&state, &lang, &taken))?;
    let relay = store::get(pg, id).await?.unwrap_or(current);
    audit
        .record(
            LogType::Smtp,
            &format!("Updated relay configuration : {}", relay.relay_host),
        )
        .await;
    let first = store::domains_of(pg, &[id]).await?.into_iter().next();
    let domain = first.as_ref().map(|(_, domain)| domain.as_str());
    let done = "Relay configuration updated successfully";
    Ok(saved(&state, &lang, &relay, domain, done).await)
}

#[derive(Debug, Default, Deserialize)]
struct IdBody {
    #[serde(default, deserialize_with = "opt_i64")]
    id: Option<i64>,
}

async fn delete(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<IdBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let id = body
        .id
        .filter(|id| *id > 0)
        .ok_or_else(|| ApiError::Validation("id is required".to_owned()))?;
    let (name, domains) = store::delete(&state.store.pg, id)
        .await?
        .ok_or_else(|| not_found(&state, &lang))?;
    state.caches.relay_status.invalidate(&id).await;
    if let Err(err) = sync_logged(&state).await {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "Deleted successfully but failed to sync configuration: {}",
            &[&format!("{err:#}")],
        )));
    }
    audit
        .record(
            LogType::Smtp,
            &format!(
                "Relay configuration deleted successfully: {name} for domains: {}",
                domains.join(", ")
            ),
        )
        .await;
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Relay configuration deleted successfully", &[]),
        (),
    ))
}

async fn unbound_domains(
    State(state): State<AppState>,
    Lang(lang): Lang,
) -> Result<ApiResponse<Vec<Value>>, ApiError> {
    let list = store::domain_bindings(&state.store.pg)
        .await?
        .into_iter()
        .map(|(domain, bound)| json!({"domain": domain, "is_bound": bound}))
        .collect();
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Get the domain list successfully", &[]),
        list,
    ))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct TestBody {
    #[serde(deserialize_with = "opt_text")]
    relay_host: Option<String>,
    #[serde(deserialize_with = "opt_text")]
    relay_port: Option<String>,
    auth_user: String,
    auth_password: String,
    /// 1 accepts a certificate that cannot be verified.
    #[serde(deserialize_with = "opt_i64")]
    skip_tls_verify: Option<i64>,
}

async fn test_connection(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<TestBody>,
) -> Result<ApiResponse<Value>, ApiError> {
    let relay_host = body
        .relay_host
        .as_deref()
        .map(|h| host("relay_host", h))
        .transpose()?
        .unwrap_or_default();
    let relay_port = body.relay_port.unwrap_or_default();
    let user = body.auth_user.trim();
    // The edit form has no password to send: use the one stored for this
    // exact server and login, so it never goes to another server.
    let mut password = body.auth_password.clone();
    if password.is_empty()
        && !user.is_empty()
        && let Some(row) =
            store::find_login(&state.store.pg, &relay_host, relay_port.trim(), user).await?
    {
        password = crate::relay::decrypt(&state, &row.auth_password).await?;
    }
    let any_certificate = body.skip_tls_verify == Some(1);
    let probe = crate::relay::test(
        &state,
        &relay_host,
        &relay_port,
        user,
        &password,
        any_certificate,
    )
    .await
    .map_err(|msg| ApiError::Rejected(state.i18n.tr(&lang, &msg, &[])))?;
    audit
        .record(
            LogType::Smtp,
            &format!("The SMTP connection test was successful :{relay_host}:{relay_port}"),
        )
        .await;
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "The SMTP connection test was successful", &[]),
        json!({
            "server_info": probe.server_info,
            "tls_status": probe.tls_status,
            "auth_status": probe.auth_status,
            "connection_time": probe.connection_time_ms,
            "supported_auth": probe.supported_auth,
            "recommend_config": probe.connection_time_ms < 1000,
        }),
    ))
}
