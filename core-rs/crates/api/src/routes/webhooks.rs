//! `/api/webhooks/*`: the addresses of other systems that are told about
//! events (`docs/WEBHOOKS.md`).

use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use ferropost_domain::audit::LogType;
use ferropost_domain::webhooks::{EVENTS, clean_events};
use ferropost_store::webhooks::{self as store, Listed, Settings};
use serde::{Deserialize, Serialize};

use super::now;
use crate::audit::Audit;
use crate::body::ApiBody;
use crate::de::{opt_bool, opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;
use crate::validate;

const NAME_MAX: usize = 100;
const URL_MAX: usize = 2000;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/webhooks/list", get(list))
        .route("/api/webhooks/create", post(create))
        .route("/api/webhooks/update", post(update))
        .route("/api/webhooks/delete", post(delete))
        .route("/api/webhooks/test", post(test))
}

#[derive(Serialize)]
struct Webhooks {
    list: Vec<Listed>,
    /// The events a webhook can ask for.
    events: &'static [&'static str],
}

async fn list(
    State(state): State<AppState>,
    Lang(lang): Lang,
) -> Result<ApiResponse<Webhooks>, ApiError> {
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        Webhooks {
            list: store::list(&state.store.pg).await?,
            events: EVENTS,
        },
    ))
}

#[derive(Debug, Deserialize)]
struct WebhookBody {
    /// Not on creation.
    #[serde(default, deserialize_with = "opt_i64")]
    id: Option<i64>,
    #[serde(default, deserialize_with = "opt_string")]
    name: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    url: Option<String>,
    #[serde(default)]
    events: Vec<String>,
    /// On unless `false`.
    #[serde(default, deserialize_with = "opt_bool")]
    active: Option<bool>,
}

/// Whether events can be posted to this address.
fn usable_url(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host())
}

/// The checked name, address and events.
fn checked(
    state: &AppState,
    lang: &str,
    body: &WebhookBody,
) -> Result<(String, String, Vec<String>), ApiError> {
    let name = validate::required("name", &body.name)?;
    validate::max_len("name", name, NAME_MAX)?;
    let url = validate::required("url", &body.url)?;
    validate::max_len("url", url, URL_MAX)?;
    if !usable_url(url) {
        return Err(ApiError::Validation(state.i18n.tr(
            lang,
            "The address must start with http:// or https://",
            &[],
        )));
    }
    let events = clean_events(&body.events).map_err(|unknown| {
        ApiError::Validation(state.i18n.tr(lang, "Unknown event: {}", &[&unknown]))
    })?;
    if events.is_empty() {
        return Err(ApiError::Validation(state.i18n.tr(
            lang,
            "Choose at least one event",
            &[],
        )));
    }
    Ok((name.to_owned(), url.to_owned(), events))
}

fn unknown(state: &AppState, lang: &str) -> ApiError {
    ApiError::NotFound(state.i18n.tr(lang, "The webhook does not exist", &[]))
}

#[derive(Serialize)]
struct Created {
    id: i32,
    /// Signs the requests.
    secret: String,
}

async fn create(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<WebhookBody>,
) -> Result<ApiResponse<Created>, ApiError> {
    let (name, url, events) = checked(&state, &lang, &body)?;
    let secret = format!("whsec_{}", hex::encode(rand::random::<[u8; 24]>()));
    let settings = Settings {
        name: &name,
        url: &url,
        events: &events,
        active: body.active.unwrap_or(true),
    };
    let id = store::create(&state.store.pg, &settings, &secret, i64::from(now())).await?;
    audit
        .record(LogType::Settings, &format!("Added webhook: {name}"))
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Webhook saved", &[]),
        Created { id, secret },
    ))
}

async fn update(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<WebhookBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let id = validate::id("id", body.id)?;
    let (name, url, events) = checked(&state, &lang, &body)?;
    let settings = Settings {
        name: &name,
        url: &url,
        events: &events,
        active: body.active.unwrap_or(true),
    };
    if !store::update(&state.store.pg, id, &settings).await? {
        return Err(unknown(&state, &lang));
    }
    audit
        .record(LogType::Settings, &format!("Changed webhook: {name}"))
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Webhook saved", &[]),
        (),
    ))
}

#[derive(Debug, Deserialize)]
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
    let id = validate::id("id", body.id)?;
    let name = store::delete(&state.store.pg, id)
        .await?
        .ok_or_else(|| unknown(&state, &lang))?;
    audit
        .record(LogType::Settings, &format!("Deleted webhook: {name}"))
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Webhook deleted", &[]),
        (),
    ))
}

/// Posts a `test` event and says how that went.
async fn test(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<IdBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let id = validate::id("id", body.id)?;
    let webhook = store::get(&state.store.pg, id)
        .await?
        .ok_or_else(|| unknown(&state, &lang))?;
    match ferropost_jobs::webhooks::test(&webhook).await {
        Ok(()) => Ok(ApiResponse::ok(
            state.i18n.tr(&lang, "The address accepted the test", &[]),
            (),
        )),
        Err(err) => Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "The address did not accept the test: {}",
            &[&err],
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert!(usable_url("https://hooks.example.com/a?b=c"));
        assert!(usable_url("http://10.0.0.5:5678/webhook"));
        for bad in [
            "hooks.example.com",
            "ftp://x.test/",
            "https://",
            "file:///etc/passwd",
        ] {
            assert!(!usable_url(bad), "{bad}");
        }
    }
}
