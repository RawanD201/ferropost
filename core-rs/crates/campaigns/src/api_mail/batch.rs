//! One batch of queued API mail: what its messages need is read once, then
//! each is made and handed to Postfix.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use ferropost_domain::campaigns::prepare_content;
use ferropost_domain::clock;
use ferropost_domain::send_api::{Content, campaign_id};
use ferropost_sender::smtp::{
    Outgoing, SmtpConfig, SubmitError, Submitter, decode_mailbox_password,
};
use ferropost_store::PgPool;
use ferropost_store::send_api::{self as store, ApiKey, Queued};
use tokio::sync::watch;
use tokio::task::JoinSet;

use super::{Health, Outcome};
use crate::compose::{ContactData, Links, Mail};
use crate::delivery::{MAX_ATTEMPTS, record, retry_delay};
use crate::state::AppState;

/// Concurrent submissions.
const CONCURRENCY: usize = 20;
/// The same for mail with more than [`LARGE`] bytes attached: each message
/// being sent is held in memory.
const CONCURRENCY_LARGE: usize = 4;
const LARGE: usize = 1 << 20;
/// Connections per sender mailbox.
const CONNECTIONS: usize = 5;
/// A message still refused this long after it was queued has failed.
const MAX_AGE: i64 = 86_400;

/// What the messages of one API share.
struct ApiContext {
    api: ApiKey,
    template: String,
    group: i32,
    contacts: HashMap<String, ContactData>,
    /// Who left the group after the mail was queued.
    unsubscribed: HashSet<String>,
    unsubscribe_text: String,
}

impl ApiContext {
    /// Or why the API cannot send any more.
    async fn load(
        state: &AppState,
        id: i32,
        recipients: &[String],
    ) -> Result<Result<Self, &'static str>> {
        let pg = &state.store.pg;
        let Some(api) = store::get(pg, id).await? else {
            return Ok(Err("Failed to get API template"));
        };
        let Some(template) = ferropost_store::templates::get(pg, api.template_id).await? else {
            return Ok(Err("Failed to get email template"));
        };
        // The API's own group, not any group the address is in.
        let group = store::existing_recipient_group(pg, &api)
            .await?
            .unwrap_or(0);
        let unsubscribed = if group > 0 {
            store::unsubscribed(pg, group, recipients).await?
        } else {
            HashSet::new()
        };
        Ok(Ok(Self {
            template: template.content,
            contacts: ferropost_store::campaigns::contacts_for(pg, recipients, group).await?,
            group,
            unsubscribed,
            unsubscribe_text: crate::campaigns::unsubscribe_text(state).await,
            api,
        }))
    }

    /// The message for a recipient, with what the call itself gave.
    fn compose(
        &self,
        row: &Queued,
        given: &Content,
        links: &Links<'_>,
        rng: &mut impl rand::Rng,
    ) -> Outgoing {
        let api = &self.api;
        let or = |own: &'_ str, else_: &'_ str| if own.is_empty() { else_ } else { own }.to_owned();
        let template = or(&given.html, &self.template);
        let unsubscribe = api.unsubscribe == 1;
        let mail = Mail {
            recipient: &row.recipient,
            contact: self.contacts.get(&row.recipient),
            sender: &row.addresser,
            sender_name: &api.full_name,
            subject: &or(&given.subject, &api.subject),
            content: &prepare_content(&template, unsubscribe, &self.unsubscribe_text),
            reply_to: &given.reply_to,
            attachments: &given.attachments,
            message_id: format!("<{}>", row.message_id),
            template_id: api.template_id,
            task_id: api.id,
            campaign_id: campaign_id(api.id),
            group_id: self.group,
            unsubscribe,
            track_click: api.track_click == 1,
            track_open: api.track_open == 1,
            task: None,
            api: row
                .attribs
                .as_object()
                .map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                .unwrap_or_default(),
        };
        mail.compose(links, rng)
    }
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

/// What the messages of a batch need, by API and by sender.
struct Shared {
    apis: HashMap<i32, Result<ApiContext, &'static str>>,
    mailers: HashMap<String, Result<Submitter, String>>,
}

impl Shared {
    async fn load(state: &AppState, batch: &[Queued]) -> Result<Self> {
        let mut recipients: HashMap<i32, Vec<String>> = HashMap::new();
        let mut mailers = HashMap::new();
        for row in batch {
            let of_api = recipients.entry(row.api_id).or_default();
            of_api.push(row.recipient.clone());
            if !mailers.contains_key(&row.addresser) {
                let mailer = submitter(state, &row.addresser).await?;
                mailers.insert(row.addresser.clone(), mailer);
            }
        }
        let mut apis = HashMap::new();
        for (id, recipients) in recipients {
            apis.insert(id, ApiContext::load(state, id, &recipients).await?);
        }
        Ok(Self { apis, mailers })
    }

    /// What a message is made and sent with, or why it will not be sent.
    fn get(&self, row: &Queued) -> Result<(&ApiContext, &Submitter), String> {
        let api = self.apis[&row.api_id].as_ref().map_err(|e| e.to_string())?;
        let mailer = self.mailers[&row.addresser]
            .as_ref()
            .map_err(|why| format!("Failed to create sender: {why}"))?;
        if api.unsubscribed.contains(&row.recipient) {
            return Err("The recipient has unsubscribed".to_owned());
        }
        Ok((api, mailer))
    }
}

/// Submits a batch. On an error, at shutdown, or when the mail server is gone,
/// it stops early; what it did not submit stays claimed.
pub(super) async fn send(
    state: &AppState,
    batch: Vec<Queued>,
    health: &mut Health,
    in_flight: &mut JoinSet<Outcome>,
    shutdown: &watch::Receiver<bool>,
) -> Result<()> {
    let pg = &state.store.pg;
    let shared = Shared::load(state, &batch).await?;
    let keys = state.token_keys().await?;
    let mut rng = rand::make_rng::<rand::rngs::StdRng>();
    // The content of the call the last message came from. A batch's contents
    // together could be hundreds of megabytes.
    let mut current: (Option<i64>, Content) = Default::default();
    for row in batch {
        if *shutdown.borrow() {
            break; // the next start releases the rest
        }
        let now = clock::now();
        let (api, mailer) = match shared.get(&row) {
            Ok(found) => found,
            Err(why) => {
                record("failed API mail", row.id, || {
                    store::settle(pg, row.id, Some(&why), now)
                })
                .await;
                continue;
            }
        };
        if row.content_id != current.0 {
            let content = match row.content_id {
                Some(id) => store::content(pg, id).await?.unwrap_or_default(),
                None => Content::default(),
            };
            current = (row.content_id, content);
        }
        let links = Links {
            base_url: &crate::base_url::for_sender(state, &row.addresser).await,
            keys: &keys,
            tracking_key: &state.tracking_key,
            now,
        };
        let message = api.compose(&row, &current.1, &links, &mut rng);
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
    let at = clock::now();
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
