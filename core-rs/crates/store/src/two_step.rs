//! Two-step sign-in of console accounts (`account_two_step`).

use anyhow::Result;
use sqlx::PgPool;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TwoStep {
    pub secret: String,
    pub enabled: bool,
    pub last_step: i64,
    /// Unused recovery codes.
    pub recovery_left: i32,
}

/// `None` when the account never set it up.
pub async fn get(pg: &PgPool, account_id: i64) -> Result<Option<TwoStep>> {
    Ok(sqlx::query_as(
        "SELECT secret, enabled = 1 AS enabled, last_step, cardinality(recovery) AS recovery_left
           FROM account_two_step WHERE account_id = $1",
    )
    .bind(account_id as i32)
    .fetch_optional(pg)
    .await?)
}

/// Starts setting it up with a new secret. `false` when it is on already.
pub async fn begin(pg: &PgPool, account_id: i64, secret: &str, now: i64) -> Result<bool> {
    let done = sqlx::query(
        "INSERT INTO account_two_step (account_id, secret, create_time) VALUES ($1, $2, $3)
         ON CONFLICT (account_id) DO UPDATE
            SET secret = EXCLUDED.secret, last_step = 0, create_time = EXCLUDED.create_time
          WHERE account_two_step.enabled = 0",
    )
    .bind(account_id as i32)
    .bind(secret)
    .bind(now)
    .execute(pg)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Turns it on after the first code, of time step `step` of `secret`.
pub async fn enable(
    pg: &PgPool,
    account_id: i64,
    secret: &str,
    step: i64,
    recovery: &[String],
) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE account_two_step SET enabled = 1, last_step = $3, recovery = $4
          WHERE account_id = $1 AND enabled = 0 AND secret = $2",
    )
    .bind(account_id as i32)
    .bind(secret)
    .bind(step)
    .bind(recovery)
    .execute(pg)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Uses the code of a time step up. `false` when it was used before, also by
/// a request at the same moment.
pub async fn use_step(pg: &PgPool, account_id: i64, step: i64) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE account_two_step SET last_step = $2
          WHERE account_id = $1 AND enabled = 1 AND last_step < $2",
    )
    .bind(account_id as i32)
    .bind(step)
    .execute(pg)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Uses a recovery code up. `false` when there is no such code (any more).
pub async fn use_recovery(pg: &PgPool, account_id: i64, hash: &str) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE account_two_step SET recovery = array_remove(recovery, $2)
          WHERE account_id = $1 AND enabled = 1 AND $2 = ANY(recovery)",
    )
    .bind(account_id as i32)
    .bind(hash)
    .execute(pg)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Turns it off.
pub async fn remove(pg: &PgPool, account_id: i64) -> Result<()> {
    sqlx::query("DELETE FROM account_two_step WHERE account_id = $1")
        .bind(account_id as i32)
        .execute(pg)
        .await?;
    Ok(())
}
