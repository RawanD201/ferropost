//! `/api/batch_mail/api/send` and `batch_send`: other systems queue mail,
//! with an API's key in the `x-api-key` header.
//!
//! An expired key (`expire_time` seconds after it was issued) is refused. A
//! different sender must be on the API's own domain, so a key cannot send as
//! any mailbox on the server; addresses are validated and people who
//! unsubscribed from the API's group are not mailed.

use std::collections::HashSet;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::extract::{FromRequestParts, State};
use axum::http::HeaderMap;
use axum::http::request::Parts;
use axum::routing::post;
use ferropost_domain::clock;
use ferropost_domain::contacts::is_valid_email;
use ferropost_domain::send_api::{Attachment, Content, code, key_valid, sender_allowed};
use ferropost_store::send_api::{self as store, ApiKey};
use serde::Deserialize;

use super::now;
use crate::body::ApiBody;
use crate::conn::ClientIp;
use crate::de::opt_string;
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;

pub fn public_routes() -> Router<AppState> {
    Router::new()
        .route("/api/batch_mail/api/send", post(send))
        .route("/api/batch_mail/api/batch_send", post(batch_send))
        // 10 MB of attachments in base64, the html and many recipients.
        .route_layer(DefaultBodyLimit::max(20 << 20))
}

fn refused(state: &AppState, lang: &str, code: i32, why: &str) -> ApiError {
    ApiError::Coded(code, state.i18n.tr(lang, why, &[]))
}

/// Checks the key, the caller's IP and the template; returns the API.
async fn authorize(
    state: &AppState,
    lang: &str,
    headers: &HeaderMap,
    ip: ClientIp,
) -> Result<ApiKey, ApiError> {
    let pg = &state.store.pg;
    let key = headers
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or_default();
    let api = match store::by_key(pg, key).await? {
        Some(api)
            if !key.is_empty()
                && key_valid(
                    api.expire_time.into(),
                    api.last_key_update_time.into(),
                    clock::now(),
                ) =>
        {
            api
        }
        _ => {
            return Err(refused(
                state,
                lang,
                code::INVALID_KEY,
                "API key is invalid",
            ));
        }
    };
    if !store::ip_allowed(pg, api.id, &ip.0.to_canonical().to_string()).await? {
        return Err(refused(state, lang, code::IP_NOT_ALLOWED, "IP not allowed"));
    }
    if ferropost_store::templates::get(pg, api.template_id)
        .await?
        .is_none()
    {
        return Err(refused(
            state,
            lang,
            code::NO_TEMPLATE,
            "Email template does not exist",
        ));
    }
    Ok(api)
}

/// The API a request's key belongs to. Taken before the body, so that only
/// key holders can make the server hold one.
struct Caller(ApiKey);

impl FromRequestParts<AppState> for Caller {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let Ok(Lang(lang)) = Lang::from_request_parts(parts, state).await;
        let ip = *parts
            .extensions
            .get::<ClientIp>()
            .ok_or_else(|| ApiError::Unauthorized(String::new()))?;
        authorize(state, &lang, &parts.headers, ip).await.map(Self)
    }
}

/// The sender to use: the API's own, or another mailbox on its domain.
async fn sender(
    state: &AppState,
    lang: &str,
    api: &ApiKey,
    requested: &Option<String>,
) -> Result<String, ApiError> {
    let addresser = requested
        .as_deref()
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .unwrap_or(&api.addresser)
        .to_owned();
    if !sender_allowed(&api.addresser, &addresser) {
        return Err(refused(
            state,
            lang,
            code::NOT_QUEUED,
            "The addresser must be on the API's sending domain",
        ));
    }
    if ferropost_store::mailboxes::encoded_password(&state.store.pg, &addresser)
        .await?
        .is_none()
    {
        let why =
            format!("password not found for {addresser}, set a new password for this mailbox");
        return Err(ApiError::Coded(
            code::NOT_QUEUED,
            state
                .i18n
                .tr(lang, "Failed to create email sender: {}", &[&why]),
        ));
    }
    Ok(addresser)
}

#[derive(Debug, Deserialize)]
struct AttachmentBody {
    #[serde(default)]
    filename: String,
    /// The file in base64.
    #[serde(default)]
    content: String,
    /// Found from the file name when left out.
    #[serde(default, deserialize_with = "opt_string")]
    content_type: Option<String>,
}

/// What both calls say about the mail.
#[derive(Debug, Deserialize)]
struct MailBody {
    #[serde(default, deserialize_with = "opt_string")]
    addresser: Option<String>,
    #[serde(default)]
    attribs: Option<serde_json::Map<String, serde_json::Value>>,
    /// Instead of the API's subject; may use the same variables.
    #[serde(default, deserialize_with = "opt_string")]
    subject: Option<String>,
    /// Instead of the API's template; may use the same variables.
    #[serde(default, deserialize_with = "opt_string")]
    html: Option<String>,
    /// Where replies go, instead of to the sender.
    #[serde(default, deserialize_with = "opt_string")]
    reply_to: Option<String>,
    /// At most 10 files, 10 MB together.
    #[serde(default)]
    attachments: Option<Vec<AttachmentBody>>,
}

impl MailBody {
    /// The attributes, stored as text values.
    fn attributes(&self) -> serde_json::Value {
        serde_json::Value::Object(
            self.attribs
                .iter()
                .flatten()
                .map(|(k, v)| {
                    let text = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
                    (k.clone(), serde_json::Value::String(text))
                })
                .collect(),
        )
    }

    /// What the call gives itself, for `recipients` people.
    fn content(&self, recipients: usize) -> Result<Content, &'static str> {
        let mut content = Content::new(
            self.subject.as_deref(),
            self.html.as_deref(),
            self.reply_to.as_deref(),
        )?;
        let files = self
            .attachments
            .iter()
            .flatten()
            .map(|a| Attachment::new(&a.filename, &a.content, a.content_type.as_deref()))
            .collect::<Result<_, _>>()?;
        content.attach(files)?;
        if !content.fits(recipients) {
            return Err("The attachments are too large for this many recipients");
        }
        Ok(content)
    }
}

/// Adds the recipients to the API's group and queues the mail for those who
/// may get it; returns how many were queued.
async fn queue(
    state: &AppState,
    lang: &str,
    api: &ApiKey,
    recipients: &[String],
    mail: &MailBody,
) -> Result<u64, ApiError> {
    let pg = &state.store.pg;
    let attribs = mail.attributes();
    if !attribs_fit(&attribs, recipients.len()) {
        return Err(refused(
            state,
            lang,
            code::NOT_QUEUED,
            "The attribs are too large for this many recipients",
        ));
    }
    let content = mail
        .content(recipients.len())
        .map_err(|why| refused(state, lang, code::BAD_CONTENT, why))?;
    let addresser = sender(state, lang, api, &mail.addresser).await?;
    let description = state
        .i18n
        .tr(lang, "API %d automatically created contact group", &[])
        .replace("%d", &api.id.to_string());
    let group = store::recipient_group(pg, api, &description, now()).await?;
    let accepted = store::accept_recipients(pg, group, recipients, now()).await?;
    let messages: Vec<(String, String)> = accepted
        .into_iter()
        .map(|r| {
            let id = ferropost_sender::smtp::message_id(&addresser);
            (r, id.trim_matches(['<', '>']).to_owned())
        })
        .collect();
    let queued =
        store::enqueue(pg, api.id, &addresser, &messages, &attribs, &content, now()).await?;
    if queued > 0 {
        state.api_mail_queued.notify_one();
    }
    Ok(queued)
}

#[derive(Debug, Deserialize)]
struct SendBody {
    #[serde(default, deserialize_with = "opt_string")]
    recipient: Option<String>,
    #[serde(flatten)]
    mail: MailBody,
}

async fn send(
    State(state): State<AppState>,
    Lang(lang): Lang,
    Caller(api): Caller,
    ApiBody(body): ApiBody<SendBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let recipient = body.recipient.as_deref().map(str::trim).unwrap_or_default();
    if !is_valid_email(recipient) {
        return Err(refused(
            &state,
            &lang,
            code::BAD_RECIPIENT,
            "Invalid recipient",
        ));
    }
    let queued = queue(&state, &lang, &api, &[recipient.to_owned()], &body.mail).await?;
    if queued == 0 {
        let why = "the recipient has unsubscribed from the current group and cannot send";
        return Err(ApiError::Coded(
            code::BAD_RECIPIENT,
            state
                .i18n
                .tr(&lang, "Failed to process recipient: {}", &[&why]),
        ));
    }
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Email sent successfully", &[]),
        (),
    ))
}

/// Recipients one `batch_send` call may name.
const MAX_RECIPIENTS: usize = 50_000;
/// The attributes are stored once per recipient; this is the most one
/// `batch_send` call may add to the queue, in bytes.
const MAX_QUEUED_ATTRIBS: usize = 512 << 20;

/// Whether the attributes are small enough for this many recipients.
fn attribs_fit(attribs: &serde_json::Value, recipients: usize) -> bool {
    attribs.to_string().len().saturating_mul(recipients) <= MAX_QUEUED_ATTRIBS
}

#[derive(Debug, Deserialize)]
struct BatchBody {
    #[serde(default)]
    recipients: Option<Vec<String>>,
    #[serde(flatten)]
    mail: MailBody,
}

/// The valid addresses, each once in any letter case.
fn valid_once(given: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    given
        .iter()
        .map(|r| r.trim())
        .filter(|r| is_valid_email(r) && seen.insert(r.to_ascii_lowercase()))
        .map(str::to_owned)
        .collect()
}

async fn batch_send(
    State(state): State<AppState>,
    Lang(lang): Lang,
    Caller(api): Caller,
    ApiBody(body): ApiBody<BatchBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let bad = |why: &str| refused(&state, &lang, code::BAD_RECIPIENT, why);
    let given = body.recipients.unwrap_or_default();
    if given.is_empty() {
        return Err(bad("Recipients cannot be empty"));
    }
    if given.len() > MAX_RECIPIENTS {
        return Err(ApiError::Coded(
            code::BAD_RECIPIENT,
            state.i18n.tr(
                &lang,
                "Too many recipients, the maximum per request is {}",
                &[&MAX_RECIPIENTS],
            ),
        ));
    }
    let recipients = valid_once(&given);
    if recipients.is_empty() {
        return Err(bad("No valid recipients"));
    }
    let queued = queue(&state, &lang, &api, &recipients, &body.mail).await?;
    if queued == 0 {
        return Err(bad("No valid recipients to insert"));
    }
    Ok(ApiResponse::ok(
        state.i18n.tr(
            &lang,
            "Batch email send request accepted, {} emails queued",
            &[&queued],
        ),
        (),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_attributes_are_limited_by_recipients() {
        let attribs = serde_json::json!({"html": "x".repeat(100_000)});
        assert!(attribs_fit(&attribs, 1000));
        assert!(!attribs_fit(&attribs, MAX_RECIPIENTS));
        assert!(attribs_fit(&serde_json::json!({}), MAX_RECIPIENTS));
    }
}
