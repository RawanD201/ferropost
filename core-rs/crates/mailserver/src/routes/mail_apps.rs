//! What mail apps ask to set a mailbox up by themselves: Thunderbird's
//! configuration file, Outlook's Autodiscover, and a profile for Apple Mail.
//! See `ferropost_domain::mail_apps`.
//!
//! Answered to anyone, for every address of a domain whose mail arrives
//! here: an answer does not tell whether the mailbox exists.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Query, Request, State};
use axum::http::StatusCode;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE, LOCATION};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use ferropost_domain::clock;
use ferropost_domain::contacts::is_valid_email;
use ferropost_domain::mail_apps::{self as rules, Servers};
use serde::Deserialize;

use crate::envelope::ApiError;
use crate::state::AppState;

const XML: &str = "text/xml; charset=utf-8";

pub fn routes() -> Router<AppState> {
    // Also in `rules::is_mail_app_path`.
    Router::new()
        .route("/mail/config-v1.1.xml", get(thunderbird))
        .route(
            "/.well-known/autoconfig/mail/config-v1.1.xml",
            get(thunderbird),
        )
        .route("/mail/apple.mobileconfig", get(apple))
        .route(
            "/autodiscover/autodiscover.xml",
            get(outlook_redirect).post(outlook),
        )
        .route(
            "/Autodiscover/Autodiscover.xml",
            get(outlook_redirect).post(outlook),
        )
        .route(
            "/AutoDiscover/AutoDiscover.xml",
            get(outlook_redirect).post(outlook),
        )
}

/// A domain whose mail arrives here, and its mail host.
async fn hosted(state: &AppState, domain: &str) -> Result<Option<(String, String)>, ApiError> {
    let row = ferropost_store::domains::get(&state.store.pg, domain).await?;
    Ok(row
        .filter(|row| row.active == 1 && row.receives_mail != 0)
        .map(|row| {
            let host = crate::domains::mail_host(&row.domain, &row.a_record);
            (row.domain, host)
        }))
}

fn servers<'a>(state: &AppState, domain: &'a str, host: &'a str) -> Servers<'a> {
    let port = |key: &str, usual: u16| {
        state
            .config
            .env
            .get(key)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(usual)
    };
    Servers {
        domain,
        host,
        imaps: port("IMAPS_PORT", 993),
        pop3s: port("POPS_PORT", 995),
        smtps: port("SMTPS_PORT", 465),
        submission: port("SUBMISSION_PORT", 587),
    }
}

fn domain_of(address: &str) -> Option<&str> {
    is_valid_email(address)
        .then(|| address.rsplit_once('@'))
        .flatten()
        .map(|(_, domain)| domain)
}

/// The domain a request's host name stands for: `autoconfig.<domain>`.
fn domain_of_host(req: &Request) -> Option<String> {
    let host = crate::edge::request_host(req)?.to_ascii_lowercase();
    let name = host
        .rsplit_once(':')
        .map_or(host.as_str(), |(name, _)| name);
    ["autoconfig.", "autodiscover."]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))
        .or(Some(name))
        .map(str::to_owned)
}

#[derive(Debug, Default, Deserialize)]
struct Asked {
    #[serde(default)]
    emailaddress: String,
}

async fn thunderbird(
    State(state): State<AppState>,
    Query(asked): Query<Asked>,
    req: Request,
) -> Result<Response, ApiError> {
    let domain = match domain_of(asked.emailaddress.trim()) {
        Some(domain) => Some(domain.to_owned()),
        None => domain_of_host(&req),
    };
    let Some((domain, host)) = hosted(&state, &domain.unwrap_or_default()).await? else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let body = rules::thunderbird(&servers(&state, &domain, &host));
    Ok(([(CONTENT_TYPE, XML)], body).into_response())
}

/// Outlook asks `http://autodiscover.<domain>` where to ask.
async fn outlook_redirect(
    State(state): State<AppState>,
    req: Request,
) -> Result<Response, ApiError> {
    let domain = domain_of_host(&req).unwrap_or_default();
    let Some((_, host)) = hosted(&state, &domain).await? else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let port = match state.config.https_port {
        443 => String::new(),
        port => format!(":{port}"),
    };
    let place = format!("https://{host}{port}{}", rules::OUTLOOK);
    // Outlook only follows a 302.
    Ok((StatusCode::FOUND, [(LOCATION, place)]).into_response())
}

async fn outlook(State(state): State<AppState>, body: Bytes) -> Result<Response, ApiError> {
    let address = rules::outlook_address(&String::from_utf8_lossy(&body));
    let found = match address.as_deref().and_then(domain_of) {
        Some(domain) => hosted(&state, domain).await?,
        None => None,
    };
    let answer = match (&address, &found) {
        (Some(address), Some((domain, host))) => {
            rules::outlook(&servers(&state, domain, host), address)
        }
        _ => rules::outlook_refusal(&clock::utc(clock::now(), clock::Form::CLOCK)),
    };
    Ok(([(CONTENT_TYPE, XML)], answer).into_response())
}

async fn apple(
    State(state): State<AppState>,
    Query(asked): Query<Asked>,
) -> Result<Response, ApiError> {
    let address = asked.emailaddress.trim().to_ascii_lowercase();
    let found = match domain_of(&address) {
        Some(domain) => hosted(&state, domain).await?,
        None => None,
    };
    let Some((domain, host)) = found else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let headers = [
        (CONTENT_TYPE, "application/x-apple-aspen-config"),
        (
            CONTENT_DISPOSITION,
            "attachment; filename=\"mail.mobileconfig\"",
        ),
    ];
    let body = rules::apple(&servers(&state, &domain, &host), &address);
    Ok((headers, body).into_response())
}
