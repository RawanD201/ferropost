//! What became of a campaign's mails: from the mail log, the opens and the
//! clicks.

use anyhow::Result;
use ferropost_domain::campaigns::recipient;
use ferropost_domain::paging::PageRequest;
use sqlx::PgPool;

use super::queue::SKIPPED;
use crate::sql::sql;
use crate::{like_contains, like_escape};

/// A delivery attempt of a campaign message.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct DeliveryLog {
    pub postfix_message_id: String,
    pub status: String,
    pub recipient: String,
    pub mail_provider: String,
    pub delay: f64,
    pub delays: String,
    pub dsn: String,
    pub relay: String,
    pub description: String,
    pub log_time: i64,
}

/// `1` delivered, `0` bounced, anything else both.
fn outcome_filter(outcome: i64) -> &'static str {
    match outcome {
        1 => "sm.status = 'sent' AND sm.dsn LIKE '2.%'",
        0 => "sm.status = 'bounced'",
        _ => "TRUE",
    }
}

const CAMPAIGN_DELIVERIES: &str = "mailstat_send_mails sm
    JOIN mailstat_message_ids mi ON mi.postfix_message_id = sm.postfix_message_id
    JOIN recipient_info ri ON ri.message_id = mi.message_id";

/// Filters for the delivery log.
#[derive(Debug, Clone)]
pub struct LogFilter<'a> {
    pub task_id: i32,
    pub outcome: i64,
    /// Recipient domain.
    pub domain: Option<&'a str>,
    pub start: i64,
    pub end: i64,
}

pub async fn delivery_log(
    pg: &PgPool,
    f: &LogFilter<'_>,
    page: i64,
    page_size: i64,
) -> Result<(i64, Vec<DeliveryLog>)> {
    let filter = sql!(
        "ri.task_id = $1 AND sm.log_time_millis > $2 * 1000 - 1 AND sm.log_time_millis < $3 * 1000 + 1
         AND ($4::text IS NULL OR sm.recipient LIKE $4) AND {outcome}",
        outcome = outcome_filter(f.outcome)
    );
    let domain = f.domain.map(|d| format!("%@{}", like_escape(d)));
    let total: i64 = sqlx::query_scalar(sql!(
        "SELECT COUNT(*) FROM {CAMPAIGN_DELIVERIES} WHERE {filter}",
        CAMPAIGN_DELIVERIES,
        filter
    ))
    .bind(f.task_id)
    .bind(f.start)
    .bind(f.end)
    .bind(&domain)
    .fetch_one(pg)
    .await?;
    let list = sqlx::query_as(sql!(
        "SELECT sm.postfix_message_id, sm.status, sm.recipient, sm.mail_provider,
                sm.delay::float8 AS delay, sm.delays, sm.dsn, sm.relay, sm.description,
                (sm.log_time_millis / 1000)::bigint AS log_time
           FROM {CAMPAIGN_DELIVERIES} WHERE {filter}
          ORDER BY sm.log_time_millis DESC LIMIT $5 OFFSET $6",
        CAMPAIGN_DELIVERIES,
        filter
    ))
    .bind(f.task_id)
    .bind(f.start)
    .bind(f.end)
    .bind(&domain)
    .bind(page_size)
    .bind(PageRequest::new(page, page_size).offset)
    .fetch_all(pg)
    .await?;
    Ok((total, list))
}

/// A recipient of a campaign and what became of their message.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct RecipientResult {
    pub recipient: String,
    /// `waiting`, `sent` (no answer of their server yet), `delivered`,
    /// `bounced`, `failed` (not handed to the mail server) or `skipped`
    /// (unsubscribed or blocked since the campaign was created).
    pub status: String,
    /// Unix seconds, 0 while waiting.
    pub sent_time: i64,
    /// What the recipient's server answered to a mail it refused.
    pub reason: String,
    pub opens: i64,
    /// Unix seconds of the first open, 0 for none.
    pub opened_time: i64,
    pub clicks: i64,
    /// Unix seconds of the first click, 0 for none.
    pub clicked_time: i64,
}

/// The values `recipient_results` can be filtered by.
pub const RESULT_FILTERS: &[&str] = &[
    "all",
    "delivered",
    "bounced",
    "opened",
    "not_opened",
    "clicked",
    "not_sent",
];

fn result_filter(result: &str) -> &'static str {
    match result {
        "delivered" => "status = 'delivered'",
        "bounced" => "status = 'bounced'",
        "opened" => "opens > 0",
        "not_opened" => "status = 'delivered' AND opens = 0",
        "clicked" => "clicks > 0",
        "not_sent" => "status IN ('waiting', 'failed', 'skipped')",
        _ => "TRUE",
    }
}

/// A page of a campaign's recipients in address order, and how many match.
/// A click proves an open: many mail programs block the open's picture.
pub async fn recipient_results(
    pg: &PgPool,
    task_id: i32,
    result: &str,
    keyword: &str,
    page: PageRequest,
) -> Result<(i64, Vec<RecipientResult>)> {
    let results = sql!(
        "WITH delivery AS (
             SELECT DISTINCT ON (ri.id) ri.id, sm.status, sm.dsn, sm.description
               FROM {CAMPAIGN_DELIVERIES} WHERE ri.task_id = $1
              ORDER BY ri.id, sm.log_time_millis DESC),
         opened AS (
             SELECT recipient, COUNT(*) AS n, MIN(log_time) AS first
               FROM mailstat_opened WHERE campaign_id = $1 GROUP BY recipient),
         clicked AS (
             SELECT recipient, COUNT(*) AS n, MIN(log_time) AS first
               FROM mailstat_clicked WHERE campaign_id = $1 GROUP BY recipient),
         results AS (
             SELECT ri.recipient,
                    CASE WHEN ri.is_sent = {failed} THEN 'failed'
                         WHEN ri.is_sent = {SKIPPED} THEN 'skipped'
                         WHEN ri.is_sent IS DISTINCT FROM {sent} THEN 'waiting'
                         WHEN d.status = 'bounced' THEN 'bounced'
                         WHEN d.status = 'sent' AND d.dsn LIKE '2.%' THEN 'delivered'
                         ELSE 'sent' END AS status,
                    CASE WHEN ri.is_sent = {sent} THEN ri.sent_time ELSE 0 END::bigint AS sent_time,
                    CASE WHEN d.status = 'bounced' THEN d.description ELSE '' END AS reason,
                    GREATEST(COALESCE(o.n, 0), COALESCE(SIGN(c.n)::bigint, 0)) AS opens,
                    COALESCE(LEAST(o.first, c.first), 0)::bigint AS opened_time,
                    COALESCE(c.n, 0) AS clicks,
                    COALESCE(c.first, 0)::bigint AS clicked_time
               FROM recipient_info ri
               LEFT JOIN delivery d ON d.id = ri.id
               LEFT JOIN opened o ON o.recipient = ri.recipient
               LEFT JOIN clicked c ON c.recipient = ri.recipient
              WHERE ri.task_id = $1 AND ($2 = '' OR ri.recipient ILIKE $3))",
        CAMPAIGN_DELIVERIES,
        SKIPPED,
        failed = recipient::FAILED,
        sent = recipient::SENT,
    );
    let filter = result_filter(result);
    let total: i64 = sqlx::query_scalar(sql!(
        "{results} SELECT COUNT(*) FROM results WHERE {filter}",
        results,
        filter
    ))
    .bind(task_id)
    .bind(keyword)
    .bind(like_contains(keyword))
    .fetch_one(pg)
    .await?;
    let list = sqlx::query_as(sql!(
        "{results} SELECT * FROM results WHERE {filter} ORDER BY recipient LIMIT $4 OFFSET $5",
        results,
        filter
    ))
    .bind(task_id)
    .bind(keyword)
    .bind(like_contains(keyword))
    .bind(page.limit)
    .bind(page.offset)
    .fetch_all(pg)
    .await?;
    Ok((total, list))
}

/// Deliveries per recipient domain, most first.
pub async fn deliveries_by_domain(
    pg: &PgPool,
    task_id: i32,
    outcome: i64,
) -> Result<Vec<(String, i64)>> {
    Ok(sqlx::query_as(sql!(
        "SELECT split_part(ri.recipient, '@', 2) AS domain, COUNT(*) AS count
           FROM {CAMPAIGN_DELIVERIES}
          WHERE ri.task_id = $1 AND {outcome} AND split_part(ri.recipient, '@', 2) <> ''
          GROUP BY 1 ORDER BY count DESC, domain",
        CAMPAIGN_DELIVERIES,
        outcome = outcome_filter(outcome)
    ))
    .bind(task_id)
    .fetch_all(pg)
    .await?)
}

/// Refreshes the delivery counts shown in the campaign list from the
/// mail log: campaigns sending or paused, never counted, or completed
/// within 36 hours (and up to a week while deliveries are still being
/// logged). Large ones are counted less often: a second later per thousand
/// recipients, at most every 15 minutes. The deferred count is of messages
/// still deferred; the others never fall, as old log lines are deleted while
/// a campaign is still counted. Returns how many campaigns were updated.
pub async fn refresh_stats(pg: &PgPool, now: i64) -> Result<u64> {
    Ok(sqlx::query(
        "WITH due AS (
             SELECT id FROM email_tasks
              WHERE stats_update_time = 0
                 OR ($1 - stats_update_time >= LEAST(recipient_count / 1000, 900)
                     AND (task_process IN (1, 3)
                          OR (task_process = 2 AND update_time > $1 - 36 * 3600)
                          OR (task_process = 2 AND sends_count < recipient_count * 0.99
                              AND update_time > $1 - 7 * 86400)))
         ), counts AS (
             SELECT ri.task_id, COUNT(*) AS sends,
                    COUNT(*) FILTER (WHERE sm.status = 'sent' AND sm.dsn LIKE '2.%') AS delivered,
                    COUNT(*) FILTER (WHERE sm.status = 'bounced') AS bounced,
                    COUNT(*) FILTER (WHERE sm.status = 'deferred') AS deferred
               FROM recipient_info ri
               JOIN mailstat_message_ids mi ON mi.message_id = ri.message_id
               JOIN mailstat_send_mails sm ON sm.postfix_message_id = mi.postfix_message_id
              WHERE ri.task_id IN (SELECT id FROM due) AND ri.message_id <> ''
              GROUP BY ri.task_id
         )
         UPDATE email_tasks t
            SET sends_count = GREATEST(t.sends_count, c.sends),
                delivered_count = GREATEST(t.delivered_count, c.delivered),
                bounced_count = GREATEST(t.bounced_count, c.bounced), deferred_count = COALESCE(c.deferred, 0),
                stats_update_time = $1
           FROM due LEFT JOIN counts c ON c.task_id = due.id
          WHERE t.id = due.id",
    )
    .bind(now as i32)
    .execute(pg)
    .await?
    .rows_affected())
}
