//! Bounces and complaints Amazon SES reported (`ses_events`).

use anyhow::Result;
use ferropost_domain::ses::{Kind, Report};
use ferropost_domain::webhooks::{BOUNCED, COMPLAINED};
use sqlx::PgPool;

use crate::abnormal::{self, BLOCKING_COUNT, source};

/// The secret part of the address Amazon posts to.
pub const TOKEN: &str = "ses_events_token";
/// The topic that is subscribed.
pub const TOPIC: &str = "ses_events_topic";

const DAY: i64 = 24 * 3600;
/// How long reports are kept, and counted in the console.
pub const KEEP_DAYS: i64 = 30;

/// Blocks the addresses of a report and stores it. Amazon sends a message
/// again when it got no answer; a known one changes nothing.
pub async fn record(pg: &PgPool, message_id: &str, report: &Report, now: i64) -> Result<()> {
    let known: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ses_events WHERE message_id = $1)")
            .bind(message_id)
            .fetch_one(pg)
            .await?;
    if known {
        return Ok(());
    }
    // Who complained is always left alone; bounces follow the console switch.
    let (block, label) = match report.kind {
        Kind::Complaint => (true, "Amazon SES complaint"),
        Kind::Bounce => (abnormal::automatic(pg).await?, "Amazon SES bounce"),
    };
    // Blocked first: when storing fails, Amazon's next try does both again.
    if block {
        // One statement cannot update an address twice.
        let mut recipients = report.recipients.clone();
        recipients.sort();
        recipients.dedup_by(|a, b| a.0 == b.0);
        abnormal::record_failures(
            pg,
            &recipients,
            source::PROVIDER,
            label,
            BLOCKING_COUNT,
            now as i32,
        )
        .await?;
    }
    let (emails, reasons): (Vec<&str>, Vec<&str>) = report
        .recipients
        .iter()
        .map(|(e, r)| (e.as_str(), r.as_str()))
        .unzip();
    let mut tx = pg.begin().await?;
    sqlx::query(
        "INSERT INTO ses_events (message_id, recipient, ses_id, kind, reason, sent_millis, create_time)
         SELECT $1, e, $4, $5, r, $6, $7 FROM unnest($2::text[], $3::text[]) AS f(e, r)
         ON CONFLICT DO NOTHING",
    )
    .bind(message_id)
    .bind(&emails)
    .bind(&reasons)
    .bind(&report.ses_id)
    .bind(report.kind.as_str())
    .bind(report.sent_millis)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    let event = match report.kind {
        Kind::Complaint => COMPLAINED,
        Kind::Bounce => BOUNCED,
    };
    for (recipient, reason) in &report.recipients {
        let data = serde_json::json!({
            "recipient": recipient, "reason": reason, "source": "amazon_ses",
        });
        crate::webhooks::emit(&mut tx, event, &data, now).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Corrects the statistics: Postfix counted a mail as delivered when SES
/// took it. The delivery is found by SES's id in the answer Postfix logged;
/// one that is not there yet is looked for again for a day.
pub async fn apply(pg: &PgPool, now: i64) -> Result<u64> {
    let mut tx = pg.begin().await?;
    let found: Vec<(String, String)> = sqlx::query_as(
        "WITH found AS (
             SELECT e.message_id, e.recipient, e.kind, e.reason, m.postfix_message_id, m.log_time_millis
               FROM ses_events e
               JOIN mailstat_send_mails m
                 ON m.log_time_millis BETWEEN e.sent_millis - 3600000 AND e.sent_millis + 3600000
                AND lower(m.recipient) = e.recipient
                AND position(e.ses_id IN m.description) > 0
              WHERE NOT e.applied AND e.create_time > $1 AND e.ses_id <> ''
         ), bounced AS (
             UPDATE mailstat_send_mails m SET status = 'bounced', description = f.reason
               FROM found f WHERE f.kind = 'bounce' AND m.postfix_message_id = f.postfix_message_id
         ), complained AS (
             INSERT INTO mailstat_complaints (postfix_message_id, recipient, log_time_millis)
             SELECT postfix_message_id, recipient, log_time_millis FROM found WHERE kind = 'complaint'
         )
         UPDATE ses_events e SET applied = TRUE FROM found f
          WHERE e.message_id = f.message_id AND e.recipient = f.recipient
         RETURNING e.message_id, e.recipient",
    )
    .bind(now - DAY)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM ses_events WHERE create_time < $1")
        .bind(now - KEEP_DAYS * DAY)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(found.len() as u64)
}

/// Reports of the last [`KEEP_DAYS`] days.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct Counts {
    pub bounces: i64,
    pub complaints: i64,
    /// Unix seconds; 0 when there was none.
    pub last_time: i64,
}

pub async fn counts(pg: &PgPool) -> Result<Counts> {
    Ok(sqlx::query_as(
        "SELECT COUNT(*) FILTER (WHERE kind = 'bounce') AS bounces,
                COUNT(*) FILTER (WHERE kind = 'complaint') AS complaints,
                COALESCE(MAX(create_time), 0)::bigint AS last_time
           FROM ses_events",
    )
    .fetch_one(pg)
    .await?)
}
