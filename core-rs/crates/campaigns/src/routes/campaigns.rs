//! `/api/batch_mail/task/*`: deleting and steering campaigns. Pausing,
//! resuming and the speed act on the sender through the database; `speed`
//! works on any campaign.
//!
//! The list is in `campaign_list`, creating and changing in `campaign_edit`,
//! statistics in `campaign_stats`, the test mail in `campaign_test_mail`.

use axum::Router;
use axum::extract::State;
use axum::routing::post;
use ferropost_domain::audit::LogType;
use ferropost_domain::campaigns::{Task, emails_per_minute, status};
use ferropost_store::campaigns as store;
use serde::{Deserialize, Serialize};

use crate::audit::Audit;
use crate::body::ApiBody;
use crate::de::opt_i64;
use crate::envelope::{ApiError, ApiResponse};
use crate::lang::Lang;
use crate::state::AppState;
use crate::validate;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/batch_mail/task/delete", post(delete))
        .route("/api/batch_mail/task/pause", post(pause))
        .route("/api/batch_mail/task/resume", post(resume))
        .route("/api/batch_mail/task/speed", post(speed))
}

/// A campaign's stored fields.
#[derive(Serialize)]
pub(super) struct TaskInfo {
    #[serde(flatten)]
    task: Task,
    tag_ids: Vec<i32>,
}

impl From<Task> for TaskInfo {
    fn from(task: Task) -> Self {
        Self {
            tag_ids: task.tag_ids(),
            task,
        }
    }
}

pub(super) async fn load(state: &AppState, lang: &str, id: i32) -> Result<Task, ApiError> {
    store::get(&state.store.pg, id)
        .await?
        .ok_or_else(|| ApiError::NotFound(state.i18n.tr(lang, "Task not found: {}", &[&id])))
}

/// Refuses a mail of an automatic series, which is changed with its series.
pub(super) async fn refuse_series(state: &AppState, lang: &str, id: i32) -> Result<(), ApiError> {
    if ferropost_store::automations::owns(&state.store.pg, id).await? {
        return Err(ApiError::Rejected(state.i18n.tr(
            lang,
            "This mail belongs to an automatic series. Change it there",
            &[],
        )));
    }
    Ok(())
}

pub(super) fn running(state: &AppState, lang: &str) -> ApiError {
    ApiError::Rejected(state.i18n.tr(
        lang,
        "The task is currently running. Please pause the task first.",
        &[],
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
            &format!("Delete task :{} successfully", info.task.subject),
            &info,
        )
        .await;
    Ok(ApiResponse::ok(
        state.i18n.tr(&lang, "Task deleted successfully", &[]),
        (),
    ))
}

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
            &format!("Pause Task :{} successfully", info.task.subject),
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
            &format!("Resumed Task :{} successfully", info.task.subject),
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
