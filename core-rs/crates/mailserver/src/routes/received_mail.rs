//! `/api/received_mail/*`: what arrived in all mailboxes, for
//! administrators. Opening a message or a file goes to the operation log,
//! as it is someone's mail.

use axum::Router;
use axum::extract::State;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use ferropost_domain::audit::LogType;
use serde::Deserialize;
use tokio::sync::Semaphore;

use crate::audit::Audit;
use crate::de::{ApiQuery, opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::received::{self, Folder, List, Place, Shown};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/received_mail/list", get(list))
        .route("/api/received_mail/detail", get(detail))
        .route("/api/received_mail/attachment", get(attachment))
}

/// Reading a large mail storage or message keeps a disk and memory busy.
static READERS: Semaphore = Semaphore::const_new(2);

/// Runs `work` on a thread that may wait for the disk.
async fn reading<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ApiError> {
    let _place = READERS.acquire().await.map_err(anyhow::Error::from)?;
    Ok(tokio::task::spawn_blocking(work)
        .await
        .map_err(anyhow::Error::from)?)
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    #[serde(default, deserialize_with = "opt_i64")]
    page: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    page_size: Option<i64>,
    /// One mailbox; all when left out.
    #[serde(default, deserialize_with = "opt_string")]
    mailbox: Option<String>,
    /// `inbox` or `junk`; both when left out.
    #[serde(default, deserialize_with = "opt_string")]
    folder: Option<String>,
    /// Part of the sender or subject.
    #[serde(default, deserialize_with = "opt_string")]
    keyword: Option<String>,
}

fn place(state: &AppState, address: String) -> Option<Place> {
    let (local, domain) = address.rsplit_once('@')?;
    let dir = crate::maildir::dir(state, domain, local);
    Some((address, dir))
}

async fn list(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> Result<ApiResponse<List>, ApiError> {
    let page = q.page.unwrap_or(1).max(1) as usize;
    let page_size = q.page_size.unwrap_or(20).clamp(1, 100) as usize;
    let folders = match q.folder.as_deref() {
        None => vec![Folder::Inbox, Folder::Junk],
        Some(name) => vec![folder(name)?],
    };
    let wanted = q.mailbox.map(|m| m.to_lowercase());
    let mut mailboxes = ferropost_store::mailboxes::usernames(&state.store.pg, None).await?;
    if let Some(wanted) = &wanted {
        mailboxes.retain(|m| m == wanted);
    }
    let places: Vec<Place> = mailboxes
        .into_iter()
        .filter_map(|m| place(&state, m))
        .collect();
    let found =
        reading(move || received::list(&places, &folders, q.keyword.as_deref(), page, page_size))
            .await?;
    Ok(ApiResponse::ok(state.i18n.tr(&lang, "Success", &[]), found))
}

fn folder(name: &str) -> Result<Folder, ApiError> {
    Folder::from_name(name).ok_or_else(|| {
        ApiError::Validation(format!("The folder value `{name}` must be inbox or junk"))
    })
}

/// Names one message, as the list gave it.
#[derive(Debug, Deserialize)]
struct MailQuery {
    #[serde(default)]
    mailbox: String,
    #[serde(default)]
    folder: String,
    #[serde(default)]
    id: String,
    /// Which attachment, from 0.
    #[serde(default, deserialize_with = "opt_i64")]
    index: Option<i64>,
}

fn gone(state: &AppState, lang: &str) -> ApiError {
    ApiError::NotFound(state.i18n.tr(
        lang,
        "The message is not there any more: it was moved or deleted",
        &[],
    ))
}

/// The message's place; only of a mailbox that exists.
async fn existing(
    state: &AppState,
    lang: &str,
    q: &MailQuery,
) -> Result<(Place, Folder), ApiError> {
    let folder = folder(&q.folder)?;
    let known = ferropost_store::mailboxes::usernames(&state.store.pg, None).await?;
    let place = known
        .into_iter()
        .find(|m| *m == q.mailbox)
        .and_then(|m| place(state, m))
        .ok_or_else(|| gone(state, lang))?;
    Ok((place, folder))
}

async fn detail(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiQuery(q): ApiQuery<MailQuery>,
) -> Result<ApiResponse<Shown>, ApiError> {
    let ((mailbox, dir), folder) = existing(&state, &lang, &q).await?;
    let shown = reading(move || received::show(&dir, folder, &q.id))
        .await?
        .map_err(anyhow::Error::from)?
        .ok_or_else(|| gone(&state, &lang))?;
    audit
        .record(
            LogType::Mailboxes,
            &format!("Opened a received mail of {mailbox}: {}", shown.subject),
        )
        .await;
    Ok(ApiResponse::ok(state.i18n.tr(&lang, "Success", &[]), shown))
}

/// `name` for a header, percent-encoded; the console decodes it.
fn encoded(name: &str) -> String {
    name.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

async fn attachment(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiQuery(q): ApiQuery<MailQuery>,
) -> Result<Response, ApiError> {
    let ((mailbox, dir), folder) = existing(&state, &lang, &q).await?;
    let index = usize::try_from(q.index.unwrap_or(0)).unwrap_or(usize::MAX);
    let (name, content) = reading(move || received::attachment(&dir, folder, &q.id, index))
        .await?
        .map_err(anyhow::Error::from)?
        .ok_or_else(|| gone(&state, &lang))?;
    audit
        .record(
            LogType::Mailboxes,
            &format!("Downloaded an attachment of {mailbox}: {name}"),
        )
        .await;
    Ok((
        [
            // Never a type the browser would open itself.
            (CONTENT_TYPE, "application/octet-stream".to_owned()),
            (
                CONTENT_DISPOSITION,
                format!("attachment; filename={}", encoded(&name)),
            ),
        ],
        content,
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::encoded;

    #[test]
    fn header_safe_names() {
        assert_eq!(encoded("bill-1.pdf"), "bill-1.pdf");
        assert_eq!(encoded("a\r\n\"ü.pdf"), "a%0D%0A%22%C3%BC.pdf");
    }
}
