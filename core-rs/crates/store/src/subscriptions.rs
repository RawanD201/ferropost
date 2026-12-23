//! Subscribe and unsubscribe flows (`bm_contacts`, `unsubscribe_records`).

use anyhow::Result;
use ferropost_domain::groups::ContactGroup;
use ferropost_domain::webhooks::{SUBSCRIBED, UNSUBSCRIBED};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};

/// A group by its public subscribe token. An empty token matches nothing:
/// groups created before tokens existed have none.
pub async fn group_by_token(pg: &PgPool, token: &str) -> Result<Option<ContactGroup>> {
    if token.trim().is_empty() {
        return Ok(None);
    }
    let id =
        sqlx::query_scalar::<_, i32>("SELECT id FROM bm_contact_groups WHERE token = $1 LIMIT 1")
            .bind(token)
            .fetch_optional(pg)
            .await?;
    match id {
        Some(id) => crate::groups::get(pg, id).await,
        None => Ok(None),
    }
}

/// `(active, status)` of an address in a group, in any letter case. Stored
/// more than once, it has left the group when any of them has: that is how
/// campaigns see it.
pub async fn membership(pg: &PgPool, email: &str, group_id: i32) -> Result<Option<(i32, i32)>> {
    Ok(sqlx::query_as::<_, (i32, i32)>(
        "SELECT MIN(COALESCE(active, 0)), MAX(COALESCE(status, 0)) FROM bm_contacts
          WHERE lower(email) = lower($1) AND group_id = $2
         HAVING COUNT(*) > 0",
    )
    .bind(email)
    .bind(group_id)
    .fetch_optional(pg)
    .await?)
}

/// Whether the address gets this group's mail: subscribed and confirmed.
async fn is_subscribed(conn: &mut PgConnection, email: &str, group_id: i32) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM bm_contacts WHERE lower(email) = lower($1)
                           AND group_id = $2 AND active = 1 AND status = 1)",
    )
    .bind(email)
    .bind(group_id)
    .fetch_one(conn)
    .await?)
}

/// Commits a change to a contact, and tells webhooks when it subscribed them.
async fn commit_subscription(
    mut tx: Transaction<'_, Postgres>,
    before: bool,
    email: &str,
    group_id: i32,
    now: i32,
) -> Result<()> {
    if !before && is_subscribed(&mut tx, email, group_id).await? {
        let data = serde_json::json!({"email": email, "group_id": group_id});
        crate::webhooks::emit(&mut tx, SUBSCRIBED, &data, i64::from(now)).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Adds the address with `status` 0 pending / 1 confirmed. One already in
/// the group (in any letter case) only gets the new status: the form is public, so what it
/// submits must not change an existing contact's attributes.
pub async fn upsert_subscriber(
    pg: &PgPool,
    email: &str,
    group_id: i32,
    attribs: &serde_json::Value,
    status: i32,
    now: i32,
) -> Result<()> {
    let mut tx = pg.begin().await?;
    let before = is_subscribed(&mut tx, email, group_id).await?;
    sqlx::query(
        "WITH known AS (
             UPDATE bm_contacts SET status = $3, last_active_at = $5
              WHERE lower(email) = lower($1) AND group_id = $2
             RETURNING id
         )
         INSERT INTO bm_contacts (email, group_id, active, status, attribs, create_time, last_active_at)
         SELECT $1, $2, 1, $3, $4, $5, $5 WHERE NOT EXISTS (SELECT 1 FROM known)
         ON CONFLICT (group_id, email) DO UPDATE
            SET status = EXCLUDED.status,
                last_active_at = EXCLUDED.last_active_at",
    )
    .bind(email)
    .bind(group_id)
    .bind(status)
    .bind(attribs)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    commit_subscription(tx, before, email, group_id, now).await
}

/// Marks the address subscribed and confirmed.
pub async fn confirm(pg: &PgPool, email: &str, group_id: i32, now: i32) -> Result<()> {
    let mut tx = pg.begin().await?;
    let before = is_subscribed(&mut tx, email, group_id).await?;
    sqlx::query(
        "UPDATE bm_contacts SET status = 1, active = 1, last_active_at = $3
          WHERE lower(email) = lower($1) AND group_id = $2",
    )
    .bind(email)
    .bind(group_id)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    commit_subscription(tx, before, email, group_id, now).await
}

/// Unsubscribes an address from groups and records it for each group it was
/// subscribed to, in one statement. The link can be posted again and again
/// with any group IDs, which must not add records.
pub async fn unsubscribe(
    pg: &PgPool,
    email: &str,
    group_ids: &[i32],
    template_id: i64,
    task_id: i64,
    now: i32,
) -> Result<()> {
    let mut tx = pg.begin().await?;
    let gone: Vec<(String, i32)> = sqlx::query_as(
        "WITH gone AS (
             UPDATE bm_contacts SET active = 0, last_active_at = $5
              WHERE lower(email) = lower($1) AND group_id = ANY($2) AND active IS DISTINCT FROM 0
             RETURNING email, group_id
         )
         INSERT INTO unsubscribe_records (email, group_id, template_id, task_id, unsubscribe_time)
         SELECT email, group_id, $3, $4, $5 FROM gone
         RETURNING email, group_id",
    )
    .bind(email)
    .bind(group_ids)
    .bind(i32::try_from(template_id).unwrap_or(0))
    .bind(i32::try_from(task_id).unwrap_or(0))
    .bind(now)
    .fetch_all(&mut *tx)
    .await?;
    for (email, group_id) in gone {
        let data = serde_json::json!({"email": email, "group_id": group_id});
        crate::webhooks::emit(&mut tx, UNSUBSCRIBED, &data, i64::from(now)).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Groups an address is subscribed to, for the unsubscribe page.
pub async fn subscribed_groups(pg: &PgPool, email: &str) -> Result<Vec<(i32, String)>> {
    Ok(sqlx::query_as::<_, (i32, String)>(
        "SELECT DISTINCT g.id, g.name FROM bm_contacts c JOIN bm_contact_groups g ON g.id = c.group_id
          WHERE lower(c.email) = lower($1) AND c.active = 1 ORDER BY g.id",
    )
    .bind(email)
    .fetch_all(pg)
    .await?)
}

/// Extra evidence for a legacy (forgeable) unsubscribe token: the campaign
/// it names was sent to this address (send-API mail has the API's ID there,
/// so a delivery through that API counts too), or, without a campaign, the
/// address is in the group.
pub async fn legacy_token_plausible(
    pg: &PgPool,
    email: &str,
    task_id: i64,
    group_id: i64,
) -> Result<bool> {
    let sql = if task_id > 0 {
        "SELECT EXISTS (SELECT 1 FROM recipient_info WHERE task_id = $2 AND recipient = $1)
             OR EXISTS (SELECT 1 FROM api_mail_logs WHERE api_id = $2 AND recipient = $1)"
    } else {
        "SELECT EXISTS (SELECT 1 FROM bm_contacts WHERE email = $1 AND group_id = $3)"
    };
    Ok(sqlx::query_scalar::<_, bool>(sql)
        .bind(email)
        .bind(i32::try_from(task_id).unwrap_or(0))
        .bind(i32::try_from(group_id).unwrap_or(0))
        .fetch_one(pg)
        .await?)
}

/// Attributes and state of the address's first contact row, for
/// personalising system mail.
pub async fn first_contact(
    pg: &PgPool,
    email: &str,
) -> Result<Option<(serde_json::Value, i32, i32)>> {
    Ok(sqlx::query_as::<_, (serde_json::Value, i32, i32)>(
        "SELECT COALESCE(attribs, '{}'::jsonb), COALESCE(active, 0), COALESCE(status, 0)
           FROM bm_contacts WHERE lower(email) = lower($1) ORDER BY id LIMIT 1",
    )
    .bind(email)
    .fetch_optional(pg)
    .await?)
}

/// The domain system mail is sent from: the configured one, else the
/// oldest active domain (which is then saved).
pub async fn default_sender_domain(pg: &PgPool) -> Result<Option<String>> {
    use crate::options::DEFAULT_SENDER_DOMAIN;
    if let Some(domain) = crate::options::get_string(pg, DEFAULT_SENDER_DOMAIN).await? {
        return Ok(Some(domain));
    }
    let oldest = crate::domains::first_active(pg).await?;
    if let Some(domain) = &oldest {
        crate::options::set_string(pg, DEFAULT_SENDER_DOMAIN, domain).await?;
    }
    Ok(oldest)
}

/// Sender address of a campaign.
pub async fn task_sender(pg: &PgPool, task_id: i64) -> Result<Option<String>> {
    Ok(
        sqlx::query_scalar::<_, String>("SELECT addresser FROM email_tasks WHERE id = $1")
            .bind(i32::try_from(task_id).unwrap_or(0))
            .fetch_optional(pg)
            .await?,
    )
}
