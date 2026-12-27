//! Sending domains: their DNS records, what a new domain comes with, and the
//! `domains` job, which checks every domain's records every five minutes and
//! at start-up repairs rspamd's DKIM keys and signing configuration.
//!
//! Listing domains never makes keys or restarts anything.

mod records;

use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use ferropost_domain::domains as rules;
use ferropost_domain::mail::mx_hostname_fallback;
use ferropost_domain::settings::is_valid_hostname;
use ferropost_store::mailboxes::NewMailbox;
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub use records::{CHECKS_AT_ONCE, check, forget, records, refresh, refresh_all};

use crate::state::AppState;

/// The job's name in the configuration.
pub const JOB: &str = "domains";
const REFRESH_EVERY: Duration = Duration::from_secs(300);

/// A domain's mail host: its `a_record`, else `mail.<domain>`.
pub fn mail_host(domain: &str, a_record: &str) -> String {
    if a_record.is_empty() {
        mx_hostname_fallback(domain)
    } else {
        a_record.to_owned()
    }
}

/// What a domain that was just added comes with: its mailboxes, its DKIM
/// keys (now, so the records shown next include them) and, for the first
/// one, the server's name. The domain is usable without each of them, so
/// what fails is logged; the job makes missing keys later.
pub async fn set_up(state: &AppState, domain: &str, host: &str) {
    if let Err(err) = create_system_mailboxes(state, domain).await {
        tracing::warn!(%domain, error = %format!("{err:#}"), "system mailboxes not created");
    }
    if let Err(err) = crate::dkim::ensure_keys(state, domain).await {
        tracing::warn!(%domain, error = %format!("{err:#}"), "DKIM keys not made");
    }
    crate::dkim::sync_signing_soon(state);
    match adopt_hostname(state, host).await {
        Ok(true) => {
            let (state, host) = (state.clone(), host.to_owned());
            tokio::spawn(async move {
                if let Err(err) = tell_postfix_hostname(&state, &host).await {
                    tracing::warn!(error = %format!("{err:#}"), "Postfix host name not updated");
                }
            });
        }
        Ok(false) => {}
        Err(err) => tracing::warn!(error = %format!("{err:#}"), "host name not set"),
    }
}

/// The mailboxes every new domain gets (abuse, postmaster, admin, noreply
/// and support), with random passwords. Returns those made.
pub async fn create_system_mailboxes(state: &AppState, domain: &str) -> Result<Vec<String>> {
    let domain_owned = domain.to_owned();
    let accounts =
        tokio::task::spawn_blocking(move || -> Result<Vec<(String, String, String, String)>> {
            rules::SYSTEM_MAILBOXES
                .iter()
                .map(|local| {
                    let password = ferropost_sender::smtp::random_password();
                    let (hash, encoded) = ferropost_sender::smtp::mailbox_credentials(&password)?;
                    Ok((
                        (*local).to_owned(),
                        format!("{local}@{domain_owned}"),
                        hash,
                        encoded,
                    ))
                })
                .collect()
        })
        .await
        .map_err(|e| anyhow!("mailbox passwords: {e}"))??;
    let now = crate::routes::now();
    let rows: Vec<NewMailbox<'_>> = accounts
        .iter()
        .map(|(local, username, hash, encoded)| {
            NewMailbox::basic(
                username,
                local,
                domain,
                hash,
                encoded,
                ferropost_domain::mailboxes::DEFAULT_QUOTA,
                now,
            )
        })
        .collect();
    let created = ferropost_store::mailboxes::insert_many(&state.store.pg, &rows).await?;
    for username in &created {
        let local = username.split('@').next().unwrap_or_default();
        let dir = crate::maildir::dir(state, domain, local);
        match crate::maildir::ensure(&dir, ferropost_domain::mailboxes::DEFAULT_QUOTA, true) {
            Ok(true) => crate::maildir::recalc(state, username),
            Ok(false) => {}
            Err(err) => tracing::warn!(%username, %err, "maildir not prepared"),
        }
    }
    Ok(created)
}

/// Makes `host` the server's host name when none is set yet, as with the
/// first domain. Returns whether it did; Postfix is told in the background
/// ([`tell_postfix_hostname`]).
pub async fn adopt_hostname(state: &AppState, host: &str) -> Result<bool> {
    let current = state
        .config
        .env
        .get("FERROPOST_HOSTNAME")
        .unwrap_or_default();
    if !(current.is_empty() || current == "mail.example.com") {
        return Ok(false);
    }
    if !is_valid_hostname(host) {
        bail!("not a host name: {host:?}");
    }
    let (env, value) = (state.config.env.clone(), host.to_owned());
    tokio::task::spawn_blocking(move || env.update(&[("FERROPOST_HOSTNAME", &value)]))
        .await
        .map_err(|e| anyhow!("update .env: {e}"))?
        .context("update FERROPOST_HOSTNAME in .env")?;
    state.caches.base_urls.invalidate_all();
    Ok(true)
}

/// Makes Postfix announce `host`. `main.cf` is shared with its container
/// and outlives it, so the name is set there; a file that does not exist
/// yet gets it from `/postfix.sh` when the container starts.
pub async fn tell_postfix_hostname(state: &AppState, host: &str) -> Result<()> {
    if !is_valid_hostname(host) {
        bail!("not a host name: {host:?}");
    }
    if !crate::postfix::conf(state, "main.cf").exists() {
        return Ok(());
    }
    let name = host.to_owned();
    let changed = crate::postfix::edit_main_cf(state, move |current| {
        ferropost_domain::postfix::set_main_cf(current, &[("myhostname", &name)])
    })
    .await?;
    if changed {
        crate::postfix::run(state, &["postfix", "reload"]).await?;
    }
    Ok(())
}

/// Start-up repair, then the five-minute checks.
async fn run(state: AppState, mut shutdown: watch::Receiver<bool>) {
    tokio::select! {
        () = tokio::time::sleep(Duration::from_secs(1)) => {}
        _ = shutdown.changed() => return,
    }
    match crate::dkim::tighten_keys(&state).await {
        Ok(0) => {}
        Ok(n) => tracing::info!(keys = n, "DKIM keys made readable by rspamd only"),
        Err(err) => tracing::warn!(error = %format!("{err:#}"), "DKIM keys not tightened"),
    }
    if let Err(err) = crate::dkim::sync_signing(&state).await {
        tracing::warn!(error = %format!("{err:#}"), "DKIM signing not repaired");
    }
    loop {
        if let Err(err) = refresh_all(&state).await {
            tracing::warn!(error = %format!("{err:#}"), "DNS records not checked");
        }
        tokio::select! {
            () = tokio::time::sleep(REFRESH_EVERY) => {}
            _ = shutdown.changed() => return,
        }
        // Keys lost since, and an rspamd restart that failed.
        if let Err(err) = crate::dkim::sync_signing(&state).await {
            tracing::warn!(error = %format!("{err:#}"), "DKIM keys not checked");
        }
    }
}

pub fn spawn(state: &AppState, shutdown: watch::Receiver<bool>) -> Vec<JoinHandle<()>> {
    if !state.config.runs_job(JOB) {
        return Vec::new();
    }
    tracing::info!("domains job started");
    vec![tokio::spawn(run(state.clone(), shutdown))]
}
