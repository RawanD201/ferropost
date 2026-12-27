//! The mailboxes a campaign is sent from, and their connections to Postfix.

use anyhow::Result;
use ferropost_domain::campaigns::Task;
use ferropost_sender::smtp::{SmtpConfig, Submitter, decode_mailbox_password};

use crate::state::AppState;

/// The campaign's mailboxes, which send in turn.
pub struct Senders {
    concurrency: usize,
    list: Vec<Sender>,
}

pub struct Sender {
    pub address: String,
    pub mailer: Submitter,
}

impl Senders {
    /// Connections for all senders, or the first that has no mailbox.
    pub async fn connect(state: &AppState, task: &Task) -> Result<Result<Self, String>> {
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
        Ok(Ok(Self {
            concurrency: task.concurrency(),
            list,
        }))
    }

    /// Whether they are still the campaign's, at its speed.
    pub fn serve(&self, task: &Task) -> bool {
        self.concurrency == task.concurrency()
            && self.list.iter().map(|s| &s.address).eq(task.senders())
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Sender> {
        self.list.iter()
    }

    /// The first: the one that is asked whether the mail server answers.
    pub fn first(&self) -> &Sender {
        &self.list[0]
    }

    /// Which of them writes to a recipient.
    pub fn turn(&self, recipient_id: i32) -> usize {
        Task::sender_of(recipient_id, self.list.len())
    }

    pub fn get(&self, turn: usize) -> &Sender {
        &self.list[turn]
    }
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
