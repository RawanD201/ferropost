//! SMTP relays: what Postfix needs to send a sender domain's mail through
//! another provider, as text for its files.
//!
//! Postfix reads three places: a transport per relay in `master.cf`, the
//! relay maps and SASL password files named in `main.cf`, and two pgsql
//! maps that pick the relay for a sender domain.

use std::net::IpAddr;

use aes::Aes128;
use aes::cipher::block_padding::Pkcs7;
use aes::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use ipnet::IpNet;
use sha2::{Digest, Sha256};

use crate::spf::TempFail;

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

pub const MASTER_BEGIN: &str = "# BEGIN FERROPOST RELAY CONFIG - DO NOT EDIT THIS MARKER";
pub const MASTER_END: &str = "# END FERROPOST RELAY CONFIG - DO NOT EDIT THIS MARKER";
const SMTPS_BEGIN: &str = "# BEGIN FERROPOST SMTPS CONFIG - DO NOT EDIT THIS MARKER";
const SMTPS_END: &str = "# END FERROPOST SMTPS CONFIG - DO NOT EDIT THIS MARKER";
const SMTPS_SERVICE: &str = "smtps     unix  -       -       n       -       -       smtp
    -o smtp_tls_wrappermode=yes
    -o smtp_tls_security_level=encrypt";
pub const MAIN_BEGIN: &str = "# BEGIN RELAY SERVICE CONFIGURATION - DO NOT EDIT THIS MARKER";
pub const MAIN_END: &str = "# END RELAY SERVICE CONFIGURATION - DO NOT EDIT THIS MARKER";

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

/// The transports block of `master.cf`, one service per relay.
pub fn master_block(relays: &[Relay]) -> String {
    let mut block = format!("{MASTER_BEGIN}\n");
    if relays.is_empty() {
        block.push_str("# No active relay configurations\n");
    }
    for (relay, name) in relays.iter().zip(service_names(relays)) {
        let mut options: Vec<String> = Vec::new();
        if !relay.helo_name.is_empty() {
            options.push(format!("smtp_helo_name={}", relay.helo_name));
        }
        let method = relay.auth_method.to_ascii_uppercase();
        let port = relay.relay_port.trim().parse().unwrap_or(0);
        let wrapper = if implicit_tls(port) { "yes" } else { "no" };
        options.push(format!("smtp_tls_wrappermode={wrapper}"));
        match encryption(port, relay.logs_in(), relay.skip_tls_verify) {
            Encryption::Checked => options.extend([
                "smtp_tls_security_level=secure".to_owned(),
                "smtp_tls_secure_cert_match=nexthop".to_owned(),
            ]),
            Encryption::Required => options.push("smtp_tls_security_level=encrypt".to_owned()),
            Encryption::Offered => options.push("smtp_tls_security_level=may".to_owned()),
        }
        if !relay.logs_in() {
            if !relay.auth_user.is_empty() {
                options.push("smtp_sasl_auth_enable=no".to_owned());
            }
        } else {
            let filter = match method.as_str() {
                "LOGIN" => "login",
                "PLAIN" => "plain",
                "CRAM-MD5" => "cram-md5",
                _ => "login,plain,cram-md5",
            };
            options.extend([
                "smtp_sasl_auth_enable=yes".to_owned(),
                "smtp_sasl_security_options=noanonymous".to_owned(),
                format!("smtp_sasl_mechanism_filter={filter}"),
            ]);
            if shares_server(relay, relays) {
                options.push("smtp_sender_dependent_authentication=yes".to_owned());
            }
        }
        block.push_str(&format!("{name} unix - - n - - smtp"));
        for option in options {
            block.push_str(&format!("\n  -o {option}"));
        }
        block.push('\n');
    }
    block.push_str(&format!("{MASTER_END}\n"));
    block
}

/// Replaces the marked block (and the blank line after it) or appends it.
fn put_block(content: &str, begin: &str, end: &str, block: &str) -> String {
    match (content.find(begin), content.find(end)) {
        (Some(b), Some(e)) if b < e => {
            let mut after = e + end.len();
            let bytes = content.as_bytes();
            if after < bytes.len() && (bytes[after] == b'\n' || bytes[after] == b'\r') {
                after += 1;
                if after < bytes.len() && bytes[after] == b'\n' {
                    after += 1;
                }
            }
            format!("{}{block}{}", &content[..b], &content[after..])
        }
        _ => {
            let mut out = content.to_owned();
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(block);
            out
        }
    }
}

/// `master.cf` with the relay transports and the `smtps` service.
pub fn apply_master(content: &str, relays: &[Relay]) -> String {
    let content = ensure_smtps(content);
    put_block(&content, MASTER_BEGIN, MASTER_END, &master_block(relays))
}

/// `master.cf` with the managed `smtps` service, added or brought up to date.
fn ensure_smtps(content: &str) -> String {
    let block = format!("{SMTPS_BEGIN}\n{SMTPS_SERVICE}\n{SMTPS_END}\n");
    match (content.find(SMTPS_BEGIN), content.find(SMTPS_END)) {
        (Some(b), Some(e)) if b < e => {
            if content[b..e].contains(SMTPS_SERVICE) {
                return content.to_owned();
            }
            let mut after = e + SMTPS_END.len();
            while after < content.len() && matches!(content.as_bytes()[after], b'\n' | b'\r') {
                after += 1;
            }
            format!("{}{block}{}", &content[..b], &content[after..])
        }
        _ => {
            let mut out = content.to_owned();
            if !out.ends_with('\n') {
                out.push('\n');
            }
            out.push('\n');
            out.push_str(&block);
            out
        }
    }
}

/// The SQL maps go through `proxymap`, which shares its database connections
/// between Postfix's processes. The first transport map is that of forwarded
/// mail, which `main.cf` sets for servers without relays.
fn main_block() -> String {
    format!(
        "{MAIN_BEGIN}
sender_dependent_relayhost_maps = hash:/etc/postfix/conf/sender_relay_maps_primary, proxy:pgsql:/etc/postfix/sql/pgsql_sender_relay_maps.cf
smtp_sasl_password_maps = hash:/etc/postfix/conf/sasl_passwd_primary, hash:/etc/postfix/conf/sasl_passwd
sender_dependent_default_transport_maps = proxy:pgsql:/etc/postfix/sql/pgsql_forward_transport_maps.cf, proxy:pgsql:/etc/postfix/sql/pgsql_sender_transport_maps.cf
{MAIN_END}"
    )
}

/// The line of `main.cf` that gives forwarded mail its return address.
const FORWARD_LINE: &str = "sender_dependent_default_transport_maps = proxy:pgsql:/etc/postfix/sql/pgsql_forward_transport_maps.cf";
const MIGRATED: &str = "# Migrated: replaced by automated config block";

/// `main.cf` with the relay maps switched on or off. A block an older
/// version wrote is replaced, and [`FORWARD_LINE`] is switched on again where
/// one took it for a line added by hand.
pub fn apply_main(content: &str, enabled: bool) -> String {
    let content = &content.replace(&format!("# {FORWARD_LINE} {MIGRATED}"), FORWARD_LINE);
    let found = match (content.find(MAIN_BEGIN), content.find(MAIN_END)) {
        (Some(b), Some(e)) if b < e => Some((b, e)),
        _ => None,
    };
    match (enabled, found) {
        (true, None) => {
            let mut out = content.to_owned();
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&main_block());
            out.push('\n');
            out
        }
        (true, Some((b, e))) => format!(
            "{}{}{}",
            &content[..b],
            main_block(),
            &content[e + MAIN_END.len()..]
        ),
        (false, Some((b, e))) => {
            let out = format!("{}{}", &content[..b], &content[e + MAIN_END.len()..]);
            format!("{}\n", out.trim_end_matches('\n'))
        }
        (false, None) => content.to_owned(),
    }
}

/// One-off migration of older installs: comments out
/// `sender_dependent_default_transport_maps` lines added by hand outside
/// the managed block, then drops the block so the sync writes it afresh.
/// The line `main.cf` comes with stays.
pub fn migrate_main(content: &str) -> String {
    let block = match (content.find(MAIN_BEGIN), content.find(MAIN_END)) {
        (Some(b), Some(e)) if b < e => Some((b, e + MAIN_END.len())),
        _ => None,
    };
    let mut out = String::with_capacity(content.len());
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        let inside = block.is_some_and(|(b, e)| offset >= b && offset <= e);
        let body = line.trim_end_matches(['\n', '\r']);
        let trimmed = body.trim_start();
        let manual = trimmed.trim_end() != FORWARD_LINE
            && trimmed.starts_with("sender_dependent_default_transport_maps")
            && trimmed.split_once('=').is_some_and(|(k, v)| {
                k.trim() == "sender_dependent_default_transport_maps"
                    && ["hash:", "pgsql:", "proxy:", "tcp:"]
                        .iter()
                        .any(|t| v.trim_start().starts_with(t))
            });
        if manual && !inside {
            out.push_str(&format!("# {body} {MIGRATED}{}", &line[body.len()..]));
        } else {
            out.push_str(line);
        }
        offset += line.len();
    }
    match (out.find(MAIN_BEGIN), out.find(MAIN_END)) {
        (Some(b), Some(e)) if b < e => {
            let mut after = e + MAIN_END.len();
            if out.as_bytes().get(after) == Some(&b'\n') {
                after += 1;
            }
            format!("{}{}", &out[..b], &out[after..])
        }
        _ => out,
    }
}

/// A relay's login for `sasl_passwd`, password in clear.
pub struct Login<'a> {
    pub host: &'a str,
    pub port: &'a str,
    pub user: &'a str,
    pub password: &'a str,
    /// The relay's sender domains when it [`shares_server`]; `None` when
    /// the server alone identifies the login.
    pub only_for: Option<&'a [String]>,
}

/// `conf/sasl_passwd`: `[host]:port user:password` per relay that logs in,
/// or `@domain user:password` per sender domain where relays share a server
/// (with one key written twice, every domain would use the first login).
pub fn sasl_passwd(any_active: bool, logins: &[Login<'_>]) -> String {
    if !any_active {
        return "# No active relay configurations\n".to_owned();
    }
    if logins.is_empty() {
        return "# No relay configurations require authentication\n".to_owned();
    }
    logins
        .iter()
        .map(|l| match l.only_for {
            None => format!("[{}]:{} {}:{}\n", l.host, l.port, l.user, l.password),
            Some(domains) => domains
                .iter()
                .map(|d| format!("@{d} {}:{}\n", l.user, l.password))
                .collect(),
        })
        .collect()
}

/// The pgsql maps Postfix queries for a sender's relay and transport.
pub fn sql_maps(user: &str, password: &str, dbname: &str) -> [(&'static str, String); 2] {
    let head =
        format!("user = {user}\npassword = {password}\nhosts = pgsql\ndbname = {dbname}\n\n");
    [
        (
            "pgsql_sender_relay_maps.cf",
            format!(
                "{head}query = SELECT CONCAT('[', rc.relay_host, ']:', rc.relay_port) FROM bm_relay_config rc JOIN bm_relay_domain_mapping rdm ON rc.id = rdm.relay_id WHERE rdm.sender_domain = REPLACE('%s', '@', '') AND rc.active = 1 LIMIT 1"
            ),
        ),
        (
            "pgsql_sender_transport_maps.cf",
            format!(
                "{head}query = SELECT CONCAT(smtp_name, ':') FROM bm_domain_smtp_transport WHERE domain = '%s' LIMIT 1"
            ),
        ),
    ]
}

/// The SPF record a domain needs once it also sends through a relay at
/// `ip` or `include_host`: `base` (the published record, else the server's
/// own) with the relay added before the term that ends it. Every other term
/// stays, so nobody who may send now is shut out.
pub fn spf_with_relay(base: &str, ip: &str, include_host: &str) -> String {
    let base = if base.trim().is_empty() {
        "v=spf1 +a +mx"
    } else {
        base
    };
    let mut terms: Vec<String> = base.split_whitespace().map(str::to_owned).collect();
    let end = terms.iter().position(|term| {
        let term = term.to_ascii_lowercase();
        term.trim_start_matches(['+', '-', '~', '?']) == "all" || term.starts_with("redirect=")
    });
    let mut added = Vec::new();
    if !ip.is_empty() && !spf_covers(base, ip, "") {
        let family = if ip.contains(':') { "ip6" } else { "ip4" };
        added.push(format!("+{family}:{ip}"));
    }
    if !include_host.is_empty() && !spf_covers(base, "", include_host) {
        added.push(format!("include:{include_host}"));
    }
    if end.is_none() {
        added.push("~all".to_owned());
    }
    let at = end.unwrap_or(terms.len());
    terms.splice(at..at, added);
    terms.join(" ")
}

/// The SPF record to suggest for a domain and whether the relay is missing
/// from the published one. `server` is the start for a domain without a
/// record. `None` when the lookup failed: any suggestion could then replace a
/// record nobody has seen.
pub fn spf_suggestion(
    published: Result<Option<&str>, TempFail>,
    server: &str,
    ip: &str,
    include_host: &str,
) -> Option<(String, bool)> {
    let published = published.ok()?;
    let known = !ip.is_empty() || !include_host.is_empty();
    let missing = known && !published.is_some_and(|spf| spf_covers(spf, ip, include_host));
    let record = spf_with_relay(published.unwrap_or(server), ip, include_host);
    Some((record, missing))
}

/// The server's own SPF record.
pub fn server_spf(server_ip: Option<IpAddr>) -> String {
    match server_ip {
        Some(IpAddr::V6(ip)) => format!("v=spf1 +a +mx +ip6:{ip} -all"),
        Some(ip) => format!("v=spf1 +a +mx +ip4:{ip} -all"),
        None => String::new(),
    }
}

/// Whether a published SPF record authorises the relay with a term of its
/// own. Terms are compared, not text: `ip4:1.2.3.45` does not cover
/// `1.2.3.4`, and `-ip4:1.2.3.4` forbids it.
pub fn spf_covers(record: &str, ip: &str, include_host: &str) -> bool {
    let address = ip.parse::<IpAddr>().ok();
    record.split_whitespace().any(|term| {
        let Some((name, value)) = term.strip_prefix('+').unwrap_or(term).split_once(':') else {
            return false;
        };
        match name.to_ascii_lowercase().as_str() {
            "ip4" | "ip6" => address.is_some_and(|address| {
                value
                    .parse::<IpNet>()
                    .or_else(|_| value.parse::<IpAddr>().map(IpNet::from))
                    .is_ok_and(|net| net.contains(&address))
            }),
            "include" => {
                ip.is_empty()
                    && !include_host.is_empty()
                    && value.eq_ignore_ascii_case(include_host)
            }
            _ => false,
        }
    })
}

/// The key relay passwords are encrypted with: the first 16 bytes of the
/// hex option.
pub fn password_key(hex_key: &str) -> Option<[u8; 16]> {
    let bytes = hex::decode(hex_key.trim()).ok()?;
    bytes.get(..16)?.try_into().ok()
}

/// The IV of every stored relay password: changing it would make them
/// unreadable.
const PASSWORD_IV: &[u8; 16] = b"I Love Go Frame!";

/// Encrypts a relay password as it is stored (AES-128-CBC, hex), the format
/// of older installs.
pub fn encrypt_password(key: &[u8; 16], password: &str) -> String {
    let encrypted = cbc::Encryptor::<Aes128>::new(key.into(), PASSWORD_IV.into())
        .encrypt_padded_vec::<Pkcs7>(password.as_bytes());
    hex::encode(encrypted)
}

pub fn decrypt_password(key: &[u8; 16], stored: &str) -> Option<String> {
    if stored.is_empty() {
        return Some(String::new());
    }
    let bytes = hex::decode(stored.trim()).ok()?;
    let plain = cbc::Decryptor::<Aes128>::new(key.into(), PASSWORD_IV.into())
        .decrypt_padded_vec::<Pkcs7>(&bytes)
        .ok()?;
    String::from_utf8(plain).ok()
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

/// When rspamd signs, as written to `dkim_signing.conf`.
pub const DKIM_RULES: &str =
    "use_esld = false;\nsign_local = false;\nallow_username_mismatch = true;";

/// rspamd's `local.d/dkim_signing.conf` for the domains it signs. Without
/// `use_esld = false` rspamd looks a subdomain's key up under its parent
/// domain, so a hosted subdomain would go unsigned. `sign_local = false`:
/// Docker may show a visitor with a private address, and a forged message
/// must not get our signature; own mail comes from a signed-in user.
/// `allow_username_mismatch`: a login may send for another domain hosted
/// here (an alias), which Postfix and `sender.lua` have checked by then.
pub fn dkim_signing_conf(domains: &[String]) -> String {
    let blocks: String = domains
        .iter()
        .map(|d| {
            format!(
                "
#{d}_DKIM_BEGIN
{d} {{
   selectors [
    {{
      path: \"/var/lib/rspamd/dkim/{d}/default.private\";
      selector: \"default\";
    }},
    {{
      path: \"/var/lib/rspamd/dkim/{d}/short.private\";
      selector: \"short\";
    }}
  ]
}}
#{d}_DKIM_END
"
            )
        })
        .collect();
    format!(
        r#"sign_headers = "from:sender:reply-to:subject:date:message-id:to:cc:mime-version:content-type:content-transfer-encoding:content-language:resent-to:resent-cc:resent-from:resent-sender:resent-message-id:in-reply-to:references:list-id:list-help:list-owner:list-unsubscribe:list-subscribe:list-post:list-unsubscribe-post:disposition-notification-to:disposition-notification-options:original-recipient:openpgp:autocrypt";

{DKIM_RULES}

domain {{
#BT_DOMAIN_DKIM_BEGIN
{blocks}
#BT_DOMAIN_DKIM_END
}}"#
    )
}

/// The domains a `dkim_signing.conf` signs, from its `#<domain>_DKIM_BEGIN`
/// markers.
pub fn dkim_signed_domains(conf: &str) -> Vec<String> {
    let mut domains: Vec<String> = conf
        .lines()
        .filter_map(|l| l.trim().strip_prefix('#')?.strip_suffix("_DKIM_BEGIN"))
        .filter(|d| *d != "BT_DOMAIN")
        .map(str::to_owned)
        .collect();
    domains.sort();
    domains
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relay(id: i64, name: &str, host: &str, port: &str, user: &str) -> Relay {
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
    fn postfix_files() {
        let relays = [
            relay(1, "SES", "email-smtp.x.com", "587", "AKIA"),
            Relay {
                helo_name: "mail.example.com".into(),
                auth_method: String::new(),
                ..relay(2, "Plain", "10.0.0.5", "25", "")
            },
        ];
        let master = apply_master("smtp inet n - n - - smtpd\n", &relays);
        assert!(master.contains(
            "smtp_Custom_SES unix - - n - - smtp\n  -o smtp_tls_wrappermode=no\n  -o smtp_tls_security_level=secure\n  -o smtp_tls_secure_cert_match=nexthop\n  -o smtp_sasl_auth_enable=yes\n  -o smtp_sasl_security_options=noanonymous\n  -o smtp_sasl_mechanism_filter=login\n"
        ), "{master}");
        assert!(master.contains(
            "smtp_Custom_Plain unix - - n - - smtp\n  -o smtp_helo_name=mail.example.com\n  -o smtp_tls_wrappermode=no\n  -o smtp_tls_security_level=may\n"
        ));
        assert!(master.contains(SMTPS_SERVICE));
        // Applying again changes nothing; removing every relay keeps the markers.
        assert_eq!(apply_master(&master, &relays), master);
        let none = apply_master(&master, &[]);
        assert!(
            none.contains("# No active relay configurations") && !none.contains("smtp_Custom_SES")
        );
        assert_eq!(none.matches(MASTER_BEGIN).count(), 1);

        let main = apply_main("myhostname = x\n", true);
        assert!(main.ends_with(&format!("{MAIN_END}\n")));
        assert_eq!(apply_main(&main, true), main);
        assert_eq!(apply_main(&main, false), "myhostname = x\n");

        assert_eq!(
            sasl_passwd(
                true,
                &[Login {
                    host: "h",
                    port: "587",
                    user: "u",
                    password: "p:w",
                    only_for: None
                }]
            ),
            "[h]:587 u:p:w\n"
        );
        assert_eq!(
            sasl_passwd(false, &[]),
            "# No active relay configurations\n"
        );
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

        let any = Relay {
            skip_tls_verify: true,
            ..relay(1, "Own", "mail.lan", "465", "u")
        };
        let block = master_block(&[any]);
        assert!(
            block.contains("wrappermode=yes\n  -o smtp_tls_security_level=encrypt\n")
                && !block.contains("cert_match"),
            "{block}"
        );
    }

    #[test]
    fn two_logins_on_one_server() {
        let relays = [
            relay(1, "One", "smtp.x.com", "587", "first"),
            relay(2, "Two", "SMTP.x.com", "587", "second"),
            relay(3, "Three", "smtp.x.com", "2525", "third"),
            relay(4, "Open", "smtp.x.com", "587", ""),
        ];
        let shared: Vec<bool> = relays.iter().map(|r| shares_server(r, &relays)).collect();
        assert_eq!(shared, [true, true, false, false]);
        assert!(!shares_server(&relays[0], &relays[..1]), "alone");
        let master = master_block(&relays);
        assert_eq!(
            master
                .matches("  -o smtp_sender_dependent_authentication=yes\n")
                .count(),
            2,
            "{master}"
        );
        let first = ["a.com".to_owned(), "b.com".to_owned()];
        let second = ["c.com".to_owned()];
        let login = |user, only_for| Login {
            host: "smtp.x.com",
            port: "587",
            user,
            password: "pw",
            only_for,
        };
        assert_eq!(
            sasl_passwd(
                true,
                &[
                    login("first", Some(&first[..])),
                    login("second", Some(&second[..]))
                ]
            ),
            "@a.com first:pw\n@b.com first:pw\n@c.com second:pw\n"
        );
    }

    #[test]
    fn tls_from_the_start() {
        assert!(implicit_tls(465) && implicit_tls(2465));
        assert!(!implicit_tls(587) && !implicit_tls(2587) && !implicit_tls(25));
    }

    #[test]
    fn main_cf_block() {
        let on = apply_main("a = 1\n", true);
        assert!(on.contains(
            "sender_dependent_default_transport_maps = proxy:pgsql:/etc/postfix/sql/pgsql_forward_transport_maps.cf, proxy:pgsql:/etc/postfix/sql/pgsql_sender_transport_maps.cf\n"
        ));
        assert_eq!(apply_main(&on, true), on);
        // The block of an older version, which did not use `proxy:`.
        let old = format!("{}b = 2\n", on.replace("proxy:", ""));
        assert_eq!(apply_main(&old, true), format!("{on}b = 2\n"));
        assert_eq!(apply_main(&on, false), "a = 1\n");
    }

    #[test]
    fn first_sync_migration() {
        let content = format!(
            "a = 1\nsender_dependent_default_transport_maps = hash:/etc/postfix/old\n#sender_dependent_default_transport_maps = tcp:x\n{MAIN_BEGIN}\nsender_dependent_default_transport_maps = pgsql:/x\n{MAIN_END}\nb = 2\n"
        );
        assert_eq!(
            migrate_main(&content),
            "a = 1\n# sender_dependent_default_transport_maps = hash:/etc/postfix/old # Migrated: replaced by automated config block\n#sender_dependent_default_transport_maps = tcp:x\nb = 2\n"
        );
    }

    /// The `main.cf` of this version, as a new server has it.
    #[test]
    fn forwarded_mail_keeps_its_line() {
        let shipped = include_str!("../../../../conf/postfix/main.cf");
        let line = format!("\n{FORWARD_LINE}\n");
        assert!(shipped.contains(&line));
        assert_eq!(migrate_main(shipped), shipped);
        assert_eq!(apply_main(shipped, false), shipped);
        // As the first start of an older version left it.
        let turned_off = shipped.replace(FORWARD_LINE, &format!("# {FORWARD_LINE} {MIGRATED}"));
        assert_ne!(turned_off, shipped);
        assert_eq!(apply_main(&turned_off, false), shipped);
        assert!(apply_main(&turned_off, true).contains(&line));
    }

    #[test]
    fn spf_records() {
        let base = server_spf(Some("203.0.113.1".parse().expect("ip")));
        assert_eq!(base, "v=spf1 +a +mx +ip4:203.0.113.1 -all");
        assert_eq!(
            spf_with_relay(&base, "", "amazonses.com"),
            "v=spf1 +a +mx +ip4:203.0.113.1 include:amazonses.com -all"
        );
        assert_eq!(
            spf_with_relay("", "2001:db8::1", ""),
            "v=spf1 +a +mx +ip6:2001:db8::1 ~all"
        );
        // Nothing of a published record is lost, and nothing is added twice.
        assert_eq!(
            spf_with_relay(
                "v=spf1 ip4:192.0.2.0/24 include:_spf.x.com ~all",
                "198.51.100.7",
                "relay.y.com"
            ),
            "v=spf1 ip4:192.0.2.0/24 include:_spf.x.com +ip4:198.51.100.7 include:relay.y.com ~all"
        );
        let covered = "v=spf1 ip4:192.0.2.0/24 include:_spf.x.com -all";
        assert_eq!(spf_with_relay(covered, "192.0.2.9", "_spf.X.com"), covered);
        assert_eq!(
            spf_with_relay("v=spf1 redirect=_spf.x.com", "", "y.com"),
            "v=spf1 include:y.com redirect=_spf.x.com"
        );
        assert_eq!(
            spf_with_relay("v=spf1 include:small.com ?all", "", "y.com"),
            "v=spf1 include:small.com include:y.com ?all"
        );
        assert!(spf_covers("v=spf1 ip6:2001:db8::1 -all", "2001:db8::1", ""));
        assert!(!spf_covers("v=spf1 -all", "", "x.com"));
        assert!(spf_covers("v=spf1 +ip4:1.2.3.0/24 -all", "1.2.3.4", ""));
        assert!(!spf_covers("v=spf1 ip4:1.2.3.45 -all", "1.2.3.4", ""));
        assert!(!spf_covers("v=spf1 -ip4:1.2.3.4 ~all", "1.2.3.4", ""));
        assert!(spf_covers("v=spf1 include:X.com ~all", "", "x.com"));
        assert!(!spf_covers("v=spf1 include:x.com.au ~all", "", "x.com"));
    }

    #[test]
    fn spf_suggestions() {
        let server = "v=spf1 +a +mx +ip4:203.0.113.1 -all";
        let theirs = "v=spf1 include:_spf.x.com ~all";
        assert_eq!(
            spf_suggestion(Ok(None), server, "", "y.com"),
            Some((
                "v=spf1 +a +mx +ip4:203.0.113.1 include:y.com -all".to_owned(),
                true
            ))
        );
        assert_eq!(
            spf_suggestion(Ok(Some(theirs)), server, "", "y.com"),
            Some((
                "v=spf1 include:_spf.x.com include:y.com ~all".to_owned(),
                true
            ))
        );
        assert_eq!(
            spf_suggestion(Ok(Some(theirs)), server, "", "_spf.x.com"),
            Some((theirs.to_owned(), false))
        );
        assert_eq!(
            spf_suggestion(Ok(Some(theirs)), server, "", ""),
            Some((theirs.to_owned(), false)),
            "what the relay needs is not known"
        );
        assert_eq!(spf_suggestion(Err(TempFail), server, "", "y.com"), None);
    }

    #[test]
    fn passwords_keep_the_stored_format() {
        let key = password_key("00112233445566778899aabbccddeeff").expect("key");
        let stored = encrypt_password(&key, "s3cret:pw");
        // `openssl enc -aes-128-cbc` with the same key and IV.
        assert_eq!(stored, "8c6caf6a4eab1b0bb98fe56f06a05c80");
        assert_eq!(
            decrypt_password(&key, &stored).as_deref(),
            Some("s3cret:pw")
        );
        assert_eq!(decrypt_password(&key, "zz"), None);
        assert!(password_key("abcd").is_none());
    }

    #[test]
    fn checks() {
        assert!(valid_host("smtp.sendgrid.net") && valid_host("10.0.0.1") && valid_host("::1"));
        assert!(!valid_host("mail.x.com\n  -o content_filter=evil"));
        assert!(!valid_host("a b"));
        assert!(valid_login("apikey", "p@ss word:1"));
        assert!(!valid_login("a:b", "p") && !valid_login("a", "p\nx") && !valid_login("a b", "p"));
    }

    #[test]
    fn dkim_conf() {
        let conf = dkim_signing_conf(&["a.com".to_owned()]);
        assert!(conf.contains("#a.com_DKIM_BEGIN\na.com {"));
        assert!(conf.contains("path: \"/var/lib/rspamd/dkim/a.com/short.private\";"));
        assert!(conf.ends_with("#BT_DOMAIN_DKIM_END\n}"));
        assert!(conf.contains(
            "\";\n\nuse_esld = false;\nsign_local = false;\nallow_username_mismatch = true;\n\ndomain {\n"
        ));
        let both = dkim_signing_conf(&["b.com".to_owned(), "a.com".to_owned()]);
        assert_eq!(dkim_signed_domains(&both), ["a.com", "b.com"]);
    }
}
