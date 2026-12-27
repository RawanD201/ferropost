//! How a brand looks and speaks: the company, colours and fonts, and the
//! footer of its emails.

use axum::Router;
use axum::extract::State;
use axum::routing::post;
use ferropost_domain::askai::{CompanyProfile, FooterConfig, StyleConfig, is_color};
use serde::Deserialize;

use super::{ProjectDomain, domain, failed, ok, required, set, text};
use crate::askai::projects::{self, now};
use crate::body::ApiBody;
use crate::de::opt_string;
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/askai/project/get_company_profile",
            post(get_company_profile),
        )
        .route(
            "/api/askai/project/modify_company_profile",
            post(modify_company_profile),
        )
        .route(
            "/api/askai/project/get_style_config",
            post(get_style_config),
        )
        .route(
            "/api/askai/project/modify_style_config",
            post(modify_style_config),
        )
        .route("/api/askai/project/get_footer", post(get_footer))
        .route("/api/askai/project/modify_footer", post(modify_footer))
}

#[derive(Debug, Default, Deserialize)]
struct CompanyBody {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default)]
    legal_company_name: Option<String>,
    /// The console sends `web_site`; API clients may send `website`.
    #[serde(default, alias = "web_site")]
    website: Option<String>,
    #[serde(default)]
    company_profile: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    phone: Option<String>,
    #[serde(default)]
    support_url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct StyleBody {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default)]
    accent_color: Option<String>,
    #[serde(default)]
    text_color: Option<String>,
    #[serde(default)]
    page_background: Option<String>,
    #[serde(default)]
    container_background: Option<String>,
    #[serde(default)]
    link_social_color: Option<String>,
    #[serde(default)]
    link_footer_color: Option<String>,
    #[serde(default)]
    heading_font: Option<String>,
    #[serde(default)]
    body_font: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct FooterBody {
    #[serde(default, deserialize_with = "opt_string")]
    domain: Option<String>,
    #[serde(default)]
    copyright_text: Option<String>,
    #[serde(default)]
    disclaimer: Option<String>,
}

fn color(field: &str, value: Option<&str>) -> Result<Option<String>, ApiError> {
    match value.map(str::trim) {
        None => Ok(None),
        Some(c) if c.is_empty() || is_color(c) => Ok(Some(c.to_ascii_lowercase())),
        Some(c) => Err(ApiError::Validation(format!(
            "{field} must be a colour like #1a2b3c, not `{c}`"
        ))),
    }
}

fn font(field: &str, value: Option<&str>) -> Result<Option<String>, ApiError> {
    let value = text(field, value, 200)?;
    if value
        .as_deref()
        .is_some_and(|f| f.contains(['<', '>', '{', '}', ';']))
    {
        return Err(ApiError::Validation(format!("{field} is not a font list")));
    }
    Ok(value)
}

async fn get_company_profile(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<ProjectDomain>,
) -> Result<ApiResponse<CompanyProfile>, ApiError> {
    let domain = domain(&body.domain)?;
    let profile = projects::company(&state, &domain).map_err(failed)?;
    Ok(ok(
        &state,
        &lang,
        "Company profile retrieved successfully",
        profile,
    ))
}

async fn modify_company_profile(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<CompanyBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = domain(&body.domain)?;
    let fields = [
        text(
            "legal_company_name",
            body.legal_company_name.as_deref(),
            300,
        )?,
        text("website", body.website.as_deref(), 2000)?,
        text("company_profile", body.company_profile.as_deref(), 5000)?,
        text("email", body.email.as_deref(), 300)?,
        text("phone", body.phone.as_deref(), 100)?,
        text("support_url", body.support_url.as_deref(), 2000)?,
    ];
    let [legal, website, profile, email, phone, support] = fields;
    projects::update(
        &state,
        &domain,
        projects::COMPANY,
        |c: &mut CompanyProfile| {
            set(&mut c.legal_company_name, legal);
            set(&mut c.web_site, website);
            set(&mut c.company_profile, profile);
            set(&mut c.email, email);
            set(&mut c.phone, phone);
            set(&mut c.support_url, support);
            c.update_time = now();
        },
    )
    .await
    .map_err(failed)?;
    Ok(ok(
        &state,
        &lang,
        "Company profile modified successfully",
        (),
    ))
}

async fn get_style_config(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<ProjectDomain>,
) -> Result<ApiResponse<StyleConfig>, ApiError> {
    let domain = domain(&body.domain)?;
    let style = projects::style(&state, &domain).map_err(failed)?;
    Ok(ok(
        &state,
        &lang,
        "Style configuration retrieved successfully",
        style,
    ))
}

async fn modify_style_config(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<StyleBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = domain(&body.domain)?;
    let colors = [
        color("accent_color", body.accent_color.as_deref())?,
        color("text_color", body.text_color.as_deref())?,
        color("page_background", body.page_background.as_deref())?,
        color("container_background", body.container_background.as_deref())?,
        color("link_social_color", body.link_social_color.as_deref())?,
        color("link_footer_color", body.link_footer_color.as_deref())?,
    ];
    let heading = font("heading_font", body.heading_font.as_deref())?;
    let body_font = font("body_font", body.body_font.as_deref())?;
    let [accent, text_color, page, container, social, footer] = colors;
    projects::update(&state, &domain, projects::STYLE, |s: &mut StyleConfig| {
        set(&mut s.accent_color, accent);
        set(&mut s.text_color, text_color);
        set(&mut s.page_background, page);
        set(&mut s.container_background, container);
        set(&mut s.link_social_color, social);
        set(&mut s.link_footer_color, footer);
        set(&mut s.heading_font, heading);
        set(&mut s.body_font, body_font);
        s.update_time = now();
    })
    .await
    .map_err(failed)?;
    Ok(ok(
        &state,
        &lang,
        "Style configuration modified successfully",
        (),
    ))
}

async fn get_footer(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<ProjectDomain>,
) -> Result<ApiResponse<FooterConfig>, ApiError> {
    let domain = domain(&body.domain)?;
    let footer = projects::footer(&state, &domain).map_err(failed)?;
    Ok(ok(&state, &lang, "Footer retrieved successfully", footer))
}

async fn modify_footer(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<FooterBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let domain = domain(&body.domain)?;
    let copyright = required(
        "copyright_text",
        "copyright text is required",
        body.copyright_text.as_deref(),
        500,
    )?;
    let disclaimer = required(
        "disclaimer",
        "disclaimer is required",
        body.disclaimer.as_deref(),
        2000,
    )?;
    projects::update(&state, &domain, projects::FOOTER, |f: &mut FooterConfig| {
        f.copyright_text = copyright;
        f.disclaimer = disclaimer;
        f.update_time = now();
    })
    .await
    .map_err(failed)?;
    Ok(ok(&state, &lang, "Footer modified successfully", ()))
}
