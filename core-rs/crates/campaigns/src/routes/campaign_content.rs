//! What a campaign's mail carries besides its template: the reply address,
//! more senders and files. Checks shared by the campaign and test mail
//! routes.

use ferropost_domain::campaigns::{MAX_CAMPAIGN_FILES, MAX_MORE_SENDERS};
use ferropost_domain::contacts::is_valid_email;
use ferropost_domain::send_api::{Attachment, Content};
use serde::Deserialize;

use crate::de::{opt_i64, opt_string};
use crate::envelope::ApiError;
use crate::state::AppState;

/// A file to attach: a new one, or the `id` of one a campaign already has.
#[derive(Debug, Deserialize)]
pub struct FileBody {
    #[serde(default, deserialize_with = "opt_i64")]
    id: Option<i64>,
    #[serde(default)]
    filename: String,
    /// The file in base64.
    #[serde(default)]
    content: String,
    /// Found from the file name when left out.
    #[serde(default, deserialize_with = "opt_string")]
    content_type: Option<String>,
}

fn rejected(state: &AppState, lang: &str, why: &str) -> ApiError {
    ApiError::Rejected(state.i18n.tr(lang, why, &[]))
}

/// The files with their content; `None` when the request does not mention
/// them.
pub async fn files(
    state: &AppState,
    lang: &str,
    given: &Option<Vec<FileBody>>,
) -> Result<Option<Vec<Attachment>>, ApiError> {
    let Some(given) = given else {
        return Ok(None);
    };
    let mut files = Vec::new();
    // One more than allowed is enough to refuse them.
    for file in given.iter().take(11) {
        files.push(match file.id {
            Some(id) => ferropost_store::campaign_files::get(&state.store.pg, id)
                .await?
                .ok_or_else(|| {
                    rejected(
                        state,
                        lang,
                        "An attached file no longer exists. Attach it again",
                    )
                })?,
            None => Attachment::new(&file.filename, &file.content, file.content_type.as_deref())
                .map_err(|why| rejected(state, lang, why))?,
        });
    }
    let mut content = Content::default();
    content
        .attach(files)
        .map_err(|why| rejected(state, lang, why))?;
    if content.attached() > MAX_CAMPAIGN_FILES {
        return Err(rejected(
            state,
            lang,
            "The files of a campaign must not be larger than 5 MB together",
        ));
    }
    Ok(Some(content.attachments.to_vec()))
}

/// The reply address; empty for replies to the sender.
pub fn reply_to(given: &Option<String>) -> Result<Option<String>, ApiError> {
    let Some(address) = given.as_deref().map(str::trim) else {
        return Ok(None);
    };
    if !address.is_empty() && !is_valid_email(address) {
        return Err(ApiError::Validation(format!(
            "The reply_to value `{address}` is not a valid email address"
        )));
    }
    Ok(Some(address.to_owned()))
}

/// The mailboxes that send in turn with `addresser`, each of which this
/// server must be able to send as.
pub async fn more_senders(
    state: &AppState,
    lang: &str,
    addresser: &str,
    given: &Option<Vec<String>>,
) -> Result<Option<Vec<String>>, ApiError> {
    let Some(given) = given else {
        return Ok(None);
    };
    let mut senders: Vec<String> = Vec::new();
    for sender in given.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if sender != addresser && !senders.iter().any(|s| s == sender) {
            senders.push(sender.to_owned());
        }
    }
    if senders.len() > MAX_MORE_SENDERS {
        return Err(ApiError::Validation(format!(
            "A campaign can have at most {MAX_MORE_SENDERS} more senders"
        )));
    }
    for sender in &senders {
        if ferropost_store::mailboxes::encoded_password(&state.store.pg, sender)
            .await?
            .is_none()
        {
            return Err(ApiError::Rejected(state.i18n.tr(
                lang,
                "{} is not a mailbox this server can send from",
                &[sender],
            )));
        }
    }
    Ok(Some(senders))
}
