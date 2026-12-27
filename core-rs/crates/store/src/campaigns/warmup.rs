//! Campaigns tied to the warmup of a sending IP (`bm_campaign_warmup`).

use anyhow::Result;
use sqlx::{PgConnection, PgPool};

/// Campaigns among `ids` tied to the sender IP warmup.
pub async fn warmup_campaigns(pg: &PgPool, ids: &[i32]) -> Result<Vec<i32>> {
    let ids: Vec<i64> = ids.iter().map(|&i| i64::from(i)).collect();
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT task_id FROM bm_campaign_warmup WHERE task_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(pg)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|i| i32::try_from(i).ok())
        .collect())
}

/// The sending IP whose warmup limits a campaign is bound to, `None`
/// without warmup.
pub async fn warmup_ip(pg: &PgPool, task_id: i32) -> Result<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(w.sender_ip, '') FROM bm_campaign_warmup c
           LEFT JOIN bm_sender_ip_warmup w ON w.id = c.warmup_id
          WHERE c.task_id = $1 ORDER BY c.id LIMIT 1",
    )
    .bind(i64::from(task_id))
    .fetch_optional(pg)
    .await?)
}

/// Ties a campaign to an IP's warmup.
pub(crate) async fn associate_warmup(
    conn: &mut PgConnection,
    task_id: i32,
    warmup_id: i32,
) -> Result<()> {
    sqlx::query(
        "WITH upd AS (UPDATE bm_campaign_warmup SET warmup_id = $2 WHERE task_id = $1 RETURNING id)
         INSERT INTO bm_campaign_warmup (task_id, warmup_id)
         SELECT $1, $2 WHERE NOT EXISTS (SELECT 1 FROM upd)",
    )
    .bind(i64::from(task_id))
    .bind(i64::from(warmup_id))
    .execute(conn)
    .await?;
    Ok(())
}

pub(crate) async fn dissociate_warmup(conn: &mut PgConnection, task_id: i32) -> Result<()> {
    let ended = sqlx::query("DELETE FROM bm_campaign_warmup WHERE task_id = $1")
        .bind(i64::from(task_id))
        .execute(&mut *conn)
        .await?
        .rows_affected();
    if ended == 0 {
        return Ok(());
    }
    // Whom the limits postponed, up to a day, may be mailed now.
    sqlx::query(
        "UPDATE recipient_info SET sent_time = 0
          WHERE task_id = $1 AND is_sent = 0 AND sent_time > 0",
    )
    .bind(task_id)
    .execute(conn)
    .await?;
    Ok(())
}
