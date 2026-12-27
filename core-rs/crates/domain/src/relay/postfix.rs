//! The relays in Postfix's files: a transport per relay in `master.cf`, the
//! relay maps and password files named in `main.cf`, and the pgsql maps that
//! pick the relay for a sender domain.

use super::{Encryption, Relay, encryption, implicit_tls, service_names, shares_server};

pub const MASTER_BEGIN: &str = "# BEGIN FERROPOST RELAY CONFIG - DO NOT EDIT THIS MARKER";
pub const MASTER_END: &str = "# END FERROPOST RELAY CONFIG - DO NOT EDIT THIS MARKER";
const SMTPS_BEGIN: &str = "# BEGIN FERROPOST SMTPS CONFIG - DO NOT EDIT THIS MARKER";
const SMTPS_END: &str = "# END FERROPOST SMTPS CONFIG - DO NOT EDIT THIS MARKER";
const SMTPS_SERVICE: &str = "smtps     unix  -       -       n       -       -       smtp
    -o smtp_tls_wrappermode=yes
    -o smtp_tls_security_level=encrypt";
pub const MAIN_BEGIN: &str = "# BEGIN RELAY SERVICE CONFIGURATION - DO NOT EDIT THIS MARKER";
pub const MAIN_END: &str = "# END RELAY SERVICE CONFIGURATION - DO NOT EDIT THIS MARKER";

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

#[cfg(test)]
mod tests {
    use super::super::tests::relay;
    use super::*;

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
    fn any_certificate_where_allowed() {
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
        let shipped = include_str!("../../../../../conf/postfix/main.cf");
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
}
