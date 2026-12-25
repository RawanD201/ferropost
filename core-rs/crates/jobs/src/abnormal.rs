//! Recording recipients that bounce: each address that bounced since the
//! last pass counts one more failure, so campaigns stop mailing it after
//! three.

use std::time::Duration;

use anyhow::Result;
use ferropost_domain::clock;
use ferropost_store::abnormal::{self, source};
use sqlx::PgPool;
use tokio::sync::watch;

const EVERY: Duration = Duration::from_secs(30 * 60);
/// The size of `abnormal_recipient.recipient`.
const MAX_RECIPIENT: usize = 320;
const LAST_RUN: &str = "abnormal_recipient_last_time";

pub async fn run(pg: PgPool, mut shutdown: watch::Receiver<bool>) {
    loop {
        tokio::select! {
            () = tokio::time::sleep(EVERY) => {}
            _ = shutdown.changed() => return,
        }
        if let Err(err) = pass(&pg, clock::now()).await {
            tracing::warn!(error = %format!("{err:#}"), "bounce statistics pass failed");
        }
    }
}

/// One pass up to `now`, or up to where the mail log has been stored: later
/// bounces are left to the next pass. Returns how many addresses were
/// counted.
pub async fn pass(pg: &PgPool, now: i64) -> Result<u64> {
    if !abnormal::automatic(pg).await? {
        return Ok(0);
    }
    // More lines of the newest second may still come.
    let until = match ferropost_store::maillog::newest_stored(pg).await? {
        0 => now,
        newest => now.min(newest / 1000 - 1),
    };
    let since = ferropost_store::options::get(pg, LAST_RUN)
        .await?
        .and_then(|v| v.trim().parse::<i64>().ok())
        .unwrap_or(until - 30 * 60);
    if until <= since {
        return Ok(0);
    }
    let mut bounced = abnormal::bounced_between(pg, since, until).await?;
    // One the table cannot hold would fail this pass and every later one.
    bounced.retain(|(recipient, _)| recipient.chars().count() <= MAX_RECIPIENT);
    let counted = abnormal::record_failures(
        pg,
        &bounced,
        source::BOUNCES,
        "Automatic statistics",
        1,
        now as i32,
    )
    .await?;
    ferropost_store::options::set(pg, LAST_RUN, &until.to_string()).await?;
    Ok(counted)
}
