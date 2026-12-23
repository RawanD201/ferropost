//! Open and click events from tracking links.

use anyhow::Result;
use ferropost_domain::tracking::{API_CAMPAIGN_FLOOR, EventKind, TrackingEvent};
use ferropost_domain::webhooks::{CLICKED, OPENED};
use sqlx::PgPool;

/// Records an open or click and marks the contact active.
///
/// Legacy tokens can be forged (see `ferropost_domain::tracking`), so an
/// untrusted event is only accepted when its message ID belongs to mail this
/// server sent (Postfix logged it) before it signed its links, which it has
/// since the first migration: a forged link can redirect anywhere. Signed tokens are `trusted` and always
/// accepted, even before the mail log has caught up. Returns `false` when
/// the event was refused; the caller then neither counts nor redirects.
pub async fn record(
    pg: &PgPool,
    event: &TrackingEvent,
    trusted: bool,
    now_millis: i64,
) -> Result<bool> {
    let postfix_id = sqlx::query_scalar::<_, String>(
        "SELECT postfix_message_id FROM mailstat_message_ids
          WHERE message_id = $1
            AND ($2 OR log_time_millis <
                (SELECT EXTRACT(EPOCH FROM MIN(installed_on)) * 1000 FROM _sqlx_migrations))
          LIMIT 1",
    )
    .bind(&event.message_id)
    .bind(trusted)
    .fetch_optional(pg)
    .await?;
    let postfix_id = match postfix_id {
        Some(id) => id,
        None if trusted => String::new(),
        None => return Ok(false),
    };

    let mut tx = pg.begin().await?;
    let sql = match event.kind {
        EventKind::Open => {
            "INSERT INTO mailstat_opened (campaign_id, log_time_millis, recipient, message_id, postfix_message_id)
             VALUES ($1, $2, $3, $4, $5)"
        }
        EventKind::Click => {
            "INSERT INTO mailstat_clicked (campaign_id, log_time_millis, recipient, message_id, postfix_message_id, url)
             VALUES ($1, $2, $3, $4, $5, $6)"
        }
    };
    sqlx::query(sql)
        .bind(i32::try_from(event.campaign_id).unwrap_or(i32::MAX))
        .bind(now_millis)
        .bind(&event.recipient)
        .bind(&event.message_id)
        .bind(&postfix_id)
        .bind(crate::indexable(&event.url))
        .execute(&mut *tx)
        .await?;

    // Campaign sends update the campaign's group; API sends every group.
    sqlx::query(
        "UPDATE bm_contacts SET last_active_at = $2
          WHERE email = $1
            AND ($3 OR group_id = (SELECT group_id FROM email_tasks WHERE id = $4))",
    )
    .bind(&event.recipient)
    .bind(i32::try_from(now_millis / 1000).unwrap_or(i32::MAX))
    .bind(event.campaign_id > API_CAMPAIGN_FLOOR)
    .bind(i32::try_from(event.campaign_id).unwrap_or(0))
    .execute(&mut *tx)
    .await?;
    let (kind, url) = match event.kind {
        EventKind::Open => (OPENED, None),
        EventKind::Click => (CLICKED, Some(event.url.as_str())),
    };
    let mut data = serde_json::json!({
        "recipient": event.recipient,
        "message_id": event.message_id.trim_matches(['<', '>']),
    });
    if event.campaign_id > API_CAMPAIGN_FLOOR {
        data["api_id"] = (event.campaign_id - API_CAMPAIGN_FLOOR).into();
    } else {
        data["campaign_id"] = event.campaign_id.into();
    }
    if let Some(url) = url {
        data["url"] = url.into();
    }
    crate::webhooks::emit(&mut tx, kind, &data, now_millis / 1000).await?;
    tx.commit().await?;
    Ok(true)
}
