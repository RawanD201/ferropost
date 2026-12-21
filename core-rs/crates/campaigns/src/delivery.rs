//! What the campaign and send-API senders share: when a refused message is
//! tried again, and recording outcomes so that a database hiccup cannot
//! make a message go out twice.

use std::time::Duration;

use anyhow::Result;

/// Submissions of one message before it counts as failed.
pub const MAX_ATTEMPTS: u32 = 6;

/// Seconds until a message refused for the `attempt`-th time is tried
/// again (Go never retried).
pub fn retry_delay(attempt: u32) -> i64 {
    match attempt {
        0 | 1 => 60,
        2 => 5 * 60,
        3 => 15 * 60,
        4 => 3600,
        _ => 4 * 3600,
    }
}

/// Repeats a write until the database takes it. A message that was handed
/// to Postfix but not recorded stays claimed, and would be sent again once
/// its claim is released.
pub async fn record<F, Fut>(what: &str, id: i32, write: F)
where
    F: Fn() -> Fut,
    Fut: Future<Output = Result<()>>,
{
    let mut wait = Duration::from_secs(1);
    while let Err(err) = write().await {
        tracing::warn!(id, error = %format!("{err:#}"), "{what} not recorded; trying again");
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(Duration::from_secs(60));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn delays_grow() {
        let delays: Vec<i64> = (1..MAX_ATTEMPTS).map(retry_delay).collect();
        assert_eq!(delays, [60, 300, 900, 3600, 14_400]);
    }

    #[tokio::test]
    async fn a_failed_write_is_repeated() {
        let calls = AtomicU32::new(0);
        record("test", 1, || async {
            match calls.fetch_add(1, Ordering::SeqCst) {
                0 => anyhow::bail!("database gone"),
                _ => Ok(()),
            }
        })
        .await;
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
