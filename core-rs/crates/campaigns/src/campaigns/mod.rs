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

pub mod compose;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use ferropost_domain::campaigns::{CIRCUIT_BREAKER, Task, prepare_content, status};
use ferropost_domain::send_api::Attachment;
use ferropost_domain::warmup::warmup_group;
use ferropost_sender::smtp::{SmtpConfig, SubmitError, Submitter, decode_mailbox_password};
use ferropost_store::PgPool;
use ferropost_store::campaigns as store;
use ferropost_store::warmup::Admission;
use tokio::sync::watch;
use tokio::task::{JoinError, JoinHandle, JoinSet};
use tokio::time::Instant;

use crate::delivery::{MAX_ATTEMPTS, record, retry_delay};
use crate::state::AppState;
use compose::Composer;

/// Job name, as `runs_job` takes it.
pub const JOB: &str = "campaigns";

const POLL: Duration = Duration::from_secs(5);
const STATS_EVERY: Duration = Duration::from_secs(60);
/// How often a mail server that went away, or refuses everyone for now, is
/// tried again.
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
    // Claims left behind would never be sent, nor the campaign completed.
    record("released recipients", task_id, || async {
        store::release_task(&state.store.pg, task_id)
            .await
            .map(drop)
    })
    .await;
    running.lock().expect("running set").remove(&task_id);
}

/// A longer time between messages is waited out before claiming the next, so
/// that a pause or an edit takes effect meanwhile.
const LONG_INTERVAL: Duration = Duration::from_secs(1);
/// How often the campaign is read again then.
const RECHECK: Duration = Duration::from_secs(5);

/// Spaces submissions ([`Task::send_interval`]).
#[derive(Default)]
struct Pace {
    interval: Duration,
    last: Option<Instant>,
}

impl Pace {
    /// Time left until the next message may go.
    fn left(&self) -> Duration {
        self.last.map_or(Duration::ZERO, |last| {
            (last + self.interval).saturating_duration_since(Instant::now())
        })
    }

    async fn wait(&mut self) {
        let at = Instant::now() + self.left();
        tokio::time::sleep_until(at).await;
        self.last = Some(at);
    }

    /// How many recipients to claim at once, `most` when sending fast.
    fn batch(&self, most: i64) -> i64 {
        if self.interval.is_zero() {
            return most;
        }
        ((RECHECK.as_secs_f64() / self.interval.as_secs_f64()) as i64).clamp(1, most)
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
    /// Consecutive messages refused for good.
    failures: u32,
    /// Consecutive messages refused for now.
    deferrals: u32,
    /// Since when everyone is refused for now (Rspamd is restarting, say).
    refusing: Option<Instant>,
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
                self.deferrals = 0;
                self.refusing = None;
                self.down = None;
            }
            Ok(Outcome::Unreachable) => {
                self.down.get_or_insert_with(Instant::now);
            }
            Ok(Outcome::Deferred(id)) => {
                *self.attempts.entry(id).or_default() += 1;
                self.deferrals += 1;
                if self.deferrals >= CIRCUIT_BREAKER {
                    self.refusing.get_or_insert_with(Instant::now);
                }
            }
            Ok(Outcome::Failed) | Err(_) => self.failures += 1,
        }
    }

    /// Whether to wait before submitting more.
    fn must_wait(&self) -> bool {
        self.down.is_some() || self.deferrals >= CIRCUIT_BREAKER
    }
}

/// Recipients at most this many seconds ahead get a turn of their own:
/// limits rise from day to day.
const TURNS_AHEAD: i64 = 3600;

/// Providers whose warmup limit is reached. Their other recipients are put
/// off without asking again, each to its own turn: a long list would
/// otherwise come back every few minutes for a handful of places.
#[derive(Default)]
struct Held(HashMap<&'static str, Hold>);

struct Hold {
    /// Until when nobody is let through.
    until: i64,
    /// When the next recipient put off gets its turn.
    turn: i64,
    /// Seconds from one turn to the next.
    every: i64,
}

impl Held {
    /// The hourly limit is reached; it lets one through every so often.
    fn hold(&mut self, provider: &'static str, now: i64, every: i64) -> i64 {
        let turn = self
            .0
            .get(provider)
            .map_or(now, |h| h.turn.clamp(now, now + TURNS_AHEAD))
            + every;
        self.0.insert(
            provider,
            Hold {
                until: now + every,
                turn,
                every,
            },
        );
        turn
    }

    /// The daily limit is reached.
    fn until(&mut self, provider: &'static str, until: i64) -> i64 {
        self.0.insert(
            provider,
            Hold {
                until,
                turn: until,
                every: 0,
            },
        );
        until
    }

    /// When a recipient at the provider gets its turn, while it is held.
    fn later(&mut self, provider: &'static str, now: i64) -> Option<i64> {
        let hold = self.0.get_mut(provider).filter(|h| h.until > now)?;
        hold.turn = (hold.turn + hold.every).min(hold.until.max(now + TURNS_AHEAD));
        Some(hold.turn)
    }
}

/// The campaign's mailboxes, which send in turn.
struct Senders {
    concurrency: usize,
    list: Vec<Sender>,
}

#[derive(Clone)]
struct Sender {
    address: String,
    mailer: Submitter,
}

impl Senders {
    fn serve(&self, task: &Task) -> bool {
        self.concurrency == task.concurrency()
            && self.list.iter().map(|s| &s.address).eq(task.senders())
    }
}

/// Connections for all senders, or the first that has no mailbox.
async fn senders_for(state: &AppState, task: &Task) -> Result<Result<Senders, String>> {
    let mut list = Vec::new();
    for address in task.senders() {
        let Some(mailer) = mailer_for(state, task, address).await? else {
            return Ok(Err(address.to_owned()));
        };
        list.push(Sender {
            address: address.to_owned(),
            mailer,
        });
    }
    Ok(Ok(Senders {
        concurrency: task.concurrency(),
        list,
    }))
}

/// A pooled connection for a sender, logging in as its mailbox; `None` when
/// the mailbox does not exist.
async fn mailer_for(state: &AppState, task: &Task, address: &str) -> Result<Option<Submitter>> {
    let pg = &state.store.pg;
    let Some(encoded) = ferropost_store::mailboxes::encoded_password(pg, address).await? else {
        return Ok(None);
    };
    let config = SmtpConfig {
        host: state.config.smtp_host.clone(),
        port: state.config.smtp_port,
        username: address.to_owned(),
        password: decode_mailbox_password(&encoded)?,
    };
    Ok(Some(Submitter::new(config, task.concurrency())?))
}

async fn halt(pg: &PgPool, task_id: i32, why: &str) -> Result<()> {
    halt_about(pg, task_id, why, "").await
}

/// Pauses the campaign; `about` takes the place of `{}` in the reason.
async fn halt_about(pg: &PgPool, task_id: i32, why: &str, about: &str) -> Result<()> {
    tracing::warn!(task_id, about, "campaign paused: {why}");
    store::halt(pg, task_id, why, about).await
}

async fn run(
    state: &AppState,
    task_id: i32,
    in_flight: &mut JoinSet<Outcome>,
    shutdown: &watch::Receiver<bool>,
) -> Result<()> {
    let pg = &state.store.pg;
    let mut senders: Option<Senders> = None;
    // Read once: a campaign cannot be edited while it is being sent.
    let mut attachments: Option<Arc<[Attachment]>> = None;
    let mut pace = Pace::default();
    let mut resumed = false;
    let mut health = Health::default();
    let mut held = Held::default();
    let mut rng = rand::make_rng::<rand::rngs::StdRng>();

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
            return halt(pg, task_id, "The template no longer exists").await;
        };
        let concurrency = task.concurrency();
        let current = match senders.take().filter(|s| s.serve(&task)) {
            Some(same) => same,
            None => match senders_for(state, &task).await? {
                Ok(new) => new,
                Err(address) => {
                    let why =
                        "{} has no mailbox, or one imported without a password the server can use";
                    return halt_about(pg, task_id, why, &address).await;
                }
            },
        };
        let from = current.list.clone();
        senders = Some(current);
        let files = match &attachments {
            Some(files) => files.clone(),
            None => {
                let files = ferropost_store::campaign_files::load(pg, task_id).await?;
                attachments.insert(files.into()).clone()
            }
        };
        pace.interval = task.send_interval();
        if !resumed && pace.interval > LONG_INTERVAL {
            // Pausing or restarting must not send one more at once.
            let ago = store::last_sent(pg, task_id).await?.map(|at| now - at);
            pace.last = ago.and_then(|secs| {
                Instant::now().checked_sub(Duration::from_secs(secs.max(0) as u64))
            });
        }
        resumed = true;

        if let Some(since) = health.down {
            while let Some(joined) = in_flight.join_next().await {
                health.note(joined);
            }
            if since.elapsed() > DOWN_LIMIT {
                return halt(pg, task_id, "The mail server does not answer").await;
            }
            let mut stop = shutdown.clone();
            tokio::select! {
                () = tokio::time::sleep(DOWN_RETRY) => {}
                _ = stop.changed() => return Ok(()),
            }
            if let Err(SubmitError::Unreachable(err)) = from[0].mailer.check().await {
                tracing::warn!(task_id, error = %format!("{err:#}"), "the mail server does not answer");
                health.down = Some(since);
                senders = None;
            } else {
                health.down = None;
            }
            continue;
        }
        if health.must_wait() {
            while let Some(joined) = in_flight.join_next().await {
                health.note(joined);
            }
            if health
                .refusing
                .is_some_and(|since| since.elapsed() > DOWN_LIMIT)
            {
                return halt(pg, task_id, "The mail server refuses every mail for now").await;
            }
            tracing::warn!(
                task_id,
                "the mail server refuses every message for now; waiting"
            );
            let mut stop = shutdown.clone();
            tokio::select! {
                () = tokio::time::sleep(DOWN_RETRY) => {}
                _ = stop.changed() => return Ok(()),
            }
            // One message then shows whether it is over.
            health.deferrals = CIRCUIT_BREAKER - 1;
            continue;
        }
        let left = pace.left();
        if pace.interval > LONG_INTERVAL && !left.is_zero() {
            let mut stop = shutdown.clone();
            tokio::select! {
                () = tokio::time::sleep(left.min(RECHECK)) => {}
                _ = stop.changed() => return Ok(()),
            }
            while let Some(joined) = in_flight.try_join_next() {
                health.note(joined);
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

        let limit = pace.batch((concurrency * 4).clamp(10, 200) as i64);
        let mut batch = store::claim(pg, task_id, limit, now).await?;
        if batch.is_empty() {
            while let Some(joined) = in_flight.join_next().await {
                health.note(joined);
            }
            if health.must_wait() {
                continue;
            }
            if health.failures >= CIRCUIT_BREAKER {
                return halt(pg, task_id, "Too many mails in a row could not be sent").await;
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

        let content = prepare_content(
            &template.content,
            task.unsubscribe == 1,
            &unsubscribe_text(state).await,
        );
        let mut base_urls = Vec::new();
        for sender in &from {
            base_urls.push(crate::base_url::for_sender(state, &sender.address).await);
        }
        let keys = state.token_keys().await?;
        let contacts = store::contacts_for(pg, &emails, task.group_id).await?;

        let mut batch = batch.into_iter();
        let mut later: Vec<(i32, i64)> = Vec::new();
        while let Some((id, email)) = batch.next() {
            if *shutdown.borrow() {
                return Ok(());
            }
            let slots = if health.refusing.is_some() {
                1
            } else {
                concurrency
            };
            while in_flight.len() >= slots {
                if let Some(joined) = in_flight.join_next().await {
                    health.note(joined);
                }
            }
            if health.must_wait() {
                let mut rest = vec![id];
                rest.extend(batch.map(|(id, _)| id));
                store::release(pg, &rest).await?;
                break;
            }
            if health.failures >= CIRCUIT_BREAKER {
                return halt(pg, task_id, "Too many mails in a row could not be sent").await;
            }
            if let Some(ip) = &warmup_ip {
                let provider = warmup_group(&email);
                if let Some(at) = held.later(provider, now) {
                    later.push((id, at));
                    continue;
                }
                let admitted =
                    ferropost_store::warmup::admit(pg, &state.store.redis, ip, provider, now).await;
                match admitted {
                    Ok(Admission::Allow) => {}
                    Ok(Admission::Wait(every)) => {
                        later.push((id, held.hold(provider, now, every)));
                        continue;
                    }
                    Ok(Admission::DayFull(left)) => {
                        later.push((id, held.until(provider, now + left)));
                        continue;
                    }
                    Err(err) => {
                        tracing::warn!(task_id, error = %format!("{err:#}"), "warmup check failed");
                        later.push((id, now + 300));
                        continue;
                    }
                }
            }
            pace.wait().await;

            let turn = Task::sender_of(id, from.len());
            let composer = Composer {
                task: &task,
                sender: &from[turn].address,
                attachments: &files,
                content: &content,
                base_url: &base_urls[turn],
                keys: &keys,
                tracking_key: &state.tracking_key,
                now,
            };
            let message = composer.compose(&email, contacts.get(&email), &mut rng);
            let attempt = health.attempts.get(&id).copied().unwrap_or(0) + 1;
            let (mailer, pg) = (from[turn].mailer.clone(), pg.clone());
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
        store::postpone_all(pg, &later).await?;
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

/// Name of the link added to mails without one: in the console's language,
/// as the reader's is not known.
pub(crate) async fn unsubscribe_text(state: &AppState) -> String {
    let lang = crate::lang::console(state).await.unwrap_or_default();
    state.i18n.tr(&lang, "Unsubscribe", &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refused_for_now_waits_and_refused_for_good_counts() {
        let mut health = Health::default();
        for id in 0..CIRCUIT_BREAKER {
            assert!(!health.must_wait());
            health.note(Ok(Outcome::Deferred(id as i32)));
        }
        assert!(health.must_wait() && health.refusing.is_some());
        assert_eq!(health.failures, 0, "nothing that pauses the campaign");
        health.note(Ok(Outcome::Sent));
        assert!(!health.must_wait() && health.refusing.is_none());
        health.note(Ok(Outcome::Failed));
        assert_eq!(health.failures, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn paced_messages() {
        let mut pace = Pace {
            interval: Duration::from_secs(600),
            last: None,
        };
        assert_eq!(pace.batch(20), 1);
        let start = Instant::now();
        pace.wait().await;
        assert_eq!(start.elapsed(), Duration::ZERO, "the first goes at once");
        assert_eq!(pace.left(), Duration::from_secs(600));
        pace.wait().await;
        assert_eq!(start.elapsed(), Duration::from_secs(600));
        // A higher limit counts from the last message.
        pace.interval = Duration::from_millis(500);
        assert_eq!(pace.batch(20), 10);
        assert_eq!(pace.left(), Duration::from_millis(500));
        pace.interval = Duration::from_millis(10);
        assert_eq!(pace.batch(20), 20);
    }

    #[test]
    fn held_recipients_take_turns() {
        let mut held = Held::default();
        assert_eq!(held.later("google", 1000), None);
        assert_eq!(held.hold("google", 1000, 36), 1036);
        assert_eq!(held.later("google", 1000), Some(1072));
        assert_eq!(held.later("google", 1035), Some(1108));
        assert_eq!(held.later("yahoo", 1000), None, "only that provider");
        // One place is free again; those after it keep their turns.
        assert_eq!(held.later("google", 1036), None);
        assert_eq!(held.hold("google", 1036, 36), 1144);
        for _ in 0..1000 {
            held.later("google", 1036);
        }
        assert_eq!(held.later("google", 1036), Some(1036 + TURNS_AHEAD));
        assert_eq!(held.until("google", 90_000), 90_000);
        assert_eq!(held.later("google", 80_000), Some(90_000));
        assert_eq!(held.later("google", 90_000), None);
    }
}
