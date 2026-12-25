//! Webhooks and the events waiting for them (`webhooks`, `webhook_events`).
//!
//! An event is written in the transaction of what it reports, so none is lost
//! and none is told that did not happen.

use anyhow::Result;
use ferropost_domain::maillog::{Delivery, Event};
use ferropost_domain::webhooks::{BOUNCED, DELIVERED, KEEP, RECEIVED, retry_delay};
use serde::Serialize;
use serde_json::Value;
use sqlx::{PgConnection, PgPool};

use crate::sql::sql;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Webhook {
    pub id: i32,
    pub name: String,
    pub url: String,
    pub secret: String,
    pub events: Vec<String>,
    pub active: bool,
    /// Failed tries since the last success.
    pub failures: i32,
    /// Unix seconds.
    pub next_try: i64,
    pub last_error: String,
    /// Unix seconds, 0 for never.
    pub last_success: i64,
    pub create_time: i64,
}

const COLUMNS: &str = "id, name, url, secret, events, active, failures, next_try, last_error,
    last_success, create_time";

/// A webhook with how many events wait for it.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Listed {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub webhook: Webhook,
    pub waiting: i64,
}

pub async fn list(pg: &PgPool) -> Result<Vec<Listed>> {
    Ok(sqlx::query_as(sql!("SELECT {COLUMNS}, (SELECT COUNT(*) FROM webhook_events e WHERE e.webhook_id = w.id) AS waiting
           FROM webhooks w ORDER BY id", COLUMNS))
    .fetch_all(pg)
    .await?)
}

pub async fn get(pg: &PgPool, id: i32) -> Result<Option<Webhook>> {
    Ok(sqlx::query_as(sql!(
        "SELECT {COLUMNS} FROM webhooks WHERE id = $1",
        COLUMNS
    ))
    .bind(id)
    .fetch_optional(pg)
    .await?)
}

/// What the console sets.
#[derive(Debug, Clone)]
pub struct Settings<'a> {
    pub name: &'a str,
    pub url: &'a str,
    pub events: &'a [String],
    pub active: bool,
}

pub async fn create(pg: &PgPool, s: &Settings<'_>, secret: &str, now: i64) -> Result<i32> {
    Ok(sqlx::query_scalar(
        "INSERT INTO webhooks (name, url, events, active, secret, create_time)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(s.name)
    .bind(s.url)
    .bind(s.events)
    .bind(s.active)
    .bind(secret)
    .bind(now)
    .fetch_one(pg)
    .await?)
}

/// Changes a webhook. Waiting events are tried again at once: the change may
/// be the repair.
pub async fn update(pg: &PgPool, id: i32, s: &Settings<'_>) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE webhooks SET name = $2, url = $3, events = $4, active = $5, failures = 0,
                next_try = 0, last_error = '' WHERE id = $1",
    )
    .bind(id)
    .bind(s.name)
    .bind(s.url)
    .bind(s.events)
    .bind(s.active)
    .execute(pg)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The name of the deleted webhook, if there was one.
pub async fn delete(pg: &PgPool, id: i32) -> Result<Option<String>> {
    Ok(
        sqlx::query_scalar("DELETE FROM webhooks WHERE id = $1 RETURNING name")
            .bind(id)
            .fetch_optional(pg)
            .await?,
    )
}

/// Queues an event for the webhooks that ask for it.
pub async fn emit(conn: &mut PgConnection, event: &str, data: &Value, now: i64) -> Result<()> {
    sqlx::query(
        "INSERT INTO webhook_events (webhook_id, event, data, create_time)
         SELECT id, $1, $2, $3 FROM webhooks WHERE active AND $1 = ANY(events)",
    )
    .bind(event)
    .bind(data)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// Queues what a batch of Postfix's log says about deliveries. The first read
/// of a log can go back days: what happened before a webhook was made is not
/// news for it.
pub(crate) async fn emit_deliveries(
    conn: &mut PgConnection,
    events: &[(i64, Event)],
) -> Result<()> {
    let found: Vec<(&str, i64, &Delivery)> = events
        .iter()
        .filter_map(|(time, event)| match event {
            Event::Sent(d) if d.status == "bounced" => Some((BOUNCED, *time, d)),
            Event::Sent(d) if d.status == "sent" => Some((DELIVERED, *time, d)),
            Event::Received(d) if d.status == "sent" => Some((RECEIVED, *time, d)),
            _ => None,
        })
        .collect();
    if found.is_empty() {
        return Ok(());
    }
    let wanted: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM webhooks WHERE active AND events && $1::text[])",
    )
    .bind(vec![DELIVERED, BOUNCED, RECEIVED])
    .fetch_one(&mut *conn)
    .await?;
    if !wanted {
        return Ok(());
    }
    sqlx::query(
        "WITH happened AS (
             SELECT e.*, (SELECT sender FROM mailstat_senders s
                           WHERE s.postfix_message_id = e.queue_id LIMIT 1) AS sender,
                    (SELECT NULLIF(message_id, '') FROM mailstat_message_ids m
                      WHERE m.postfix_message_id = e.queue_id LIMIT 1) AS message_id
               FROM unnest($1::text[], $2::bigint[], $3::text[], $4::text[], $5::text[], $6::text[])
                    WITH ORDINALITY AS e(event, time, queue_id, recipient, code, answer, n)
              WHERE EXISTS (SELECT 1 FROM webhooks w WHERE w.active AND e.event = ANY(w.events)))
         INSERT INTO webhook_events (webhook_id, event, data, create_time)
         SELECT w.id, h.event, jsonb_strip_nulls(jsonb_build_object(
                    'recipient', h.recipient, 'sender', h.sender, 'message_id', h.message_id,
                    'campaign_id', (SELECT task_id FROM recipient_info r
                                     WHERE r.message_id = h.message_id LIMIT 1),
                    'api_id', (SELECT api_id FROM api_mail_logs a
                                WHERE a.message_id = h.message_id LIMIT 1),
                    'code', CASE WHEN h.event = 'mail.bounced' THEN h.code END,
                    'reason', CASE WHEN h.event = 'mail.bounced' THEN h.answer END)), h.time
           FROM happened h
           JOIN webhooks w ON w.active AND h.event = ANY(w.events) AND h.time >= w.create_time
          ORDER BY h.n",
    )
    .bind(found.iter().map(|(e, _, _)| *e).collect::<Vec<_>>())
    .bind(found.iter().map(|(_, t, _)| t / 1000).collect::<Vec<_>>())
    .bind(
        found
            .iter()
            .map(|(_, _, d)| d.queue_id.as_str())
            .collect::<Vec<_>>(),
    )
    .bind(
        found
            .iter()
            .map(|(_, _, d)| d.recipient.as_str())
            .collect::<Vec<_>>(),
    )
    .bind(
        found
            .iter()
            .map(|(_, _, d)| d.dsn.as_str())
            .collect::<Vec<_>>(),
    )
    .bind(
        found
            .iter()
            .map(|(_, _, d)| d.description.as_str())
            .collect::<Vec<_>>(),
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Webhooks with events to deliver now.
pub async fn due(pg: &PgPool, now: i64) -> Result<Vec<Webhook>> {
    Ok(sqlx::query_as(sql!(
        "SELECT {COLUMNS} FROM webhooks w WHERE active AND next_try <= $1
            AND EXISTS (SELECT 1 FROM webhook_events e WHERE e.webhook_id = w.id) ORDER BY id",
        COLUMNS
    ))
    .bind(now)
    .fetch_all(pg)
    .await?)
}

/// A waiting event.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Waiting {
    pub id: i64,
    pub event: String,
    pub data: Value,
    pub create_time: i64,
}

pub async fn waiting(pg: &PgPool, webhook_id: i32, limit: i64) -> Result<Vec<Waiting>> {
    Ok(sqlx::query_as(
        "SELECT id, event, data, create_time FROM webhook_events WHERE webhook_id = $1
          ORDER BY id LIMIT $2",
    )
    .bind(webhook_id)
    .bind(limit)
    .fetch_all(pg)
    .await?)
}

/// Removes delivered events.
pub async fn delivered(pg: &PgPool, webhook_id: i32, ids: &[i64], now: i64) -> Result<()> {
    let mut tx = pg.begin().await?;
    sqlx::query("DELETE FROM webhook_events WHERE id = ANY($1)")
        .bind(ids)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE webhooks SET failures = 0, next_try = 0, last_error = '', last_success = $2
          WHERE id = $1",
    )
    .bind(webhook_id)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Notes a failed try. Not when the webhook was changed meanwhile: the
/// failure was the old address's.
pub async fn failed(pg: &PgPool, webhook: &Webhook, error: &str, now: i64) -> Result<()> {
    sqlx::query(
        "UPDATE webhooks SET failures = $2, next_try = $3, last_error = $4
          WHERE id = $1 AND url = $5",
    )
    .bind(webhook.id)
    .bind(webhook.failures.saturating_add(1))
    .bind(now + retry_delay(webhook.failures.saturating_add(1)))
    .bind(error)
    .bind(&webhook.url)
    .execute(pg)
    .await?;
    Ok(())
}

/// Drops events nobody took for [`KEEP`] seconds.
pub async fn expire(pg: &PgPool, now: i64) -> Result<u64> {
    Ok(
        sqlx::query("DELETE FROM webhook_events WHERE create_time < $1")
            .bind(now - KEEP)
            .execute(pg)
            .await?
            .rows_affected(),
    )
}
