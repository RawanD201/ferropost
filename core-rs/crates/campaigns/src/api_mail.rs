//! Sending mail queued through the send API, owned by the `api_mail` job.
//!
//! A single sender (advisory lock) works the queue continuously, woken as
//! soon as the API queues mail, and every message is recorded as it is
//! submitted, so none goes out twice. Mail refused for now is tried again,
//! and the queue waits while the mail server is down.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use anyhow::Result;
use ferropost_domain::campaigns::{prepare_content, unsubscribe_page_url};
use ferropost_domain::send_api::{Content, campaign_id};
use ferropost_domain::templates::EmailTemplate;
use ferropost_sender::smtp::{
    Outgoing, SmtpConfig, SubmitError, Submitter, decode_mailbox_password,
};
use ferropost_sender::template::{RenderData, Subscriber};
use ferropost_sender::tokens::{TokenKeys, UnsubscribeClaims, issue_unsubscribe};
use ferropost_sender::tracking::Tracker;
use ferropost_store::PgPool;
use ferropost_store::campaigns::SenderLock;
use ferropost_store::send_api::{self as store, ApiKey, Queued};
use tokio::sync::watch;
use tokio::task::{JoinError, JoinHandle, JoinSet};

use crate::campaigns::compose::{ContactData, apply_tracking, list_unsubscribe, personalise};
use crate::delivery::{MAX_ATTEMPTS, record, retry_delay};
use crate::state::AppState;

/// Job name, as `runs_job` takes it.
pub const JOB: &str = "api_mail";

const BATCH: i64 = 200;
/// Concurrent submissions.
const CONCURRENCY: usize = 20;
/// The same for mail with more than [`LARGE`] bytes attached: each message
/// being sent is held in memory.
const CONCURRENCY_LARGE: usize = 4;
const LARGE: usize = 1 << 20;
/// Connections per sender mailbox.
const CONNECTIONS: usize = 5;
const IDLE: Duration = Duration::from_secs(2);
/// Longest wait between tries while the mail server is down.
const DOWN_WAIT: Duration = Duration::from_secs(60);
/// A message still refused this long after it was queued has failed.
const MAX_AGE: i64 = 86_400;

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
    let lock = loop {
        match SenderLock::try_take(&pg, "ferropost:api_mail").await {
            Ok(Some(lock)) => break lock,
            Ok(None) => tracing::info!("another process is sending API mail; waiting"),
            Err(err) => tracing::warn!(error = %format!("{err:#}"), "API mail sender lock failed"),
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(30)) => {}
            _ = shutdown.changed() => return,
        }
    };
    // Until the database takes it: claimed mail would never be sent.
    record("released API mail", 0, || async {
        let released = store::release_claims(&pg).await?;
        if released > 0 {
            tracing::info!(
                released,
                "API mail claimed before the restart is queued again"
            );
        }
        Ok(())
    })
    .await;
    if let Err(err) = store::drop_contents(&pg, None).await {
        tracing::warn!(error = %format!("{err:#}"), "removing sent API contents failed");
    }
    let mut health = Health::default();
    let mut wait = IDLE;
    loop {
        if *shutdown.borrow() {
            break;
        }
        match store::claim(&pg, BATCH, chrono::Utc::now().timestamp()).await {
            Ok(batch) if !batch.is_empty() => {
                let mut in_flight = JoinSet::new();
                let mut contents: Vec<i64> = batch.iter().filter_map(|r| r.content_id).collect();
                contents.dedup();
                let result =
                    send_batch(&state, batch, &mut health, &mut in_flight, &shutdown).await;
                // Submissions record their own outcome; wait for them before
                // handing unsent claims back, so nothing is sent twice.
                while let Some(joined) = in_flight.join_next().await {
                    health.note(joined);
                }
                if let Err(err) = &result {
                    tracing::warn!(error = %format!("{err:#}"), "API mail batch failed");
                }
                // What this misses goes at the next start.
                if !contents.is_empty()
                    && let Err(err) = store::drop_contents(&pg, Some(&contents)).await
                {
                    tracing::warn!(error = %format!("{err:#}"), "removing sent API contents failed");
                }
                if result.is_ok() && !health.down {
                    wait = IDLE;
                    continue;
                }
                if std::mem::take(&mut health.down) {
                    tracing::warn!("the mail server does not answer; API mail waits");
                }
                record("released API mail", 0, || async {
                    store::release_claims(&pg).await.map(drop)
                })
                .await;
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    _ = shutdown.changed() => break,
                }
                wait = (wait * 2).min(DOWN_WAIT);
                continue;
            }
            Ok(_) => {}
            Err(err) => {
                tracing::warn!(error = %format!("{err:#}"), "claiming API mail failed");
                // The claim may have been made and only its answer lost.
                record("released API mail", 0, || async {
                    store::release_claims(&pg).await.map(drop)
                })
                .await;
            }
        }
        tokio::select! {
            () = tokio::time::sleep(IDLE) => {}
            () = state.api_mail_queued.notified() => {}
            _ = shutdown.changed() => break,
        }
    }
    if let Err(err) = lock.release().await {
        tracing::debug!(error = %format!("{err:#}"), "API mail sender unlock failed");
    }
}

/// What a batch needs per API.
struct ApiContext {
    api: ApiKey,
    template: Option<EmailTemplate>,
    group: Option<i32>,
    contacts: HashMap<String, ContactData>,
    /// Who left the group after the mail was queued.
    unsubscribed: HashSet<String>,
    unsubscribe_text: String,
}

/// The connection for one sender mailbox, or why it cannot send. Only this
/// sender's mail fails then, not the batch.
async fn submitter(state: &AppState, addresser: &str) -> Result<Result<Submitter, String>> {
    let Some(encoded) =
        ferropost_store::mailboxes::encoded_password(&state.store.pg, addresser).await?
    else {
        return Ok(Err(format!("password not found for {addresser}")));
    };
    let made = decode_mailbox_password(&encoded).and_then(|password| {
        Submitter::new(
            SmtpConfig {
                host: state.config.smtp_host.clone(),
                port: state.config.smtp_port,
                username: addresser.to_owned(),
                password,
            },
            CONNECTIONS,
        )
    });
    Ok(made.map_err(|err| format!("{err:#}")))
}

/// Submits a batch. On an error, at shutdown, or when the mail server is gone,
/// it stops early; what it did not submit stays claimed.
async fn send_batch(
    state: &AppState,
    batch: Vec<Queued>,
    health: &mut Health,
    in_flight: &mut JoinSet<Outcome>,
    shutdown: &watch::Receiver<bool>,
) -> Result<()> {
    let pg = &state.store.pg;
    let mut apis: HashMap<i32, Option<ApiContext>> = HashMap::new();
    for row in &batch {
        if apis.contains_key(&row.api_id) {
            continue;
        }
        let ctx = match store::get(pg, row.api_id).await? {
            Some(api) => {
                let template = ferropost_store::templates::get(pg, api.template_id).await?;
                let group = store::existing_recipient_group(pg, &api).await?;
                let emails: Vec<String> = batch
                    .iter()
                    .filter(|r| r.api_id == api.id)
                    .map(|r| r.recipient.clone())
                    .collect();
                let contacts =
                    ferropost_store::campaigns::contacts_for(pg, &emails, group.unwrap_or(0))
                        .await?;
                let unsubscribed = match group {
                    Some(group) => store::unsubscribed(pg, group, &emails).await?,
                    None => HashSet::new(),
                };
                Some(ApiContext {
                    api,
                    template,
                    group,
                    contacts,
                    unsubscribed,
                    unsubscribe_text: crate::campaigns::unsubscribe_text(state).await,
                })
            }
            None => None,
        };
        apis.insert(row.api_id, ctx);
    }

    let mut mailers: HashMap<String, Result<Submitter, String>> = HashMap::new();
    for row in &batch {
        if mailers.contains_key(&row.addresser) {
            continue;
        }
        let mailer = submitter(state, &row.addresser).await?;
        mailers.insert(row.addresser.clone(), mailer);
    }

    let keys = state.token_keys().await?;
    let mut rng = rand::make_rng::<rand::rngs::StdRng>();
    // The content of the call the last message came from. A batch's contents
    // together could be hundreds of megabytes.
    let mut current: (Option<i64>, Content) = Default::default();
    for row in batch {
        if *shutdown.borrow() {
            break; // the next start releases the rest
        }
        let now = chrono::Utc::now().timestamp();
        let failure = match (apis.get(&row.api_id), mailers.get(&row.addresser)) {
            (None | Some(None), _) => Some("Failed to get API template".to_owned()),
            (Some(Some(ApiContext { template: None, .. })), _) => {
                Some("Failed to get email template".to_owned())
            }
            (_, Some(Err(why))) => Some(format!("Failed to create sender: {why}")),
            (Some(Some(ctx)), _) if ctx.unsubscribed.contains(&row.recipient) => {
                Some("The recipient has unsubscribed".to_owned())
            }
            _ => None,
        };
        if let Some(error) = failure {
            record("failed API mail", row.id, || {
                store::settle(pg, row.id, Some(&error), now)
            })
            .await;
            continue;
        }
        let (Some(Some(ctx)), Some(Ok(mailer))) =
            (apis.get(&row.api_id), mailers.get(&row.addresser))
        else {
            continue;
        };
        if row.content_id != current.0 {
            let content = match row.content_id {
                Some(id) => store::content(pg, id).await?.unwrap_or_default(),
                None => Content::default(),
            };
            current = (row.content_id, content);
        }
        let base_url = crate::base_url::for_sender(state, &row.addresser).await;
        let message = compose(
            ctx,
            (&row, &current.1),
            &base_url,
            &keys,
            &state.tracking_key,
            now,
            &mut rng,
        );
        let concurrency = if current.1.attached() > LARGE {
            CONCURRENCY_LARGE
        } else {
            CONCURRENCY
        };
        while in_flight.len() >= concurrency {
            if let Some(joined) = in_flight.join_next().await {
                health.note(joined);
            }
        }
        if health.down {
            break;
        }
        let attempt = health.attempts.get(&row.id).copied().unwrap_or(0) + 1;
        let (mailer, pg) = (mailer.clone(), pg.clone());
        in_flight.spawn(async move { submit(&pg, &mailer, &row, &message, attempt).await });
    }
    Ok(())
}

/// Submits one message and records how that went.
async fn submit(
    pg: &PgPool,
    mailer: &Submitter,
    row: &Queued,
    message: &Outgoing,
    attempt: u32,
) -> Outcome {
    let id = row.id;
    let result = mailer.submit(message).await;
    let at = chrono::Utc::now().timestamp();
    let error = result
        .as_ref()
        .err()
        .map(|e| format!("Failed to send email: {:#}", e.error()));
    let young = at - i64::from(row.create_time) < MAX_AGE;
    let (again, outcome) = match result {
        Err(SubmitError::Unreachable(_)) if young => (at, Outcome::Unreachable),
        Err(SubmitError::Temporary(_)) if young && attempt < MAX_ATTEMPTS => {
            (at + retry_delay(attempt), Outcome::Deferred(id))
        }
        _ => {
            record("sent or failed API mail", id, || {
                store::settle(pg, id, error.as_deref(), at)
            })
            .await;
            return Outcome::Settled(id);
        }
    };
    let error = error.unwrap_or_default();
    record("API mail to retry", id, || {
        store::postpone(pg, id, &error, again)
    })
    .await;
    outcome
}

/// One API message. It renders for recipients who are not contacts too,
/// takes the unsubscribe group from the API's own group rather than any
/// group the address is in, and adds RFC 8058 headers.
fn compose(
    ctx: &ApiContext,
    (row, given): (&Queued, &Content),
    base_url: &str,
    keys: &TokenKeys,
    tracking_key: &[u8; 32],
    now: i64,
    rng: &mut impl rand::Rng,
) -> Outgoing {
    let api = &ctx.api;
    let template = if given.html.is_empty() {
        ctx.template.as_ref().map_or("", |t| t.content.as_str())
    } else {
        given.html.as_str()
    };
    let content = prepare_content(template, api.unsubscribe == 1, &ctx.unsubscribe_text);
    let group = ctx.group.unwrap_or(0);
    let jwt = (api.unsubscribe == 1).then(|| {
        issue_unsubscribe(
            keys,
            UnsubscribeClaims {
                email: row.recipient.clone(),
                template_id: api.template_id.into(),
                // The API's ID stands in for a campaign's; unsubscribe records
                // keep it.
                task_id: api.id.into(),
                group_id: group.into(),
            },
            now,
        )
    });
    let subscriber = match ctx.contacts.get(&row.recipient) {
        Some((attribs, active, status)) => {
            Subscriber::from_contact(&row.recipient, attribs, *active, *status)
        }
        None => Subscriber {
            email: row.recipient.clone(),
            ..Subscriber::default()
        },
    };
    let data = RenderData {
        subscriber: Some(subscriber),
        unsubscribe_url: jwt
            .as_deref()
            .map(|jwt| unsubscribe_page_url(base_url, jwt, &row.recipient, group))
            .unwrap_or_default(),
        api: row
            .attribs
            .as_object()
            .map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default(),
        ..RenderData::default()
    };
    let html = personalise(&content, &data, rng);
    let subject = if given.subject.is_empty() {
        &api.subject
    } else {
        &given.subject
    };
    let subject = personalise(subject, &data, rng);
    let mut headers = match &jwt {
        Some(jwt) if group > 0 => list_unsubscribe(base_url, jwt),
        _ => Vec::new(),
    };
    if !given.reply_to.is_empty() {
        headers.push(("Reply-To".to_owned(), given.reply_to.clone()));
    }
    let message_id = format!("<{}>", row.message_id);
    let tracker = Tracker::new(
        base_url,
        campaign_id(api.id),
        &row.recipient,
        &message_id,
        tracking_key,
    );
    let html = apply_tracking(
        &tracker,
        html,
        base_url,
        api.track_click == 1,
        api.track_open == 1,
    );
    Outgoing {
        from_email: row.addresser.clone(),
        from_name: Some(api.full_name.clone()),
        to: vec![row.recipient.clone()],
        subject,
        html,
        headers,
        message_id,
        attachments: given.attachments.clone(),
    }
}
