//! Making mailboxes, one or many at a time, with their mail folders; and
//! keeping the mail of deleted ones.

use anyhow::{Result, anyhow};
use ferropost_domain::mail::is_safe_hostname;
use ferropost_domain::mailboxes::existing_local_part_valid;
use ferropost_sender::smtp::{mailbox_credentials, random_password};
use ferropost_store::mailboxes::{self as store, NewMailbox};
use serde::Serialize;

use crate::state::AppState;

/// Prepares a mailbox's folder; returns whether Dovecot must recount its
/// usage.
pub fn needs_recount(
    state: &AppState,
    domain: &str,
    local: &str,
    quota: i64,
    quota_active: bool,
) -> bool {
    let dir = crate::maildir::dir(state, domain, local);
    crate::maildir::ensure(&dir, quota, quota_active).unwrap_or_else(|err| {
        tracing::warn!(path = %dir.display(), %err, "maildir not prepared");
        false
    })
}

/// Has Dovecot recount mailboxes in the background, one by one: a command
/// per mailbox at once would be thousands of processes.
pub fn recount(state: &AppState, usernames: Vec<String>) {
    let container = state.config.dovecot_container.clone();
    tokio::spawn(async move {
        for username in usernames {
            if let Err(err) = crate::maildir::recalc_now(&container, &username).await {
                tracing::debug!(%username, error = %format!("{err:#}"), "doveadm quota recalc failed");
            }
        }
    });
}

/// Adds a mailbox with its folder. `false` when it exists already. When
/// Dovecot must count its usage, its name goes to `uncounted`, for
/// [`recount`].
pub async fn add(
    state: &AppState,
    mailbox: &NewMailbox<'_>,
    uncounted: &mut Vec<String>,
) -> Result<bool> {
    if !store::insert(&state.store.pg, mailbox).await? {
        return Ok(false);
    }
    let NewMailbox {
        domain,
        local_part,
        quota,
        quota_active,
        ..
    } = *mailbox;
    if needs_recount(state, domain, local_part, quota, quota_active == 1) {
        uncounted.push(mailbox.username.to_owned());
    }
    Ok(true)
}

/// A mailbox just made with a generated password, shown this once.
#[derive(Debug, Serialize)]
pub struct Generated {
    pub username: String,
    pub password: String,
}

struct Account {
    local: String,
    username: String,
    password: String,
    hash: String,
    encoded: String,
}

impl Account {
    fn new(local: &str, domain: &str) -> Result<Self> {
        let password = random_password();
        let (hash, encoded) = mailbox_credentials(&password)?;
        Ok(Self {
            local: local.to_owned(),
            username: format!("{local}@{domain}"),
            password,
            hash,
            encoded,
        })
    }
}

/// Accounts with random passwords. Hashing thousands of them is CPU work:
/// it is spread over threads.
fn accounts(domain: &str, names: &[String]) -> Result<Vec<Account>> {
    let threads = std::thread::available_parallelism().map_or(2, usize::from);
    let chunk = names.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let parts: Vec<_> = names
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|local| Account::new(local, domain))
                        .collect::<Result<Vec<_>>>()
                })
            })
            .collect();
        let mut accounts = Vec::with_capacity(names.len());
        for part in parts {
            accounts.extend(
                part.join()
                    .map_err(|_| anyhow!("hashing thread panicked"))??,
            );
        }
        Ok(accounts)
    })
}

/// Adds mailboxes with generated passwords and returns those made; names
/// that exist are left out. Their folders are [`prepare_folders`]' work.
pub async fn add_generated(
    state: &AppState,
    domain: &str,
    names: Vec<String>,
    quota: i64,
    quota_active: i32,
) -> Result<Vec<Generated>> {
    let of = domain.to_owned();
    let accounts = tokio::task::spawn_blocking(move || accounts(&of, &names))
        .await
        .map_err(|e| anyhow!("mailbox passwords: {e}"))??;
    let now = crate::routes::now();
    let rows: Vec<NewMailbox<'_>> = accounts
        .iter()
        .map(|a| NewMailbox {
            quota_active,
            ..NewMailbox::basic(
                &a.username,
                &a.local,
                domain,
                &a.hash,
                &a.encoded,
                quota,
                now,
            )
        })
        .collect();
    let made = store::insert_many(&state.store.pg, &rows).await?;
    let made: std::collections::HashSet<String> = made.into_iter().collect();
    Ok(accounts
        .into_iter()
        .filter(|a| made.contains(&a.username))
        .map(|a| Generated {
            username: a.username,
            password: a.password,
        })
        .collect())
}

/// Prepares the folders of mailboxes that have a quota.
pub async fn prepare_folders(state: &AppState, mut usernames: Vec<String>, quota: i64) {
    let st = state.clone();
    let done = tokio::task::spawn_blocking(move || {
        usernames.retain(|username| {
            username
                .rsplit_once('@')
                .is_some_and(|(local, domain)| needs_recount(&st, domain, local, quota, true))
        });
        usernames
    })
    .await;
    match done {
        Ok(uncounted) => recount(state, uncounted),
        Err(err) => tracing::warn!(%err, "maildirs not prepared"),
    }
}

/// Puts the mail of deleted mailboxes aside, before anyone can make a new
/// mailbox of the same name.
pub async fn set_mail_aside(state: &AppState, deleted: Vec<String>) {
    let state = state.clone();
    let done = tokio::task::spawn_blocking(move || {
        for username in &deleted {
            let Some((local, domain)) = username.rsplit_once('@') else {
                continue;
            };
            if !existing_local_part_valid(local) || !is_safe_hostname(domain) {
                continue;
            }
            let dir = crate::maildir::dir(&state, domain, local);
            match crate::maildir::set_aside(&dir) {
                Ok(Some(to)) => {
                    tracing::info!(%username, path = %to.display(), "mail of the deleted mailbox kept");
                }
                Ok(None) => {}
                Err(err) => {
                    tracing::warn!(%username, path = %dir.display(), %err, "mail of the deleted mailbox not put aside");
                }
            }
        }
    })
    .await;
    if let Err(err) = done {
        tracing::warn!(%err, "mail of deleted mailboxes not put aside");
    }
}
