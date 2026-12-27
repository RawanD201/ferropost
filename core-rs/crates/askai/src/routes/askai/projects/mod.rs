//! `/api/askai/project/*`: what AskAI knows of a domain's brand. See
//! `crate::askai::projects` and `crate::askai::crawl`. The project itself is
//! here, how the brand looks and speaks in `brand`, what it has to show in
//! `contents`.
//!
//! A setting sent empty is cleared and one left out is kept; unknown ids are
//! refused instead of reported as done.

mod brand;
mod contents;

use axum::Router;
use axum::extract::State;
use axum::routing::post;
use ferropost_domain::askai::{ProjectConfig, project_urls};
use ferropost_domain::domains::is_domain_name;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::askai::crawl;
use crate::askai::projects;
use crate::body::ApiBody;
use crate::de::{opt_bool, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/askai/project/create", post(create))
        .route("/api/askai/project/get_base_info", post(get_base_info))
        .route(
            "/api/askai/project/modify_base_info",
            post(modify_base_info),
        )
        .route(
            "/api/askai/project/get_project_status",
            post(get_project_status),
        )
        .route(
            "/api/askai/project/set_project_status",
            post(set_project_status),
        )
        .merge(brand::routes())
        .merge(contents::routes())
}

/// Which project a request is about.
#[derive(Debug, Default, Deserialize)]
struct ProjectDomain {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ProjectBody {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default)]
    urls: Option<Vec<String>>,
    #[serde(default)]
    project_name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    industry: Option<String>,
    #[serde(default)]
    primary_logo: Option<String>,
    #[serde(default)]
    secondary_logo: Option<String>,
    #[serde(default)]
    favicon: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct StatusBody {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default, deserialize_with = "opt_bool")]
    status: Option<bool>,
}

fn domain(value: &Option<String>) -> Result<String, ApiError> {
    let domain = value
        .as_deref()
        .map(|d| d.trim().trim_end_matches('.').to_ascii_lowercase())
        .filter(|d| !d.is_empty())
        .ok_or_else(|| ApiError::Validation("domain is required".to_owned()))?;
    if !is_domain_name(&domain) {
        return Err(ApiError::Validation(format!(
            "The domain value `{domain}` is not a valid domain format"
        )));
    }
    Ok(domain)
}

/// A text value, trimmed and at most `max` characters.
fn text(field: &str, value: Option<&str>, max: usize) -> Result<Option<String>, ApiError> {
    let Some(value) = value.map(str::trim) else {
        return Ok(None);
    };
    if value.chars().count() > max {
        return Err(ApiError::Validation(format!(
            "{field} is longer than {max} characters"
        )));
    }
    Ok(Some(value.to_owned()))
}

fn required(
    field: &str,
    message: &str,
    value: Option<&str>,
    max: usize,
) -> Result<String, ApiError> {
    text(field, value, max)?
        .filter(|v| !v.is_empty())
        .ok_or_else(|| ApiError::Validation(message.to_owned()))
}

fn set(field: &mut String, value: Option<String>) {
    if let Some(value) = value {
        *field = value;
    }
}

fn failed(err: anyhow::Error) -> ApiError {
    ApiError::Rejected(format!("{err:#}"))
}

fn ok<T: Serialize>(state: &AppState, lang: &str, msg: &str, data: T) -> ApiResponse<T> {
    ApiResponse::ok(state.i18n.tr(lang, msg, &[]), data)
}

fn not_found(state: &AppState, lang: &str, what: &str) -> ApiError {
    ApiError::NotFound(state.i18n.tr(lang, what, &[]))
}

async fn create(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<ProjectBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = domain(&body.domain)?;
    let urls = project_urls(&domain, body.urls.as_deref().unwrap_or_default())
        .map_err(ApiError::Validation)?;
    if !ferropost_store::domains::exists(&state.store.pg, &domain).await? {
        return Err(ApiError::NotFound(state.i18n.tr(
            &lang,
            "domain {} does not exist",
            &[&domain],
        )));
    }
    projects::create(&state, &domain, urls)
        .await
        .map_err(failed)?;
    crawl::crawl_soon(&state, &domain);
    Ok(ok(&state, &lang, "Project created successfully", ()))
}

async fn get_base_info(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<ProjectDomain>,
) -> Result<ApiResponse<ProjectConfig>, ApiError> {
    let domain = domain(&body.domain)?;
    let mut project = projects::project(&state, &domain)
        .ok_or_else(|| not_found(&state, &lang, "project not found"))?;
    project.knowledge_base = projects::knowledge(&state, &domain);
    Ok(ok(
        &state,
        &lang,
        "Base information retrieved successfully",
        project,
    ))
}

async fn modify_base_info(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<ProjectBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = domain(&body.domain)?;
    let name = required(
        "project_name",
        "project name is required",
        body.project_name.as_deref(),
        200,
    )?;
    let description = text("description", body.description.as_deref(), 2000)?;
    let industry = text("industry", body.industry.as_deref(), 200)?;
    let logos = [
        text("primary_logo", body.primary_logo.as_deref(), 3_000_000)?,
        text("secondary_logo", body.secondary_logo.as_deref(), 3_000_000)?,
        text("favicon", body.favicon.as_deref(), 3_000_000)?,
    ];
    let urls = body
        .urls
        .as_deref()
        .filter(|u| !u.is_empty())
        .map(|u| project_urls(&domain, u))
        .transpose()
        .map_err(ApiError::Validation)?;
    let [primary, secondary, favicon] = logos;
    let found = projects::edit_project(&state, &domain, |p| {
        p.project_name = name;
        set(&mut p.description, description);
        set(&mut p.industry, industry);
        set(&mut p.primary_logo, primary);
        set(&mut p.secondary_logo, secondary);
        set(&mut p.favicon, favicon);
        if let Some(urls) = urls {
            p.urls = urls;
        }
    })
    .await
    .map_err(failed)?;
    if !found {
        return Err(not_found(&state, &lang, "project not found"));
    }
    Ok(ok(
        &state,
        &lang,
        "Base information modified successfully",
        (),
    ))
}

async fn get_project_status(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<ProjectDomain>,
) -> Result<ApiResponse<Value>, ApiError> {
    let domain = domain(&body.domain)?;
    let project = projects::project(&state, &domain);
    Ok(ok(
        &state,
        &lang,
        "Project status retrieved successfully",
        json!({
            "status": project.as_ref().is_some_and(|p| p.status),
            "create_status": project.is_some(),
        }),
    ))
}

async fn set_project_status(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<StatusBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = domain(&body.domain)?;
    let status = body
        .status
        .ok_or_else(|| ApiError::Validation("status is required".to_owned()))?;
    if !projects::edit_project(&state, &domain, |p| p.status = status)
        .await
        .map_err(failed)?
    {
        return Err(not_found(&state, &lang, "project not found"));
    }
    Ok(ok(&state, &lang, "Project status set successfully", ()))
}
