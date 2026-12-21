//! Campaign sending, owned by the `campaigns` job (Go:
//! `ProcessEmailTasks`, the task executor and `UpdateTaskJoinMailstat`).
//!
//! The queue is `recipient_info` (see `ferropost_store::campaigns`). A
//! supervisor starts one worker per due campaign; a worker claims small
//! batches, re-reading the campaign before each, so pausing, deleting or
//! changing the speed in the console takes effect within a batch, from any
//! process. Every submission records its outcome itself, and a worker that
//! stops waits for those before handing unsent claims back.
//!
//! Differences from Go: a restart resumes exactly where sending stopped;
//! recipients held back by warmup limits are retried when allowed (Go left
//! them claimed for good); the circuit breaker pauses the campaign in the
//! database, so the console shows it; a missing template or sender mailbox
//! pauses the campaign instead of failing every message; warmup limits use
//! the recipient's provider group (Go passed the group name where an
//! address was expected, so every recipient counted as "other"); one
//! connection pool per campaign replaces a new SMTP session per message;
//! whoever unsubscribed, was blocked or left the group since the campaign
//! was created is skipped; and messages refused for now are tried again,
//! while a mail server that is down only holds the campaign up (Go marked
//! both as failed for good).

pub mod compose;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use ferropost_domain::campaigns::{CIRCUIT_BREAKER, Task, prepare_content, status};
use ferropost_domain::maillog::provider_group;
use ferropost_sender::smtp::{SmtpConfig, SubmitError, Submitter, decode_mailbox_password};
use ferropost_store::PgPool;
use ferropost_store::campaigns as store;
use ferropost_store::warmup::Admission;
use rand::SeedableRng;
use tokio::sync::watch;
use tokio::task::{JoinError, JoinHandle, JoinSet};
use tokio::time::Instant;

use crate::delivery::{MAX_ATTEMPTS, record, retry_delay};
use crate::state::AppState;
use compose::Composer;

/// Job name shared with Go's `timers.OwnedByRust`.
pub const JOB: &str = "campaigns";

const POLL: Duration = Duration::from_secs(5);
const STATS_EVERY: Duration = Duration::from_secs(60);
/// How often a mail server that went away is tried again.
const DOWN_RETRY: Duration = Duration::from_secs(5);
/// How long a campaign waits for it before pausing.
const DOWN_LIMIT: Duration = Duration::from_secs(15 * 60);

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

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
        match store::SenderLock::try_take(&pg, "ferropost:campaigns").await {
            Ok(Some(lock)) => break lock,
            Ok(None) => tracing::info!("another process is sending campaigns; waiting"),
            Err(err) => tracing::warn!(error = %format!("{err:#}"), "campaign sender lock failed"),
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(30)) => {}
            _ = shutdown.changed() => return,
        }
    };
    match store::release_all_claims(&pg).await {
        Ok(0) => {}
        Ok(released) => tracing::info!(
            released,
            "recipients claimed before the restart are queued again"
        ),
        Err(err) => tracing::warn!(error = %format!("{err:#}"), "releasing old claims failed"),
    }

    let running = Arc::new(Mutex::new(HashSet::new()));
    let mut workers = JoinSet::new();
    loop {
        while workers.try_join_next().is_some() {}
        match store::due(&pg, now()).await {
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
    if let Err(err) = store::release_task(&state.store.pg, task_id).await {
        tracing::warn!(task_id, error = %format!("{err:#}"), "releasing claims failed");
    }
    running.lock().expect("running set").remove(&task_id);
}

/// Spaces submissions to Go's rate of 20 per second per thread.
#[derive(Default)]
struct Pace {
    interval: Duration,
    next: Option<Instant>,
}

impl Pace {
    fn set_rate(&mut self, per_second: u32) {
        self.interval = Duration::from_secs(1) / per_second.max(1);
    }

    async fn wait(&mut self) {
        let now = Instant::now();
        let at = self.next.unwrap_or(now).max(now);
        if at > now {
            tokio::time::sleep_until(at).await;
        }
        self.next = Some(at + self.interval);
    }
}

/// How a submission ended; it has recorded this itself.
enum Outcome {
    Sent,
    Failed,
    /// Refused for now; the recipient is back in the queue.
    Deferred(i32),
    /// The mail server is gone; the recipient is back in the queue.
    Unreachable,
}

/// What the finished submissions say about going on.
#[derive(Default)]
struct Health {
    /// Consecutive messages refused.
    failures: u32,
    /// Refusals so far, per recipient in the queue again.
    attempts: HashMap<i32, u32>,
    /// Since when the mail server is unreachable.
    down: Option<Instant>,
}

impl Health {
    fn note(&mut self, joined: Result<Outcome, JoinError>) {
        match joined {
            Ok(Outcome::Sent) => {
                self.failures = 0;
                self.down = None;
            }
            Ok(Outcome::Unreachable) => {
                self.down.get_or_insert_with(Instant::now);
            }
            Ok(Outcome::Deferred(id)) => {
                *self.attempts.entry(id).or_default() += 1;
                self.failures += 1;
            }
            Ok(Outcome::Failed) | Err(_) => self.failures += 1,
        }
    }
}

/// A pooled connection for the campaign's sender, logging in as its
/// mailbox; `None` when the mailbox does not exist.
async fn mailer_for(state: &AppState, task: &Task) -> Result<Option<Submitter>> {
    let pg = &state.store.pg;
    let Some(encoded) = ferropost_store::mailboxes::encoded_password(pg, &task.addresser).await?
    else {
        return Ok(None);
    };
    let config = SmtpConfig {
        host: state.config.smtp_host.clone(),
        port: state.config.smtp_port,
        username: task.addresser.clone(),
        password: decode_mailbox_password(&encoded)?,
    };
    Ok(Some(Submitter::new(config, task.concurrency())?))
}

async fn halt(pg: &PgPool, task_id: i32, why: &str) -> Result<()> {
    tracing::warn!(task_id, "campaign paused: {why}");
    store::halt(pg, task_id).await
}

async fn run(
    state: &AppState,
    task_id: i32,
    in_flight: &mut JoinSet<Outcome>,
    shutdown: &watch::Receiver<bool>,
) -> Result<()> {
    let pg = &state.store.pg;
    let mut mailer: Option<(String, usize, Submitter)> = None;
    let mut pace = Pace::default();
    let mut health = Health::default();
    let mut rng = rand::rngs::StdRng::from_entropy();

    loop {
        if *shutdown.borrow() {
            return Ok(());
        }
        let now = now();
        let Some(task) = store::get(pg, task_id).await? else {
            return Ok(()); // deleted
        };
        let sendable =
            task.task_process == status::NOT_STARTED || task.task_process == status::RUNNING;
        if task.pause == 1 || !sendable || i64::from(task.start_time) > now {
            return Ok(());
        }
        if task.task_process == status::NOT_STARTED {
            // Read it again: it may have been edited until this moment.
            store::start(pg, task_id, now).await?;
            continue;
        }
        let Some(template) = ferropost_store::templates::get(pg, task.template_id).await? else {
            return halt(pg, task_id, "its template no longer exists").await;
        };
        let concurrency = task.concurrency();
        let current = match mailer.take() {
            Some((sender, size, m)) if sender == task.addresser && size == concurrency => m,
            _ => match mailer_for(state, &task).await? {
                Some(m) => m,
                None => return halt(pg, task_id, "the sender has no mailbox, or one imported without a password the server can use").await,
            },
        };
        mailer = Some((task.addresser.clone(), concurrency, current.clone()));
        pace.set_rate(concurrency as u32 * 20);

        if let Some(since) = health.down {
            while let Some(joined) = in_flight.join_next().await {
                health.note(joined);
            }
            if since.elapsed() > DOWN_LIMIT {
                return halt(pg, task_id, "the mail server does not answer").await;
            }
            let mut stop = shutdown.clone();
            tokio::select! {
                () = tokio::time::sleep(DOWN_RETRY) => {}
                _ = stop.changed() => return Ok(()),
            }
            if let Err(SubmitError::Unreachable(err)) = current.check().await {
                tracing::warn!(task_id, error = %format!("{err:#}"), "the mail server does not answer");
                health.down = Some(since);
                mailer = None;
            } else {
                health.down = None;
            }
            continue;
        }
        // Read before every batch, so a campaign can never outrun limits
        // that were set after its worker started.
        let warmup_ip = match store::warmup_ip(pg, task_id).await? {
            Some(recorded) => Some(
                crate::edge::server_public_ip(state)
                    .await
                    .map_or(recorded, |ip| ip.to_string()),
            ),
            None => None,
        };

        let limit = (concurrency * 4).clamp(10, 200) as i64;
        let mut batch = store::claim(pg, task_id, limit, now).await?;
        if batch.is_empty() {
            while let Some(joined) = in_flight.join_next().await {
                health.note(joined);
            }
            if health.down.is_some() {
                continue;
            }
            if health.failures >= CIRCUIT_BREAKER {
                return halt(pg, task_id, "too many submissions failed in a row").await;
            }
            let left = store::remaining(pg, task_id, now).await?;
            if left.finished() {
                if store::complete(pg, task_id, now).await? {
                    tracing::info!(task_id, "campaign completed");
                }
                return Ok(());
            }
            // Only postponed recipients are left.
            let wait = left
                .next_at
                .map_or(1, |at| (i64::from(at) - now).clamp(1, 30));
            let mut stop = shutdown.clone();
            tokio::select! {
                () = tokio::time::sleep(Duration::from_secs(wait as u64)) => {}
                _ = stop.changed() => return Ok(()),
            }
            continue;
        }

        // The queue was filled when the campaign was created: leave out who
        // unsubscribed, was blocked or left the group since.
        let emails: Vec<String> = batch.iter().map(|(_, email)| email.clone()).collect();
        let mailable = store::mailable(pg, task.group_id, &emails).await?;
        let skipped: Vec<i32> = batch
            .iter()
            .filter(|(_, email)| !mailable.contains(email))
            .map(|(id, _)| *id)
            .collect();
        if !skipped.is_empty() {
            store::skip(pg, task_id, &skipped, now).await?;
            batch.retain(|(_, email)| mailable.contains(email));
        }

        let content = prepare_content(&template.content, task.unsubscribe == 1);
        let base_url = crate::base_url::for_sender(state, &task.addresser).await;
        let keys = state.token_keys().await?;
        let composer = Composer {
            task: &task,
            content: &content,
            base_url: &base_url,
            keys: &keys,
            tracking_key: &state.tracking_key,
            now,
        };
        let contacts = store::contacts_for(pg, &emails, task.group_id).await?;

        let mut batch = batch.into_iter().enumerate();
        while let Some((n, (id, email))) = batch.next() {
            if *shutdown.borrow() {
                return Ok(());
            }
            while in_flight.len() >= concurrency {
                if let Some(joined) = in_flight.join_next().await {
                    health.note(joined);
                }
            }
            if health.down.is_some() {
                let mut rest = vec![id];
                rest.extend(batch.map(|(_, (id, _))| id));
                store::release(pg, &rest).await?;
                break;
            }
            if health.failures >= CIRCUIT_BREAKER {
                return halt(pg, task_id, "too many submissions failed in a row").await;
            }
            if let Some(ip) = &warmup_ip {
                let admitted = ferropost_store::warmup::admit(
                    pg,
                    &state.store.redis,
                    ip,
                    provider_group(&email),
                    now,
                )
                .await;
                let retry_in = match admitted {
                    Ok(Admission::Allow) => None,
                    // Spread the retries like Go did.
                    Ok(Admission::Wait(secs)) => Some(secs * 2 * (1 + n as i64 % 10)),
                    Err(err) => {
                        tracing::warn!(task_id, error = %format!("{err:#}"), "warmup check failed");
                        Some(300)
                    }
                };
                if let Some(secs) = retry_in {
                    store::postpone(pg, id, now + secs).await?;
                    continue;
                }
            }
            pace.wait().await;

            let message = composer.compose(&email, contacts.get(&email), &mut rng);
            let attempt = health.attempts.get(&id).copied().unwrap_or(0) + 1;
            let (mailer, pg) = (current.clone(), pg.clone());
            in_flight.spawn(async move {
                let result = mailer.submit(&message).await;
                let at = chrono::Utc::now().timestamp();
                if let Err(err) = &result {
                    tracing::debug!(recipient = %email, error = %format!("{:#}", err.error()), "submission failed");
                }
                match result {
                    Ok(()) => {
                        let message_id = message.message_id.trim_matches(['<', '>']);
                        record("a sent message", id, || {
                            store::mark_sent(&pg, id, message_id, at)
                        })
                        .await;
                        Outcome::Sent
                    }
                    Err(SubmitError::Unreachable(_)) => {
                        record("a recipient to retry", id, || store::postpone(&pg, id, at)).await;
                        Outcome::Unreachable
                    }
                    Err(SubmitError::Temporary(_)) if attempt < MAX_ATTEMPTS => {
                        let again = at + retry_delay(attempt);
                        record("a recipient to retry", id, || {
                            store::postpone(&pg, id, again)
                        })
                        .await;
                        Outcome::Deferred(id)
                    }
                    Err(_) => {
                        record("a failed message", id, || store::mark_failed(&pg, id, at)).await;
                        Outcome::Failed
                    }
                }
            });
            while let Some(joined) = in_flight.try_join_next() {
                health.note(joined);
            }
        }
    }
}

async fn refresh_stats(pg: PgPool, mut shutdown: watch::Receiver<bool>) {
    loop {
        tokio::select! {
            () = tokio::time::sleep(STATS_EVERY) => {}
            _ = shutdown.changed() => return,
        }
        match store::refresh_stats(&pg, now()).await {
            Ok(updated) => tracing::debug!(updated, "campaign stats refreshed"),
            Err(err) => {
                tracing::warn!(error = %format!("{err:#}"), "campaign stats refresh failed")
            }
        }
    }
}
