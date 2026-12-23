//! Mailbox upkeep, owned by the `mailboxes` job.
//!
//! An alert is sent once per 24 hours across restarts, domain alerts go to
//! the domain's administrator mailboxes (nobody reads `noreply@<domain>`),
//! and a missing `maildirsize` triggers a Dovecot recount.

use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use ferropost_domain::mailboxes::{new_maildirsize, quota_alert, quota_alert_mail};
use ferropost_store::mailboxes as store;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::state::AppState;
use crate::system_mail::{self, SystemMail};

/// The job's name in the configuration.
pub const JOB: &str = "mailboxes";

const HOURLY: Duration = Duration::from_secs(3600);
const ALERT_HOLD_SECS: i64 = 24 * 3600;

pub fn spawn(state: &AppState, shutdown: watch::Receiver<bool>) -> Vec<JoinHandle<()>> {
    if !state.config.runs_job(JOB) {
        return Vec::new();
    }
    tracing::info!("mailbox jobs started");
    vec![
        tokio::spawn(start_up(state.clone())),
        tokio::spawn(every(
            state.clone(),
            shutdown.clone(),
            Duration::from_secs(20),
            "used space",
            |s| Box::pin(async move { refresh_usage(&s).await }),
        )),
        tokio::spawn(every(
            state.clone(),
            shutdown.clone(),
            Duration::from_secs(60),
            "quota alerts",
            |s| Box::pin(async move { send_quota_alerts(&s).await }),
        )),
        tokio::spawn(every(
            state.clone(),
            shutdown,
            Duration::from_secs(600),
            "cleanup",
            |s| {
                Box::pin(async move {
                    let now = chrono::Utc::now().timestamp();
                    clean_folders(&s, now).await.map(|_| ())
                })
            },
        )),
    ]
}

type Pass = std::pin::Pin<Box<dyn Future<Output = Result<()>> + Send>>;

/// Runs `pass` after `first`, then hourly, until shutdown.
async fn every(
    state: AppState,
    mut shutdown: watch::Receiver<bool>,
    first: Duration,
    what: &'static str,
    pass: impl Fn(AppState) -> Pass,
) {
    let mut wait = first;
    loop {
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            _ = shutdown.changed() => return,
        }
        let done = tokio::select! {
            done = pass(state.clone()) => done,
            _ = shutdown.changed() => return,
        };
        if let Err(err) = done {
            tracing::warn!(error = %format!("{err:#}"), "mailbox {what} pass failed");
        }
        wait = HOURLY;
    }
}

async fn start_up(state: AppState) {
    let now = chrono::Utc::now().timestamp();
    if let Err(err) = ferropost_store::mail_copies::interrupt_all(&state.store.pg, now).await {
        tracing::warn!(error = %format!("{err:#}"), "interrupted mail copies not marked");
    }
    match store::normalise_case(&state.store.pg).await {
        Ok(0) => {}
        Ok(n) => tracing::info!(changed = n, "mailbox addresses lower-cased"),
        Err(err) => tracing::warn!(error = %format!("{err:#}"), "normalising mailboxes failed"),
    }
    match store::usernames(&state.store.pg, None).await {
        Ok(all) => {
            let plus: Vec<String> = all.into_iter().filter(|u| u.contains('+')).collect();
            if !plus.is_empty() {
                tracing::warn!(mailboxes = ?plus, "mailboxes with a + in the name get no mail: it goes to the name before the +");
            }
        }
        Err(err) => tracing::warn!(error = %format!("{err:#}"), "mailbox names not checked"),
    }
    if let Err(err) = init_quota_files(&state).await {
        tracing::warn!(error = %format!("{err:#}"), "quota files not initialised");
    }
}

// ---- used space ------------------------------------------------------------

/// Reads each mailbox's `maildirsize`, stores changed usage and the
/// domains' totals.
pub async fn refresh_usage(state: &AppState) -> Result<()> {
    let rows = store::quota_rows(&state.store.pg, true).await?;
    let mut changed = Vec::new();
    for (username, local, domain, old_used, _, _) in rows {
        let dir = crate::maildir::dir(state, &domain, &local);
        let mut used = read_used(dir.clone()).await;
        if used.is_none() {
            // Have Dovecot write the file, then read it again.
            if crate::maildir::recalc_now(&state.config.dovecot_container, &username)
                .await
                .is_ok()
            {
                used = read_used(dir).await;
            }
        }
        if let Some(used) = used
            && used != old_used
        {
            changed.push((username, used));
        }
    }
    if !changed.is_empty() {
        store::store_usage(&state.store.pg, &changed).await?;
        tracing::debug!(changed = changed.len(), "mailbox usage refreshed");
    }
    Ok(())
}

async fn read_used(dir: std::path::PathBuf) -> Option<i64> {
    tokio::task::spawn_blocking(move || crate::maildir::used(&dir))
        .await
        .ok()
        .flatten()
}

// ---- old mail in Trash and Junk ----------------------------------------------

const LAST_CLEANUP: &str = "mail_cleanup_last_time";
const DAY: i64 = 24 * 3600;

/// Once a day, deletes the mail that was in Trash or Junk longer than the
/// console's settings, which keep everything unless changed. Returns whether
/// it was time.
pub async fn clean_folders(state: &AppState, now: i64) -> Result<bool> {
    let pg = &state.store.pg;
    let Some(search) = store::cleanup(pg).await?.search() else {
        return Ok(false);
    };
    let last: Option<i64> = ferropost_store::options::get(pg, LAST_CLEANUP)
        .await?
        .and_then(|v| v.parse().ok());
    // The job looks every hour: a little less than a day, or it would drift.
    if last.is_some_and(|last| now - last < DAY - 600) {
        return Ok(false);
    }
    for (username, ..) in store::quota_rows(pg, true).await? {
        let mut cmd = vec!["doveadm", "expunge", "-u", username.as_str()];
        cmd.extend(search.iter().map(String::as_str));
        // No answer from Docker ends the pass; the next hour tries again.
        let (_, stderr, code) =
            crate::docker::exec_status(&state.config.dovecot_container, &cmd).await?;
        if code != Some(0) {
            tracing::warn!(%username, ?code, error = stderr.trim(), "old mail not deleted");
        }
    }
    ferropost_store::options::set(pg, LAST_CLEANUP, &now.to_string()).await?;
    tracing::info!("old mail in Trash and Junk deleted");
    Ok(true)
}

// ---- quota alerts ------------------------------------------------------------

/// Mails a warning at 90% and 95% of a quota, once per day per level.
pub async fn send_quota_alerts(state: &AppState) -> Result<()> {
    let pg = &state.store.pg;
    let mut alerts = Vec::new();
    for (domain, quota, used) in store::domain_quotas(pg).await? {
        if let Some((level, pct)) = quota_alert(used, quota) {
            alerts.push(("domain", domain, used, quota, level, pct));
        }
    }
    for (username, _, _, used, quota, _) in store::quota_rows(pg, true).await? {
        if let Some((level, pct)) = quota_alert(used, quota) {
            alerts.push(("mailbox", username, used, quota, level, pct));
        }
    }
    for (kind, target, used, quota, level, pct) in alerts {
        let recipients = if kind == "mailbox" {
            vec![target.clone()]
        } else {
            store::domain_admins(pg, &target).await?
        };
        if recipients.is_empty() {
            tracing::debug!(domain = %target, "quota alert skipped: the domain has no administrator mailbox");
            continue;
        }
        let key = format!("quota-alert:{kind}:{target}:{level}");
        if !ferropost_store::ratelimit::first_in_window(&state.store.redis, &key, ALERT_HOLD_SECS)
            .await?
        {
            continue;
        }
        let (subject, text) = quota_alert_mail(kind, &target, used, quota, level, pct);
        let html = format!(
            "<pre style=\"font-family: sans-serif\">{}</pre>",
            crate::blocklist::escape(&text)
        );
        for to in recipients {
            system_mail::spawn(
                state,
                SystemMail {
                    to,
                    subject: subject.clone(),
                    html: html.clone(),
                    confirm_url: None,
                },
            );
        }
    }
    Ok(())
}

// ---- quota files (one-time) ----------------------------------------------------

/// Writes the `maildirsize` of every mailbox without one, once per
/// installation (guarded by a marker file), and has Dovecot count them.
pub async fn init_quota_files(state: &AppState) -> Result<()> {
    let marker = state.config.root.join("data/quota_init_done.mark");
    if marker.exists() {
        return Ok(());
    }
    let pg = &state.store.pg;
    let rows = store::quota_rows(pg, false).await?;
    for (username, local, domain, _, quota, quota_active) in &rows {
        let dir = crate::maildir::dir(state, domain, local);
        let created = tokio::task::spawn_blocking({
            let dir = dir.clone();
            let content = new_maildirsize(*quota, *quota_active == 1);
            move || write_if_missing(&dir, &content)
        })
        .await?;
        if let Err(err) = created {
            tracing::warn!(%username, path = %dir.display(), %err, "maildirsize not written");
        }
    }
    for (username, _, _, _, quota, quota_active) in &rows {
        if *quota_active != 1 || *quota <= 0 {
            continue;
        }
        if let Err(err) =
            crate::maildir::recalc_now(&state.config.dovecot_container, username).await
        {
            tracing::warn!(%username, error = %format!("{err:#}"), "doveadm quota recalc failed");
        }
    }
    if let Some(parent) = marker.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(
        &marker,
        format!(
            "First sync completed at {}",
            chrono::Utc::now().format("%Y-%m-%d %H:%M:%S")
        ),
    )?;
    tracing::info!("quota files initialised");
    Ok(())
}

fn write_if_missing(dir: &Path, content: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let file = dir.join("maildirsize");
    if !file.exists() {
        std::fs::write(&file, content)?;
    }
    for path in dir.parent().into_iter().chain([dir, file.as_path()]) {
        let _ = std::os::unix::fs::chown(path, Some(150), Some(8));
    }
    Ok(())
}
