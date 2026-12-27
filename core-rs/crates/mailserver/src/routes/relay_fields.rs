//! What a relay is saved with: the fields of `relay/add` and `relay/edit`,
//! each checked before it reaches Postfix's files (a line break in the HELO
//! name would add options to `master.cf`).

use ferropost_domain::relay as rules;
use ferropost_store::relay::{self as store, RelayChanges, RelayRow};
use serde::Deserialize;
use serde_json::Value;

use crate::de::opt_i64;
use crate::envelope::ApiError;
use crate::state::AppState;

/// A string, number or bool as text (the console sends the port as a
/// number); `None` when missing or empty.
pub(super) fn opt_text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(match Option::<Value>::deserialize(d)? {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.trim().to_owned()).filter(|s| !s.is_empty()),
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::Bool(b)) => Some(b.to_string()),
        Some(other) => Some(other.to_string()),
    })
}

/// Like [`opt_text`] but keeps an explicit empty string (`auth_user: ""`
/// switches the login off).
fn opt_raw<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(match Option::<Value>::deserialize(d)? {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.trim().to_owned()),
        Some(other) => Some(other.to_string()),
    })
}

/// A relay as the console sends it. What is absent stays as it is when a
/// relay is changed, and is empty for a new one.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct RelayBody {
    #[serde(deserialize_with = "opt_text")]
    remark: Option<String>,
    #[serde(deserialize_with = "opt_text")]
    rtype: Option<String>,
    #[serde(deserialize_with = "opt_text")]
    pub(super) relay_host: Option<String>,
    #[serde(deserialize_with = "opt_text")]
    pub(super) relay_port: Option<String>,
    /// Empty: the relay needs no login.
    #[serde(deserialize_with = "opt_raw")]
    auth_user: Option<String>,
    #[serde(deserialize_with = "opt_raw")]
    auth_password: Option<String>,
    #[serde(deserialize_with = "opt_raw")]
    ip: Option<String>,
    #[serde(deserialize_with = "opt_raw")]
    host: Option<String>,
    #[serde(deserialize_with = "opt_i64")]
    active: Option<i64>,
    pub(super) sender_domains: Option<Vec<String>>,
    #[serde(deserialize_with = "opt_text")]
    auth_method: Option<String>,
    #[serde(deserialize_with = "opt_i64")]
    skip_tls_verify: Option<i64>,
    #[serde(deserialize_with = "opt_raw")]
    helo_name: Option<String>,
    #[serde(deserialize_with = "opt_text")]
    smtp_name: Option<String>,
}

impl RelayBody {
    /// Whether it names a user without a password, or the other way round.
    pub(super) fn half_a_login(&self) -> bool {
        let empty = |v: &Option<String>| v.as_deref().unwrap_or_default().is_empty();
        empty(&self.auth_user) != empty(&self.auth_password)
    }

    /// The checked fields; what is absent stays as in `current`.
    pub(super) async fn checked(
        &self,
        state: &AppState,
        lang: &str,
        current: &RelayRow,
    ) -> Result<RelayChanges, ApiError> {
        for (field, value, max) in [
            ("remark", &self.remark, 255),
            ("rtype", &self.rtype, 30),
            ("smtp_name", &self.smtp_name, 50),
        ] {
            len_ok(field, value.as_deref().unwrap_or_default(), max)?;
        }
        let relay_host = self.relay_host.as_deref().map(|h| host("relay_host", h));
        let mut changes = RelayChanges {
            remark: self.remark.clone(),
            rtype: self.rtype.clone(),
            relay_host: relay_host.transpose()?,
            relay_port: self.relay_port.as_deref().map(port).transpose()?,
            ip: self.ip.as_deref().map(spf_ip).transpose()?,
            host: self.host.as_deref().map(spf_host).transpose()?,
            active: flag("active", self.active)?,
            skip_tls_verify: flag("skip_tls_verify", self.skip_tls_verify)?,
            helo_name: self.helo_name.as_deref().map(helo_name).transpose()?,
            smtp_name: self.smtp_name.clone(),
            auth_method: self.auth_method.as_deref().map(auth_method).transpose()?,
            ..RelayChanges::default()
        };
        self.login(state, lang, current, &mut changes).await?;
        check_name(state, lang, &changes, current)?;
        Ok(changes)
    }

    /// The login: an empty user switches it off; a new password replaces the
    /// stored one; no password keeps it, but only for the server and user it
    /// was saved with, so it never goes to another server.
    async fn login(
        &self,
        state: &AppState,
        lang: &str,
        current: &RelayRow,
        changes: &mut RelayChanges,
    ) -> Result<(), ApiError> {
        let password = self.auth_password.as_deref().unwrap_or_default();
        let user = self.auth_user.as_deref();
        if user == Some("") {
            changes.auth_user = Some(String::new());
            changes.auth_password = Some(String::new());
            changes.auth_method = Some("NONE".to_owned());
            return Ok(());
        }
        if user.is_some() && password.is_empty() && current.auth_password.is_empty() {
            return Err(login_incomplete(state, lang));
        }
        if !rules::valid_login(user.unwrap_or("x"), password) {
            return Err(ApiError::Validation(
                "auth_user or auth_password contains characters Postfix cannot store".to_owned(),
            ));
        }
        if let Some(user) = user {
            changes.auth_user = Some(user.to_owned());
            if changes.auth_method.is_none() && current.auth_method.eq_ignore_ascii_case("NONE") {
                changes.auth_method = Some("LOGIN".to_owned());
            }
        }
        if !password.is_empty() {
            changes.auth_password = Some(crate::relay::encrypt(state, password).await?);
        } else if !current.auth_password.is_empty() && !same_login(changes, current) {
            return Err(ApiError::Validation(state.i18n.tr(
                lang,
                "Enter the password again: the saved one is only used with the server, port and user name it was saved for",
                &[],
            )));
        }
        Ok(())
    }
}

pub(super) fn login_incomplete(state: &AppState, lang: &str) -> ApiError {
    ApiError::Validation(state.i18n.tr(
        lang,
        "Both auth_user and auth_password must be provided when using authentication",
        &[],
    ))
}

/// Whether the relay still has the server, port and user it had.
fn same_login(changes: &RelayChanges, current: &RelayRow) -> bool {
    let host = current.relay_host.trim().trim_end_matches('.');
    let kept = |change: &Option<String>, stored: &str| {
        change.as_deref().is_none_or(|new| new == stored.trim())
    };
    changes
        .relay_host
        .as_deref()
        .is_none_or(|new| new.eq_ignore_ascii_case(host))
        && kept(&changes.relay_port, &current.relay_port)
        && kept(&changes.auth_user, &current.auth_user)
}

/// Refuses a relay whose certificate could never be verified: Postfix would
/// keep its mail back.
fn check_name(
    state: &AppState,
    lang: &str,
    changes: &RelayChanges,
    current: &RelayRow,
) -> Result<(), ApiError> {
    fn now<'a>(change: &'a Option<String>, stored: &'a str) -> &'a str {
        change.as_deref().unwrap_or(stored.trim())
    }
    let host = now(&changes.relay_host, &current.relay_host);
    let port = now(&changes.relay_port, &current.relay_port);
    let login = rules::logs_in(
        now(&changes.auth_user, &current.auth_user),
        now(&changes.auth_method, &current.auth_method),
    );
    let any_certificate = changes
        .skip_tls_verify
        .map_or(current.skip_tls_verify == 1, |v| v == 1);
    if rules::has_no_name_to_check(host, port.parse().unwrap_or(0), login, any_certificate) {
        return Err(ApiError::Validation(state.i18n.tr(
            lang,
            rules::NO_NAME,
            &[],
        )));
    }
    Ok(())
}

fn len_ok(field: &str, value: &str, max: usize) -> Result<(), ApiError> {
    if value.chars().count() > max {
        return Err(ApiError::Validation(format!(
            "{field} must be at most {max} characters"
        )));
    }
    Ok(())
}

fn port(value: &str) -> Result<String, ApiError> {
    value
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|p| *p > 0)
        .map(|p| p.to_string())
        .ok_or_else(|| ApiError::Validation("relay_port must be between 1 and 65535".to_owned()))
}

pub(super) fn host(field: &str, value: &str) -> Result<String, ApiError> {
    let value = value.trim().trim_end_matches('.').to_ascii_lowercase();
    if !rules::valid_host(&value) {
        return Err(ApiError::Validation(format!(
            "{field} must be a host name or IP address"
        )));
    }
    Ok(value)
}

/// Empty: Postfix uses the server's own name.
fn helo_name(value: &str) -> Result<String, ApiError> {
    if value.is_empty() {
        return Ok(String::new());
    }
    host("helo_name", value)
}

fn auth_method(value: &str) -> Result<String, ApiError> {
    let value = value.trim().to_ascii_uppercase();
    match value.as_str() {
        "LOGIN" | "PLAIN" | "CRAM-MD5" | "NONE" => Ok(value),
        _ => Err(ApiError::Validation(
            "auth_method must be LOGIN, PLAIN, CRAM-MD5 or NONE".to_owned(),
        )),
    }
}

fn flag(field: &str, value: Option<i64>) -> Result<Option<i16>, ApiError> {
    match value {
        None => Ok(None),
        Some(v @ (0 | 1)) => Ok(Some(v as i16)),
        Some(_) => Err(ApiError::Validation(format!("{field} must be 0 or 1"))),
    }
}

fn spf_ip(value: &str) -> Result<String, ApiError> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(String::new());
    }
    value
        .trim_start_matches('+')
        .trim_start_matches("ip4:")
        .trim_start_matches("ip6:")
        .parse::<std::net::IpAddr>()
        .map(|ip| ip.to_string())
        .map_err(|_| ApiError::Validation("ip must be an IP address".to_owned()))
}

fn spf_host(value: &str) -> Result<String, ApiError> {
    let value = value.trim().trim_start_matches("include:");
    if value.is_empty() {
        return Ok(String::new());
    }
    host("host", value)
}

/// Lower-cased sender domains without the optional `@`, each one of the
/// server's domains.
pub(super) async fn sender_domains(
    state: &AppState,
    lang: &str,
    raw: &[String],
) -> Result<Vec<String>, ApiError> {
    let mut domains: Vec<String> = Vec::new();
    for d in raw {
        let d = d.trim().trim_start_matches('@').to_ascii_lowercase();
        if !d.is_empty() && !domains.contains(&d) {
            domains.push(d);
        }
    }
    let known = store::known_domains(&state.store.pg, &domains).await?;
    if let Some(unknown) = domains.iter().find(|d| !known.contains(d)) {
        return Err(ApiError::Validation(state.i18n.tr(
            lang,
            "The domain {} is not one of your domains",
            &[unknown],
        )));
    }
    Ok(domains)
}
