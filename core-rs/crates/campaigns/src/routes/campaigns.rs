//! `/api/batch_mail/task/*`: creating, changing, listing and steering
//! campaigns. Pausing, resuming and the speed act on the sender through the
//! database. Statistics are in `campaign_stats`, the test mail in
//! `campaign_test_mail`.
//!
//! `update` changes only the fields it is given, and rebuilds a campaign's
//! recipients when its tag filter changes before it starts; `speed` works
//! on any campaign.

use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use ferropost_domain::audit::LogType;
use ferropost_domain::campaigns::{
    MAX_EMAILS_PER_HOUR, Task, emails_per_minute, list_progress, status,
};
use ferropost_domain::contacts::is_valid_email;
use ferropost_domain::groups::TagLogic;
use ferropost_domain::paging::Page;
use ferropost_domain::warmup::{PROVIDER_GROUPS, estimated_seconds};
use ferropost_store::campaigns::{
    self as store, Audience, NewTask, NoRecipients, TaskChanges, UpdateRefused,
};
use serde::{Deserialize, Serialize};

use super::campaign_content::{self as content, FileBody};
use super::now;
use crate::audit::Audit;
use crate::body::ApiBody;
use crate::de::{ApiQuery, opt_i64, opt_string, some_i64_list};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/batch_mail/task/list", get(list))
        .route("/api/batch_mail/task/find", get(find))
        .route("/api/batch_mail/task/create", post(create))
        .route("/api/batch_mail/task/update", post(update))
        .route("/api/batch_mail/task/delete", post(delete))
        .route("/api/batch_mail/task/pause", post(pause))
        .route("/api/batch_mail/task/resume", post(resume))
        .route("/api/batch_mail/task/speed", post(speed))
}

pub(super) async fn load(state: &AppState, lang: &str, id: i32) -> Result<Task, ApiError> {
    store::get(&state.store.pg, id)
        .await?
        .ok_or_else(|| ApiError::NotFound(state.i18n.tr(lang, "Task not found: {}", &[&id])))
}

fn no_recipients(state: &AppState, lang: &str, why: NoRecipients, group_id: i32) -> ApiError {
    ApiError::Rejected(match why {
        NoRecipients::EmptyGroup => {
            state
                .i18n
                .tr(lang, "No contacts found in group {}", &[&group_id])
        }
        NoRecipients::NoTagMatch => state.i18n.tr(
            lang,
            "No contacts found matching the tag filter criteria",
            &[],
        ),
        NoRecipients::NoneValid => {
            state
                .i18n
                .tr(lang, "No valid contacts found after filtering", &[])
        }
    })
}

/// Refuses a mail of an automatic series, which is changed with its series.
async fn refuse_series(state: &AppState, lang: &str, id: i32) -> Result<(), ApiError> {
    if ferropost_store::automations::owns(&state.store.pg, id).await? {
        return Err(ApiError::Rejected(state.i18n.tr(
            lang,
            "This mail belongs to an automatic series. Change it there",
            &[],
        )));
    }
    Ok(())
}

fn running(state: &AppState, lang: &str) -> ApiError {
    ApiError::Rejected(state.i18n.tr(
        lang,
        "The task is currently running. Please pause the task first.",
        &[],
    ))
}

// ---- list / find ----------------------------------------------------------

#[derive(Debug, Deserialize)]
struct ListQuery {
    #[serde(default, deserialize_with = "opt_i64")]
    page: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    page_size: Option<i64>,
    #[serde(default, deserialize_with = "opt_string")]
    keyword: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    status: Option<i64>,
}

#[derive(Serialize)]
struct TagInfo {
    id: i32,
    name: String,
    create_time: i32,
}

/// Always empty.
#[derive(Serialize, Default)]
struct GroupInfo {
    id: i32,
    name: String,
    description: String,
    count: i32,
}

/// A campaign in the list.
#[derive(Serialize)]
struct TaskDetail {
    id: i32,
    task_name: String,
    addresser: String,
    subject: String,
    full_name: String,
    recipient_count: i32,
    task_process: i32,
    pause: i32,
    template_id: i32,
    is_record: i32,
    unsubscribe: i32,
    threads: i32,
    /// Most messages per hour; 0 for no limit.
    emails_per_hour: i32,
    track_open: i32,
    track_click: i32,
    start_time: i32,
    create_time: i32,
    update_time: i32,
    remark: String,
    active: i32,
    add_type: i32,
    /// Seconds a warmup campaign still needs; -1 without warmup.
    estimated_time_with_warmup: i64,
    #[serde(rename = "sendsCount")]
    sends_count: i32,
    #[serde(rename = "deliveredCount")]
    delivered_count: i32,
    #[serde(rename = "bouncedCount")]
    bounced_count: i32,
    #[serde(rename = "deferredCount")]
    deferred_count: i32,
    #[serde(rename = "statsUpdateTime")]
    stats_update_time: i32,
    group_id: i32,
    group_name: String,
    tags: Vec<TagInfo>,
    use_tag_filter: i32,
    tag_logic: String,
    groups: GroupInfo,
    sent_count: i32,
    unsent_count: i32,
    progress: i32,
    template_name: String,
    success_count: i32,
    error_count: i32,
    deferred: i32,
}

async fn list(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> Result<ApiResponse<Page<TaskDetail>>, ApiError> {
    let pg = &state.store.pg;
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(10).clamp(1, 1000);
    let status = match q.status {
        None | Some(-1) => None,
        Some(s) => Some(i32::try_from(s).map_err(|_| {
            ApiError::Validation(format!("The status value `{s}` is out of range"))
        })?),
    };
    let (total, mut tasks) = store::list(pg, q.keyword.as_deref(), status, page, page_size).await?;

    let ids: Vec<i32> = tasks.iter().map(|t| t.id).collect();
    let unset: Vec<i32> = tasks
        .iter()
        .filter(|t| t.recipient_count <= 0)
        .map(|t| t.id)
        .collect();
    if !unset.is_empty() {
        let counts = store::repair_recipient_counts(pg, &unset).await?;
        for t in &mut tasks {
            if let Some(n) = counts.get(&t.id) {
                t.recipient_count = *n;
            }
        }
    }
    let group_ids: Vec<i32> = tasks
        .iter()
        .map(|t| t.group_id)
        .filter(|g| *g > 0)
        .collect();
    let template_ids: Vec<i32> = tasks.iter().map(|t| t.template_id).collect();
    let mut tag_ids: Vec<i32> = tasks.iter().flat_map(Task::tag_ids).collect();
    tag_ids.sort_unstable();
    tag_ids.dedup();
    let (groups, templates, tags, warmups) = tokio::try_join!(
        store::group_names(pg, &group_ids),
        store::template_names(pg, &template_ids),
        store::tags(pg, &tag_ids),
        store::warmup_campaigns(pg, &ids),
    )?;

    // Warmup estimates share one set of limits per server IP.
    let mut estimates = std::collections::HashMap::new();
    if !warmups.is_empty()
        && let Some(ip) = crate::edge::server_public_ip(&state).await
    {
        let ip = ip.to_string();
        let now = chrono::Utc::now().timestamp();
        let mut limits = Vec::new();
        for group in PROVIDER_GROUPS {
            limits.push(ferropost_store::warmup::limits(pg, &ip, group, now).await?);
        }
        let unsent = store::unsent_counts(pg, &warmups).await?;
        for id in &warmups {
            let left = unsent.get(id).copied().unwrap_or(0);
            estimates.insert(*id, estimated_seconds(left, limits.iter().copied()));
        }
    }

    let list = tasks
        .into_iter()
        .map(|t| {
            let task_tags = t
                .tag_ids()
                .into_iter()
                .filter_map(|id| tags.iter().find(|(tid, ..)| *tid == id))
                .map(|(id, name, create_time)| TagInfo {
                    id: *id,
                    name: name.clone(),
                    create_time: *create_time,
                })
                .collect();
            TaskDetail {
                estimated_time_with_warmup: estimates.get(&t.id).copied().unwrap_or(-1),
                group_name: groups.get(&t.group_id).cloned().unwrap_or_default(),
                template_name: templates.get(&t.template_id).cloned().unwrap_or_default(),
                tags: task_tags,
                groups: GroupInfo::default(),
                sent_count: t.sends_count,
                unsent_count: (t.recipient_count - t.sends_count).max(0),
                progress: list_progress(t.sends_count, t.recipient_count),
                success_count: t.delivered_count,
                error_count: t.bounced_count + t.deferred_count,
                deferred: t.deferred_count,
                use_tag_filter: 0,
                id: t.id,
                task_name: t.task_name,
                addresser: t.addresser,
                subject: t.subject,
                full_name: t.full_name,
                recipient_count: t.recipient_count,
                task_process: t.task_process,
                pause: t.pause,
                template_id: t.template_id,
                is_record: t.is_record,
                unsubscribe: t.unsubscribe,
                threads: t.threads,
                emails_per_hour: t.emails_per_hour,
                track_open: t.track_open,
                track_click: t.track_click,
                start_time: t.start_time,
                create_time: t.create_time,
                update_time: t.update_time,
                remark: t.remark,
                active: t.active,
                add_type: t.add_type,
                sends_count: t.sends_count,
                delivered_count: t.delivered_count,
                bounced_count: t.bounced_count,
                deferred_count: t.deferred_count,
                stats_update_time: t.stats_update_time,
                group_id: t.group_id,
                tag_logic: t.tag_logic,
            }
        })
        .collect();
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Task list retrieved successfully", &[]),
        Page { total, list },
    ))
}

/// A campaign's stored fields.
#[derive(Serialize)]
struct TaskInfo {
    id: i32,
    task_name: String,
    addresser: String,
    subject: String,
    full_name: String,
    recipient_count: i32,
    task_process: i32,
    pause: i32,
    template_id: i32,
    is_record: i32,
    unsubscribe: i32,
    threads: i32,
    /// Most messages per hour; 0 for no limit.
    emails_per_hour: i32,
    track_open: i32,
    track_click: i32,
    start_time: i32,
    create_time: i32,
    update_time: i32,
    remark: String,
    active: i32,
    #[serde(rename = "addType")]
    add_type: i32,
    #[serde(rename = "sendsCount")]
    sends_count: i32,
    #[serde(rename = "deliveredCount")]
    delivered_count: i32,
    #[serde(rename = "bouncedCount")]
    bounced_count: i32,
    #[serde(rename = "deferredCount")]
    deferred_count: i32,
    #[serde(rename = "statsUpdateTime")]
    stats_update_time: i32,
    group_id: i32,
    tag_ids: Vec<i32>,
    tag_logic: String,
    use_tag_filter: i32,
    reply_to: String,
    more_senders: Vec<String>,
}

impl From<Task> for TaskInfo {
    fn from(t: Task) -> Self {
        Self {
            tag_ids: t.tag_ids(),
            id: t.id,
            task_name: t.task_name,
            addresser: t.addresser,
            subject: t.subject,
            full_name: t.full_name,
            recipient_count: t.recipient_count,
            task_process: t.task_process,
            pause: t.pause,
            template_id: t.template_id,
            is_record: t.is_record,
            unsubscribe: t.unsubscribe,
            threads: t.threads,
            emails_per_hour: t.emails_per_hour,
            track_open: t.track_open,
            track_click: t.track_click,
            start_time: t.start_time,
            create_time: t.create_time,
            update_time: t.update_time,
            remark: t.remark,
            active: t.active,
            add_type: t.add_type,
            sends_count: t.sends_count,
            delivered_count: t.delivered_count,
            bounced_count: t.bounced_count,
            deferred_count: t.deferred_count,
            stats_update_time: t.stats_update_time,
            group_id: t.group_id,
            tag_logic: t.tag_logic,
            use_tag_filter: 0,
            reply_to: t.reply_to,
            more_senders: t.more_senders,
        }
    }
}

#[derive(Debug, Deserialize)]
struct IdQuery {
    #[serde(default, deserialize_with = "opt_i64")]
    id: Option<i64>,
}

#[derive(Serialize)]
struct FoundTask {
    #[serde(flatten)]
    task: TaskInfo,
    /// 1 when the campaign keeps to the warmup limits of the server's IP.
    warmup: i32,
    attachments: Vec<AttachedFile>,
}

/// A file every mail of the campaign carries.
#[derive(Serialize)]
struct AttachedFile {
    id: i64,
    filename: String,
    size: i64,
}

async fn find(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiQuery(q): ApiQuery<IdQuery>,
) -> Result<ApiResponse<FoundTask>, ApiError> {
    let id = validate::id("id", q.id)?;
    let task = load(&state, &lang, id).await?;
    let warmup = store::warmup_campaigns(&state.store.pg, &[id]).await?;
    let files = ferropost_store::campaign_files::list(&state.store.pg, id).await?;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Success", &[]),
        FoundTask {
            task: task.into(),
            warmup: i32::from(!warmup.is_empty()),
            attachments: files
                .into_iter()
                .map(|f| AttachedFile {
                    id: f.id,
                    filename: f.filename,
                    size: f.size,
                })
                .collect(),
        },
    ))
}

// ---- create / update / delete --------------------------------------------

#[derive(Debug, Deserialize, Serialize)]
struct CreateBody {
    #[serde(default, deserialize_with = "opt_string")]
    addresser: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    subject: Option<String>,
    #[serde(default, deserialize_with = "opt_string")]
    full_name: Option<String>,
    #[serde(default, deserialize_with = "opt_i64")]
    template_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    group_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    is_record: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    unsubscribe: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    threads: Option<i64>,
    /// Most messages per hour, evenly spread; 0 for no limit.
    #[serde(default, deserialize_with = "opt_i64")]
    emails_per_hour: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    track_open: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    track_click: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    start_time: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    warmup: Option<i64>,
    #[serde(default, deserialize_with = "opt_string")]
    remark: Option<String>,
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

const FLAG: &[i64] = &[0, 1];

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

pub(super) fn int_field(field: &str, value: i64) -> Result<i32, ApiError> {
    i32::try_from(value)
        .map_err(|_| ApiError::Validation(format!("The {field} value `{value}` is out of range")))
}

/// The most messages a campaign may send per hour; `None` when absent.
fn hourly_limit(value: Option<i64>) -> Result<Option<i32>, ApiError> {
    match value {
        Some(v) if !(0..=MAX_EMAILS_PER_HOUR).contains(&v) => Err(ApiError::Validation(format!(
            "The emails_per_hour value `{v}` must be between 0 and {MAX_EMAILS_PER_HOUR}"
        ))),
        Some(v) => int_field("emails_per_hour", v).map(Some),
        None => Ok(None),
    }
}

/// The warmup of this server's IP, started if needed. Without a known IP
/// there are no limits to keep to, so the campaign is refused.
pub(super) async fn server_warmup(state: &AppState, lang: &str) -> Result<i32, ApiError> {
    let Some(ip) = crate::edge::server_public_ip(state).await else {
        return Err(ApiError::Rejected(state.i18n.tr(
            lang,
            "Warmup needs the server's public IP, which could not be determined. Set FERROPOST_SERVER_IP or try again later.",
            &[],
        )));
    };
    let rec = ferropost_store::warmup::ip_or_start(
        &state.store.pg,
        &ip.to_string(),
        chrono::Utc::now().timestamp(),
    )
    .await?;
    Ok(rec.id)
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
    let addresser = validate::required("addresser", &body.addresser)?;
    let subject = validate::required("subject", &body.subject)?;
    let template_id = validate::id("template_id", body.template_id)?;
    let group_id = body
        .group_id
        .ok_or_else(|| ApiError::Validation("The group_id field is required".to_owned()))?;
    let start_time = body
        .start_time
        .ok_or_else(|| ApiError::Validation("The start_time field is required".to_owned()))?;
    let is_record = validate::optional_one_of("is_record", body.is_record, FLAG, 1)?;
    let unsubscribe = validate::optional_one_of("unsubscribe", body.unsubscribe, FLAG, 1)?;
    let track_open = validate::optional_one_of("track_open", body.track_open, FLAG, 1)?;
    let track_click = validate::optional_one_of("track_click", body.track_click, FLAG, 1)?;
    let warmup = validate::optional_one_of("warmup", body.warmup, FLAG, 0)?;
    let threads = body.threads.unwrap_or(5);
    if threads < 0 {
        return Err(ApiError::Validation(format!(
            "The threads value `{threads}` must be equal or greater than 0"
        )));
    }
    let emails_per_hour = hourly_limit(body.emails_per_hour)?;
    validate::optional_str_in("tag_logic", &body.tag_logic, &["AND", "OR", "NOT"])?;
    let tag_logic = body
        .tag_logic
        .clone()
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "AND".to_owned());
    let tag_ids = tag_ids(body.tag_ids.as_deref().unwrap_or_default())?;
    if group_id <= 0 {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "Must select a contact group",
            &[],
        )));
    }
    let group_id = int_field("group_id", group_id)?;
    let pg = &state.store.pg;
    if ferropost_store::templates::get(pg, template_id)
        .await?
        .is_none()
    {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "Template not found",
            &[],
        )));
    }

    let reply_to = content::reply_to(&body.reply_to)?.unwrap_or_default();
    let more_senders = content::more_senders(&state, &lang, addresser, &body.more_senders)
        .await?
        .unwrap_or_default();
    let files = content::files(&state, &lang, &body.attachments)
        .await?
        .unwrap_or_default();

    let warmup_id = match warmup {
        1 => Some(server_warmup(&state, &lang).await?),
        _ => None,
    };
    let created = store::create(
        pg,
        &NewTask {
            addresser,
            subject,
            full_name: body.full_name.as_deref().unwrap_or_default(),
            template_id,
            is_record: is_record as i32,
            unsubscribe: unsubscribe as i32,
            threads: int_field("threads", threads)?,
            emails_per_hour: emails_per_hour.unwrap_or(0),
            track_open: track_open as i32,
            track_click: track_click as i32,
            start_time: int_field("start_time", start_time)?,
            remark: body.remark.as_deref().unwrap_or_default(),
            tag_logic: &tag_logic,
            reply_to: &reply_to,
            more_senders: &more_senders,
            files: &files,
            warmup_id,
            audience: Audience {
                group_id,
                tag_ids: &tag_ids,
                tag_logic: TagLogic::parse(&tag_logic).unwrap_or(TagLogic::All),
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
    if let Some(v) = body.unsubscribe {
        validate::one_of("unsubscribe", Some(v), FLAG)?;
    }
    if let Some(v) = body.warmup {
        validate::one_of("warmup", Some(v), FLAG)?;
    }
    if let Some(t) = body.threads
        && t < 0
    {
        return Err(ApiError::Validation(format!(
            "The threads value `{t}` must be equal or greater than 0"
        )));
    }
    let emails_per_hour = hourly_limit(body.emails_per_hour)?;
    validate::optional_str_in("tag_logic", &body.tag_logic, &["AND", "OR", "NOT"])?;

    let non_empty = |v: &Option<String>| v.clone().filter(|s| !s.trim().is_empty());
    let mut changes = TaskChanges {
        addresser: non_empty(&body.addresser),
        subject: non_empty(&body.subject),
        full_name: non_empty(&body.full_name),
        remark: non_empty(&body.remark),
        template_id: body
            .template_id
            .filter(|t| *t > 0)
            .map(|t| int_field("template_id", t))
            .transpose()?,
        unsubscribe: body.unsubscribe.map(|v| v as i32),
        threads: body.threads.map(|t| int_field("threads", t)).transpose()?,
        emails_per_hour,
        start_time: body
            .start_time
            .filter(|t| *t > 0)
            .map(|t| int_field("start_time", t))
            .transpose()?,
        tag_ids: body.tag_ids.as_deref().map(tag_ids).transpose()?,
        tag_logic: non_empty(&body.tag_logic),
        reply_to: content::reply_to(&body.reply_to)?,
        more_senders: content::more_senders(
            &state,
            &lang,
            body.addresser.as_deref().unwrap_or(&task.addresser),
            &body.more_senders,
        )
        .await?,
        files: content::files(&state, &lang, &body.attachments).await?,
        warmup_id: None,
    };
    let nothing = changes.addresser.is_none()
        && changes.subject.is_none()
        && changes.full_name.is_none()
        && changes.remark.is_none()
        && changes.template_id.is_none()
        && changes.unsubscribe.is_none()
        && changes.threads.is_none()
        && changes.emails_per_hour.is_none()
        && changes.start_time.is_none()
        && changes.tag_ids.is_none()
        && changes.tag_logic.is_none()
        && changes.reply_to.is_none()
        && changes.more_senders.is_none()
        && changes.files.is_none()
        && body.warmup.is_none();
    if nothing {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "No valid update fields",
            &[],
        )));
    }
    if let Some(template_id) = changes.template_id
        && ferropost_store::templates::get(pg, template_id)
            .await?
            .is_none()
    {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "Template not found",
            &[],
        )));
    }
    changes.warmup_id = match body.warmup {
        Some(1) => Some(server_warmup(&state, &lang).await?),
        other => other.map(|_| 0),
    };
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
    let task = load(&state, &lang, id).await?;
    refuse_series(&state, &lang, id).await?;
    store::delete(&state.store.pg, id).await?;
    let info = TaskInfo::from(task);
    audit
        .record_with(
            LogType::Task,
            &format!("Delete task :{} successfully", info.subject),
            &info,
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Task deleted successfully", &[]),
        (),
    ))
}

// ---- pause / resume / speed ----------------------------------------------

#[derive(Debug, Deserialize)]
struct TaskBody {
    #[serde(default, deserialize_with = "opt_i64")]
    task_id: Option<i64>,
    #[serde(default, deserialize_with = "opt_i64")]
    threads: Option<i64>,
}

fn state_text(task_process: i32) -> &'static str {
    match task_process {
        status::NOT_STARTED => "not started",
        status::COMPLETED => "already completed",
        _ => "in unknown state",
    }
}

async fn pause(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<TaskBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let id = validate::id("task_id", body.task_id)?;
    let task = load(&state, &lang, id).await?;
    refuse_series(&state, &lang, id).await?;
    if task.pause == 1 {
        return Ok(ApiResponse::ok(
            state.i18n.tr(&lang, "Task is already paused", &[]),
            (),
        ));
    }
    if task.task_process != status::RUNNING {
        let why = state.i18n.tr(&lang, state_text(task.task_process), &[]);
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "Cannot pause task because it is {}",
            &[&why],
        )));
    }
    store::set_paused(&state.store.pg, id, true).await?;
    let info = TaskInfo::from(task);
    audit
        .record_with(
            LogType::Task,
            &format!("Pause Task :{} successfully", info.subject),
            &info,
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Task paused successfully", &[]),
        (),
    ))
}

async fn resume(
    State(state): State<AppState>,
    Lang(lang): Lang,
    audit: Audit,
    ApiBody(body): ApiBody<TaskBody>,
) -> Result<ApiResponse<()>, ApiError> {
    let id = validate::id("task_id", body.task_id)?;
    let task = load(&state, &lang, id).await?;
    refuse_series(&state, &lang, id).await?;
    if task.task_process != status::RUNNING && task.task_process != status::PAUSED {
        let why = state.i18n.tr(&lang, state_text(task.task_process), &[]);
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "Cannot resume task because it is {}",
            &[&why],
        )));
    }
    if task.pause == 0 {
        return Ok(ApiResponse::ok(
            state.i18n.tr(&lang, "Task is already running", &[]),
            (),
        ));
    }
    // The sender picks the campaign up within seconds.
    store::set_paused(&state.store.pg, id, false).await?;
    let info = TaskInfo::from(task);
    audit
        .record_with(
            LogType::Task,
            &format!("Resumed Task :{} successfully", info.subject),
            &info,
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Task resumed successfully", &[]),
        (),
    ))
}

#[derive(Serialize)]
struct Speed {
    task_id: i32,
    threads: i32,
    emails_per_minute: i64,
}

async fn speed(
    State(state): State<AppState>,
    Lang(lang): Lang,
    ApiBody(body): ApiBody<TaskBody>,
) -> Result<ApiResponse<Speed>, ApiError> {
    let id = validate::id("task_id", body.task_id)?;
    let threads = body
        .threads
        .ok_or_else(|| ApiError::Validation("The threads field is required".to_owned()))?;
    if threads <= 0 {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "Threads must be greater than zero",
            &[],
        )));
    }
    if threads > 100 {
        return Err(ApiError::Rejected(state.i18n.tr(
            &lang,
            "Threads cannot exceed 100",
            &[],
        )));
    }
    let threads = threads as i32;
    load(&state, &lang, id).await?;
    // The sender reads the new value before its next batch.
    store::set_threads(&state.store.pg, id, threads).await?;
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Task sending speed updated successfully", &[]),
        Speed {
            task_id: id,
            threads,
            emails_per_minute: emails_per_minute(threads),
        },
    ))
}
