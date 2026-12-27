//! Whether the relays answer: tests from the console, and the checks of the
//! `relay` job, whose results the list shows.

use anyhow::Result;
use ferropost_domain::relay as rules;
use ferropost_sender::smtp;
use ferropost_store::relay::{self as store, RelayRow};
use futures_util::StreamExt;

use super::decrypt;
use crate::state::{AppState, RelayStatus as Status};

const CHECKS_AT_ONCE: usize = 5;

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

pub(super) async fn check_all(state: &AppState) -> Result<()> {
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
