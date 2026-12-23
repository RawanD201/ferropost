//! Cloudflare: `/api/settings/cloudflare*` connects an account (for
//! administrators), `/api/domains/cloudflare*` shows and carries out what a
//! domain's zone needs. The token is never sent back.

use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use ferropost_domain::audit::LogType;
use ferropost_domain::cloudflare::{Action, Step, token_ok};
use ferropost_store::options::{self, CLOUDFLARE_TOKEN};
use serde::{Deserialize, Serialize};

use crate::audit::Audit;
use crate::body::ApiBody;
use crate::cloudflare::{self as client, Cloudflare, Outcome, Zone};
use crate::de::{ApiQuery, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::routes::ssl::our_domain;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/settings/cloudflare", get(status))
        .route("/api/settings/cloudflare/connect", post(connect))
        .route("/api/settings/cloudflare/disconnect", post(disconnect))
        .route("/api/domains/cloudflare", get(show_plan))
        .route("/api/domains/cloudflare/apply", post(apply))
}

fn refused(err: anyhow::Error) -> ApiError {
    ApiError::Rejected(format!("{err:#}"))
}

#[derive(Serialize)]
struct Account {
    connected: bool,
    zones: Vec<Zone>,
    /// Why Cloudflare does not answer the stored token.
    error: String,
}

async fn status(
    State(state): State<AppState>,
    Lang(lang): Lang,
) -> Result<ApiResponse<Account>, ApiError> {
    let account = match Cloudflare::stored(&state).await? {
        None => Account {
            connected: false,
            zones: Vec::new(),
            error: String::new(),
        },
        Some(cloudflare) => {
            let (zones, error) = match cloudflare.zones().await {
                Ok(zones) => (zones, String::new()),
                Err(err) => (Vec::new(), format!("{err:#}")),
            };
            Account {
                connected: true,
                zones,
                error,
            }
        }
    };
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        account,
    ))
}

#[derive(Deserialize)]
struct TokenBody {
    #[serde(default)]
    token: String,
}

async fn connect(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<TokenBody>,
) -> Result<ApiResponse<Account>, ApiError> {
    let token = body.token.trim();
    if !token_ok(token) {
        return Err(ApiError::Validation(state.i18n.tr(
            &lang,
            "This is not a Cloudflare API token",
            &[],
        )));
    }
    let zones = Cloudflare::new(&state, token)?
        .zones()
        .await
        .map_err(refused)?;
    if zones.is_empty() {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "The token gives access to no domain. It needs the permissions Zone Read and DNS Edit",
            &[],
        )));
    }
    options::set_string(&state.store.pg, CLOUDFLARE_TOKEN, token).await?;
    audit
        .record(LogType::Settings, "Connect Cloudflare successfully")
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Cloudflare is connected", &[]),
        Account {
            connected: true,
            zones,
            error: String::new(),
        },
    ))
}

async fn disconnect(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
) -> Result<ApiResponse<()>, ApiError> {
    options::set_string(&state.store.pg, CLOUDFLARE_TOKEN, "").await?;
    audit
        .record(LogType::Settings, "Disconnect Cloudflare successfully")
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Cloudflare is disconnected", &[]),
        (),
    ))
}

#[derive(Deserialize)]
struct DomainQuery {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
}

/// What the zone needs, or that there is none to change.
#[derive(Serialize)]
struct Plan {
    /// Whether a token is stored.
    connected: bool,
    /// The domain's zone; `None` when the token does not cover it.
    zone: Option<Zone>,
    steps: Vec<Step>,
}

async fn show_plan(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<DomainQuery>,
) -> Result<ApiResponse<Plan>, ApiError> {
    let domain = our_domain(&state, &lang, q.domain.as_deref()).await?;
    let mut plan = Plan {
        connected: false,
        zone: None,
        steps: Vec::new(),
    };
    if let Some(cloudflare) = Cloudflare::stored(&state).await? {
        plan.connected = true;
        plan.zone = cloudflare.zone_of(&domain).await.map_err(refused)?;
        if let Some(zone) = &plan.zone {
            plan.steps = client::plan(&state, &cloudflare, zone, &domain)
                .await
                .map_err(refused)?;
        }
    }
    Ok(ApiResponse::ok(state.i18n.tr(&lang, "Success", &[]), plan))
}

async fn apply(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<DomainQuery>,
) -> Result<ApiResponse<Vec<Outcome>>, ApiError> {
    let domain = our_domain(&state, &lang, body.domain.as_deref()).await?;
    let elsewhere = || {
        ApiError::Rejected(state.i18n.tr(
            &lang,
            "The connected Cloudflare account does not hold the domain {}",
            &[&domain],
        ))
    };
    let cloudflare = Cloudflare::stored(&state).await?.ok_or_else(elsewhere)?;
    let zone = cloudflare
        .zone_of(&domain)
        .await
        .map_err(refused)?
        .ok_or_else(elsewhere)?;
    let outcomes = client::apply(&state, &cloudflare, &zone, &domain)
        .await
        .map_err(refused)?;
    crate::domains::forget(&state, &domain).await;
    let failed: Vec<&str> = outcomes.iter().filter_map(|o| o.error.as_deref()).collect();
    let done = outcomes
        .iter()
        .filter(|o| o.error.is_none() && o.step.action != Action::Manual)
        .count();
    if done > 0 || !failed.is_empty() {
        audit
            .record_with(
                LogType::Domain,
                &format!("Set {done} DNS records of domain :{domain} at Cloudflare"),
                &outcomes,
            )
            .await;
    }
    if done == 0
        && let Some(first) = failed.first()
    {
        return Err(ApiError::Rejected((*first).to_owned()));
    }
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        outcomes,
    ))
}
