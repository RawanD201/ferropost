//! Sending mail queued through the send API, owned by the `api_mail` job.
//!
//! A single sender (advisory lock) works the queue continuously, woken as
//! soon as the API queues mail, and every message is recorded as it is
//! submitted, so none goes out twice. Mail refused for now is tried again,
//! and the queue waits while the mail server is down.

mod batch;

use std::collections::HashMap;
use std::time::Duration;

use ferropost_domain::clock;
use ferropost_store::PgPool;
use ferropost_store::campaigns::SenderLock;
use ferropost_store::send_api::{self as store, Queued};
use tokio::sync::watch;
use tokio::task::{JoinError, JoinHandle, JoinSet};

use crate::delivery::record;
use crate::state::AppState;

/// Job name, as `runs_job` takes it.
pub const JOB: &str = "api_mail";

const BATCH: i64 = 200;
const IDLE: Duration = Duration::from_secs(2);
/// Longest wait between tries while the mail server is down.
const DOWN_WAIT: Duration = Duration::from_secs(60);

pub fn spawn(state: &AppState, shutdown: watch::Receiver<bool>) -> Vec<JoinHandle<()>> {
    if !state.config.runs_job(JOB) {
        return Vec::new();
    }
    tracing::info!("API mail sender started");
    vec![tokio::spawn(run(state.clone(), shutdown))]
}

/// How a submission ended; it has recorded this itself.
enum Outcome {
    Settled(i32),
    /// Refused for now and back in the queue.
    Deferred(i32),
    /// The mail server is gone; the message is back in the queue.
    Unreachable,
}

/// What the finished submissions say about going on.
#[derive(Default)]
struct Health {
    /// Refusals so far, per message in the queue again.
    attempts: HashMap<i32, u32>,
    down: bool,
}

impl Health {
    fn note(&mut self, joined: Result<Outcome, JoinError>) {
        match joined {
            Ok(Outcome::Settled(id)) => {
                self.attempts.remove(&id);
            }
            Ok(Outcome::Deferred(id)) => *self.attempts.entry(id).or_default() += 1,
            Ok(Outcome::Unreachable) => self.down = true,
            Err(_) => {}
        }
    }
}

async fn run(state: AppState, mut shutdown: watch::Receiver<bool>) {
    let pg = state.store.pg.clone();
    let Some(lock) = take_lock(&pg, &mut shutdown).await else {
        return;
    };
    release_claims(&pg).await;
    drop_contents(&pg, None).await;
    let mut health = Health::default();
    let mut wait = IDLE;
    while !*shutdown.borrow() {
        let pause = match store::claim(&pg, BATCH, clock::now()).await {
            Ok(batch) if !batch.is_empty() => {
                if work(&state, batch, &mut health, &shutdown).await {
                    wait = IDLE;
                    continue;
                }
                release_claims(&pg).await;
                let pause = wait;
                wait = (wait * 2).min(DOWN_WAIT);
                Some(pause)
            }
            Ok(_) => None,
            Err(err) => {
                tracing::warn!(error = %format!("{err:#}"), "claiming API mail failed");
                // The claim may have been made and only its answer lost.
                release_claims(&pg).await;
                None
            }
        };
        tokio::select! {
            () = tokio::time::sleep(pause.unwrap_or(IDLE)) => {}
            () = state.api_mail_queued.notified(), if pause.is_none() => {}
            _ = shutdown.changed() => break,
        }
    }
    if let Err(err) = lock.release().await {
        tracing::debug!(error = %format!("{err:#}"), "API mail sender unlock failed");
    }
}

/// Waits until no other process sends API mail; `None` at shutdown.
async fn take_lock(pg: &PgPool, shutdown: &mut watch::Receiver<bool>) -> Option<SenderLock> {
    loop {
        match SenderLock::try_take(pg, "ferropost:api_mail").await {
            Ok(Some(lock)) => return Some(lock),
            Ok(None) => tracing::info!("another process is sending API mail; waiting"),
            Err(err) => tracing::warn!(error = %format!("{err:#}"), "API mail sender lock failed"),
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(30)) => {}
            _ = shutdown.changed() => return None,
        }
    }
}

/// Queues again what was claimed and not sent, at the start and after a
/// batch that stopped early. Repeated until the database takes it: claimed
/// mail would never be sent.
async fn release_claims(pg: &PgPool) {
    record("released API mail", 0, || async {
        let released = store::release_claims(pg).await?;
        if released > 0 {
            tracing::info!(released, "claimed API mail is queued again");
        }
        Ok(())
    })
    .await;
}

/// Removes what calls gave once it is sent: of these contents, or of all.
/// What this misses goes at the next start.
async fn drop_contents(pg: &PgPool, ids: Option<&[i64]>) {
    if let Err(err) = store::drop_contents(pg, ids).await {
        tracing::warn!(error = %format!("{err:#}"), "removing sent API contents failed");
    }
}

/// Sends a batch; `false` when the queue has to wait before the next.
async fn work(
    state: &AppState,
    batch: Vec<Queued>,
    health: &mut Health,
    shutdown: &watch::Receiver<bool>,
) -> bool {
    let mut contents: Vec<i64> = batch.iter().filter_map(|r| r.content_id).collect();
    contents.dedup();
    let mut in_flight = JoinSet::new();
    let result = batch::send(state, batch, health, &mut in_flight, shutdown).await;
    // Submissions record their own outcome; wait for them before handing
    // unsent claims back, so nothing is sent twice.
    while let Some(joined) = in_flight.join_next().await {
        health.note(joined);
    }
    if !contents.is_empty() {
        drop_contents(&state.store.pg, Some(&contents)).await;
    }
    if let Err(err) = &result {
        tracing::warn!(error = %format!("{err:#}"), "API mail batch failed");
    }
    let down = std::mem::take(&mut health.down);
    if down {
        tracing::warn!("the mail server does not answer; API mail waits");
    }
    result.is_ok() && !down
}
