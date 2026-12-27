//! Creating and changing a campaign, with whom it goes to.

use anyhow::Result;
use ferropost_domain::campaigns::{Task, format_tag_ids, status};
use ferropost_domain::groups::TagLogic;
use ferropost_domain::send_api::Attachment;
use sqlx::{PgPool, Postgres, Transaction};

use super::warmup::{associate_warmup, dissociate_warmup};
use crate::sql::sql;

/// Who a campaign for `group_id` (optionally narrowed by tags) goes to.
#[derive(Debug, Clone)]
pub struct Audience<'a> {
    pub group_id: i32,
    pub tag_ids: &'a [i32],
    pub tag_logic: TagLogic,
}

/// Confirmed, subscribed contacts of the audience, oldest first, with
/// whether the address bounced repeatedly (`abnormal_recipient`). Addresses
/// compare without case: `Bob@x.com` and `bob@x.com` get one mail, and none
/// when either is blocked or has unsubscribed from the group.
///
/// Reads the group once: joined with itself, the database compared everyone
/// with everyone while it had no statistics yet, right after an import.
async fn audience(
    tx: &mut Transaction<'_, Postgres>,
    a: &Audience<'_>,
) -> Result<Vec<(String, bool)>> {
    let mut tags: Vec<i32> = a.tag_ids.to_vec();
    tags.sort_unstable();
    tags.dedup();
    let tag_filter = if tags.is_empty() {
        "TRUE"
    } else {
        crate::groups::tag_filter_sql(a.tag_logic)
    };
    Ok(sqlx::query_as(sql!(
        "SELECT email,
                EXISTS (SELECT 1 FROM abnormal_recipient ar
                         WHERE lower(ar.recipient) = lower(one.email) AND ar.count >= 3) AS blocked
           FROM (
             SELECT DISTINCT ON (lower(c.email)) c.id, c.email
               FROM (SELECT id, email, active, status,
                            bool_or(active = 0) OVER (PARTITION BY lower(email)) AS has_left
                       FROM bm_contacts WHERE group_id = $1) c
              WHERE c.active = 1 AND c.status = 1 AND NOT c.has_left AND {tag_filter}
              ORDER BY lower(c.email), c.id) one
          ORDER BY id",
        tag_filter
    ))
    .bind(a.group_id)
    .bind(&tags)
    .fetch_all(&mut **tx)
    .await?)
}

/// Why a campaign got no recipients.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoRecipients {
    EmptyGroup,
    NoTagMatch,
    NoneValid,
}

/// Puts the audience into the campaign's queue, skipping repeatedly
/// bouncing and invalid addresses, and stores the count.
async fn fill_queue(
    tx: &mut Transaction<'_, Postgres>,
    task_id: i32,
    a: &Audience<'_>,
    is_valid: impl Fn(&str) -> bool,
    now: i32,
) -> Result<Result<i32, NoRecipients>> {
    let candidates = audience(tx, a).await?;
    if candidates.is_empty() {
        return Ok(Err(if a.tag_ids.is_empty() {
            NoRecipients::EmptyGroup
        } else {
            NoRecipients::NoTagMatch
        }));
    }
    let emails: Vec<String> = candidates
        .into_iter()
        .filter(|(email, abnormal)| !abnormal && is_valid(email))
        .map(|(email, _)| email)
        .collect();
    if emails.is_empty() {
        return Ok(Err(NoRecipients::NoneValid));
    }
    for chunk in emails.chunks(10_000) {
        sqlx::query(
            "INSERT INTO recipient_info (task_id, recipient, is_sent, sent_time, message_id, create_time)
             SELECT $1, r, 0, 0, '', $2 FROM unnest($3::text[]) AS r
             ON CONFLICT (task_id, recipient) DO NOTHING",
        )
        .bind(task_id)
        .bind(now)
        .bind(chunk)
        .execute(&mut **tx)
        .await?;
    }
    let count: i32 = sqlx::query_scalar(
        "UPDATE email_tasks SET recipient_count = (SELECT COUNT(*) FROM recipient_info WHERE task_id = $1)
          WHERE id = $1 RETURNING recipient_count",
    )
    .bind(task_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(Ok(count))
}

/// A campaign to create.
#[derive(Debug, Clone)]
pub struct NewTask<'a> {
    pub addresser: &'a str,
    pub subject: &'a str,
    pub full_name: &'a str,
    pub template_id: i32,
    pub is_record: i32,
    pub unsubscribe: i32,
    pub threads: i32,
    pub emails_per_hour: i32,
    pub track_open: i32,
    pub track_click: i32,
    pub start_time: i32,
    pub remark: &'a str,
    pub tag_logic: &'a str,
    pub reply_to: &'a str,
    pub more_senders: &'a [String],
    pub files: &'a [Attachment],
    /// The IP warmup whose limits apply, if any.
    pub warmup_id: Option<i32>,
    pub audience: Audience<'a>,
    pub now: i32,
}

/// Creates the campaign, its queue and its warmup link in one transaction:
/// the sender must never see a warmup campaign without its limits.
pub async fn create(
    pg: &PgPool,
    t: &NewTask<'_>,
    is_valid: impl Fn(&str) -> bool,
) -> Result<Result<i32, NoRecipients>> {
    let mut tx = pg.begin().await?;
    let id: i32 = sqlx::query_scalar(
        "INSERT INTO email_tasks (task_name, addresser, subject, full_name, recipient_count,
             task_process, pause, template_id, is_record, unsubscribe, threads, track_open,
             track_click, start_time, create_time, update_time, active, remark, add_type,
             group_id, tag_ids, tag_logic, emails_per_hour, reply_to, more_senders)
         VALUES ($1, $2, $3, $4, 0, 0, 0, $5, $6, $7, $8, $9, $10, $11, $12, $12, 1, $13, 0,
                 $14, $15, $16, $17, $18, $19)
         RETURNING id",
    )
    .bind(format!("task_{}", t.now))
    .bind(t.addresser)
    .bind(t.subject)
    .bind(t.full_name)
    .bind(t.template_id)
    .bind(t.is_record as i16)
    .bind(t.unsubscribe as i16)
    .bind(t.threads)
    .bind(t.track_open as i16)
    .bind(t.track_click as i16)
    .bind(t.start_time)
    .bind(t.now)
    .bind(t.remark)
    .bind(t.audience.group_id)
    .bind(format_tag_ids(t.audience.tag_ids))
    .bind(t.tag_logic)
    .bind(t.emails_per_hour)
    .bind(t.reply_to)
    .bind(t.more_senders)
    .fetch_one(&mut *tx)
    .await?;
    crate::campaign_files::replace(&mut tx, id, t.files).await?;
    if let Some(warmup_id) = t.warmup_id {
        associate_warmup(&mut tx, id, warmup_id).await?;
    }
    match fill_queue(&mut tx, id, &t.audience, is_valid, t.now).await? {
        Ok(_) => {
            tx.commit().await?;
            Ok(Ok(id))
        }
        Err(why) => Ok(Err(why)),
    }
}

/// Fields of `task/update`; `None` keeps the stored value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TaskChanges {
    pub addresser: Option<String>,
    pub subject: Option<String>,
    pub full_name: Option<String>,
    pub remark: Option<String>,
    pub template_id: Option<i32>,
    pub unsubscribe: Option<i32>,
    pub threads: Option<i32>,
    pub emails_per_hour: Option<i32>,
    pub start_time: Option<i32>,
    pub tag_ids: Option<Vec<i32>>,
    pub tag_logic: Option<String>,
    pub reply_to: Option<String>,
    pub more_senders: Option<Vec<String>>,
    pub files: Option<Vec<Attachment>>,
    /// The IP warmup to follow; 0 ends the campaign's warmup.
    pub warmup_id: Option<i32>,
}

/// Why a campaign was not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateRefused {
    /// It started sending meanwhile.
    Running,
    NoRecipients(NoRecipients),
}

/// Applies the changes. A campaign that has not started gets its queue
/// rebuilt when its tag filter changed, so the change takes effect.
pub async fn update(
    pg: &PgPool,
    task: &Task,
    c: &TaskChanges,
    is_valid: impl Fn(&str) -> bool,
    now: i32,
) -> Result<Result<(), UpdateRefused>> {
    let mut tx = pg.begin().await?;
    // The sender may have started it since `task` was read; the lock keeps
    // it from starting until the change is complete.
    let current: Option<(i32, i32)> = sqlx::query_as(
        "SELECT task_process::int, pause::int FROM email_tasks WHERE id = $1 FOR UPDATE",
    )
    .bind(task.id)
    .fetch_optional(&mut *tx)
    .await?;
    let (task_process, pause) = current.unwrap_or((task.task_process, task.pause));
    if task_process == status::RUNNING && pause == 0 {
        return Ok(Err(UpdateRefused::Running));
    }
    let tag_ids = c.tag_ids.as_deref().map(format_tag_ids);
    sqlx::query(
        "UPDATE email_tasks SET
            addresser = COALESCE($2, addresser), subject = COALESCE($3, subject),
            full_name = COALESCE($4, full_name), remark = COALESCE($5, remark),
            template_id = COALESCE($6, template_id), unsubscribe = COALESCE($7, unsubscribe),
            threads = COALESCE($8, threads), start_time = COALESCE($9, start_time),
            tag_ids = COALESCE($10, tag_ids), tag_logic = COALESCE($11, tag_logic),
            emails_per_hour = COALESCE($13, emails_per_hour), reply_to = COALESCE($14, reply_to),
            more_senders = COALESCE($15, more_senders), update_time = $12
          WHERE id = $1",
    )
    .bind(task.id)
    .bind(&c.addresser)
    .bind(&c.subject)
    .bind(&c.full_name)
    .bind(&c.remark)
    .bind(c.template_id)
    .bind(c.unsubscribe.map(|v| v as i16))
    .bind(c.threads)
    .bind(c.start_time)
    .bind(&tag_ids)
    .bind(&c.tag_logic)
    .bind(now)
    .bind(c.emails_per_hour)
    .bind(&c.reply_to)
    .bind(&c.more_senders)
    .execute(&mut *tx)
    .await?;
    if let Some(files) = &c.files {
        crate::campaign_files::replace(&mut tx, task.id, files).await?;
    }

    let new_tags = c.tag_ids.clone().unwrap_or_else(|| task.tag_ids());
    let new_logic = c
        .tag_logic
        .clone()
        .unwrap_or_else(|| task.tag_logic.clone());
    let filter_changed = new_tags != task.tag_ids() || new_logic != task.tag_logic;
    if task_process == status::NOT_STARTED && filter_changed {
        sqlx::query("DELETE FROM recipient_info WHERE task_id = $1")
            .bind(task.id)
            .execute(&mut *tx)
            .await?;
        let audience = Audience {
            group_id: task.group_id,
            tag_ids: &new_tags,
            tag_logic: TagLogic::parse(&new_logic).unwrap_or(TagLogic::All),
        };
        if let Err(why) = fill_queue(&mut tx, task.id, &audience, is_valid, now).await? {
            return Ok(Err(UpdateRefused::NoRecipients(why)));
        }
    }
    match c.warmup_id {
        None => {}
        Some(0) => dissociate_warmup(&mut tx, task.id).await?,
        Some(warmup_id) => associate_warmup(&mut tx, task.id, warmup_id).await?,
    }
    tx.commit().await?;
    Ok(Ok(()))
}
