//! Once a day, deletes delivery, open and click statistics older than the
//! console's setting (two years unless changed; 0 keeps everything).
//!
//! Who a campaign or the send API wrote to stays: the unsubscribe links in
//! those messages are checked against it.
//!
//! Return addresses of forwarded mail go 30 days after their last use: no
//! bounce comes that late.

use std::time::Duration;

use ferropost_domain::clock;
use sqlx::PgPool;
use tokio::sync::watch;

/// Job name, as `FERROPOST_RUST_JOBS` takes it.
pub const JOB: &str = "statistics_retention";
const EVERY: Duration = Duration::from_secs(24 * 3600);
/// Rows deleted at once: short locks, and room for vacuum in between.
const BATCH: i64 = 5000;
const DAY_MILLIS: i64 = 24 * 3600 * 1000;

/// Deletes what is too old at `now_millis`; returns how many rows went.
pub async fn tidy(pg: &PgPool, now_millis: i64, batch: i64) -> anyhow::Result<u64> {
    let days = ferropost_store::maillog::retention_days(pg).await?;
    if days == 0 {
        return Ok(0);
    }
    let before = now_millis - i64::from(days) * DAY_MILLIS;
    let mut deleted = 0;
    for table in ferropost_store::maillog::STATISTICS {
        loop {
            let gone = ferropost_store::maillog::delete_before(pg, table, before, batch).await?;
            deleted += gone;
            if gone < batch.unsigned_abs() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    Ok(deleted)
}

pub async fn run(pg: PgPool, mut shutdown: watch::Receiver<bool>) {
    let mut wait = Duration::from_secs(900);
    loop {
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            _ = shutdown.changed() => return,
        }
        wait = EVERY;
        tokio::select! {
            done = tidy(&pg, clock::now_millis(), BATCH) => match done {
                Ok(0) => {}
                Ok(rows) => tracing::info!(rows, "old statistics deleted"),
                Err(err) => tracing::warn!(error = %format!("{err:#}"), "old statistics not deleted"),
            },
            _ = shutdown.changed() => return,
        }
        if let Err(err) = ferropost_store::maillog::delete_old_forwards(&pg).await {
            tracing::warn!(error = %format!("{err:#}"), "old return addresses not deleted");
        }
    }
}
