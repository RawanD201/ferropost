//! Mail the platform sends itself: subscription confirmations, welcome and
//! unsubscribe notices. Sent from `noreply@<default sender domain>`, whose
//! mailbox is created on first use. Mail the server does not take yet is tried
//! again for a quarter of an hour.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use ferropost_sender::smtp::{Outgoing, SmtpConfig, SubmitError, Submitter};
use ferropost_sender::template::{RenderData, Subscriber, render};

use crate::state::AppState;

/// Waits between the tries while the mail server is down or refuses the
/// message for now, in seconds.
const RETRY_AFTER: [u64; 4] = [30, 120, 300, 600];

pub struct SystemMail {
    pub to: String,
    pub subject: String,
    pub html: String,
    /// Replaces `{{ ConfirmURL . }}`; required when the HTML contains it.
    pub confirm_url: Option<String>,
}

/// Sends in the background, logging failures.
pub fn spawn(state: &AppState, mail: SystemMail) {
    let state = state.clone();
    tokio::spawn(async move {
        let to = mail.to.clone();
        if let Err(err) = send(&state, mail).await {
            tracing::warn!(%to, error = %format!("{err:#}"), "system mail not sent");
        }
    });
}

pub async fn send(state: &AppState, mail: SystemMail) -> Result<()> {
    if mail.html.trim().is_empty() {
        bail!("the email template is empty");
    }
    let mut html = mail.html;
    if html.contains("{{ ConfirmURL . }}") {
        let url = mail
            .confirm_url
            .context("the confirmation email needs a confirmation link")?;
        html = html.replace("{{ ConfirmURL . }}", &url);
    }

    let pg = &state.store.pg;
    let (attribs, active, status) = ferropost_store::subscriptions::first_contact(pg, &mail.to)
        .await?
        .unwrap_or((serde_json::json!({}), 0, 0));
    let subscriber = Subscriber::from_contact(&mail.to, &attribs, active, status);
    let html_data = RenderData {
        subscriber: Some(html_escaped(&subscriber)),
        ..RenderData::default()
    };
    let data = RenderData {
        subscriber: Some(subscriber),
        ..RenderData::default()
    };

    let domain = ferropost_store::subscriptions::default_sender_domain(pg)
        .await?
        .context("no active sending domain; add one first")?;
    let address = format!("noreply@{domain}");
    let password = noreply_password(state, &address, &domain).await?;
    let config = SmtpConfig {
        host: state.config.smtp_host.clone(),
        port: state.config.smtp_port,
        username: address.clone(),
        password,
    };
    let submitter = Submitter::new(config, 1)?;
    let message = Outgoing {
        message_id: ferropost_sender::smtp::message_id(&address),
        from_email: address,
        from_name: Some("noreply".to_owned()),
        to: vec![mail.to],
        subject: render(&mail.subject, &data),
        html: render(&html, &html_data),
        headers: Vec::new(),
        attachments: std::sync::Arc::default(),
    };
    let mut waits = RETRY_AFTER.into_iter();
    loop {
        let err = match submitter.submit(&message).await {
            Ok(()) => return Ok(()),
            Err(SubmitError::Final(err)) => return Err(err),
            Err(SubmitError::Unreachable(err) | SubmitError::Temporary(err)) => err,
        };
        let Some(secs) = waits.next() else {
            return Err(err);
        };
        tracing::info!(error = %format!("{err:#}"), "system mail not taken yet; trying again in {secs} s");
        tokio::time::sleep(Duration::from_secs(secs)).await;
    }
}

/// The subscriber with attributes safe to put in HTML: they can come from
/// the public subscribe form, for somebody else's address.
fn html_escaped(subscriber: &Subscriber) -> Subscriber {
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;")
    };
    Subscriber {
        attribs: subscriber
            .attribs
            .iter()
            .map(|(name, value)| (name.clone(), escape(value)))
            .collect(),
        ..subscriber.clone()
    }
}

/// Password of the noreply mailbox, creating the mailbox when missing.
async fn noreply_password(state: &AppState, address: &str, domain: &str) -> Result<String> {
    let pg = &state.store.pg;
    if let Some(encoded) = ferropost_store::mailboxes::encoded_password(pg, address).await? {
        return ferropost_sender::smtp::decode_mailbox_password(&encoded);
    }
    let password = ferropost_sender::smtp::random_password();
    let (hash, encoded) = ferropost_sender::smtp::mailbox_credentials(&password)?;
    let created = ferropost_store::mailboxes::insert(
        pg,
        &ferropost_store::mailboxes::NewMailbox::basic(
            address,
            "noreply",
            domain,
            &hash,
            &encoded,
            ferropost_domain::mailboxes::DEFAULT_QUOTA,
            crate::now(),
        ),
    )
    .await?;
    if !created {
        // Created concurrently: use the stored password.
        if let Some(encoded) = ferropost_store::mailboxes::encoded_password(pg, address).await? {
            return ferropost_sender::smtp::decode_mailbox_password(&encoded);
        }
        // Imported with only its hash: this mailbox is the server's own, so
        // it gets a password the server knows.
        let changes = ferropost_store::mailboxes::MailboxChanges {
            credentials: Some((hash, encoded)),
            ..Default::default()
        };
        ferropost_store::mailboxes::update(pg, address, &changes, crate::now()).await?;
        return Ok(password);
    }
    let maildir = crate::maildir::dir(state, domain, "noreply");
    if let Err(err) = crate::maildir::ensure(&maildir, 0, false) {
        tracing::warn!(path = %maildir.display(), %err, "noreply maildir not prepared");
    }
    tracing::info!(%address, "noreply mailbox created");
    Ok(password)
}
