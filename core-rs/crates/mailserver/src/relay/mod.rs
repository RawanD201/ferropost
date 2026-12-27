//! SMTP relays in Postfix, and the `relay` job: the one-off migration and
//! sync at start-up and the connection checks every five minutes.
//!
//! Files are rewritten and Postfix reloaded only when something changed;
//! `sasl_passwd`, which holds the relay passwords in clear, is readable by
//! its owner only.

mod check;
mod files;

use std::time::Duration;

use anyhow::{Result, anyhow};
use ferropost_domain::clock;
use ferropost_domain::relay as rules;
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub use check::{check, check_soon, status_of, test};

use crate::postfix::{conf, edit_main_cf_at, owe_reload, reload_done, reload_owed};
use crate::state::AppState;

/// The job's name in the configuration.
pub const JOB: &str = "relay";
const KEY_OPTION: &str = "relay_encryption_key";
const CHECK_EVERY: Duration = Duration::from_secs(300);
/// The relay files' name for [`owe_reload`].
const RELOAD: &str = "relay";

/// One sync at a time: it rewrites shared files.
static SYNC: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub use crate::state::RelayStatus as Status;

/// The key relay passwords are encrypted with (created on first use). A
/// stored key that is not valid is an error rather than being replaced,
/// which would make every stored password unreadable.
async fn key(state: &AppState) -> Result<[u8; 16]> {
    let fresh = {
        use rand::Rng;
        let mut bytes = [0u8; 16];
        rand::rng().fill_bytes(&mut bytes);
        hex::encode(bytes)
    };
    let stored = ferropost_store::options::get_or_init(&state.store.pg, KEY_OPTION, &fresh).await?;
    rules::password_key(&stored).ok_or_else(|| anyhow!("{KEY_OPTION} is not a valid key"))
}

pub async fn encrypt(state: &AppState, password: &str) -> Result<String> {
    Ok(rules::encrypt_password(&key(state).await?, password))
}

pub async fn decrypt(state: &AppState, stored: &str) -> Result<String> {
    rules::decrypt_password(&key(state).await?, stored)
        .ok_or_else(|| anyhow!("the stored relay password cannot be decrypted"))
}

/// Writes the relay settings to Postfix and rspamd and reloads what
/// changed, or what an earlier sync could not reload.
pub async fn sync(state: &AppState) -> Result<()> {
    let _one = SYNC.lock().await;
    let owed = reload_owed(state, RELOAD);
    owe_reload(state, RELOAD)?;
    let files = files::Files::make(state).await?;
    let for_files = state.clone();
    let changed = tokio::task::spawn_blocking(move || files.write(&for_files))
        .await
        .map_err(|e| anyhow!("relay sync: {e}"))??;
    if changed || owed {
        reload_postfix(state).await?;
    }
    reload_done(state, RELOAD);
    if let Err(err) = crate::dkim::sync_signing(state).await {
        tracing::warn!(error = %format!("{err:#}"), "DKIM signing config not updated");
    }
    Ok(())
}

async fn reload_postfix(state: &AppState) -> Result<()> {
    const RELAY_MAP: &str = "/etc/postfix/sql/pgsql_sender_relay_maps.cf";
    const TRANSPORT_MAP: &str = "/etc/postfix/sql/pgsql_sender_transport_maps.cf";
    let container = &state.config.postfix_container;
    for cmd in [
        // As the container's start script leaves them.
        &["chown", "root:postfix", RELAY_MAP, TRANSPORT_MAP][..],
        &["chmod", "640", RELAY_MAP, TRANSPORT_MAP],
        &["postmap", "/etc/postfix/conf/sender_relay_maps_primary"],
        &["postmap", "/etc/postfix/conf/sasl_passwd_primary"],
        &["postmap", "/etc/postfix/conf/sasl_passwd"],
        &["postfix", "reload"],
    ] {
        crate::docker::exec_ok(container, cmd).await?;
    }
    Ok(())
}

/// The one-off migration of hand-written transport maps, then a sync. The
/// marker file keeps its old name, so installs migrated earlier are left
/// alone.
async fn first_sync(state: &AppState) -> Result<()> {
    let marker = state
        .config
        .root
        .join("data/SMTP_relay_sync_config_mark2.pl");
    if !marker.exists() {
        let main = conf(state, "main.cf");
        if main.exists() {
            edit_main_cf_at(&main, rules::migrate_main)?;
        }
    }
    sync(state).await?;
    if !marker.exists() {
        if let Some(dir) = marker.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(
            &marker,
            format!(
                "First sync completed at {}",
                clock::local(clock::now(), clock::Form::TIME)
            ),
        )?;
    }
    Ok(())
}

pub fn spawn(state: &AppState, mut shutdown: watch::Receiver<bool>) -> Vec<JoinHandle<()>> {
    if !state.config.runs_job(JOB) {
        return Vec::new();
    }
    tracing::info!("relay job started");
    let start = state.clone();
    let checks = state.clone();
    vec![
        tokio::spawn(async move {
            if let Err(err) = first_sync(&start).await {
                tracing::warn!(error = %format!("{err:#}"), "relay start-up sync failed");
            }
        }),
        tokio::spawn(async move {
            let mut wait = Duration::from_secs(10);
            loop {
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    _ = shutdown.changed() => return,
                }
                if reload_owed(&checks, RELOAD)
                    && let Err(err) = sync(&checks).await
                {
                    tracing::warn!(error = %format!("{err:#}"), "relays still not taken over by Postfix");
                }
                if let Err(err) = check::check_all(&checks).await {
                    tracing::warn!(error = %format!("{err:#}"), "relay checks failed");
                }
                wait = CHECK_EVERY;
            }
        }),
    ]
}
