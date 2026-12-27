//! The relays in Postfix's files: what goes into them is made from the
//! database first, then written in one go. They change only when their
//! content does.

use anyhow::{Result, bail};
use ferropost_domain::clock;
use ferropost_domain::relay::{self as rules, Login, Relay};
use ferropost_store::relay::{self as store, RelayRow};

use super::decrypt;
use crate::postfix::{conf, create_if_missing, edit_main_cf_at, protect_map, write_if_changed};
use crate::state::AppState;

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

/// What the files say.
pub(super) struct Files {
    relays: Vec<Relay>,
    /// Whether `main.cf` names the relay maps. They stay on while
    /// dedicated-IP transports use them.
    enabled: bool,
    /// `conf/sasl_passwd`
    passwords: String,
    /// Name and content of the maps in `sql/`.
    maps: [(&'static str, String); 2],
}

impl Files {
    /// Makes them for the active relays. Which relay a sender domain uses is
    /// written to the database, where Postfix looks it up.
    pub(super) async fn make(state: &AppState) -> Result<Self> {
        let pg = &state.store.pg;
        let rows = store::active(pg).await?;
        let relays: Vec<Relay> = rows.iter().map(as_relay).collect();
        let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
        let bound = store::domains_of(pg, &ids).await?;

        let names = rules::service_names(&relays);
        let routes: Vec<(String, String)> = bound
            .iter()
            .filter_map(|(id, domain)| {
                let at = ids.iter().position(|i| i == id)?;
                Some((format!("@{domain}"), names[at].clone()))
            })
            .collect();
        store::replace_relay_transports(pg, &routes).await?;

        let env = &state.config.env;
        let database = &state.config.database;
        Ok(Self {
            enabled: !rows.is_empty() || store::other_transports(pg).await?,
            passwords: passwords(state, &rows, &relays, &bound).await,
            maps: rules::sql_maps(
                &env.get("DBUSER").unwrap_or_else(|| database.user.clone()),
                &env.get("DBPASS").unwrap_or_default(),
                &env.get("DBNAME").unwrap_or_else(|| database.name.clone()),
            ),
            relays,
        })
    }

    /// Writes them; whether Postfix has to be reloaded.
    pub(super) fn write(&self, state: &AppState) -> Result<bool> {
        let dir = &state.config.postfix_conf_dir;
        if !dir.is_dir() {
            bail!(
                "Postfix configuration directory does not exist: {}",
                dir.display()
            );
        }
        std::fs::create_dir_all(dir.join("conf"))?;
        std::fs::create_dir_all(dir.join("sql"))?;
        let mut changed = self.write_maps(state)?;

        let master = conf(state, "master.cf");
        if master.exists() {
            changed |= crate::master_cf::edit(&master, |c| rules::apply_master(c, &self.relays))?;
        } else {
            tracing::warn!(path = %master.display(), "master.cf missing; relay transports not written");
        }
        changed |= edit_main_cf_at(&conf(state, "main.cf"), |current| {
            rules::apply_main(current, self.enabled)
        })?;

        // Postfix needs the compiled maps too.
        for map in [
            "sasl_passwd",
            "sasl_passwd_primary",
            "sender_relay_maps_primary",
        ] {
            changed |= !conf(state, &format!("conf/{map}.db")).exists();
        }
        Ok(changed)
    }

    /// The passwords, readable by their owner only; two empty maps for
    /// entries of one's own; and the maps that look in the database.
    fn write_maps(&self, state: &AppState) -> Result<bool> {
        let now = clock::local(clock::now(), clock::Form::TIME);
        let mut changed = write_if_changed(
            &conf(state, "conf/sasl_passwd"),
            &self.passwords,
            Some(0o600),
        )?;
        for (file, about, mode) in [
            (
                "conf/sender_relay_maps_primary",
                "maps sender domains to relay hosts",
                0o644,
            ),
            (
                "conf/sasl_passwd_primary",
                "contains SASL authentication credentials for relay hosts",
                0o600,
            ),
        ] {
            let content = format!("# Created on {now}\n# This file {about}\n");
            changed |= create_if_missing(&conf(state, file), &content, mode)?;
        }
        for map in ["conf/sasl_passwd", "conf/sasl_passwd_primary"] {
            protect_map(&conf(state, map))?;
        }
        for (file, content) in &self.maps {
            // The database password is in them; `reload_postfix` lets
            // Postfix's group read them.
            let path = state.config.postfix_conf_dir.join("sql").join(file);
            changed |= create_if_missing(&path, content, 0o600)?;
        }
        Ok(changed)
    }
}

/// The text of `sasl_passwd`. A relay whose password cannot be read is left
/// out.
async fn passwords(
    state: &AppState,
    rows: &[RelayRow],
    relays: &[Relay],
    bound: &[(i64, String)],
) -> String {
    let mut logins: Vec<(&Relay, String, Option<Vec<String>>)> = Vec::new();
    for (row, relay) in rows.iter().zip(relays) {
        if row.auth_user.is_empty() {
            continue;
        }
        let only_for = rules::shares_server(relay, relays).then(|| {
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
    let logins: Vec<Login<'_>> = logins
        .iter()
        .map(|(relay, password, only_for)| Login {
            host: &relay.relay_host,
            port: &relay.relay_port,
            user: &relay.auth_user,
            password,
            only_for: only_for.as_deref(),
        })
        .collect();
    rules::sasl_passwd(!relays.is_empty(), &logins)
}
