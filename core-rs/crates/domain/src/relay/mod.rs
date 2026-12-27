//! SMTP relays: what sends a sender domain's mail through another provider.
//! Pure rules; `postfix` makes the texts for Postfix's files.

mod dkim;
mod password;
mod postfix;
mod spf;

use std::net::IpAddr;

use sha2::{Digest, Sha256};

pub use dkim::{DKIM_RULES, dkim_signed_domains, dkim_signing_conf};
pub use password::{decrypt_password, encrypt_password, password_key};
pub use postfix::{
    Login, MAIN_BEGIN, MAIN_END, MASTER_BEGIN, MASTER_END, apply_main, apply_master, master_block,
    migrate_main, sasl_passwd, sql_maps,
};
pub use spf::{server_spf, spf_suggestion, spf_with_relay};

/// A relay as stored in `bm_relay_config` (`auth_password` encrypted).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Relay {
    pub id: i64,
    pub relay_host: String,
    pub relay_port: String,
    pub auth_user: String,
    pub auth_method: String,
    pub helo_name: String,
    pub smtp_name: String,
    pub skip_tls_verify: bool,
}

impl Relay {
    /// Whether Postfix signs in to the relay.
    pub fn logs_in(&self) -> bool {
        logs_in(&self.auth_user, &self.auth_method)
    }
}

/// Whether Postfix signs in to a relay with this user name and method.
pub fn logs_in(user: &str, method: &str) -> bool {
    !user.is_empty() && !method.eq_ignore_ascii_case("NONE")
}

/// Name older installs gave relays created without a name of their own.
pub const GENERIC_NAME: &str = "Custom SMTP Relay";
/// Postfix keeps service names short (they become socket paths).
const MAX_SERVICE_NAME: usize = 64;

fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut gap = false;
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            gap = false;
        } else if !gap {
            out.push('_');
            gap = true;
        }
    }
    out
}

/// A relay's Postfix service name: `smtp_Custom_<name>` for a named relay,
/// else `smtp_Relay_<host>[_<user>]_<id>`; too long names keep a hash and
/// the ID.
pub fn service_name(relay: &Relay) -> String {
    let name = relay.smtp_name.trim();
    let full = if !name.is_empty() && name != GENERIC_NAME {
        format!("smtp_Custom_{}", clean(name))
    } else {
        let host = clean(&relay.relay_host);
        let user = match relay.auth_user.split_once('@') {
            Some((local, _)) => clean(local),
            None => {
                let head = relay.auth_user.as_bytes();
                clean(&String::from_utf8_lossy(&head[..head.len().min(5)]))
            }
        };
        if user.is_empty() {
            format!("smtp_Relay_{host}_{}", relay.id)
        } else {
            format!("smtp_Relay_{host}_{user}_{}", relay.id)
        }
    };
    truncate(&full)
}

fn truncate(name: &str) -> String {
    if name.len() <= MAX_SERVICE_NAME {
        return name.to_owned();
    }
    let suffix = name
        .rfind('_')
        .filter(|i| *i > 0)
        .map_or("", |i| &name[i..]);
    let hash = hex::encode(Sha256::digest(name.as_bytes()));
    let prefix = if name.starts_with("smtp_Custom_") {
        "smtp_Custom"
    } else if name.starts_with("smtp_Relay_") {
        "smtp_Relay"
    } else {
        "smtp"
    };
    let mut out = format!("{prefix}_{}{suffix}", &hash[..12]);
    out.truncate(MAX_SERVICE_NAME);
    out
}

/// Service names for `relays`, made unique: two relays with the same name
/// would otherwise define one Postfix service twice.
pub fn service_names(relays: &[Relay]) -> Vec<String> {
    let mut names: Vec<String> = Vec::with_capacity(relays.len());
    for relay in relays {
        let mut name = service_name(relay);
        while names.contains(&name) {
            name = truncate(&format!("{name}_{}", relay.id));
        }
        names.push(name);
    }
    names
}

/// Whether another relay logs in to the same server and port. Postfix looks
/// a password up by server, so such relays need theirs by sender domain.
pub fn shares_server(relay: &Relay, relays: &[Relay]) -> bool {
    !relay.auth_user.is_empty()
        && relays.iter().any(|other| {
            other.id != relay.id
                && !other.auth_user.is_empty()
                && other.relay_port == relay.relay_port
                && other.relay_host.eq_ignore_ascii_case(&relay.relay_host)
        })
}

/// Whether a relay's port starts with TLS: 465, or 2465, which Amazon SES and
/// others offer where 465 is blocked.
pub fn implicit_tls(port: u16) -> bool {
    matches!(port, 465 | 2465)
}

/// How the connection to a relay is encrypted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encryption {
    /// With a certificate that is valid for the relay's host name.
    Checked,
    /// With any certificate.
    Required,
    /// When the server offers it, with any certificate.
    Offered,
}

/// The encryption for a relay. A password only goes to a server that proves
/// its name, unless `any_certificate` was allowed. A relay without a login is
/// treated as every other mail server, except on the ports made for encryption.
pub fn encryption(port: u16, login: bool, any_certificate: bool) -> Encryption {
    let made_for_it = implicit_tls(port) || port == 587;
    match (made_for_it, login, any_certificate) {
        (true, _, true) => Encryption::Required,
        (true, _, false) | (false, true, false) => Encryption::Checked,
        (false, _, _) => Encryption::Offered,
    }
}

/// Why such a relay is refused.
pub const NO_NAME: &str = "The certificate of a server given as an IP address cannot be verified. Enter its host name, or allow a certificate that cannot be verified.";

/// Whether this relay's certificate would have to be checked, but cannot be:
/// Postfix compares it with a name, and an IP address is none.
pub fn has_no_name_to_check(host: &str, port: u16, login: bool, any_certificate: bool) -> bool {
    host.parse::<IpAddr>().is_ok()
        && encryption(port, login, any_certificate) == Encryption::Checked
}

/// A relay host or HELO name: a host name or an IP address. These end up
/// in Postfix files, where a line break in the HELO name would add options
/// to `master.cf`.
pub fn valid_host(host: &str) -> bool {
    host.parse::<IpAddr>().is_ok() || crate::settings::is_valid_hostname(host)
}

/// A login value for `sasl_passwd`: printable, no spaces in the user name,
/// no `:` in it either (it separates user and password).
pub fn valid_login(user: &str, password: &str) -> bool {
    let printable = |s: &str| s.chars().all(|c| !c.is_control());
    printable(user)
        && printable(password)
        && !user.contains(char::is_whitespace)
        && !user.contains(':')
        && user.len() <= 255
        && password.len() <= 255
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn relay(id: i64, name: &str, host: &str, port: &str, user: &str) -> Relay {
        Relay {
            id,
            relay_host: host.into(),
            relay_port: port.into(),
            auth_user: user.into(),
            auth_method: "LOGIN".into(),
            smtp_name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn names_services_after_relays() {
        assert_eq!(
            service_name(&relay(3, "AWS SES (Tokyo)", "h", "587", "u")),
            "smtp_Custom_AWS_SES_Tokyo_"
        );
        assert_eq!(
            service_name(&relay(
                7,
                GENERIC_NAME,
                "email-smtp.x.com",
                "587",
                "bob@x.com"
            )),
            "smtp_Relay_email_smtp_x_com_bob_7"
        );
        assert_eq!(
            service_name(&relay(8, GENERIC_NAME, "1.2.3.4", "25", "abcdefgh")),
            "smtp_Relay_1_2_3_4_abcde_8"
        );
        let long = service_name(&relay(42, GENERIC_NAME, &"a".repeat(80), "25", ""));
        assert!(long.len() <= 64 && long.starts_with("smtp_Relay_") && long.ends_with("_42"));
        let twins = service_names(&[
            relay(1, "Gmail", "a", "587", ""),
            relay(2, "Gmail", "b", "587", ""),
        ]);
        assert_eq!(twins, ["smtp_Custom_Gmail", "smtp_Custom_Gmail_2"]);
        let taken = service_names(&[
            relay(1, "Gmail", "a", "587", ""),
            relay(3, "Gmail 2", "b", "587", ""),
            relay(2, "Gmail", "c", "587", ""),
        ]);
        assert_eq!(taken[2], "smtp_Custom_Gmail_2_2");
    }

    #[test]
    fn passwords_go_to_a_checked_server_only() {
        use Encryption::{Checked, Offered, Required};
        for (port, login, any_certificate, expected) in [
            (587, true, false, Checked),
            (465, true, false, Checked),
            (2465, false, false, Checked),
            (25, true, false, Checked),
            (2525, true, false, Checked),
            (587, true, true, Required),
            (465, false, true, Required),
            (2525, true, true, Offered),
            (25, false, false, Offered),
        ] {
            assert_eq!(
                encryption(port, login, any_certificate),
                expected,
                "{port} {login} {any_certificate}"
            );
        }
        assert!(has_no_name_to_check("192.0.2.1", 587, true, false));
        assert!(has_no_name_to_check("2001:db8::1", 25, true, false));
        assert!(!has_no_name_to_check("192.0.2.1", 587, true, true));
        assert!(!has_no_name_to_check("192.0.2.1", 25, false, false));
        assert!(!has_no_name_to_check("smtp.x.com", 587, true, false));
    }

    #[test]
    fn tls_from_the_start() {
        assert!(implicit_tls(465) && implicit_tls(2465));
        assert!(!implicit_tls(587) && !implicit_tls(2587) && !implicit_tls(25));
    }

    #[test]
    fn checks() {
        assert!(valid_host("smtp.sendgrid.net") && valid_host("10.0.0.1") && valid_host("::1"));
        assert!(!valid_host("mail.x.com\n  -o content_filter=evil"));
        assert!(!valid_host("a b"));
        assert!(valid_login("apikey", "p@ss word:1"));
        assert!(!valid_login("a:b", "p") && !valid_login("a", "p\nx") && !valid_login("a b", "p"));
    }
}
