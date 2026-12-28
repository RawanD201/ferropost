//! A lock that one process of all has: for queues and passes that must not
//! run twice at the same time.

use anyhow::Result;
use sqlx::{PgPool, Postgres};

/// Held while this value (and its connection) lives.
pub struct Lock(sqlx::pool::PoolConnection<Postgres>, &'static str);

impl Lock {
    /// `None` when another process has it. `name` says what it protects
    /// (`ferropost:campaigns`, ...).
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
