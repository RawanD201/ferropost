//! A campaign's recipients (`recipient_info`), which are its send queue.
//!
//! The sender claims rows (`is_sent = 2`) with `FOR UPDATE SKIP LOCKED` and
//! settles each one right after its submission, so a restart loses nothing:
//! claims left behind are released when the sender starts.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use ferropost_domain::campaigns::recipient;
use sqlx::{PgPool, Postgres};

/// `recipient_info.is_sent` of a recipient left out at the last moment:
/// unsubscribed, blocked or removed since the campaign was created.
pub(super) const SKIPPED: i16 = 4;

/// Recipients still waiting, per campaign.
pub async fn unsent_counts(pg: &PgPool, ids: &[i32]) -> Result<HashMap<i32, i64>> {
    let rows: Vec<(i32, i64)> = sqlx::query_as(
        "SELECT task_id, COUNT(*) FROM recipient_info
          WHERE task_id = ANY($1) AND is_sent = 0 GROUP BY task_id",
    )
    .bind(ids)
    .fetch_all(pg)
    .await?;
    Ok(rows.into_iter().collect())
}

/// The exclusive right to work a send queue, held while this value (and
/// its connection) lives, so two processes never send the same mail.
pub struct SenderLock(sqlx::pool::PoolConnection<Postgres>, &'static str);

impl SenderLock {
    /// `name` identifies the queue (`ferropost:campaigns`, ...).
    pub async fn try_take(pg: &PgPool, name: &'static str) -> Result<Option<Self>> {
        let mut conn = pg.acquire().await?;
        let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock(hashtext($1))")
            .bind(name)
            .fetch_one(&mut *conn)
            .await?;
        Ok(locked.then_some(Self(conn, name)))
    }

    pub async fn release(mut self) -> Result<()> {
        sqlx::query("SELECT pg_advisory_unlock(hashtext($1))")
            .bind(self.1)
            .execute(&mut *self.0)
            .await?;
        Ok(())
    }
}

/// Campaigns that should be sending now; mails of automatic series, which
/// never complete, while someone waits for them.
pub async fn due(pg: &PgPool, now: i64) -> Result<Vec<i32>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM email_tasks
          WHERE task_process IN (0, 1) AND pause = 0 AND start_time <= $1
            AND (add_type <> 2 OR EXISTS (
                 SELECT 1 FROM recipient_info ri
                  WHERE ri.task_id = email_tasks.id AND ri.is_sent = 0 AND ri.sent_time <= $1))
          ORDER BY id",
    )
    .bind(now)
    .fetch_all(pg)
    .await?)
}

/// Marks a campaign as sending if it is still due (waiting for an edit in
/// progress, see [`super::update`]).
pub async fn start(pg: &PgPool, id: i32, now: i64) -> Result<()> {
    sqlx::query(
        "UPDATE email_tasks SET task_process = 1
          WHERE id = $1 AND task_process = 0 AND pause = 0 AND start_time <= $2",
    )
    .bind(id)
    .bind(now)
    .execute(pg)
    .await?;
    Ok(())
}

/// Releases claims a stopped sender left behind; returns how many.
pub async fn release_all_claims(pg: &PgPool) -> Result<u64> {
    Ok(
        sqlx::query("UPDATE recipient_info SET is_sent = 0 WHERE is_sent = 2")
            .execute(pg)
            .await?
            .rows_affected(),
    )
}

pub async fn release(pg: &PgPool, ids: &[i32]) -> Result<()> {
    sqlx::query("UPDATE recipient_info SET is_sent = 0 WHERE id = ANY($1) AND is_sent = 2")
        .bind(ids)
        .execute(pg)
        .await?;
    Ok(())
}

/// Releases a campaign's claims once its sender has stopped.
pub async fn release_task(pg: &PgPool, task_id: i32) -> Result<u64> {
    Ok(
        sqlx::query("UPDATE recipient_info SET is_sent = 0 WHERE task_id = $1 AND is_sent = 2")
            .bind(task_id)
            .execute(pg)
            .await?
            .rows_affected(),
    )
}

/// Claims up to `limit` recipients that may be sent now: new ones in queue
/// order, then those put off, by the time they are due.
pub async fn claim(pg: &PgPool, task_id: i32, limit: i64, now: i64) -> Result<Vec<(i32, String)>> {
    let mut rows: Vec<(i32, String)> = sqlx::query_as(
        "UPDATE recipient_info r SET is_sent = 2
           FROM (SELECT id FROM recipient_info
                  WHERE task_id = $1 AND is_sent = 0 AND sent_time <= $3
                  ORDER BY sent_time, id LIMIT $2 FOR UPDATE SKIP LOCKED) c
          WHERE r.id = c.id
         RETURNING r.id, r.recipient",
    )
    .bind(task_id)
    .bind(limit)
    .bind(now)
    .fetch_all(pg)
    .await?;
    rows.sort_unstable();
    Ok(rows)
}

/// When the campaign last sent a message.
pub async fn last_sent(pg: &PgPool, task_id: i32) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT MAX(sent_time)::bigint FROM recipient_info WHERE task_id = $1 AND is_sent = 1",
    )
    .bind(task_id)
    .fetch_one(pg)
    .await?)
}

/// Which of `emails` may be mailed now as members of the group: confirmed,
/// subscribed (in any letter case) and not blocked. Campaigns made before
/// groups (`group_id` 0) only look at blocked addresses.
pub async fn mailable(
    pg: impl sqlx::PgExecutor<'_>,
    group_id: i32,
    emails: &[String],
) -> Result<HashSet<String>> {
    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT e FROM unnest($2::text[]) AS e
          WHERE NOT EXISTS (SELECT 1 FROM abnormal_recipient ar
                             WHERE lower(ar.recipient) = lower(e) AND ar.count >= 3)
            AND ($1 <= 0 OR (
                 EXISTS (SELECT 1 FROM bm_contacts c
                          WHERE c.group_id = $1 AND c.email = e AND c.active = 1 AND c.status = 1)
                 AND NOT EXISTS (SELECT 1 FROM bm_contacts c
                                  WHERE c.group_id = $1 AND lower(c.email) = lower(e)
                                    AND c.active = 0)))",
    )
    .bind(group_id)
    .bind(emails)
    .fetch_all(pg)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Leaves claimed recipients out of the campaign. They no longer count as
/// its recipients, so its progress still reaches 100%.
pub async fn skip(pg: &PgPool, task_id: i32, ids: &[i32], now: i64) -> Result<()> {
    sqlx::query(
        "WITH skipped AS (
             UPDATE recipient_info SET is_sent = $3, sent_time = $4
              WHERE id = ANY($2) AND is_sent = 2 RETURNING id
         )
         UPDATE email_tasks
            SET recipient_count = GREATEST(recipient_count - (SELECT COUNT(*) FROM skipped)::int, 0)
          WHERE id = $1",
    )
    .bind(task_id)
    .bind(ids)
    .bind(SKIPPED)
    .bind(now as i32)
    .execute(pg)
    .await?;
    Ok(())
}

pub async fn mark_sent(pg: &PgPool, id: i32, message_id: &str, now: i64) -> Result<()> {
    sqlx::query(
        "UPDATE recipient_info SET is_sent = $2, sent_time = $3, message_id = $4 WHERE id = $1",
    )
    .bind(id)
    .bind(recipient::SENT as i16)
    .bind(now as i32)
    .bind(message_id)
    .execute(pg)
    .await?;
    Ok(())
}

pub async fn mark_failed(pg: &PgPool, id: i32, now: i64) -> Result<()> {
    sqlx::query("UPDATE recipient_info SET is_sent = $2, sent_time = $3 WHERE id = $1")
        .bind(id)
        .bind(recipient::FAILED as i16)
        .bind(now as i32)
        .execute(pg)
        .await?;
    Ok(())
}

/// Puts a recipient back in the queue, not before `not_before`.
pub async fn postpone(pg: &PgPool, id: i32, not_before: i64) -> Result<()> {
    sqlx::query("UPDATE recipient_info SET is_sent = 0, sent_time = $2 WHERE id = $1")
        .bind(id)
        .bind(not_before as i32)
        .execute(pg)
        .await?;
    Ok(())
}

/// [`postpone`] for many: `(recipient, not before)`.
pub async fn postpone_all(pg: &PgPool, later: &[(i32, i64)]) -> Result<()> {
    if later.is_empty() {
        return Ok(());
    }
    let (ids, times): (Vec<i32>, Vec<i32>) = later.iter().map(|(id, at)| (id, *at as i32)).unzip();
    sqlx::query(
        "UPDATE recipient_info r SET is_sent = 0, sent_time = l.at
           FROM unnest($1::int[], $2::int[]) AS l(id, at) WHERE r.id = l.id",
    )
    .bind(ids)
    .bind(times)
    .execute(pg)
    .await?;
    Ok(())
}

/// What is left of a campaign's queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::FromRow)]
pub struct Remaining {
    /// Waiting and sendable now.
    pub due: i64,
    /// Earliest time a postponed recipient may be sent.
    pub next_at: Option<i32>,
    pub claimed: i64,
}

impl Remaining {
    pub fn finished(&self) -> bool {
        self.due == 0 && self.next_at.is_none() && self.claimed == 0
    }
}

pub async fn remaining(pg: &PgPool, task_id: i32, now: i64) -> Result<Remaining> {
    Ok(sqlx::query_as(
        "SELECT COUNT(*) FILTER (WHERE is_sent = 0 AND sent_time <= $2) AS due,
                MIN(sent_time) FILTER (WHERE is_sent = 0 AND sent_time > $2) AS next_at,
                COUNT(*) FILTER (WHERE is_sent = 2) AS claimed
           FROM recipient_info WHERE task_id = $1 AND is_sent IN (0, 2)",
    )
    .bind(task_id)
    .bind(now)
    .fetch_one(pg)
    .await?)
}

/// Marks a campaign completed unless it was paused meanwhile. The mail of an
/// automatic series stays open for the next people.
pub async fn complete(pg: &PgPool, id: i32, now: i64) -> Result<bool> {
    Ok(sqlx::query(
        "UPDATE email_tasks SET task_process = 2, update_time = $2
          WHERE id = $1 AND task_process = 1 AND pause = 0 AND add_type <> 2",
    )
    .bind(id)
    .bind(now as i32)
    .execute(pg)
    .await?
    .rows_affected()
        == 1)
}

/// Contact data for personalising: per address, its row in the campaign's
/// group, else its newest row.
pub async fn contacts_for(
    pg: &PgPool,
    emails: &[String],
    group_id: i32,
) -> Result<HashMap<String, (serde_json::Value, i32, i32)>> {
    let rows: Vec<(String, serde_json::Value, i32, i32)> = sqlx::query_as(
        "SELECT DISTINCT ON (email) email, COALESCE(attribs, '{}'::jsonb),
                COALESCE(active, 0), COALESCE(status, 0)
           FROM bm_contacts WHERE email = ANY($1)
          ORDER BY email, (group_id = $2) DESC, create_time DESC, id DESC",
    )
    .bind(emails)
    .bind(group_id)
    .fetch_all(pg)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(email, attribs, active, status)| (email, (attribs, active, status)))
        .collect())
}
