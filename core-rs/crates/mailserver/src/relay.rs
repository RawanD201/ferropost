//! SMTP relays in Postfix, and the `relay` job: the one-off migration and
//! sync at start-up and the connection checks every five minutes.
//!
//! Files are rewritten and Postfix reloaded only when something changed;
//! `sasl_passwd`, which holds the relay passwords in clear, is readable by
//! its owner only; the relay maps stay on while dedicated-IP transports use
//! them.

use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use ferropost_domain::clock;
use ferropost_domain::relay::{self as rules, Login, Relay};
use ferropost_sender::smtp;
use ferropost_store::relay::{self as store, RelayRow};
use futures_util::StreamExt;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::postfix::{
    conf, create_if_missing, edit_main_cf_at, owe_reload, protect_map, reload_done, reload_owed,
    write_if_changed,
};
use crate::state::AppState;

/// The job's name in the configuration.
pub const JOB: &str = "relay";
const KEY_OPTION: &str = "relay_encryption_key";
const CHECK_EVERY: Duration = Duration::from_secs(300);
const CHECKS_AT_ONCE: usize = 5;
/// The relay files' name for [`owe_reload`].
const RELOAD: &str = "relay";

/// One sync at a time: it rewrites shared files.
static SYNC: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub use crate::state::RelayStatus as Status;

// ---- passwords -----------------------------------------------------------------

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

fn as_relay(row: &RelayRow) -> Relay {
    Relay {
        id: row.id,
        relay_host: row.relay_host.clone(),
        relay_port: row.relay_port.clone(),
        auth_user: row.auth_user.clone(),
        auth_method: row.auth_method.clone(),
        helo_name: row.helo_name.clone(),
        smtp_name: row.smtp_name.clone(),
        skip_tls_verify: row.skip_tls_verify == 1,
    }
}

// ---- files ---------------------------------------------------------------------

/// Writes the relay settings to Postfix and rspamd and reloads what
/// changed, or what an earlier sync could not reload.
pub async fn sync(state: &AppState) -> Result<()> {
    let _one = SYNC.lock().await;
    let owed = reload_owed(state, RELOAD);
    owe_reload(state, RELOAD)?;
    let pg = &state.store.pg;
    let rows = store::active(pg).await?;
    let relays: Vec<Relay> = rows.iter().map(as_relay).collect();
    let names = rules::service_names(&relays);

    // Which transport each bound sender domain uses (read live by Postfix).
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let bound = store::domains_of(pg, &ids).await?;
    let routes: Vec<(String, String)> = bound
        .iter()
        .filter_map(|(id, domain)| {
            let at = ids.iter().position(|i| i == id)?;
            Some((format!("@{domain}"), names[at].clone()))
        })
        .collect();
    store::replace_relay_transports(pg, &routes).await?;
    let enabled = !rows.is_empty() || store::other_transports(pg).await?;

    let sasl = {
        let mut logins: Vec<(&Relay, String, Option<Vec<String>>)> = Vec::new();
        for (row, relay) in rows.iter().zip(&relays) {
            if row.auth_user.is_empty() {
                continue;
            }
            let only_for = rules::shares_server(relay, &relays).then(|| {
                bound
                    .iter()
                    .filter(|(id, _)| *id == row.id)
                    .map(|(_, domain)| domain.to_ascii_lowercase())
                    .collect()
            });
            match decrypt(state, &row.auth_password).await {
                Ok(password) => logins.push((relay, password, only_for)),
                Err(err) => {
                    tracing::warn!(relay = row.id, error = %format!("{err:#}"), "relay skipped")
                }
            }
        }
        let login_refs: Vec<Login<'_>> = logins
            .iter()
            .map(|(relay, password, only_for)| Login {
                host: &relay.relay_host,
                port: &relay.relay_port,
                user: &relay.auth_user,
                password,
                only_for: only_for.as_deref(),
            })
            .collect();
        rules::sasl_passwd(!relays.is_empty(), &login_refs)
    };
    let env = &state.config.env;
    let (db_user, db_pass, db_name) = (
        env.get("DBUSER")
            .unwrap_or_else(|| state.config.database.user.clone()),
        env.get("DBPASS").unwrap_or_default(),
        env.get("DBNAME")
            .unwrap_or_else(|| state.config.database.name.clone()),
    );

    let state2 = state.clone();
    let changed = tokio::task::spawn_blocking(move || -> Result<bool> {
        let state = &state2;
        let dir = &state.config.postfix_conf_dir;
        if !dir.is_dir() {
            bail!("Postfix configuration directory does not exist: {}", dir.display());
        }
        std::fs::create_dir_all(dir.join("conf"))?;
        std::fs::create_dir_all(dir.join("sql"))?;
        let now = clock::local(clock::now(), clock::Form::TIME);
        let mut changed = false;

        changed |= write_if_changed(&conf(state, "conf/sasl_passwd"), &sasl, Some(0o600))?;
        changed |= create_if_missing(
            &conf(state, "conf/sender_relay_maps_primary"),
            &format!("# Created on {now}\n# This file maps sender domains to relay hosts\n"),
            0o644,
        )?;
        changed |= create_if_missing(
            &conf(state, "conf/sasl_passwd_primary"),
            &format!(
                "# Created on {now}\n# This file contains SASL authentication credentials for relay hosts\n"
            ),
            0o600,
        )?;
        for map in ["conf/sasl_passwd", "conf/sasl_passwd_primary"] {
            protect_map(&conf(state, map))?;
        }
        for (file, content) in rules::sql_maps(&db_user, &db_pass, &db_name) {
            // The database password is in them; `reload_postfix` lets
            // Postfix's group read them.
            changed |= create_if_missing(&dir.join("sql").join(file), &content, 0o600)?;
        }

        let master = conf(state, "master.cf");
        if master.exists() {
            changed |= crate::master_cf::edit(&master, |c| rules::apply_master(c, &relays))?;
        } else {
            tracing::warn!(path = %master.display(), "master.cf missing; relay transports not written");
        }
        changed |= edit_main_cf_at(&conf(state, "main.cf"), |current| {
            rules::apply_main(current, enabled)
        })?;

        // Postfix needs the compiled maps too.
        for map in ["sasl_passwd", "sasl_passwd_primary", "sender_relay_maps_primary"] {
            changed |= !conf(state, &format!("conf/{map}.db")).exists();
        }
        Ok(changed)
    })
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

// ---- connection checks --------------------------------------------------------

/// HELO name for tests: the console's host name.
fn hello(state: &AppState) -> String {
    state
        .config
        .env
        .get("FERROPOST_HOSTNAME")
        .filter(|h| rules::valid_host(h))
        .unwrap_or_else(|| "localhost".to_owned())
}

/// Tests a relay with a login in clear, with the encryption Postfix uses for
/// it. The error is the console message.
pub async fn test(
    state: &AppState,
    host: &str,
    port: &str,
    user: &str,
    password: &str,
    any_certificate: bool,
) -> std::result::Result<smtp::Probe, String> {
    let (host, port) = (host.trim(), port.trim());
    if host.is_empty() || port.is_empty() {
        return Err("SMTP host and port are required.".to_owned());
    }
    if !user.is_empty() && password.is_empty() {
        return Err("Password is required when username is provided.".to_owned());
    }
    let port: u16 = port
        .parse()
        .ok()
        .filter(|p| *p > 0)
        .ok_or_else(|| "SMTP port must be between 1 and 65535".to_owned())?;
    let login = (!user.is_empty()).then_some((user, password));
    if rules::has_no_name_to_check(host, port, login.is_some(), any_certificate) {
        return Err(rules::NO_NAME.to_owned());
    }
    smtp::probe(host, port, login, any_certificate, &hello(state))
        .await
        .map_err(|err| match err.to_string() {
            known if [smtp::UNVERIFIED, smtp::UNENCRYPTED].contains(&known.as_str()) => {
                tracing::info!(relay = %host, error = %format!("{err:#}"), "relay refused");
                known
            }
            _ => format!("SMTP connection failed: {err:#}"),
        })
}

/// Checks one relay and remembers the result.
pub async fn check(state: &AppState, row: &RelayRow) -> Status {
    let password = if row.auth_user.is_empty() {
        Ok(String::new())
    } else {
        decrypt(state, &row.auth_password)
            .await
            .map_err(|e| format!("{e:#}"))
    };
    let status = match password {
        Ok(password) => match test(
            state,
            &row.relay_host,
            &row.relay_port,
            if rules::logs_in(&row.auth_user, &row.auth_method) {
                &row.auth_user
            } else {
                ""
            },
            &password,
            row.skip_tls_verify == 1,
        )
        .await
        {
            Ok(_) => Status {
                status: true,
                msg: "Connection normal".to_owned(),
            },
            Err(msg) => Status { status: false, msg },
        },
        Err(msg) => Status { status: false, msg },
    };
    state
        .caches
        .relay_status
        .insert(row.id, status.clone())
        .await;
    status
}

/// Checks a relay in the background (after it is created or changed).
pub fn check_soon(state: &AppState, id: i64) {
    let state = state.clone();
    tokio::spawn(async move {
        state.caches.relay_status.invalidate(&id).await;
        if let Ok(Some(row)) = store::get(&state.store.pg, id).await
            && row.active == 1
        {
            check(&state, &row).await;
        }
    });
}

/// The status the console shows for a relay.
pub async fn status_of(state: &AppState, row: &RelayRow) -> Status {
    if row.active != 1 {
        return Status {
            status: false,
            msg: "Relay is disabled".to_owned(),
        };
    }
    state
        .caches
        .relay_status
        .get(&row.id)
        .await
        .unwrap_or_else(|| Status {
            status: false,
            msg: "Status unknown (under check)".to_owned(),
        })
}

async fn check_all(state: &AppState) -> Result<()> {
    let rows = store::active(&state.store.pg).await?;
    futures_util::stream::iter(rows)
        .for_each_concurrent(CHECKS_AT_ONCE, |row| {
            let state = state.clone();
            async move {
                let status = check(&state, &row).await;
                tracing::debug!(relay = row.id, ok = status.status, msg = %status.msg, "relay checked");
            }
        })
        .await;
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
                if let Err(err) = check_all(&checks).await {
                    tracing::warn!(error = %format!("{err:#}"), "relay checks failed");
                }
                wait = CHECK_EVERY;
            }
        }),
    ]
}
