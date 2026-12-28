//! Campaign sending, owned by the `campaigns` job.
//!
//! The queue is `recipient_info` (see `ferropost_store::campaigns`). A
//! supervisor starts one worker per due campaign; a worker claims small
//! batches, re-reading the campaign before each, so pausing, deleting or
//! changing the speed in the console takes effect within a batch, from any
//! process. Every submission records its outcome itself, and a worker that
//! stops waits for those before handing unsent claims back.
//!
//! A restart resumes exactly where sending stopped; recipients held back by
//! warmup limits are retried when allowed; the circuit breaker pauses the
//! campaign in the database, so the console shows it; a missing template or
//! sender mailbox pauses the campaign instead of failing every message;
//! warmup limits use the recipient's provider group; each campaign has one
//! connection pool; whoever unsubscribed, was blocked or left the group
//! since the campaign was created is skipped; and messages refused for now
//! are tried again, while a mail server that is down, or refuses everyone
//! for now, only holds the campaign up.

mod compose;
mod run;
mod senders;

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ferropost_domain::clock;
use ferropost_store::PgPool;
use ferropost_store::campaigns as store;
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};

use crate::delivery::record;
use crate::state::AppState;
use run::run;

/// Job name, as `runs_job` takes it.
pub const JOB: &str = "campaigns";

const POLL: Duration = Duration::from_secs(5);
const STATS_EVERY: Duration = Duration::from_secs(60);

/// Starts the sender and the stats refresh when this process owns
/// campaigns.
pub fn spawn(state: &AppState, shutdown: watch::Receiver<bool>) -> Vec<JoinHandle<()>> {
    if !state.config.runs_job(JOB) {
        return Vec::new();
    }
    tracing::info!("campaign sender started");
    vec![
        tokio::spawn(supervise(state.clone(), shutdown.clone())),
        tokio::spawn(refresh_stats(state.store.pg.clone(), shutdown)),
    ]
}

async fn supervise(state: AppState, mut shutdown: watch::Receiver<bool>) {
    let pg = state.store.pg.clone();
    // A single sender across processes; the lock lives with the connection.
    let lock = loop {
        match ferropost_store::lock::Lock::try_take(&pg, "ferropost:campaigns").await {
            Ok(Some(lock)) => break lock,
            Ok(None) => tracing::info!("another process is sending campaigns; waiting"),
            Err(err) => tracing::warn!(error = %format!("{err:#}"), "campaign sender lock failed"),
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(30)) => {}
            _ = shutdown.changed() => return,
        }
    };
    // Until the database takes it: nothing else releases these claims.
    record("released recipients", 0, || async {
        let released = store::release_all_claims(&pg).await?;
        if released > 0 {
            tracing::info!(
                released,
                "recipients claimed before the restart are queued again"
            );
        }
        Ok(())
    })
    .await;

    let running = Arc::new(Mutex::new(HashSet::new()));
    let mut workers = JoinSet::new();
    loop {
        while workers.try_join_next().is_some() {}
        match store::due(&pg, clock::now()).await {
            Ok(ids) => {
                for id in ids {
                    if running.lock().expect("running set").insert(id) {
                        workers.spawn(worker(state.clone(), id, shutdown.clone(), running.clone()));
                    }
                }
            }
            Err(err) => tracing::warn!(error = %format!("{err:#}"), "listing due campaigns failed"),
        }
        tokio::select! {
            () = tokio::time::sleep(POLL) => {}
            _ = shutdown.changed() => break,
        }
    }
    while workers.join_next().await.is_some() {}
    if let Err(err) = lock.release().await {
        tracing::debug!(error = %format!("{err:#}"), "campaign sender unlock failed");
    }
}

async fn worker(
    state: AppState,
    task_id: i32,
    shutdown: watch::Receiver<bool>,
    running: Arc<Mutex<HashSet<i32>>>,
) {
    let mut in_flight = JoinSet::new();
    let result = run(&state, task_id, &mut in_flight, &shutdown).await;
    // Submissions record their own outcome; wait for them before handing
    // unsent claims back, so nothing is sent twice.
    while in_flight.join_next().await.is_some() {}
    if let Err(err) = &result {
        tracing::warn!(task_id, error = %format!("{err:#}"), "campaign sending stopped");
    }
    // Claims left behind would never be sent, nor the campaign completed.
    record("released recipients", task_id, || async {
        store::release_task(&state.store.pg, task_id)
            .await
            .map(drop)
    })
    .await;
    running.lock().expect("running set").remove(&task_id);
}

async fn refresh_stats(pg: PgPool, mut shutdown: watch::Receiver<bool>) {
    loop {
        tokio::select! {
            () = tokio::time::sleep(STATS_EVERY) => {}
            _ = shutdown.changed() => return,
        }
        match store::refresh_stats(&pg, clock::now()).await {
            Ok(updated) => tracing::debug!(updated, "campaign stats refreshed"),
            Err(err) => {
                tracing::warn!(error = %format!("{err:#}"), "campaign stats refresh failed")
            }
        }
    }
}

/// Name of the link added to mails without one: in the console's language,
/// as the reader's is not known.
pub(crate) async fn unsubscribe_text(state: &AppState) -> String {
    let lang = crate::lang::console(state).await.unwrap_or_default();
    state.i18n.tr(&lang, "Unsubscribe", &[])
}
