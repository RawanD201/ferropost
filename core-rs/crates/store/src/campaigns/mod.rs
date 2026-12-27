//! Campaigns (`email_tasks`).

mod edit;
mod queue;
mod results;
mod warmup;

use std::collections::HashMap;

use anyhow::Result;
use ferropost_domain::campaigns::{Task, status};
use ferropost_domain::paging::PageRequest;
use sqlx::PgPool;

pub use edit::{Audience, NewTask, NoRecipients, TaskChanges, UpdateRefused, create, update};
pub use queue::{
    Remaining, SenderLock, claim, complete, contacts_for, due, last_sent, mailable, mark_failed,
    mark_sent, postpone, postpone_all, release, release_all_claims, release_task, remaining, skip,
    start, unsent_counts,
};
pub use results::{
    DeliveryLog, LogFilter, RESULT_FILTERS, RecipientResult, deliveries_by_domain, delivery_log,
    recipient_results, refresh_stats,
};
pub(crate) use warmup::{associate_warmup, dissociate_warmup};
pub use warmup::{warmup_campaigns, warmup_ip};

use crate::like_contains;
use crate::sql::sql;

const COLUMNS: &str = "id, task_name, addresser, COALESCE(subject, '') AS subject,
    COALESCE(full_name, '') AS full_name, recipient_count, task_process::int AS task_process,
    pause::int AS pause, template_id, is_record::int AS is_record,
    unsubscribe::int AS unsubscribe, threads, emails_per_hour, track_open::int AS track_open,
    track_click::int AS track_click, start_time, create_time, update_time,
    COALESCE(remark, '') AS remark, active::int AS active, add_type::int AS add_type,
    sends_count, delivered_count, bounced_count, deferred_count, stats_update_time, group_id,
    COALESCE(tag_ids, '') AS tag_ids, COALESCE(tag_logic, '') AS tag_logic,
    reply_to, more_senders";

pub async fn get(pg: &PgPool, id: i32) -> Result<Option<Task>> {
    Ok(sqlx::query_as(sql!(
        "SELECT {COLUMNS} FROM email_tasks WHERE id = $1",
        COLUMNS
    ))
    .bind(id)
    .fetch_optional(pg)
    .await?)
}

/// A page of campaigns, newest first, without the mails of automatic
/// series. The keyword matches the name or the subject.
pub async fn list(
    pg: &PgPool,
    keyword: Option<&str>,
    status: Option<i32>,
    page: i64,
    page_size: i64,
) -> Result<(i64, Vec<Task>)> {
    let pattern = keyword.map(like_contains);
    let filter = "($1::text IS NULL OR task_name LIKE $1 OR subject LIKE $1)
        AND ($2::int IS NULL OR task_process = $2) AND add_type <> 2";
    let total: i64 = sqlx::query_scalar(sql!(
        "SELECT COUNT(*) FROM email_tasks WHERE {filter}",
        filter
    ))
    .bind(&pattern)
    .bind(status)
    .fetch_one(pg)
    .await?;
    let tasks = sqlx::query_as(sql!(
        "SELECT {COLUMNS} FROM email_tasks WHERE {filter}
          ORDER BY create_time DESC, id DESC LIMIT $3 OFFSET $4",
        COLUMNS,
        filter
    ))
    .bind(&pattern)
    .bind(status)
    .bind(page_size)
    .bind(PageRequest::new(page, page_size).offset)
    .fetch_all(pg)
    .await?;
    Ok((total, tasks))
}

/// Counts the recipient rows of these campaigns, whose stored count is
/// unset, and stores the counts. Returns them per campaign.
pub async fn repair_recipient_counts(pg: &PgPool, ids: &[i32]) -> Result<HashMap<i32, i32>> {
    let rows: Vec<(i32, i32)> = sqlx::query_as(
        "WITH c AS (SELECT task_id, COUNT(*)::int AS n FROM recipient_info
                     WHERE task_id = ANY($1) AND is_sent IS DISTINCT FROM 4 GROUP BY task_id)
         UPDATE email_tasks t SET recipient_count = c.n FROM c
          WHERE t.id = c.task_id RETURNING t.id, c.n",
    )
    .bind(ids)
    .fetch_all(pg)
    .await?;
    Ok(rows.into_iter().collect())
}

pub async fn group_names(pg: &PgPool, ids: &[i32]) -> Result<HashMap<i32, String>> {
    let rows: Vec<(i32, String)> =
        sqlx::query_as("SELECT id, name FROM bm_contact_groups WHERE id = ANY($1)")
            .bind(ids)
            .fetch_all(pg)
            .await?;
    Ok(rows.into_iter().collect())
}

pub async fn template_names(pg: &PgPool, ids: &[i32]) -> Result<HashMap<i32, String>> {
    let rows: Vec<(i32, String)> = sqlx::query_as(
        "SELECT id, COALESCE(temp_name, '') FROM email_templates WHERE id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(pg)
    .await?;
    Ok(rows.into_iter().collect())
}

/// `(id, name, create_time)` of tags.
pub async fn tags(pg: &PgPool, ids: &[i32]) -> Result<Vec<(i32, String, i32)>> {
    Ok(
        sqlx::query_as("SELECT id, name, create_time FROM bm_tags WHERE id = ANY($1) ORDER BY id")
            .bind(ids)
            .fetch_all(pg)
            .await?,
    )
}

/// Deletes a campaign (its queue goes with it) and returns its subject.
pub async fn delete(pg: &PgPool, id: i32) -> Result<Option<String>> {
    let mut tx = pg.begin().await?;
    let subject: Option<Option<String>> =
        sqlx::query_scalar("DELETE FROM email_tasks WHERE id = $1 RETURNING subject")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    sqlx::query("DELETE FROM bm_campaign_warmup WHERE task_id = $1")
        .bind(i64::from(id))
        .execute(&mut *tx)
        .await?;
    // The foreign key cascades too; this keeps the queue clean without it.
    sqlx::query("DELETE FROM recipient_info WHERE task_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(subject.map(Option::unwrap_or_default))
}

/// Pauses (`task_process` 3) or resumes (1) a campaign. The sender checks
/// the flag before every batch it claims.
pub async fn set_paused(pg: &PgPool, id: i32, paused: bool) -> Result<()> {
    sqlx::query("UPDATE email_tasks SET pause = $2, task_process = $3 WHERE id = $1")
        .bind(id)
        .bind(i16::from(paused))
        .bind(
            (if paused {
                status::PAUSED
            } else {
                status::RUNNING
            }) as i16,
        )
        .execute(pg)
        .await?;
    Ok(())
}

pub async fn set_threads(pg: &PgPool, id: i32, threads: i32) -> Result<()> {
    sqlx::query("UPDATE email_tasks SET threads = $2 WHERE id = $1")
        .bind(id)
        .bind(threads)
        .execute(pg)
        .await?;
    Ok(())
}

/// Takes a campaign out of sending (missing template or sender mailbox,
/// repeated failures): the console shows it paused. The mail of an automatic
/// series pauses the whole series, which keeps the reason: `why`, with
/// `about` for its `{}`.
pub async fn halt(pg: &PgPool, id: i32, why: &str, about: &str) -> Result<()> {
    set_paused(pg, id, true).await?;
    crate::automations::halt(pg, id, why, about).await
}
