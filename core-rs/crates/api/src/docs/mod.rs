//! The API's documentation: `/api.json` (OpenAPI) and `/swagger`, a page
//! that shows it, while the switch in Settings is on.
//!
//! `openapi.json` is generated from the routes' source by
//! `core-rs/api-docs.py`; CI fails when it is out of date. The page loads
//! nothing from other sites. The switch applies at once.

use std::sync::OnceLock;

use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use sha2::{Digest, Sha256};

use crate::routes::settings::API_DOC_ENABLED;
use crate::state::AppState;

const SPEC: &str = include_str!("openapi.json");
const PAGE: &str = include_str!("page.html");

/// The page's one script is allowed by its hash. It reads `/api.json`.
fn page_policy() -> &'static str {
    static POLICY: OnceLock<String> = OnceLock::new();
    POLICY.get_or_init(|| {
        let script = PAGE
            .split_once("<script>")
            .and_then(|(_, rest)| rest.split_once("</script>"))
            .map_or("", |(script, _)| script);
        let hash = STANDARD.encode(Sha256::digest(script));
        format!(
            "default-src 'none'; script-src 'sha256-{hash}'; style-src 'unsafe-inline'; \
             img-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'self'"
        )
    })
}

/// The answer to a documentation path; `None` for other paths and while
/// the documentation is off.
pub async fn serve(state: &AppState, path: &str) -> Option<Response> {
    let (content_type, body) = match path {
        "/api.json" => ("application/json", SPEC),
        "/swagger" | "/swagger/" => ("text/html; charset=utf-8", PAGE),
        _ => return None,
    };
    let enabled = ferropost_store::options::get_bool(&state.store.pg, API_DOC_ENABLED).await;
    if !matches!(enabled, Ok(Some(true))) {
        return None;
    }
    let mut response = body.into_response();
    let headers = response.headers_mut();
    if let Ok(policy) = HeaderValue::from_str(page_policy()) {
        headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Some(response)
}
