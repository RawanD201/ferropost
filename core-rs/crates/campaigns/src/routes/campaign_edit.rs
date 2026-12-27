//! `/api/batch_mail/task/create` and `update`.
//!
//! `update` changes only the fields it is given, and rebuilds a campaign's
//! recipients when its tag filter changes before it starts.

use axum::Router;
use axum::extract::State;
use axum::routing::post;
use ferropost_domain::audit::LogType;
use ferropost_domain::campaigns::MAX_EMAILS_PER_HOUR;
use ferropost_domain::clock;
use ferropost_domain::contacts::is_valid_email;
use ferropost_domain::groups::TagLogic;
use ferropost_store::campaigns::{
    self as store, Audience, NewTask, NoRecipients, TaskChanges, UpdateRefused,
};
use serde::{Deserialize, Serialize};

use super::campaign_content::{self as content, FileBody};
use super::campaigns::{refuse_series, running};
use super::now;
use crate::audit::Audit;
use crate::body::ApiBody;
use crate::de::{opt_i64, opt_string, some_i64_list};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/batch_mail/task/create", post(create))
        .route("/api/batch_mail/task/update", post(update))
}

const FLAG: &[i64] = &[0, 1];

/// What can be set when a campaign is made and changed afterwards.
#[derive(Debug, Deserialize, Serialize)]
struct Fields {
    #[serde(default, deserialize_with = "opt_string")]
    addresser: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    subject: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    full_name: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    remark: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    template_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    unsubscribe: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    warmup: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    threads: Option<i64>,
    /// Most messages per hour, evenly spread; 0 for no limit.
    #[serde(default, deserialize_with = "opt_i64")]
    emails_per_hour: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    start_time: Option<i64>,
    #[serde(default, deserialize_with = "some_i64_list")]
    tag_ids: Option<Vec<i64>>,
    #[serde(default, deserialize_with = "opt_string")]
    tag_logic: Option<String>,
    /// Where replies go; empty: to the sender.
    #[serde(default)]
    reply_to: Option<String>,
    /// Mailboxes that send in turn with `addresser`.
    #[serde(default)]
    more_senders: Option<Vec<String>>,
    /// At most 10 files, 5 MB together. Changing a campaign keeps the files
    /// named by their `id`.
    #[serde(default, skip_serializing)]
    attachments: Option<Vec<FileBody>>,
}

impl Fields {
    /// The fields to store, each checked; what is absent or empty is `None`.
    /// `addresser` is the campaign's mailbox if this names none.
    async fn checked(
        &self,
        state: &AppState,
        lang: &str,
        addresser: &str,
    ) -> Result<TaskChanges, ApiError> {
        for (field, value) in [("unsubscribe", self.unsubscribe), ("warmup", self.warmup)] {
            validate::optional_one_of(field, value, FLAG, 0)?;
        }
        validate::optional_str_in("tag_logic", &self.tag_logic, &["AND", "OR", "NOT"])?;
        let text = |v: &Option<String>| v.clone().filter(|s| !s.trim().is_empty());
        let number = |field, v: Option<i64>| v.map(|v| validate::int(field, v)).transpose();
        let mut fields = TaskChanges {
            addresser: text(&self.addresser),
            subject: text(&self.subject),
            full_name: text(&self.full_name),
            remark: text(&self.remark),
            template_id: number("template_id", self.template_id.filter(|t| *t > 0))?,
            unsubscribe: number("unsubscribe", self.unsubscribe)?,
            threads: threads(self.threads)?,
            emails_per_hour: hourly_limit(self.emails_per_hour)?,
            start_time: number("start_time", self.start_time.filter(|t| *t > 0))?,
            tag_ids: self.tag_ids.as_deref().map(tag_ids).transpose()?,
            tag_logic: text(&self.tag_logic),
            reply_to: content::reply_to(&self.reply_to)?,
            more_senders: None,
            files: None,
            warmup_id: None,
        };
        if let Some(id) = fields.template_id
            && ferropost_store::templates::get(&state.store.pg, id)
                .await?
                .is_none()
        {
            return Err(rejected(state, lang, "Template not found"));
        }
        let addresser = self.addresser.as_deref().unwrap_or(addresser);
        fields.more_senders =
            content::more_senders(state, lang, addresser, &self.more_senders).await?;
        fields.files = content::files(state, lang, &self.attachments).await?;
        fields.warmup_id = match self.warmup {
            Some(1) => Some(server_warmup(state, lang).await?),
            other => other.map(|_| 0),
        };
        Ok(fields)
    }
}

fn rejected(state: &AppState, lang: &str, why: &str) -> ApiError {
    ApiError::Rejected(state.i18n.tr(lang, why, &[]))
}

fn threads(value: Option<i64>) -> Result<Option<i32>, ApiError> {
    match value {
        Some(v) if v < 0 => Err(ApiError::Validation(format!(
            "The threads value `{v}` must be equal or greater than 0"
        ))),
        Some(v) => validate::int("threads", v).map(Some),
        None => Ok(None),
    }
}

/// The most messages a campaign may send per hour; `None` when absent.
fn hourly_limit(value: Option<i64>) -> Result<Option<i32>, ApiError> {
    match value {
        Some(v) if !(0..=MAX_EMAILS_PER_HOUR).contains(&v) => Err(ApiError::Validation(format!(
            "The emails_per_hour value `{v}` must be between 0 and {MAX_EMAILS_PER_HOUR}"
        ))),
        Some(v) => validate::int("emails_per_hour", v).map(Some),
        None => Ok(None),
    }
}

fn tag_ids(values: &[i64]) -> Result<Vec<i32>, ApiError> {
    let mut ids = Vec::new();
    for v in values {
        let id = validate::id("tag_ids", Some(*v))?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// The warmup of this server's IP, started if needed. Without a known IP
/// there are no limits to keep to, so the campaign is refused.
pub(super) async fn server_warmup(state: &AppState, lang: &str) -> Result<i32, ApiError> {
    let Some(ip) = crate::edge::server_public_ip(state).await else {
        return Err(rejected(
            state,
            lang,
            "Warmup needs the server's public IP, which could not be determined. Set FERROPOST_SERVER_IP or try again later.",
        ));
    };
    let rec = ferropost_store::warmup::ip_or_start(&state.store.pg, &ip.to_string(), clock::now())
        .await?;
    Ok(rec.id)
}

fn no_recipients(state: &AppState, lang: &str, why: NoRecipients, group_id: i32) -> ApiError {
    match why {
        NoRecipients::EmptyGroup => ApiError::Rejected(state.i18n.tr(
            lang,
            "No contacts found in group {}",
            &[&group_id],
        )),
        NoRecipients::NoTagMatch => rejected(
            state,
            lang,
            "No contacts found matching the tag filter criteria",
        ),
        NoRecipients::NoneValid => rejected(state, lang, "No valid contacts found after filtering"),
    }
}

#[derive(Debug, Deserialize, Serialize)]
struct CreateBody {
    #[serde(flatten)]
    fields: Fields,
    #[serde(default, deserialize_with = "opt_i64")]
    group_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    is_record: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    track_open: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    track_click: Option<i64>,
}

#[derive(Serialize)]
struct Created {
    id: i32,
}

async fn create(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<CreateBody>,
) -> Result<ApiResponse<Created>, ApiError> {
    let addresser = validate::required("addresser", &body.fields.addresser)?;
    let subject = validate::required("subject", &body.fields.subject)?;
    let template_id = validate::id("template_id", body.fields.template_id)?;
    let group_id = body
        .group_id
        .ok_or_else(|| ApiError::Validation("The group_id field is required".to_owned()))?;
    if body.fields.start_time.is_none() {
        return Err(ApiError::Validation(
            "The start_time field is required".to_owned(),
        ));
    }
    let is_record = validate::optional_one_of("is_record", body.is_record, FLAG, 1)?;
    let track_open = validate::optional_one_of("track_open", body.track_open, FLAG, 1)?;
    let track_click = validate::optional_one_of("track_click", body.track_click, FLAG, 1)?;
    if group_id <= 0 {
        return Err(rejected(&state, &lang, "Must select a contact group"));
    }
    let group_id = validate::int("group_id", group_id)?;

    let fields = body.fields.checked(&state, &lang, addresser).await?;
    let tag_logic = fields.tag_logic.as_deref().unwrap_or("AND");
    let created = store::create(
        &state.store.pg,
        &NewTask {
            addresser,
            subject,
            full_name: fields.full_name.as_deref().unwrap_or_default(),
            template_id,
            is_record: is_record as i32,
            unsubscribe: fields.unsubscribe.unwrap_or(1),
            threads: fields.threads.unwrap_or(5),
            emails_per_hour: fields.emails_per_hour.unwrap_or(0),
            track_open: track_open as i32,
            track_click: track_click as i32,
            start_time: fields.start_time.unwrap_or(0),
            remark: fields.remark.as_deref().unwrap_or_default(),
            tag_logic,
            reply_to: fields.reply_to.as_deref().unwrap_or_default(),
            more_senders: fields.more_senders.as_deref().unwrap_or_default(),
            files: fields.files.as_deref().unwrap_or_default(),
            warmup_id: fields.warmup_id.filter(|id| *id > 0),
            audience: Audience {
                group_id,
                tag_ids: fields.tag_ids.as_deref().unwrap_or_default(),
                tag_logic: TagLogic::parse(tag_logic).unwrap_or(TagLogic::All),
            },
            now: now(),
        },
        is_valid_email,
    )
    .await?;
    let id = created.map_err(|why| no_recipients(&state, &lang, why, group_id))?;
    audit
        .record_with(
            LogType::Task,
            &format!("Create task :{subject} successfully"),
            &body,
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Task created successfully", &[]),
        Created { id },
    ))
}

#[derive(Debug, Deserialize, Serialize)]
struct UpdateBody {
    #[serde(default, deserialize_with = "opt_i64")]
    task_id: Option<i64>,
    #[serde(flatten)]
    fields: Fields,
}

async fn update(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<UpdateBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let id = validate::id("task_id", body.task_id)?;
    let pg = &state.store.pg;
    let task = store::get(pg, id)
        .await?
        .ok_or_else(|| ApiError::NotFound(state.i18n.tr(&lang, "The task does not exist.", &[])))?;
    refuse_series(&state, &lang, id).await?;
    if task.is_running() {
        return Err(running(&state, &lang));
    }
    let changes = body.fields.checked(&state, &lang, &task.addresser).await?;
    if changes == TaskChanges::default() {
        return Err(rejected(&state, &lang, "No valid update fields"));
    }
    store::update(pg, &task, &changes, is_valid_email, now())
        .await?
        .map_err(|why| match why {
            UpdateRefused::Running => running(&state, &lang),
            UpdateRefused::NoRecipients(why) => no_recipients(&state, &lang, why, task.group_id),
        })?;

    let subject = changes.subject.as_deref().unwrap_or(&task.subject);
    audit
        .record_with(
            LogType::Task,
            &format!("Update Task Info :{subject} successfully"),
            &body,
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Task update successful", &[]),
        (),
    ))
}
