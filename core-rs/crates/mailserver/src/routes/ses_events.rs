//! Bounces and complaints of relays at Amazon SES.
//!
//! SES sends them to an Amazon SNS topic, and the topic posts them to
//! `/api/ses/events/{token}`. Both are checked: the signature, which shows
//! that Amazon sent the message, and the token, a secret of this server,
//! since anyone with an Amazon account can have messages signed.
//!
//! Amazon tries again unless the HTTP status says it worked, so this route
//! answers with statuses instead of the envelope.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use anyhow::{Context, bail};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use base64::Engine;
use ferropost_domain::ses::{self as rules, SnsMessage};
use ferropost_store::{options, ses as store};
use reqwest::Url;
use ring::signature::{self, UnparsedPublicKey};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;

/// SNS messages have at most 256 KB, here as JSON in JSON.
const MAX_BODY: usize = 1024 * 1024;
const BODY_TIME: Duration = Duration::from_secs(15);

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/relay/ses_events", get(status))
}

pub fn public_routes() -> Router<AppState> {
    Router::new().route("/api/ses/events/{token}", post(receive))
}

#[derive(Serialize)]
struct Status {
    /// What to subscribe to the SNS topic.
    url: String,
    /// The subscribed topic; empty before Amazon confirmed one.
    topic: String,
    #[serde(flatten)]
    counts: store::Counts,
}

async fn status(
    State(state): State<AppState>,
    Lang(lang): Lang,
) -> Result<ApiResponse<Status>, ApiError> {
    let pg = &state.store.pg;
    let fresh = hex::encode(rand::random::<[u8; 24]>());
    let token = options::get_or_init(pg, store::TOKEN, &fresh).await?;
    let base = crate::base_url::global(&state).await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        Status {
            url: format!("{base}/api/ses/events/{token}"),
            topic: options::get(pg, store::TOPIC).await?.unwrap_or_default(),
            counts: store::counts(pg).await?,
        },
    ))
}

async fn receive(
    State(state): State<AppState>,
    Path(token): Path<String>,
    req: Request,
) -> StatusCode {
    match token_right(&state, &token).await {
        Ok(true) => {}
        Ok(false) => return StatusCode::NOT_FOUND,
        Err(err) => return failed(&err),
    }
    let read = axum::body::to_bytes(req.into_body(), MAX_BODY);
    let Ok(Ok(body)) = tokio::time::timeout(BODY_TIME, read).await else {
        return StatusCode::BAD_REQUEST;
    };
    let Ok(message) = serde_json::from_slice::<SnsMessage>(&body) else {
        return StatusCode::BAD_REQUEST;
    };
    match signed_by_amazon(&message).await {
        Ok(true) => {}
        Ok(false) => {
            tracing::warn!(topic = %message.topic_arn, "SNS message without a valid signature refused");
            return StatusCode::FORBIDDEN;
        }
        Err(err) => return failed(&err),
    }
    match handle(&state, &message).await {
        Ok(()) => StatusCode::OK,
        Err(err) => failed(&err),
    }
}

/// Amazon tries again later.
fn failed(err: &anyhow::Error) -> StatusCode {
    tracing::warn!(error = %format!("{err:#}"), "report of Amazon SES not taken");
    StatusCode::SERVICE_UNAVAILABLE
}

async fn token_right(state: &AppState, token: &str) -> anyhow::Result<bool> {
    let stored = options::get(&state.store.pg, store::TOKEN).await?;
    // Digests, so the comparison's time says nothing about the token.
    Ok(stored.is_some_and(|t| Sha256::digest(t.as_bytes()) == Sha256::digest(token.as_bytes())))
}

async fn handle(state: &AppState, message: &SnsMessage) -> anyhow::Result<()> {
    let pg = &state.store.pg;
    match message.r#type.as_str() {
        rules::SUBSCRIPTION => {
            let url = message.subscribe_url.as_deref().unwrap_or_default();
            fetch(url).await.context("confirm the subscription")?;
            options::set(pg, store::TOPIC, &message.topic_arn).await?;
            tracing::info!(topic = %message.topic_arn, "subscribed to Amazon SES reports");
        }
        rules::UNSUBSCRIPTION => {
            if options::get(pg, store::TOPIC).await?.as_deref() == Some(&message.topic_arn) {
                options::set(pg, store::TOPIC, "").await?;
            }
        }
        _ => {
            if let Some(report) = rules::report(&message.message) {
                let now = super::now();
                store::record(pg, &message.message_id, &report, i64::from(now)).await?;
                tracing::info!(
                    kind = report.kind.as_str(),
                    addresses = report.recipients.len(),
                    "reported by Amazon SES"
                );
                // Statistics only; the minute job tries again.
                if let Err(err) = store::apply(pg, i64::from(now)).await {
                    tracing::warn!(error = %format!("{err:#}"), "statistics not corrected");
                }
            }
        }
    }
    Ok(())
}

/// Keys of the certificates seen, by address. Amazon has one per region and
/// a new one now and then.
fn keys() -> &'static Mutex<HashMap<String, Vec<u8>>> {
    static KEYS: OnceLock<Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();
    KEYS.get_or_init(Mutex::default)
}

/// Keeps the public key (PKCS#1 DER) of the certificate at `url`.
pub fn remember_key(url: &str, key: Vec<u8>) {
    let mut keys = keys().lock().unwrap_or_else(|e| e.into_inner());
    if keys.len() >= 50 {
        keys.clear();
    }
    keys.insert(url.to_owned(), key);
}

/// `Err` when the certificate could not be read now.
async fn signed_by_amazon(message: &SnsMessage) -> anyhow::Result<bool> {
    let algorithm = match message.signature_version.as_str() {
        "1" => &signature::RSA_PKCS1_2048_8192_SHA1_FOR_LEGACY_USE_ONLY,
        "2" => &signature::RSA_PKCS1_2048_8192_SHA256,
        _ => return Ok(false),
    };
    let encoding = base64::engine::general_purpose::STANDARD;
    let (Some(text), Ok(signature)) = (
        message.signed_text(),
        encoding.decode(message.signature.as_bytes()),
    ) else {
        return Ok(false);
    };
    let url = &message.signing_cert_url;
    if amazon_url(url).is_none() {
        return Ok(false);
    }
    let known = keys()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(url)
        .cloned();
    let key = match known {
        Some(key) => key,
        None => {
            let pem = fetch(url).await.context("read Amazon's certificate")?;
            let key = certificate_key(&pem)?;
            remember_key(url, key.clone());
            key
        }
    };
    Ok(UnparsedPublicKey::new(algorithm, key)
        .verify(text.as_bytes(), &signature)
        .is_ok())
}

fn certificate_key(pem: &[u8]) -> anyhow::Result<Vec<u8>> {
    let (_, pem) = x509_parser::pem::parse_x509_pem(pem).context("not a certificate")?;
    let certificate = pem.parse_x509().context("not a certificate")?;
    Ok(certificate.public_key().subject_public_key.data.to_vec())
}

fn amazon_url(url: &str) -> Option<Url> {
    Url::parse(url).ok().filter(|u| {
        u.scheme() == "https"
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && u.host_str().is_some_and(rules::is_sns_host)
    })
}

/// Reads an address of Amazon SNS, and only of it.
async fn fetch(url: &str) -> anyhow::Result<Vec<u8>> {
    let Some(url) = amazon_url(url) else {
        bail!("not an address of Amazon SNS");
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut response = client.get(url).send().await?.error_for_status()?;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        body.extend_from_slice(&chunk);
        if body.len() > 256 * 1024 {
            bail!("the answer is too long");
        }
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_amazon_is_asked() {
        assert!(amazon_url("https://sns.eu-west-1.amazonaws.com/x.pem").is_some());
        for url in [
            "http://sns.eu-west-1.amazonaws.com/x.pem",
            "https://sns.eu-west-1.amazonaws.com:8443/x.pem",
            "https://sns.eu-west-1.amazonaws.com@evil.test/x.pem",
            "https://evil.test/sns.eu-west-1.amazonaws.com",
            "",
        ] {
            assert!(amazon_url(url).is_none(), "{url}");
        }
    }

    #[test]
    fn key_of_a_certificate() {
        let key = rcgen::KeyPair::generate().expect("key");
        let certificate = rcgen::CertificateParams::new(vec!["sns.test".to_owned()])
            .expect("params")
            .self_signed(&key)
            .expect("certificate");
        assert_eq!(
            certificate_key(certificate.pem().as_bytes()).expect("key"),
            key.public_key_raw()
        );
        assert!(certificate_key(b"nonsense").is_err());
    }
}
