//! One campaign on its way. [`run`] works through its queue in rounds: each
//! reads the campaign again, waits for what has to be waited for, claims a
//! few recipients and submits their mails. The rules are in
//! `ferropost_domain::sending`.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use ferropost_domain::campaigns::{Task, prepare_content, status};
use ferropost_domain::clock;
use ferropost_domain::send_api::Attachment;
use ferropost_domain::sending::{Health, Held, Outcome, Pace, RECHECK, too_long};
use ferropost_domain::templates::EmailTemplate;
use ferropost_domain::warmup::warmup_group;
use ferropost_sender::smtp::{Outgoing, SubmitError, Submitter};
use ferropost_sender::tokens::TokenKeys;
use ferropost_store::PgPool;
use ferropost_store::campaigns as store;
use ferropost_store::warmup::Admission;
use tokio::sync::watch;
use tokio::task::{JoinError, JoinSet};
use tokio::time::Instant;

use super::compose::Composer;
use super::senders::Senders;
use super::unsubscribe_text;
use crate::compose::{ContactData, Links};
use crate::delivery::{MAX_ATTEMPTS, record, retry_delay};
use crate::state::AppState;

/// How often a mail server that went away, or refuses everyone for now, is
/// tried again.
const DOWN_RETRY: Duration = Duration::from_secs(5);

/// Why a round ends early.
enum Leave {
    /// Something changed or was waited for: look at the campaign again.
    Again,
    /// It is paused, deleted or complete, or the core stops.
    Stop,
    /// It cannot go on; `about` takes the place of `{}` in the reason.
    Pause {
        why: &'static str,
        about: String,
    },
    Failed(anyhow::Error),
}

impl Leave {
    fn pause(why: &'static str) -> Self {
        Self::Pause {
            why,
            about: String::new(),
        }
    }
}

impl From<anyhow::Error> for Leave {
    fn from(err: anyhow::Error) -> Self {
        Self::Failed(err)
    }
}

type Step<T = ()> = Result<T, Leave>;

struct Run<'a> {
    state: &'a AppState,
    pg: &'a PgPool,
    task_id: i32,
    in_flight: &'a mut JoinSet<Outcome>,
    shutdown: watch::Receiver<bool>,
    senders: Option<Arc<Senders>>,
    /// Read once: a campaign cannot be edited while it is being sent.
    attachments: Option<Arc<[Attachment]>>,
    pace: Pace,
    /// Whether the pace goes on from the last mail before this run.
    resumed: bool,
    health: Health,
    held: Held,
    rng: rand::rngs::StdRng,
}

/// Sends a campaign until it is complete, paused, or the core stops. What is
/// still in flight then is the caller's to wait for.
pub async fn run(
    state: &AppState,
    task_id: i32,
    in_flight: &mut JoinSet<Outcome>,
    shutdown: &watch::Receiver<bool>,
) -> Result<()> {
    let mut run = Run {
        state,
        pg: &state.store.pg,
        task_id,
        in_flight,
        shutdown: shutdown.clone(),
        senders: None,
        attachments: None,
        pace: Pace::default(),
        resumed: false,
        health: Health::default(),
        held: Held::default(),
        rng: rand::make_rng(),
    };
    loop {
        match run.round().await {
            Ok(()) | Err(Leave::Again) => {}
            Err(Leave::Stop) => return Ok(()),
            Err(Leave::Pause { why, about }) => {
                tracing::warn!(task_id, about, "campaign paused: {why}");
                return store::halt(run.pg, task_id, why, &about).await;
            }
            Err(Leave::Failed(err)) => return Err(err),
        }
    }
}

/// Recipients claimed from the queue: their row and address.
type Batch = Vec<(i32, String)>;

/// What the mails of a round have in common.
struct Letter<'a> {
    task: &'a Task,
    senders: &'a Senders,
    attachments: &'a Arc<[Attachment]>,
    content: String,
    /// Where each sender's links lead.
    base_urls: Vec<String>,
    keys: TokenKeys,
    contacts: HashMap<String, ContactData>,
    now: i64,
}

impl Run<'_> {
    async fn round(&mut self) -> Step {
        self.go_on()?;
        let now = clock::now();
        let task = self.campaign(now).await?;
        let template = self.template(&task).await?;
        let senders = self.senders(&task).await?;
        let attachments = self.attachments().await?;
        self.set_pace(&task, now).await?;

        self.wait_for_the_mail_server(&senders).await?;
        self.wait_while_all_are_refused().await?;
        self.wait_for_the_pace().await?;

        let warmup_ip = self.warmup_ip().await?;
        let batch = self.claim(&task, now).await?;
        let (batch, contacts) = self.leave_out(batch, &task, now).await?;
        let letter = Letter {
            content: self.content(&task, &template).await,
            base_urls: self.base_urls(&senders).await,
            keys: self.state.token_keys().await?,
            contacts,
            task: &task,
            senders: &senders,
            attachments: &attachments,
            now,
        };
        self.send(batch, &letter, warmup_ip.as_deref()).await
    }

    /// Leaves when the core stops.
    fn go_on(&self) -> Step {
        if *self.shutdown.borrow() {
            return Err(Leave::Stop);
        }
        Ok(())
    }

    async fn rest(&mut self, time: Duration) -> Step {
        tokio::select! {
            () = tokio::time::sleep(time) => Ok(()),
            _ = self.shutdown.changed() => Err(Leave::Stop),
        }
    }

    /// The campaign as it is now, when it may be sent.
    async fn campaign(&self, now: i64) -> Step<Task> {
        let Some(task) = store::get(self.pg, self.task_id).await? else {
            return Err(Leave::Stop); // deleted
        };
        if task.pause == 1 || i64::from(task.start_time) > now {
            return Err(Leave::Stop);
        }
        match task.task_process {
            status::RUNNING => Ok(task),
            status::NOT_STARTED => {
                // Read it again: it may have been edited until this moment.
                store::start(self.pg, self.task_id, now).await?;
                Err(Leave::Again)
            }
            _ => Err(Leave::Stop),
        }
    }

    async fn template(&self, task: &Task) -> Step<EmailTemplate> {
        ferropost_store::templates::get(self.pg, task.template_id)
            .await?
            .ok_or_else(|| Leave::pause("The template no longer exists"))
    }

    /// The connections of the round before, unless the senders or the speed
    /// changed.
    async fn senders(&mut self, task: &Task) -> Step<Arc<Senders>> {
        if let Some(same) = &self.senders
            && same.serve(task)
        {
            return Ok(same.clone());
        }
        match Senders::connect(self.state, task).await? {
            Ok(new) => Ok(self.senders.insert(Arc::new(new)).clone()),
            Err(address) => Err(Leave::Pause {
                why: "{} has no mailbox, or one imported without a password the server can use",
                about: address,
            }),
        }
    }

    async fn attachments(&mut self) -> Step<Arc<[Attachment]>> {
        if let Some(files) = &self.attachments {
            return Ok(files.clone());
        }
        let files = ferropost_store::campaign_files::load(self.pg, self.task_id).await?;
        Ok(self.attachments.insert(files.into()).clone())
    }

    async fn set_pace(&mut self, task: &Task, now: i64) -> Step {
        self.pace.interval = task.send_interval();
        if !self.resumed && self.pace.is_slow() {
            // Pausing or restarting must not send one more at once.
            let ago = store::last_sent(self.pg, self.task_id)
                .await?
                .map(|at| Duration::from_secs((now - at).max(0) as u64));
            self.pace.resume(Instant::now().into_std(), ago);
        }
        self.resumed = true;
        Ok(())
    }

    /// While it does not answer, asks one connection now and then instead of
    /// trying with every recipient.
    async fn wait_for_the_mail_server(&mut self, senders: &Senders) -> Step {
        let Some(since) = self.health.down_since() else {
            return Ok(());
        };
        self.finish_all().await;
        if too_long(since, Instant::now().into_std()) {
            return Err(Leave::pause("The mail server does not answer"));
        }
        self.rest(DOWN_RETRY).await?;
        let answer = senders.first().mailer.check().await;
        if let Err(SubmitError::Unreachable(err)) = answer {
            tracing::warn!(task_id = self.task_id, error = %format!("{err:#}"), "the mail server does not answer");
            self.health.asked_again(Some(since));
            self.senders = None;
        } else {
            self.health.asked_again(None);
        }
        Err(Leave::Again)
    }

    async fn wait_while_all_are_refused(&mut self) -> Step {
        if !self.health.is_refused() {
            return Ok(());
        }
        self.finish_all().await;
        if self.health.is_refused_too_long(Instant::now().into_std()) {
            return Err(Leave::pause("The mail server refuses every mail for now"));
        }
        tracing::warn!(
            task_id = self.task_id,
            "the mail server refuses every message for now; waiting"
        );
        self.rest(DOWN_RETRY).await?;
        self.health.try_one();
        Err(Leave::Again)
    }

    async fn wait_for_the_pace(&mut self) -> Step {
        let left = self.pace.left(Instant::now().into_std());
        if !self.pace.is_slow() || left.is_zero() {
            return Ok(());
        }
        self.rest(left.min(RECHECK)).await?;
        self.note_finished();
        Err(Leave::Again)
    }

    /// The address whose warmup limits count, when the campaign keeps to
    /// them. Read before every batch, so a campaign can never outrun limits
    /// that were set after its worker started.
    async fn warmup_ip(&self) -> Step<Option<String>> {
        let Some(recorded) = store::warmup_ip(self.pg, self.task_id).await? else {
            return Ok(None);
        };
        let own = crate::edge::server_public_ip(self.state).await;
        Ok(Some(own.map_or(recorded, |ip| ip.to_string())))
    }

    /// The next recipients. Without any, the campaign is complete, or waits
    /// for those who were put off.
    async fn claim(&mut self, task: &Task, now: i64) -> Step<Batch> {
        let most = (task.concurrency() * 4).clamp(10, 200) as i64;
        let batch = store::claim(self.pg, self.task_id, self.pace.batch(most), now).await?;
        if !batch.is_empty() {
            return Ok(batch);
        }
        self.finish_all().await;
        if self.health.must_wait() {
            return Err(Leave::Again);
        }
        self.give_up_after_failures()?;
        let left = store::remaining(self.pg, self.task_id, now).await?;
        if left.finished() {
            if store::complete(self.pg, self.task_id, now).await? {
                tracing::info!(task_id = self.task_id, "campaign completed");
            }
            return Err(Leave::Stop);
        }
        let wait = left
            .next_at
            .map_or(1, |at| (i64::from(at) - now).clamp(1, 30));
        self.rest(Duration::from_secs(wait as u64)).await?;
        Err(Leave::Again)
    }

    /// The queue was filled when the campaign was created: leaves out who
    /// unsubscribed, was blocked or left the group since.
    async fn leave_out(
        &self,
        mut batch: Batch,
        task: &Task,
        now: i64,
    ) -> Step<(Batch, HashMap<String, ContactData>)> {
        let emails: Vec<String> = batch.iter().map(|(_, email)| email.clone()).collect();
        let mailable = store::mailable(self.pg, task.group_id, &emails).await?;
        let skipped: Vec<i32> = batch
            .extract_if(.., |(_, email)| !mailable.contains(email))
            .map(|(id, _)| id)
            .collect();
        if !skipped.is_empty() {
            store::skip(self.pg, self.task_id, &skipped, now).await?;
        }
        let contacts = store::contacts_for(self.pg, &emails, task.group_id).await?;
        Ok((batch, contacts))
    }

    async fn content(&self, task: &Task, template: &EmailTemplate) -> String {
        let link = unsubscribe_text(self.state).await;
        prepare_content(&template.content, task.unsubscribe == 1, &link)
    }

    async fn base_urls(&self, senders: &Senders) -> Vec<String> {
        let mut urls = Vec::new();
        for sender in senders.iter() {
            urls.push(crate::base_url::for_sender(self.state, &sender.address).await);
        }
        urls
    }

    /// Submits the mails of a round, as many at once as the campaign's speed
    /// allows.
    async fn send(&mut self, batch: Batch, letter: &Letter<'_>, warmup_ip: Option<&str>) -> Step {
        let mut batch = batch.into_iter();
        let mut later: Vec<(i32, i64)> = Vec::new();
        while let Some((id, email)) = batch.next() {
            self.go_on()?;
            self.wait_for_a_slot(letter.task.concurrency()).await;
            if self.health.must_wait() {
                let mut rest = vec![id];
                rest.extend(batch.map(|(id, _)| id));
                store::release(self.pg, &rest).await?;
                break;
            }
            self.give_up_after_failures()?;
            if let Some(ip) = warmup_ip
                && let Some(at) = self.held_until(ip, &email, letter.now).await
            {
                later.push((id, at));
                continue;
            }
            let at = self.pace.next(Instant::now().into_std());
            tokio::time::sleep_until(at.into()).await;
            self.submit(id, email, letter);
            self.note_finished();
        }
        store::postpone_all(self.pg, &later).await?;
        Ok(())
    }

    /// When a recipient may be tried again whose provider has had as much
    /// mail as warmup allows; `None` when the mail may go.
    async fn held_until(&mut self, ip: &str, email: &str, now: i64) -> Option<i64> {
        let provider = warmup_group(email);
        if let Some(at) = self.held.later(provider, now) {
            return Some(at);
        }
        let redis = &self.state.store.redis;
        match ferropost_store::warmup::admit(self.pg, redis, ip, provider, now).await {
            Ok(Admission::Allow) => None,
            Ok(Admission::Wait(every)) => Some(self.held.hold(provider, now, every)),
            Ok(Admission::DayFull(left)) => Some(self.held.until(provider, now + left)),
            Err(err) => {
                tracing::warn!(task_id = self.task_id, error = %format!("{err:#}"), "warmup check failed");
                Some(now + 300)
            }
        }
    }

    /// Hands a mail to Postfix on a task of its own.
    fn submit(&mut self, id: i32, email: String, letter: &Letter<'_>) {
        let turn = letter.senders.turn(id);
        let sender = letter.senders.get(turn);
        let composer = Composer {
            task: letter.task,
            sender: &sender.address,
            attachments: letter.attachments,
            content: &letter.content,
            links: Links {
                base_url: &letter.base_urls[turn],
                keys: &letter.keys,
                tracking_key: &self.state.tracking_key,
                now: letter.now,
            },
        };
        let message = composer.compose(&email, letter.contacts.get(&email), &mut self.rng);
        self.in_flight.spawn(deliver(
            self.pg.clone(),
            sender.mailer.clone(),
            message,
            id,
            email,
            self.health.attempt(id),
        ));
    }

    fn give_up_after_failures(&self) -> Step {
        if self.health.gives_up() {
            return Err(Leave::pause("Too many mails in a row could not be sent"));
        }
        Ok(())
    }

    async fn wait_for_a_slot(&mut self, concurrency: usize) {
        let slots = self.health.slots(concurrency);
        while self.in_flight.len() >= slots {
            if let Some(joined) = self.in_flight.join_next().await {
                self.note(joined);
            }
        }
    }

    /// Waits for everything that is on its way.
    async fn finish_all(&mut self) {
        while let Some(joined) = self.in_flight.join_next().await {
            self.note(joined);
        }
    }

    /// Takes in what has finished meanwhile.
    fn note_finished(&mut self) {
        while let Some(joined) = self.in_flight.try_join_next() {
            self.note(joined);
        }
    }

    fn note(&mut self, joined: Result<Outcome, JoinError>) {
        let outcome = joined.unwrap_or(Outcome::Failed);
        self.health.note(outcome, Instant::now().into_std());
    }
}

/// Submits one mail and records how it ended.
async fn deliver(
    pg: PgPool,
    mailer: Submitter,
    message: Outgoing,
    id: i32,
    email: String,
    attempt: u32,
) -> Outcome {
    let result = mailer.submit(&message).await;
    let at = clock::now();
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
}
