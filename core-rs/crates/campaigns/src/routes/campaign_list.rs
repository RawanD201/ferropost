//! `/api/batch_mail/task/list` and `find`: the campaigns and what is known
//! about them. Statistics are in `campaign_stats`.

use std::collections::HashMap;

use axum::Router;
use axum::extract::State;
use axum::routing::get;
use ferropost_domain::campaigns::{Task, list_progress};
use ferropost_domain::clock;
use ferropost_domain::paging::Page;
use ferropost_domain::warmup::{PROVIDER_GROUPS, estimated_seconds};
use ferropost_store::PgPool;
use ferropost_store::campaigns as store;
use serde::{Deserialize, Serialize};

use super::campaigns::{TaskInfo, load};
use crate::de::{ApiQuery, opt_i64, opt_string};
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/batch_mail/task/list", get(list))
        .route("/api/batch_mail/task/find", get(find))
}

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

/// A campaign in the list.
#[derive(Serialize)]
struct TaskDetail {
    #[serde(flatten)]
    task: Task,
    /// Seconds a warmup campaign still needs; -1 without warmup.
    estimated_time_with_warmup: i64,
    group_name: String,
    template_name: String,
    tags: Vec<TagInfo>,
    sent_count: i32,
    unsent_count: i32,
    /// Percent.
    progress: i32,
    success_count: i32,
    /// Bounced or still deferred.
    error_count: i32,
}

/// The names the campaigns of one page need, and the time they still take.
struct About {
    groups: HashMap<i32, String>,
    templates: HashMap<i32, String>,
    /// `(id, name, create_time)`
    tags: Vec<(i32, String, i32)>,
    estimates: HashMap<i32, i64>,
}

impl About {
    async fn of(state: &AppState, tasks: &[Task]) -> Result<Self, ApiError> {
        let pg = &state.store.pg;
        let ids: Vec<i32> = tasks.iter().map(|t| t.id).collect();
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
        Ok(Self {
            groups,
            templates,
            tags,
            estimates: estimates(state, &warmups).await?,
        })
    }

    fn describe(&self, task: Task) -> TaskDetail {
        let tags = task
            .tag_ids()
            .into_iter()
            .filter_map(|id| self.tags.iter().find(|(tag, ..)| *tag == id))
            .map(|(id, name, create_time)| TagInfo {
                id: *id,
                name: name.clone(),
                create_time: *create_time,
            })
            .collect();
        let name = |names: &HashMap<i32, String>, id| names.get(&id).cloned().unwrap_or_default();
        TaskDetail {
            estimated_time_with_warmup: self.estimates.get(&task.id).copied().unwrap_or(-1),
            group_name: name(&self.groups, task.group_id),
            template_name: name(&self.templates, task.template_id),
            tags,
            sent_count: task.sends_count,
            unsent_count: (task.recipient_count - task.sends_count).max(0),
            progress: list_progress(task.sends_count, task.recipient_count),
            success_count: task.delivered_count,
            error_count: task.bounced_count + task.deferred_count,
            task,
        }
    }
}

/// Seconds each warmup campaign still needs. They share one set of limits,
/// those of the server's IP; none are known without one.
async fn estimates(state: &AppState, warmups: &[i32]) -> Result<HashMap<i32, i64>, ApiError> {
    if warmups.is_empty() {
        return Ok(HashMap::new());
    }
    let Some(ip) = crate::edge::server_public_ip(state).await else {
        return Ok(HashMap::new());
    };
    let (pg, ip, now) = (&state.store.pg, ip.to_string(), clock::now());
    let mut limits = Vec::new();
    for group in PROVIDER_GROUPS {
        limits.push(ferropost_store::warmup::limits(pg, &ip, group, now).await?);
    }
    let unsent = store::unsent_counts(pg, warmups).await?;
    Ok(warmups
        .iter()
        .map(|id| {
            let left = unsent.get(id).copied().unwrap_or(0);
            (*id, estimated_seconds(left, limits.iter().copied()))
        })
        .collect())
}

/// Counts the recipients of the campaigns whose count is not stored.
async fn count_recipients(pg: &PgPool, tasks: &mut [Task]) -> Result<(), ApiError> {
    let unset: Vec<i32> = tasks
        .iter()
        .filter(|t| t.recipient_count <= 0)
        .map(|t| t.id)
        .collect();
    if unset.is_empty() {
        return Ok(());
    }
    let counts = store::repair_recipient_counts(pg, &unset).await?;
    for task in tasks {
        if let Some(count) = counts.get(&task.id) {
            task.recipient_count = *count;
        }
    }
    Ok(())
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
        Some(s) => Some(validate::int("status", s)?),
    };
    let (total, mut tasks) = store::list(pg, q.keyword.as_deref(), status, page, page_size).await?;
    count_recipients(pg, &mut tasks).await?;
    let about = About::of(&state, &tasks).await?;
    let list = tasks.into_iter().map(|t| about.describe(t)).collect();
    Ok(ApiResponse::ok(
        state
            .i18n
            .tr(&lang, "Task list retrieved successfully", &[]),
        Page { total, list },
    ))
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
